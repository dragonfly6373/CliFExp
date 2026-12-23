use std::path::{Path, PathBuf};
use std::sync::Arc;

use assert_fs::TempDir;
use assert_fs::prelude::*;
use clifexp_engine::exec::{CommandOutcome, ExecContext, Status, UiEffect, execute};
use clifexp_engine::syntax::Platform;
use clifexp_platform::vfs::{LocalFs, VPath};

fn tree() -> TempDir {
    let dir = TempDir::new().unwrap();
    dir.child("a.txt").write_str("hello").unwrap();
    dir.child("B.md").write_binary(&[0u8; 2048]).unwrap();
    dir.child(".hidden").write_str("x").unwrap();
    dir.child("sub/inner.txt").write_str("abc").unwrap();
    dir.child("sub/.dot").write_str("").unwrap();
    dir.child("d1/d2/d3/d4/deep.txt").touch().unwrap();
    dir
}

fn ctx(dir: &Path) -> ExecContext {
    let mut ctx = ExecContext::new(Arc::new(LocalFs), VPath::local(dir), dir.join("sub"));
    ctx.platform = Platform::current();
    ctx
}

fn run(dir: &Path, line: &str) -> CommandOutcome {
    execute(line, &ctx(dir))
}

#[test]
fn pwd_prints_the_cwd() {
    let dir = tree();
    let outcome = run(dir.path(), "pwd");
    assert_eq!(outcome.stdout, vec![dir.path().display().to_string()]);
    assert_eq!(run(dir.path(), "pwd x").status, Status::Err(2));
}

#[test]
fn cd_targets_home_relative_and_previous_dirs() {
    let dir = tree();
    let root = dir.path();
    assert_eq!(
        run(root, "cd").effects,
        vec![UiEffect::ChangeDir(root.join("sub"))]
    );
    let outcome = run(root, "cd d1/d2/../d2");
    assert_eq!(
        outcome.effects,
        vec![UiEffect::ChangeDir(root.join("d1").join("d2"))]
    );
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        run(root, "cd ~").effects,
        vec![UiEffect::ChangeDir(root.join("sub"))]
    );

    let mut with_old = ctx(root);
    with_old.oldpwd = Some(root.join("d1"));
    let outcome = execute("cd -", &with_old);
    assert_eq!(outcome.stdout, vec![root.join("d1").display().to_string()]);
    assert_eq!(outcome.effects, vec![UiEffect::ChangeDir(root.join("d1"))]);
    let outcome = run(root, "cd -");
    assert_eq!(outcome.stderr, vec!["cd: OLDPWD not set"]);
    assert_eq!(outcome.status, Status::Err(1));
}

#[test]
fn cd_errors_follow_the_spec() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "cd a.txt");
    assert_eq!(outcome.stderr, vec!["cd: a.txt: not a directory"]);
    assert!(outcome.effects.is_empty());
    assert_eq!(
        run(root, "cd nope").stderr,
        vec!["cd: nope: no such file or directory"]
    );
    assert_eq!(run(root, "cd a b").stderr[0], "cd: extra operand 'b'");
}

#[cfg(unix)]
#[test]
fn cd_and_ls_report_permission_denied() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tree();
    let locked = dir.child("locked");
    locked.create_dir_all().unwrap();
    std::fs::set_permissions(locked.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
    if clifexp_platform::vfs::VirtualFs::read_dir(&LocalFs, locked.path()).is_ok() {
        return;
    }
    assert_eq!(
        run(dir.path(), "cd locked").stderr,
        vec!["cd: locked: permission denied"]
    );
    let outcome = run(dir.path(), "ls locked sub");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["ls: locked: permission denied"]);
    assert!(outcome.stdout.contains(&"sub:".to_owned()));
    std::fs::set_permissions(locked.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn ls_without_list_flags_drives_the_explorer_like_cd() {
    let dir = tree();
    let root = dir.path();
    assert_eq!(run(root, "ls").effects, vec![UiEffect::Reload]);
    assert_eq!(run(root, "ls .").effects, vec![UiEffect::Reload]);
    assert_eq!(run(root, "ls -a").effects, vec![UiEffect::SetShowHidden(true)]);
    let mut shown = ctx(root);
    shown.show_hidden = true;
    assert_eq!(
        execute("ls -a", &shown).effects,
        vec![UiEffect::SetShowHidden(false)]
    );

    let outcome = run(root, "ls sub");
    assert_eq!(outcome.status, Status::Ok);
    assert!(outcome.stdout.is_empty());
    assert_eq!(outcome.effects, vec![UiEffect::ChangeDir(root.join("sub"))]);
    assert_eq!(
        run(root, "ls -a d1").effects,
        vec![
            UiEffect::SetShowHidden(true),
            UiEffect::ChangeDir(root.join("d1"))
        ]
    );

    let outcome = run(root, "ls nope");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["ls: nope: no such file or directory"]);
    assert!(outcome.effects.is_empty());

    let outcome = run(root, "ls a.txt");
    assert_eq!(outcome.stdout, vec!["a.txt"]);
    assert!(outcome.effects.is_empty());
}

