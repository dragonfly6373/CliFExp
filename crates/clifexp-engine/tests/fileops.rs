use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use assert_fs::TempDir;
use assert_fs::prelude::*;
use clifexp_engine::exec::{
    Choice, CommandOutcome, ExecContext, NoPrompter, PromptRequest, ScriptedPrompter, Status, execute,
};
use clifexp_engine::journal::{FsOp, NodeKind};
use clifexp_engine::syntax::Platform;
use clifexp_platform::meta::{EntryKind, Perms};
use clifexp_platform::vfs::{
    BackendId, LocalFs, ReadSeek, VDirEntry, VMetadata, VPath, VfsCaps, VirtualFs, WriteOpts,
};

#[derive(Default)]
struct Hooks {
    exdev: bool,
    cancel_after_read: Option<Arc<AtomicBool>>,
}

struct HookFs {
    inner: LocalFs,
    hooks: Hooks,
}

struct CancellingReader {
    inner: Box<dyn ReadSeek + Send>,
    flag: Arc<AtomicBool>,
}

impl Read for CancellingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.flag.store(true, Ordering::Relaxed);
        Ok(read)
    }
}

impl io::Seek for CancellingReader {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl VirtualFs for HookFs {
    fn id(&self) -> BackendId {
        self.inner.id()
    }
    fn capabilities(&self) -> VfsCaps {
        self.inner.capabilities()
    }
    fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>> {
        self.inner.read_dir(p)
    }
    fn metadata(&self, p: &Path) -> io::Result<VMetadata> {
        self.inner.metadata(p)
    }
    fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata> {
        self.inner.symlink_metadata(p)
    }
    fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>> {
        let inner = self.inner.open_read(p)?;
        Ok(match &self.hooks.cancel_after_read {
            Some(flag) => Box::new(CancellingReader {
                inner,
                flag: Arc::clone(flag),
            }),
            None => inner,
        })
    }
    fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn Write + Send>> {
        self.inner.create_write(p, opts)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let is_part = from.to_string_lossy().ends_with(".clifexp-part");
        if self.hooks.exdev && !is_part {
            return Err(io::Error::from(io::ErrorKind::CrossesDevices));
        }
        self.inner.rename(from, to)
    }
    fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64> {
        self.inner.copy_file(from, to, progress)
    }
    fn remove_file(&self, p: &Path) -> io::Result<()> {
        self.inner.remove_file(p)
    }
    fn remove_dir(&self, p: &Path) -> io::Result<()> {
        self.inner.remove_dir(p)
    }
    fn create_dir(&self, p: &Path) -> io::Result<()> {
        self.inner.create_dir(p)
    }
    fn set_times(&self, p: &Path, atime: Option<SystemTime>, mtime: Option<SystemTime>) -> io::Result<()> {
        self.inner.set_times(p, atime, mtime)
    }
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        self.inner.canonicalize(p)
    }
    fn symlink(&self, target: &Path, link: &Path) -> io::Result<()> {
        self.inner.symlink(target, link)
    }
    fn set_permissions(&self, p: &Path, perms: &Perms) -> io::Result<()> {
        self.inner.set_permissions(p, perms)
    }
}

fn tree() -> TempDir {
    let dir = TempDir::new().unwrap();
    dir.child("a.txt").write_str("alpha").unwrap();
    dir.child("b.txt").write_str("bravo").unwrap();
    dir.child("src/one.txt").write_str("1").unwrap();
    dir.child("src/nested/two.txt").write_str("22").unwrap();
    dir.child("dst").create_dir_all().unwrap();
    dir
}

fn ctx_with(dir: &Path, fs: Arc<dyn VirtualFs>, answers: &[Choice]) -> (ExecContext, Arc<ScriptedPrompter>) {
    let prompter = Arc::new(ScriptedPrompter::new(answers.iter().copied()));
    let mut ctx = ExecContext::new(fs, VPath::local(dir), dir);
    ctx.platform = Platform::current();
    ctx.prompter = prompter.clone();
    (ctx, prompter)
}

fn run(dir: &Path, line: &str) -> CommandOutcome {
    let (mut ctx, _) = ctx_with(dir, Arc::new(LocalFs), &[]);
    ctx.prompter = Arc::new(NoPrompter);
    execute(line, &ctx)
}

fn run_answering(dir: &Path, line: &str, answers: &[Choice]) -> (CommandOutcome, Vec<PromptRequest>) {
    let (ctx, prompter) = ctx_with(dir, Arc::new(LocalFs), answers);
    let outcome = execute(line, &ctx);
    (outcome, prompter.asked())
}

