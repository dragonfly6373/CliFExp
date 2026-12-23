use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use assert_fs::TempDir;
use assert_fs::prelude::*;
use clifexp_engine::builtins::{Protected, protection};
use clifexp_engine::exec::{
    Choice, CommandOutcome, ExecContext, PromptRequest, ScriptedPrompter, Status, execute,
};
use clifexp_engine::journal::{FsOp, TrashItemId};
use clifexp_engine::syntax::Platform;
use clifexp_platform::config::{DeleteMode, TrashFallback};
use clifexp_platform::trash::{TrashBackend, TrashedItem};
use clifexp_platform::vfs::{
    BackendId, LocalFs, MemFs, ReadSeek, VDirEntry, VMetadata, VPath, VfsCaps, VirtualFs, WriteOpts,
};

#[derive(Default)]
struct FakeTrash {
    bin: Option<PathBuf>,
    calls: Mutex<Vec<PathBuf>>,
    cancel_on_call: Option<Arc<AtomicBool>>,
}

impl FakeTrash {
    fn into(bin: &Path) -> Self {
        Self {
            bin: Some(bin.to_path_buf()),
            ..Self::default()
        }
    }

    fn failing() -> Self {
        Self::default()
    }

    fn calls(&self) -> Vec<PathBuf> {
        self.calls.lock().unwrap().clone()
    }
}

impl TrashBackend for FakeTrash {
    fn trash(&self, path: &Path) -> io::Result<TrashedItem> {
        let mut calls = self.calls.lock().unwrap();
        calls.push(path.to_path_buf());
        if let Some(flag) = &self.cancel_on_call {
            flag.store(true, Ordering::Relaxed);
        }
        let bin = self
            .bin
            .as_ref()
            .ok_or_else(|| io::Error::other("no trash directory"))?;
        LocalFs.rename(path, &bin.join(path.file_name().unwrap()))?;
        Ok(TrashedItem {
            id: format!("item-{}", calls.len()),
        })
    }
}

#[derive(Default)]
struct SafeFs {
    mutations: AtomicUsize,
}

