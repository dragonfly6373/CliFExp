use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use clifexp_engine::exec::OutputLink;
use clifexp_platform::bookmarks::ResolvedBookmark;
use clifexp_platform::config::{Config as FileConfig, IconTheme, LoadOutcome, SortBy};
use clifexp_platform::git::{GitBadge, GitRepoStatus};
use clifexp_platform::listing::{ListOptions, is_dir_like};
use clifexp_platform::meta::Entry;
use clifexp_platform::path::normalize_user_path;
use clifexp_platform::print::{CupsEndpoint, PrintBackendKind, PrintJobOptions, PrinterInfo};
use clifexp_platform::vfs::VPath;
use clifexp_render::doc::StyledDoc;
use clifexp_render::text;
use nucleo_matcher::Matcher;

use clifexp_engine::journal::Journal;

use crate::command::ReplyTx;
use crate::event::Effect;
use crate::image::{DEFAULT_IMAGE_TARGET, DecodedImage, FILMSTRIP_LEN, MAX_DECODE_SIDE, fit_within};
use crate::preview::PreviewContent;

use crate::state::cli::CliState;
use crate::state::clock::{Clock, SystemClock};
use crate::state::doc_view::{DocSearch, DocView, ViewMode};
use crate::state::doc_windows::DocWindows;
use crate::state::filter::{filter_entries, new_matcher};
use crate::state::history::NavHistory;
use crate::state::image_windows::ImageWindows;
use crate::state::keymap::PendingKey;
use crate::state::req::{ReqId, ReqSlot};

/// Duration before an info or warning status message expires (4 s).
pub const INFO_MESSAGE_TTL: Duration = Duration::from_secs(4);

/// Debounce delay before loading a preview on cursor movement (80 ms).
pub const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(80);

/// Maximum number of matches returned by Search Home (`Ctrl+Shift+F`).
pub const SEARCH_HOME_MAX_RESULTS: usize = 1_000;

/// Operation carried by the desktop file clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileClipboardOp {
    /// Copy files into the target folder.
    Copy,
    /// Move files into the target folder and clear the clipboard after paste.
    Cut,
}

/// File paths staged for cut or copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClipboard {
    /// Whether paste copies or moves the staged paths.
    pub op: FileClipboardOp,
    /// Paths currently staged for paste.
    pub paths: Vec<PathBuf>,
}