#[test]
fn ls_lists_paths_files_first_then_directories() {
    let dir = tree();
    let root = dir.path();
    assert_eq!(run(root, "ls -1 sub").stdout, vec!["inner.txt"]);
    assert_eq!(run(root, "ls -1a sub").stdout, vec![".dot", "inner.txt"]);
    assert_eq!(run(root, "ls -1").stdout, vec!["a.txt", "B.md", "d1", "sub"]);
    assert_eq!(run(root, "ls -1 .").stdout, vec!["a.txt", "B.md", "d1", "sub"]);
    assert_eq!(
        run(root, "ls sub a.txt d1").stdout,
        vec!["a.txt", "", "sub:", "inner.txt", "", "d1:", "d2"]
    );
    assert_eq!(run(root, "ls *.txt").stdout, vec!["a.txt"]);
}

#[test]
fn ls_long_aligns_columns_and_formats_sizes() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "ls -l");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(outcome.stdout.len(), 4);
    let name_columns: Vec<usize> = outcome
        .stdout
        .iter()
        .map(|line| line.rfind(' ').unwrap())
        .collect();
    assert!(
        name_columns.windows(2).all(|w| w[0] == w[1]),
        "{:?}",
        outcome.stdout
    );
    let b = outcome
        .stdout
        .iter()
        .find(|line| line.ends_with(" B.md"))
        .unwrap();
    assert!(b.contains(" 2048 "), "{b}");
    let a = outcome
        .stdout
        .iter()
        .find(|line| line.ends_with(" a.txt"))
        .unwrap();
    assert!(a.contains("    5 "), "{a}");
    let human = run(root, "ls -lh B.md");
    assert!(human.stdout[0].contains(" 2.0K "), "{:?}", human.stdout);
    let date = human.stdout[0].split_whitespace().nth(2).unwrap();
    assert_eq!(date.len(), 10);
    assert_eq!(&date[4..5], "-");
}

#[cfg(unix)]
#[test]
fn ls_long_shows_symlink_targets() {
    let dir = tree();
    std::os::unix::fs::symlink("a.txt", dir.path().join("link")).unwrap();
    let outcome = run(dir.path(), "ls -l link");
    assert!(
        outcome.stdout[0].ends_with("link -> a.txt"),
        "{:?}",
        outcome.stdout
    );
    assert!(outcome.stdout[0].starts_with('l'));
}

#[test]
fn ls_recursive_stops_after_three_levels() {
    let dir = tree();
    let outcome = run(dir.path(), "ls -R d1");
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        outcome.stdout,
        vec![
            "d1:".to_owned(),
            "d2".to_owned(),
            String::new(),
            format!("d1{sep}d2:"),
            "d3".to_owned(),
            String::new(),
            format!("d1{sep}d2{sep}d3:"),
            "d4".to_owned(),
            String::new(),
            format!("d1{sep}d2{sep}d3{sep}d4:"),
            "deep.txt".to_owned(),
        ]
    );
    let all = run(dir.path(), "ls -R");
    assert_eq!(all.stdout[0], ".:");
    assert!(!all.stdout.iter().any(|line| line.contains("deep.txt")));
}

#[test]
fn ls_reports_missing_operands_and_keeps_going() {
    let dir = tree();
    let outcome = run(dir.path(), "ls nope sub");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["ls: nope: no such file or directory"]);
    assert_eq!(outcome.stdout, vec!["sub:", "inner.txt"]);
    assert_eq!(run(dir.path(), "ls -z").stderr[0], "ls: invalid option -- 'z'");
}

#[cfg(windows)]
#[test]
fn cd_reaches_the_drive_root_both_ways() {
    let dir = tree();
    let drive = dir.path().to_string_lossy().chars().next().unwrap();
    let root = PathBuf::from(format!("{drive}:\\"));
    for line in [
        format!("cd {drive}:\\"),
        format!("cd /{}/", drive.to_ascii_lowercase()),
    ] {
        assert_eq!(
            run(dir.path(), &line).effects,
            vec![UiEffect::ChangeDir(root.clone())],
            "{line}"
        );
    }
}

#[test]
fn registry_lists_the_navigation_builtins() {
    let registry = clifexp_engine::builtins::Registry::standard();
    for name in ["cd", "pwd", "ls"] {
        assert!(registry.lookup(name).is_some(), "{name}");
    }
    let _ = PathBuf::new();
}
