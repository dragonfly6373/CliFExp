use std::time::{Duration, Instant};

use crate::input::{KeyCode, KeyInput, KeyModifiers};

/// Timeout before an incomplete multi-key sequence is discarded.
pub const PENDING_KEY_TIMEOUT: Duration = Duration::from_secs(1);

/// Pending first key of a multi-key chord (such as `gg`, `gt`, `gT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingKey {
    /// Leading character of the sequence.
    pub prefix: char,
    /// Deadline after which the pending prefix expires.
    pub expires_at: Instant,
}

/// Active viewport context used to resolve key bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyContext {
    /// Bindings active in any viewport mode.
    Global,
    /// Bindings active in the Explorer tab.
    Explorer,
    /// Bindings active in the floating image modal.
    ImageModal,
    /// Bindings active in a document tab.
    DocumentTab,
    /// Bindings active in a desktop document window.
    DocumentWindow,
    /// Bindings active in a desktop image window.
    ImageWindow,
    /// Bindings active in the Settings tab.
    Settings,
    /// Bindings active while the command output panel has focus.
    OutputPanel,
}

/// High-level UI action dispatched from keymaps or CLI commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Focus the bottom CLI in command mode.
    FocusCliCommand,
    /// Focus the bottom CLI in filter/search mode.
    FocusCliFilter,
    /// Switch to the next open tab (wrapping).
    NextTab,
    /// Switch to the previous open tab (wrapping).
    PrevTab,
    /// Jump to 1-based tab number `n` (`9` selects the last tab).
    GoToTab(u8),
    /// Cancel active job or clear the status message.
    CancelOrClearMessage,
    /// Open the help tab.
    OpenHelp,
    /// Move Explorer cursor down one row.
    CursorDown,
    /// Move Explorer cursor up one row.
    CursorUp,
    /// Move Explorer cursor to the first entry.
    CursorFirst,
    /// Move Explorer cursor to the last entry.
    CursorLast,
    /// Scroll down half a page.
    HalfPageDown,
    /// Scroll up half a page.
    HalfPageUp,
    /// Scroll down a full page.
    PageDown,
    /// Scroll up a full page.
    PageUp,
    /// Open the selected file or enter the selected directory.
    OpenSelected,
    /// Navigate to the parent directory.
    ParentDir,
    /// Toggle hidden files visibility.
    ToggleHidden,
    /// Reload the current directory.
    Reload,
    /// Navigate to the home directory.
    GoHome,
    /// Go back to the previously visited directory.
    HistoryBack,
    /// Go forward to the directory left by the last `HistoryBack`.
    HistoryForward,
    /// Clear the active Explorer live filter.
    ClearFilter,
    /// Request quitting the application.
    Quit,
    /// Advance to the next image in the modal gallery.
    ImageNext,
    /// Move to the previous image in the modal gallery.
    ImagePrev,
    /// Zoom the modal image in by one 25% step.
    ImageZoomIn,
    /// Zoom the modal image out by one 25% step.
    ImageZoomOut,
    /// Fit the modal image to the view.
    ImageZoomFit,
    /// Rotate the modal image a quarter turn clockwise.
    ImageRotate,
    /// Toggle the full-screen image view.
    ImageFullscreen,
    /// Close the active modal overlay.
    CloseOverlay,
    /// Move the modal's image and gallery into an image window (desktop).
    ImagePopOut,
    /// Open the selected image or document in its own window (desktop).
    OpenInWindow,
    /// Scroll document down one line.
    ScrollDown,
    /// Scroll document up one line.
    ScrollUp,
    /// Scroll document to the top.
    ScrollTop,
    /// Scroll document to the bottom.
    ScrollBottom,
    /// Jump to the next search match in a document.
    SearchNext,
    /// Jump to the previous search match in a document.
    SearchPrev,
    /// Toggle the table of contents panel.
    ToggleToc,
    /// Swap keyboard focus between the table of contents and the document.
    FocusToc,
    /// Switch a Markdown or HTML document between formatted and source view.
    ToggleView,
    /// Advance to the next PDF page.
    NextPage,
    /// Move to the previous PDF page.
    PrevPage,
    /// Zoom the PDF page view in by one step.
    DocZoomIn,
    /// Zoom the PDF page view out by one step.
    DocZoomOut,
    /// Cycle PDF page zoom between Fit Width and Fit Page.
    DocZoomFit,
    /// Rotate PDF pages 90 degrees clockwise.
    DocRotate,
    /// Close the active document tab.
    CloseTab,
    /// Open the find bar of a document window.
    OpenFind,
    /// Read the document file again.
    ReloadDoc,
    /// Close the document window.
    CloseWindow,
    /// Clear the active document search.
    ClearSearch,
    /// Open the result link on the Output tab's cursor line.
    OpenLink,
    /// Open the Settings tab.
    OpenSettings,
    /// Change the selected setting to its next value.
    SettingNext,
    /// Change the selected setting to its previous value.
    SettingPrev,
    /// Show and focus the command output panel, or give focus back to the view.
    TogglePanel,
    /// Clear the panel selection or search, or close the panel.
    ClosePanel,
    /// Copy the selected lines, or the cursor line, of the output panel.
    CopyLine,
    /// Copy the whole output panel result.
    CopyOutput,
    /// Start or end a line selection in the output panel.
    SelectLines,
    /// Move the output panel result into the Output tab.
    OutputToTab,
    /// Run the output panel's command again.
    RerunCommand,
    /// Make the output panel taller.
    PanelGrow,
    /// Make the output panel shorter.
    PanelShrink,
    /// Open the web address on the output panel's cursor line in the browser.
    OpenInBrowser,
    /// Stage the focused Explorer entry for moving.
    ClipboardCut,
    /// Stage the focused Explorer entry for copying.
    ClipboardCopy,
    /// Paste staged or OS clipboard files into the current folder.
    ClipboardPaste,
    /// Move the focused Explorer entry to the OS trash via engine `rm`.
    TrashSelected,
    /// Print the current or selected PDF document.
    PrintDocument,
}

