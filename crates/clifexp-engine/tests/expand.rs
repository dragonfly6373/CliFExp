use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clifexp_engine::expand::{
    ExpandError, ExpandErrorKind, Expander, GlobError, GlobProvider, VarValue, Vars,
};
use clifexp_engine::syntax::{Platform, Span, parse};

#[derive(Default)]
struct FakeGlob {
    results: BTreeMap<&'static str, Vec<&'static str>>,
    calls: RefCell<Vec<String>>,
}

impl FakeGlob {
    fn with(mut self, pattern: &'static str, matches: &[&'static str]) -> Self {
        self.results.insert(pattern, matches.to_vec());
        self
    }
}

impl GlobProvider for FakeGlob {
    fn glob(&self, pattern: &str, cwd: &Path, _platform: Platform) -> Result<Vec<String>, GlobError> {
        assert_eq!(cwd, Path::new("/home/alice/work"));
        self.calls.borrow_mut().push(pattern.to_owned());
        if pattern == "[z-a]" {
            return Err(GlobError("broken".to_owned()));
        }
        Ok(self
            .results
            .get(pattern)
            .map_or_else(Vec::new, |m| m.iter().map(|s| (*s).to_owned()).collect()))
    }
}

fn vars() -> Vars {
    Vars::default()
        .with("X", "a b")
        .with("STAR", "*.txt")
        .with("D", "[x]")
        .with("EMPTY", "")
        .with("Path", "C:\\bin")
        .with(
            "SEL",
            vec!["my file.txt".to_owned(), "b c".to_owned(), "*.md".to_owned()],
        )
        .with("NONE", VarValue::Array(Vec::new()))
}

fn run(input: &str, platform: Platform, glob: &FakeGlob) -> Result<Vec<String>, ExpandError> {
    let vars = vars();
    let expander = Expander {
        platform,
        cwd: Path::new("/home/alice/work"),
        home: Path::new("/home/alice"),
        vars: &vars,
        glob,
    };
    let script = parse(input, platform).unwrap();
    let command = script.single_command().unwrap().unwrap();
    Ok(expander
        .command(command)?
        .into_iter()
        .map(|arg| arg.text)
        .collect())
}

fn ok(input: &str) -> (Vec<String>, Vec<String>) {
    let glob = FakeGlob::default()
        .with("*.txt", &["a.txt", "b.txt"])
        .with("[ab]*", &["a.txt", "b.txt"])
        .with("my dir/*.txt", &["my dir/c.txt"])
        .with("/home/alice/*.rs", &["/home/alice/x.rs"])
        .with("[[]x[]]/*.txt", &["[x]/y.txt"])
        .with("a[*]b*", &["a*bc"])
        .with("[{]a,b[}]*", &["{a,b}1"]);
    let args = run(input, Platform::Unix, &glob).unwrap_or_else(|e| panic!("{input:?}: {e}"));
    let calls = glob.calls.borrow().clone();
    (args, calls)
}