impl FileClipboard {
    /// Returns `true` when `path` is currently staged as a cut entry.
    #[must_use]
    pub fn is_cut(&self, path: &Path) -> bool {
        self.op == FileClipboardOp::Cut && self.paths.iter().any(|p| p == path)
    }
}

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
    /// Decoded RGBA pixels of the active image, fitted to `AppState::image_target`.
    pub decoded: Option<Arc<DecodedImage>>,
    /// Decode error of the active image, shown as the modal body.
    pub error: Option<String>,
    /// Zoom in percent of the source size; `None` fits the image to the view box.
    pub zoom: Option<u16>,
    /// Clockwise quarter turns, 0 to 3.
    pub quarter_turns: u8,
    /// Whether the modal fills the whole window or terminal.
    pub fullscreen: bool,
    /// Filmstrip thumbnails by path (`None` when decoding failed). Only paths near the filmstrip window are kept.
    pub thumbnails: BTreeMap<PathBuf, Option<Arc<DecodedImage>>>,
    /// Explorer `(filter_gen, entries_gen)` the gallery was built from; a change rebuilds the gallery.
    pub listing: (u64, u64),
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
            decoded: None,
            error: None,
            zoom: None,
            quarter_turns: 0,
            fullscreen: false,
            thumbnails: BTreeMap::new(),
            listing: (0, 0),
        }
    }

    /// Gallery indices shown in the filmstrip: up to `FILMSTRIP_LEN` images around the active one.
    #[must_use]
    pub fn filmstrip_range(&self) -> std::ops::Range<usize> {
        let len = self.gallery.len();
        let start = self
            .index
            .saturating_sub(FILMSTRIP_LEN / 2)
            .min(len.saturating_sub(FILMSTRIP_LEN));
        start..(start + FILMSTRIP_LEN).min(len)
    }

    /// The view box in source orientation: width and height swap on odd quarter turns.
    #[must_use]
    pub const fn oriented_box(&self, view_box: (u32, u32)) -> (u32, u32) {
        if self.quarter_turns % 2 == 1 {
            (view_box.1, view_box.0)
        } else {
            view_box
        }
    }

    /// Zoom that fits the source into `view_box`, in percent of the source size.
    #[must_use]
    pub fn fit_percent(&self, view_box: (u32, u32)) -> Option<u16> {
        let (w, _) = self.decoded_size?;
        let (fit_w, _) = fit_within(self.decoded_size?, self.oriented_box(view_box));
        let percent = (u64::from(fit_w) * 100 + u64::from(w) / 2) / u64::from(w.max(1));
        Some(u16::try_from(percent.max(1)).unwrap_or(u16::MAX))
    }

    /// Zoom shown to the user: the explicit zoom, or the fit percentage.
    #[must_use]
    pub fn display_percent(&self, view_box: (u32, u32)) -> Option<u16> {
        self.zoom.or_else(|| self.fit_percent(view_box))
    }

    /// Pixel size the worker decodes to for `view_box`, given the zoom and rotation.
    #[must_use]
    pub fn decode_target(&self, view_box: (u32, u32)) -> (u32, u32) {
        let oriented = self.oriented_box(view_box);
        let target = match (self.zoom, self.decoded_size) {
            (Some(percent), Some((w, h))) => {
                let scale = |dim: u32| {
                    let scaled = (u64::from(dim) * u64::from(percent)).div_ceil(100);
                    u32::try_from(scaled.clamp(1, u64::from(dim))).unwrap_or(dim)
                };
                (scale(w), scale(h))
            }
            (None, Some(source)) => fit_within(source, oriented),
            (_, None) => oriented,
        };
        fit_within(target, (MAX_DECODE_SIDE, MAX_DECODE_SIDE))
    }

    /// Returns `true` while the active image has neither pixels nor an error.
    #[must_use]
    pub const fn is_loading(&self) -> bool {
        self.decoded.is_none() && self.error.is_none()
    }

    /// Paths of the next and previous images (wrapping, without duplicates) to prefetch.
    #[must_use]
    pub fn neighbor_paths(&self) -> Vec<PathBuf> {
        let len = self.gallery.len();
        if len < 2 {
            return Vec::new();
        }
        let next = (self.index + 1) % len;
        let prev = (self.index + len - 1) % len;
        let mut paths = vec![self.gallery[next].clone()];
        if prev != next {
            paths.push(self.gallery[prev].clone());
        }
        paths
    }

    /// Advances to the next image, wrapping at the end of the gallery; `false` for fewer than two images.
    pub fn next_image(&mut self) -> bool {
        if self.gallery.len() < 2 {
            return false;
        }
        self.index = (self.index + 1) % self.gallery.len();
        true
    }

    /// Moves to the previous image, wrapping to the end of the gallery; `false` for fewer than two images.
    pub fn prev_image(&mut self) -> bool {
        if self.gallery.len() < 2 {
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
    /// Answer a question asked by a running command; `allow_all` adds the "all" answer.
    Command {
        /// Command request that asked.
        req: ReqId,
        /// Channel the answer is sent on.
        reply: ReplyTx,
        /// Whether `a` (all) is a valid answer.
        allow_all: bool,
    },
    /// Overwrite an existing file with exported document text.
    Export {
        /// File to write.
        path: VPath,
        /// Text to write.
        text: Arc<str>,
    },
    /// Confirm setting an image as the desktop background on platforms without a system preview.
    Wallpaper {
        /// Image path to set as the desktop background.
        path: PathBuf,
    },
    /// Confirm sending a PDF job to a CUPS printer in the TUI.
    Print {
        /// PDF file path to print.
        path: PathBuf,
        /// Display title of the print job.
        title: String,
        /// Selected CUPS printer and job options.
        options: PrintJobOptions,
        /// Host where the CUPS printer lives.
        host: String,
    },
}

/// State for the desktop CUPS fallback print dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintDialogState {
    /// PDF file path to print.
    pub path: PathBuf,
    /// Display file name shown in the dialog.
    pub title: String,
    /// Printers returned by CUPS, with the default printer first.
    pub printers: Vec<PrinterInfo>,
    /// Target CUPS host name.
    pub host: String,
    /// CUPS endpoint that supplied the printer list.
    pub endpoint: Option<CupsEndpoint>,
    /// Index of the selected printer in `printers`.
    pub selected_printer: usize,
    /// Number of copies to print.
    pub copies: u32,
    /// Optional page-range expression (empty means all pages).
    pub page_range: String,
    /// Validation error message, if any.
    pub error: Option<String>,
}

/// Command line submitted to the engine and still running on a worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningCommand {
    /// Request identifier of the run.
    pub req: ReqId,
    /// Raw command line as typed.
    pub line: String,
}

/// Bookkeeping for engine commands (T033).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandState {
    /// Issues request identifiers for command runs.
    pub req: ReqSlot,
    /// Commands submitted and not finished yet.
    pub running: Vec<RunningCommand>,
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
    /// File the document is rendered from; `None` for built-in pages such as Help.
    pub source: Option<VPath>,
    /// Viewer state: rendered document, view mode, scroll, search and TOC.
    pub view: DocView,
}

impl DocTabState {
    /// Whether this is the generated Help page.
    #[must_use]
    pub fn is_help(&self) -> bool {
        self.source.is_none() && self.path == Path::new(HELP_PATH)
    }
}

/// State for the reusable command Output tab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutputTabState {
    /// Command header displayed at the top of the Output tab.
    pub command: String,
    /// Output lines, starting with the `$ command` header line.
    pub lines: Vec<String>,
    /// `lines` rendered by the plain-text renderer.
    pub doc: Arc<StyledDoc>,
    /// Vertical scroll offset in lines.
    pub scroll: usize,
    /// In-document search.
    pub search: DocSearch,
    /// Whether command output is still loading.
    pub loading: bool,
    /// Result links (line index into `lines`) for grep/find output, opened by Enter (T058).
    pub links: Vec<OutputLink>,
    /// Line cursor, a display line, shown and moved by the scroll keys while the tab has result links.
    pub cursor: usize,
    /// Web addresses found in `lines`, opened in the browser (T050).
    pub urls: Vec<OutputUrl>,
    /// Whether opening a result link reveals it in the Explorer instead of opening the file.
    pub reveal_on_open: bool,
}

/// Web address on one output line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputUrl {
    /// Line index into `OutputTabState::lines`.
    pub line: usize,
    /// The `http://` or `https://` address.
    pub url: String,
}