impl Action {
    /// Canonical list of all action variants (with a representative `GoToTab(1)`).
    pub const ALL: &'static [Self] = &[
        Self::FocusCliCommand,
        Self::FocusCliFilter,
        Self::NextTab,
        Self::PrevTab,
        Self::GoToTab(1),
        Self::CancelOrClearMessage,
        Self::OpenHelp,
        Self::CursorDown,
        Self::CursorUp,
        Self::CursorFirst,
        Self::CursorLast,
        Self::HalfPageDown,
        Self::HalfPageUp,
        Self::PageDown,
        Self::PageUp,
        Self::OpenSelected,
        Self::ParentDir,
        Self::ToggleHidden,
        Self::Reload,
        Self::GoHome,
        Self::HistoryBack,
        Self::HistoryForward,
        Self::ClearFilter,
        Self::Quit,
        Self::ImageNext,
        Self::ImagePrev,
        Self::ImageZoomIn,
        Self::ImageZoomOut,
        Self::ImageZoomFit,
        Self::ImageRotate,
        Self::ImageFullscreen,
        Self::CloseOverlay,
        Self::ImagePopOut,
        Self::OpenInWindow,
        Self::ScrollDown,
        Self::ScrollUp,
        Self::ScrollTop,
        Self::ScrollBottom,
        Self::SearchNext,
        Self::SearchPrev,
        Self::ToggleToc,
        Self::FocusToc,
        Self::ToggleView,
        Self::NextPage,
        Self::PrevPage,
        Self::DocZoomIn,
        Self::DocZoomOut,
        Self::DocZoomFit,
        Self::DocRotate,
        Self::CloseTab,
        Self::OpenFind,
        Self::ReloadDoc,
        Self::CloseWindow,
        Self::ClearSearch,
        Self::OpenLink,
        Self::OpenSettings,
        Self::SettingNext,
        Self::SettingPrev,
        Self::TogglePanel,
        Self::ClosePanel,
        Self::CopyLine,
        Self::CopyOutput,
        Self::SelectLines,
        Self::OutputToTab,
        Self::RerunCommand,
        Self::PanelGrow,
        Self::PanelShrink,
        Self::OpenInBrowser,
        Self::ClipboardCut,
        Self::ClipboardCopy,
        Self::ClipboardPaste,
        Self::TrashSelected,
        Self::PrintDocument,
    ];

    /// CLI command equivalent for this action (FR-1.4).
    #[must_use]
    pub const fn cli_command(self) -> &'static str {
        match self {
            Self::FocusCliCommand => ":",
            Self::FocusCliFilter | Self::ClearFilter => "/",
            Self::NextTab | Self::CursorDown | Self::ImageNext | Self::ScrollDown => ":next",
            Self::PrevTab | Self::CursorUp | Self::ImagePrev | Self::ScrollUp => ":prev",
            Self::GoToTab(_) => ":tab",
            Self::CancelOrClearMessage => ":cancel",
            Self::OpenHelp => ":help",
            Self::CursorFirst | Self::ScrollTop => ":top",
            Self::CursorLast | Self::ScrollBottom => ":bottom",
            Self::HalfPageDown | Self::PageDown => ":pagedown",
            Self::HalfPageUp | Self::PageUp => ":pageup",
            Self::OpenSelected => ":open",
            Self::ParentDir => "cd ..",
            Self::ToggleHidden => ":hidden",
            Self::Reload => ":reload",
            Self::GoHome => "cd",
            Self::HistoryBack => ":back",
            Self::HistoryForward => ":forward",
            Self::Quit => ":quit",
            Self::CloseOverlay => ":close",
            Self::ImagePopOut | Self::OpenInWindow => ":window",
            Self::ImageZoomIn => ":zoom in",
            Self::ImageZoomOut => ":zoom out",
            Self::ImageZoomFit => ":zoom fit",
            Self::ImageRotate => ":rotate",
            Self::ImageFullscreen => ":fullscreen",
            Self::SearchNext => ":search-next",
            Self::SearchPrev => ":search-prev",
            Self::ToggleToc | Self::FocusToc => ":toc",
            Self::ToggleView => ":view toggle",
            Self::NextPage => ":page +1",
            Self::PrevPage => ":page -1",
            Self::DocZoomIn => ":zoom in",
            Self::DocZoomOut => ":zoom out",
            Self::DocZoomFit => ":zoom fit",
            Self::DocRotate => ":rotate",
            Self::CloseTab => ":tabclose",
            Self::OpenFind => "/",
            Self::ReloadDoc => ":reload",
            Self::CloseWindow => ":close",
            Self::ClearSearch => "/",
            Self::OpenLink => ":open",
            Self::OpenSettings => ":settings",
            Self::SettingNext => ":settings next",
            Self::SettingPrev => ":settings prev",
            Self::TogglePanel => ":output",
            Self::ClosePanel => ":output close",
            Self::CopyLine => ":output copy",
            Self::CopyOutput => ":output copy all",
            Self::SelectLines => ":output select",
            Self::OutputToTab => ":output tab",
            Self::RerunCommand => ":output rerun",
            Self::PanelGrow => ":output grow",
            Self::PanelShrink => ":output shrink",
            Self::OpenInBrowser => ":output browse",
            Self::ClipboardCut => ":cut",
            Self::ClipboardCopy => ":copy",
            Self::ClipboardPaste => ":paste",
            Self::TrashSelected => ":trash",
            Self::PrintDocument => ":print",
        }
    }
}

