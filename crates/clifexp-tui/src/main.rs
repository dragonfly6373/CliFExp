mod cli;
mod image;

use std::io::{self, Write as _};
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use clifexp_core::event::{
    self, AppEvent, CancelToken, ClassifyOpenHandler, Effect, EffectRegistry, LoadDirHandler,
    LoadGitStatusHandler, TickThread, WorkerPool,
};
use clifexp_core::preview::LoadPreviewHandler;
use clifexp_core::state::{self, AppState};
use clifexp_engine as _;
use clifexp_platform::config::{self, LoadOutcome};
use clifexp_platform::vfs::VfsRegistry;
use clifexp_render as _;
use clifexp_tui::{input, terminal, ui};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

fn main() -> ExitCode {
    let args = cli::Args::parse();
    if args.print_default_config {
        if let Err(err) = io::stdout().write_all(config::DEFAULT_CONFIG_TOML.as_bytes()) {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    let loaded_config = config::load(args.config.as_deref());
    match run(&args.start_dir(), loaded_config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            ExitCode::FAILURE
        }
    }
}

fn run(start_dir: &Path, loaded_config: LoadOutcome) -> io::Result<()> {
    terminal::install_panic_hook();

    let (event_tx, event_rx) = crossbeam_channel::unbounded::<AppEvent>();
    terminal::spawn_quit_listener({
        let tx = event_tx.clone();
        move || {
            let _ = tx.send(AppEvent::QuitSignal);
        }
    })?;

    let guard = terminal::TerminalGuard::enter()
        .map_err(|err| io::Error::new(err.kind(), format!("cannot start the UI: {err}")))?;

    let result = run_ui(start_dir, loaded_config, &event_tx, &event_rx);
    drop(guard);
    result
}

fn run_ui(
    start_dir: &Path,
    loaded_config: LoadOutcome,
    event_tx: &crossbeam_channel::Sender<AppEvent>,
    event_rx: &crossbeam_channel::Receiver<AppEvent>,
) -> io::Result<()> {
    let mut app = AppState::new(start_dir.to_path_buf());
    app.apply_loaded_config(loaded_config);
    app.config.no_color = ui::no_color_from_env();
    app.config.home_dir = home_dir_from_env();

    let mut term = ManuallyDrop::new(Terminal::new(CrosstermBackend::new(io::stdout()))?);
    if let Ok(size) = term.size() {
        app.viewport_size = (size.width, size.height);
    }
    term.draw(|frame| ui::draw(&app, frame))?;
    panic_if_requested();

    input::spawn_input_thread(event_tx.clone())?;
    let tick = TickThread::spawn(event_tx.clone(), event::TICK_INTERVAL)?;
    let vfs = Arc::new(VfsRegistry::with_local());
    let git_handler = LoadGitStatusHandler::new(Arc::clone(&vfs));
    let git_cache = git_handler.cache();
    let mut registry = EffectRegistry::<Effect, AppEvent>::new();
    registry.register(LoadDirHandler::new(Arc::clone(&vfs)));
    registry.register(git_handler);
    registry.register(LoadPreviewHandler::new(Arc::clone(&vfs)));
    registry.register(ClassifyOpenHandler::new(Arc::clone(&vfs)));
    registry.register_fn(|effect: &Effect, _cancel, _tx| matches!(effect, Effect::RunCommand(_)));
    let pool = WorkerPool::new(event::default_worker_count(), registry, event_tx, |message| {
        AppEvent::WorkerError { message }
    })?;

    let initial_cwd = app.explorer.cwd.clone();
    app.explorer.pending_git_refresh = true;
    pool.submit(app.explorer.request_load(initial_cwd, None));
    let mut active_preview_cancel: Option<CancelToken> = None;
    let mut active_git_cancel: Option<CancelToken> = None;
    let mut active_open_cancel: Option<CancelToken> = None;

    let loop_result = event::run_event_loop(
        &mut app,
        event_rx,
        |s, ev| {
            let effects = state::update(s, ev);
            tick.set_fast(s.needs_short_tick());
            effects
        },
        |effect| match effect {
            Effect::DecodeImage { .. } | Effect::RenderDoc { .. } | Effect::Quit => {}
            Effect::LoadPreview { .. } => {
                if let Some(prev) = active_preview_cancel.take() {
                    prev.cancel();
                }
                active_preview_cancel = Some(pool.submit(effect));
            }
            Effect::LoadGitStatus { .. } => {
                if let Some(prev) = active_git_cancel.take() {
                    prev.cancel();
                }
                active_git_cancel = Some(pool.submit(effect));
            }
            Effect::ClassifyOpen { .. } => {
                if let Some(prev) = active_open_cancel.take() {
                    prev.cancel();
                }
                active_open_cancel = Some(pool.submit(effect));
            }
            Effect::RunCommand(_) => {
                git_cache.invalidate_all();
                pool.submit(effect);
            }
            Effect::LoadDir { .. } => {
                pool.submit(effect);
            }
        },
        |s| s.dirty,
        |s| {
            term.draw(|frame| ui::draw(s, frame))?;
            s.dirty = false;
            Ok(())
        },
        |s| s.should_quit,
    );

    tick.stop();
    pool.shutdown();

    loop_result?;
    if let Some(msg) = app.fatal_error {
        return Err(io::Error::other(msg));
    }
    Ok(())
}

fn home_dir_from_env() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn panic_if_requested() {
    if cfg!(debug_assertions) && std::env::var_os("CLIFEXP_TEST_PANIC").is_some_and(|v| v == "1") {
        panic!("CLIFEXP_TEST_PANIC=1: forced panic after the first frame");
    }
}