/// What a result line opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultTarget<'a> {
    /// A path, or a file at a line, produced by the command.
    Link(&'a OutputLink),
    /// A web address found in the line.
    Url(&'a str),
}

impl OutputTabState {
    /// Returns the number of display lines.
    #[must_use]
    pub fn total_lines(&self) -> usize {
        self.doc.len()
    }

    /// Display line of the cursor while the tab has result links.
    #[must_use]
    pub fn link_cursor(&self) -> Option<usize> {
        self.has_targets().then_some(self.cursor)
    }

    /// Whether any line opens a path, a file at a line or a web address.
    #[must_use]
    pub fn has_targets(&self) -> bool {
        !self.links.is_empty() || !self.urls.is_empty()
    }

    /// Web address found on display line `line`.
    #[must_use]
    pub fn url_at(&self, line: usize) -> Option<&str> {
        self.urls
            .iter()
            .find(|url| url.line == line)
            .map(|url| url.url.as_str())
    }

    /// What display line `line` opens; command links come before web addresses.
    #[must_use]
    pub fn target_at(&self, line: usize) -> Option<ResultTarget<'_>> {
        self.links
            .iter()
            .find(|link| link.line == line)
            .map(ResultTarget::Link)
            .or_else(|| {
                self.urls
                    .iter()
                    .find(|url| url.line == line)
                    .map(|url| ResultTarget::Url(&url.url))
            })
    }

    /// Result link on the cursor line.
    #[must_use]
    pub fn link_at_cursor(&self) -> Option<&OutputLink> {
        self.links.iter().find(|link| link.line == self.cursor)
    }

    /// Creates the Output tab content for `command` and its `lines`.
    #[must_use]
    pub fn new(command: String, lines: Vec<String>) -> Self {
        let doc = Arc::new(output_doc(&lines));
        let urls = lines
            .iter()
            .enumerate()
            .filter_map(|(line, text)| {
                first_url(text).map(|url| OutputUrl {
                    line,
                    url: url.to_owned(),
                })
            })
            .collect();
        Self {
            command,
            lines,
            doc,
            urls,
            ..Self::default()
        }
    }
}

const URL_SCHEMES: [&str; 2] = ["https://", "http://"];
const URL_TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', ')', ']', '}', '"', '\'', '>'];

/// First `http://` or `https://` address in `text`, without trailing punctuation.
#[must_use]
pub fn first_url(text: &str) -> Option<&str> {
    let start = URL_SCHEMES.iter().filter_map(|scheme| text.find(scheme)).min()?;
    let rest = &text[start..];
    let end = rest
        .find(|ch: char| ch.is_whitespace() || matches!(ch, '<' | '"' | '`'))
        .unwrap_or(rest.len());
    let url = rest[..end].trim_end_matches(URL_TRAILING);
    URL_SCHEMES
        .iter()
        .any(|scheme| url.len() > scheme.len() && url.starts_with(scheme))
        .then_some(url)
}

/// Content rows of the output panel until it is resized.
pub const OUTPUT_PANEL_ROWS: usize = 10;

/// Fewest content rows of the output panel.
pub const OUTPUT_PANEL_MIN_ROWS: usize = 3;

/// Most content rows of the output panel.
pub const OUTPUT_PANEL_MAX_ROWS: usize = 200;

/// Rows of the active view the terminal keeps when the output panel grows.
pub const OUTPUT_PANEL_VIEW_ROWS: u16 = 3;

/// Expandable command output panel above the CLI input line (adr/0021, T050).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputPanelState {
    /// Last multi-line result: `command` is the command line and `lines` the output without a `$` header.
    pub result: Option<OutputTabState>,
    /// Whether the panel is shown.
    pub open: bool,
    /// Whether keys go to the panel instead of the active tab.
    pub focused: bool,
    /// Content rows asked for, resized with keys or by dragging; kept for the session.
    pub height: usize,
    /// First line of the line selection; the selection runs to the cursor.
    pub anchor: Option<usize>,
}

impl Default for OutputPanelState {
    fn default() -> Self {
        Self {
            result: None,
            open: false,
            focused: false,
            height: OUTPUT_PANEL_ROWS,
            anchor: None,
        }
    }
}

impl OutputPanelState {
    /// The result while the panel is shown.
    #[must_use]
    pub fn shown(&self) -> Option<&OutputTabState> {
        self.result.as_ref().filter(|_| self.open)
    }

    /// Selected lines, first to last, while a selection is active.
    #[must_use]
    pub fn selection(&self) -> Option<(usize, usize)> {
        let cursor = self.result.as_ref()?.cursor;
        self.anchor.map(|anchor| (anchor.min(cursor), anchor.max(cursor)))
    }
}

fn output_doc(lines: &[String]) -> StyledDoc {
    text::render_lines(lines.iter().map(String::as_str), 0)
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
    /// Settings page.
    Settings(SettingsState),
}

/// State of the Settings tab.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsState {
    /// Selected row among the settings shown on this surface.
    pub cursor: usize,
}

