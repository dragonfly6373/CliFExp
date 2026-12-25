use clifexp_engine::exec::OutputLink;
use clifexp_platform::vfs::VPath;

use crate::event::{Effect, OpenMode};
use crate::state::keymap::Action;
use crate::state::types::{AppState, ResultTarget, TabKind};

pub(super) const NO_LINK: &str = "no result on this line";

pub(super) fn cursor_action(state: &mut AppState, action: Action) -> Option<Vec<Effect>> {
    let rows = state.doc_rows().max(1);
    let TabKind::Output(out) = &mut state.tabs.active_tab_mut().kind else {
        return None;
    };
    if !out.has_targets() {
        return None;
    }
    let half = (rows / 2).max(1);
    let last = out.total_lines().saturating_sub(1);
    let cursor = out.cursor;
    let target = match action {
        Action::ScrollDown => cursor.saturating_add(1),
        Action::ScrollUp => cursor.saturating_sub(1),
        Action::HalfPageDown => cursor.saturating_add(half),
        Action::HalfPageUp => cursor.saturating_sub(half),
        Action::PageDown => cursor.saturating_add(rows),
        Action::PageUp => cursor.saturating_sub(rows),
        Action::ScrollTop => 0,
        Action::ScrollBottom => last,
        Action::OpenLink => return Some(open_link(state)),
        _ => return None,
    };
    if move_cursor(state, target.min(last)) {
        state.dirty = true;
    }
    Some(Vec::new())
}

pub(super) fn move_cursor(state: &mut AppState, line: usize) -> bool {
    let rows = state.doc_rows().max(1);
    let TabKind::Output(out) = &mut state.tabs.active_tab_mut().kind else {
        return false;
    };
    if !out.has_targets() {
        return false;
    }
    let line = line.min(out.total_lines().saturating_sub(1));
    let before = (out.cursor, out.scroll);
    out.cursor = line;
    out.scroll = keep_visible(out.scroll, line, rows);
    before != (out.cursor, out.scroll)
}

pub(super) const fn keep_visible(scroll: usize, line: usize, rows: usize) -> usize {
    if line < scroll {
        line
    } else if line >= scroll + rows {
        line + 1 - rows
    } else {
        scroll
    }
}

pub(super) fn click(state: &mut AppState, line: usize, open: bool) -> Vec<Effect> {
    if move_cursor(state, line) {
        state.dirty = true;
    }
    if open { open_link(state) } else { Vec::new() }
}

pub(super) fn open_link(state: &mut AppState) -> Vec<Effect> {
    let TabKind::Output(out) = &state.tabs.active_tab().kind else {
        return Vec::new();
    };
    if !out.has_targets() {
        return Vec::new();
    }
    let target = out.target_at(out.cursor).map(Owned::from);
    open_target(state, target)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Owned {
    Link(OutputLink),
    Url(String),
}

impl From<ResultTarget<'_>> for Owned {
    fn from(target: ResultTarget<'_>) -> Self {
        match target {
            ResultTarget::Link(link) => Self::Link(link.clone()),
            ResultTarget::Url(url) => Self::Url(url.to_owned()),
        }
    }
}

pub(super) fn open_target(state: &mut AppState, target: Option<Owned>) -> Vec<Effect> {
    match target {
        Some(Owned::Link(link)) => open_path(state, link),
        Some(Owned::Url(url)) => {
            state.set_info(format!("opening {url}"));
            state.dirty = true;
            vec![Effect::OpenUrl(url)]
        }
        None => {
            state.set_info(NO_LINK);
            state.dirty = true;
            Vec::new()
        }
    }
}

fn open_path(state: &mut AppState, link: OutputLink) -> Vec<Effect> {
    let line = link
        .line_number
        .and_then(|number| usize::try_from(number).ok())
        .map(|number| number.saturating_sub(1));
    let req = state.explorer.open_req.next();
    vec![Effect::ResolveOpen {
        req,
        display: link.path.display().to_string(),
        path: VPath {
            backend: state.explorer.cwd.backend.clone(),
            path: link.path,
        },
        mode: OpenMode::Link(line),
    }]
}
