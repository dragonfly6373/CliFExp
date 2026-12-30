use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use clifexp_core::event::AppEvent;
use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
use clifexp_core::state::{AppState, CliMode, Focus, Overlay};
use clifexp_engine::syntax::quote;
use clifexp_platform::config::TabBarMode;
use egui::{Pos2, Rect, ResizeDirection};

use crate::theme::SIDEBAR_AUTO_HIDE_WIDTH;
use crate::view;

pub const SEGMENT_MAX_CHARS: usize = 24;
pub const CURRENT_MAX_CHARS: usize = 40;
pub const LOCATION_PREFIX: &str = "cd ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PillSegment {
    pub label: String,
    pub path: PathBuf,
    pub home: bool,
    pub root: bool,
    pub current: bool,
}

pub fn pill_segments(cwd: &Path, home: Option<&Path>) -> Vec<PillSegment> {
    let crumbs = view::breadcrumbs(cwd, home);
    let last = crumbs.len().saturating_sub(1);
    crumbs
        .into_iter()
        .enumerate()
        .map(|(idx, crumb)| {
            let current = idx == last;
            let root = !crumb.is_home && idx == 0 && crumb.path.parent().is_none();
            let max = if current {
                CURRENT_MAX_CHARS
            } else {
                SEGMENT_MAX_CHARS
            };
            PillSegment {
                label: elide_middle(&crumb.label, max),
                path: crumb.path,
                home: crumb.is_home,
                root,
                current,
            }
        })
        .collect()
}

pub fn separator_before(segments: &[PillSegment], idx: usize) -> bool {
    idx > 0 && !segments[idx - 1].root
}

pub fn elide_middle(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars || max_chars < 3 {
        return text.to_owned();
    }
    let keep = max_chars - 1;
    let head = keep.div_ceil(2);
    let tail = keep / 2;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    format!("{start}…{end}")
}

pub fn first_visible(widths: &[f32], available: f32) -> usize {
    let mut used = 0.0;
    for (idx, width) in widths.iter().enumerate().rev() {
        used += width;
        if used > available {
            return (idx + 1).min(widths.len().saturating_sub(1));
        }
    }
    0
}

pub fn location_prefill(cwd: &Path) -> String {
    let mut text = cwd.to_string_lossy().into_owned();
    if !text.ends_with(MAIN_SEPARATOR) {
        text.push(MAIN_SEPARATOR);
    }
    format!("{LOCATION_PREFIX}{}", quote(&text))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationText<'a> {
    pub text: &'a str,
    pub cursor: usize,
}

pub fn location_text(buffer: &str, cursor: usize) -> LocationText<'_> {
    let cursor = cursor.min(buffer.len());
    match buffer.strip_prefix(LOCATION_PREFIX) {
        Some(rest) => LocationText {
            text: rest,
            cursor: cursor.saturating_sub(LOCATION_PREFIX.len()),
        },
        None => LocationText { text: buffer, cursor },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreshEdit {
    Replace,
    Keep,
    Ignore,
}

pub fn fresh_edit(event: &AppEvent) -> FreshEdit {
    match event {
        AppEvent::Paste(_) => FreshEdit::Replace,
        AppEvent::Key(key) => match key.code {
            KeyCode::Char(_)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                FreshEdit::Replace
            }
            KeyCode::Backspace | KeyCode::Delete => FreshEdit::Replace,
            _ => FreshEdit::Keep,
        },
        _ => FreshEdit::Ignore,
    }
}

