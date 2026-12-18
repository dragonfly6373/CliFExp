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

use std::process::ExitCode;

use clap::Parser;
// Dependency edges declared by adr/0002 ahead of their first use (Phase 1+). Remove each line once the crate is used.
use clifexp_engine as _;
use clifexp_platform as _;
use clifexp_render as _;
use crossterm as _;
use ratatui as _;

fn main() -> ExitCode {
    let args = cli::Args::parse();
    let start_dir = args.start_dir();

    // The interactive UI starts in Phase 1 (T010–T017). Until then, report what would be opened.
    println!(
        "{} {}: interactive mode is not implemented yet (start directory: {})",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        start_dir.display()
    );
    ExitCode::SUCCESS
}
