use std::path::Path;

use clifexp_engine::builtins::Registry;
use clifexp_platform::config::SortBy;
use clifexp_platform::path::normalize_user_path;
use clifexp_platform::vfs::VPath;
use clifexp_render::classify::OpenTarget;

use crate::event::{AppEvent, Effect, OpenAs, OpenMode, ResolvedOpen};
use crate::image::{ZOOM_MAX, ZOOM_MIN};
use crate::state::command_flow;
use crate::state::doc_hosts::{self, PageMove, ViewRequest};
use crate::state::doc_view::{ViewMode, ViewModes, view_modes};
use crate::state::doc_windows::DocHost;
use crate::state::help;
use crate::state::image_hosts;
use crate::state::image_windows::{ImageHost, WINDOWS_DESKTOP_ONLY};
use crate::state::keymap::{Action, KeyContext};
use crate::state::pdf_view::{PDF_ZOOM_MAX, PDF_ZOOM_MIN, PdfZoom};
use crate::state::types::{AppState, MessageLevel, Overlay, TabKind};
use crate::state::update::{
    active_key_context, dispatch_action, dispatch_open_target, navigate_to, open_document, reload_explorer,
    request_quit, schedule_preview, start_print_path, update,
};

pub(super) const TABNEW_USAGE: &str = "Usage: :tabnew <file> (multiple Explorer tabs are not supported)";
pub(super) const TAB_USAGE: &str = "Usage: :tab <num|file>";
pub(super) const ZOOM_USAGE: &str = "Usage: :zoom <in|out|fit|width|page|10-800>";
pub(super) const VIEW_USAGE: &str = "Usage: :view <formatted|source|page|text|toggle>";
pub(super) const EXPLORER_CLOSE_ERROR: &str = "cannot close Explorer";
pub(super) const SETTINGS_USAGE: &str = "Usage: :settings [next|prev]";
pub(super) const SETTINGS_NOT_OPEN: &str = "the Settings tab is not active";
pub(super) const WINDOW_USAGE: &str = "Usage: :window <file>";
pub(super) const OUTPUT_USAGE: &str = "Usage: :output [close|tab|copy [all]|select|browse|rerun|grow|shrink]";
pub(super) const SEARCH_HOME_USAGE: &str = "Usage: :search-home <query>";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Next,
    Prev,
    Open,
    Window,
    Close,
    Quit,
    Tab,
    TabNew,
    TabClose,
    Sort,
    Hidden,
    Reload,
    Help,
    Settings,
    Output,
    Messages,
    Log,
    Toc,
    View,
    Page,
    Export,
    Print,
    Top,
    Bottom,
    PageDown,
    PageUp,
    Back,
    Forward,
    Cancel,
    SearchNext,
    SearchPrev,
    Zoom,
    Rotate,
    Fullscreen,
    Cut,
    Copy,
    Paste,
    Trash,
    SearchHome,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct UiCommand {
    kind: Kind,
    pub(super) name: &'static str,
    pub(super) aliases: &'static [&'static str],
    pub(super) usage: &'static str,
    pub(super) summary: &'static str,
}

impl UiCommand {
    fn matches(&self, verb: &str) -> bool {
        self.name == verb || self.aliases.contains(&verb)
    }
}

const fn ui(
    kind: Kind,
    name: &'static str,
    aliases: &'static [&'static str],
    usage: &'static str,
    summary: &'static str,
) -> UiCommand {
    UiCommand {
        kind,
        name,
        aliases,
        usage,
        summary,
    }
}

pub(super) const UI_COMMANDS: &[UiCommand] = &[
    ui(
        Kind::Next,
        "next",
        &["n"],
        ":next",
        "cursor down, next image or next tab",
    ),
    ui(
        Kind::Prev,
        "prev",
        &["p"],
        ":prev",
        "cursor up, previous image or previous tab",
    ),
    ui(
        Kind::Open,
        "open",
        &[],
        ":open [file]",
        "open the selection or a file",
    ),
    ui(
        Kind::Window,
        "window",
        &[],
        ":window [file]",
        "open the selection, the viewed image or a file in its own window (desktop)",
    ),
    ui(
        Kind::Close,
        "close",
        &["q"],
        ":close",
        "close the modal or tab; quit from the Explorer",
    ),
    ui(Kind::Quit, "quit", &["qa"], ":quit", "quit CliFExp"),
    ui(
        Kind::Tab,
        "tab",
        &[],
        ":tab <num|file>",
        "go to tab n or open a file in a tab",
    ),
    ui(
        Kind::TabNew,
        "tabnew",
        &[],
        ":tabnew <file>",
        "open a file in a tab",
    ),
    ui(
        Kind::TabClose,
        "tabclose",
        &[],
        ":tabclose [num]",
        "close the active tab or tab n",
    ),
    ui(
        Kind::Sort,
        "sort",
        &[],
        ":sort <name|size|mtime|ext> [rev]",
        "sort the Explorer list",
    ),
    ui(
        Kind::Hidden,
        "hidden",
        &[],
        ":hidden [on|off]",
        "show or hide hidden files",
    ),
    ui(Kind::Reload, "reload", &[], ":reload", "reload the Explorer list"),
    ui(
        Kind::Help,
        "help",
        &[],
        ":help [cmd]",
        "open help, or show help for a command",
    ),
    ui(
        Kind::Settings,
        "settings",
        &[],
        ":settings [next|prev]",
        "open the Settings tab, or change the selected setting",
    ),
    ui(
        Kind::Output,
        "output",
        &[],
        ":output [close|tab|copy [all]|select|browse|rerun|grow|shrink]",
        "show the command output panel, or act on its result",
    ),
    ui(
        Kind::Messages,
        "messages",
        &[],
        ":messages",
        "show the message history",
    ),
    ui(Kind::Log, "log", &[], ":log", "show the session journal"),
    ui(Kind::Toc, "toc", &[], ":toc", "toggle the table of contents"),
    ui(
        Kind::View,
        "view",
        &[],
        ":view <formatted|source|page|text|toggle>",
        "switch Markdown, HTML or PDF view mode",
    ),
    ui(
        Kind::Page,
        "page",
        &[],
        ":page <n|+k|-k>",
        "go to a document page",
    ),
    ui(
        Kind::Export,
        "export",
        &[],
        ":export txt [path]",
        "save the text of a PDF document or the Output tab to a file",
    ),
    ui(
        Kind::Print,
        "print",
        &[],
        ":print [file]",
        "print the current or given PDF document",
    ),
    ui(Kind::Top, "top", &[], ":top", "go to the first row or line"),
    ui(
        Kind::Bottom,
        "bottom",
        &[],
        ":bottom",
        "go to the last row or line",
    ),
    ui(Kind::PageDown, "pagedown", &[], ":pagedown", "move one page down"),
    ui(Kind::PageUp, "pageup", &[], ":pageup", "move one page up"),
    ui(Kind::Back, "back", &[], ":back", "go back in directory history"),
    ui(
        Kind::Forward,
        "forward",
        &[],
        ":forward",
        "go forward in directory history",
    ),
    ui(
        Kind::Cancel,
        "cancel",
        &[],
        ":cancel",
        "cancel running commands or clear the message",
    ),
    ui(
        Kind::Zoom,
        "zoom",
        &[],
        ":zoom <in|out|fit|width|page|10-800>",
        "zoom the image viewer or PDF page view",
    ),
    ui(
        Kind::Rotate,
        "rotate",
        &[],
        ":rotate",
        "rotate the image or PDF pages a quarter turn clockwise",
    ),
    ui(
        Kind::Fullscreen,
        "fullscreen",
        &[],
        ":fullscreen",
        "toggle the full-screen image view",
    ),
    ui(
        Kind::SearchNext,
        "search-next",
        &[],
        ":search-next",
        "jump to the next match",
    ),
    ui(
        Kind::SearchPrev,
        "search-prev",
        &[],
        ":search-prev",
        "jump to the previous match",
    ),
    ui(
        Kind::Cut,
        "cut",
        &[],
        ":cut",
        "cut the focused item to the clipboard",
    ),
    ui(
        Kind::Copy,
        "copy",
        &[],
        ":copy",
        "copy the focused item to the clipboard",
    ),
    ui(
        Kind::Paste,
        "paste",
        &[],
        ":paste",
        "paste clipboard items into the current folder",
    ),
    ui(
        Kind::Trash,
        "trash",
        &[],
        ":trash",
        "move the focused item to the OS trash",
    ),
    ui(
        Kind::SearchHome,
        "search-home",
        &[],
        ":search-home <query>",
        "search the home folder by name",
    ),
];

