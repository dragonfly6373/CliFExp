//! Console facts that decide whether the terminal can show Unicode glyphs (adr/0014).

/// Output code page of a Windows console that is UTF-8.
pub const UTF8_CODE_PAGE: u32 = 65001;

/// Output settings of the attached Windows console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleInfo {
    /// `GetConsoleOutputCP()`.
    pub output_code_page: u32,
    /// Whether the console font is a TrueType font (a raster font can't show block glyphs).
    pub truetype_font: bool,
}

/// Returns the attached console's settings, or `None` without a Windows console.
#[cfg(windows)]
#[must_use]
pub fn console_info() -> Option<ConsoleInfo> {
    crate::windows::console_info()
}

/// Returns the attached console's settings, or `None` without a Windows console.
#[cfg(not(windows))]
#[must_use]
pub const fn console_info() -> Option<ConsoleInfo> {
    None
}