/// Static single-key binding entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyBinding {
    /// Expected key code.
    pub code: KeyCode,
    /// Expected key modifiers.
    pub modifiers: KeyModifiers,
    /// Action triggered when matched.
    pub action: Action,
}

/// Static two-key sequence binding entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordBinding {
    /// First character of the sequence.
    pub prefix: char,
    /// Second character of the sequence.
    pub second: char,
    /// Action triggered when matched.
    pub action: Action,
}

const NONE: KeyModifiers = KeyModifiers::NONE;
const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const ALT: KeyModifiers = KeyModifiers::ALT;
const CTRL_SHIFT: KeyModifiers = KeyModifiers::CONTROL.union(KeyModifiers::SHIFT);

/// Global single-key bindings active in all viewport contexts.
pub const GLOBAL_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char(':'),
        modifiers: NONE,
        action: Action::FocusCliCommand,
    },
    KeyBinding {
        code: KeyCode::Char('/'),
        modifiers: NONE,
        action: Action::FocusCliFilter,
    },
    KeyBinding {
        code: KeyCode::Tab,
        modifiers: CTRL,
        action: Action::NextTab,
    },
    KeyBinding {
        code: KeyCode::Tab,
        modifiers: CTRL_SHIFT,
        action: Action::PrevTab,
    },
    KeyBinding {
        code: KeyCode::BackTab,
        modifiers: CTRL_SHIFT,
        action: Action::PrevTab,
    },
    KeyBinding {
        code: KeyCode::BackTab,
        modifiers: CTRL,
        action: Action::PrevTab,
    },
    KeyBinding {
        code: KeyCode::Char('.'),
        modifiers: ALT,
        action: Action::NextTab,
    },
    KeyBinding {
        code: KeyCode::Char(','),
        modifiers: ALT,
        action: Action::PrevTab,
    },
    KeyBinding {
        code: KeyCode::Char('1'),
        modifiers: ALT,
        action: Action::GoToTab(1),
    },
    KeyBinding {
        code: KeyCode::Char('2'),
        modifiers: ALT,
        action: Action::GoToTab(2),
    },
    KeyBinding {
        code: KeyCode::Char('3'),
        modifiers: ALT,
        action: Action::GoToTab(3),
    },
    KeyBinding {
        code: KeyCode::Char('4'),
        modifiers: ALT,
        action: Action::GoToTab(4),
    },
    KeyBinding {
        code: KeyCode::Char('5'),
        modifiers: ALT,
        action: Action::GoToTab(5),
    },
    KeyBinding {
        code: KeyCode::Char('6'),
        modifiers: ALT,
        action: Action::GoToTab(6),
    },
    KeyBinding {
        code: KeyCode::Char('7'),
        modifiers: ALT,
        action: Action::GoToTab(7),
    },
    KeyBinding {
        code: KeyCode::Char('8'),
        modifiers: ALT,
        action: Action::GoToTab(8),
    },
    KeyBinding {
        code: KeyCode::Char('9'),
        modifiers: ALT,
        action: Action::GoToTab(9),
    },
    KeyBinding {
        code: KeyCode::Char('1'),
        modifiers: CTRL,
        action: Action::GoToTab(1),
    },
    KeyBinding {
        code: KeyCode::Char('c'),
        modifiers: CTRL,
        action: Action::CancelOrClearMessage,
    },
    KeyBinding {
        code: KeyCode::Char('?'),
        modifiers: NONE,
        action: Action::OpenHelp,
    },
];