/// Title of the Settings tab.
pub const SETTINGS_TITLE: &str = "Settings";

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
        self.open_doc_canonical(VPath::local(path), &canonical).0
    }

    /// Opens a document tab for `source` using `canonical` for deduplication, returning `(id, created)`.
    pub fn open_doc_canonical(&mut self, source: VPath, canonical: &Path) -> (TabId, bool) {
        let path = source.path.clone();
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
                source: Some(source),
                view: DocView {
                    loading: true,
                    ..DocView::default()
                },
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
                *out = OutputTabState::new(command, lines);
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
            kind: TabKind::Output(OutputTabState::new(command, lines)),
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
            TabKind::Explorer | TabKind::Settings(_) => false,
            TabKind::Document(doc) => {
                if doc.view.loading == loading {
                    false
                } else {
                    doc.view.loading = loading;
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
    #[allow(clippy::should_implement_trait)]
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

    /// Opens the Settings tab or focuses it if already open.
    pub fn open_settings(&mut self) -> TabId {
        if let Some(idx) = self
            .tabs
            .iter()
            .position(|tab| matches!(tab.kind, TabKind::Settings(_)))
        {
            self.active = idx;
            return self.tabs[idx].id;
        }
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            title: SETTINGS_TITLE.to_owned(),
            kind: TabKind::Settings(SettingsState::default()),
        });
        self.active = self.tabs.len() - 1;
        id
    }

    /// Opens the Help tab, empty until rendered, or focuses it if already open.
    pub fn open_help(&mut self) -> TabId {
        for (idx, tab) in self.tabs.iter().enumerate() {
            if matches!(&tab.kind, TabKind::Document(doc) if doc.is_help()) {
                self.active = idx;
                return tab.id;
            }
        }
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            title: HELP_PATH.to_owned(),
            kind: TabKind::Document(DocTabState {
                path: PathBuf::from(HELP_PATH),
                canonical_path: PathBuf::from(HELP_PATH),
                source: None,
                view: DocView::new(ViewMode::Formatted),
            }),
        });
        self.active = self.tabs.len() - 1;
        id
    }
}

/// Path and title of the Help tab, which is generated rather than read from a file.
pub const HELP_PATH: &str = "Help";

/// Default visible row count when terminal height is not yet known.
pub const DEFAULT_VISIBLE_ROWS: usize = 20;

/// Rows occupied by tab bar, status line, and CLI line around a document.
pub const DOC_CHROME_ROWS: u16 = 3;

/// Rows occupied by tab bar, explorer header, status line, and CLI line.
pub const EXPLORER_CHROME_ROWS: u16 = 4;

/// Cache key invalidating formatted explorer rows when layout or listing changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowCacheKey {
    /// Viewport width in cells.
    pub width: u16,
    /// Active sort column.
    pub sort: SortBy,
    /// Whether sort order is reversed.
    pub sort_reverse: bool,
    /// Whether directories are sorted before files.
    pub dirs_first: bool,
    /// Filter generation counter.
    pub filter_gen: u64,
    /// Entries generation counter.
    pub entries_gen: u64,
    /// Git status generation counter.
    pub git_gen: u64,
    /// Entry count snapshot.
    pub entries_len: usize,
    /// Configured date format string.
    pub date_format: String,
    /// Whether ASCII-only glyphs are active.
    pub ascii: bool,
    /// Whether colors are disabled.
    pub no_color: bool,
    /// Explorer icon theme.
    pub icon_theme: IconTheme,
}

/// Pre-formatted text cells for a single explorer row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedRow {
    /// Git status badge cell.
    pub badge: String,
    /// Structured Git badge for styling.
    pub badge_kind: Option<GitBadge>,
    /// Icon glyph shown before the name; empty without an icon theme.
    pub icon: &'static str,
    /// Display name cell (including symlink target or error tag).
    pub name: String,
    /// Matched character indices in `name` for active filter highlighting.
    pub match_indices: Vec<u32>,
    /// Right-aligned human-readable size cell.
    pub size: String,
    /// Formatted modification time cell.
    pub mtime: String,
    /// Formatted permissions cell.
    pub perms: String,
}

/// Sparse cache of formatted explorer rows for the current render key.
#[derive(Debug, Clone)]
pub struct RowFormatCache {
    /// Active key for cached rows.
    pub key: RowCacheKey,
    /// Cached rows keyed by entry index.
    pub rows: HashMap<usize, CachedRow>,
}

impl RowFormatCache {
    /// Creates an empty cache for `key`.
    #[must_use]
    pub fn new(key: RowCacheKey) -> Self {
        Self {
            key,
            rows: HashMap::new(),
        }
    }

    /// Clears cached rows if `key` differs from the current cache key.
    pub fn ensure_key(&mut self, key: &RowCacheKey) {
        if &self.key != key {
            self.key = key.clone();
            self.rows.clear();
        }
    }
}

/// State for the Explorer right-hand preview pane.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreviewState {
    /// Path whose preview is currently loaded.
    pub path: Option<VPath>,
    /// Loaded preview content.
    pub content: Option<PreviewContent>,
    /// Path waiting for the debounce timer to fire.
    pub pending_path: Option<VPath>,
    /// Monotonic deadline when `pending_path` should be loaded.
    pub deadline: Option<Instant>,
    /// Whether a preview load is currently in flight.
    pub loading: bool,
    /// Request tracker for dropping stale preview responses.
    pub req: ReqSlot,
    /// Path shown instead of the selected entry (desktop Properties), until the selection changes.
    pub pinned: Option<PreviewPin>,
    /// Document viewer state of the pane; a document window opened from the pane starts from its view mode.
    pub doc: DocView,
    /// Text width of the pane in cells reported by the desktop; 0 means the TUI rule ([`preview_pane_columns`]).
    pub cols: usize,
    /// Pixel width of the pane reported by the desktop for PDF first-page raster previews.
    pub pixel_width: u32,
    /// Largest texture side the desktop renderer accepts for the pane's PDF first-page raster.
    pub max_texture_side: u32,
}

/// Columns of the TUI preview pane in a viewport `width` cells wide (40%).
#[must_use]
pub const fn preview_pane_columns(width: u16) -> u16 {
    width / 5 * 2 + width % 5 * 2 / 5
}

/// Columns the TUI preview pane spends on its border and padding.
pub const PREVIEW_PANE_CHROME: u16 = 3;

