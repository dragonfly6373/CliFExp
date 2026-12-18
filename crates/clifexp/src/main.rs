//! clifexp: a keyboard-only terminal file explorer.
//!
//! This binary owns the terminal, the application state and the update loop (specs/architecture.md §2–§4).
//! Only this crate may depend on `ratatui` and `crossterm` (adr/0002).

mod app;
mod cli;
mod event;
mod image;
mod terminal;
mod ui;

use std::io::{self, Write as _};
use std::mem::ManuallyDrop;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use clap::Parser;
// Dependency edges declared by adr/0002 ahead of their first use (Phase 1+). Remove each line once the crate is used.
use clifexp_engine as _;
use clifexp_platform as _;
use clifexp_render as _;
use crossterm::event::{self as term_event, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::{Frame, Terminal};

fn main() -> ExitCode {
    let args = cli::Args::parse();
    // Errors are returned, never `process::exit`ed, so the guard inside `run` always drops (architecture.md §4).
    match run(&args.start_dir()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            // Not `eprintln!`, which panics if stderr is gone (a hung-up terminal).
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            ExitCode::FAILURE
        }
    }
}

fn run(start_dir: &Path) -> io::Result<()> {
    // Before entering, so a panic at any later point restores the terminal (architecture.md §4 step 2).
    terminal::install_panic_hook();

    let quit = Arc::new(AtomicBool::new(false));
    terminal::spawn_quit_listener({
        let quit = Arc::clone(&quit);
        move || quit.store(true, Ordering::Relaxed)
    })?;

    let guard = terminal::TerminalGuard::enter()
        .map_err(|err| io::Error::new(err.kind(), format!("cannot start the UI: {err}")))?;
    let result = placeholder_loop(start_dir, &quit);
    drop(guard);
    result
}

/// Temporary UI until the event loop (T011) and the base layout (T013) exist: one centered message,
/// redrawn on resize. `q` quits; so does a quit signal, which is checked at least every 250 ms.
fn placeholder_loop(start_dir: &Path, quit: &AtomicBool) -> io::Result<()> {
    // ratatui's `Drop for Terminal` shows the cursor and `eprintln!`s any error. After a hang-up, stderr is
    // the dead tty, so that `eprintln!` panics (exit 101). The guard restores the cursor anyway, so skip it.
    let mut term = ManuallyDrop::new(Terminal::new(CrosstermBackend::new(io::stdout()))?);
    term.draw(|frame| draw_placeholder(frame, start_dir))?;
    panic_if_requested();

    // Input is read on its own thread, which is detached and never joined: once the terminal hangs up,
    // crossterm 0.29's `read`/`poll` spin forever on EOF/EIO and ignore their timeout. Off the main
    // thread, the quit signal (SIGHUP) still ends the loop.
    let (tx, rx) = mpsc::channel();
    thread::Builder::new().name("input".into()).spawn(move || {
        loop {
            let event = term_event::read();
            let failed = event.is_err();
            if tx.send(event).is_err() || failed {
                break;
            }
        }
    })?;

    while !quit.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Ok(Event::Key(key)))
                if key.kind == KeyEventKind::Press
                    && key.code == KeyCode::Char('q')
                    && key.modifiers == KeyModifiers::NONE =>
            {
                break;
            }
            Ok(Ok(Event::Resize(..))) => {
                term.draw(|frame| draw_placeholder(frame, start_dir))?;
            }
            Ok(Ok(_)) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Err(err)) => return Err(err),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("the input thread stopped"));
            }
        }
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

/// `CLIFEXP_TEST_PANIC=1` panics right after the first frame, to check that the terminal is restored
/// (quality-and-nfr.md §2 smoke checklist). Debug builds only.
fn panic_if_requested() {
    if cfg!(debug_assertions) && std::env::var_os("CLIFEXP_TEST_PANIC").is_some_and(|v| v == "1") {
        panic!("CLIFEXP_TEST_PANIC=1: forced panic after the first frame");
    }
}