pub fn replace_location(event: AppEvent) -> [AppEvent; 3] {
    [
        AppEvent::Key(KeyInput::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
        AppEvent::Paste(LOCATION_PREFIX.to_owned()),
        event,
    ]
}

pub fn location_editing(state: &AppState, flag: bool) -> bool {
    flag && state.focus == Focus::Cli(CliMode::Command)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderAction {
    NewFolder,
    OpenInConsole,
    Reload,
    AddBookmark,
    CopyLocation,
    Paste,
    SelectAll,
    Properties,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderItem {
    pub action: FolderAction,
    pub label: &'static str,
    pub hint: &'static str,
    pub enabled: bool,
    pub section: u8,
}

pub fn folder_menu(is_current: bool) -> Vec<FolderItem> {
    let item = |action, label, hint, enabled, section| FolderItem {
        action,
        label,
        hint,
        enabled,
        section,
    };
    vec![
        item(FolderAction::NewFolder, "New Folder…", "Shift+Ctrl+N", true, 0),
        item(FolderAction::OpenInConsole, "Open in Console", ":", true, 1),
        item(FolderAction::Reload, "Reload", "r / F5", is_current, 1),
        item(FolderAction::AddBookmark, "Add to Bookmarks", "", true, 2),
        item(FolderAction::CopyLocation, "Copy Location", "", true, 2),
        item(FolderAction::Paste, "Paste", "Ctrl+V", is_current, 2),
        item(FolderAction::SelectAll, "Select All", "v1.5", false, 2),
        item(FolderAction::Properties, "Properties", "Alt+Return", true, 3),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMenuAction {
    Undo,
    Redo,
    Preferences,
    Shortcuts,
    Help,
    About,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppMenuItem {
    pub action: AppMenuAction,
    pub label: &'static str,
    pub hint: &'static str,
    pub enabled: bool,
    pub section: u8,
}

pub fn app_menu(shortcuts_dialog: bool) -> Vec<AppMenuItem> {
    let item = |action, label, hint, enabled, section| AppMenuItem {
        action,
        label,
        hint,
        enabled,
        section,
    };
    vec![
        item(AppMenuAction::Undo, "Undo", "v1.5", false, 0),
        item(AppMenuAction::Redo, "Redo", "v1.5", false, 0),
        item(AppMenuAction::Preferences, "Preferences", "Ctrl+,", true, 1),
        item(
            AppMenuAction::Shortcuts,
            "Keyboard Shortcuts",
            "Ctrl+?",
            shortcuts_dialog,
            1,
        ),
        item(AppMenuAction::Help, "Help", "?", true, 1),
        item(AppMenuAction::About, "About CliFExp", "", true, 1),
        item(AppMenuAction::Quit, "Quit", "q", true, 2),
    ]
}

pub fn search_visible(state: &AppState) -> bool {
    state.tabs.is_explorer_active()
        && !matches!(state.overlay, Overlay::Image(_))
        && (state.focus == Focus::Cli(CliMode::Filter) || !state.explorer.filter.is_empty())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchView {
    pub text: String,
    pub cursor: Option<usize>,
}

pub fn search_view(state: &AppState) -> SearchView {
    if state.focus == Focus::Cli(CliMode::Filter) {
        SearchView {
            text: state.cli.buffer.clone(),
            cursor: Some(state.cli.cursor.min(state.cli.buffer.len())),
        }
    } else {
        SearchView {
            text: state.explorer.filter.clone(),
            cursor: None,
        }
    }
}

pub fn cli_bar_hidden(state: &AppState, location_editing: bool) -> bool {
    state.focus == Focus::Cli(CliMode::Filter) || location_editing
}

pub fn tab_bar_visible(mode: TabBarMode, tabs: usize) -> bool {
    mode == TabBarMode::Always || tabs > 1
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sidebar {
    choice: Option<bool>,
    narrow: Option<bool>,
}

impl Sidebar {
    pub fn visible(&mut self, width: f32) -> bool {
        let narrow = width < SIDEBAR_AUTO_HIDE_WIDTH;
        if self.narrow != Some(narrow) {
            self.narrow = Some(narrow);
            self.choice = None;
        }
        self.choice.unwrap_or(!narrow)
    }

    pub fn toggle(&mut self, width: f32) {
        let shown = self.visible(width);
        self.choice = Some(!shown);
    }
}

pub fn resize_direction(pos: Pos2, rect: Rect, margin: f32) -> Option<ResizeDirection> {
    if !rect.expand(1.0).contains(pos) {
        return None;
    }
    let west = pos.x - rect.left() <= margin;
    let east = rect.right() - pos.x <= margin;
    let north = pos.y - rect.top() <= margin;
    let south = rect.bottom() - pos.y <= margin;
    let direction = match (north, south, west, east) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::North,
        (_, true, ..) => ResizeDirection::South,
        (_, _, true, _) => ResizeDirection::West,
        (_, _, _, true) => ResizeDirection::East,
        _ => return None,
    };
    Some(direction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clifexp_core::state::{Action, Effect, update};
    use egui::pos2;

    #[test]
    fn middle_elision_keeps_both_ends() {
        assert_eq!(elide_middle("checkout-director", 7), "che…tor");
        assert_eq!(elide_middle("short", 7), "short");
        assert_eq!(elide_middle("exactly7", 8), "exactly7");
        assert_eq!(elide_middle("日本語のフォルダ名です", 6), "日本語…です");
        assert_eq!(elide_middle("abc", 2), "abc");
    }

    #[test]
    fn segments_under_home_start_with_home_and_mark_the_current_folder() {
        let segments = pill_segments(
            Path::new("/home/u/projects/a-very-long-folder-name-that-needs-elision/src"),
            Some(Path::new("/home/u")),
        );
        let labels: Vec<&str> = segments.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["Home", "projects", "a-very-long-…eds-elision", "src"]);
        assert!(segments[0].home && !segments[0].root);
        assert!(segments[3].current && !segments[2].current);
        assert!((1..4).all(|idx| separator_before(&segments, idx)));
    }

    #[test]
    fn segments_outside_home_start_at_the_root_without_a_double_separator() {
        let segments = pill_segments(Path::new("/usr/lib"), Some(Path::new("/home/u")));
        let labels: Vec<&str> = segments.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["/", "usr", "lib"]);
        assert!(segments[0].root);
        assert!(!separator_before(&segments, 1));
        assert!(separator_before(&segments, 2));
    }

    #[test]
    fn leading_segments_scroll_off_when_space_runs_out() {
        let widths = [60.0, 80.0, 100.0, 50.0];
        assert_eq!(first_visible(&widths, 400.0), 0);
        assert_eq!(first_visible(&widths, 290.0), 0);
        assert_eq!(first_visible(&widths, 289.0), 1);
        assert_eq!(first_visible(&widths, 151.0), 2);
        assert_eq!(first_visible(&widths, 149.0), 3);
        assert_eq!(first_visible(&widths, 10.0), 3);
        assert_eq!(first_visible(&[], 10.0), 0);
    }

    #[test]
    fn location_entry_prefills_and_parses_the_cd_line() {
        let prefill = location_prefill(Path::new("/srv/data"));
        assert_eq!(prefill, format!("cd /srv/data{MAIN_SEPARATOR}"));
        assert_eq!(location_prefill(Path::new("/")), "cd /");
        assert_eq!(location_prefill(Path::new("/my docs")), "cd '/my docs/'");
        let parsed = location_text(&prefill, prefill.len());
        assert_eq!(parsed.text, "/srv/data/");
        assert_eq!(parsed.cursor, parsed.text.len());
        let raw = location_text("ls", 1);
        assert_eq!((raw.text, raw.cursor), ("ls", 1));
        assert_eq!(location_text("cd /x", 1).cursor, 0);
    }

    #[test]
    fn location_entry_runs_cd_and_reports_errors_through_the_cli() {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        let _ = update(&mut state, AppEvent::Action(Action::FocusCliCommand));
        let _ = update(
            &mut state,
            AppEvent::Paste(location_prefill(Path::new("/no/such/dir"))),
        );
        assert!(location_editing(&state, true));
        let effects = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Enter, KeyModifiers::NONE)),
        );
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::RunCommand(r) if r.line == "cd /no/such/dir/"))
        );
        assert!(!location_editing(&state, true));
    }

    #[test]
    fn folder_menu_disables_v15_items_and_reload_for_other_folders() {
        let current = folder_menu(true);
        let enabled: Vec<FolderAction> = current.iter().filter(|i| i.enabled).map(|i| i.action).collect();
        assert_eq!(
            enabled,
            [
                FolderAction::NewFolder,
                FolderAction::OpenInConsole,
                FolderAction::Reload,
                FolderAction::AddBookmark,
                FolderAction::CopyLocation,
                FolderAction::Paste,
                FolderAction::Properties
            ]
        );
        assert!(current.iter().filter(|i| !i.enabled).all(|i| i.hint == "v1.5"));
        let other = folder_menu(false);
        assert!(
            !other
                .iter()
                .any(|i| i.action == FolderAction::Reload && i.enabled)
        );
        assert!(!other.iter().any(|i| i.action == FolderAction::Paste && i.enabled));
        assert!(!current.iter().any(|i| i.label.contains("Open With")));
    }

    #[test]
    fn app_menu_enables_shortcuts_only_with_the_dialog() {
        let find = |items: Vec<AppMenuItem>, action| {
            items
                .into_iter()
                .find(|i| i.action == action)
                .is_some_and(|i| i.enabled)
        };
        assert!(!find(app_menu(false), AppMenuAction::Shortcuts));
        assert!(find(app_menu(true), AppMenuAction::Shortcuts));
        assert!(!find(app_menu(true), AppMenuAction::Undo));
        assert!(find(app_menu(true), AppMenuAction::Preferences));
        assert!(find(app_menu(true), AppMenuAction::Quit));
    }

    #[test]
    fn search_entry_shows_while_filtering_or_while_a_filter_is_applied() {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        assert!(!search_visible(&state));
        let _ = update(&mut state, AppEvent::Action(Action::FocusCliFilter));
        assert!(search_visible(&state));
        assert!(cli_bar_hidden(&state, false));
        let _ = update(&mut state, AppEvent::Paste("abc".to_owned()));
        assert_eq!(
            search_view(&state),
            SearchView {
                text: "abc".to_owned(),
                cursor: Some(3)
            }
        );
        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Enter, KeyModifiers::NONE)),
        );
        assert!(search_visible(&state));
        assert_eq!(
            search_view(&state),
            SearchView {
                text: "abc".to_owned(),
                cursor: None
            }
        );
        assert!(!cli_bar_hidden(&state, false));
        let _ = update(&mut state, AppEvent::Action(Action::FocusCliFilter));
        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Esc, KeyModifiers::NONE)),
        );
        assert!(!search_visible(&state));
    }

    #[test]
    fn tab_bar_hides_with_only_the_explorer_unless_always() {
        assert!(!tab_bar_visible(TabBarMode::Auto, 1));
        assert!(tab_bar_visible(TabBarMode::Auto, 2));
        assert!(tab_bar_visible(TabBarMode::Always, 1));
    }

    #[test]
    fn sidebar_auto_hides_when_narrow_and_a_toggle_lasts_until_the_width_class_changes() {
        let mut sidebar = Sidebar::default();
        assert!(sidebar.visible(1000.0));
        sidebar.toggle(1000.0);
        assert!(!sidebar.visible(1000.0));
        assert!(!sidebar.visible(900.0));
        assert!(!sidebar.visible(600.0));
        sidebar.toggle(600.0);
        assert!(sidebar.visible(600.0));
        assert!(sidebar.visible(1000.0));
        assert!(!sidebar.visible(500.0));
    }

    #[test]
    fn resize_edges_and_corners() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 80.0));
        assert_eq!(
            resize_direction(pos2(2.0, 40.0), rect, 4.0),
            Some(ResizeDirection::West)
        );
        assert_eq!(
            resize_direction(pos2(99.0, 79.0), rect, 4.0),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(
            resize_direction(pos2(50.0, 1.0), rect, 4.0),
            Some(ResizeDirection::North)
        );
        assert_eq!(
            resize_direction(pos2(1.0, 1.0), rect, 4.0),
            Some(ResizeDirection::NorthWest)
        );
        assert_eq!(resize_direction(pos2(50.0, 40.0), rect, 4.0), None);
        assert_eq!(resize_direction(pos2(500.0, 40.0), rect, 4.0), None);
    }

    #[test]
    fn first_edit_replaces_the_prefilled_location() {
        let mut state = AppState::new(PathBuf::from("/srv/data"));
        let _ = update(&mut state, AppEvent::Action(Action::FocusCliCommand));
        let _ = update(
            &mut state,
            AppEvent::Paste(location_prefill(Path::new("/srv/data"))),
        );
        let typed = AppEvent::Key(KeyInput::new(KeyCode::Char('/'), KeyModifiers::NONE));
        assert_eq!(fresh_edit(&typed), FreshEdit::Replace);
        for event in replace_location(typed) {
            let _ = update(&mut state, event);
        }
        assert_eq!(state.cli.buffer, "cd /");
        assert_eq!(location_text(&state.cli.buffer, state.cli.cursor).text, "/");
    }

    #[test]
    fn movement_keeps_the_prefilled_location() {
        let left = AppEvent::Key(KeyInput::new(KeyCode::Left, KeyModifiers::NONE));
        let ctrl_a = AppEvent::Key(KeyInput::new(KeyCode::Char('a'), KeyModifiers::CONTROL));
        let backspace = AppEvent::Key(KeyInput::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(fresh_edit(&left), FreshEdit::Keep);
        assert_eq!(fresh_edit(&ctrl_a), FreshEdit::Keep);
        assert_eq!(fresh_edit(&backspace), FreshEdit::Replace);
        assert_eq!(fresh_edit(&AppEvent::Tick), FreshEdit::Ignore);
    }
}