const CASES: &[(&str, &[&str], &[&str])] = &[
    ("ls", &["ls"], &[]),
    (
        "echo $HOME $PWD",
        &["echo", "/home/alice", "/home/alice/work"],
        &[],
    ),
    ("echo '$HOME'", &["echo", "$HOME"], &[]),
    ("echo \"$HOME\"/x", &["echo", "/home/alice/x"], &[]),
    ("echo $X", &["echo", "a b"], &[]),
    ("echo \"$X\"", &["echo", "a b"], &[]),
    ("echo $STAR", &["echo", "*.txt"], &[]),
    ("echo $EMPTY", &["echo", ""], &[]),
    ("echo ''", &["echo", ""], &[]),
    ("cd ~", &["cd", "/home/alice"], &[]),
    ("cd ~/docs", &["cd", "/home/alice/docs"], &[]),
    ("cd '~'", &["cd", "~"], &[]),
    ("cd ~user", &["cd", "~user"], &[]),
    ("cd \\~", &["cd", "~"], &[]),
    ("ls *.txt", &["ls", "a.txt", "b.txt"], &["*.txt"]),
    ("ls '*.txt'", &["ls", "*.txt"], &[]),
    ("ls \"*.txt\"", &["ls", "*.txt"], &[]),
    ("ls \\*.txt", &["ls", "*.txt"], &[]),
    ("ls [ab]*", &["ls", "a.txt", "b.txt"], &["[ab]*"]),
    ("ls \"my dir\"/*.txt", &["ls", "my dir/c.txt"], &["my dir/*.txt"]),
    ("ls \"a*b\"*", &["ls", "a*bc"], &["a[*]b*"]),
    ("ls ~/*.rs", &["ls", "/home/alice/x.rs"], &["/home/alice/*.rs"]),
    ("ls $D/*.txt", &["ls", "[x]/y.txt"], &["[[]x[]]/*.txt"]),
    ("ls {a,b}*", &["ls", "{a,b}1"], &["[{]a,b[}]*"]),
    ("ls [", &["ls", "["], &[]),
    ("ls a[b", &["ls", "a[b"], &[]),
    ("ls a]b", &["ls", "a]b"], &[]),
    ("ls $SEL", &["ls", "my file.txt", "b c", "*.md"], &[]),
    ("ls \"$SEL\"", &["ls", "my file.txt", "b c", "*.md"], &[]),
    ("ls pre$SEL", &["ls", "premy file.txt", "b c", "*.md"], &[]),
    ("ls $SEL.bak", &["ls", "my file.txt", "b c", "*.md.bak"], &[]),
    ("ls $NONE", &["ls"], &[]),
    ("ls x$NONE", &["ls", "x"], &[]),
    ("ls \"$NONE\"", &["ls"], &[]),
];

#[test]
fn expands_table() {
    for (input, args, calls) in CASES {
        let (got_args, got_calls) = ok(input);
        assert_eq!(got_args, *args, "args of {input:?}");
        assert_eq!(got_calls, *calls, "glob calls of {input:?}");
    }
}

#[test]
fn unbound_variable_points_at_the_variable() {
    let error = run("ls a/$NOPE/b", Platform::Unix, &FakeGlob::default()).unwrap_err();
    assert_eq!(error.kind, ExpandErrorKind::UnboundVariable("NOPE".to_owned()));
    assert_eq!(error.span, Span::new(5, 10));
    assert_eq!(error.to_string(), "unbound variable: $NOPE");
    assert_eq!(error.caret_line("ls a/$NOPE/b"), "     ^^^^^");
}

#[test]
fn no_match_is_an_error() {
    let error = run("rm *.none", Platform::Unix, &FakeGlob::default()).unwrap_err();
    assert_eq!(error.kind, ExpandErrorKind::NoMatch("*.none".to_owned()));
    assert_eq!(error.span, Span::new(3, 9));
    assert_eq!(
        error.render("rm *.none"),
        "no match: *.none\nrm *.none\n   ^^^^^^"
    );
}

#[test]
fn invalid_pattern_reports_the_reason() {
    let error = run("ls [z-a]", Platform::Unix, &FakeGlob::default()).unwrap_err();
    assert_eq!(
        error.kind,
        ExpandErrorKind::InvalidPattern {
            pattern: "[z-a]".to_owned(),
            reason: "broken".to_owned()
        }
    );
    assert_eq!(error.to_string(), "invalid pattern: [z-a]: broken");
    assert_eq!(
        run("ls bad[]", Platform::Unix, &FakeGlob::default()).unwrap(),
        ["ls", "bad[]"]
    );
}

#[test]
fn windows_env_names_are_case_insensitive() {
    let glob = FakeGlob::default();
    assert_eq!(
        run("echo $PATH", Platform::Windows, &glob).unwrap(),
        ["echo", "C:\\bin"]
    );
    assert!(matches!(
        run("echo $PATH", Platform::Unix, &glob).unwrap_err().kind,
        ExpandErrorKind::UnboundVariable(_)
    ));
}

#[test]
fn path_normalizes_without_expanding_a_literal_tilde() {
    let vars = Vars::default();
    let glob = FakeGlob::default();
    let expander = Expander {
        platform: Platform::Unix,
        cwd: Path::new("/home/alice/work"),
        home: Path::new("/home/alice"),
        vars: &vars,
        glob: &glob,
    };
    assert_eq!(expander.path("../a/./b"), PathBuf::from("/home/alice/a/b"));
    assert_eq!(expander.path("~"), PathBuf::from("/home/alice/work/~"));
    assert_eq!(expander.path("/tmp/x"), PathBuf::from("/tmp/x"));
}
