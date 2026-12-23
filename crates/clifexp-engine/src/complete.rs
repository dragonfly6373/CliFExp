use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use clifexp_platform::path::{Platform, normalize_user_path_for};

use crate::builtins::{OperandKind, Registry};
use crate::syntax::quote;

pub const MAX_CANDIDATES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedName<'a> {
    pub name: &'a str,
    pub is_dir: bool,
    pub hidden: bool,
}

pub trait DirLister {
    fn entries<'a>(
        &'a self,
        dir: &Path,
        hidden: bool,
    ) -> Option<Box<dyn Iterator<Item = ListedName<'a>> + 'a>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CandidateKind {
    Command,
    Flag,
    Dir,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub value: String,
    pub kind: CandidateKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub start: usize,
    pub end: usize,
    pub typed: String,
    pub common: String,
    pub candidates: Vec<Candidate>,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ready(Completion),
    NeedsListing { dir: PathBuf, hidden: bool },
}

#[derive(Debug, Clone, Copy)]
pub struct CompletionEnv<'a> {
    pub cwd: &'a Path,
    pub home: &'a Path,
    pub platform: Platform,
    pub ui_commands: &'a [(&'a str, &'a str)],
}

#[derive(Debug, Default)]
struct Word {
    start: usize,
    text: String,
    index: usize,
    command: String,
    after_double_dash: bool,
}

fn scan(line: &str, platform: Platform) -> Word {
    let mut word = Word::default();
    let mut words_done: Vec<String> = Vec::new();
    let mut in_word = false;
    let mut quote_char: Option<char> = None;
    let mut chars = line.char_indices().peekable();
    let end_word = |word: &mut Word, words_done: &mut Vec<String>, in_word: &mut bool| {
        if *in_word {
            let text = std::mem::take(&mut word.text);
            if words_done.is_empty() {
                word.command = text.trim_start_matches(':').to_owned();
            }
            if text == "--" {
                word.after_double_dash = true;
            }
            words_done.push(text);
            *in_word = false;
        }
    };
    while let Some((idx, c)) = chars.next() {
        if let Some(open) = quote_char {
            if c == open {
                quote_char = None;
            } else if open == '"' && c == '\\' && matches!(chars.peek(), Some((_, '"' | '\\' | '$'))) {
                if let Some((_, next)) = chars.next() {
                    word.text.push(next);
                }
            } else {
                word.text.push(c);
            }
            continue;
        }
        match c {
            ' ' | '\t' => end_word(&mut word, &mut words_done, &mut in_word),
            ';' | '|' | '&' => {
                end_word(&mut word, &mut words_done, &mut in_word);
                words_done.clear();
                word.command.clear();
                word.after_double_dash = false;
            }
            '<' | '>' => {
                end_word(&mut word, &mut words_done, &mut in_word);
                words_done.push(String::new());
            }
            _ => {
                if !in_word {
                    in_word = true;
                    word.start = idx;
                }
                match c {
                    '\'' | '"' => quote_char = Some(c),
                    '\\' if !platform.is_windows()
                        || matches!(chars.peek(), Some((_, ' ' | '\'' | '"' | '$' | '\\'))) =>
                    {
                        if let Some((_, next)) = chars.next() {
                            word.text.push(next);
                        }
                    }
                    _ => word.text.push(c),
                }
            }
        }
    }
    if !in_word {
        word.start = line.len();
        word.text.clear();
    }
    word.index = words_done.len();
    word
}

fn starts_with(name: &str, prefix: &str, platform: Platform) -> bool {
    if platform.is_windows() {
        name.len() >= prefix.len()
            && name.is_char_boundary(prefix.len())
            && name[..prefix.len()].eq_ignore_ascii_case(prefix)
    } else {
        name.starts_with(prefix)
    }
}

fn common_prefix<'a>(mut values: impl Iterator<Item = &'a str>) -> String {
    let Some(mut common) = values.next() else {
        return String::new();
    };
    for value in values {
        while !value.starts_with(common) {
            let mut chars = common.chars();
            chars.next_back();
            common = chars.as_str();
        }
        if common.is_empty() {
            break;
        }
    }
    common.to_owned()
}

fn finish(start: usize, end: usize, typed: String, candidates: Vec<Candidate>) -> Outcome {
    let total = candidates.len();
    let common = common_prefix(candidates.iter().map(|candidate| candidate.value.as_str()));
    let mut keyed: Vec<(CandidateKind, String, Candidate)> = candidates
        .into_iter()
        .map(|candidate| {
            let key = candidate.value.trim_end_matches(['/', '\\']).to_lowercase();
            (candidate.kind, key, candidate)
        })
        .collect();
    let order =
        |a: &(CandidateKind, String, Candidate), b: &(CandidateKind, String, Candidate)| -> Ordering {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.value.cmp(&b.2.value))
        };
    if keyed.len() > MAX_CANDIDATES {
        keyed.select_nth_unstable_by(MAX_CANDIDATES, order);
        keyed.truncate(MAX_CANDIDATES);
    }
    keyed.sort_unstable_by(order);
    Outcome::Ready(Completion {
        start,
        end,
        typed,
        common,
        candidates: keyed.into_iter().map(|(_, _, candidate)| candidate).collect(),
        total,
    })
}

