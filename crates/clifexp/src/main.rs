mod cli;
mod event;
mod image;
mod state;
mod terminal;
mod ui;

use std::io::{self, Write as _};
use std::mem::ManuallyDrop;
use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use clifexp_engine as _;
use clifexp_platform as _;
use clifexp_render as _;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::{Frame, Terminal};

use crate::event::{AppEvent, Effect, EffectRegistry, TickThread, WorkerPool};
use crate::state::AppState;

fn main() -> ExitCode {
    let args = cli::Args::parse();
    match run(&args.start_dir()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            ExitCode::FAILURE
        }
    }
}

fn run(start_dir: &Path) -> io::Result<()> {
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

    // Graphics picker query (T045) runs here before the input thread starts.

    let result = run_ui(start_dir, &event_tx, &event_rx);
    drop(guard);
    result
}

fn run_ui(
    start_dir: &Path,
    event_tx: &crossbeam_channel::Sender<AppEvent>,
    event_rx: &crossbeam_channel::Receiver<AppEvent>,
) -> io::Result<()> {
    let mut term = ManuallyDrop::new(Terminal::new(CrosstermBackend::new(io::stdout()))?);
    term.draw(|frame| draw_placeholder(frame, start_dir))?;
    panic_if_requested();

    event::spawn_input_thread(event_tx.clone())?;
    let tick = TickThread::spawn(event_tx.clone(), event::TICK_INTERVAL)?;
    let registry = EffectRegistry::<Effect, AppEvent>::new();
    let pool = WorkerPool::new(event::default_worker_count(), registry, event_tx, |message| {
        AppEvent::WorkerError { message }
    })?;

    let mut app = AppState::new(start_dir.to_path_buf());

    let loop_result = event::run_event_loop(
        &mut app,
        event_rx,
        state::update,
        |effect| match effect {
            Effect::DecodeImage { .. } | Effect::Quit => {}
        },
        |s| s.dirty,
        |s| {
            term.draw(|frame| draw_placeholder(frame, start_dir))?;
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

fn draw_placeholder(frame: &mut Frame<'_>, start_dir: &Path) {
    let [_, middle, _] = Layout::vertical([Constraint::Fill(1), Constraint::Length(3), Constraint::Fill(1)])
        .areas(frame.area());
    let text = vec![
        Line::from(format!(
            "{} {}",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION")
        )),
        Line::from(format!("start directory: {}", start_dir.display())),
        Line::from("press q to quit"),
    ];
    frame.render_widget(Paragraph::new(text).alignment(Alignment::Center), middle);
}

fn panic_if_requested() {
    if cfg!(debug_assertions) && std::env::var_os("CLIFEXP_TEST_PANIC").is_some_and(|v| v == "1") {
        panic!("CLIFEXP_TEST_PANIC=1: forced panic after the first frame");
    }
}