const FUTURE_COMMANDS: &[(&str, &str)] = &[
    ("mark", "v1.5"),
    ("unmark", "v1.5"),
    ("undo", "v1.5"),
    ("redo", "v1.5"),
    ("bookmark", "v1.5"),
    ("bookmarks", "v1.5"),
    ("jump", "v1.5"),
    ("yank", "v1.5"),
    ("git", "v1.5"),
    ("extract", "v1.5"),
    ("zoom", "v1.5"),
    ("vsplit", "v2.0"),
    ("split", "v2.0"),
    ("only", "v2.0"),
    ("jobs", "v2.0"),
    ("kill", "v2.0"),
    ("diffimg", "v2.0"),
    ("connect", "v2.5"),
    ("disconnect", "v2.5"),
    ("remotes", "v2.5"),
];

pub(super) fn lookup(verb: &str) -> Option<&'static UiCommand> {
    UI_COMMANDS.iter().find(|command| command.matches(verb))
}

pub(super) fn dispatch(state: &mut AppState, line: &str) -> Option<Vec<Effect>> {
    let line = line.trim();
    let (head, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let explicit = head.starts_with(':');
    let verb = head.strip_prefix(':').unwrap_or(head);
    if verb.is_empty() || Registry::standard().lookup(verb).is_some() {
        return None;
    }
    if lookup(verb).is_some() {
        return Some(run(state, verb, operand(rest)));
    }
    let release = FUTURE_COMMANDS
        .iter()
        .find(|(name, _)| explicit && *name == verb)
        .map(|(_, release)| *release)?;
    state.set_info(format!(":{verb} is available in {release}"));
    state.dirty = true;
    Some(Vec::new())
}

fn operand(rest: &str) -> Option<String> {
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let unquoted = ['"', '\'']
        .iter()
        .find_map(|quote| {
            rest.strip_prefix(*quote)
                .and_then(|inner| inner.strip_suffix(*quote))
        })
        .unwrap_or(rest);
    Some(unquoted.to_owned())
}

fn fail(state: &mut AppState, message: impl Into<String>) -> Vec<Effect> {
    let message = message.into();
    state.messages.push((MessageLevel::Error, message.clone()));
    state.status.set_error(message);
    state.dirty = true;
    Vec::new()
}

fn by_context(
    state: &mut AppState,
    explorer: Option<Action>,
    modal: Option<Action>,
    doc: Option<Action>,
) -> Vec<Effect> {
    let action = match active_key_context(state) {
        KeyContext::Explorer | KeyContext::Global => explorer,
        KeyContext::ImageModal | KeyContext::ImageWindow => modal,
        KeyContext::DocumentTab
        | KeyContext::DocumentWindow
        | KeyContext::Settings
        | KeyContext::OutputPanel => doc,
    };
    action.map_or_else(Vec::new, |action| dispatch_action(state, action))
}

fn run(state: &mut AppState, verb: &str, arg: Option<String>) -> Vec<Effect> {
    let Some(command) = lookup(verb) else {
        return Vec::new();
    };
    match command.kind {
        Kind::Next => by_context(
            state,
            Some(Action::CursorDown),
            Some(Action::ImageNext),
            Some(Action::NextTab),
        ),
        Kind::Prev => by_context(
            state,
            Some(Action::CursorUp),
            Some(Action::ImagePrev),
            Some(Action::PrevTab),
        ),
        Kind::Open => match arg {
            Some(file) => resolve_open(state, file, OpenMode::Open),
            None if active_key_context(state) == KeyContext::Explorer => {
                dispatch_action(state, Action::OpenSelected)
            }
            None if active_key_context(state) == KeyContext::OutputPanel => {
                dispatch_action(state, Action::OpenLink)
            }
            None if matches!(state.tabs.active_tab().kind, TabKind::Output(ref out) if out.has_targets()) => {
                dispatch_action(state, Action::OpenLink)
            }
            None => fail(state, "Usage: :open <file>"),
        },
        Kind::Window if !state.windows_supported => fail(state, WINDOWS_DESKTOP_ONLY),
        Kind::Window => match arg {
            Some(file) => resolve_open(state, file, OpenMode::Window),
            None => match active_key_context(state) {
                KeyContext::ImageModal => dispatch_action(state, Action::ImagePopOut),
                KeyContext::Explorer => dispatch_action(state, Action::OpenInWindow),
                _ => fail(state, WINDOW_USAGE),
            },
        },
        Kind::Close => match active_key_context(state) {
            KeyContext::Explorer | KeyContext::Global => request_quit(state),
            KeyContext::ImageModal | KeyContext::ImageWindow => dispatch_action(state, Action::CloseOverlay),
            KeyContext::DocumentTab | KeyContext::DocumentWindow | KeyContext::Settings => {
                dispatch_action(state, Action::CloseTab)
            }
            KeyContext::OutputPanel => dispatch_action(state, Action::ClosePanel),
        },
        Kind::Quit => request_quit(state),
        Kind::Tab => match arg {
            None => fail(state, TAB_USAGE),
            Some(text) => match text.parse::<usize>() {
                Ok(num) => go_to_tab(state, num),
                Err(_) => resolve_open(state, text, OpenMode::Tab),
            },
        },
        Kind::TabNew => match arg {
            None => fail(state, TABNEW_USAGE),
            Some(file) => resolve_open(state, file, OpenMode::Tab),
        },
        Kind::TabClose => tab_close(state, arg.as_deref()),
        Kind::Sort => sort(state, arg.as_deref()),
        Kind::Hidden => hidden(state, arg.as_deref()),
        Kind::Reload => reload_explorer(state),
        Kind::Help => help(state, arg.as_deref()),
        Kind::Settings => match arg.as_deref().map(str::trim) {
            None => dispatch_action(state, Action::OpenSettings),
            Some("next") if active_key_context(state) == KeyContext::Settings => {
                dispatch_action(state, Action::SettingNext)
            }
            Some("prev") if active_key_context(state) == KeyContext::Settings => {
                dispatch_action(state, Action::SettingPrev)
            }
            Some("next" | "prev") => fail(state, SETTINGS_NOT_OPEN),
            Some(_) => fail(state, SETTINGS_USAGE),
        },
        Kind::Output => output(state, arg.as_deref()),
        Kind::Messages => messages(state),
        Kind::Log => log(state),
        Kind::Toc => dispatch_action(state, Action::ToggleToc),
        Kind::View => view(state, arg.as_deref()),
        Kind::Page => page(state, arg.as_deref()),
        Kind::Export => export(state, arg.as_deref()),
        Kind::Print => print(state, arg.as_deref()),
        Kind::Top => by_context(state, Some(Action::CursorFirst), None, Some(Action::ScrollTop)),
        Kind::Bottom => by_context(state, Some(Action::CursorLast), None, Some(Action::ScrollBottom)),
        Kind::PageDown => by_context(state, Some(Action::PageDown), None, Some(Action::PageDown)),
        Kind::PageUp => by_context(state, Some(Action::PageUp), None, Some(Action::PageUp)),
        Kind::Back => dispatch_action(state, Action::HistoryBack),
        Kind::Forward => dispatch_action(state, Action::HistoryForward),
        Kind::Cancel => dispatch_action(state, Action::CancelOrClearMessage),
        Kind::SearchNext => dispatch_action(state, Action::SearchNext),
        Kind::SearchPrev => dispatch_action(state, Action::SearchPrev),
        Kind::Zoom => zoom(state, arg.as_deref()),
        Kind::Rotate => rotate(state),
        Kind::Fullscreen => by_context(state, None, Some(Action::ImageFullscreen), None),
        Kind::Cut => dispatch_action(state, Action::ClipboardCut),
        Kind::Copy => dispatch_action(state, Action::ClipboardCopy),
        Kind::Paste => dispatch_action(state, Action::ClipboardPaste),
        Kind::Trash => dispatch_action(state, Action::TrashSelected),
        Kind::SearchHome => match arg {
            Some(query) if !query.trim().is_empty() => update(state, AppEvent::SearchHome { query }),
            _ => fail(state, SEARCH_HOME_USAGE),
        },
    }
}

fn output(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let words: Vec<&str> = arg.map(str::split_whitespace).into_iter().flatten().collect();
    let action = match words.as_slice() {
        [] => Action::TogglePanel,
        ["close"] => Action::ClosePanel,
        ["tab"] => Action::OutputToTab,
        ["copy"] => Action::CopyLine,
        ["copy", "all"] => Action::CopyOutput,
        ["select"] => Action::SelectLines,
        ["browse"] => Action::OpenInBrowser,
        ["rerun"] => Action::RerunCommand,
        ["grow"] => Action::PanelGrow,
        ["shrink"] => Action::PanelShrink,
        _ => return fail(state, OUTPUT_USAGE),
    };
    dispatch_action(state, action)
}

fn view(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let request = match arg.map(str::trim) {
        Some("formatted") => ViewRequest::Set(ViewMode::Formatted),
        Some("source") => ViewRequest::Set(ViewMode::Source),
        Some("page") => ViewRequest::Set(ViewMode::Page),
        Some("text") => ViewRequest::Set(ViewMode::Text),
        Some("toggle") => ViewRequest::Toggle,
        _ => return fail(state, VIEW_USAGE),
    };
    let host = if state.windows_supported {
        let explicit_pdf = matches!(request, ViewRequest::Set(ViewMode::Page | ViewMode::Text));
        let focused_pdf = state.windows.last_focused().filter(|id| {
            state
                .windows
                .get(*id)
                .is_some_and(|w| view_modes(&w.source.path) == ViewModes::PageAndText)
        });
        let pane_is_both = state
            .explorer
            .preview
            .path
            .as_ref()
            .is_some_and(|p| view_modes(&p.path) == ViewModes::Both);
        if explicit_pdf {
            match state.windows.last_focused() {
                Some(id) => Some(DocHost::Window(id)),
                None => return fail(state, crate::state::doc_windows::NO_DOC_WINDOW),
            }
        } else if request == ViewRequest::Toggle && !pane_is_both {
            focused_pdf.map(DocHost::Window)
        } else {
            None
        }
    } else {
        match state.tabs.active_tab().kind {
            TabKind::Document(_) => Some(DocHost::Tab(state.tabs.active_id())),
            _ => None,
        }
    };
    doc_hosts::set_view(state, host, request)
}

fn rotate(state: &mut AppState) -> Vec<Effect> {
    if active_key_context(state) == KeyContext::ImageModal {
        return dispatch_action(state, Action::ImageRotate);
    }
    if state.windows_supported {
        if let Some(id) = state.windows.last_focused() {
            return doc_hosts::window_action(state, id, Action::DocRotate);
        }
        return Vec::new();
    }
    doc_hosts::active_tab_pdf_action(state, Action::DocRotate)
}

fn zoom(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let raw = arg.map(str::trim);
    if active_key_context(state) == KeyContext::ImageModal {
        let action = match raw {
            Some("in") => Action::ImageZoomIn,
            Some("out") => Action::ImageZoomOut,
            Some("fit") => Action::ImageZoomFit,
            Some(text) => match text.trim_end_matches('%').parse::<u16>() {
                Ok(percent) if (ZOOM_MIN..=ZOOM_MAX).contains(&percent) => {
                    return image_hosts::set_image_zoom(state, ImageHost::Modal, Some(percent));
                }
                _ => return fail(state, ZOOM_USAGE),
            },
            None => return fail(state, ZOOM_USAGE),
        };
        return dispatch_action(state, action);
    }
    let pdf_window = state
        .windows_supported
        .then(|| state.windows.last_focused())
        .flatten();
    if let Some(id) = pdf_window {
        return match raw {
            Some("in") => doc_hosts::window_action(state, id, Action::DocZoomIn),
            Some("out") => doc_hosts::window_action(state, id, Action::DocZoomOut),
            Some("fit") => doc_hosts::window_action(state, id, Action::DocZoomFit),
            Some("width") => doc_hosts::window_pdf_zoom(state, id, PdfZoom::FitWidth),
            Some("page") => doc_hosts::window_pdf_zoom(state, id, PdfZoom::FitPage),
            Some(text) => match text.trim_end_matches('%').parse::<u16>() {
                Ok(percent) if (PDF_ZOOM_MIN..=PDF_ZOOM_MAX).contains(&percent) => {
                    doc_hosts::window_pdf_zoom(state, id, PdfZoom::Percent(percent))
                }
                _ => fail(state, ZOOM_USAGE),
            },
            None => fail(state, ZOOM_USAGE),
        };
    }
    if !state.windows_supported && doc_hosts::active_tab_is_pdf_page(state) {
        return match raw {
            Some("in") => doc_hosts::active_tab_pdf_action(state, Action::DocZoomIn),
            Some("out") => doc_hosts::active_tab_pdf_action(state, Action::DocZoomOut),
            Some("fit") => doc_hosts::active_tab_pdf_action(state, Action::DocZoomFit),
            Some("width") => doc_hosts::active_tab_pdf_zoom(state, PdfZoom::FitWidth),
            Some("page") => doc_hosts::active_tab_pdf_zoom(state, PdfZoom::FitPage),
            Some(text) => match text.trim_end_matches('%').parse::<u16>() {
                Ok(percent) if (PDF_ZOOM_MIN..=PDF_ZOOM_MAX).contains(&percent) => {
                    doc_hosts::active_tab_pdf_zoom(state, PdfZoom::Percent(percent))
                }
                _ => fail(state, ZOOM_USAGE),
            },
            None => fail(state, ZOOM_USAGE),
        };
    }
    match raw {
        Some("in" | "out" | "fit" | "width" | "page") => Vec::new(),
        Some(text)
            if text
                .trim_end_matches('%')
                .parse::<u16>()
                .is_ok_and(|p| (ZOOM_MIN..=ZOOM_MAX).contains(&p)) =>
        {
            Vec::new()
        }
        _ => fail(state, ZOOM_USAGE),
    }
}

fn resolve_open(state: &mut AppState, display: String, mode: OpenMode) -> Vec<Effect> {
    let home = state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""));
    let path = normalize_user_path(&display, &state.explorer.cwd.path, home);
    let req = state.explorer.open_req.next();
    vec![Effect::ResolveOpen {
        req,
        path: VPath {
            backend: state.explorer.cwd.backend.clone(),
            path,
        },
        display,
        mode,
    }]
}