/// A preview target chosen explicitly rather than by the Explorer cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPin {
    /// Path being previewed.
    pub path: PathBuf,
    /// Selected entry when the pin was made; a different selection drops the pin.
    pub anchor: Option<PathBuf>,
}

impl PreviewState {
    /// Clears loaded and pending preview state and invalidates in-flight loads.
    pub fn clear(&mut self) {
        self.path = None;
        self.content = None;
        self.pending_path = None;
        self.deadline = None;
        self.loading = false;
        self.pinned = None;
        let _ = self.req.next();
    }
}

/// Explorer viewport state.
#[derive(Debug)]
pub struct ExplorerState {
    /// Current working directory.
    pub cwd: VPath,
    /// Loaded directory entries.
    pub entries: Vec<Entry>,
    /// Filtered entry indices when a live filter is active (`None` when unfiltered).
    pub filtered: Option<Vec<usize>>,
    /// Selected row index within the visible list.
    pub cursor: usize,
    /// Vertical scroll offset.
    pub scroll: usize,
    /// Active live filter query.
    pub filter: String,
    /// Generation counter incremented when the filter changes.
    pub filter_gen: u64,
    /// Generation counter incremented when entries are replaced.
    pub entries_gen: u64,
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
    /// Whether the next Git status load should bypass the per-repo cache.
    pub pending_git_refresh: bool,
    /// Request tracker for directory loads.
    pub dir_req: ReqSlot,
    /// Latest Git repository status for the current directory.
    pub git: Option<GitRepoStatus>,
    /// Generation counter incremented when Git status changes.
    pub git_gen: u64,
    /// Request tracker for Git status loads.
    pub git_req: ReqSlot,
    /// Request tracker for async file classification on open.
    pub open_req: ReqSlot,
    /// Whether directory loads also count the children of each sub-directory (desktop Size column).
    pub child_counts_enabled: bool,
    /// Child counts of the current directory's sub-directories, keyed by entry name.
    pub child_counts: BTreeMap<String, usize>,
    /// Request tracker for child-count loads.
    pub child_req: ReqSlot,
    /// Back/forward directory history.
    pub history: NavHistory,
    /// Right-hand preview pane state.
    pub preview: PreviewState,
    /// Lazily populated formatted row cache.
    pub row_cache: RefCell<Option<RowFormatCache>>,
    /// Reusable fuzzy matcher instance.
    pub matcher: RefCell<Option<Matcher>>,
}

impl Clone for ExplorerState {
    fn clone(&self) -> Self {
        Self {
            cwd: self.cwd.clone(),
            entries: self.entries.clone(),
            filtered: self.filtered.clone(),
            cursor: self.cursor,
            scroll: self.scroll,
            filter: self.filter.clone(),
            filter_gen: self.filter_gen,
            entries_gen: self.entries_gen,
            show_hidden: self.show_hidden,
            sort: self.sort,
            sort_reverse: self.sort_reverse,
            dirs_first: self.dirs_first,
            pending_select: self.pending_select.clone(),
            pending_git_refresh: self.pending_git_refresh,
            dir_req: self.dir_req,
            git: self.git.clone(),
            git_gen: self.git_gen,
            git_req: self.git_req,
            open_req: self.open_req,
            child_counts_enabled: self.child_counts_enabled,
            child_counts: self.child_counts.clone(),
            child_req: self.child_req,
            history: self.history.clone(),
            preview: self.preview.clone(),
            row_cache: RefCell::new(None),
            matcher: RefCell::new(None),
        }
    }
}

impl PartialEq for ExplorerState {
    fn eq(&self, other: &Self) -> bool {
        self.cwd == other.cwd
            && self.entries == other.entries
            && self.filtered == other.filtered
            && self.cursor == other.cursor
            && self.scroll == other.scroll
            && self.filter == other.filter
            && self.filter_gen == other.filter_gen
            && self.entries_gen == other.entries_gen
            && self.show_hidden == other.show_hidden
            && self.sort == other.sort
            && self.sort_reverse == other.sort_reverse
            && self.dirs_first == other.dirs_first
            && self.pending_select == other.pending_select
            && self.pending_git_refresh == other.pending_git_refresh
            && self.dir_req == other.dir_req
            && self.git == other.git
            && self.git_gen == other.git_gen
            && self.git_req == other.git_req
            && self.open_req == other.open_req
            && self.child_counts_enabled == other.child_counts_enabled
            && self.child_counts == other.child_counts
            && self.child_req == other.child_req
            && self.history == other.history
            && self.preview == other.preview
    }
}

impl Eq for ExplorerState {}

impl ExplorerState {
    /// Creates an empty explorer state rooted at `cwd`.
    #[must_use]
    pub fn new(cwd: VPath) -> Self {
        Self {
            cwd,
            entries: Vec::new(),
            filtered: None,
            cursor: 0,
            scroll: 0,
            filter: String::new(),
            filter_gen: 0,
            entries_gen: 0,
            show_hidden: false,
            sort: SortBy::Name,
            sort_reverse: false,
            dirs_first: true,
            pending_select: None,
            pending_git_refresh: false,
            dir_req: ReqSlot::new(),
            git: None,
            git_gen: 0,
            git_req: ReqSlot::new(),
            open_req: ReqSlot::new(),
            child_counts_enabled: false,
            child_counts: BTreeMap::new(),
            child_req: ReqSlot::new(),
            history: NavHistory::new(),
            preview: PreviewState {
                path: None,
                content: None,
                pending_path: None,
                deadline: None,
                loading: false,
                req: ReqSlot::new(),
                pinned: None,
                doc: DocView::new(ViewMode::Formatted),
                cols: 0,
                pixel_width: 0,
                max_texture_side: crate::pdf_raster::PDF_DEFAULT_TEXTURE_SIDE,
            },
            row_cache: RefCell::new(None),
            matcher: RefCell::new(None),
        }
    }

