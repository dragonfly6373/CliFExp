use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use clap::{Parser, ValueHint};
use clifexp_platform::meta::EntryKind;
use clifexp_platform::vfs::VMetadata;
use globset::{GlobBuilder, GlobMatcher};
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use super::fsutil::{DirItem, read_dir_sorted};
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output};

pub const MAX_RESULT_LINES: usize = 100_000;

const FIND_NOTES: &str = "Predicates are ANDed. GNU single-dash forms (-name, -type, -maxdepth, ...) and --name forms are both \
accepted. Symbolic links are never followed. -size units: c bytes, k KiB, M MiB, G GiB, none = 512-byte blocks; sizes round up \
to the unit. --gitignore skips paths ignored by .gitignore files (and .git/info/exclude) and the .git directory.";

#[derive(Debug, Parser)]
#[command(after_help = FIND_NOTES)]
pub struct Find {
    #[arg(
        long = "name",
        value_name = "GLOB",
        allow_hyphen_values = true,
        help = "Base name matches GLOB"
    )]
    name: Vec<String>,
    #[arg(
        long = "iname",
        value_name = "GLOB",
        allow_hyphen_values = true,
        help = "Base name matches GLOB, ignoring case"
    )]
    iname: Vec<String>,
    #[arg(long = "type", value_name = "f|d|l", value_parser = ["f", "d", "l"], help = "File, directory or symbolic link")]
    kind: Option<String>,
    #[arg(
        long = "maxdepth",
        value_name = "N",
        help = "Descend at most N levels below the starting points"
    )]
    maxdepth: Option<usize>,
    #[arg(
        long = "mindepth",
        value_name = "N",
        help = "Ignore entries less than N levels deep"
    )]
    mindepth: Option<usize>,
    #[arg(
        long = "size",
        value_name = "[+-]N[ckMG]",
        allow_hyphen_values = true,
        help = "Size is more than (+), less than (-) or exactly N units"
    )]
    size: Vec<String>,
    #[arg(
        long = "newer",
        value_name = "FILE",
        value_hint = ValueHint::AnyPath,
        help = "Modified more recently than FILE"
    )]
    newer: Option<String>,
    #[arg(long = "gitignore", help = "Skip paths ignored by .gitignore files")]
    gitignore: bool,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Find {
    const NAME: &'static str = "find";
    const SUMMARY: &'static str = "Search for files in a directory tree";
    const SINGLE_DASH_LONGS: &'static [&'static str] = &[
        "name",
        "iname",
        "type",
        "maxdepth",
        "mindepth",
        "size",
        "newer",
        "gitignore",
    ];

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let filter = Filter::new(&self, ctx)?;
        let starts = if self.paths.is_empty() {
            vec![".".to_owned()]
        } else {
            self.paths.clone()
        };
        let mut walk = Walk {
            ctx,
            filter,
            maxdepth: self.maxdepth,
            mindepth: self.mindepth.unwrap_or(0),
            gitignore: self.gitignore,
            ignores: Vec::new(),
            separator: ctx.platform.separator(),
            emitted: 0,
        };
        for shown in &starts {
            ctx.check_cancel()?;
            let path = ctx.path(shown);
            let meta = match ctx.fs.symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(error) => {
                    out.fail(&CmdError::io(shown, &error));
                    continue;
                }
            };
            walk.ignores = if self.gitignore {
                ancestor_ignores(ctx, &path)
            } else {
                Vec::new()
            };
            if walk.visit(out, &path, shown, 0, &meta)? == Flow::Stop {
                out.warn(format!("output truncated after {MAX_RESULT_LINES} lines"));
                break;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continue,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Dir,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmp {
    More,
    Less,
    Exactly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SizeTest {
    cmp: Cmp,
    count: u64,
    unit: u64,
}

impl SizeTest {
    fn parse(text: &str) -> Result<Self, CmdError> {
        let invalid = || CmdError::usage(format!("invalid argument '{text}' to -size"));
        let (cmp, rest) = match text.as_bytes().first() {
            Some(b'+') => (Cmp::More, &text[1..]),
            Some(b'-') => (Cmp::Less, &text[1..]),
            _ => (Cmp::Exactly, text),
        };
        let (digits, unit) = match rest.char_indices().last() {
            Some((at, unit)) if unit.is_ascii_alphabetic() => (&rest[..at], unit),
            _ => (rest, 'b'),
        };
        let unit = match unit {
            'b' => 512,
            'c' => 1,
            'k' => 1 << 10,
            'M' => 1 << 20,
            'G' => 1 << 30,
            _ => return Err(invalid()),
        };
        let count = digits.parse().map_err(|_| invalid())?;
        Ok(Self { cmp, count, unit })
    }

    const fn matches(self, size: u64) -> bool {
        let units = size.div_ceil(self.unit);
        match self.cmp {
            Cmp::More => units > self.count,
            Cmp::Less => units < self.count,
            Cmp::Exactly => units == self.count,
        }
    }
}

struct NameTest {
    glob: GlobMatcher,
    fold: bool,
}

impl NameTest {
    fn matches(&self, name: &str) -> bool {
        if self.fold {
            self.glob.is_match(name.to_lowercase())
        } else {
            self.glob.is_match(name)
        }
    }
}

struct Filter {
    names: Vec<NameTest>,
    kind: Option<Kind>,
    sizes: Vec<SizeTest>,
    newer: Option<SystemTime>,
}

impl Filter {
    fn new(args: &Find, ctx: &ExecContext) -> Result<Self, CmdError> {
        let glob = |pattern: &String, insensitive: bool| {
            let pattern = if insensitive {
                pattern.to_lowercase()
            } else {
                pattern.clone()
            };
            GlobBuilder::new(&pattern)
                .case_insensitive(insensitive)
                .literal_separator(false)
                .backslash_escape(!ctx.platform.is_windows())
                .build()
                .map(|glob| NameTest {
                    glob: glob.compile_matcher(),
                    fold: insensitive,
                })
                .map_err(|error| CmdError::usage(format!("invalid pattern '{pattern}': {}", error.kind())))
        };
        let mut names = Vec::new();
        for pattern in &args.name {
            names.push(glob(pattern, false)?);
        }
        for pattern in &args.iname {
            names.push(glob(pattern, true)?);
        }
        let kind = args.kind.as_deref().map(|kind| match kind {
            "d" => Kind::Dir,
            "l" => Kind::Link,
            _ => Kind::File,
        });
        let sizes = args
            .size
            .iter()
            .map(|size| SizeTest::parse(size))
            .collect::<Result<_, _>>()?;
        let newer = match &args.newer {
            Some(shown) => {
                let meta = ctx
                    .fs
                    .metadata(&ctx.path(shown))
                    .map_err(|error| CmdError::io(shown, &error))?;
                Some(
                    meta.mtime
                        .ok_or_else(|| CmdError::failed(format!("{shown}: modification time unavailable")))?,
                )
            }
            None => None,
        };
        Ok(Self {
            names,
            kind,
            sizes,
            newer,
        })
    }

    fn matches(&self, name: &str, meta: &VMetadata) -> bool {
        let kind_ok = self.kind.is_none_or(|kind| {
            matches!(
                (kind, meta.kind),
                (Kind::File, EntryKind::File)
                    | (Kind::Dir, EntryKind::Dir)
                    | (Kind::Link, EntryKind::Link { .. })
            )
        });
        kind_ok
            && self.names.iter().all(|test| test.matches(name))
            && self.sizes.iter().all(|size| size.matches(meta.size))
            && self
                .newer
                .is_none_or(|newer| meta.mtime.is_some_and(|mtime| mtime > newer))
    }
}

struct Walk<'a> {
    ctx: &'a ExecContext,
    filter: Filter,
    maxdepth: Option<usize>,
    mindepth: usize,
    gitignore: bool,
    ignores: Vec<Gitignore>,
    separator: char,
    emitted: usize,
}

impl Walk<'_> {
    fn visit(
        &mut self,
        out: &mut Output,
        path: &Path,
        shown: &str,
        depth: usize,
        meta: &VMetadata,
    ) -> Result<Flow, CmdError> {
        self.ctx.check_cancel()?;
        let name = if depth == 0 {
            operand_name(shown, self.separator)
        } else {
            path.file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        };
        if depth >= self.mindepth && self.filter.matches(&name, meta) {
            if self.emitted >= MAX_RESULT_LINES {
                return Ok(Flow::Stop);
            }
            self.emitted += 1;
            out.link_line(shown, path.to_path_buf(), None);
        }
        if !matches!(meta.kind, EntryKind::Dir) || self.maxdepth.is_some_and(|max| depth >= max) {
            return Ok(Flow::Continue);
        }
        let items = match read_dir_sorted(self.ctx, path, true) {
            Ok(items) => items,
            Err(error) => {
                out.fail(&CmdError::io(shown, &error));
                return Ok(Flow::Continue);
            }
        };
        let pushed = self.gitignore && self.push_ignore(path, &items);
        let mut flow = Flow::Continue;
        for item in items {
            let Some(meta) = item.meta else {
                out.fail(&CmdError::io(
                    child_path(shown, &item.name, self.separator),
                    &io::Error::from(io::ErrorKind::NotFound),
                ));
                continue;
            };
            let is_dir = matches!(meta.kind, EntryKind::Dir);
            if self.gitignore && (is_dir && item.name == ".git" || self.ignored(&item.path, is_dir)) {
                continue;
            }
            let child_shown = child_path(shown, &item.name, self.separator);
            flow = self.visit(out, &item.path, &child_shown, depth + 1, &meta)?;
            if flow == Flow::Stop {
                break;
            }
        }
        if pushed {
            self.ignores.pop();
        }
        Ok(flow)
    }

    fn push_ignore(&mut self, dir: &Path, items: &[DirItem]) -> bool {
        if !items.iter().any(|item| item.name == ".gitignore") {
            return false;
        }
        let mut builder = GitignoreBuilder::new(dir);
        add_ignore_file(self.ctx, &mut builder, &dir.join(".gitignore"));
        match builder.build() {
            Ok(ignore) => {
                self.ignores.push(ignore);
                true
            }
            Err(_) => false,
        }
    }

    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        for ignore in self.ignores.iter().rev() {
            let matched = ignore.matched(path, is_dir);
            if matched.is_ignore() {
                return true;
            }
            if matched.is_whitelist() {
                return false;
            }
        }
        false
    }
}