#[must_use]
pub fn complete(
    line: &str,
    cursor: usize,
    env: &CompletionEnv<'_>,
    lister: &dyn DirLister,
) -> Option<Outcome> {
    let cursor = line.floor_char_boundary(cursor.min(line.len()));
    let before = &line[..cursor];
    let word = scan(before, env.platform);
    let registry = Registry::standard();
    if word.index == 0 {
        let candidates = if let Some(partial) = word.text.strip_prefix(':') {
            env.ui_commands
                .iter()
                .filter(|(name, _)| name.starts_with(partial))
                .map(|(name, summary)| Candidate {
                    value: format!(":{name}"),
                    kind: CandidateKind::Command,
                    detail: (*summary).to_owned(),
                })
                .collect()
        } else {
            registry
                .builtins()
                .iter()
                .filter(|builtin| builtin.name.starts_with(word.text.as_str()))
                .map(|builtin| Candidate {
                    value: builtin.name.to_owned(),
                    kind: CandidateKind::Command,
                    detail: builtin.summary.to_owned(),
                })
                .collect()
        };
        return Some(finish(word.start, cursor, word.text, candidates));
    }
    let builtin = registry.lookup(&word.command);
    if word.text.starts_with('-') && !word.after_double_dash {
        let builtin = builtin?;
        let spec = builtin.arg_spec();
        let mut candidates = Vec::new();
        let mut push = |value: String, detail: &str| {
            if value.starts_with(word.text.as_str())
                && !candidates.iter().any(|c: &Candidate| c.value == value)
            {
                candidates.push(Candidate {
                    value,
                    kind: CandidateKind::Flag,
                    detail: detail.to_owned(),
                });
            }
        };
        for flag in &spec.flags {
            if let Some(short) = flag.short {
                push(format!("-{short}"), &flag.help);
            }
            if let Some(long) = &flag.long {
                let single = builtin.single_dash_longs.contains(&long.as_str());
                let value = if single {
                    format!("-{long}")
                } else {
                    format!("--{long}")
                };
                push(value, &flag.help);
            }
        }
        return Some(finish(word.start, cursor, word.text, candidates));
    }
    let dirs_only = builtin.is_some_and(|builtin| {
        let spec = builtin.arg_spec();
        !spec.operands.is_empty()
            && spec
                .operands
                .iter()
                .all(|operand| operand.kind == OperandKind::Dir)
    });
    complete_path(word, cursor, env, lister, dirs_only)
}

fn is_separator(c: char, platform: Platform) -> bool {
    c == '/' || (platform.is_windows() && c == '\\')
}

fn cmp_folded(a: &str, b: &str) -> Ordering {
    if !(a.is_ascii() && b.is_ascii()) {
        return a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b));
    }
    let (x, y) = (a.as_bytes(), b.as_bytes());
    let len = x.len().min(y.len());
    let mut idx = 0;
    while idx < len {
        let (p, q) = (x[idx].to_ascii_lowercase(), y[idx].to_ascii_lowercase());
        if p != q {
            return p.cmp(&q);
        }
        idx += 1;
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

fn complete_path(
    word: Word,
    cursor: usize,
    env: &CompletionEnv<'_>,
    lister: &dyn DirLister,
    dirs_only: bool,
) -> Option<Outcome> {
    let split = word
        .text
        .char_indices()
        .rev()
        .find(|(_, c)| is_separator(*c, env.platform))
        .map_or(0, |(idx, c)| idx + c.len_utf8());
    let (dir_typed, prefix) = word.text.split_at(split);
    let dir = if dir_typed.is_empty() {
        env.cwd.to_path_buf()
    } else {
        normalize_user_path_for(dir_typed, env.cwd, env.home, env.platform)
    };
    let hidden = prefix.starts_with('.');
    let separator = if dir_typed.contains('/') || !env.platform.is_windows() {
        '/'
    } else {
        '\\'
    };
    let Some(entries) = lister.entries(&dir, hidden) else {
        return Some(Outcome::NeedsListing { dir, hidden });
    };
    let mut matches: Vec<ListedName<'_>> = entries
        .filter(|entry| {
            !(entry.hidden && !hidden)
                && !(dirs_only && !entry.is_dir)
                && entry.name != "."
                && entry.name != ".."
                && starts_with(entry.name, prefix, env.platform)
        })
        .collect();
    let total = matches.len();
    let value = |entry: &ListedName<'_>| {
        let mut value = String::with_capacity(dir_typed.len() + entry.name.len() + 1);
        value.push_str(dir_typed);
        value.push_str(entry.name);
        if entry.is_dir {
            value.push(separator);
        }
        value
    };
    let common = match matches.as_slice() {
        [] => String::new(),
        [only] => value(only),
        [first, rest @ ..] => {
            let names = common_prefix(std::iter::once(first.name).chain(rest.iter().map(|entry| entry.name)));
            format!("{dir_typed}{names}")
        }
    };
    let order = |a: &ListedName<'_>, b: &ListedName<'_>| {
        b.is_dir.cmp(&a.is_dir).then_with(|| cmp_folded(a.name, b.name))
    };
    if matches.len() > MAX_CANDIDATES {
        matches.select_nth_unstable_by(MAX_CANDIDATES, order);
        matches.truncate(MAX_CANDIDATES);
    }
    matches.sort_unstable_by(order);
    let candidates = matches
        .iter()
        .map(|entry| Candidate {
            value: value(entry),
            kind: if entry.is_dir {
                CandidateKind::Dir
            } else {
                CandidateKind::File
            },
            detail: String::new(),
        })
        .collect();
    Some(Outcome::Ready(Completion {
        start: word.start,
        end: cursor,
        typed: word.text,
        common,
        candidates,
        total,
    }))
}

