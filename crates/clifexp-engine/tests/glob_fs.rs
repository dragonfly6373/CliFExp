use std::path::Path;

use assert_fs::TempDir;
use assert_fs::prelude::*;
use clifexp_engine::expand::{ExpandErrorKind, Expander, FsGlob, Vars};
use clifexp_engine::syntax::{Platform, parse, quote};
use clifexp_platform::vfs::LocalFs;

fn tree() -> TempDir {
    let dir = TempDir::new().unwrap();
    for file in [
        "a.txt",
        "b.txt",
        "c.md",
        "D.TXT",
        ".hidden.txt",
        "src/main.rs",
        "src/lib/mod.rs",
        "src/.git/x.rs",
    ] {
        dir.child(file).touch().unwrap();
    }
    dir.child("docs").create_dir_all().unwrap();
    dir
}

fn expand(dir: &Path, input: &str, platform: Platform) -> Result<Vec<String>, ExpandErrorKind> {
    let fs = LocalFs;
    let glob = FsGlob::new(&fs);
    let vars = Vars::default();
    let expander = Expander {
        platform,
        cwd: dir,
        home: dir,
        vars: &vars,
        glob: &glob,
    };
    let script = parse(input, platform).unwrap();
    let command = script.single_command().unwrap().unwrap();
    expander
        .command(command)
        .map(|args| args.into_iter().skip(1).map(|arg| arg.text).collect())
        .map_err(|error| error.kind)
}

fn unix(dir: &Path, input: &str) -> Vec<String> {
    expand(dir, input, Platform::Unix).unwrap_or_else(|e| panic!("{input:?}: {e:?}"))
}

#[cfg(unix)]
#[test]
fn globs_against_a_real_directory() {
    let dir = tree();
    let dir = dir.path();
    assert_eq!(unix(dir, "ls *.txt"), ["a.txt", "b.txt"]);
    assert_eq!(unix(dir, "ls .*.txt"), [".hidden.txt"]);
    assert_eq!(unix(dir, "ls [ab]*"), ["a.txt", "b.txt"]);
    assert_eq!(unix(dir, "ls ?.md"), ["c.md"]);
    assert_eq!(unix(dir, "ls **/*.rs"), ["src/lib/mod.rs", "src/main.rs"]);
    assert_eq!(unix(dir, "ls src/**/*.rs"), ["src/lib/mod.rs", "src/main.rs"]);
    assert_eq!(unix(dir, "ls */"), ["docs/", "src/"]);
    assert_eq!(unix(dir, "ls src/*"), ["src/lib", "src/main.rs"]);
    assert_eq!(
        expand(dir, "ls */mod.rs", Platform::Unix),
        Err(ExpandErrorKind::NoMatch("*/mod.rs".to_owned()))
    );
    assert_eq!(unix(dir, "ls */lib/mod.rs"), ["src/lib/mod.rs"]);
    assert_eq!(unix(dir, "ls ./*.md"), ["./c.md"]);
    assert_eq!(
        unix(dir, "ls **"),
        [
            "D.TXT",
            "a.txt",
            "b.txt",
            "c.md",
            "docs",
            "src",
            "src/lib",
            "src/lib/mod.rs",
            "src/main.rs"
        ]
    );
}

#[cfg(unix)]
#[test]
fn absolute_and_quoted_prefixes_keep_their_form() {
    let dir = tree();
    let root = dir.path().to_string_lossy().into_owned();
    let input = format!("ls {}/*.md", quote(&root));
    assert_eq!(unix(dir.path(), &input), [format!("{root}/c.md")]);
    dir.child("my dir/x.txt").touch().unwrap();
    assert_eq!(unix(dir.path(), "ls 'my dir'/*.txt"), ["my dir/x.txt"]);
}

#[test]
fn no_match_follows_failglob() {
    let dir = tree();
    assert_eq!(
        expand(dir.path(), "rm *.none", Platform::Unix),
        Err(ExpandErrorKind::NoMatch("*.none".to_owned()))
    );
    assert_eq!(
        expand(dir.path(), "rm missing/*.txt", Platform::Unix),
        Err(ExpandErrorKind::NoMatch("missing/*.txt".to_owned()))
    );
    assert_eq!(
        expand(dir.path(), "rm a.txt/*", Platform::Unix),
        Err(ExpandErrorKind::NoMatch("a.txt/*".to_owned()))
    );
}

#[test]
fn invalid_range_is_reported() {
    let dir = tree();
    assert!(matches!(
        expand(dir.path(), "ls [z-a]", Platform::Unix),
        Err(ExpandErrorKind::InvalidPattern { pattern, .. }) if pattern == "[z-a]"
    ));
}

#[cfg(unix)]
#[test]
fn macos_matching_is_case_insensitive() {
    let dir = tree();
    let found = expand(dir.path(), "ls *.txt", Platform::MacOs).unwrap();
    assert_eq!(found, ["D.TXT", "a.txt", "b.txt"]);
    let found = expand(dir.path(), "ls *.TXT", Platform::Unix).unwrap();
    assert_eq!(found, ["D.TXT"]);
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn native_matching_is_case_insensitive() {
    let dir = tree();
    let found = expand(dir.path(), "ls *.txt", Platform::current()).unwrap();
    assert_eq!(found, ["D.TXT", "a.txt", "b.txt"]);
    let found = expand(dir.path(), "ls SRC/*.RS", Platform::current()).unwrap();
    assert_eq!(found, ["SRC/main.rs"]);
}

#[cfg(windows)]
#[test]
fn windows_backslash_patterns() {
    let dir = tree();
    let found = expand(dir.path(), r"ls src\*.rs", Platform::Windows).unwrap();
    assert_eq!(found, [r"src\main.rs"]);
    let found = expand(dir.path(), r"ls src\**\*.rs", Platform::Windows).unwrap();
    assert_eq!(found, [r"src\lib\mod.rs", r"src\main.rs"]);
}