fn read(path: &Path) -> String {
    let mut text = String::new();
    LocalFs
        .open_read(path)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn exists(path: &Path) -> bool {
    LocalFs.symlink_metadata(path).is_ok()
}

fn ops(outcome: &CommandOutcome) -> Vec<FsOp> {
    outcome.journal.as_ref().map_or_default(|tx| tx.ops.clone())
}

#[test]
fn cp_file_to_file_dir_and_multiple_into_dir() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "cp a.txt c.txt");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(read(&root.join("c.txt")), "alpha");
    assert_eq!(
        ops(&outcome),
        vec![FsOp::Copy {
            from: root.join("a.txt"),
            to: root.join("c.txt")
        }]
    );

    let outcome = run(root, "cp -v a.txt dst");
    assert_eq!(read(&root.join("dst/a.txt")), "alpha");
    assert_eq!(
        outcome.stdout,
        vec![format!(
            "'a.txt' -> '{}'",
            root.join("dst").join("a.txt").display()
        )]
    );

    let outcome = run(root, "cp -f a.txt b.txt dst/");
    assert_eq!(ops(&outcome).len(), 2);
    assert_eq!(read(&root.join("dst/b.txt")), "bravo");

    let outcome = run(root, "cp a.txt b.txt c.txt");
    assert_eq!(outcome.stderr, vec!["cp: target 'c.txt' is not a directory"]);
    let outcome = run(root, "cp a.txt");
    assert_eq!(
        outcome.stderr[0],
        "cp: missing destination file operand after 'a.txt'"
    );
    assert_eq!(outcome.status, Status::Err(2));
    assert!(!root.join(".c.txt.clifexp-part").exists());
}

#[test]
fn cp_directories_need_r_and_copy_trees() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "cp src dst");
    assert_eq!(
        outcome.stderr,
        vec!["cp: -r not specified; omitting directory 'src'"]
    );
    assert_eq!(outcome.status, Status::Err(1));
    assert!(outcome.journal.is_none());

    let outcome = run(root, "cp -r src copy");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(read(&root.join("copy/nested/two.txt")), "22");
    assert_eq!(
        ops(&outcome),
        vec![FsOp::Copy {
            from: root.join("src"),
            to: root.join("copy")
        }]
    );
    let outcome = run(root, "cp -R src dst");
    assert_eq!(read(&root.join("dst/src/one.txt")), "1");
    assert_eq!(outcome.status, Status::Ok);
    let outcome = run(root, "cp -r src src/nested");
    assert!(
        outcome.stderr[0].starts_with("cp: cannot copy a directory, 'src', into itself"),
        "{:?}",
        outcome.stderr
    );
    assert_eq!(
        run(root, "cp a.txt ./a.txt").stderr[0],
        format!(
            "cp: 'a.txt' and '{}' are the same file",
            root.join("a.txt").display()
        )
    );
}

#[cfg(unix)]
#[test]
fn cp_r_copies_symlinks_as_links() {
    let dir = tree();
    let root = dir.path();
    std::os::unix::fs::symlink("one.txt", root.join("src/link")).unwrap();
    let _ = run(root, "cp -r src copy");
    let meta = LocalFs.symlink_metadata(&root.join("copy/link")).unwrap();
    assert!(matches!(meta.kind, EntryKind::Link { .. }));
    assert_eq!(meta.link_target, Some(PathBuf::from("one.txt")));
    let _ = run(root, "cp src/link plain");
    assert!(matches!(
        LocalFs.symlink_metadata(&root.join("plain")).unwrap().kind,
        EntryKind::File
    ));
}

