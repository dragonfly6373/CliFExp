use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clifexp_core::command::RunCommandHandler;
use clifexp_core::event::{AppEvent, CancelToken, Effect, EffectHandler};
use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
use clifexp_core::state::{AppState, update};
use clifexp_engine::exec::Choice;
use clifexp_platform::config::{DeleteMode, TrashFallback};
use clifexp_platform::meta::{Entry, EntryKind};
use clifexp_platform::trash::{TrashBackend, TrashedItem};
use clifexp_platform::vfs::VfsRegistry;

struct FakeTrash {
    bin: Option<PathBuf>,
    calls: Mutex<Vec<PathBuf>>,
}

impl TrashBackend for FakeTrash {
    fn trash(&self, path: &Path) -> io::Result<TrashedItem> {
        let mut calls = self.calls.lock().unwrap();
        calls.push(path.to_path_buf());
        let bin = self.bin.as_ref().ok_or_else(|| io::Error::other("no trash"))?;
        std::fs::rename(path, bin.join(path.file_name().unwrap()))?;
        Ok(TrashedItem {
            id: format!("item-{}", calls.len()),
        })
    }
}

fn entry(path: &Path, kind: EntryKind) -> Entry {
    Entry {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        path: path.to_path_buf(),
        kind,
        size: Some(1),
        mtime: None,
        perms: None,
        is_hidden: false,
        link_target: None,
        error: None,
    }
}

struct Setup {
    dir: tempfile::TempDir,
    state: AppState,
}

fn setup(mode: DeleteMode, fallback: TrashFallback) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("report.txt"), "report").unwrap();
    std::fs::create_dir_all(root.join("folder/inner")).unwrap();
    std::fs::write(root.join("folder/inner/deep.txt"), "deep").unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let mut state = AppState::new(root.clone());
    state.windows_supported = true;
    state.config.file.general.delete_mode = mode;
    state.config.file.general.trash_fallback = fallback;
    state.config.home_dir = Some(root.clone());
    state.explorer.entries = vec![
        entry(&root.join("report.txt"), EntryKind::File),
        entry(&root.join("folder"), EntryKind::Dir),
    ];
    Setup { dir, state }
}

fn delete_key() -> AppEvent {
    AppEvent::Key(KeyInput::new(KeyCode::Delete, KeyModifiers::NONE))
}

fn run_effect(effects: Vec<Effect>, trash: Arc<FakeTrash>, answers: &[Choice]) -> (Vec<String>, usize) {
    let effect = effects.into_iter().next().expect("a command effect");
    let handler = RunCommandHandler::new(Arc::new(VfsRegistry::with_local())).with_trash(trash);
    let (tx, rx) = crossbeam_channel::unbounded();
    let cancel = CancelToken::new();
    let worker = std::thread::spawn({
        let tx = tx.clone();
        move || handler.handle(&effect, &cancel, &tx)
    });
    let mut asked = 0;
    let mut answers = answers.iter();
    let stderr = loop {
        match rx.recv_timeout(Duration::from_secs(10)).expect("worker event") {
            AppEvent::ConfirmRequest { reply, .. } => {
                asked += 1;
                reply.send(answers.next().copied().unwrap_or(Choice::No));
            }
            AppEvent::CommandDone { outcome, .. } => break outcome.stderr,
            _ => {}
        }
    };
    worker.join().unwrap();
    (stderr, asked)
}

#[test]
fn permanent_delete_mode_still_sends_a_file_and_a_folder_to_the_trash_backend() {
    let mut setup = setup(DeleteMode::Permanent, TrashFallback::Prompt);
    let root = setup.state.explorer.cwd.path.clone();
    let bin = root.join("bin");
    let trash = Arc::new(FakeTrash {
        bin: Some(bin.clone()),
        calls: Mutex::default(),
    });

    let effects = update(&mut setup.state, delete_key());
    let (stderr, asked) = run_effect(effects, Arc::clone(&trash), &[]);
    assert!(stderr.is_empty(), "{stderr:?}");
    assert_eq!(asked, 0);
    assert!(!root.join("report.txt").exists());
    assert_eq!(std::fs::read_to_string(bin.join("report.txt")).unwrap(), "report");

    setup.state.explorer.cursor = 1;
    let effects = update(&mut setup.state, delete_key());
    let (stderr, asked) = run_effect(effects, Arc::clone(&trash), &[]);
    assert!(stderr.is_empty(), "{stderr:?}");
    assert_eq!(asked, 0);
    assert!(!root.join("folder").exists());
    assert_eq!(
        std::fs::read_to_string(bin.join("folder/inner/deep.txt")).unwrap(),
        "deep"
    );
    assert_eq!(
        *trash.calls.lock().unwrap(),
        vec![root.join("report.txt"), root.join("folder")]
    );
    drop(setup.dir);
}

#[test]
fn trash_unavailable_with_prompt_fallback_asks_and_no_keeps_the_file() {
    let mut setup = setup(DeleteMode::Permanent, TrashFallback::Prompt);
    let root = setup.state.explorer.cwd.path.clone();
    let trash = Arc::new(FakeTrash {
        bin: None,
        calls: Mutex::default(),
    });
    let effects = update(&mut setup.state, delete_key());
    let (stderr, asked) = run_effect(effects, Arc::clone(&trash), &[Choice::No]);
    assert!(stderr.is_empty(), "{stderr:?}");
    assert_eq!(asked, 1);
    assert_eq!(trash.calls.lock().unwrap().len(), 1);
    assert_eq!(
        std::fs::read_to_string(root.join("report.txt")).unwrap(),
        "report"
    );
}