fn go_to_tab(state: &mut AppState, num: usize) -> Vec<Effect> {
    if num == 0 || num > state.tabs.tabs.len() {
        return fail(state, format!("no tab {num}"));
    }
    if matches!(state.overlay, Overlay::Image(_)) {
        state.overlay = Overlay::None;
    }
    let _ = state.tabs.select_number(num);
    schedule_preview(state, false);
    state.dirty = true;
    Vec::new()
}

fn tab_close(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let index = match arg {
        None => match active_key_context(state) {
            KeyContext::ImageModal => return Vec::new(),
            _ => state.tabs.active,
        },
        Some(text) => match text.parse::<usize>() {
            Ok(num) if num == 0 || num > state.tabs.tabs.len() => {
                return fail(state, format!("no tab {num}"));
            }
            Ok(num) => num - 1,
            Err(_) => return fail(state, "Usage: :tabclose [num]"),
        },
    };
    if index == 0 {
        return fail(state, EXPLORER_CLOSE_ERROR);
    }
    if state.tabs.close_index(index) {
        schedule_preview(state, false);
        state.dirty = true;
    }
    Vec::new()
}

fn sort(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    const USAGE: &str = "Usage: :sort <name|size|mtime|ext> [rev]";
    let mut words = arg.unwrap_or_default().split_whitespace();
    let sort = match words.next() {
        Some("name") => SortBy::Name,
        Some("size") => SortBy::Size,
        Some("mtime") => SortBy::Mtime,
        Some("ext") => SortBy::Ext,
        _ => return fail(state, USAGE),
    };
    let reverse = match (words.next(), words.next()) {
        (None, None) => false,
        (Some("rev"), None) => true,
        _ => return fail(state, USAGE),
    };
    update(state, AppEvent::SetSort { sort, reverse })
}