/// Explorer single-key bindings.
pub const EXPLORER_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char('j'),
        modifiers: NONE,
        action: Action::CursorDown,
    },
    KeyBinding {
        code: KeyCode::Down,
        modifiers: NONE,
        action: Action::CursorDown,
    },
    KeyBinding {
        code: KeyCode::Char('k'),
        modifiers: NONE,
        action: Action::CursorUp,
    },
    KeyBinding {
        code: KeyCode::Up,
        modifiers: NONE,
        action: Action::CursorUp,
    },
    KeyBinding {
        code: KeyCode::Home,
        modifiers: NONE,
        action: Action::CursorFirst,
    },
    KeyBinding {
        code: KeyCode::Char('G'),
        modifiers: NONE,
        action: Action::CursorLast,
    },
    KeyBinding {
        code: KeyCode::End,
        modifiers: NONE,
        action: Action::CursorLast,
    },
    KeyBinding {
        code: KeyCode::Char('d'),
        modifiers: CTRL,
        action: Action::HalfPageDown,
    },
    KeyBinding {
        code: KeyCode::Char('u'),
        modifiers: CTRL,
        action: Action::HalfPageUp,
    },
    KeyBinding {
        code: KeyCode::PageDown,
        modifiers: NONE,
        action: Action::PageDown,
    },
    KeyBinding {
        code: KeyCode::PageUp,
        modifiers: NONE,
        action: Action::PageUp,
    },
    KeyBinding {
        code: KeyCode::Char('l'),
        modifiers: NONE,
        action: Action::OpenSelected,
    },
    KeyBinding {
        code: KeyCode::Right,
        modifiers: NONE,
        action: Action::OpenSelected,
    },
    KeyBinding {
        code: KeyCode::Enter,
        modifiers: NONE,
        action: Action::OpenSelected,
    },
    KeyBinding {
        code: KeyCode::Char('h'),
        modifiers: NONE,
        action: Action::ParentDir,
    },
    KeyBinding {
        code: KeyCode::Left,
        modifiers: NONE,
        action: Action::ParentDir,
    },
    KeyBinding {
        code: KeyCode::Backspace,
        modifiers: NONE,
        action: Action::ParentDir,
    },
    KeyBinding {
        code: KeyCode::Char('.'),
        modifiers: NONE,
        action: Action::ToggleHidden,
    },
    KeyBinding {
        code: KeyCode::Char('r'),
        modifiers: NONE,
        action: Action::Reload,
    },
    KeyBinding {
        code: KeyCode::F(5),
        modifiers: NONE,
        action: Action::Reload,
    },
    KeyBinding {
        code: KeyCode::Char('~'),
        modifiers: NONE,
        action: Action::GoHome,
    },
    KeyBinding {
        code: KeyCode::Left,
        modifiers: ALT,
        action: Action::HistoryBack,
    },
    KeyBinding {
        code: KeyCode::Right,
        modifiers: ALT,
        action: Action::HistoryForward,
    },
    KeyBinding {
        code: KeyCode::Esc,
        modifiers: NONE,
        action: Action::ClearFilter,
    },
    KeyBinding {
        code: KeyCode::Char('q'),
        modifiers: NONE,
        action: Action::Quit,
    },
];

