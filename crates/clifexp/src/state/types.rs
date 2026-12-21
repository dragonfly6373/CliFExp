use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use clifexp_platform::config::{Config as FileConfig, LoadOutcome, SortBy};
use clifexp_platform::listing::ListOptions;
use clifexp_platform::meta::Entry;
use clifexp_platform::path::normalize_user_path;
use clifexp_platform::vfs::VPath;

use crate::event::Effect;

use crate::state::cli::CliState;
use crate::state::clock::{Clock, SystemClock};
use crate::state::keymap::PendingKey;
use crate::state::req::ReqSlot;

/// Duration before an info or warning status message expires (4 s).
pub const INFO_MESSAGE_TTL: Duration = Duration::from_secs(4);

/// Input target that currently receives key events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    /// Main viewport (Explorer, active document tab, or image modal).
    #[default]
    Viewport,
    /// Bottom CLI line in command or filter mode.
    Cli(CliMode),
}

/// Mode of the bottom CLI line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliMode {
    /// Command entry started with `:`.
    Command,
    /// Live filter or search started with `/`.
    Filter,
}

/// Modal overlay displayed above the main viewport (stack depth 1 in v1.0).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Overlay {
    /// No overlay is open.
    #[default]
    None,
    /// Floating image gallery modal.
    Image(ImageModalState),
    /// Yes/no confirmation dialog.
    Confirm(ConfirmState),
}

/// State for the floating image modal overlay.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImageModalState {
    /// Paths of images in the current gallery.
    pub gallery: Vec<PathBuf>,
    /// Active index within `gallery`.
    pub index: usize,
    /// Dimensions of the currently decoded image, if loaded.
    pub decoded_size: Option<(u32, u32)>,
    /// Request tracker for async image decoding.
    pub decode_req: ReqSlot,
}

impl ImageModalState {
    /// Creates an image modal for `gallery` starting at `index`.
    #[must_use]
    pub fn new(gallery: Vec<PathBuf>, index: usize) -> Self {
        let clamped = if gallery.is_empty() {
            0
        } else {
            index.min(gallery.len() - 1)
        };
        Self {
            gallery,
            index: clamped,
            decoded_size: None,
            decode_req: ReqSlot::new(),
        }
    }

    /// Advances to the next image, wrapping at the end of the gallery.
    pub fn next_image(&mut self) -> bool {
        if self.gallery.is_empty() {
            return false;
        }
        self.index = (self.index + 1) % self.gallery.len();
        true
    }

    /// Moves to the previous image, wrapping to the end of the gallery.
    pub fn prev_image(&mut self) -> bool {
        if self.gallery.is_empty() {
            return false;
        }
        self.index = if self.index == 0 {
            self.gallery.len() - 1
        } else {
            self.index - 1
        };
        true
    }

    /// Returns the path of the active image, if any.
    #[must_use]
    pub fn current_path(&self) -> Option<&Path> {
        self.gallery.get(self.index).map(PathBuf::as_path)
    }
}

/// Action executed when a confirmation dialog is accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    /// Exit the application.
    Quit,
}

/// State for a yes/no confirmation prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmState {
    /// Prompt text shown to the user.
    pub prompt: String,
    /// Action performed on confirmation.
    pub action: ConfirmAction,
}

/// Stable identifier for an open tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TabId(u64);

impl TabId {
    /// Returns the raw numeric identifier.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// State for an open document tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocTabState {
    /// Path of the opened document.
    pub path: PathBuf,
    /// Normalized canonical path used for deduplication.
    pub canonical_path: PathBuf,
    /// Vertical scroll offset in lines.
    pub scroll: usize,
    /// Active in-document search query.
    pub search: String,
    /// Whether the table of contents panel is visible.
    pub toc_visible: bool,
    /// Whether the document is still rendering.
    pub loading: bool,
}

/// State for the reusable command Output tab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutputTabState {
    /// Command header displayed at the top of the Output tab.
    pub command: String,
    /// Plain-text output lines until StyledDoc is implemented.
    pub lines: Vec<String>,
    /// Vertical scroll offset in lines.
    pub scroll: usize,
    /// Active in-document search query.
    pub search: String,
    /// Whether command output is still loading.
    pub loading: bool,
}

