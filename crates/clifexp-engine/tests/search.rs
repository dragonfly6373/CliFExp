use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};

use assert_fs::TempDir;
use assert_fs::prelude::*;
use clifexp_engine::exec::{CommandOutcome, ExecContext, OutputLink, Status, execute};
use clifexp_engine::syntax::Platform;
use clifexp_platform::vfs::{LocalFs, VPath, VirtualFs};

fn tree() -> TempDir {
    let dir = TempDir::new().unwrap();
    dir.child("a.txt")
        .write_str("alpha\nbeta\nAlphabet soup\n")
        .unwrap();
    dir.child("b.md").write_str("# Title\nalpha beta\n").unwrap();
    dir.child("src/one.rs").write_str("fn alpha() {}\n").unwrap();
    dir.child("src/nested/two.rs")
        .write_str("let x = 1;\nlet alphabet = 2;\n")
        .unwrap();
    dir.child("big.bin").write_binary(&vec![b'x'; 3000]).unwrap();
    dir
}

fn context(dir: &Path) -> ExecContext {
    let mut ctx = ExecContext::new(Arc::new(LocalFs), VPath::local(dir), dir);
    ctx.platform = Platform::current();
    ctx
}

fn run(dir: &Path, line: &str) -> CommandOutcome {
    execute(line, &context(dir))
}

fn sep(text: &str) -> String {
    text.replace('/', &Platform::current().separator().to_string())
}

fn seps(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| sep(line)).collect()
}

#[test]
fn find_lists_everything_sorted_with_dot_prefix() {
    let dir = tree();
    let outcome = run(dir.path(), "find");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(
        outcome.stdout,
        seps(&[
            ".",
            "./a.txt",
            "./b.md",
            "./big.bin",
            "./src",
            "./src/nested",
            "./src/nested/two.rs",
            "./src/one.rs",
        ])
    );
    assert_eq!(
        outcome.links[1],
        OutputLink {
            line: 1,
            path: dir.path().join("a.txt"),
            line_number: None,
        }
    );
    assert_eq!(
        run(dir.path(), "find src -type f").stdout,
        seps(&["src/nested/two.rs", "src/one.rs"])
    );
}

#[test]
fn find_name_iname_and_both_option_spellings() {
    let dir = tree();
    dir.child("src/Upper.RS").touch().unwrap();
    assert_eq!(
        run(dir.path(), "find . -name '*.rs'").stdout,
        seps(&["./src/nested/two.rs", "./src/one.rs"])
    );
    assert_eq!(
        run(dir.path(), "find --name '*.rs'").stdout,
        run(dir.path(), "find . -name '*.rs'").stdout
    );
    assert_eq!(
        run(dir.path(), "find -iname '*.rs'").stdout,
        seps(&["./src/nested/two.rs", "./src/one.rs", "./src/Upper.RS"])
    );
    assert_eq!(
        run(dir.path(), "find -name '*.rs' -name 'o*'").stdout,
        seps(&["./src/one.rs"])
    );
    assert_eq!(run(dir.path(), "find -name .").stdout, vec!["."]);
}

#[test]
fn find_type_and_depth_limits() {
    let dir = tree();
    assert_eq!(
        run(dir.path(), "find -type d").stdout,
        seps(&[".", "./src", "./src/nested"])
    );
    assert_eq!(
        run(dir.path(), "find -maxdepth 1 -type f").stdout,
        seps(&["./a.txt", "./b.md", "./big.bin"])
    );
    assert_eq!(
        run(dir.path(), "find -mindepth 2").stdout,
        seps(&["./src/nested", "./src/nested/two.rs", "./src/one.rs"])
    );
    assert_eq!(run(dir.path(), "find -maxdepth 0").stdout, vec!["."]);
    let outcome = run(dir.path(), "find -type x");
    assert_eq!(outcome.status, Status::Err(2));
}

