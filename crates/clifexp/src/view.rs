use std::path::{Component, Path, PathBuf};

use clifexp_core::state::{AppState, CliMode, Focus, MessageLevel, Overlay, TabKind};
use clifexp_platform::config::SortBy;
use clifexp_platform::git::GitRepoStatus;
use clifexp_platform::listing::is_dir_like;
use clifexp_platform::meta::format_size;
use clifexp_platform::path::display_path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Viewer,
    Command,
    Preview,
    Output,
}

impl Mode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Viewer => "VIEWER",
            Self::Command => "COMMAND",
            Self::Preview => "PREVIEW",
            Self::Output => "OUTPUT",
        }
    }
}

pub fn mode(state: &AppState) -> Mode {
    if matches!(state.focus, Focus::Cli(_)) {
        Mode::Command
    } else if matches!(state.overlay, Overlay::Image(_)) {
        Mode::Viewer
    } else if state.output_panel.focused && state.output_panel.shown().is_some() {
        Mode::Output
    } else if !state.tabs.is_explorer_active() {
        Mode::Viewer
    } else {
        Mode::Normal
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: PathBuf,
    pub is_home: bool,
}

pub fn breadcrumbs(cwd: &Path, home: Option<&Path>) -> Vec<Crumb> {
    if let Some(home) = home.filter(|h| !h.as_os_str().is_empty())
        && let Ok(rest) = cwd.strip_prefix(home)
    {
        let mut crumbs = vec![Crumb {
            label: "Home".to_owned(),
            path: home.to_path_buf(),
            is_home: true,
        }];
        push_components(&mut crumbs, home.to_path_buf(), rest);
        return crumbs;
    }
    let mut crumbs = Vec::new();
    let mut root = PathBuf::new();
    let mut root_label = String::new();
    let mut rest = PathBuf::new();
    for component in cwd.components() {
        match component {
            Component::Prefix(prefix) => {
                root.push(prefix.as_os_str());
                root_label = prefix.as_os_str().to_string_lossy().into_owned();
            }
            Component::RootDir if rest.as_os_str().is_empty() => {
                root.push(component.as_os_str());
                if root_label.is_empty() {
                    root_label = component.as_os_str().to_string_lossy().into_owned();
                }
            }
            other => rest.push(other.as_os_str()),
        }
    }
    if !root.as_os_str().is_empty() {
        crumbs.push(Crumb {
            label: root_label,
            path: root.clone(),
            is_home: false,
        });
    }
    push_components(&mut crumbs, root, &rest);
    crumbs
}

fn push_components(crumbs: &mut Vec<Crumb>, mut base: PathBuf, rest: &Path) {
    for component in rest.components() {
        base.push(component.as_os_str());
        crumbs.push(Crumb {
            label: component.as_os_str().to_string_lossy().into_owned(),
            path: base.clone(),
            is_home: false,
        });
    }
}

pub fn home_or_empty(state: &AppState) -> &Path {
    state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""))
}

pub fn tilde_path(path: &Path, home: &Path) -> String {
    display_path(path, home, usize::MAX)
}