fn hidden(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let show = match arg {
        None => !state.explorer.show_hidden,
        Some("on") => true,
        Some("off") => false,
        Some(_) => return fail(state, "Usage: :hidden [on|off]"),
    };
    if show == state.explorer.show_hidden {
        return Vec::new();
    }
    dispatch_action(state, Action::ToggleHidden)
}

fn help(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let Some(topic) = arg else {
        return dispatch_action(state, Action::OpenHelp);
    };
    let Some(heading) = help::topic_heading(topic) else {
        return fail(state, format!("no help for '{topic}'"));
    };
    if matches!(state.overlay, Overlay::Image(_)) {
        state.overlay = Overlay::None;
    }
    doc_hosts::open_help(state, Some(&heading));
    Vec::new()
}

fn show_lines(state: &mut AppState, command: &str, body: Vec<String>) {
    if matches!(state.overlay, Overlay::Image(_)) {
        state.overlay = Overlay::None;
    }
    let mut lines = Vec::with_capacity(body.len() + 1);
    lines.push(format!("$ {command}"));
    lines.extend(body);
    let _ = state.tabs.open_or_replace_output(command, lines);
    state.dirty = true;
}

fn messages(state: &mut AppState) -> Vec<Effect> {
    if state.messages.is_empty() {
        state.set_info("no messages");
        state.dirty = true;
        return Vec::new();
    }
    let body = state
        .messages
        .iter()
        .map(|(level, text)| {
            let label = match level {
                MessageLevel::Info => "info",
                MessageLevel::Warn => "warning",
                MessageLevel::Error => "error",
            };
            format!("{label}: {text}")
        })
        .collect();
    show_lines(state, ":messages", body);
    Vec::new()
}

fn log(state: &mut AppState) -> Vec<Effect> {
    if state.journal.is_empty() {
        state.set_info("journal is empty");
        state.dirty = true;
        return Vec::new();
    }
    let body = state.journal.render_log(state.config.utc_offset_secs);
    show_lines(state, ":log", body);
    Vec::new()
}

fn page(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let text = arg.map_or_default(str::trim);
    let step = |sign: &str| text.strip_prefix(sign).and_then(|n| n.parse::<isize>().ok());
    let page = if let Some(delta) = step("+") {
        PageMove::Step(delta)
    } else if let Some(delta) = step("-") {
        PageMove::Step(-delta)
    } else if let Ok(number) = text.parse::<usize>()
        && number > 0
    {
        PageMove::Go(number)
    } else {
        return fail(state, "Usage: :page <n|+k|-k>");
    };
    doc_hosts::move_page(state, page)
}

fn export(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    let rest = arg.unwrap_or_default().trim();
    let (format, target) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, None), |(format, target)| (format, Some(target.trim())));
    if format != "txt" {
        return fail(state, doc_hosts::EXPORT_USAGE);
    }
    doc_hosts::export_text(state, None, target.filter(|target| !target.is_empty()))
}

fn print(state: &mut AppState, arg: Option<&str>) -> Vec<Effect> {
    match arg.map(str::trim).filter(|s| !s.is_empty()) {
        Some(file) => {
            let home = state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""));
            let resolved = normalize_user_path(file, &state.explorer.cwd.path, home);
            start_print_path(state, resolved)
        }
        None => dispatch_action(state, Action::PrintDocument),
    }
}

fn refuse(state: &mut AppState, kind: &str, display: &str) -> Vec<Effect> {
    fail(state, format!("cannot open {kind} in a tab: {display}"))
}

pub(super) fn open_resolved(
    state: &mut AppState,
    path: &VPath,
    display: &str,
    mode: OpenMode,
    resolved: Result<ResolvedOpen, String>,
) -> Vec<Effect> {
    let resolved = match resolved {
        Ok(resolved) => resolved,
        Err(message) => return fail(state, message),
    };
    if let OpenMode::Link(line) = mode {
        return open_link_target(state, path, display, resolved, line);
    }
    let context = active_key_context(state);
    if mode == OpenMode::Window {
        return open_in_window(state, path, display, resolved);
    }
    let in_tab = mode == OpenMode::Tab || context == KeyContext::DocumentTab;
    match resolved {
        ResolvedOpen::Directory if in_tab => refuse(state, "directory", display),
        ResolvedOpen::Directory => navigate_to(state, &path.path),
        ResolvedOpen::Special if in_tab => refuse(state, "special file", display),
        ResolvedOpen::Special => {
            state.set_info(format!("cannot open special file: {display}"));
            state.dirty = true;
            Vec::new()
        }
        ResolvedOpen::File {
            target,
            size,
            image_dimensions,
        } => match target {
            OpenTarget::Image => {
                if context == KeyContext::DocumentTab && state.tabs.select(0) {
                    schedule_preview(state, false);
                }
                dispatch_open_target(
                    state,
                    path,
                    OpenTarget::Image,
                    Some(size),
                    image_dimensions,
                    OpenAs::Default,
                )
            }
            OpenTarget::Archive(_) if in_tab => refuse(state, "archive", display),
            OpenTarget::Binary { .. } if in_tab => refuse(state, "binary", display),
            other => dispatch_open_target(state, path, other, Some(size), None, OpenAs::Default),
        },
    }
}

fn open_in_window(state: &mut AppState, path: &VPath, display: &str, resolved: ResolvedOpen) -> Vec<Effect> {
    match resolved {
        ResolvedOpen::Directory => fail(state, format!("cannot open directory in a window: {display}")),
        ResolvedOpen::Special => fail(state, format!("cannot open special file in a window: {display}")),
        ResolvedOpen::File {
            target: target @ (OpenTarget::Archive(_) | OpenTarget::Binary { .. }),
            ..
        } => {
            let kind = if matches!(target, OpenTarget::Archive(_)) {
                "archive"
            } else {
                "binary"
            };
            fail(state, format!("cannot open {kind} in a window: {display}"))
        }
        ResolvedOpen::File {
            target,
            size,
            image_dimensions,
        } => dispatch_open_target(state, path, target, Some(size), image_dimensions, OpenAs::Window),
    }
}

