pub mod clipboard;
pub mod open_with;
pub mod print;
pub mod wallpaper;

use std::sync::Arc;

use clifexp_platform::print::PrintService;

use self::clipboard::{ClipboardClearCallback, FileClipboardBackend, SystemFileClipboard};
use self::open_with::{OpenWithBackend, SystemOpenWith};
use self::print::DesktopPrintService;
use self::wallpaper::{SystemWallpaper, WallpaperBackend};

#[derive(Clone)]
pub struct OsServices {
    pub clipboard: Arc<dyn FileClipboardBackend>,
    pub open_with: Arc<dyn OpenWithBackend>,
    pub wallpaper: Arc<dyn WallpaperBackend>,
    pub print: Arc<dyn PrintService>,
}

impl OsServices {
    #[must_use]
    pub fn system() -> Self {
        Self::system_with_clipboard_clear(None)
    }

    #[must_use]
    pub fn system_with_clipboard_clear(on_clear: Option<ClipboardClearCallback>) -> Self {
        Self {
            clipboard: Arc::new(SystemFileClipboard::with_on_clear(on_clear)),
            open_with: Arc::new(SystemOpenWith::new()),
            wallpaper: Arc::new(SystemWallpaper::new()),
            print: Arc::new(DesktopPrintService::new()),
        }
    }

    #[must_use]
    pub fn with_backends(
        clipboard: Arc<dyn FileClipboardBackend>,
        open_with: Arc<dyn OpenWithBackend>,
        wallpaper: Arc<dyn WallpaperBackend>,
        print: Arc<dyn PrintService>,
    ) -> Self {
        Self {
            clipboard,
            open_with,
            wallpaper,
            print,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn os_module_has_no_child_process_usage() {
        let sources = [
            ("mod.rs", include_str!("mod.rs")),
            ("clipboard.rs", include_str!("clipboard.rs")),
            ("open_with.rs", include_str!("open_with.rs")),
            ("print.rs", include_str!("print.rs")),
            ("wallpaper.rs", include_str!("wallpaper.rs")),
        ];
        let forbidden = [
            concat!("std::process", "::Command"),
            concat!("Command", "::new"),
            concat!("xdg", "-open"),
            concat!("g", "settings"),
            concat!("xfconf", "-query"),
            concat!("osa", "script"),
            concat!("x", "clip"),
            concat!("x", "sel"),
            concat!("wl", "-copy"),
            concat!("wl", "-paste"),
            concat!("lp", "stat"),
            concat!("cups", "ctl"),
        ];
        for (name, src) in sources {
            for needle in forbidden {
                assert!(!src.contains(needle), "os/{name} must not reference `{needle}`");
            }
        }
    }
}