impl OutputTabState {
    /// Returns total display line count including the command header when present.
    #[must_use]
    pub fn total_lines(&self) -> usize {
        self.lines.len() + usize::from(!self.command.is_empty())
    }
}

/// Content variant of a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabKind {
    /// Pinned Explorer tab (always index 0).
    Explorer,
    /// Document viewer tab.
    Document(DocTabState),
    /// Reusable command output tab.
    Output(OutputTabState),
}

/// Single tab in the tab bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    /// Stable tab identifier.
    pub id: TabId,
    /// Label displayed in the tab bar.
    pub title: String,
    /// Tab content payload.
    pub kind: TabKind,
}

/// Ordered collection of open tabs with Explorer pinned at index 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabSet {
    /// Open tabs (`tabs[0]` is always `TabKind::Explorer`).
    pub tabs: Vec<Tab>,
    /// Zero-based index of the active tab.
    pub active: usize,
    next_id: u64,
}

impl Default for TabSet {
    fn default() -> Self {
        Self::new()
    }
}

impl TabSet {
    /// Creates a tab set containing only the pinned Explorer tab.
    #[must_use]
    pub fn new() -> Self {
        Self {
            tabs: vec![Tab {
                id: TabId(0),
                title: "Explorer".to_owned(),
                kind: TabKind::Explorer,
            }],
            active: 0,
            next_id: 1,
        }
    }

