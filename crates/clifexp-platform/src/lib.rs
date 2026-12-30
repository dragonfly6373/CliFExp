//! OS and filesystem layer of clifexp.
//!
//! This crate sits at the bottom of the dependency graph (adr/0002). It depends only on `std` and OS shims,
//! and never on terminal crates.

pub mod bookmarks;
pub mod browser;
pub mod clipboard;
pub mod config;
pub mod console;
pub mod dirs;
pub mod git;
pub mod hidden;
pub mod listing;
pub mod meta;
pub mod path;
pub mod print;
pub mod trash;
pub mod vfs;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

// The only module allowed to use `unsafe` (Win32 calls), per adr/0002.
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;