#[must_use]
pub fn render(value: &str, kind: CandidateKind, finished: bool) -> String {
    let (raw, rest) = match value.strip_prefix('~') {
        Some("") => return value.to_owned(),
        Some(tail) if tail.starts_with(['/', '\\']) => value.split_at(2),
        _ => ("", value),
    };
    let mut out = String::with_capacity(value.len() + 3);
    out.push_str(raw);
    if !rest.is_empty() {
        let quoted = quote(rest);
        if finished || quoted == rest {
            out.push_str(&quoted);
        } else {
            out.push_str(&quoted[..quoted.len() - 1]);
        }
    }
    if finished
        && matches!(
            kind,
            CandidateKind::Command | CandidateKind::Flag | CandidateKind::File
        )
    {
        out.push(' ');
    }
    out
}

#[must_use]
pub fn apply(line: &str, start: usize, end: usize, insert: &str) -> (String, usize) {
    let mut out = String::with_capacity(line.len() + insert.len());
    out.push_str(&line[..start]);
    out.push_str(insert);
    let cursor = out.len();
    out.push_str(&line[end..]);
    (out, cursor)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    struct FakeLister(BTreeMap<PathBuf, Vec<(&'static str, bool)>>);

    impl DirLister for FakeLister {
        fn entries<'a>(
            &'a self,
            dir: &Path,
            _hidden: bool,
        ) -> Option<Box<dyn Iterator<Item = ListedName<'a>> + 'a>> {
            let entries = self.0.get(dir)?;
            Some(Box::new(entries.iter().map(|(name, is_dir)| ListedName {
                name,
                is_dir: *is_dir,
                hidden: name.starts_with('.'),
            })))
        }
    }

    fn lister() -> FakeLister {
        let mut map = BTreeMap::new();
        map.insert(
            PathBuf::from("/work"),
            vec![
                ("my file.txt", false),
                ("my folder", true),
                ("notes.md", false),
                ("src", true),
                (".git", true),
                (".env", false),
                ("it's.txt", false),
            ],
        );
        map.insert(
            PathBuf::from("/work/src"),
            vec![("main.rs", false), ("lib.rs", false)],
        );
        map.insert(
            PathBuf::from("/home/me"),
            vec![
                ("projects", true),
                ("projects-archive", true),
                ("prototypes", true),
            ],
        );
        FakeLister(map)
    }

    const UI: &[(&str, &str)] = &[("tab", "go to tab"), ("tabnew", "open in tab"), ("help", "help")];

    fn env() -> CompletionEnv<'static> {
        CompletionEnv {
            cwd: Path::new("/work"),
            home: Path::new("/home/me"),
            platform: Platform::Unix,
            ui_commands: UI,
        }
    }

    fn ready(line: &str) -> Completion {
        match complete(line, line.len(), &env(), &lister()) {
            Some(Outcome::Ready(completion)) => completion,
            other => panic!("expected Ready for `{line}`, got {other:?}"),
        }
    }

    fn values(completion: &Completion) -> Vec<&str> {
        completion.candidates.iter().map(|c| c.value.as_str()).collect()
    }

    #[test]
    fn command_names_complete_at_word_zero() {
        let completion = ready("c");
        assert_eq!(values(&completion), vec!["cd", "cp"]);
        assert_eq!(completion.common, "c");
        assert_eq!((completion.start, completion.end), (0, 1));
        assert_eq!(values(&ready("unz")), vec!["unzip"]);
        assert_eq!(values(&ready("ls -a; m")), vec!["mkdir", "mv"]);
        assert_eq!(values(&ready(":ta")), vec![":tab", ":tabnew"]);
        assert_eq!(ready(":ta").common, ":tab");
    }

    #[test]
    fn flags_complete_for_the_current_builtin() {
        let completion = ready("cp -");
        let flags = values(&completion);
        for flag in ["-r", "--recursive", "-f", "-n", "-v", "--help"] {
            assert!(flags.contains(&flag), "{flag} missing from {flags:?}");
        }
        assert!(
            completion
                .candidates
                .iter()
                .all(|c| c.kind == CandidateKind::Flag)
        );
        assert!(values(&ready("cp --")).iter().all(|flag| flag.starts_with("--")));
        assert!(values(&ready("find . -na")).contains(&"-name"));
        assert!(complete("nosuch -", 8, &env(), &lister()).is_none());
        assert_eq!(values(&ready("cp -- -")), Vec::<&str>::new());
    }

    #[test]
    fn paths_complete_relative_to_cwd_with_quoting() {
        let completion = ready("cat my");
        assert_eq!(values(&completion), vec!["my folder/", "my file.txt"]);
        assert_eq!(completion.common, "my f");
        assert_eq!(render(&completion.common, CandidateKind::File, false), "'my f");
        let completion = ready("cp 'my fi");
        assert_eq!(values(&completion), vec!["my file.txt"]);
        assert_eq!(completion.start, 3);
        let insert = render(&completion.candidates[0].value, CandidateKind::File, true);
        assert_eq!(insert, "'my file.txt' ");
        assert_eq!(
            apply("cp 'my fi", 3, 9, &insert),
            ("cp 'my file.txt' ".to_owned(), 17)
        );
        assert_eq!(values(&ready("cp my\\ fo")), vec!["my folder/"]);
        assert_eq!(render("my folder/", CandidateKind::Dir, true), "'my folder/'");
        assert_eq!(render("it's.txt", CandidateKind::File, true), "'it'\\''s.txt' ");
    }

    #[test]
    fn hidden_entries_only_when_the_prefix_starts_with_a_dot() {
        assert!(!values(&ready("ls ")).iter().any(|v| v.starts_with('.')));
        assert_eq!(values(&ready("ls .")), vec![".git/", ".env"]);
    }

    #[test]
    fn subdirectories_home_and_dir_only_commands() {
        assert_eq!(values(&ready("cat src/m")), vec!["src/main.rs"]);
        let completion = ready("cp a ~/pro");
        assert_eq!(
            values(&completion),
            vec!["~/projects/", "~/projects-archive/", "~/prototypes/"]
        );
        assert_eq!(completion.common, "~/pro");
        assert_eq!(render("~/projects/", CandidateKind::Dir, true), "~/projects/");
        assert_eq!(values(&ready("cd ")), vec!["my folder/", "src/"]);
        assert_eq!(render("ls", CandidateKind::Command, true), "ls ");
    }

    #[test]
    fn unknown_directories_ask_for_a_listing() {
        assert_eq!(
            complete("ls /elsewhere/x", 15, &env(), &lister()),
            Some(Outcome::NeedsListing {
                dir: PathBuf::from("/elsewhere/"),
                hidden: false,
            })
        );
    }

    #[test]
    fn completion_uses_text_before_the_cursor() {
        let line = "cat no rest";
        let Some(Outcome::Ready(completion)) = complete(line, 6, &env(), &lister()) else {
            panic!("expected Ready");
        };
        assert_eq!(values(&completion), vec!["notes.md"]);
        let insert = render(&completion.candidates[0].value, CandidateKind::File, true);
        assert_eq!(
            apply(line, completion.start, completion.end, &insert).0,
            "cat notes.md  rest"
        );
    }

    #[test]
    fn many_matches_are_capped_but_counted() {
        let names: Vec<String> = (0..1000).map(|i| format!("f{i:04}")).collect();
        struct Many(Vec<String>);
        impl DirLister for Many {
            fn entries<'a>(
                &'a self,
                _dir: &Path,
                _hidden: bool,
            ) -> Option<Box<dyn Iterator<Item = ListedName<'a>> + 'a>> {
                Some(Box::new(self.0.iter().map(|name| ListedName {
                    name,
                    is_dir: false,
                    hidden: false,
                })))
            }
        }
        let Some(Outcome::Ready(completion)) = complete("cat f", 5, &env(), &Many(names)) else {
            panic!("expected Ready");
        };
        assert_eq!(completion.total, 1000);
        assert_eq!(completion.candidates.len(), MAX_CANDIDATES);
        assert_eq!(completion.candidates[0].value, "f0000");
        assert_eq!(completion.common, "f0");
    }
}