    /// Returns the number of open tabs.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.tabs.len()
    }

    /// Returns `true` when no tabs are open (always `false` since Explorer is pinned).
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Returns the currently active tab.
    #[must_use]
    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    /// Returns a mutable reference to the currently active tab.
    #[must_use]
    pub fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// Returns the stable `TabId` of the active tab.
    #[must_use]
    pub fn active_id(&self) -> TabId {
        self.tabs[self.active].id
    }

    /// Returns `true` when the Explorer tab is active.
    #[must_use]
    pub const fn is_explorer_active(&self) -> bool {
        self.active == 0
    }

    /// Looks up a tab by its stable `TabId`.
    #[must_use]
    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    /// Looks up a mutable tab by its stable `TabId`.
    #[must_use]
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Returns the current zero-based index of `id`, if open.
    #[must_use]
    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Opens a document tab for `path` or focuses an existing tab with the same normalized path.
    pub fn open_doc(&mut self, path: PathBuf) -> TabId {
        let canonical = normalize_user_path(&path.to_string_lossy(), Path::new(""), Path::new(""));
        self.open_doc_canonical(path, &canonical).0
    }

    /// Opens a document tab using `canonical` for deduplication, returning `(id, created)`.
    pub fn open_doc_canonical(&mut self, path: PathBuf, canonical: &Path) -> (TabId, bool) {
        let canonical_key = normalize_user_path(&canonical.to_string_lossy(), Path::new(""), Path::new(""));
        for (idx, tab) in self.tabs.iter().enumerate() {
            if let TabKind::Document(doc) = &tab.kind
                && doc.canonical_path == canonical_key
            {
                self.active = idx;
                return (tab.id, false);
            }
        }
        let id = TabId(self.next_id);
        self.next_id += 1;
        let title = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.tabs.push(Tab {
            id,
            title,
            kind: TabKind::Document(DocTabState {
                path,
                canonical_path: canonical_key,
                scroll: 0,
                search: String::new(),
                toc_visible: false,
                loading: true,
            }),
        });
        self.active = self.tabs.len() - 1;
        (id, true)
    }

    /// Returns the `TabId` of the reusable Output tab, if currently open.
    #[must_use]
    pub fn output_tab_id(&self) -> Option<TabId> {
        self.tabs
            .iter()
            .find(|t| matches!(t.kind, TabKind::Output(_)))
            .map(|t| t.id)
    }

    /// Opens the reusable Output tab or replaces its content, focusing it.
    pub fn open_or_replace_output(&mut self, command: impl Into<String>, lines: Vec<String>) -> TabId {
        let command = command.into();
        for (idx, tab) in self.tabs.iter_mut().enumerate() {
            if let TabKind::Output(out) = &mut tab.kind {
                out.command = command;
                out.lines = lines;
                out.scroll = 0;
                out.search.clear();
                out.loading = false;
                let id = tab.id;
                self.active = idx;
                return id;
            }
        }
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            title: "Output".to_owned(),
            kind: TabKind::Output(OutputTabState {
                command,
                lines,
                scroll: 0,
                search: String::new(),
                loading: false,
            }),
        });
        self.active = self.tabs.len() - 1;
        id
    }

    /// Updates the loading flag for the tab with `id`, returning `true` if changed.
    pub fn set_loading(&mut self, id: TabId, loading: bool) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        match &mut tab.kind {
            TabKind::Explorer => false,
            TabKind::Document(doc) => {
                if doc.loading == loading {
                    false
                } else {
                    doc.loading = loading;
                    true
                }
            }
            TabKind::Output(out) => {
                if out.loading == loading {
                    false
                } else {
                    out.loading = loading;
                    true
                }
            }
        }
    }

    /// Closes the active tab unless it is the Explorer tab, focusing the tab to its left.
    pub fn close_active(&mut self) -> bool {
        self.close_index(self.active)
    }

    /// Closes the tab with `id` unless it is the Explorer tab.
    pub fn close_by_id(&mut self, id: TabId) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        self.close_index(index)
    }

    /// Closes the tab at `index` unless it is the Explorer tab (index 0).
    pub fn close_index(&mut self, index: usize) -> bool {
        if index == 0 || index >= self.tabs.len() {
            return false;
        }
        self.tabs.remove(index);
        if index <= self.active {
            self.active -= 1;
        }
        true
    }

    /// Selects the tab at zero-based `index` if in bounds.
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    /// Selects the tab with stable `id` if open.
    pub fn select_by_id(&mut self, id: TabId) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        self.active = index;
        true
    }

    /// Selects a tab by 1-based tab number (`:tab <n>`).
    pub fn select_number(&mut self, num: usize) -> bool {
        num.checked_sub(1).is_some_and(|idx| self.select(idx))
    }

    /// Selects a tab via `Alt+1..9` (`9` always selects the last tab).
    pub fn select_shortcut(&mut self, num: u8) -> bool {
        if num == 0 {
            return false;
        }
        let idx = if num == 9 {
            self.tabs.len().saturating_sub(1)
        } else {
            usize::from(num - 1)
        };
        self.select(idx)
    }

    /// Selects the next tab, wrapping from the last tab to Explorer.
    pub fn next(&mut self) -> bool {
        if self.tabs.len() <= 1 {
            return false;
        }
        self.active = (self.active + 1) % self.tabs.len();
        true
    }

    /// Selects the previous tab, wrapping from Explorer to the last tab.
    pub fn prev(&mut self) -> bool {
        if self.tabs.len() <= 1 {
            return false;
        }
        self.active = if self.active == 0 {
            self.tabs.len() - 1
        } else {
            self.active - 1
        };
        true
    }

    /// Opens the Help placeholder tab or focuses it if already open.
    pub fn open_help(&mut self) -> TabId {
        for (idx, tab) in self.tabs.iter().enumerate() {
            if tab.title == "Help"
                && matches!(&tab.kind, TabKind::Document(doc) if doc.path == Path::new("Help"))
            {
                self.active = idx;
                return tab.id;
            }
        }
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            title: "Help".to_owned(),
            kind: TabKind::Document(DocTabState {
                path: PathBuf::from("Help"),
                canonical_path: PathBuf::from("Help"),
                scroll: 0,
                search: String::new(),
                toc_visible: false,
                loading: false,
            }),
        });
        self.active = self.tabs.len() - 1;
        id
    }
}

/// Explorer viewport state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerState {
    /// Current working directory.
    pub cwd: VPath,
    /// Loaded directory entries.
    pub entries: Vec<Entry>,
    /// Selected row index.
    pub cursor: usize,
    /// Vertical scroll offset.
    pub scroll: usize,
    /// Active live filter query.
    pub filter: String,
    /// Whether hidden entries are shown.
    pub show_hidden: bool,
    /// Active sort key.
    pub sort: SortBy,
    /// Whether sort order is reversed.
    pub sort_reverse: bool,
    /// Whether directories are sorted before files.
    pub dirs_first: bool,
    /// Entry name to restore the cursor to when the next load completes.
    pub pending_select: Option<String>,
    /// Request tracker for directory loads.
    pub dir_req: ReqSlot,
}

