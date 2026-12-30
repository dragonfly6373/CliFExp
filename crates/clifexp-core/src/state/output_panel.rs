use clifexp_engine::exec::OutputLink;

use crate::event::Effect;
use crate::state::command_flow;
use crate::state::keymap::Action;
use crate::state::output_links::{self, Owned, keep_visible};
use crate::state::types::{
    AppState, ExplorerState, OUTPUT_PANEL_MAX_ROWS, OUTPUT_PANEL_MIN_ROWS, OutputTabState, TabKind,
};
use crate::state::ui_commands;

pub(super) const NO_OUTPUT: &str = "no command output yet";
pub(super) const STILL_RUNNING: &str = "a command is running; Ctrl+C stops it";
pub(super) const PANEL_LINE_LIMIT: usize = 10_000;
pub(super) const NO_URL: &str = "no web address on this line";
const RESIZE_STEP: usize = 2;

pub(super) fn has_focus(state: &AppState) -> bool {
    state.output_panel.focused && state.output_panel.shown().is_some()
}

pub(super) fn show(state: &mut AppState, command: String, body: Vec<String>, links: Vec<OutputLink>) {
    show_with_mode(state, command, body, links, false);
}

pub(super) fn show_search_results(
    state: &mut AppState,
    command: String,
    body: Vec<String>,
    links: Vec<OutputLink>,
    loading: bool,
) {
    show_with_mode(state, command, body, links, true);
    if let Some(out) = state.output_panel.result.as_mut() {
        out.loading = loading;
    }
}

pub(super) fn update_search_results(
    state: &mut AppState,
    command: String,
    body: Vec<String>,
    links: Vec<OutputLink>,
    loading: bool,
) {
    let same_search = state
        .output_panel
        .result
        .as_ref()
        .is_some_and(|out| out.reveal_on_open && out.command == command);
    if same_search && let Some(existing) = state.output_panel.result.as_mut() {
        let mut next = OutputTabState::new(command, body);
        let max_line = next.lines.len().saturating_sub(1);
        next.links = links;
        next.reveal_on_open = true;
        next.loading = loading;
        next.cursor = existing.cursor.min(max_line);
        next.scroll = existing.scroll.min(max_line);
        *existing = next;
        state.dirty = true;
        return;
    }
    show_search_results(state, command, body, links, loading);
}

fn show_with_mode(
    state: &mut AppState,
    command: String,
    body: Vec<String>,
    links: Vec<OutputLink>,
    reveal_on_open: bool,
) {
    let mut out = OutputTabState::new(command, body);
    out.links = links;
    out.reveal_on_open = reveal_on_open;
    let panel = &mut state.output_panel;
    panel.result = Some(out);
    panel.anchor = None;
    panel.focused = true;
    let opened = !std::mem::replace(&mut panel.open, true);
    state.dirty = true;
    if opened {
        layout_changed(state);
    }
}

pub(super) fn open_in_tab(
    state: &mut AppState,
    command: String,
    body: Vec<String>,
    links: &[OutputLink],
    cursor: Option<usize>,
) {
    let mut lines = Vec::with_capacity(body.len() + 1);
    lines.push(format!("$ {command}"));
    lines.extend(body);
    let rows = state.doc_rows();
    let _ = state.tabs.open_or_replace_output(command, lines);
    if let TabKind::Output(out) = &mut state.tabs.active_tab_mut().kind {
        out.links = links
            .iter()
            .map(|link| OutputLink {
                line: link.line + 1,
                ..link.clone()
            })
            .collect();
        let first = out
            .links
            .first()
            .map(|link| link.line)
            .or_else(|| out.urls.first().map(|url| url.line))
            .unwrap_or(0);
        out.cursor = cursor.map_or(first, |line| line + 1);
        out.scroll = keep_visible(0, out.cursor, rows);
    }
    state.dirty = true;
}