#[cfg(unix)]
#[test]
fn find_type_l_and_links_are_not_followed() {
    let dir = tree();
    std::os::unix::fs::symlink(dir.path().join("src"), dir.path().join("lnk")).unwrap();
    assert_eq!(run(dir.path(), "find -type l").stdout, vec!["./lnk"]);
    assert!(
        !run(dir.path(), "find")
            .stdout
            .iter()
            .any(|line| line.starts_with("./lnk/"))
    );
    assert_eq!(run(dir.path(), "find lnk").stdout, vec!["lnk"]);
}

#[test]
fn find_size_uses_gnu_units_and_rounding() {
    let dir = tree();
    dir.child("empty").touch().unwrap();
    assert_eq!(
        run(dir.path(), "find -type f -size +2k").stdout,
        seps(&["./big.bin"])
    );
    assert_eq!(
        run(dir.path(), "find -type f -size 3000c").stdout,
        seps(&["./big.bin"])
    );
    assert_eq!(
        run(dir.path(), "find -type f -size 3k").stdout,
        seps(&["./big.bin"])
    );
    assert_eq!(
        run(dir.path(), "find -type f -size 6").stdout,
        seps(&["./big.bin"])
    );
    assert_eq!(
        run(dir.path(), "find -type f -size -1k").stdout,
        seps(&["./empty"])
    );
    assert_eq!(run(dir.path(), "find -size +1M").stdout, Vec::<String>::new());
    let outcome = run(dir.path(), "find -size 10q");
    assert_eq!(outcome.status, Status::Err(2));
    assert_eq!(outcome.stderr[0], "find: invalid argument '10q' to -size");
}

#[test]
fn find_newer_compares_modification_times() {
    let dir = tree();
    let old = SystemTime::now() - Duration::from_secs(3600);
    for entry in ["a.txt", "b.md", "big.bin", "src/one.rs", "src/nested/two.rs"] {
        LocalFs
            .set_times(&dir.path().join(entry), Some(old), Some(old))
            .unwrap();
    }
    dir.child("ref").touch().unwrap();
    LocalFs
        .set_times(
            &dir.path().join("ref"),
            Some(old + Duration::from_secs(10)),
            Some(old + Duration::from_secs(10)),
        )
        .unwrap();
    dir.child("fresh.txt").touch().unwrap();
    assert_eq!(
        run(dir.path(), "find -type f -newer ref").stdout,
        seps(&["./fresh.txt"])
    );
    let outcome = run(dir.path(), "find -newer missing");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr[0], "find: missing: no such file or directory");
}

#[test]
fn find_gitignore_skips_ignored_paths_and_the_git_dir() {
    let dir = tree();
    dir.child(".git/HEAD").write_str("ref").unwrap();
    dir.child(".git/info/exclude").write_str("*.md\n").unwrap();
    dir.child(".gitignore").write_str("target/\n*.bin\n").unwrap();
    dir.child("target/out.o").touch().unwrap();
    dir.child("src/.gitignore").write_str("*.rs\n!one.rs\n").unwrap();
    let all = run(dir.path(), "find -type f").stdout;
    assert!(all.contains(&sep("./target/out.o")) && all.contains(&sep("./.git/HEAD")));
    assert_eq!(
        run(dir.path(), "find -type f --gitignore").stdout,
        seps(&["./.gitignore", "./a.txt", "./src/.gitignore", "./src/one.rs"])
    );
    assert_eq!(
        run(&dir.path().join("src"), "find nested -gitignore").stdout,
        seps(&["nested"])
    );
}

#[test]
fn find_reports_missing_operands_and_keeps_going() {
    let dir = tree();
    let outcome = run(dir.path(), "find nope src/one.rs");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["find: nope: no such file or directory"]);
    assert_eq!(outcome.stdout, seps(&["src/one.rs"]));
}

#[test]
fn find_unicode_names() {
    let dir = tree();
    dir.child("café/Ünïcode.txt").touch().unwrap();
    assert_eq!(
        run(dir.path(), "find -iname 'ünï*'").stdout,
        seps(&["./café/Ünïcode.txt"])
    );
}