    /// Returns `true` when a live filter query is active.
    #[must_use]
    pub fn is_filtered(&self) -> bool {
        !self.filter.is_empty()
    }

    /// Returns the number of visible entries (filtered if a filter is active).
    #[must_use]
    pub fn visible_len(&self) -> usize {
        self.filtered.as_ref().map_or(self.entries.len(), Vec::len)
    }

    /// Maps a visible row index to its underlying index in `entries`.
    #[must_use]
    pub fn visible_entry_index(&self, row: usize) -> Option<usize> {
        match &self.filtered {
            Some(indices) => indices.get(row).copied(),
            None => (row < self.entries.len()).then_some(row),
        }
    }

    /// Returns the entry at visible row `row`, if in bounds.
    #[must_use]
    pub fn visible_entry(&self, row: usize) -> Option<&Entry> {
        self.visible_entry_index(row)
            .and_then(|idx| self.entries.get(idx))
    }

    /// Finds the visible row index of the first entry named `name`.
    #[must_use]
    pub fn visible_position_by_name(&self, name: &str) -> Option<usize> {
        match &self.filtered {
            Some(indices) => indices
                .iter()
                .position(|&idx| self.entries.get(idx).is_some_and(|e| e.name == name)),
            None => self.entries.iter().position(|e| e.name == name),
        }
    }

    /// Returns the underlying index in `entries` of the currently selected row.
    #[must_use]
    pub fn selected_entry_index(&self) -> Option<usize> {
        self.visible_entry_index(self.cursor)
    }

    /// Computes the number of visible data rows for a terminal size.
    #[must_use]
    pub fn visible_rows(viewport_size: (u16, u16)) -> usize {
        if viewport_size.1 == 0 {
            DEFAULT_VISIBLE_ROWS
        } else {
            usize::from(viewport_size.1.saturating_sub(EXPLORER_CHROME_ROWS)).max(1)
        }
    }

    /// Clamps cursor and scroll offset so the cursor stays within the visible window.
    pub fn ensure_cursor_visible(&mut self, visible_rows: usize) {
        let len = self.visible_len();
        if len == 0 {
            self.cursor = 0;
            self.scroll = 0;
            return;
        }
        let last = len - 1;
        if self.cursor > last {
            self.cursor = last;
        }
        let page = visible_rows.max(1);
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + page {
            self.scroll = self.cursor + 1 - page;
        }
        let max_scroll = len.saturating_sub(page);
        if self.scroll > max_scroll {
            self.scroll = max_scroll;
        }
    }

    /// Moves the cursor down by `steps` rows with clamping and scroll-follow.
    pub fn move_cursor_down(&mut self, steps: usize, visible_rows: usize) -> bool {
        let len = self.visible_len();
        if len == 0 {
            return false;
        }
        let prev = (self.cursor, self.scroll);
        let last = len - 1;
        self.cursor = self.cursor.saturating_add(steps).min(last);
        self.ensure_cursor_visible(visible_rows);
        (self.cursor, self.scroll) != prev
    }

    /// Moves the cursor up by `steps` rows with clamping and scroll-follow.
    pub fn move_cursor_up(&mut self, steps: usize, visible_rows: usize) -> bool {
        if self.visible_len() == 0 {
            return false;
        }
        let prev = (self.cursor, self.scroll);
        self.cursor = self.cursor.saturating_sub(steps);
        self.ensure_cursor_visible(visible_rows);
        (self.cursor, self.scroll) != prev
    }

    /// Moves the cursor to the first entry.
    pub fn move_cursor_first(&mut self) -> bool {
        if self.cursor == 0 && self.scroll == 0 {
            return false;
        }
        self.cursor = 0;
        self.scroll = 0;
        true
    }

    /// Moves the cursor to the last entry with scroll-follow.
    pub fn move_cursor_last(&mut self, visible_rows: usize) -> bool {
        let Some(last) = self.visible_len().checked_sub(1) else {
            return false;
        };
        let prev = (self.cursor, self.scroll);
        self.cursor = last;
        self.ensure_cursor_visible(visible_rows);
        (self.cursor, self.scroll) != prev
    }

    /// Updates the filter text, recomputes filtered indices, and preserves cursor if it still matches.
    pub fn set_filter(&mut self, value: &str) {
        if self.filter == value {
            return;
        }
        let prev_entry = self.selected_entry_index();
        self.filter.clear();
        self.filter.push_str(value);
        self.filter_gen = self.filter_gen.wrapping_add(1);
        if self.filter.is_empty() {
            self.filtered = None;
            self.cursor = prev_entry.filter(|&i| i < self.entries.len()).unwrap_or(0);
            if self.entries.is_empty() {
                self.scroll = 0;
            }
        } else {
            let mut slot = self.matcher.borrow_mut();
            let matcher = slot.get_or_insert_with(new_matcher);
            let matched = filter_entries(&self.entries, &self.filter, matcher);
            self.cursor = prev_entry
                .and_then(|target| matched.iter().position(|&idx| idx == target))
                .unwrap_or(0);
            if matched.is_empty() {
                self.scroll = 0;
            }
            self.filtered = Some(matched);
        }
    }