fn operand_name(shown: &str, separator: char) -> String {
    let trimmed = shown.trim_end_matches(['/', separator]);
    if trimmed.is_empty() {
        return shown.to_owned();
    }
    trimmed
        .rsplit(['/', separator])
        .next()
        .unwrap_or(trimmed)
        .to_owned()
}

pub fn child_path(base: &str, name: &str, separator: char) -> String {
    if base.ends_with(['/', separator]) {
        format!("{base}{name}")
    } else {
        format!("{base}{separator}{name}")
    }
}

fn add_ignore_file(ctx: &ExecContext, builder: &mut GitignoreBuilder, file: &Path) {
    let mut text = String::new();
    let read = ctx
        .fs
        .open_read(file)
        .and_then(|mut reader| reader.read_to_string(&mut text));
    if read.is_err() {
        return;
    }
    for line in text.lines() {
        let _ = builder.add_line(Some(file.to_path_buf()), line);
    }
}

fn ancestor_ignores(ctx: &ExecContext, start: &Path) -> Vec<Gitignore> {
    let Some(root) = start
        .ancestors()
        .skip(1)
        .find(|dir| ctx.fs.symlink_metadata(&dir.join(".git")).is_ok())
        .or_else(|| {
            ctx.fs
                .symlink_metadata(&start.join(".git"))
                .is_ok()
                .then_some(start)
        })
    else {
        return Vec::new();
    };
    let mut ignores = Vec::new();
    let mut exclude = GitignoreBuilder::new(root);
    add_ignore_file(ctx, &mut exclude, &root.join(".git").join("info").join("exclude"));
    if let Ok(ignore) = exclude.build() {
        ignores.push(ignore);
    }
    let mut dirs: Vec<PathBuf> = start
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .map(Path::to_path_buf)
        .collect();
    dirs.reverse();
    for dir in dirs {
        let mut builder = GitignoreBuilder::new(&dir);
        add_ignore_file(ctx, &mut builder, &dir.join(".gitignore"));
        if let Ok(ignore) = builder.build()
            && !ignore.is_empty()
        {
            ignores.push(ignore);
        }
    }
    ignores
}