pub(super) fn action(state: &mut AppState, action: Action) -> Option<Vec<Effect>> {
    let effects = match action {
        Action::TogglePanel => toggle(state),
        Action::ClosePanel => close(state),
        Action::CopyLine => copy(state, false),
        Action::CopyOutput => copy(state, true),
        Action::SelectLines => select(state),
        Action::OutputToTab => to_tab(state),
        Action::RerunCommand => rerun(state),
        Action::PanelGrow | Action::PanelShrink => {
            let max = max_rows(state);
            let current = state.output_panel.height.min(max);
            let rows = if action == Action::PanelGrow {
                current.saturating_add(RESIZE_STEP)
            } else {
                current.saturating_sub(RESIZE_STEP)
            };
            set_height(state, rows)
        }
        _ if has_focus(state) => return focused_action(state, action),
        _ => return None,
    };
    Some(effects)
}

fn focused_action(state: &mut AppState, action: Action) -> Option<Vec<Effect>> {
    let rows = state.panel_content_rows();
    let half = (rows / 2).max(1);
    let out = state.output_panel.result.as_ref()?;
    let cursor = out.cursor;
    let last = out.total_lines().saturating_sub(1);
    let target = match action {
        Action::ScrollDown => cursor.saturating_add(1),
        Action::ScrollUp => cursor.saturating_sub(1),
        Action::HalfPageDown => cursor.saturating_add(half),
        Action::HalfPageUp => cursor.saturating_sub(half),
        Action::PageDown => cursor.saturating_add(rows),
        Action::PageUp => cursor.saturating_sub(rows),
        Action::ScrollTop => 0,
        Action::ScrollBottom => last,
        Action::OpenLink => return Some(open_cursor(state)),
        Action::OpenInBrowser => return Some(browse_cursor(state)),
        Action::SearchNext | Action::SearchPrev => {
            super::doc_hosts::step_active_tab_search(state, action == Action::SearchNext);
            return Some(Vec::new());
        }
        _ => return None,
    };
    if move_cursor(state, target) {
        state.dirty = true;
    }
    Some(Vec::new())
}

pub(super) fn move_cursor(state: &mut AppState, line: usize) -> bool {
    let rows = state.panel_content_rows();
    let Some(out) = state.output_panel.result.as_mut() else {
        return false;
    };
    let line = line.min(out.total_lines().saturating_sub(1));
    let before = (out.cursor, out.scroll);
    out.cursor = line;
    out.scroll = keep_visible(out.scroll, line, rows);
    before != (out.cursor, out.scroll)
}

pub(super) fn click(state: &mut AppState, line: usize, open: bool) -> Vec<Effect> {
    if state.output_panel.shown().is_none() {
        return Vec::new();
    }
    state.output_panel.focused = true;
    let _ = move_cursor(state, line);
    state.dirty = true;
    if open { open_cursor(state) } else { Vec::new() }
}

pub(super) fn set_focus(state: &mut AppState, focused: bool) -> Vec<Effect> {
    let focused = focused && state.output_panel.shown().is_some();
    if state.output_panel.focused != focused {
        state.output_panel.focused = focused;
        state.dirty = true;
    }
    Vec::new()
}

pub(super) fn set_height(state: &mut AppState, rows: usize) -> Vec<Effect> {
    let rows = rows.clamp(OUTPUT_PANEL_MIN_ROWS, max_rows(state));
    if rows != state.output_panel.height {
        state.output_panel.height = rows;
        layout_changed(state);
        state.dirty = true;
    }
    Vec::new()
}

fn max_rows(state: &AppState) -> usize {
    if state.windows_supported {
        OUTPUT_PANEL_MAX_ROWS
    } else {
        usize::from(state.panel_max_rows()).max(OUTPUT_PANEL_MIN_ROWS)
    }
}

fn layout_changed(state: &mut AppState) {
    let rows = ExplorerState::visible_rows(state.view_size());
    state.explorer.ensure_cursor_visible(rows);
    if let Some(cursor) = state.output_panel.result.as_ref().map(|out| out.cursor) {
        let _ = move_cursor(state, cursor);
    }
}

