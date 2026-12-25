use std::path::{Path, PathBuf};

use crate::image::DEFAULT_IMAGE_TARGET;
use crate::state::doc_windows::{MAX_WINDOWS, TOO_MANY_WINDOWS};
use crate::state::types::ImageModalState;

/// Error shown when a window is asked for outside the desktop app.
pub const WINDOWS_DESKTOP_ONLY: &str = "windows need the desktop app";

/// Stable identifier of a desktop image window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageWindowId(u64);

impl ImageWindowId {
    /// Returns the raw numeric identifier.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Where an image viewer is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageHost {
    /// The image modal over the main window.
    Modal,
    /// A desktop image window.
    Window(ImageWindowId),
}

/// One desktop image window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageWindow {
    /// Stable identifier.
    pub id: ImageWindowId,
    /// Gallery, current image, zoom, rotation and fullscreen state.
    pub viewer: ImageModalState,
    /// Largest pixel size the window can show an image at, as last reported by the window.
    pub target: (u32, u32),
    /// Incremented each time the window is asked to come to the front.
    pub focus_seq: u64,
}

impl ImageWindow {
    /// Window title without the app suffix: `<file> (<i>/<n>)`.
    #[must_use]
    pub fn title(&self) -> String {
        let name = self.viewer.current_path().map_or_else(String::new, |path| {
            path.file_name().map_or_else(
                || path.to_string_lossy().into_owned(),
                |name| name.to_string_lossy().into_owned(),
            )
        });
        format!("{name} ({}/{})", self.viewer.index + 1, self.viewer.gallery.len())
    }
}

/// Open image windows, with the order in which they were last focused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageWindows {
    /// Open windows in opening order.
    pub list: Vec<ImageWindow>,
    /// Window ids from least to most recently focused.
    pub order: Vec<ImageWindowId>,
    /// Pixel size of the last window that reported one, used for new windows.
    pub target_hint: (u32, u32),
    next_id: u64,
}

impl Default for ImageWindows {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageWindows {
    /// Creates an empty registry.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            list: Vec::new(),
            order: Vec::new(),
            target_hint: DEFAULT_IMAGE_TARGET,
            next_id: 1,
        }
    }

    /// Looks up a window.
    #[must_use]
    pub fn get(&self, id: ImageWindowId) -> Option<&ImageWindow> {
        self.list.iter().find(|w| w.id == id)
    }

    /// Looks up a window for changes.
    #[must_use]
    pub fn get_mut(&mut self, id: ImageWindowId) -> Option<&mut ImageWindow> {
        self.list.iter_mut().find(|w| w.id == id)
    }

    /// Window currently showing `path`, if any.
    #[must_use]
    pub fn find(&self, path: &Path) -> Option<ImageWindowId> {
        self.list
            .iter()
            .find(|w| w.viewer.current_path() == Some(path))
            .map(|w| w.id)
    }

    /// Opens a window on `viewer`'s current image, or brings the one showing it to the front; returns `(id, created)`.
    /// `others` counts the open document windows, which share the limit.
    ///
    /// # Errors
    /// Returns [`TOO_MANY_WINDOWS`] when [`MAX_WINDOWS`] windows are already open.
    pub fn open(
        &mut self,
        viewer: ImageModalState,
        others: usize,
    ) -> Result<(ImageWindowId, bool), &'static str> {
        let current = viewer.current_path().map_or_else(PathBuf::new, Path::to_path_buf);
        if let Some(id) = self.find(&current) {
            if let Some(window) = self.get_mut(id) {
                window.focus_seq += 1;
            }
            self.touch(id);
            return Ok((id, false));
        }
        if self.list.len() + others >= MAX_WINDOWS {
            return Err(TOO_MANY_WINDOWS);
        }
        let id = ImageWindowId(self.next_id);
        self.next_id += 1;
        self.list.push(ImageWindow {
            id,
            viewer,
            target: self.target_hint,
            focus_seq: 0,
        });
        self.order.push(id);
        Ok((id, true))
    }

    /// Marks `id` as the most recently focused window; returns `false` when it is not open.
    pub fn touch(&mut self, id: ImageWindowId) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        self.order.retain(|other| *other != id);
        self.order.push(id);
        true
    }

    /// Closes `id`; returns `false` when it is not open.
    pub fn close(&mut self, id: ImageWindowId) -> bool {
        let before = self.list.len();
        self.list.retain(|w| w.id != id);
        self.order.retain(|other| *other != id);
        self.list.len() != before
    }

    /// Most recently focused window.
    #[must_use]
    pub fn last_focused(&self) -> Option<ImageWindowId> {
        self.order.last().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewer(names: &[&str], index: usize) -> ImageModalState {
        ImageModalState::new(
            names.iter().map(|n| PathBuf::from("/pics").join(n)).collect(),
            index,
        )
    }

    #[test]
    fn opening_the_shown_image_again_focuses_its_window() {
        let mut windows = ImageWindows::new();
        let (a, created) = windows.open(viewer(&["a.png", "b.png"], 0), 0).expect("a");
        assert!(created);
        let (b, _) = windows.open(viewer(&["a.png", "b.png"], 1), 0).expect("b");
        assert_ne!(a, b);
        assert_eq!(windows.open(viewer(&["a.png"], 0), 0), Ok((a, false)));
        assert_eq!(windows.list.len(), 2);
        assert_eq!(windows.last_focused(), Some(a));
        assert_eq!(windows.get(a).map(|w| w.focus_seq), Some(1));
    }

    #[test]
    fn image_and_document_windows_share_the_limit() {
        let mut windows = ImageWindows::new();
        for n in 0..3 {
            assert!(windows.open(viewer(&[&format!("{n}.png")], 0), 5).is_ok());
        }
        assert_eq!(windows.open(viewer(&["9.png"], 0), 5), Err(TOO_MANY_WINDOWS));
        assert!(windows.open(viewer(&["0.png"], 0), 5).is_ok());
    }

    #[test]
    fn title_names_the_image_and_its_place_in_the_gallery() {
        let mut windows = ImageWindows::new();
        windows.target_hint = (640, 480);
        let (id, _) = windows
            .open(viewer(&["a.png", "b.png", "c.png"], 1), 0)
            .expect("open");
        let window = windows.get(id).expect("window");
        assert_eq!(window.title(), "b.png (2/3)");
        assert_eq!(window.target, (640, 480));
    }

    #[test]
    fn closing_drops_the_window_from_the_focus_order() {
        let mut windows = ImageWindows::new();
        let (a, _) = windows.open(viewer(&["a.png"], 0), 0).expect("a");
        let (b, _) = windows.open(viewer(&["b.png"], 0), 0).expect("b");
        assert!(windows.touch(a));
        assert!(windows.close(a));
        assert!(!windows.close(a));
        assert!(!windows.touch(a));
        assert_eq!(windows.last_focused(), Some(b));
        assert_eq!(windows.find(Path::new("/pics/b.png")), Some(b));
    }
}