    /// Recomputes `filtered` against the current `entries` without changing `filter`.
    pub fn recompute_filter(&mut self) {
        if self.filter.is_empty() {
            self.filtered = None;
            return;
        }
        let mut slot = self.matcher.borrow_mut();
        let matcher = slot.get_or_insert_with(new_matcher);
        self.filtered = Some(filter_entries(&self.entries, &self.filter, matcher));
        self.filter_gen = self.filter_gen.wrapping_add(1);
    }

    /// Clears the filter text and restores cursor to the previously selected entry.
    pub fn clear_filter(&mut self) {
        if self.filter.is_empty() && self.filtered.is_none() {
            return;
        }
        let prev_entry = self.selected_entry_index();
        self.filter.clear();
        self.filtered = None;
        self.filter_gen = self.filter_gen.wrapping_add(1);
        self.cursor = prev_entry.filter(|&i| i < self.entries.len()).unwrap_or(0);
        if self.entries.is_empty() {
            self.scroll = 0;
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
        self.visible_entry(self.cursor)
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

    /// Issues an `Effect::CountChildren` request for the sub-directories of the current listing.
    ///
    /// Returns `None` when child counts are disabled or the listing has no directories.
    pub fn request_child_counts(&mut self) -> Option<Effect> {
        if !self.child_counts_enabled {
            return None;
        }
        let dirs: Vec<String> = self
            .entries
            .iter()
            .filter(|e| is_dir_like(e.kind))
            .map(|e| e.name.clone())
            .collect();
        if dirs.is_empty() {
            return None;
        }
        let req = self.child_req.next();
        Some(Effect::CountChildren {
            req,
            path: self.cwd.clone(),
            dirs,
            show_hidden: self.show_hidden,
        })
    }

    /// Issues a new `Effect::LoadGitStatus` request for `path`.
    pub fn request_git_load(&mut self, path: VPath, force_refresh: bool) -> Effect {
        let req = self.git_req.next();
        Effect::LoadGitStatus {
            req,
            path,
            force_refresh,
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
    /// Local UTC offset in seconds, used by commands that print times (`ls -l`, `:log`).
    pub utc_offset_secs: i64,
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
    /// Largest pixel size the frontend can show an image at; decodes are downscaled to fit it.
    pub image_target: (u32, u32),
    /// Whether the frontend shows a filmstrip, so thumbnails are decoded for the image modal.
    pub image_thumbnails: bool,
    /// Whether the frontend opens documents in their own windows instead of document tabs.
    pub windows_supported: bool,
    /// Open desktop document windows.
    pub windows: DocWindows,
    /// Open desktop image windows.
    pub image_windows: ImageWindows,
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
    /// Engine commands in flight.
    pub commands: CommandState,
    /// Session journal of file operations (`:log`).
    pub journal: Journal,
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
    /// Command output panel above the CLI line.
    pub output_panel: OutputPanelState,
    /// Text the frontend puts on the system clipboard at its next frame.
    pub clipboard: Option<String>,
    /// Staged file paths for cut or copy.
    pub file_clipboard: Option<FileClipboard>,
    /// File clipboard update waiting for the desktop frontend to write (`Some(Some(_))`) or clear (`Some(None)`).
    pub pending_file_clipboard: Option<Option<FileClipboard>>,
    /// Signals the desktop frontend to read the OS file clipboard and dispatch `AppEvent::PasteFiles`.
    pub pending_paste_request: bool,
    /// Sidebar bookmarks loaded from `bookmarks.toml`.
    pub bookmarks: Vec<ResolvedBookmark>,
    /// Resolved path of `bookmarks.toml`.
    pub bookmarks_path: Option<PathBuf>,
    /// Request tracker for Search Home jobs.
    pub search_home_req: ReqSlot,
    /// Result of probing the print service (`None` until checked).
    pub print_availability: Option<Result<PrintBackendKind, String>>,
    /// Open desktop CUPS fallback print dialog, when active.
    pub print_dialog: Option<PrintDialogState>,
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
            image_target: DEFAULT_IMAGE_TARGET,
            image_thumbnails: false,
            windows_supported: false,
            windows: DocWindows::new(),
            image_windows: ImageWindows::new(),
            cli: CliState::default(),
            status: StatusLine::default(),
            config: Config::default(),
            config_path: None,
            messages: Vec::new(),
            commands: CommandState::default(),
            journal: Journal::new(),
            clock,
            pending_key: None,
            viewport_size: (0, 0),
            dirty: false,
            should_quit: false,
            fatal_error: None,
            output_panel: OutputPanelState::default(),
            clipboard: None,
            file_clipboard: None,
            pending_file_clipboard: None,
            pending_paste_request: false,
            bookmarks: Vec::new(),
            bookmarks_path: None,
            search_home_req: ReqSlot::new(),
            print_availability: None,
            print_dialog: None,
        }
    }

    /// Applies a loaded configuration, recording warnings for `:messages` and surfacing errors in the status line.
    pub fn apply_loaded_config(&mut self, outcome: LoadOutcome) {
        self.config.show_hidden = outcome.config.general.show_hidden;
        self.explorer.show_hidden = outcome.config.general.show_hidden;
        self.explorer.sort = outcome.config.general.sort;
        self.explorer.sort_reverse = outcome.config.general.sort_reverse;
        self.explorer.dirs_first = outcome.config.general.dirs_first;
        self.explorer.preview.doc.mode = outcome.config.preview.doc_view.into();
        self.config.file = outcome.config;
        self.config_path = outcome.path;
        for warning in outcome.warnings {
            self.messages.push((MessageLevel::Warn, warning));
        }
        let theme = &self.config.file.ui.theme;
        if !clifexp_render::code::is_known_theme(theme) {
            self.messages.push((
                MessageLevel::Warn,
                format!("unknown ui.theme \"{theme}\"; using terminal colors"),
            ));
        }
        if let Some(error) = outcome.error {
            self.messages.push((MessageLevel::Error, error.clone()));
            self.status.set_error(error);
        }
    }

    /// Records an unreadable `bookmarks.toml` for `:messages` and shows it unless the status line already holds a message.
    pub fn report_bookmarks_error(&mut self, error: String) {
        self.messages.push((MessageLevel::Error, error.clone()));
        if self.status.message.is_none() {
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

    /// Returns `true` when the preview pane is enabled and wide enough to display.
    #[must_use]
    pub const fn is_preview_visible(&self) -> bool {
        self.config.file.preview.enabled
            && self.viewport_size.0 >= self.config.file.preview.min_width
            && self.tabs.is_explorer_active()
    }

    /// Text width of the preview pane in cells: the desktop's report, else the TUI rule.
    #[must_use]
    pub const fn preview_text_cols(&self) -> usize {
        if self.explorer.preview.cols > 0 {
            return self.explorer.preview.cols;
        }
        let pane = preview_pane_columns(self.viewport_size.0);
        let text = pane.saturating_sub(PREVIEW_PANE_CHROME);
        text as usize
    }

    /// Returns `true` when the tick thread should run in short-tick mode for pending timers.
    #[must_use]
    pub fn needs_short_tick(&self) -> bool {
        self.explorer.preview.deadline.is_some() || self.next_doc_resize().is_some()
    }

    /// Earliest debounce deadline of a document tab or window waiting to re-render at a new width.
    #[must_use]
    pub fn next_doc_resize(&self) -> Option<Instant> {
        self.tabs
            .tabs
            .iter()
            .filter_map(|tab| match &tab.kind {
                TabKind::Document(doc) => doc.view.resize.map(|pending| pending.deadline),
                _ => None,
            })
            .chain(self.windows.next_resize())
            .min()
    }

    /// Rows of the document viewport below the tab bar and above the status and CLI lines.
    #[must_use]
    pub fn doc_rows(&self) -> usize {
        usize::from(self.view_size().1.saturating_sub(DOC_CHROME_ROWS)).max(1)
    }

    /// Rows the open output panel takes from the terminal, its title row included; the desktop reports its
    /// central area without the panel, so there it is 0.
    #[must_use]
    pub fn panel_rows(&self) -> u16 {
        if self.windows_supported || self.output_panel.shown().is_none() {
            return 0;
        }
        let rows = u16::try_from(self.output_panel.height).unwrap_or(u16::MAX);
        rows.min(self.panel_max_rows()).saturating_add(1)
    }

    /// Most content rows the output panel can show in the terminal.
    #[must_use]
    pub fn panel_max_rows(&self) -> u16 {
        let min = u16::try_from(OUTPUT_PANEL_MIN_ROWS).unwrap_or(u16::MAX);
        self.viewport_size
            .1
            .saturating_sub(EXPLORER_CHROME_ROWS + OUTPUT_PANEL_VIEW_ROWS + 1)
            .max(min)
    }

    /// Content rows the output panel shows.
    #[must_use]
    pub fn panel_content_rows(&self) -> usize {
        if self.windows_supported {
            self.output_panel.height.max(1)
        } else {
            usize::from(self.panel_rows().saturating_sub(1)).max(1)
        }
    }

    /// Viewport size left for the tabs once the terminal output panel is drawn.
    #[must_use]
    pub fn view_size(&self) -> (u16, u16) {
        (
            self.viewport_size.0,
            self.viewport_size.1.saturating_sub(self.panel_rows()),
        )
    }

    /// Wrap width of the document viewport, in cells.
    #[must_use]
    pub fn doc_width(&self) -> usize {
        usize::from(self.viewport_size.0)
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
    fn a_bookmarks_error_is_shown_once_and_never_hides_a_config_error() {
        let mut app = AppState::new(PathBuf::from("/tmp"));
        app.report_bookmarks_error("failed to parse bookmarks.toml: bad".to_owned());
        let status = app.status.message.as_ref().expect("status error");
        assert_eq!(status.level, MessageLevel::Error);
        assert_eq!(status.text, "failed to parse bookmarks.toml: bad");
        assert_eq!(app.messages.len(), 1);

        let mut app = AppState::new(PathBuf::from("/tmp"));
        app.apply_loaded_config(LoadOutcome {
            error: Some("config /tmp/config.toml: parse error".to_owned()),
            ..LoadOutcome::default()
        });
        app.report_bookmarks_error("bookmarks.toml I/O error: x".to_owned());
        let status = app.status.message.as_ref().expect("status error");
        assert_eq!(status.text, "config /tmp/config.toml: parse error");
        assert_eq!(
            app.messages
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            vec![
                "config /tmp/config.toml: parse error",
                "bookmarks.toml I/O error: x"
            ]
        );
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

    #[test]
    fn an_unknown_code_theme_is_reported_and_known_ones_are_not() {
        for (name, warned) in [("terminal", false), ("base16-ocean.dark", false), ("neon", true)] {
            let mut app = AppState::new(PathBuf::from("/tmp"));
            let mut config = FileConfig::default();
            config.ui.theme = name.to_owned();
            app.apply_loaded_config(LoadOutcome {
                config,
                ..LoadOutcome::default()
            });
            assert_eq!(
                app.messages
                    .iter()
                    .any(|(level, text)| *level == MessageLevel::Warn && text.contains(name)),
                warned,
                "{name}"
            );
        }
    }
}
