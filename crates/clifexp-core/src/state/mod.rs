//! Core application state types and pure `update()` transition engine.

#![allow(dead_code, unused_imports)]
#![deny(missing_docs)]

mod cli;
mod clock;
mod command_flow;
mod completion;
mod doc_hosts;
mod doc_view;
mod doc_windows;
mod filter;
mod help;
mod history;
mod image_hosts;
mod image_windows;
mod keymap;
mod output_links;
mod output_panel;
mod pdf_view;
mod req;
mod settings;
mod shortcuts;
mod types;
mod ui_commands;
mod update;

pub use crate::event::{AppEvent, Effect};
pub use cli::{CliErrorCaret, CliState, CompletionItem, CompletionView, HistoryMatch, relative_age};
pub use clifexp_engine::complete::CandidateKind;
pub use clock::{Clock, FakeClock, SystemClock};
pub use doc_view::{
    DOC_RESIZE_DEBOUNCE, DocHint, DocSearch, DocView, NO_MATCHES, PendingResize, TOC_MAX_COLUMNS, ViewMode,
    ViewModes, match_margin, reveal, toc_columns, view_modes,
};
pub use doc_windows::{
    DEFAULT_DOC_WINDOW_SIZE, DocHost, DocWindow, DocWindowId, DocWindows, MAX_WINDOWS, NO_DOC_WINDOW,
    TOO_MANY_WINDOWS,
};
pub use filter::{filter_entries, match_indices_with, new_matcher, parse_pattern};
pub use history::{NAV_HISTORY_LIMIT, NavHistory, NavMove};
pub use image_windows::{ImageHost, ImageWindow, ImageWindowId, ImageWindows, WINDOWS_DESKTOP_ONLY};
pub use keymap::{
    Action, ChordBinding, DOCUMENT_TAB_BINDINGS, DOCUMENT_TAB_CHORDS, DOCUMENT_WINDOW_BINDINGS,
    EXPLORER_BINDINGS, EXPLORER_CHORDS, GLOBAL_BINDINGS, GLOBAL_CHORDS, IMAGE_MODAL_BINDINGS, KeyBinding,
    KeyContext, OUTPUT_PANEL_BINDINGS, OUTPUT_PANEL_CHORDS, PENDING_KEY_TIMEOUT, PendingKey,
    SETTINGS_BINDINGS, bindings_for, chords_for, is_chord_prefix, lookup_chord, lookup_key,
};
pub use pdf_view::{
    CachedPdfPage, DEFAULT_PDF_VIEWPORT_CENTIPT, PDF_CANVAS_PAD, PDF_PAGE_GAP, PDF_SCROLL_STEP, PDF_ZOOM_MAX,
    PDF_ZOOM_MIN, PDF_ZOOM_STEPS, PageLayout, PdfContentsMode, PdfViewState, PdfZoom,
};
pub use req::{ReqId, ReqSlot};
pub use settings::{SettingId, choices as setting_choices, current as setting_current, settings_for};
pub use shortcuts::{
    KeyToken, ShortcutRow, ShortcutScope, ShortcutSection, chord_label, key_label, key_tokens, row_matches,
    shortcut_catalogue, split_key,
};
pub use types::{
    AppState, CachedRow, CliMode, CommandState, Config, ConfirmAction, ConfirmState, DEFAULT_VISIBLE_ROWS,
    DOC_CHROME_ROWS, DocTabState, EXPLORER_CHROME_ROWS, ExplorerState, FileClipboard, FileClipboardOp, Focus,
    HELP_PATH, INFO_MESSAGE_TTL, ImageModalState, MessageLevel, OUTPUT_PANEL_MAX_ROWS, OUTPUT_PANEL_MIN_ROWS,
    OUTPUT_PANEL_ROWS, OutputPanelState, OutputTabState, OutputUrl, Overlay, PREVIEW_DEBOUNCE,
    PREVIEW_PANE_CHROME, PreviewPin, PreviewState, PrintDialogState, ResultTarget, RowCacheKey,
    RowFormatCache, RunningCommand, SEARCH_HOME_MAX_RESULTS, SETTINGS_TITLE, SettingsState, StatusLine,
    StatusMessage, Tab, TabId, TabKind, TabSet, first_url, preview_pane_columns,
};
pub use update::{INVALID_FOLDER_NAME, update, validate_folder_name};