impl ExplorerState {
    /// Creates an empty explorer state rooted at `cwd`.
    #[must_use]
    pub const fn new(cwd: VPath) -> Self {
        Self {
            cwd,
            entries: Vec::new(),
            cursor: 0,
            scroll: 0,
            filter: String::new(),
            show_hidden: false,
            sort: SortBy::Name,
            sort_reverse: false,
            dirs_first: true,
            pending_select: None,
            dir_req: ReqSlot::new(),
        }
    }

    /// Returns the listing options derived from the current explorer state.
    #[must_use]
    pub const fn list_options(&self) -> ListOptions {
        ListOptions {
            show_hidden: self.show_hidden,
            sort: self.sort,
            sort_reverse: self.sort_reverse,
            dirs_first: self.dirs_first,
        }
    }

    /// Returns the currently selected entry, if any.
    #[must_use]
    pub fn selected_entry(&self) -> Option<&Entry> {
        self.entries.get(self.cursor)
    }

    /// Returns the name of the currently selected entry, if any.
    #[must_use]
    pub fn selected_name(&self) -> Option<&str> {
        self.selected_entry().map(|e| e.name.as_str())
    }

    /// Issues a new `Effect::LoadDir` request and records the optional cursor target name.
    pub fn request_load(&mut self, path: VPath, select_name: Option<String>) -> Effect {
        self.pending_select = select_name;
        let req = self.dir_req.next();
        Effect::LoadDir {
            req,
            path,
            opts: self.list_options(),
        }
    }
}

/// Severity level for a status line message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageLevel {
    /// Informational message that expires automatically.
    Info,
    /// Warning message.
    Warn,
    /// Error message that persists until the next key.
    Error,
}

/// Transient message displayed in the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusMessage {
    /// Message severity.
    pub level: MessageLevel,
    /// Message text.
    pub text: String,
    /// Timestamp when the message expires (`None` clears on next key).
    pub expires_at: Option<Instant>,
}

/// Status line state including transient message and job indicators.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusLine {
    /// Current transient message, if any.
    pub message: Option<StatusMessage>,
    /// Number of active background jobs.
    pub active_jobs: usize,
    /// Spinner frame counter incremented on ticks while jobs are active.
    pub spinner_tick: u8,
}

impl StatusLine {
    /// Sets an informational status message that expires after `INFO_MESSAGE_TTL`.
    pub fn set_info_at(&mut self, text: impl Into<String>, now: Instant) {
        self.message = Some(StatusMessage {
            level: MessageLevel::Info,
            text: text.into(),
            expires_at: Some(now + INFO_MESSAGE_TTL),
        });
    }

    /// Sets a warning status message that expires after `INFO_MESSAGE_TTL`.
    pub fn set_warn_at(&mut self, text: impl Into<String>, now: Instant) {
        self.message = Some(StatusMessage {
            level: MessageLevel::Warn,
            text: text.into(),
            expires_at: Some(now + INFO_MESSAGE_TTL),
        });
    }

    /// Sets an error status message that stays until the next key event.
    pub fn set_error(&mut self, text: impl Into<String>) {
        self.message = Some(StatusMessage {
            level: MessageLevel::Error,
            text: text.into(),
            expires_at: None,
        });
    }
}

/// Runtime configuration combining file settings and environment overrides.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    /// Parsed `config.toml` settings.
    pub file: FileConfig,
    /// Whether hidden files are shown by default.
    pub show_hidden: bool,
    /// Whether ANSI colors are disabled (`NO_COLOR`).
    pub no_color: bool,
    /// Whether to use ASCII-only box and separator glyphs.
    pub ascii: bool,
    /// Home directory used for `~` path shortening.
    pub home_dir: Option<PathBuf>,
}