/// Image modal single-key bindings.
pub const IMAGE_MODAL_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char('n'),
        modifiers: NONE,
        action: Action::ImageNext,
    },
    KeyBinding {
        code: KeyCode::Right,
        modifiers: NONE,
        action: Action::ImageNext,
    },
    KeyBinding {
        code: KeyCode::Char('l'),
        modifiers: NONE,
        action: Action::ImageNext,
    },
    KeyBinding {
        code: KeyCode::Char('p'),
        modifiers: NONE,
        action: Action::ImagePrev,
    },
    KeyBinding {
        code: KeyCode::Left,
        modifiers: NONE,
        action: Action::ImagePrev,
    },
    KeyBinding {
        code: KeyCode::Char('h'),
        modifiers: NONE,
        action: Action::ImagePrev,
    },
    KeyBinding {
        code: KeyCode::Esc,
        modifiers: NONE,
        action: Action::CloseOverlay,
    },
    KeyBinding {
        code: KeyCode::Char('q'),
        modifiers: NONE,
        action: Action::CloseOverlay,
    },
    KeyBinding {
        code: KeyCode::Char('+'),
        modifiers: NONE,
        action: Action::ImageZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('='),
        modifiers: NONE,
        action: Action::ImageZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('-'),
        modifiers: NONE,
        action: Action::ImageZoomOut,
    },
    KeyBinding {
        code: KeyCode::Char('0'),
        modifiers: NONE,
        action: Action::ImageZoomFit,
    },
    KeyBinding {
        code: KeyCode::Char('r'),
        modifiers: NONE,
        action: Action::ImageRotate,
    },
    KeyBinding {
        code: KeyCode::Char('f'),
        modifiers: NONE,
        action: Action::ImageFullscreen,
    },
    KeyBinding {
        code: KeyCode::Char('w'),
        modifiers: NONE,
        action: Action::ImagePopOut,
    },
];

/// Desktop image window single-key bindings.
pub const IMAGE_WINDOW_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char('n'),
        modifiers: NONE,
        action: Action::ImageNext,
    },
    KeyBinding {
        code: KeyCode::Right,
        modifiers: NONE,
        action: Action::ImageNext,
    },
    KeyBinding {
        code: KeyCode::Char('l'),
        modifiers: NONE,
        action: Action::ImageNext,
    },
    KeyBinding {
        code: KeyCode::Char('p'),
        modifiers: NONE,
        action: Action::ImagePrev,
    },
    KeyBinding {
        code: KeyCode::Left,
        modifiers: NONE,
        action: Action::ImagePrev,
    },
    KeyBinding {
        code: KeyCode::Char('h'),
        modifiers: NONE,
        action: Action::ImagePrev,
    },
    KeyBinding {
        code: KeyCode::Char('+'),
        modifiers: NONE,
        action: Action::ImageZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('='),
        modifiers: NONE,
        action: Action::ImageZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('-'),
        modifiers: NONE,
        action: Action::ImageZoomOut,
    },
    KeyBinding {
        code: KeyCode::Char('0'),
        modifiers: NONE,
        action: Action::ImageZoomFit,
    },
    KeyBinding {
        code: KeyCode::Char('r'),
        modifiers: NONE,
        action: Action::ImageRotate,
    },
    KeyBinding {
        code: KeyCode::Char('f'),
        modifiers: NONE,
        action: Action::ImageFullscreen,
    },
    KeyBinding {
        code: KeyCode::Esc,
        modifiers: NONE,
        action: Action::CloseWindow,
    },
    KeyBinding {
        code: KeyCode::Char('q'),
        modifiers: NONE,
        action: Action::CloseWindow,
    },
    KeyBinding {
        code: KeyCode::Char('w'),
        modifiers: CTRL,
        action: Action::CloseWindow,
    },
];

