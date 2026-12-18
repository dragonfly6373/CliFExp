//! Document renderers of clifexp: format to `StyledDoc` (adr/0009).
//!
//! It must not depend on `ratatui` or `crossterm` (adr/0002). The binary maps `StyledDoc` to terminal text.

pub mod code;
pub mod doc;
pub mod html;
pub mod markdown;
pub mod pdf;
pub mod text;

// Dependency edge declared by adr/0002 ahead of its first use. Remove this line once the crate calls into it.
use clifexp_platform as _;