#[test]
fn cp_conflicts_follow_n_f_and_prompt_answers() {
    let dir = tree();
    let root = dir.path();
    let (outcome, asked) = run_answering(root, "cp -n a.txt b.txt", &[]);
    assert!(asked.is_empty());
    assert_eq!(read(&root.join("b.txt")), "bravo");
    assert!(outcome.journal.is_none());

    let (_, asked) = run_answering(root, "cp -f a.txt b.txt", &[]);
    assert!(asked.is_empty());
    assert_eq!(read(&root.join("b.txt")), "alpha");

    dir.child("b.txt").write_str("bravo").unwrap();
    let (_, asked) = run_answering(root, "cp a.txt b.txt", &[Choice::No]);
    assert_eq!(
        asked,
        vec![PromptRequest::with_all(
            "overwrite 'b.txt'?".replace("b.txt", &root.join("b.txt").display().to_string())
        )]
    );
    assert_eq!(read(&root.join("b.txt")), "bravo");
    let (_, asked) = run_answering(root, "cp -i a.txt b.txt", &[Choice::Yes]);
    assert_eq!(asked.len(), 1);
    assert_eq!(read(&root.join("b.txt")), "alpha");

    for name in ["a.txt", "b.txt"] {
        dir.child(format!("dst/{name}")).write_str("old").unwrap();
    }
    let (outcome, asked) = run_answering(root, "cp a.txt b.txt dst", &[Choice::All]);
    assert_eq!(asked.len(), 1);
    assert_eq!(ops(&outcome).len(), 2);
    assert_eq!(read(&root.join("dst/b.txt")), "alpha");

    let (outcome, asked) = run_answering(root, "cp a.txt b.txt dst", &[Choice::Cancel]);
    assert_eq!(asked.len(), 1);
    assert_eq!(outcome.status, Status::Err(130));
    assert_eq!(outcome.stderr, vec!["cp: cancelled"]);

    let outcome = run(root, "cp a.txt b.txt dst");
    assert!(outcome.journal.is_none(), "no prompter means no overwrite");
}

#[test]
fn cp_p_preserves_mtime() {
    let dir = tree();
    let root = dir.path();
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    LocalFs
        .set_times(&root.join("a.txt"), Some(old), Some(old))
        .unwrap();
    let _ = run(root, "cp -p a.txt kept.txt");
    let _ = run(root, "cp a.txt fresh.txt");
    assert_eq!(LocalFs.metadata(&root.join("kept.txt")).unwrap().mtime, Some(old));
    assert_ne!(
        LocalFs.metadata(&root.join("fresh.txt")).unwrap().mtime,
        Some(old)
    );
}

#[test]
fn cancel_mid_copy_leaves_no_partial_file() {
    let dir = tree();
    let root = dir.path();
    dir.child("big.bin")
        .write_binary(&vec![7u8; 3 * 1024 * 1024])
        .unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let fs = HookFs {
        inner: LocalFs,
        hooks: Hooks {
            cancel_after_read: Some(Arc::clone(&flag)),
            ..Hooks::default()
        },
    };
    let (mut ctx, _) = ctx_with(root, Arc::new(fs), &[]);
    ctx.cancel = flag;
    let outcome = execute("cp big.bin copy.bin", &ctx);
    assert_eq!(outcome.status, Status::Err(130));
    assert_eq!(outcome.stderr, vec!["cp: cancelled"]);
    assert!(!exists(&root.join("copy.bin")));
    assert!(!exists(&root.join(".copy.bin.clifexp-part")));
    assert!(outcome.journal.is_none());
}

#[test]
fn mv_renames_moves_into_dirs_and_prompts() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "mv a.txt renamed.txt");
    assert_eq!(read(&root.join("renamed.txt")), "alpha");
    assert!(!exists(&root.join("a.txt")));
    assert_eq!(
        ops(&outcome),
        vec![FsOp::Move {
            from: root.join("a.txt"),
            to: root.join("renamed.txt")
        }]
    );

    let outcome = run(root, "mv -v renamed.txt src dst");
    assert!(exists(&root.join("dst/src/nested/two.txt")));
    assert_eq!(ops(&outcome).len(), 2);
    assert!(outcome.stdout[0].starts_with("renamed 'renamed.txt' -> "));

    dir.child("x.txt").write_str("x").unwrap();
    let (outcome, asked) = run_answering(root, "mv x.txt b.txt", &[Choice::No]);
    assert_eq!(asked.len(), 1);
    assert!(outcome.journal.is_none());
    assert_eq!(read(&root.join("b.txt")), "bravo");
    let (_, asked) = run_answering(root, "mv -f x.txt b.txt", &[]);
    assert!(asked.is_empty());
    assert_eq!(read(&root.join("b.txt")), "x");

    let outcome = run(root, "mv dst dst/src");
    assert!(outcome.stderr[0].starts_with("mv: cannot move 'dst' to a subdirectory of itself"));
    let outcome = run(root, "mv nope z");
    assert_eq!(outcome.stderr, vec!["mv: nope: no such file or directory"]);
    dir.child("plain.txt").write_str("p").unwrap();
    let outcome = run(root, "mv plain.txt dst/src/nested/two.txt/..");
    assert_eq!(outcome.status, Status::Ok);
}

