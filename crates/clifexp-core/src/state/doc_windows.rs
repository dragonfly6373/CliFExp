use std::path::{Path, PathBuf};
use std::time::Instant;

use clifexp_platform::vfs::VPath;

use crate::state::doc_view::{DocView, ViewMode};
use crate::state::types::TabId;

/// Most document and image windows open at once, counted together.
pub const MAX_WINDOWS: usize = 8;

/// Error shown when a ninth document or image window is requested.
pub const TOO_MANY_WINDOWS: &str = "too many windows";

/// Error shown when a main-window document command finds no document window.
pub const NO_DOC_WINDOW: &str = "no document window is open";

/// Body size `(columns, rows)` assumed for a new window before it reports its own.
pub const DEFAULT_DOC_WINDOW_SIZE: (usize, usize) = (100, 36);

/// Stable identifier of a desktop document window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DocWindowId(u64);

impl DocWindowId {
    /// Returns the raw numeric identifier.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Where a rendered document is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocHost {
    /// A document tab (TUI).
    Tab(TabId),
    /// A desktop document window.
    Window(DocWindowId),
}

/// One desktop document window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocWindow {
    /// Stable identifier.
    pub id: DocWindowId,
    /// File shown in the window.
    pub source: VPath,
    /// Normalized path used to find the window again.
    pub canonical: PathBuf,
    /// File name shown in the window title.
    pub title: String,
    /// Viewer state.
    pub view: DocView,
    /// Visible body rows, as last reported by the window.
    pub rows: usize,
    /// Whether the find bar is open.
    pub find_open: bool,
    /// Incremented each time the window is asked to come to the front.
    pub focus_seq: u64,
}

/// Open document windows, with the order in which they were last focused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocWindows {
    /// Open windows in opening order.
    pub list: Vec<DocWindow>,
    /// Window ids from least to most recently focused.
    pub order: Vec<DocWindowId>,
    /// Body size `(columns, rows)` of the last window that reported one, used for new windows.
    pub size_hint: (usize, usize),
    next_id: u64,
}

impl Default for DocWindows {
    fn default() -> Self {
        Self::new()
    }
}

impl DocWindows {
    /// Creates an empty registry.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            list: Vec::new(),
            order: Vec::new(),
            size_hint: DEFAULT_DOC_WINDOW_SIZE,
            next_id: 1,
        }
    }

    /// Looks up a window.
    #[must_use]
    pub fn get(&self, id: DocWindowId) -> Option<&DocWindow> {
        self.list.iter().find(|w| w.id == id)
    }

    /// Looks up a window for changes.
    #[must_use]
    pub fn get_mut(&mut self, id: DocWindowId) -> Option<&mut DocWindow> {
        self.list.iter_mut().find(|w| w.id == id)
    }

    /// Window showing `canonical`, if any.
    #[must_use]
    pub fn find(&self, canonical: &Path) -> Option<DocWindowId> {
        self.list.iter().find(|w| w.canonical == canonical).map(|w| w.id)
    }

    /// Opens a window for `source`, or brings the one showing `canonical` to the front; returns `(id, created)`.
    /// `others` counts the open image windows, which share the limit.
    ///
    /// # Errors
    /// Returns [`TOO_MANY_WINDOWS`] when [`MAX_WINDOWS`] windows are already open.
    pub fn open(
        &mut self,
        source: VPath,
        canonical: PathBuf,
        mode: ViewMode,
        others: usize,
    ) -> Result<(DocWindowId, bool), &'static str> {
        if let Some(id) = self.find(&canonical) {
            if let Some(window) = self.get_mut(id) {
                window.focus_seq += 1;
            }
            self.touch(id);
            return Ok((id, false));
        }
        if self.list.len() + others >= MAX_WINDOWS {
            return Err(TOO_MANY_WINDOWS);
        }
        let id = DocWindowId(self.next_id);
        self.next_id += 1;
        let title = source.path.file_name().map_or_else(
            || source.path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.list.push(DocWindow {
            id,
            source,
            canonical,
            title,
            view: DocView {
                loading: true,
                ..DocView::new(mode)
            },
            rows: self.size_hint.1,
            find_open: false,
            focus_seq: 0,
        });
        self.order.push(id);
        Ok((id, true))
    }

    /// Marks `id` as the most recently focused window; returns `false` when it is not open.
    pub fn touch(&mut self, id: DocWindowId) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        self.order.retain(|other| *other != id);
        self.order.push(id);
        true
    }

    /// Closes `id`; returns `false` when it is not open.
    pub fn close(&mut self, id: DocWindowId) -> bool {
        let before = self.list.len();
        self.list.retain(|w| w.id != id);
        self.order.retain(|other| *other != id);
        self.list.len() != before
    }

    /// Most recently focused window.
    #[must_use]
    pub fn last_focused(&self) -> Option<DocWindowId> {
        self.order.last().copied()
    }

    /// Earliest debounce deadline of a window waiting to re-render at a new width.
    #[must_use]
    pub fn next_resize(&self) -> Option<Instant> {
        self.list
            .iter()
            .filter_map(|w| w.view.resize.map(|pending| pending.deadline))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(windows: &mut DocWindows, name: &str) -> Result<(DocWindowId, bool), &'static str> {
        let path = PathBuf::from("/docs").join(name);
        windows.open(VPath::local(&path), path, ViewMode::Formatted, 0)
    }

    #[test]
    fn opening_again_focuses_the_existing_window() {
        let mut windows = DocWindows::new();
        let (a, created) = open(&mut windows, "a.md").expect("a");
        assert!(created);
        let (b, _) = open(&mut windows, "b.md").expect("b");
        assert_eq!(windows.last_focused(), Some(b));
        assert_eq!(open(&mut windows, "a.md"), Ok((a, false)));
        assert_eq!(windows.list.len(), 2);
        assert_eq!(windows.last_focused(), Some(a));
        assert_eq!(windows.get(a).map(|w| w.focus_seq), Some(1));
        assert_eq!(windows.get(a).map(|w| w.title.as_str()), Some("a.md"));
    }

    #[test]
    fn at_most_eight_windows_are_open() {
        let mut windows = DocWindows::new();
        for n in 0..MAX_WINDOWS {
            assert!(open(&mut windows, &format!("{n}.md")).is_ok());
        }
        assert_eq!(open(&mut windows, "9.md"), Err(TOO_MANY_WINDOWS));
        assert!(open(&mut windows, "0.md").is_ok());
    }

    #[test]
    fn closing_drops_the_window_from_the_focus_order() {
        let mut windows = DocWindows::new();
        let (a, _) = open(&mut windows, "a.md").expect("a");
        let (b, _) = open(&mut windows, "b.md").expect("b");
        assert!(windows.touch(a));
        assert!(windows.close(a));
        assert!(!windows.close(a));
        assert!(!windows.touch(a));
        assert_eq!(windows.last_focused(), Some(b));
        assert!(windows.close(b));
        assert_eq!(windows.last_focused(), None);
    }

    #[test]
    fn new_windows_start_loading_in_the_requested_mode_with_the_size_hint() {
        let mut windows = DocWindows::new();
        windows.size_hint = (80, 20);
        let path = PathBuf::from("/docs/a.md");
        let (id, _) = windows
            .open(VPath::local(&path), path, ViewMode::Source, 0)
            .expect("open");
        let window = windows.get(id).expect("window");
        assert!(window.view.loading);
        assert_eq!(window.view.mode, ViewMode::Source);
        assert_eq!(window.rows, 20);
    }
}
