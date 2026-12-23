//! In-process command engine of clifexp (adr/0005).
//!
//! It turns a command line into file operations without spawning a shell. It must not depend on
//! `ratatui` or `crossterm` (adr/0002), so that it can be tested without a terminal.

pub mod builtins;
pub mod complete;
pub mod exec;
pub mod expand;
pub mod journal;
pub mod syntax;