/// Root application state owned exclusively by the main UI thread.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Current input focus.
    pub focus: Focus,
    /// Open tabs (`tabs[0]` is Explorer).
    pub tabs: TabSet,
    /// Explorer viewport state.
    pub explorer: ExplorerState,
    /// Active modal overlay.
    pub overlay: Overlay,
    /// Bottom CLI line state.
    pub cli: CliState,
    /// Status line state.
    pub status: StatusLine,
    /// Active configuration.
    pub config: Config,
    /// Resolved path of the configuration file.
    pub config_path: Option<PathBuf>,
    /// Log of warnings and errors for `:messages`.
    pub messages: Vec<(MessageLevel, String)>,
    /// Monotonic clock for message expiry and debouncing.
    pub clock: Arc<dyn Clock>,
    /// Pending leading key of a multi-key chord sequence.
    pub pending_key: Option<PendingKey>,
    /// Current terminal size `(width, height)`.
    pub viewport_size: (u16, u16),
    /// Whether the frame needs redrawing.
    pub dirty: bool,
    /// Whether the event loop should exit.
    pub should_quit: bool,
    /// Fatal error reported by input or runtime threads.
    pub fatal_error: Option<String>,
}

impl AppState {
    /// Creates the initial application state rooted at `start_dir`.
    #[must_use]
    pub fn new(start_dir: PathBuf) -> Self {
        Self::with_clock(start_dir, Arc::new(SystemClock))
    }

    /// Creates the initial application state with an injected clock.
    #[must_use]
    pub fn with_clock(start_dir: PathBuf, clock: Arc<dyn Clock>) -> Self {
        Self {
            focus: Focus::Viewport,
            tabs: TabSet::new(),
            explorer: ExplorerState::new(VPath::local(start_dir)),
            overlay: Overlay::None,
            cli: CliState::default(),
            status: StatusLine::default(),
            config: Config::default(),
            config_path: None,
            messages: Vec::new(),
            clock,
            pending_key: None,
            viewport_size: (0, 0),
            dirty: false,
            should_quit: false,
            fatal_error: None,
        }
    }

    /// Applies a loaded configuration, recording warnings for `:messages` and surfacing errors in the status line.
    pub fn apply_loaded_config(&mut self, outcome: LoadOutcome) {
        self.config.show_hidden = outcome.config.general.show_hidden;
        self.explorer.show_hidden = outcome.config.general.show_hidden;
        self.explorer.sort = outcome.config.general.sort;
        self.explorer.sort_reverse = outcome.config.general.sort_reverse;
        self.explorer.dirs_first = outcome.config.general.dirs_first;
        self.config.file = outcome.config;
        self.config_path = outcome.path;
        for warning in outcome.warnings {
            self.messages.push((MessageLevel::Warn, warning));
        }
        if let Some(error) = outcome.error {
            self.messages.push((MessageLevel::Error, error.clone()));
            self.status.set_error(error);
        }
    }

    /// Sets an informational status message expiring 4 s from the state's clock.
    pub fn set_info(&mut self, text: impl Into<String>) {
        self.status.set_info_at(text, self.clock.now());
    }

    /// Sets a warning status message expiring 4 s from the state's clock.
    pub fn set_warn(&mut self, text: impl Into<String>) {
        self.status.set_warn_at(text, self.clock.now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_loaded_config_surfaces_malformed_error_in_status_line() {
        let mut app = AppState::new(PathBuf::from("/tmp"));
        let outcome = LoadOutcome {
            config: FileConfig::default(),
            path: Some(PathBuf::from("/tmp/config.toml")),
            warnings: Vec::new(),
            error: Some("config /tmp/config.toml: parse error".to_owned()),
        };

        app.apply_loaded_config(outcome);

        let status = app.status.message.as_ref().expect("status error");
        assert_eq!(status.level, MessageLevel::Error);
        assert!(status.text.contains("parse error"));
        assert_eq!(app.messages.len(), 1);
        assert_eq!(app.messages[0].0, MessageLevel::Error);
    }

    #[test]
    fn apply_loaded_config_records_warnings_and_applies_show_hidden() {
        let mut app = AppState::new(PathBuf::from("/tmp"));
        let mut file_cfg = FileConfig::default();
        file_cfg.general.show_hidden = true;
        let outcome = LoadOutcome {
            config: file_cfg,
            path: Some(PathBuf::from("/tmp/config.toml")),
            warnings: vec!["unknown config key: foo".to_owned()],
            error: None,
        };

        app.apply_loaded_config(outcome);

        assert!(app.config.show_hidden);
        assert!(app.explorer.show_hidden);
        assert!(app.status.message.is_none());
        assert_eq!(
            app.messages,
            vec![(MessageLevel::Warn, "unknown config key: foo".to_owned())]
        );
    }
}