/// Document tab single-key bindings.
pub const DOCUMENT_TAB_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char('j'),
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Down,
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Char('k'),
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Up,
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Char('d'),
        modifiers: CTRL,
        action: Action::HalfPageDown,
    },
    KeyBinding {
        code: KeyCode::Char('u'),
        modifiers: CTRL,
        action: Action::HalfPageUp,
    },
    KeyBinding {
        code: KeyCode::PageDown,
        modifiers: NONE,
        action: Action::PageDown,
    },
    KeyBinding {
        code: KeyCode::Char(' '),
        modifiers: NONE,
        action: Action::PageDown,
    },
    KeyBinding {
        code: KeyCode::PageUp,
        modifiers: NONE,
        action: Action::PageUp,
    },
    KeyBinding {
        code: KeyCode::Char('G'),
        modifiers: NONE,
        action: Action::ScrollBottom,
    },
    KeyBinding {
        code: KeyCode::Char('n'),
        modifiers: NONE,
        action: Action::SearchNext,
    },
    KeyBinding {
        code: KeyCode::Char('N'),
        modifiers: NONE,
        action: Action::SearchPrev,
    },
    KeyBinding {
        code: KeyCode::Esc,
        modifiers: NONE,
        action: Action::ClearSearch,
    },
    KeyBinding {
        code: KeyCode::Enter,
        modifiers: NONE,
        action: Action::OpenLink,
    },
    KeyBinding {
        code: KeyCode::Char('t'),
        modifiers: NONE,
        action: Action::ToggleToc,
    },
    KeyBinding {
        code: KeyCode::Char('v'),
        modifiers: NONE,
        action: Action::ToggleView,
    },
    KeyBinding {
        code: KeyCode::Tab,
        modifiers: NONE,
        action: Action::FocusToc,
    },
    KeyBinding {
        code: KeyCode::Char(']'),
        modifiers: NONE,
        action: Action::NextPage,
    },
    KeyBinding {
        code: KeyCode::Char('['),
        modifiers: NONE,
        action: Action::PrevPage,
    },
    KeyBinding {
        code: KeyCode::Char('+'),
        modifiers: NONE,
        action: Action::DocZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('='),
        modifiers: NONE,
        action: Action::DocZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('-'),
        modifiers: NONE,
        action: Action::DocZoomOut,
    },
    KeyBinding {
        code: KeyCode::Char('0'),
        modifiers: NONE,
        action: Action::DocZoomFit,
    },
    KeyBinding {
        code: KeyCode::Char('R'),
        modifiers: NONE,
        action: Action::DocRotate,
    },
    KeyBinding {
        code: KeyCode::Char('q'),
        modifiers: NONE,
        action: Action::CloseTab,
    },
];

/// Desktop document window single-key bindings.
pub const DOCUMENT_WINDOW_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char('j'),
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Down,
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Char('k'),
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Up,
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Char('d'),
        modifiers: CTRL,
        action: Action::HalfPageDown,
    },
    KeyBinding {
        code: KeyCode::Char('u'),
        modifiers: CTRL,
        action: Action::HalfPageUp,
    },
    KeyBinding {
        code: KeyCode::PageDown,
        modifiers: NONE,
        action: Action::PageDown,
    },
    KeyBinding {
        code: KeyCode::Char(' '),
        modifiers: NONE,
        action: Action::PageDown,
    },
    KeyBinding {
        code: KeyCode::PageUp,
        modifiers: NONE,
        action: Action::PageUp,
    },
    KeyBinding {
        code: KeyCode::Home,
        modifiers: NONE,
        action: Action::ScrollTop,
    },
    KeyBinding {
        code: KeyCode::End,
        modifiers: NONE,
        action: Action::ScrollBottom,
    },
    KeyBinding {
        code: KeyCode::Char('G'),
        modifiers: NONE,
        action: Action::ScrollBottom,
    },
    KeyBinding {
        code: KeyCode::Char('/'),
        modifiers: NONE,
        action: Action::OpenFind,
    },
    KeyBinding {
        code: KeyCode::Char('n'),
        modifiers: NONE,
        action: Action::SearchNext,
    },
    KeyBinding {
        code: KeyCode::Char('N'),
        modifiers: NONE,
        action: Action::SearchPrev,
    },
    KeyBinding {
        code: KeyCode::Char('t'),
        modifiers: NONE,
        action: Action::ToggleToc,
    },
    KeyBinding {
        code: KeyCode::Char('v'),
        modifiers: NONE,
        action: Action::ToggleView,
    },
    KeyBinding {
        code: KeyCode::Char(']'),
        modifiers: NONE,
        action: Action::NextPage,
    },
    KeyBinding {
        code: KeyCode::Char('['),
        modifiers: NONE,
        action: Action::PrevPage,
    },
    KeyBinding {
        code: KeyCode::Char('+'),
        modifiers: NONE,
        action: Action::DocZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('='),
        modifiers: NONE,
        action: Action::DocZoomIn,
    },
    KeyBinding {
        code: KeyCode::Char('-'),
        modifiers: NONE,
        action: Action::DocZoomOut,
    },
    KeyBinding {
        code: KeyCode::Char('0'),
        modifiers: NONE,
        action: Action::DocZoomFit,
    },
    KeyBinding {
        code: KeyCode::Char('R'),
        modifiers: NONE,
        action: Action::DocRotate,
    },
    KeyBinding {
        code: KeyCode::Char('p'),
        modifiers: CTRL,
        action: Action::PrintDocument,
    },
    KeyBinding {
        code: KeyCode::Char('r'),
        modifiers: NONE,
        action: Action::ReloadDoc,
    },
    KeyBinding {
        code: KeyCode::Char('q'),
        modifiers: NONE,
        action: Action::CloseWindow,
    },
    KeyBinding {
        code: KeyCode::Char('w'),
        modifiers: CTRL,
        action: Action::CloseWindow,
    },
    KeyBinding {
        code: KeyCode::Esc,
        modifiers: NONE,
        action: Action::ClearSearch,
    },
];