#[test]
fn grep_single_file_has_no_name_prefix() {
    let dir = tree();
    let outcome = run(dir.path(), "grep alpha a.txt");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(outcome.stdout, vec!["alpha"]);
    assert_eq!(
        run(dir.path(), "grep -n -i alpha a.txt").stdout,
        vec!["1:alpha", "3:Alphabet soup"]
    );
    assert_eq!(
        run(dir.path(), "grep -n alpha a.txt").links,
        vec![OutputLink {
            line: 0,
            path: dir.path().join("a.txt"),
            line_number: Some(1),
        }]
    );
}

#[test]
fn grep_multiple_files_and_recursive_paths_are_relative() {
    let dir = tree();
    assert_eq!(
        run(dir.path(), "grep -n alpha a.txt b.md").stdout,
        vec!["a.txt:1:alpha", "b.md:2:alpha beta"]
    );
    let outcome = run(dir.path(), "grep -rn alpha");
    assert_eq!(
        outcome.stdout,
        seps(&[
            "a.txt:1:alpha",
            "b.md:2:alpha beta",
            "src/nested/two.rs:2:let alphabet = 2;",
            "src/one.rs:1:fn alpha() {}",
        ])
    );
    assert_eq!(outcome.links[2].path, dir.path().join("src/nested/two.rs"));
    assert_eq!(outcome.links[2].line_number, Some(2));
    assert_eq!(
        run(dir.path(), "grep -r alpha src").stdout,
        seps(&["src/nested/two.rs:let alphabet = 2;", "src/one.rs:fn alpha() {}"])
    );
    assert_eq!(
        run(dir.path(), "grep -rl alpha .").stdout,
        seps(&["./a.txt", "./b.md", "./src/nested/two.rs", "./src/one.rs"])
    );
}

#[test]
fn grep_invert_word_fixed_and_count() {
    let dir = tree();
    assert_eq!(
        run(dir.path(), "grep -v alpha a.txt").stdout,
        vec!["beta", "Alphabet soup"]
    );
    assert_eq!(run(dir.path(), "grep -w -i alpha a.txt").stdout, vec!["alpha"]);
    dir.child("re.txt").write_str("a.c\nabc\n(x)\n").unwrap();
    assert_eq!(run(dir.path(), "grep -F a.c re.txt").stdout, vec!["a.c"]);
    assert_eq!(run(dir.path(), "grep a.c re.txt").stdout, vec!["a.c", "abc"]);
    assert_eq!(run(dir.path(), "grep -E 'a.c' re.txt").stdout, vec!["a.c", "abc"]);
    assert_eq!(run(dir.path(), "grep -F '(x)' re.txt").stdout, vec!["(x)"]);
    assert_eq!(
        run(dir.path(), "grep -c alpha a.txt b.md").stdout,
        vec!["a.txt:1", "b.md:1"]
    );
    assert_eq!(run(dir.path(), "grep -ci alpha a.txt").stdout, vec!["2"]);
    assert_eq!(run(dir.path(), "grep -F -E x re.txt").status, Status::Err(2));
}

#[test]
fn grep_max_count_and_include_exclude() {
    let dir = tree();
    assert_eq!(run(dir.path(), "grep -m 1 -i alpha a.txt").stdout, vec!["alpha"]);
    assert_eq!(
        run(dir.path(), "grep -rl alpha --include '*.rs'").stdout,
        seps(&["src/nested/two.rs", "src/one.rs"])
    );
    assert_eq!(
        run(dir.path(), "grep -rl alpha --exclude '*.rs' --exclude '*.md'").stdout,
        vec!["a.txt"]
    );
    assert_eq!(
        run(dir.path(), "grep alpha a.txt b.md --include '*.md'").stdout,
        vec!["b.md:alpha beta"]
    );
}

#[test]
fn grep_skips_binary_files() {
    let dir = tree();
    dir.child("blob.dat")
        .write_binary(b"alpha\0\x01\x02alpha\n")
        .unwrap();
    let outcome = run(dir.path(), "grep -rl alpha");
    assert!(
        !outcome.stdout.contains(&"blob.dat".to_owned()),
        "{:?}",
        outcome.stdout
    );
    let outcome = run(dir.path(), "grep alpha blob.dat");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["grep: no match"]);
}

