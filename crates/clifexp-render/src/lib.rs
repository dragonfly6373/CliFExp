//! Document renderers of clifexp: format to `StyledDoc` (adr/0009).
//!
//! It must not depend on `ratatui` or `crossterm` (adr/0002). The binary maps `StyledDoc` to terminal text.

pub mod classify;
pub mod code;
pub mod doc;
pub mod html;
pub mod image_decode;
pub mod markdown;
pub mod pdf;
pub mod pdf_raster;
pub mod search;
pub mod text;