/// Global two-key chord bindings.
pub const GLOBAL_CHORDS: &[ChordBinding] = &[
    ChordBinding {
        prefix: 'g',
        second: 't',
        action: Action::NextTab,
    },
    ChordBinding {
        prefix: 'g',
        second: 'T',
        action: Action::PrevTab,
    },
    ChordBinding {
        prefix: 'g',
        second: 's',
        action: Action::OpenSettings,
    },
    ChordBinding {
        prefix: 'g',
        second: 'o',
        action: Action::TogglePanel,
    },
];

/// Explorer two-key chord bindings.
pub const EXPLORER_CHORDS: &[ChordBinding] = &[ChordBinding {
    prefix: 'g',
    second: 'g',
    action: Action::CursorFirst,
}];

/// Document tab two-key chord bindings.
pub const DOCUMENT_TAB_CHORDS: &[ChordBinding] = &[ChordBinding {
    prefix: 'g',
    second: 'g',
    action: Action::ScrollTop,
}];

/// Settings tab single-key bindings.
pub const SETTINGS_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char('j'),
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Down,
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Char('k'),
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Up,
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Char('G'),
        modifiers: NONE,
        action: Action::ScrollBottom,
    },
    KeyBinding {
        code: KeyCode::Char('l'),
        modifiers: NONE,
        action: Action::SettingNext,
    },
    KeyBinding {
        code: KeyCode::Right,
        modifiers: NONE,
        action: Action::SettingNext,
    },
    KeyBinding {
        code: KeyCode::Enter,
        modifiers: NONE,
        action: Action::SettingNext,
    },
    KeyBinding {
        code: KeyCode::Char(' '),
        modifiers: NONE,
        action: Action::SettingNext,
    },
    KeyBinding {
        code: KeyCode::Char('h'),
        modifiers: NONE,
        action: Action::SettingPrev,
    },
    KeyBinding {
        code: KeyCode::Left,
        modifiers: NONE,
        action: Action::SettingPrev,
    },
    KeyBinding {
        code: KeyCode::Char('q'),
        modifiers: NONE,
        action: Action::CloseTab,
    },
];

/// Output panel single-key bindings.
pub const OUTPUT_PANEL_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        code: KeyCode::Char('j'),
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Down,
        modifiers: NONE,
        action: Action::ScrollDown,
    },
    KeyBinding {
        code: KeyCode::Char('k'),
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Up,
        modifiers: NONE,
        action: Action::ScrollUp,
    },
    KeyBinding {
        code: KeyCode::Char('d'),
        modifiers: CTRL,
        action: Action::HalfPageDown,
    },
    KeyBinding {
        code: KeyCode::Char('u'),
        modifiers: CTRL,
        action: Action::HalfPageUp,
    },
    KeyBinding {
        code: KeyCode::PageDown,
        modifiers: NONE,
        action: Action::PageDown,
    },
    KeyBinding {
        code: KeyCode::PageUp,
        modifiers: NONE,
        action: Action::PageUp,
    },
    KeyBinding {
        code: KeyCode::Home,
        modifiers: NONE,
        action: Action::ScrollTop,
    },
    KeyBinding {
        code: KeyCode::End,
        modifiers: NONE,
        action: Action::ScrollBottom,
    },
    KeyBinding {
        code: KeyCode::Char('G'),
        modifiers: NONE,
        action: Action::ScrollBottom,
    },
    KeyBinding {
        code: KeyCode::Enter,
        modifiers: NONE,
        action: Action::OpenLink,
    },
    KeyBinding {
        code: KeyCode::Char('o'),
        modifiers: NONE,
        action: Action::OpenInBrowser,
    },
    KeyBinding {
        code: KeyCode::Char('y'),
        modifiers: NONE,
        action: Action::CopyLine,
    },
    KeyBinding {
        code: KeyCode::Char('Y'),
        modifiers: NONE,
        action: Action::CopyOutput,
    },
    KeyBinding {
        code: KeyCode::Char('v'),
        modifiers: NONE,
        action: Action::SelectLines,
    },
    KeyBinding {
        code: KeyCode::Char('t'),
        modifiers: NONE,
        action: Action::OutputToTab,
    },
    KeyBinding {
        code: KeyCode::Char('r'),
        modifiers: NONE,
        action: Action::RerunCommand,
    },
    KeyBinding {
        code: KeyCode::Char('+'),
        modifiers: NONE,
        action: Action::PanelGrow,
    },
    KeyBinding {
        code: KeyCode::Char('='),
        modifiers: NONE,
        action: Action::PanelGrow,
    },
    KeyBinding {
        code: KeyCode::Char('-'),
        modifiers: NONE,
        action: Action::PanelShrink,
    },
    KeyBinding {
        code: KeyCode::Char('n'),
        modifiers: NONE,
        action: Action::SearchNext,
    },
    KeyBinding {
        code: KeyCode::Char('N'),
        modifiers: NONE,
        action: Action::SearchPrev,
    },
    KeyBinding {
        code: KeyCode::Esc,
        modifiers: NONE,
        action: Action::ClosePanel,
    },
    KeyBinding {
        code: KeyCode::Char('q'),
        modifiers: NONE,
        action: Action::ClosePanel,
    },
];