fn no_output(state: &mut AppState) -> Vec<Effect> {
    state.set_info(NO_OUTPUT);
    state.dirty = true;
    Vec::new()
}

fn toggle(state: &mut AppState) -> Vec<Effect> {
    if state.output_panel.result.is_none() {
        return no_output(state);
    }
    let panel = &mut state.output_panel;
    if panel.open && panel.focused {
        panel.focused = false;
    } else {
        panel.focused = true;
        if !std::mem::replace(&mut panel.open, true) {
            layout_changed(state);
        }
    }
    state.dirty = true;
    Vec::new()
}

fn close(state: &mut AppState) -> Vec<Effect> {
    let panel = &mut state.output_panel;
    if !panel.open {
        return Vec::new();
    }
    state.dirty = true;
    if panel.anchor.take().is_some() {
        return Vec::new();
    }
    if panel.result.as_mut().is_some_and(|out| out.search.clear()) {
        return Vec::new();
    }
    panel.open = false;
    panel.focused = false;
    layout_changed(state);
    Vec::new()
}

pub(super) fn close_now(state: &mut AppState) -> Vec<Effect> {
    let panel = &mut state.output_panel;
    if !panel.open {
        return Vec::new();
    }
    panel.open = false;
    panel.focused = false;
    panel.anchor = None;
    if let Some(out) = panel.result.as_mut() {
        let _ = out.search.clear();
    }
    layout_changed(state);
    state.dirty = true;
    Vec::new()
}

fn copy(state: &mut AppState, all: bool) -> Vec<Effect> {
    let Some(out) = state.output_panel.result.as_ref() else {
        return no_output(state);
    };
    let last = out.lines.len().saturating_sub(1);
    let (first, end) = if all {
        (0, last)
    } else {
        state.output_panel.selection().unwrap_or((out.cursor, out.cursor))
    };
    let Some(lines) = out.lines.get(first..=end.min(last)) else {
        state.set_info("nothing to copy");
        state.dirty = true;
        return Vec::new();
    };
    let count = lines.len();
    state.clipboard = Some(lines.join("\n"));
    state.output_panel.anchor = None;
    state.set_info(if count == 1 {
        "copied 1 line".to_owned()
    } else {
        format!("copied {count} lines")
    });
    state.dirty = true;
    Vec::new()
}

fn select(state: &mut AppState) -> Vec<Effect> {
    let Some(cursor) = state.output_panel.result.as_ref().map(|out| out.cursor) else {
        return no_output(state);
    };
    let panel = &mut state.output_panel;
    panel.anchor = if panel.anchor.is_some() {
        None
    } else {
        Some(cursor)
    };
    state.dirty = true;
    Vec::new()
}

fn to_tab(state: &mut AppState) -> Vec<Effect> {
    let Some(out) = state.output_panel.result.take() else {
        return no_output(state);
    };
    let was_open = state.output_panel.open;
    state.output_panel.open = false;
    state.output_panel.focused = false;
    state.output_panel.anchor = None;
    open_in_tab(state, out.command, out.lines, &out.links, Some(out.cursor));
    if was_open {
        layout_changed(state);
    }
    Vec::new()
}

fn rerun(state: &mut AppState) -> Vec<Effect> {
    let Some(command) = state.output_panel.result.as_ref().map(|out| out.command.clone()) else {
        return no_output(state);
    };
    if !state.commands.running.is_empty() {
        state.set_warn(STILL_RUNNING);
        state.dirty = true;
        return Vec::new();
    }
    ui_commands::dispatch(state, command.trim())
        .unwrap_or_else(|| command_flow::start_command(state, command))
}

fn browse_cursor(state: &mut AppState) -> Vec<Effect> {
    let url = state
        .output_panel
        .result
        .as_ref()
        .and_then(|out| out.url_at(out.cursor))
        .map(ToOwned::to_owned);
    match url {
        Some(url) => output_links::open_target(state, Some(Owned::Url(url))),
        None => {
            state.set_info(NO_URL);
            state.dirty = true;
            Vec::new()
        }
    }
}