#[test]
fn grep_crlf_and_unicode_content() {
    let dir = tree();
    dir.child("crlf.txt")
        .write_str("one end\r\ntwo\r\nÉcole été\r\n")
        .unwrap();
    assert_eq!(
        run(dir.path(), "grep -n 'end$' crlf.txt").stdout,
        vec!["1:one end"]
    );
    assert_eq!(
        run(dir.path(), "grep -i 'école' crlf.txt").stdout,
        vec!["École été"]
    );
    assert_eq!(run(dir.path(), "grep -w été crlf.txt").stdout, vec!["École été"]);
    assert_eq!(run(dir.path(), "grep '^two$' crlf.txt").stdout, vec!["two"]);
}

#[test]
fn grep_no_match_and_errors() {
    let dir = tree();
    let outcome = run(dir.path(), "grep zzz a.txt");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["grep: no match"]);
    assert!(outcome.stdout.is_empty());

    let outcome = run(dir.path(), "grep alpha src");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["grep: src: is a directory"]);

    let outcome = run(dir.path(), "grep alpha");
    assert_eq!(outcome.status, Status::Err(2));
    assert!(outcome.stderr[0].starts_with("grep: missing file operand"));

    let outcome = run(dir.path(), "grep 'a(' a.txt");
    assert_eq!(outcome.status, Status::Err(2));
    assert!(
        outcome.stderr[0].starts_with("grep: invalid pattern:"),
        "{:?}",
        outcome.stderr
    );

    let outcome = run(dir.path(), "grep alpha nope a.txt");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["grep: nope: no such file or directory"]);
    assert_eq!(outcome.stdout, vec!["a.txt:alpha"]);
}

#[cfg(unix)]
#[test]
fn grep_recursive_does_not_follow_links_below_operands() {
    let dir = tree();
    let other = TempDir::new().unwrap();
    other.child("x.txt").write_str("alpha\n").unwrap();
    std::os::unix::fs::symlink(other.path(), dir.path().join("lnk")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("a.txt"), dir.path().join("a-link")).unwrap();
    let outcome = run(dir.path(), "grep -rl alpha");
    assert!(
        !outcome
            .stdout
            .iter()
            .any(|line| line.contains("lnk") || line.contains("a-link"))
    );
    assert_eq!(run(dir.path(), "grep -rl alpha lnk").stdout, seps(&["lnk/x.txt"]));
}

fn many_files(count: usize) -> TempDir {
    let dir = TempDir::new().unwrap();
    for index in 0..count {
        dir.child(format!("d{:02}/f{index:05}.txt", index % 50))
            .write_str(&format!("line one\nneedle {index}\nline three\n"))
            .unwrap();
    }
    dir
}

#[test]
fn grep_over_ten_thousand_files_completes_and_cancels_quickly() {
    let dir = many_files(10_000);
    let outcome = run(dir.path(), "grep -rc needle");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(outcome.stdout.len(), 10_000);
    assert!(outcome.stdout.iter().all(|line| line.ends_with(":1")));

    let ctx = context(dir.path());
    let flag = Arc::clone(&ctx.cancel);
    let worker = std::thread::spawn(move || {
        let outcome = execute("grep -rn needle", &ctx);
        (outcome, Instant::now())
    });
    std::thread::sleep(Duration::from_millis(5));
    let cancelled_at = Instant::now();
    flag.store(true, Ordering::Relaxed);
    let (outcome, finished_at) = worker.join().unwrap();
    assert_eq!(outcome.status, Status::Err(130));
    assert!(
        finished_at.saturating_duration_since(cancelled_at) < Duration::from_millis(100),
        "took {:?}",
        finished_at.saturating_duration_since(cancelled_at)
    );
}

#[test]
fn find_honors_cancellation() {
    let dir = many_files(2_000);
    let ctx = context(dir.path());
    ctx.cancel.store(true, Ordering::Relaxed);
    let outcome = execute("find", &ctx);
    assert_eq!(outcome.status, Status::Err(130));
}

#[test]
fn help_lists_single_dash_predicates() {
    let dir = tree();
    let outcome = run(dir.path(), "find --help");
    assert!(outcome.help);
    assert!(outcome.stdout.join("\n").contains("GNU single-dash forms"));
}