#[test]
fn mv_falls_back_to_copy_and_delete_across_devices() {
    let dir = tree();
    let root = dir.path();
    let fs = HookFs {
        inner: LocalFs,
        hooks: Hooks {
            exdev: true,
            ..Hooks::default()
        },
    };
    let (ctx, _) = ctx_with(root, Arc::new(fs), &[]);
    let outcome = execute("mv a.txt src dst", &ctx);
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert_eq!(read(&root.join("dst/a.txt")), "alpha");
    assert_eq!(read(&root.join("dst/src/nested/two.txt")), "22");
    assert!(!exists(&root.join("a.txt")));
    assert!(!exists(&root.join("src")));
    assert_eq!(
        ops(&outcome),
        vec![
            FsOp::Move {
                from: root.join("a.txt"),
                to: root.join("dst").join("a.txt")
            },
            FsOp::Move {
                from: root.join("src"),
                to: root.join("dst").join("src")
            },
        ]
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn mv_case_only_rename() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "mv a.txt A.txt");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    let names: Vec<String> = LocalFs.read_dir(root).unwrap().map(|e| e.unwrap().name).collect();
    assert!(
        names.contains(&"A.txt".to_owned()) && !names.contains(&"a.txt".to_owned()),
        "{names:?}"
    );
}

#[test]
fn mkdir_creates_parents_and_journals_each_directory() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "mkdir new");
    assert!(root.join("new").is_dir());
    assert_eq!(
        ops(&outcome),
        vec![FsOp::Create {
            path: root.join("new"),
            kind: NodeKind::Dir
        }]
    );
    assert_eq!(run(root, "mkdir new").stderr, vec!["mkdir: new: file exists"]);
    assert_eq!(
        run(root, "mkdir x/y").stderr,
        vec!["mkdir: x/y: no such file or directory"]
    );

    let outcome = run(root, "mkdir -pv x/y/z new");
    assert!(root.join("x/y/z").is_dir());
    assert_eq!(
        ops(&outcome),
        ["x", "x/y", "x/y/z"]
            .map(|p| FsOp::Create {
                path: root.join(p),
                kind: NodeKind::Dir
            })
            .to_vec()
    );
    assert_eq!(outcome.stdout.len(), 3);
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(
        run(root, "mkdir -p a.txt/sub").stderr,
        vec!["mkdir: a.txt/sub: not a directory"]
    );
    assert_eq!(run(root, "mkdir").stderr[0], "mkdir: missing operand");
}

#[cfg(windows)]
#[test]
fn mkdir_and_touch_hide_dot_names_on_windows() {
    use std::os::windows::fs::MetadataExt as _;
    let dir = tree();
    let _ = run(dir.path(), "mkdir .cfg");
    let _ = run(dir.path(), "touch .env");
    for name in [".cfg", ".env"] {
        let attrs = std::fs::metadata(dir.path().join(name))
            .unwrap()
            .file_attributes();
        assert_ne!(attrs & 0x2, 0, "{name}");
    }
}

#[test]
fn touch_creates_updates_and_respects_c() {
    let dir = tree();
    let root = dir.path();
    let outcome = run(root, "touch new.txt");
    assert!(exists(&root.join("new.txt")));
    assert_eq!(
        ops(&outcome),
        vec![FsOp::Create {
            path: root.join("new.txt"),
            kind: NodeKind::File
        }]
    );

    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    LocalFs
        .set_times(&root.join("a.txt"), Some(old), Some(old))
        .unwrap();
    LocalFs
        .set_times(&root.join("src"), Some(old), Some(old))
        .unwrap();
    let outcome = run(root, "touch a.txt src");
    assert_eq!(outcome.status, Status::Ok, "{:?}", outcome.stderr);
    assert!(outcome.journal.is_none());
    assert!(LocalFs.metadata(&root.join("a.txt")).unwrap().mtime.unwrap() > old);
    assert!(LocalFs.metadata(&root.join("src")).unwrap().mtime.unwrap() > old);
    assert_eq!(outcome.effects, vec![clifexp_engine::exec::UiEffect::Reload]);

    let outcome = run(root, "touch -c ghost.txt");
    assert!(!exists(&root.join("ghost.txt")));
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(
        run(root, "touch no/dir.txt").stderr,
        vec!["touch: no/dir.txt: no such file or directory"]
    );
}