fn open_cursor(state: &mut AppState) -> Vec<Effect> {
    let Some(out) = state.output_panel.result.as_ref() else {
        return Vec::new();
    };
    let reveal_on_open = out.reveal_on_open;
    let Some(target) = out.target_at(out.cursor).map(Owned::from) else {
        return output_links::open_target(state, None);
    };
    if let Owned::Link(ref link) = target {
        state.output_panel.focused = false;
        if reveal_on_open {
            let path = link.path.clone();
            return crate::state::update::reveal_path(state, &path);
        }
    }
    output_links::open_target(state, Some(target))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use clifexp_engine::exec::CommandOutcome;

    use super::*;
    use crate::event::{AppEvent, OpenMode};
    use crate::input::{KeyCode, KeyInput, KeyModifiers};
    use crate::state::keymap::KeyContext;
    use crate::state::types::{CliMode, EXPLORER_CHROME_ROWS, Focus, MessageLevel, OutputUrl};
    use crate::state::update::active_key_context;
    use crate::state::{first_url, update};

    fn key(code: KeyCode) -> AppEvent {
        AppEvent::Key(KeyInput::new(code, KeyModifiers::NONE))
    }

    fn ch(c: char) -> AppEvent {
        key(KeyCode::Char(c))
    }

    fn typed(state: &mut AppState, text: &str) -> Vec<Effect> {
        let mut effects = Vec::new();
        for c in text.chars() {
            effects = update(state, ch(c));
        }
        effects
    }

    fn command(state: &mut AppState, line: &str) -> Vec<Effect> {
        let _ = update(state, ch(':'));
        let _ = typed(state, line);
        update(state, key(KeyCode::Enter))
    }

    fn info(state: &AppState) -> Option<&str> {
        state.status.message.as_ref().map(|message| message.text.as_str())
    }

    fn grep_result() -> (Vec<String>, Vec<OutputLink>) {
        let lines = vec![
            "src/a.rs:3:fn a()".to_owned(),
            "docs: see https://example.com/guide.".to_owned(),
            "src".to_owned(),
            "plain text".to_owned(),
        ];
        let links = vec![
            OutputLink {
                line: 0,
                path: PathBuf::from("/w/src/a.rs"),
                line_number: Some(3),
            },
            OutputLink {
                line: 2,
                path: PathBuf::from("/w/src"),
                line_number: None,
            },
        ];
        (lines, links)
    }

    fn with_result() -> AppState {
        let mut state = AppState::new(PathBuf::from("/w"));
        state.viewport_size = (100, 30);
        let (lines, links) = grep_result();
        show(&mut state, "grep -rn fn".to_owned(), lines, links);
        state
    }

    fn cursor(state: &AppState) -> usize {
        state
            .output_panel
            .result
            .as_ref()
            .map_or(usize::MAX, |out| out.cursor)
    }

    #[test]
    fn a_result_opens_the_panel_with_focus_and_keeps_the_explorer() {
        let state = with_result();
        assert!(state.output_panel.open);
        assert!(state.output_panel.focused);
        assert!(state.tabs.is_explorer_active());
        assert_eq!(active_key_context(&state), KeyContext::OutputPanel);
        let out = state.output_panel.shown().unwrap();
        assert_eq!(
            out.urls,
            vec![OutputUrl {
                line: 1,
                url: "https://example.com/guide".to_owned()
            }]
        );
        assert_eq!(cursor(&state), 0);
    }

    #[test]
    fn keys_move_the_panel_cursor_and_esc_gives_them_back_to_the_explorer() {
        let mut state = with_result();
        let explorer_cursor = state.explorer.cursor;
        let _ = update(&mut state, ch('j'));
        let _ = update(&mut state, key(KeyCode::Down));
        assert_eq!(cursor(&state), 2);
        let _ = update(&mut state, ch('G'));
        assert_eq!(cursor(&state), 3);
        let _ = typed(&mut state, "gg");
        assert_eq!(cursor(&state), 0);
        assert_eq!(state.explorer.cursor, explorer_cursor);

        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(!state.output_panel.open);
        assert_eq!(active_key_context(&state), KeyContext::Explorer);
        assert!(state.output_panel.result.is_some());
        let _ = typed(&mut state, "go");
        assert!(state.output_panel.open && state.output_panel.focused);
        let _ = typed(&mut state, "go");
        assert!(state.output_panel.open && !state.output_panel.focused);
        assert_eq!(active_key_context(&state), KeyContext::Explorer);
    }

    #[test]
    fn enter_opens_a_file_at_its_line_a_folder_or_a_web_address() {
        let mut state = with_result();
        let effects = update(&mut state, key(KeyCode::Enter));
        let [Effect::ResolveOpen { path, mode, .. }] = effects.as_slice() else {
            panic!("expected ResolveOpen, got {effects:?}");
        };
        assert_eq!(path.path, PathBuf::from("/w/src/a.rs"));
        assert_eq!(*mode, OpenMode::Link(Some(2)));
        assert!(!state.output_panel.focused);
        assert!(state.output_panel.open);

        let _ = update(&mut state, AppEvent::OutputPanelClicked { line: 1, open: true });
        assert!(state.output_panel.focused);
        assert_eq!(cursor(&state), 1);
        assert_eq!(
            update(&mut state, key(KeyCode::Enter)),
            vec![Effect::OpenUrl("https://example.com/guide".to_owned())]
        );
        assert_eq!(info(&state), Some("opening https://example.com/guide"));

        let effects = update(&mut state, AppEvent::OutputPanelClicked { line: 2, open: true });
        assert!(matches!(
            effects.as_slice(),
            [Effect::ResolveOpen {
                mode: OpenMode::Link(None),
                ..
            }]
        ));
        let _ = update(&mut state, AppEvent::OutputPanelClicked { line: 3, open: true });
        assert_eq!(info(&state), Some(output_links::NO_LINK));
    }

    #[test]
    fn o_opens_the_web_address_even_on_a_line_with_a_file_link() {
        let mut state = AppState::new(PathBuf::from("/w"));
        let lines = vec![
            "notes.txt:1:see https://example.com/a".to_owned(),
            "plain".to_owned(),
        ];
        let links = vec![OutputLink {
            line: 0,
            path: PathBuf::from("/w/notes.txt"),
            line_number: Some(1),
        }];
        show(&mut state, "grep -n see notes.txt".to_owned(), lines, links);
        assert!(matches!(
            update(&mut state, key(KeyCode::Enter)).as_slice(),
            [Effect::ResolveOpen { .. }]
        ));
        let _ = typed(&mut state, "go");
        assert_eq!(
            update(&mut state, ch('o')),
            vec![Effect::OpenUrl("https://example.com/a".to_owned())]
        );
        assert!(state.output_panel.focused);
        let _ = update(&mut state, ch('j'));
        assert!(update(&mut state, ch('o')).is_empty());
        assert_eq!(info(&state), Some(NO_URL));
        let _ = update(&mut state, ch('k'));
        assert_eq!(
            command(&mut state, "output browse"),
            vec![Effect::OpenUrl("https://example.com/a".to_owned())]
        );
    }

    #[test]
    fn copy_takes_the_cursor_line_the_selection_or_everything() {
        let mut state = with_result();
        let _ = update(&mut state, ch('j'));
        let _ = update(&mut state, ch('y'));
        assert_eq!(
            state.clipboard.take().as_deref(),
            Some("docs: see https://example.com/guide.")
        );
        assert_eq!(info(&state), Some("copied 1 line"));

        let _ = update(&mut state, ch('v'));
        let _ = update(&mut state, ch('j'));
        let _ = update(&mut state, ch('j'));
        assert_eq!(state.output_panel.selection(), Some((1, 3)));
        let _ = update(&mut state, ch('y'));
        assert_eq!(
            state.clipboard.take().as_deref(),
            Some("docs: see https://example.com/guide.\nsrc\nplain text")
        );
        assert_eq!(info(&state), Some("copied 3 lines"));
        assert_eq!(state.output_panel.selection(), None);

        let _ = update(&mut state, ch('Y'));
        assert_eq!(state.clipboard.take().map(|text| text.lines().count()), Some(4));
        let _ = command(&mut state, "output copy all");
        assert_eq!(state.clipboard.take().map(|text| text.lines().count()), Some(4));
    }

    #[test]
    fn esc_clears_the_selection_then_the_search_then_closes() {
        let mut state = with_result();
        let _ = update(&mut state, ch('v'));
        let _ = update(&mut state, ch('/'));
        assert_eq!(state.focus, Focus::Cli(CliMode::Filter));
        let _ = typed(&mut state, "src");
        let _ = update(&mut state, key(KeyCode::Enter));
        let out = state.output_panel.shown().unwrap();
        assert_eq!(out.search.query, "src");
        assert_eq!(out.search.matches.len(), 2);
        assert_eq!(cursor(&state), 0);
        let _ = update(&mut state, ch('n'));
        assert_eq!(cursor(&state), 2);
        assert_eq!(active_key_context(&state), KeyContext::OutputPanel);

        let _ = update(&mut state, key(KeyCode::Esc));
        assert_eq!(state.output_panel.selection(), None);
        assert!(state.output_panel.shown().unwrap().search.is_active());
        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(!state.output_panel.shown().unwrap().search.is_active());
        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(!state.output_panel.open);
    }

    #[test]
    fn open_in_tab_moves_the_result_into_the_output_tab() {
        let mut state = with_result();
        let _ = update(&mut state, ch('j'));
        let _ = update(&mut state, ch('t'));
        assert!(state.output_panel.result.is_none());
        assert!(!state.output_panel.open);
        let TabKind::Output(out) = &state.tabs.active_tab().kind else {
            panic!("expected the Output tab");
        };
        assert_eq!(out.lines[0], "$ grep -rn fn");
        assert_eq!(out.lines.len(), 5);
        assert_eq!(out.cursor, 2);
        assert_eq!(out.links[0].line, 1);
        assert_eq!(out.urls[0].line, 2);
        let _ = command(&mut state, "output tab");
        assert_eq!(info(&state), Some(NO_OUTPUT));
    }

    #[test]
    fn rerun_starts_the_command_again_and_a_running_one_can_be_stopped() {
        let mut state = with_result();
        let effects = update(&mut state, ch('r'));
        let [Effect::RunCommand(request)] = effects.as_slice() else {
            panic!("expected RunCommand, got {effects:?}");
        };
        assert_eq!(request.line, "grep -rn fn");
        let req = request.req;
        assert_eq!(state.commands.running.len(), 1);
        assert!(update(&mut state, ch('r')).is_empty());
        assert_eq!(info(&state), Some(STILL_RUNNING));
        let stop = AppEvent::Key(KeyInput::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert_eq!(update(&mut state, stop), vec![Effect::CancelCommands]);
        let mut cancelled =
            CommandOutcome::error("grep -rn fn", 130, vec!["grep: cancelled".to_owned()], None);
        cancelled.stdout = Vec::new();
        let _ = update(
            &mut state,
            AppEvent::CommandDone {
                req,
                line: "grep -rn fn".to_owned(),
                outcome: cancelled,
            },
        );
        assert!(state.commands.running.is_empty());
        assert_eq!(
            state.status.message.as_ref().map(|m| m.level),
            Some(MessageLevel::Error)
        );
        assert_eq!(state.output_panel.shown().unwrap().lines.len(), 4);
    }

    #[test]
    fn resizing_is_clamped_kept_for_the_session_and_shrinks_the_terminal_view() {
        let mut state = with_result();
        let full = (30 - EXPLORER_CHROME_ROWS) as usize;
        let rows = |state: &AppState| ExplorerState::visible_rows(state.view_size());
        assert_eq!(state.panel_rows(), 11);
        assert_eq!(rows(&state), full - 11);
        let _ = update(&mut state, ch('+'));
        assert_eq!(state.output_panel.height, 12);
        assert_eq!(rows(&state), full - 13);
        for _ in 0..20 {
            let _ = update(&mut state, ch('+'));
        }
        assert_eq!(state.output_panel.height, usize::from(state.panel_max_rows()));
        assert_eq!(rows(&state), 3);
        for _ in 0..40 {
            let _ = update(&mut state, ch('-'));
        }
        assert_eq!(state.output_panel.height, OUTPUT_PANEL_MIN_ROWS);
        let _ = command(&mut state, "output grow");
        assert_eq!(state.output_panel.height, 5);
        let _ = update(&mut state, key(KeyCode::Esc));
        assert_eq!(state.panel_rows(), 0);
        assert_eq!(rows(&state), full);
        let _ = command(&mut state, "output");
        assert_eq!(state.output_panel.height, 5);
        assert_eq!(state.panel_rows(), 6);

        state.windows_supported = true;
        assert_eq!(state.panel_rows(), 0);
        let _ = update(&mut state, AppEvent::OutputPanelResized(40));
        assert_eq!(state.output_panel.height, 40);
        assert_eq!(state.panel_content_rows(), 40);
        let _ = update(&mut state, AppEvent::OutputPanelResized(1));
        assert_eq!(state.output_panel.height, OUTPUT_PANEL_MIN_ROWS);
    }

    #[test]
    fn the_close_button_closes_at_once() {
        let mut state = with_result();
        let _ = update(&mut state, ch('v'));
        let _ = update(&mut state, AppEvent::OutputPanelClose);
        assert!(!state.output_panel.open && !state.output_panel.focused);
        assert_eq!(state.output_panel.selection(), None);
        assert!(update(&mut state, AppEvent::OutputPanelClose).is_empty());
    }

    #[test]
    fn focus_follows_clicks_and_needs_a_shown_result() {
        let mut state = with_result();
        let _ = update(&mut state, AppEvent::OutputPanelFocus(false));
        assert_eq!(active_key_context(&state), KeyContext::Explorer);
        let _ = update(&mut state, AppEvent::OutputPanelFocus(true));
        assert_eq!(active_key_context(&state), KeyContext::OutputPanel);
        let _ = update(&mut state, ch('q'));
        let _ = update(&mut state, AppEvent::OutputPanelFocus(true));
        assert!(!state.output_panel.focused);
        assert!(update(&mut state, AppEvent::OutputPanelClicked { line: 0, open: false }).is_empty());
        assert!(!state.output_panel.open);
    }

    #[test]
    fn output_command_reports_a_missing_result_and_bad_arguments() {
        let mut state = AppState::new(PathBuf::from("/w"));
        let _ = command(&mut state, "output");
        assert_eq!(info(&state), Some(NO_OUTPUT));
        let _ = typed(&mut state, "go");
        assert_eq!(info(&state), Some(NO_OUTPUT));
        let _ = command(&mut state, "output frob");
        assert_eq!(info(&state), Some(ui_commands::OUTPUT_USAGE));
    }

    #[test]
    fn a_failed_browser_launch_is_reported() {
        let mut state = with_result();
        let _ = update(
            &mut state,
            AppEvent::UrlOpened {
                url: "https://example.com".to_owned(),
                result: Err("no browser".to_owned()),
            },
        );
        assert_eq!(info(&state), Some("cannot open https://example.com: no browser"));
    }

    #[test]
    fn urls_end_before_spaces_quotes_and_trailing_punctuation() {
        assert_eq!(first_url("see https://a.io/x?y=1."), Some("https://a.io/x?y=1"));
        assert_eq!(first_url("<http://a.io/b>"), Some("http://a.io/b"));
        assert_eq!(first_url("(https://a.io/c), next"), Some("https://a.io/c"));
        assert_eq!(first_url("x=\"https://a.io\" y"), Some("https://a.io"));
        assert_eq!(first_url("https:// nothing"), None);
        assert_eq!(first_url("ftp://a.io"), None);
        assert_eq!(first_url("no address"), None);
    }
}