fn open_link_target(
    state: &mut AppState,
    path: &VPath,
    display: &str,
    resolved: ResolvedOpen,
    line: Option<usize>,
) -> Vec<Effect> {
    match resolved {
        ResolvedOpen::Directory => {
            let _ = state.tabs.select(0);
            navigate_to(state, &path.path)
        }
        ResolvedOpen::Special => {
            state.set_info(format!("cannot open special file: {display}"));
            state.dirty = true;
            Vec::new()
        }
        ResolvedOpen::File {
            target:
                OpenTarget::Markdown
                | OpenTarget::Html
                | OpenTarget::Pdf
                | OpenTarget::Code { .. }
                | OpenTarget::Data(_),
            ..
        } => open_document(state, path, line),
        ResolvedOpen::File {
            target,
            size,
            image_dimensions,
        } => dispatch_open_target(state, path, target, Some(size), image_dimensions, OpenAs::Default),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use clifexp_engine::journal::{FsOp, Transaction};
    use clifexp_platform::meta::{Entry, EntryKind};
    use clifexp_render::classify::ArchiveKind;

    use super::*;
    use crate::state::doc_view::ViewMode;
    use crate::state::doc_windows::DocHost;
    use crate::state::keymap::{
        DOCUMENT_TAB_BINDINGS, DOCUMENT_TAB_CHORDS, EXPLORER_BINDINGS, EXPLORER_CHORDS, GLOBAL_BINDINGS,
        GLOBAL_CHORDS, IMAGE_MODAL_BINDINGS, OUTPUT_PANEL_BINDINGS, OUTPUT_PANEL_CHORDS,
    };
    use crate::state::types::{ImageModalState, TabKind};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Ctx {
        Explorer,
        Modal,
        Doc,
        Panel,
    }

    const CONTEXTS: [Ctx; 4] = [Ctx::Explorer, Ctx::Modal, Ctx::Doc, Ctx::Panel];

    fn entry(name: &str, kind: EntryKind) -> Entry {
        Entry {
            name: name.to_owned(),
            path: PathBuf::from("/tmp").join(name),
            kind,
            size: Some(10),
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: None,
        }
    }

    fn base() -> AppState {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        let Effect::LoadDir { req, .. } = state.explorer.request_load(VPath::local("/tmp"), None) else {
            panic!("expected LoadDir");
        };
        let entries = vec![
            entry("sub", EntryKind::Dir),
            entry("a.png", EntryKind::File),
            entry("b.png", EntryKind::File),
            entry("c.md", EntryKind::File),
            entry("d.txt", EntryKind::File),
        ];
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/tmp"),
                result: Ok(entries),
            },
        );
        let _ = state.tabs.open_doc(PathBuf::from("/tmp/c.md"));
        let _ = state.tabs.open_doc(PathBuf::from("/tmp/d.txt"));
        let _ = state.tabs.select(0);
        state.explorer.cursor = 0;
        state.status.message = None;
        state
    }

    fn in_context(ctx: Ctx) -> AppState {
        let mut state = base();
        match ctx {
            Ctx::Explorer => {}
            Ctx::Modal => {
                let mut modal =
                    ImageModalState::new(vec![PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b.png")], 0);
                modal.listing = (state.explorer.filter_gen, state.explorer.entries_gen);
                state.overlay = Overlay::Image(modal);
            }
            Ctx::Doc => {
                let _ = state.tabs.select(1);
            }
            Ctx::Panel => {
                let lines = (0..30)
                    .map(|n| format!("line {n} https://example.com/{n}"))
                    .collect();
                super::super::output_panel::show(&mut state, "ls -1".to_owned(), lines, Vec::new());
                let _ = super::super::output_panel::move_cursor(&mut state, 12);
            }
        }
        state
    }

    fn ui(state: &mut AppState, line: &str) -> Vec<Effect> {
        dispatch(state, line).unwrap_or_else(|| panic!("`{line}` is not a UI command"))
    }

    fn resolve(state: &mut AppState, effects: &[Effect], resolved: ResolvedOpen) -> Vec<Effect> {
        let [
            Effect::ResolveOpen {
                req,
                path,
                display,
                mode,
            },
        ] = effects
        else {
            panic!("expected one ResolveOpen, got {effects:?}");
        };
        update(
            state,
            AppEvent::OpenResolved {
                req: *req,
                path: path.clone(),
                display: display.clone(),
                mode: *mode,
                resolved: Ok(resolved),
            },
        )
    }

    fn file(target: OpenTarget) -> ResolvedOpen {
        ResolvedOpen::File {
            target,
            size: 10,
            image_dimensions: Some((4, 4)),
        }
    }

    fn error(state: &AppState) -> Option<&str> {
        state
            .status
            .message
            .as_ref()
            .filter(|message| message.level == MessageLevel::Error)
            .map(|message| message.text.as_str())
    }

    fn info(state: &AppState) -> Option<&str> {
        state
            .status
            .message
            .as_ref()
            .filter(|message| message.level == MessageLevel::Info)
            .map(|message| message.text.as_str())
    }

    fn modal_image(state: &AppState) -> Option<PathBuf> {
        match &state.overlay {
            Overlay::Image(modal) => modal.current_path().map(Path::to_path_buf),
            _ => None,
        }
    }

    fn active_doc(state: &AppState) -> Option<PathBuf> {
        match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => Some(doc.path.clone()),
            _ => None,
        }
    }

    fn snapshot(state: &AppState, effects: &[Effect]) -> String {
        format!(
            "{:?}|{:?}|{:?}|{}|{}|{:?}|{}|{effects:?}",
            state.output_panel,
            state.tabs,
            state.overlay,
            state.explorer.cursor,
            state.explorer.show_hidden,
            state.status.message.as_ref().map(|message| &message.text),
            state.should_quit,
        )
    }

    #[test]
    fn next_moves_cursor_in_explorer() {
        let mut state = in_context(Ctx::Explorer);
        let _ = ui(&mut state, ":next");
        assert_eq!(state.explorer.cursor, 1);
        let _ = ui(&mut state, ":n");
        assert_eq!(state.explorer.cursor, 2);
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn next_cycles_image_in_modal() {
        let mut state = in_context(Ctx::Modal);
        let effects = ui(&mut state, ":n");
        assert_eq!(modal_image(&state), Some(PathBuf::from("/tmp/b.png")));
        assert!(matches!(effects.as_slice(), [Effect::DecodeImage { .. }, ..]));
        assert_eq!(state.explorer.cursor, 0);
    }

    #[test]
    fn zoom_command_takes_steps_and_percentages() {
        let mut state = in_context(Ctx::Modal);
        if let Overlay::Image(modal) = &mut state.overlay {
            modal.decoded_size = Some((800, 600));
        }
        let _ = ui(&mut state, ":zoom 150");
        assert!(matches!(&state.overlay, Overlay::Image(m) if m.zoom == Some(150)));
        let _ = ui(&mut state, ":zoom 50%");
        assert!(matches!(&state.overlay, Overlay::Image(m) if m.zoom == Some(50)));
        let _ = ui(&mut state, ":zoom fit");
        assert!(matches!(&state.overlay, Overlay::Image(m) if m.zoom.is_none()));
        let _ = ui(&mut state, ":zoom 5");
        assert_eq!(
            state.status.message.as_ref().map(|m| m.text.as_str()),
            Some(ZOOM_USAGE)
        );
        let _ = ui(&mut state, ":rotate");
        let _ = ui(&mut state, ":fullscreen");
        assert!(matches!(&state.overlay, Overlay::Image(m) if m.quarter_turns == 1 && m.fullscreen));
    }

    #[test]
    fn zoom_outside_the_modal_does_nothing() {
        let mut state = in_context(Ctx::Explorer);
        assert!(ui(&mut state, ":zoom 150").is_empty());
        assert!(ui(&mut state, ":zoom in").is_empty());
        assert!(matches!(state.overlay, Overlay::None));
    }

    #[test]
    fn next_switches_tab_in_document_tab() {
        let mut state = in_context(Ctx::Doc);
        let _ = ui(&mut state, ":next");
        assert_eq!(state.tabs.active, 2);
    }

    #[test]
    fn prev_moves_cursor_in_explorer() {
        let mut state = in_context(Ctx::Explorer);
        state.explorer.cursor = 2;
        let _ = ui(&mut state, ":prev");
        assert_eq!(state.explorer.cursor, 1);
        let _ = ui(&mut state, ":p");
        assert_eq!(state.explorer.cursor, 0);
    }

    #[test]
    fn prev_cycles_image_in_modal() {
        let mut state = in_context(Ctx::Modal);
        let _ = ui(&mut state, ":p");
        assert_eq!(modal_image(&state), Some(PathBuf::from("/tmp/b.png")));
    }

    #[test]
    fn prev_switches_tab_in_document_tab() {
        let mut state = in_context(Ctx::Doc);
        let _ = ui(&mut state, ":prev");
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn open_in_explorer_routes_image_doc_and_directory() {
        let mut state = in_context(Ctx::Explorer);
        let effects = ui(&mut state, ":open b.png");
        let _ = resolve(&mut state, &effects, file(OpenTarget::Image));
        assert_eq!(modal_image(&state), Some(PathBuf::from("/tmp/b.png")));

        let mut state = in_context(Ctx::Explorer);
        let effects = ui(&mut state, ":open notes.md");
        let effects = resolve(&mut state, &effects, file(OpenTarget::Markdown));
        assert_eq!(active_doc(&state), Some(PathBuf::from("/tmp/notes.md")));
        assert!(matches!(effects.as_slice(), [Effect::RenderDoc { .. }]));

        let mut state = in_context(Ctx::Explorer);
        let effects = ui(&mut state, ":open sub");
        let effects = resolve(&mut state, &effects, ResolvedOpen::Directory);
        assert!(matches!(
            effects.as_slice(),
            [Effect::LoadDir { path, .. }] if path.path == Path::new("/tmp/sub")
        ));
    }

    #[test]
    fn bare_open_in_explorer_opens_the_selection() {
        let mut state = in_context(Ctx::Explorer);
        let effects = ui(&mut state, ":open");
        assert!(matches!(
            effects.as_slice(),
            [Effect::LoadDir { path, .. }] if path.path == Path::new("/tmp/sub")
        ));
    }

    #[test]
    fn open_in_modal_replaces_the_image_or_moves_a_doc_to_a_tab() {
        let mut state = in_context(Ctx::Modal);
        let effects = ui(&mut state, ":open b.png");
        let effects = resolve(&mut state, &effects, file(OpenTarget::Image));
        assert_eq!(modal_image(&state), Some(PathBuf::from("/tmp/b.png")));
        assert!(matches!(effects.as_slice(), [Effect::DecodeImage { .. }, ..]));

        let effects = ui(&mut state, ":open notes.md");
        let _ = resolve(&mut state, &effects, file(OpenTarget::Markdown));
        assert_eq!(state.overlay, Overlay::None);
        assert_eq!(active_doc(&state), Some(PathBuf::from("/tmp/notes.md")));
    }

    #[test]
    fn open_in_document_tab_opens_a_new_tab() {
        let mut state = in_context(Ctx::Doc);
        let effects = ui(&mut state, ":open notes.md");
        let _ = resolve(&mut state, &effects, file(OpenTarget::Markdown));
        assert_eq!(state.tabs.tabs.len(), 4);
        assert_eq!(active_doc(&state), Some(PathBuf::from("/tmp/notes.md")));

        let effects = ui(&mut state, ":open sub");
        let _ = resolve(&mut state, &effects, ResolvedOpen::Directory);
        assert_eq!(error(&state), Some("cannot open directory in a tab: sub"));
    }

    #[test]
    fn open_reports_resolution_errors() {
        let mut state = in_context(Ctx::Explorer);
        let effects = ui(&mut state, ":open missing.txt");
        let [
            Effect::ResolveOpen {
                req,
                path,
                display,
                mode,
            },
        ] = effects.as_slice()
        else {
            panic!("expected ResolveOpen");
        };
        let _ = update(
            &mut state,
            AppEvent::OpenResolved {
                req: *req,
                path: path.clone(),
                display: display.clone(),
                mode: *mode,
                resolved: Err("no such file or directory: missing.txt".to_owned()),
            },
        );
        assert_eq!(error(&state), Some("no such file or directory: missing.txt"));
    }

    #[test]
    fn document_opens_become_window_intents_when_windows_are_supported() {
        for line in [":open notes.md", ":tab notes.md", ":tabnew notes.md"] {
            let mut state = in_context(Ctx::Explorer);
            state.windows_supported = true;
            state.explorer.preview.doc.mode = ViewMode::Source;
            let tabs = state.tabs.len();
            let effects = ui(&mut state, line);
            let effects = resolve(&mut state, &effects, file(OpenTarget::Markdown));
            assert!(
                matches!(
                    effects.as_slice(),
                    [Effect::RenderDoc { host: DocHost::Window(_), path, mode: ViewMode::Source, .. }] if path.path.ends_with("notes.md")
                ),
                "{line}: {effects:?}"
            );
            assert_eq!(state.tabs.len(), tabs, "{line}");

            let mut state = in_context(Ctx::Explorer);
            let effects = ui(&mut state, line);
            let effects = resolve(&mut state, &effects, file(OpenTarget::Markdown));
            assert!(
                matches!(effects.as_slice(), [Effect::RenderDoc { .. }]),
                "{line}: {effects:?}"
            );
            assert_eq!(state.tabs.len(), tabs + 1, "{line}");
        }
    }

    #[test]
    fn stale_open_resolution_is_dropped() {
        let mut state = in_context(Ctx::Explorer);
        let first = ui(&mut state, ":open c.md");
        let _ = ui(&mut state, ":open d.txt");
        let effects = resolve(&mut state, &first, file(OpenTarget::Markdown));
        assert!(effects.is_empty());
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn close_in_explorer_quits_after_confirming_running_jobs() {
        for verb in [":close", ":q"] {
            let mut state = in_context(Ctx::Explorer);
            let effects = ui(&mut state, verb);
            assert_eq!(effects, vec![Effect::Quit]);
            assert!(state.should_quit);

            let mut state = in_context(Ctx::Explorer);
            state.status.active_jobs = 1;
            let effects = ui(&mut state, verb);
            assert!(effects.is_empty());
            assert!(matches!(state.overlay, Overlay::Confirm(_)));
        }
    }

    #[test]
    fn close_in_modal_closes_the_modal() {
        for verb in [":close", ":q"] {
            let mut state = in_context(Ctx::Modal);
            let _ = ui(&mut state, verb);
            assert_eq!(state.overlay, Overlay::None);
            assert!(!state.should_quit);
            assert_eq!(state.tabs.tabs.len(), 3);
        }
    }

    #[test]
    fn close_in_document_tab_closes_the_tab() {
        for verb in [":close", ":q"] {
            let mut state = in_context(Ctx::Doc);
            let _ = ui(&mut state, verb);
            assert_eq!(state.tabs.tabs.len(), 2);
            assert_eq!(state.tabs.active, 0);
            assert!(!state.should_quit);
        }
    }

    #[test]
    fn quit_and_qa_quit_from_every_context() {
        for ctx in CONTEXTS {
            for verb in [":quit", ":qa"] {
                let mut state = in_context(ctx);
                assert_eq!(ui(&mut state, verb), vec![Effect::Quit], "{ctx:?} {verb}");
                assert!(state.should_quit);
            }
        }
    }

    #[test]
    fn tab_number_in_explorer_goes_to_tab() {
        let mut state = in_context(Ctx::Explorer);
        let _ = ui(&mut state, ":tab 3");
        assert_eq!(state.tabs.active, 2);
    }

    #[test]
    fn tab_number_in_modal_closes_modal_then_goes_to_tab() {
        let mut state = in_context(Ctx::Modal);
        let _ = ui(&mut state, ":tab 2");
        assert_eq!(state.overlay, Overlay::None);
        assert_eq!(state.tabs.active, 1);
    }

    #[test]
    fn tab_number_in_document_tab_goes_to_tab() {
        let mut state = in_context(Ctx::Doc);
        let _ = ui(&mut state, ":tab 1");
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn tab_out_of_range_is_an_error_in_every_context() {
        for ctx in CONTEXTS {
            let mut state = in_context(ctx);
            let active = state.tabs.active;
            let _ = ui(&mut state, ":tab 99");
            assert_eq!(error(&state), Some("no tab 99"), "{ctx:?}");
            assert_eq!(state.tabs.active, active);
            let _ = ui(&mut state, ":tab 0");
            assert_eq!(error(&state), Some("no tab 0"));
        }
    }

    #[test]
    fn tab_file_and_tabnew_follow_fr_1_2b_in_every_context() {
        for ctx in CONTEXTS {
            for verb in [":tab", ":tabnew"] {
                let label = format!("{ctx:?} {verb}");

                let mut state = in_context(ctx);
                let effects = ui(&mut state, &format!("{verb} notes.md"));
                let effects = resolve(&mut state, &effects, file(OpenTarget::Markdown));
                assert_eq!(
                    active_doc(&state),
                    Some(PathBuf::from("/tmp/notes.md")),
                    "{label}"
                );
                assert_eq!(state.overlay, Overlay::None, "{label}");
                assert!(
                    matches!(effects.as_slice(), [Effect::RenderDoc { .. }]),
                    "{label}"
                );

                let mut state = in_context(ctx);
                let effects = ui(&mut state, &format!("{verb} b.png"));
                let _ = resolve(&mut state, &effects, file(OpenTarget::Image));
                assert_eq!(modal_image(&state), Some(PathBuf::from("/tmp/b.png")), "{label}");
                assert_eq!(state.tabs.active, 0, "{label}");
                assert_eq!(state.tabs.tabs.len(), 3, "{label}");

                for (name, resolved, kind) in [
                    ("sub", ResolvedOpen::Directory, "directory"),
                    ("x.zip", file(OpenTarget::Archive(ArchiveKind::Zip)), "archive"),
                    ("blob", file(OpenTarget::Binary { mime: None }), "binary"),
                ] {
                    let mut state = in_context(ctx);
                    let before = (state.tabs.clone(), state.overlay.clone());
                    let effects = ui(&mut state, &format!("{verb} {name}"));
                    let effects = resolve(&mut state, &effects, resolved);
                    assert!(effects.is_empty(), "{label} {name}");
                    let expected = format!("cannot open {kind} in a tab: {name}");
                    assert_eq!(error(&state), Some(expected.as_str()), "{label}");
                    assert_eq!(
                        (state.tabs.clone(), state.overlay.clone()),
                        before,
                        "{label} {name}"
                    );
                }
            }

            let mut state = in_context(ctx);
            let before = state.tabs.clone();
            assert!(ui(&mut state, ":tabnew").is_empty());
            assert_eq!(
                error(&state),
                Some("Usage: :tabnew <file> (multiple Explorer tabs are not supported)")
            );
            assert_eq!(state.tabs, before);
            let _ = ui(&mut state, ":tab");
            assert_eq!(error(&state), Some(TAB_USAGE));
        }
    }

    #[test]
    fn tab_file_focuses_an_already_open_document() {
        let mut state = in_context(Ctx::Explorer);
        let effects = ui(&mut state, ":tab c.md");
        let effects = resolve(&mut state, &effects, file(OpenTarget::Markdown));
        assert!(effects.is_empty());
        assert_eq!(state.tabs.tabs.len(), 3);
        assert_eq!(state.tabs.active, 1);
    }

    #[test]
    fn tabclose_in_explorer_is_an_error() {
        let mut state = in_context(Ctx::Explorer);
        let _ = ui(&mut state, ":tabclose");
        assert_eq!(error(&state), Some("cannot close Explorer"));
        assert_eq!(state.tabs.tabs.len(), 3);
        let _ = ui(&mut state, ":tabclose 1");
        assert_eq!(error(&state), Some("cannot close Explorer"));
        let _ = ui(&mut state, ":tabclose 7");
        assert_eq!(error(&state), Some("no tab 7"));
        let _ = ui(&mut state, ":tabclose 3");
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn tabclose_in_modal_does_nothing() {
        let mut state = in_context(Ctx::Modal);
        let _ = ui(&mut state, ":tabclose");
        assert_eq!(state.tabs.tabs.len(), 3);
        assert!(matches!(state.overlay, Overlay::Image(_)));
        assert_eq!(error(&state), None);
    }

    #[test]
    fn tabclose_in_document_tab_closes_it() {
        let mut state = in_context(Ctx::Doc);
        let _ = ui(&mut state, ":tabclose");
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn explorer_tab_cannot_be_closed_or_duplicated() {
        for ctx in CONTEXTS {
            let mut state = in_context(ctx);
            for line in [":tabclose 1", ":tabnew", ":q", ":close", ":tabclose"] {
                let _ = ui(&mut state, line);
                assert!(
                    matches!(state.tabs.tabs[0].kind, TabKind::Explorer),
                    "{ctx:?} {line}"
                );
            }
            let explorers = state
                .tabs
                .tabs
                .iter()
                .filter(|tab| matches!(tab.kind, TabKind::Explorer))
                .count();
            assert_eq!(explorers, 1);
        }
    }

    #[test]
    fn fs_builtins_run_against_the_explorer_cwd_in_every_context() {
        for ctx in CONTEXTS {
            let mut state = in_context(ctx);
            assert!(dispatch(&mut state, "mkdir new").is_none());
            assert!(dispatch(&mut state, ":cp a b").is_none());
            let effects = command_flow::start_command(&mut state, "mkdir new".to_owned());
            let [Effect::RunCommand(request)] = effects.as_slice() else {
                panic!("expected RunCommand");
            };
            assert_eq!(request.cwd.path, Path::new("/tmp"), "{ctx:?}");
        }
    }

    #[test]
    fn sort_hidden_and_reload_drive_the_explorer() {
        let mut state = in_context(Ctx::Explorer);
        let effects = ui(&mut state, ":sort size rev");
        assert_eq!(state.explorer.sort, SortBy::Size);
        assert!(state.explorer.sort_reverse);
        assert!(matches!(effects.as_slice(), [Effect::LoadDir { .. }]));
        let _ = ui(&mut state, ":sort mtime");
        assert_eq!(state.explorer.sort, SortBy::Mtime);
        assert!(!state.explorer.sort_reverse);
        let _ = ui(&mut state, ":sort color");
        assert_eq!(error(&state), Some("Usage: :sort <name|size|mtime|ext> [rev]"));

        let effects = ui(&mut state, ":hidden on");
        assert!(state.explorer.show_hidden);
        assert!(matches!(effects.as_slice(), [Effect::LoadDir { .. }]));
        assert!(ui(&mut state, ":hidden on").is_empty());
        let _ = ui(&mut state, ":hidden");
        assert!(!state.explorer.show_hidden);
        let _ = ui(&mut state, ":hidden maybe");
        assert_eq!(error(&state), Some("Usage: :hidden [on|off]"));

        let effects = ui(&mut state, ":reload");
        assert!(matches!(effects.as_slice(), [Effect::LoadDir { .. }]));
        assert!(state.explorer.pending_git_refresh);
    }

    #[test]
    fn help_opens_the_help_tab_at_a_command_section() {
        fn top_line(state: &AppState) -> String {
            let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
                panic!("expected the Help tab");
            };
            let rendered = doc.view.doc.as_ref().expect("help is rendered");
            rendered.lines[doc.view.scroll].text()
        }
        let mut state = in_context(Ctx::Explorer);
        let _ = ui(&mut state, ":help");
        assert_eq!(state.tabs.active_tab().title, "Help");
        assert!(top_line(&state).contains("CliFExp Help"));

        let mut state = in_context(Ctx::Explorer);
        assert!(ui(&mut state, ":help cp").is_empty());
        assert_eq!(state.tabs.active_tab().title, "Help");
        assert!(top_line(&state).contains("cp"));
        let tabs = state.tabs.tabs.len();

        let _ = ui(&mut state, ":help :n");
        assert!(top_line(&state).contains(":next"));
        let _ = ui(&mut state, ":help tabnew");
        assert!(top_line(&state).contains(":tabnew"));
        assert_eq!(state.tabs.tabs.len(), tabs);
        let _ = ui(&mut state, ":help nope");
        assert_eq!(error(&state), Some("no help for 'nope'"));
    }

    #[test]
    fn messages_and_log_open_the_output_tab() {
        let mut state = in_context(Ctx::Explorer);
        let _ = ui(&mut state, ":messages");
        assert_eq!(info(&state), Some("no messages"));
        let _ = ui(&mut state, ":log");
        assert_eq!(info(&state), Some("journal is empty"));

        state.messages.push((MessageLevel::Warn, "careful".to_owned()));
        let _ = ui(&mut state, ":tab 42");
        let _ = ui(&mut state, ":messages");
        let TabKind::Output(out) = &state.tabs.active_tab().kind else {
            panic!("expected Output tab");
        };
        assert_eq!(
            out.lines,
            vec!["$ :messages", "warning: careful", "error: no tab 42"]
        );

        let _ = state.journal.record(Transaction::new(
            "rm -f gone",
            vec![FsOp::DeletePermanent {
                path: PathBuf::from("/tmp/gone"),
            }],
            std::time::SystemTime::UNIX_EPOCH,
        ));
        let _ = ui(&mut state, ":log");
        let TabKind::Output(out) = &state.tabs.active_tab().kind else {
            panic!("expected Output tab");
        };
        assert_eq!(out.lines[0], "$ :log");
    }

    #[test]
    fn future_commands_report_their_release() {
        let mut state = in_context(Ctx::Explorer);
        let _ = ui(&mut state, ":vsplit 2");
        assert_eq!(info(&state), Some(":vsplit is available in v2.0"));
        let _ = ui(&mut state, ":diffimg");
        assert_eq!(info(&state), Some(":diffimg is available in v2.0"));
        let _ = ui(&mut state, ":mark *.png");
        assert_eq!(info(&state), Some(":mark is available in v1.5"));
        assert!(dispatch(&mut state, "vsplit").is_none());
        assert!(dispatch(&mut state, ":frobnicate").is_none());
    }

    #[test]
    fn bare_ui_names_route_here_but_builtins_do_not() {
        let mut state = in_context(Ctx::Explorer);
        assert!(dispatch(&mut state, "reload").is_some());
        assert!(dispatch(&mut state, "tab 2").is_some());
        assert_eq!(state.tabs.active, 1);
        assert!(dispatch(&mut state, "ls -la").is_none());
        assert!(dispatch(&mut state, ":ls").is_none());
        assert!(dispatch(&mut state, ": cp a b").is_none());
        let effects = ui(&mut state, ":open \"my notes.md\"");
        assert!(matches!(
            effects.as_slice(),
            [Effect::ResolveOpen { path, display, .. }]
                if path.path == Path::new("/tmp/my notes.md") && display == "my notes.md"
        ));
    }

    #[test]
    fn every_action_command_exists_in_the_real_registry() {
        let builtins = Registry::standard();
        for &action in Action::ALL {
            let command = action.cli_command();
            if command == ":" || command == "/" {
                continue;
            }
            let verb = command.split_whitespace().next().unwrap_or_default();
            let known = match verb.strip_prefix(':') {
                Some(name) => lookup(name).is_some(),
                None => builtins.lookup(verb).is_some(),
            };
            assert!(known, "`{command}` for {action:?} is not a registered command");
        }
    }

    #[test]
    fn keymap_and_commands_agree_per_context() {
        const CONTEXT_REMAPS: &[(Ctx, Action)] = &[
            (Ctx::Explorer, Action::NextTab),
            (Ctx::Explorer, Action::PrevTab),
            (Ctx::Explorer, Action::HalfPageDown),
            (Ctx::Explorer, Action::HalfPageUp),
            (Ctx::Modal, Action::NextTab),
            (Ctx::Modal, Action::PrevTab),
            (Ctx::Doc, Action::ScrollDown),
            (Ctx::Doc, Action::ScrollUp),
            (Ctx::Doc, Action::HalfPageDown),
            (Ctx::Doc, Action::HalfPageUp),
            (Ctx::Doc, Action::FocusToc),
            (Ctx::Doc, Action::OpenLink),
            (Ctx::Panel, Action::ScrollDown),
            (Ctx::Panel, Action::ScrollUp),
            (Ctx::Panel, Action::HalfPageDown),
            (Ctx::Panel, Action::HalfPageUp),
        ];
        let mut checked = 0;
        for ctx in CONTEXTS {
            let (bindings, chords): (&[_], &[_]) = match ctx {
                Ctx::Explorer => (EXPLORER_BINDINGS, EXPLORER_CHORDS),
                Ctx::Modal => (IMAGE_MODAL_BINDINGS, &[]),
                Ctx::Doc => (DOCUMENT_TAB_BINDINGS, DOCUMENT_TAB_CHORDS),
                Ctx::Panel => (OUTPUT_PANEL_BINDINGS, OUTPUT_PANEL_CHORDS),
            };
            let actions = bindings
                .iter()
                .chain(GLOBAL_BINDINGS)
                .map(|binding| binding.action)
                .chain(chords.iter().chain(GLOBAL_CHORDS).map(|chord| chord.action));
            for action in actions {
                let command = action.cli_command();
                if !command.starts_with(':')
                    || command == ":"
                    || command == ":tab"
                    || CONTEXT_REMAPS.contains(&(ctx, action))
                {
                    continue;
                }
                let mut by_key = in_context(ctx);
                let key_effects = dispatch_action(&mut by_key, action);
                let mut by_command = in_context(ctx);
                let command_effects = ui(&mut by_command, command);
                assert_eq!(
                    snapshot(&by_key, &key_effects),
                    snapshot(&by_command, &command_effects),
                    "{ctx:?}: {action:?} vs `{command}`"
                );
                checked += 1;
            }
        }
        assert!(checked >= 25, "only {checked} bindings compared");
    }
}