/// Output panel two-key chord bindings.
pub const OUTPUT_PANEL_CHORDS: &[ChordBinding] = &[ChordBinding {
    prefix: 'g',
    second: 'g',
    action: Action::ScrollTop,
}];

/// Returns the single-key bindings table for `ctx`.
#[must_use]
pub const fn bindings_for(ctx: KeyContext) -> &'static [KeyBinding] {
    match ctx {
        KeyContext::Global => GLOBAL_BINDINGS,
        KeyContext::Explorer => EXPLORER_BINDINGS,
        KeyContext::ImageModal => IMAGE_MODAL_BINDINGS,
        KeyContext::DocumentTab => DOCUMENT_TAB_BINDINGS,
        KeyContext::DocumentWindow => DOCUMENT_WINDOW_BINDINGS,
        KeyContext::ImageWindow => IMAGE_WINDOW_BINDINGS,
        KeyContext::Settings => SETTINGS_BINDINGS,
        KeyContext::OutputPanel => OUTPUT_PANEL_BINDINGS,
    }
}

/// Returns the two-key chord bindings table for `ctx`.
#[must_use]
pub const fn chords_for(ctx: KeyContext) -> &'static [ChordBinding] {
    match ctx {
        KeyContext::Global => GLOBAL_CHORDS,
        KeyContext::Explorer => EXPLORER_CHORDS,
        KeyContext::ImageModal | KeyContext::ImageWindow => &[],
        KeyContext::DocumentTab | KeyContext::DocumentWindow | KeyContext::Settings => DOCUMENT_TAB_CHORDS,
        KeyContext::OutputPanel => OUTPUT_PANEL_CHORDS,
    }
}

/// Resolves a single key event in `ctx`, falling back to `KeyContext::Global`.
#[must_use]
pub fn lookup_key(ctx: KeyContext, key: KeyInput) -> Option<Action> {
    if ctx != KeyContext::Global
        && let Some(action) = find_binding(bindings_for(ctx), key)
    {
        return Some(action);
    }
    find_binding(GLOBAL_BINDINGS, key)
}

/// Resolves a two-key sequence `(prefix, second)` in `ctx`, falling back to `KeyContext::Global`.
#[must_use]
pub fn lookup_chord(ctx: KeyContext, prefix: char, second: char) -> Option<Action> {
    if ctx != KeyContext::Global
        && let Some(action) = find_chord(chords_for(ctx), prefix, second)
    {
        return Some(action);
    }
    find_chord(GLOBAL_CHORDS, prefix, second)
}

/// Returns `true` when `ch` is the leading character of any chord in `ctx` or `KeyContext::Global`.
#[must_use]
pub fn is_chord_prefix(ctx: KeyContext, ch: char) -> bool {
    chords_for(ctx).iter().any(|c| c.prefix == ch) || GLOBAL_CHORDS.iter().any(|c| c.prefix == ch)
}

fn find_binding(table: &[KeyBinding], key: KeyInput) -> Option<Action> {
    let mods = normalize_modifiers(key.code, key.modifiers);
    table
        .iter()
        .find(|b| b.code == key.code && b.modifiers == mods)
        .map(|b| b.action)
}

fn find_chord(table: &[ChordBinding], prefix: char, second: char) -> Option<Action> {
    table
        .iter()
        .find(|c| c.prefix == prefix && c.second == second)
        .map(|c| c.action)
}

fn normalize_modifiers(code: KeyCode, modifiers: KeyModifiers) -> KeyModifiers {
    match code {
        KeyCode::Char(_) => modifiers - KeyModifiers::SHIFT,
        _ => modifiers,
    }
}