pub fn folder_title(cwd: &Path) -> String {
    cwd.file_name().map_or_else(
        || cwd.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabIcon {
    Folder,
    Document,
    Output,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLabel {
    pub icon: TabIcon,
    pub title: String,
    pub closable: bool,
    pub loading: bool,
    pub active: bool,
}

pub fn tab_labels(state: &AppState) -> Vec<TabLabel> {
    let home = home_or_empty(state);
    state
        .tabs
        .tabs
        .iter()
        .enumerate()
        .map(|(idx, tab)| {
            let (icon, title, loading) = match &tab.kind {
                TabKind::Explorer => (TabIcon::Folder, tilde_path(&state.explorer.cwd.path, home), false),
                TabKind::Document(doc) => (TabIcon::Document, tab.title.clone(), doc.view.loading),
                TabKind::Output(out) => (TabIcon::Output, tab.title.clone(), out.loading),
                TabKind::Settings(_) => (TabIcon::Settings, tab.title.clone(), false),
            };
            TabLabel {
                icon,
                title,
                closable: idx != 0,
                loading,
                active: idx == state.tabs.active,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusView {
    pub mode: Mode,
    pub message: Option<(MessageLevel, String)>,
    pub context: Vec<String>,
    pub hints: Vec<(&'static str, &'static str)>,
    pub right: Vec<String>,
}

const SPINNER: [&str; 4] = ["|", "/", "-", "\\"];

pub fn status_view(state: &AppState) -> StatusView {
    let tab_seg = format!("Tab {}/{}", state.tabs.active + 1, state.tabs.len());
    let message = state.status.message.as_ref().map(|m| (m.level, m.text.clone()));
    let (mut context, hints, mut right) = if let Overlay::Image(modal) = &state.overlay {
        let file = modal
            .current_path()
            .and_then(Path::file_name)
            .map_or_else(|| "image".to_owned(), |n| n.to_string_lossy().into_owned());
        let mut context = vec![format!("{file} ({}/{})", modal.index + 1, modal.gallery.len())];
        if let Some((w, h)) = modal.decoded_size {
            context.push(format!("{w}×{h}"));
        }
        (
            context,
            vec![("n/p", "next/prev"), ("Esc", "close")],
            vec![tab_seg],
        )
    } else if let Some(out) = state.output_panel.shown().filter(|_| state.output_panel.focused) {
        let mut context = vec![
            out.command.clone(),
            format!("Line {}/{}", out.cursor + 1, out.lines.len().max(1)),
        ];
        if let Some((first, last)) = state.output_panel.selection() {
            context.push(format!("{} selected", last - first + 1));
        }
        (
            context,
            vec![
                ("Enter", "open"),
                ("o", "browser"),
                ("y", "copy"),
                ("v", "select"),
                ("t", "tab"),
                ("Esc", "close"),
            ],
            vec![tab_seg],
        )
    } else {
        match &state.tabs.active_tab().kind {
            TabKind::Explorer => explorer_status(state, tab_seg),
            TabKind::Document(doc) => (
                vec![
                    state.tabs.active_tab().title.clone(),
                    doc_position(doc.view.position(state.doc_rows())),
                ],
                vec![("Ctrl+Tab", "next tab"), (":q", "close tab")],
                vec![tab_seg],
            ),
            TabKind::Output(out) => (
                vec![out.command.clone(), format!("{} lines", out.lines.len())],
                vec![("Ctrl+Tab", "next tab"), (":q", "close tab")],
                vec![tab_seg],
            ),
            TabKind::Settings(_) => (
                vec![state.tabs.active_tab().title.clone()],
                vec![("j/k", "choose"), ("h/l", "change"), (":q", "close tab")],
                vec![tab_seg],
            ),
        }
    };
    if state.status.active_jobs > 0 {
        let spinner = SPINNER[usize::from(state.status.spinner_tick) % SPINNER.len()];
        let noun = if state.status.active_jobs == 1 {
            "job"
        } else {
            "jobs"
        };
        context.push(format!("{spinner} {} {noun}", state.status.active_jobs));
    }
    if matches!(state.focus, Focus::Cli(CliMode::Filter)) {
        right.insert(0, "Esc clear · Enter keep".to_owned());
    }
    StatusView {
        mode: mode(state),
        message,
        context,
        hints,
        right,
    }
}

type StatusParts = (Vec<String>, Vec<(&'static str, &'static str)>, Vec<String>);

fn explorer_status(state: &AppState, tab_seg: String) -> StatusParts {
    let explorer = &state.explorer;
    let total = explorer.entries.len();
    let visible = explorer.visible_len();
    let mut context = vec![if explorer.is_filtered() {
        format!("{visible} of {total} items")
    } else {
        format!("{total} items")
    }];
    if !explorer.filter.is_empty() {
        context.push(format!("filter: {}", explorer.filter));
    }
    if let Some(entry) = explorer.selected_entry() {
        if let Some(size) = entry.size.filter(|_| !is_dir_like(entry.kind)) {
            context.push(format!("{} ({})", entry.name, size_label(size)));
        } else {
            context.push(entry.name.clone());
        }
    }
    if let Some(label) = explorer.git.as_ref().and_then(GitRepoStatus::branch_label) {
        context.push(label);
    }
    let arrow = if explorer.sort_reverse { "desc" } else { "asc" };
    let item = if visible == 0 {
        "Item 0/0".to_owned()
    } else {
        format!("Item {}/{visible}", explorer.cursor + 1)
    };
    let right = vec![
        format!("Sort: {} {arrow}", sort_label(explorer.sort)),
        format!("Hidden: {}", if explorer.show_hidden { "on" } else { "off" }),
        tab_seg,
        item,
    ];
    (
        context,
        vec![("Enter", "open"), ("/", "filter"), (":", "command")],
        right,
    )
}

pub fn size_label(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format_size(Some(bytes))
    }
}

const fn sort_label(sort: SortBy) -> &'static str {
    match sort {
        SortBy::Name => "Name",
        SortBy::Size => "Size",
        SortBy::Mtime => "Modified",
        SortBy::Ext => "Type",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliView {
    Idle,
    Error {
        before: String,
        marked: String,
        after: String,
    },
    Active {
        prompt: char,
        before: String,
        ghost: String,
        after: String,
    },
}

pub fn cli_view(state: &AppState) -> CliView {
    match state.focus {
        Focus::Viewport => state.cli.error_caret.as_ref().map_or(CliView::Idle, |caret| {
            let line = caret.line.as_str();
            let start = line.floor_char_boundary(caret.start);
            let end = line.floor_char_boundary(caret.end).max(start);
            CliView::Error {
                before: line[..start].to_owned(),
                marked: line[start..end].to_owned(),
                after: line[end..].to_owned(),
            }
        }),
        Focus::Cli(mode) => {
            let prompt = match mode {
                CliMode::Command => ':',
                CliMode::Filter => '/',
            };
            let cursor = state.cli.cursor.min(state.cli.buffer.len());
            let (before, after) = state.cli.buffer.split_at(cursor);
            let ghost = state
                .cli
                .completion
                .as_ref()
                .filter(|view| {
                    view.line == state.cli.buffer && view.end == cursor && mode == CliMode::Command
                })
                .map_or_default(|view| view.ghost.clone());
            CliView::Active {
                prompt,
                before: before.to_owned(),
                ghost,
                after: after.to_owned(),
            }
        }
    }
}

fn doc_position((line, total, pct): (usize, usize, usize)) -> String {
    if total == 0 {
        "Line 1".to_owned()
    } else {
        format!("Line {line} / {total} · {pct}%")
    }
}

#[cfg(test)]
mod tests {
    use clifexp_core::event::AppEvent;
    use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
    use clifexp_core::state::{self, ImageModalState, OutputPanelState, OutputTabState};
    use clifexp_platform::meta::{Entry, EntryKind};

    use super::*;

    fn state() -> AppState {
        AppState::new(PathBuf::from("/home/me/projects/app"))
    }

    fn file(name: &str, size: u64) -> Entry {
        Entry {
            name: name.to_owned(),
            path: PathBuf::from("/home/me/projects/app").join(name),
            kind: EntryKind::File,
            size: Some(size),
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: None,
        }
    }

    fn press(state: &mut AppState, code: KeyCode) {
        let _ = state::update(state, AppEvent::Key(KeyInput::new(code, KeyModifiers::NONE)));
    }

    #[cfg(unix)]
    #[test]
    fn breadcrumbs_under_home_start_with_home() {
        let crumbs = breadcrumbs(Path::new("/home/me/projects/app"), Some(Path::new("/home/me")));
        let labels: Vec<_> = crumbs.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Home", "projects", "app"]);
        assert!(crumbs[0].is_home);
        assert_eq!(crumbs[2].path, PathBuf::from("/home/me/projects/app"));
        assert_eq!(
            breadcrumbs(Path::new("/home/me"), Some(Path::new("/home/me"))).len(),
            1
        );
    }

    #[cfg(unix)]
    #[test]
    fn breadcrumbs_outside_home_start_at_root() {
        let crumbs = breadcrumbs(Path::new("/usr/share"), Some(Path::new("/home/me")));
        let parts: Vec<_> = crumbs
            .iter()
            .map(|c| (c.label.as_str(), c.path.clone()))
            .collect();
        assert_eq!(
            parts,
            [
                ("/", PathBuf::from("/")),
                ("usr", PathBuf::from("/usr")),
                ("share", PathBuf::from("/usr/share")),
            ]
        );
        assert_eq!(breadcrumbs(Path::new("/"), None).len(), 1);
        assert_eq!(breadcrumbs(Path::new("/opt"), Some(Path::new(""))).len(), 2);
    }

    #[cfg(windows)]
    #[test]
    fn breadcrumbs_windows_drive_root() {
        let crumbs = breadcrumbs(Path::new(r"C:\Windows\System32"), None);
        let labels: Vec<_> = crumbs.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["C:", "Windows", "System32"]);
        assert_eq!(crumbs[0].path, PathBuf::from(r"C:\"));
    }

    #[test]
    fn folder_title_uses_last_component() {
        assert_eq!(folder_title(Path::new("/home/me/app")), "app");
        assert_eq!(folder_title(Path::new("/")), "/");
    }

    #[test]
    fn mode_follows_focus_overlay_and_active_tab() {
        let mut s = state();
        assert_eq!(mode(&s), Mode::Normal);
        press(&mut s, KeyCode::Char(':'));
        assert_eq!(mode(&s), Mode::Command);
        press(&mut s, KeyCode::Esc);
        press(&mut s, KeyCode::Char('/'));
        assert_eq!(mode(&s), Mode::Command);
        press(&mut s, KeyCode::Esc);
        s.overlay = Overlay::Image(ImageModalState::new(vec![PathBuf::from("/a.png")], 0));
        assert_eq!(mode(&s), Mode::Viewer);
        s.overlay = Overlay::None;
        let _ = s.tabs.open_doc(PathBuf::from("/a.md"));
        assert_eq!(mode(&s), Mode::Viewer);
        assert_eq!(Mode::Preview.label(), "PREVIEW");
    }

    #[test]
    fn a_focused_output_panel_has_its_own_mode_and_hints() {
        let mut s = state();
        s.output_panel = OutputPanelState {
            result: Some(OutputTabState::new(
                "ls -1".to_owned(),
                vec!["a".into(), "b".into()],
            )),
            open: true,
            focused: true,
            ..OutputPanelState::default()
        };
        assert_eq!(mode(&s), Mode::Output);
        assert_eq!(Mode::Output.label(), "OUTPUT");
        let status = status_view(&s);
        assert_eq!(status.context, vec!["ls -1".to_owned(), "Line 1/2".to_owned()]);
        assert!(status.hints.contains(&("o", "browser")));
        s.output_panel.focused = false;
        assert_eq!(mode(&s), Mode::Normal);
        assert_ne!(status_view(&s).context[0], "ls -1");
    }

    #[test]
    fn tab_labels_pin_explorer_and_mark_active() {
        let mut s = state();
        s.config.home_dir = Some(PathBuf::from("/home/me"));
        let _ = s.tabs.open_doc(PathBuf::from("/x/README.md"));
        let _ = s.tabs.open_or_replace_output("ls", vec!["a".into()]);
        let labels = tab_labels(&s);
        assert_eq!(labels.len(), 3);
        assert_eq!(labels[0].icon, TabIcon::Folder);
        assert!(!labels[0].closable);
        assert!(labels[1].closable);
        assert_eq!(labels[2].icon, TabIcon::Output);
        assert!(labels[2].active);
        if cfg!(unix) {
            assert_eq!(labels[0].title, "~/projects/app");
        }
    }

    #[test]
    fn explorer_status_lists_counts_selection_sort_hidden_tab_and_item() {
        let mut s = state();
        s.explorer.entries = vec![file("a.txt", 1500), file("b.md", 10)];
        s.explorer.cursor = 1;
        let view = status_view(&s);
        assert_eq!(view.mode, Mode::Normal);
        assert_eq!(view.context, ["2 items", "b.md (10 B)"]);
        assert_eq!(
            view.right,
            ["Sort: Name asc", "Hidden: off", "Tab 1/1", "Item 2/2"]
        );
        assert!(view.message.is_none());

        press(&mut s, KeyCode::Char('/'));
        for ch in "a.t".chars() {
            press(&mut s, KeyCode::Char(ch));
        }
        let view = status_view(&s);
        assert_eq!(view.context[0], "1 of 2 items");
        assert_eq!(view.context[1], "filter: a.t");
        assert_eq!(view.right[0], "Esc clear · Enter keep");
    }

    #[test]
    fn status_message_and_jobs_are_reported() {
        let mut s = state();
        s.status.set_error("boom");
        s.status.active_jobs = 2;
        let view = status_view(&s);
        assert_eq!(view.message, Some((MessageLevel::Error, "boom".to_owned())));
        assert!(view.context.last().is_some_and(|c| c.ends_with("2 jobs")));
    }

    #[test]
    fn doc_and_output_tab_status() {
        let mut s = state();
        let _ = s
            .tabs
            .open_or_replace_output("grep x", vec!["1".into(), "2".into()]);
        let view = status_view(&s);
        assert_eq!(view.context, ["grep x", "2 lines"]);
        assert_eq!(view.right, ["Tab 2/2"]);
        assert_eq!(view.mode, Mode::Viewer);
    }

    #[test]
    fn cli_view_splits_buffer_at_cursor() {
        let mut s = state();
        assert_eq!(cli_view(&s), CliView::Idle);
        s.cli.error_caret = Some(state::CliErrorCaret {
            line: "echo a && b".to_owned(),
            start: 7,
            end: 9,
        });
        assert_eq!(
            cli_view(&s),
            CliView::Error {
                before: "echo a ".to_owned(),
                marked: "&&".to_owned(),
                after: " b".to_owned(),
            }
        );
        s.cli.error_caret = None;
        press(&mut s, KeyCode::Char(':'));
        for ch in "cd é".chars() {
            press(&mut s, KeyCode::Char(ch));
        }
        press(&mut s, KeyCode::Left);
        assert_eq!(
            cli_view(&s),
            CliView::Active {
                prompt: ':',
                before: "cd ".to_owned(),
                ghost: String::new(),
                after: "é".to_owned(),
            }
        );
    }
}