impl SafeFs {
    fn refuse(&self) -> io::Result<()> {
        self.mutations.fetch_add(1, Ordering::Relaxed);
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
}

impl VirtualFs for SafeFs {
    fn id(&self) -> BackendId {
        BackendId::Local
    }
    fn capabilities(&self) -> VfsCaps {
        LocalFs.capabilities()
    }
    fn read_dir(&self, _p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>> {
        Ok(Box::new(std::iter::empty()))
    }
    fn metadata(&self, p: &Path) -> io::Result<VMetadata> {
        LocalFs.metadata(p)
    }
    fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata> {
        LocalFs.symlink_metadata(p)
    }
    fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>> {
        LocalFs.open_read(p)
    }
    fn create_write(&self, _p: &Path, _opts: WriteOpts) -> io::Result<Box<dyn Write + Send>> {
        self.refuse().map(|()| unreachable!())
    }
    fn rename(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        self.refuse()
    }
    fn copy_file(&self, _from: &Path, _to: &Path, _progress: &dyn Fn(u64)) -> io::Result<u64> {
        self.refuse().map(|()| 0)
    }
    fn remove_file(&self, _p: &Path) -> io::Result<()> {
        self.refuse()
    }
    fn remove_dir(&self, _p: &Path) -> io::Result<()> {
        self.refuse()
    }
    fn create_dir(&self, _p: &Path) -> io::Result<()> {
        self.refuse()
    }
    fn set_times(&self, _p: &Path, _a: Option<SystemTime>, _m: Option<SystemTime>) -> io::Result<()> {
        self.refuse()
    }
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        LocalFs.canonicalize(p)
    }
}

struct Setup {
    dir: TempDir,
    work: PathBuf,
    bin: PathBuf,
}

fn setup() -> Setup {
    let dir = TempDir::new().unwrap();
    dir.child("work/a.txt").write_str("alpha").unwrap();
    dir.child("work/b.txt").write_str("bravo").unwrap();
    dir.child("work/src/one.txt").write_str("1").unwrap();
    dir.child("work/src/nested/two.txt").write_str("22").unwrap();
    dir.child("bin").create_dir_all().unwrap();
    let work = dir.path().join("work");
    let bin = dir.path().join("bin");
    Setup { dir, work, bin }
}

struct Run {
    outcome: CommandOutcome,
    asked: Vec<PromptRequest>,
}

fn context(
    cwd: &Path,
    fs: Arc<dyn VirtualFs>,
    trash: Arc<FakeTrash>,
    answers: &[Choice],
) -> (ExecContext, Arc<ScriptedPrompter>) {
    let prompter = Arc::new(ScriptedPrompter::new(answers.iter().copied()));
    let mut ctx = ExecContext::new(fs, VPath::local(cwd), cwd.parent().unwrap());
    ctx.platform = Platform::current();
    ctx.prompter = prompter.clone();
    ctx.trash = trash;
    (ctx, prompter)
}

fn run_with(ctx: &ExecContext, prompter: &ScriptedPrompter, line: &str) -> Run {
    Run {
        outcome: execute(line, ctx),
        asked: prompter.asked(),
    }
}

fn rm_in(setup: &Setup, trash: &Arc<FakeTrash>, line: &str, answers: &[Choice]) -> Run {
    let (ctx, prompter) = context(&setup.work, Arc::new(LocalFs), Arc::clone(trash), answers);
    run_with(&ctx, &prompter, line)
}

fn run_config(
    setup: &Setup,
    trash: &Arc<FakeTrash>,
    line: &str,
    answers: &[Choice],
    fallback: TrashFallback,
    mode: DeleteMode,
) -> Run {
    let (mut ctx, prompter) = context(&setup.work, Arc::new(LocalFs), Arc::clone(trash), answers);
    ctx.config.trash_fallback = fallback;
    ctx.config.delete_mode = mode;
    run_with(&ctx, &prompter, line)
}

fn ops(outcome: &CommandOutcome) -> Vec<FsOp> {
    outcome
        .journal
        .as_ref()
        .map_or_else(Vec::new, |tx| tx.ops.clone())
}

fn permanent(path: PathBuf) -> FsOp {
    FsOp::DeletePermanent { path }
}

#[test]
fn trashes_files_and_trees_through_the_backend() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let run = rm_in(&s, &trash, "rm -v a.txt", &[]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert_eq!(run.outcome.stdout, vec!["trashed 'a.txt'"]);
    assert!(run.asked.is_empty());
    assert!(!s.work.join("a.txt").exists());
    assert!(s.bin.join("a.txt").exists());
    assert_eq!(
        ops(&run.outcome),
        vec![FsOp::Trash {
            original: s.work.join("a.txt"),
            trash_id: TrashItemId("item-1".to_owned()),
        }]
    );

    let run = rm_in(&s, &trash, "rm -r src", &[]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(s.bin.join("src/nested/two.txt").exists());
    assert!(
        matches!(ops(&run.outcome).as_slice(), [FsOp::Trash { original, .. }] if *original == s.work.join("src"))
    );
    assert_eq!(trash.calls(), vec![s.work.join("a.txt"), s.work.join("src")]);
}

#[test]
fn a_directory_without_r_is_an_error_in_every_mode() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    for line in ["rm src", "rm -f src", "rm --permanent src"] {
        let run = rm_in(&s, &trash, line, &[]);
        assert_eq!(run.outcome.status, Status::Err(1), "{line}");
        assert_eq!(run.outcome.stderr, vec!["rm: src: is a directory"], "{line}");
        assert!(s.work.join("src/one.txt").exists());
    }
    assert!(trash.calls().is_empty());
}

#[test]
fn permanent_deletes_a_file_without_asking() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let run = rm_in(&s, &trash, "rm --permanent -v a.txt", &[]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert_eq!(run.outcome.stdout, vec!["removed 'a.txt'"]);
    assert!(run.asked.is_empty());
    assert!(!s.work.join("a.txt").exists());
    assert_eq!(ops(&run.outcome), vec![permanent(s.work.join("a.txt"))]);
    assert!(trash.calls().is_empty());
}

#[test]
fn force_deletes_permanently_without_prompt_or_trash() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let run = rm_in(&s, &trash, "rm -f a.txt missing.txt", &[]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(run.outcome.stderr.is_empty());
    assert_eq!(ops(&run.outcome), vec![permanent(s.work.join("a.txt"))]);

    let run = rm_in(&s, &trash, "rm -rfv src", &[]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert_eq!(run.outcome.stdout, vec!["removed directory 'src'"]);
    assert!(!s.work.join("src").exists());
    assert_eq!(ops(&run.outcome), vec![permanent(s.work.join("src"))]);

    let run = run_config(
        &s,
        &trash,
        "rm -rf b.txt",
        &[],
        TrashFallback::Prompt,
        DeleteMode::Permanent,
    );
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(!s.work.join("b.txt").exists());

    assert!(rm_in(&s, &trash, "rm -f", &[]).outcome.status.is_ok());
    assert!(trash.calls().is_empty());
    for line in ["rm -f a.txt", "rm -rf src"] {
        assert!(rm_in(&s, &trash, line, &[]).asked.is_empty(), "{line}");
    }
}

#[test]
fn missing_operands_and_missing_files_are_errors_without_force() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let run = rm_in(&s, &trash, "rm", &[]);
    assert_eq!(run.outcome.status, Status::Err(2));
    assert_eq!(run.outcome.stderr[0], "rm: missing operand");
    let run = rm_in(&s, &trash, "rm nope.txt a.txt", &[]);
    assert_eq!(run.outcome.status, Status::Err(1));
    assert_eq!(
        run.outcome.stderr,
        vec!["rm: nope.txt: no such file or directory"]
    );
    assert!(s.bin.join("a.txt").exists());
}

#[test]
fn trash_fallback_prompt_asks_with_the_adr_text_and_keeps_on_no() {
    let s = setup();
    let trash = Arc::new(FakeTrash::failing());
    let run = rm_in(&s, &trash, "rm a.txt", &[Choice::No]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert_eq!(
        run.asked,
        vec![PromptRequest::yes_no(
            "Trash unavailable on this filesystem. Permanently delete a.txt?"
        )]
    );
    assert!(s.work.join("a.txt").exists());
    assert!(run.outcome.journal.is_none());

    let run = rm_in(&s, &trash, "rm a.txt", &[Choice::Yes]);
    assert!(!s.work.join("a.txt").exists());
    assert_eq!(ops(&run.outcome), vec![permanent(s.work.join("a.txt"))]);
    assert!(run.outcome.warnings.is_empty());

    let run = rm_in(&s, &trash, "rm -r b.txt src", &[Choice::Cancel]);
    assert_eq!(run.outcome.status, Status::Err(130));
    assert!(run.asked[0].allow_all);
    assert!(s.work.join("b.txt").exists() && s.work.join("src").exists());

    let run = rm_in(&s, &trash, "rm -r b.txt src", &[Choice::All]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert_eq!(run.asked.len(), 1);
    assert!(!s.work.join("b.txt").exists() && !s.work.join("src").exists());
    assert_eq!(trash.calls().len(), 5);
}

#[test]
fn trash_fallback_permanent_deletes_with_a_warning() {
    let s = setup();
    let trash = Arc::new(FakeTrash::failing());
    let run = run_config(
        &s,
        &trash,
        "rm a.txt",
        &[],
        TrashFallback::Permanent,
        DeleteMode::Trash,
    );
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(run.asked.is_empty());
    assert!(!s.work.join("a.txt").exists());
    assert_eq!(
        run.outcome.warnings,
        vec!["rm: trash unavailable; permanently deleted 'a.txt'"]
    );
    assert_eq!(ops(&run.outcome), vec![permanent(s.work.join("a.txt"))]);
}

#[test]
fn trash_fallback_error_deletes_nothing() {
    let s = setup();
    let trash = Arc::new(FakeTrash::failing());
    let run = run_config(
        &s,
        &trash,
        "rm a.txt b.txt",
        &[],
        TrashFallback::Error,
        DeleteMode::Trash,
    );
    assert_eq!(run.outcome.status, Status::Err(1));
    assert_eq!(
        run.outcome.stderr,
        vec!["rm: a.txt: trash unavailable", "rm: b.txt: trash unavailable"]
    );
    assert!(run.asked.is_empty());
    assert!(s.work.join("a.txt").exists() && s.work.join("b.txt").exists());
    assert!(run.outcome.journal.is_none());
}

#[test]
fn a_backend_without_trash_capability_never_calls_the_trash() {
    let fs = Arc::new(MemFs::new());
    fs.create_dir(Path::new("/w")).unwrap();
    drop(
        fs.create_write(Path::new("/w/a.txt"), WriteOpts::default())
            .unwrap(),
    );
    let trash = Arc::new(FakeTrash::failing());
    let (mut ctx, prompter) = context(Path::new("/w"), fs.clone(), Arc::clone(&trash), &[Choice::Yes]);
    ctx.home = PathBuf::from("/home");
    let run = run_with(&ctx, &prompter, "rm a.txt");
    assert_eq!(run.outcome.status, Status::Ok);
    assert_eq!(run.asked.len(), 1);
    assert!(fs.symlink_metadata(Path::new("/w/a.txt")).is_err());
    assert!(trash.calls().is_empty());
}

#[test]
fn trash_flag_wins_over_force_and_permanent_mode() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let run = rm_in(&s, &trash, "rm --trash -f a.txt", &[]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(s.bin.join("a.txt").exists());
    let run = run_config(
        &s,
        &trash,
        "rm --trash b.txt",
        &[],
        TrashFallback::Prompt,
        DeleteMode::Permanent,
    );
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(s.bin.join("b.txt").exists());
    assert_eq!(trash.calls().len(), 2);

    let run = rm_in(&s, &trash, "rm --trash --permanent x", &[]);
    assert_eq!(run.outcome.status, Status::Err(2));
}

#[test]
fn permanent_recursive_delete_without_force_asks() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let run = rm_in(&s, &trash, "rm -r --permanent src", &[Choice::No]);
    assert_eq!(
        run.asked,
        vec![PromptRequest::yes_no(
            "Permanently delete 'src' and everything in it?"
        )]
    );
    assert!(s.work.join("src").exists());

    let run = rm_in(&s, &trash, "rm -r --permanent src", &[Choice::Yes]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(!s.work.join("src").exists());
    assert_eq!(ops(&run.outcome), vec![permanent(s.work.join("src"))]);

    s.dir.child("work/d1/x").touch().unwrap();
    let run = run_config(
        &s,
        &trash,
        "rm -r d1 a.txt",
        &[Choice::Yes],
        TrashFallback::Prompt,
        DeleteMode::Permanent,
    );
    assert_eq!(run.asked.len(), 1);
    assert!(run.asked[0].allow_all);
    assert!(!s.work.join("d1").exists() && !s.work.join("a.txt").exists());
    assert!(trash.calls().is_empty());
}

#[test]
fn guards_refuse_home_cwd_and_its_ancestors_even_with_force() {
    let s = setup();
    s.dir.child("work/deep/er").create_dir_all().unwrap();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let cwd = s.work.join("deep/er");
    let (mut ctx, prompter) = context(&cwd, Arc::new(LocalFs), Arc::clone(&trash), &[]);
    ctx.home = s.work.clone();
    let cases = [
        ("rm -rf ~", "it is the home directory"),
        ("rm -rf ..", "it contains the current directory"),
        ("rm -rf ../..", "it is the home directory"),
        ("rm -rf .", "it is the current directory"),
        (
            "rm -r --permanent ../../deep",
            "it contains the current directory",
        ),
        ("rm -r ../../../work", "it is the home directory"),
    ];
    for (line, reason) in cases {
        let run = run_with(&ctx, &prompter, line);
        assert_eq!(run.outcome.status, Status::Err(1), "{line}");
        assert!(
            run.outcome.stderr[0].contains(reason),
            "{line}: {:?}",
            run.outcome.stderr
        );
        assert!(run.outcome.stderr[0].contains("--no-preserve-root"), "{line}");
    }
    assert!(prompter.asked().is_empty());
    assert!(trash.calls().is_empty());
    assert!(cwd.exists() && s.work.join("a.txt").exists());

    let run = run_with(&ctx, &prompter, "rm -rf --no-preserve-root ..");
    assert_eq!(run.outcome.status, Status::Ok, "{:?}", run.outcome.stderr);
    assert!(!s.work.join("deep").exists());
}

#[cfg(unix)]
#[test]
fn guards_see_through_symlinked_aliases_but_remove_links_themselves() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    std::os::unix::fs::symlink(&s.work, s.dir.path().join("alias")).unwrap();
    let (ctx, prompter) = context(&s.work.join("src"), Arc::new(LocalFs), Arc::clone(&trash), &[]);
    let run = run_with(
        &ctx,
        &prompter,
        &format!("rm -rf {}/alias/src", s.dir.path().display()),
    );
    assert_eq!(run.outcome.status, Status::Err(1));
    assert!(run.outcome.stderr[0].contains("it is the current directory"));

    let run = run_with(
        &ctx,
        &prompter,
        &format!("rm -f {}/alias", s.dir.path().display()),
    );
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(!s.dir.path().join("alias").exists());
    assert!(s.work.join("a.txt").exists());
}

#[test]
fn the_root_is_refused_even_with_force() {
    let fs = Arc::new(SafeFs::default());
    let trash = Arc::new(FakeTrash::failing());
    let root = if cfg!(windows) {
        PathBuf::from(r"C:\")
    } else {
        PathBuf::from("/")
    };
    let s = setup();
    let (ctx, prompter) = context(&s.work, fs.clone(), Arc::clone(&trash), &[]);
    for line in ["rm -rf /", "rm -rf --trash /", "rm -r /..", "rm -rf /."] {
        let line = if cfg!(windows) {
            line.replace('/', r"C:\")
        } else {
            line.to_owned()
        };
        let run = run_with(&ctx, &prompter, &line);
        assert_eq!(run.outcome.status, Status::Err(1), "{line}");
        assert!(
            run.outcome.stderr[0].contains("it is a root directory"),
            "{line}: {:?}",
            run.outcome.stderr
        );
    }
    assert_eq!(fs.mutations.load(Ordering::Relaxed), 0);
    assert!(trash.calls().is_empty());
    assert!(prompter.asked().is_empty());
    assert!(root.exists());
}

#[test]
fn protection_rules_for_unix_and_windows_paths() {
    let unix = |p: &str| {
        protection(
            Path::new(p),
            Path::new("/home/me"),
            Path::new("/home/me/w/x"),
            Platform::Unix,
        )
    };
    assert_eq!(unix("/"), Some(Protected::Root));
    assert_eq!(unix("/home/me"), Some(Protected::Home));
    assert_eq!(unix("/home/me/"), Some(Protected::Home));
    assert_eq!(unix("/home"), Some(Protected::CwdAncestor));
    assert_eq!(unix("/home/me/w"), Some(Protected::CwdAncestor));
    assert_eq!(unix("/home/me/w/x"), Some(Protected::Cwd));
    assert_eq!(unix("/home/me/w/x/y"), None);
    assert_eq!(unix("/home/me/w/xy"), None);
    assert_eq!(unix("/home/Me"), None);
    let mac = protection(
        Path::new("/Users/Me"),
        Path::new("/Users/me"),
        Path::new("/tmp"),
        Platform::MacOs,
    );
    assert_eq!(mac, Some(Protected::Home));

    let win = |p: &str| {
        protection(
            Path::new(p),
            Path::new(r"C:\Users\Me"),
            Path::new(r"C:\Users\Me\work"),
            Platform::Windows,
        )
    };
    assert_eq!(win(r"C:\"), Some(Protected::Root));
    assert_eq!(win("c:/"), Some(Protected::Root));
    assert_eq!(win(r"D:\"), Some(Protected::Root));
    assert_eq!(win(r"\\?\C:\"), Some(Protected::Root));
    assert_eq!(win(r"\\server\share\"), Some(Protected::Root));
    assert_eq!(win(r"\\?\UNC\server\share"), Some(Protected::Root));
    assert_eq!(win(r"\\server\share\dir"), None);
    assert_eq!(win(r"c:\users\me"), Some(Protected::Home));
    assert_eq!(win(r"C:\Users"), Some(Protected::CwdAncestor));
    assert_eq!(win(r"C:\USERS\ME\WORK"), Some(Protected::Cwd));
    assert_eq!(win(r"C:\Users\Me\work\a"), None);
    assert_eq!(win(r"D:\Users\Me"), None);
}

#[test]
fn cancellation_stops_before_the_next_operand_and_keeps_the_journal() {
    let s = setup();
    let flag = Arc::new(AtomicBool::new(false));
    let trash = Arc::new(FakeTrash {
        bin: Some(s.bin.clone()),
        cancel_on_call: Some(Arc::clone(&flag)),
        ..FakeTrash::default()
    });
    let (mut ctx, prompter) = context(&s.work, Arc::new(LocalFs), Arc::clone(&trash), &[]);
    ctx.cancel = flag;
    let run = run_with(&ctx, &prompter, "rm a.txt b.txt");
    assert_eq!(run.outcome.status, Status::Err(130));
    assert!(s.bin.join("a.txt").exists());
    assert!(s.work.join("b.txt").exists());
    assert_eq!(ops(&run.outcome).len(), 1);
}

#[cfg(unix)]
#[test]
fn a_link_to_a_directory_is_removed_without_r_and_its_target_kept() {
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    std::os::unix::fs::symlink(s.work.join("src"), s.work.join("link")).unwrap();
    let run = rm_in(&s, &trash, "rm --permanent link", &[]);
    assert_eq!(run.outcome.status, Status::Ok);
    assert!(s.work.join("link").symlink_metadata().is_err());
    assert!(s.work.join("src/one.txt").exists());
}

#[cfg(unix)]
#[test]
fn a_partial_permanent_delete_reports_errors_and_is_not_journaled() {
    use std::os::unix::fs::PermissionsExt;
    let s = setup();
    let trash = Arc::new(FakeTrash::into(&s.bin));
    let locked = s.work.join("src/nested");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    if LocalFs
        .create_write(&locked.join("probe"), WriteOpts::default())
        .is_ok()
    {
        return;
    }
    let run = rm_in(&s, &trash, "rm -rf src", &[]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(run.outcome.status, Status::Err(1));
    assert!(
        run.outcome.stderr[0].contains("permission denied"),
        "{:?}",
        run.outcome.stderr
    );
    assert!(run.outcome.journal.is_none());
    assert!(
        run.outcome
            .effects
            .contains(&clifexp_engine::exec::UiEffect::Reload)
    );
    assert!(!s.work.join("src/one.txt").exists());
    assert!(s.work.join("src/nested/two.txt").exists());
}

#[test]
fn help_states_that_force_is_permanent() {
    let s = setup();
    let trash = Arc::new(FakeTrash::failing());
    let run = rm_in(&s, &trash, "rm --help", &[]);
    assert!(run.outcome.help);
    let text = run.outcome.stdout.join("\n");
    assert!(
        text.contains("-f bypasses the trash and deletes permanently"),
        "{text}"
    );
    assert!(text.contains("--no-preserve-root"));
}
