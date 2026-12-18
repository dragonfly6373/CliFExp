//! In-process command engine of clifexp (adr/0005).
//!
//! It turns a command line into file operations without spawning a shell. It must not depend on
//! `ratatui` or `crossterm` (adr/0002), so that it can be tested without a terminal.

pub mod ast;
pub mod builtins;
pub mod expand;
pub mod journal;
pub mod lexer;
pub mod parser;

// Dependency edge declared by adr/0002 ahead of its first use. Remove this line once the crate calls into it.
use clifexp_platform as _;
