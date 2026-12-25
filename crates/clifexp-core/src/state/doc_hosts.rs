use std::path::{Path, PathBuf};
use std::sync::Arc;

use clifexp_platform::vfs::VPath;
use clifexp_render::code::HighlightPatch;
use clifexp_render::doc::DocKind;

use crate::doc::RenderedDoc;
use crate::event::Effect;
use crate::input::{KeyCode, KeyInput, KeyModifiers};
use crate::preview::PreviewContent;
use crate::state::doc_view::{DocSearch, DocView, ViewMode, ViewModes, reveal, view_modes};
use crate::state::doc_windows::{DocHost, DocWindowId, NO_DOC_WINDOW};
use crate::state::help;
use crate::state::keymap::{
    Action, KeyContext, PENDING_KEY_TIMEOUT, PendingKey, is_chord_prefix, lookup_chord, lookup_key,
};
use crate::state::output_panel;
use crate::state::req::ReqId;
use crate::state::types::{AppState, OutputTabState, TabId, TabKind};

pub(super) const TEXT_TRUNCATED_BANNER: &str = "file exceeds 20 MB; showing the first 20 MB";
pub(super) const WRAPPED_TO_TOP: &str = "search wrapped to the top";
pub(super) const WRAPPED_TO_BOTTOM: &str = "search wrapped to the bottom";

pub(super) fn no_matches_message(query: &str) -> String {
    format!("no matches for {query}")
}

fn report_step(state: &mut AppState, query: &str, outcome: Option<bool>, forward: bool) {
    match outcome {
        None if query.is_empty() => return,
        None => state.set_info(no_matches_message(query)),
        Some(true) => state.set_info(if forward {
            WRAPPED_TO_TOP
        } else {
            WRAPPED_TO_BOTTOM
        }),
        Some(false) => state.status.message = None,
    }
    state.dirty = true;
}

fn output_reveal(out: &mut OutputTabState, rows: usize, cursor: bool) {
    if let Some(found) = out.search.current_match() {
        out.scroll = reveal(out.scroll, found.line, rows).min(out.doc.len().saturating_sub(1));
        if cursor || out.has_targets() {
            out.cursor = found.line;
        }
    }
}

fn focused_panel(state: &mut AppState) -> Option<(&mut OutputTabState, usize)> {
    if !output_panel::has_focus(state) {
        return None;
    }
    let rows = state.panel_content_rows();
    state.output_panel.result.as_mut().map(|out| (out, rows))
}

pub(super) const NO_PAGES: &str = "pages are available in PDF documents";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PageMove {
    Step(isize),
    Go(usize),
}

fn move_view_page(view: &mut DocView, page: PageMove, rows: usize) -> Option<bool> {
    match page {
        PageMove::Step(delta) => view.step_page(delta, rows),
        PageMove::Go(number) => view.go_to_page(number, rows),
    }
}

pub(super) fn move_page(state: &mut AppState, page: PageMove) -> Vec<Effect> {
    let host = if state.windows_supported {
        match state.windows.last_focused() {
            Some(id) => DocHost::Window(id),
            None => {
                state.status.set_error(NO_DOC_WINDOW);
                state.dirty = true;
                return Vec::new();
            }
        }
    } else {
        match state.tabs.active_tab().kind {
            TabKind::Document(_) => DocHost::Tab(state.tabs.active_id()),
            _ => return Vec::new(),
        }
    };
    let rows = host_rows(state, host);
    let outcome = host_parts(state, host).and_then(|(view, _)| move_view_page(view, page, rows));
    match outcome {
        None => state.set_info(NO_PAGES),
        Some(false) => return Vec::new(),
        Some(true) => {}
    }
    state.dirty = true;
    Vec::new()
}

pub(super) const EXPORT_USAGE: &str = "Usage: :export txt [path]";
pub(super) const EXPORT_PDF_ONLY: &str = "export txt is available for PDF documents and the Output tab";
pub(super) const NO_DOCUMENT: &str = "no document is open";

pub(super) const OUTPUT_EXPORT_NAME: &str = "output.txt";

fn export_path(cwd: &VPath, target: Option<&str>, default: VPath) -> VPath {
    match target {
        Some(target) if Path::new(target).is_absolute() => VPath {
            backend: cwd.backend.clone(),
            path: PathBuf::from(target),
        },
        Some(target) => VPath {
            backend: cwd.backend.clone(),
            path: cwd.path.join(target),
        },
        None => default,
    }
}

pub(super) fn export_text(state: &mut AppState, host: Option<DocHost>, target: Option<&str>) -> Vec<Effect> {
    let cwd = state.explorer.cwd.clone();
    if host.is_none()
        && let TabKind::Output(out) = &state.tabs.active_tab().kind
    {
        let default = VPath {
            backend: cwd.backend.clone(),
            path: cwd.path.join(OUTPUT_EXPORT_NAME),
        };
        return vec![Effect::ExportText {
            path: export_path(&cwd, target, default),
            text: Arc::from(out.doc.plain_text()),
            overwrite: false,
        }];
    }
    let host = match host {
        Some(host) => host,
        None if state.windows_supported => match state.windows.last_focused() {
            Some(id) => DocHost::Window(id),
            None => return export_failed(state, NO_DOC_WINDOW),
        },
        None => match state.tabs.active_tab().kind {
            TabKind::Document(_) => DocHost::Tab(state.tabs.active_id()),
            _ => return export_failed(state, NO_DOCUMENT),
        },
    };
    let Some((view, Some(source))) = host_parts(state, host) else {
        return export_failed(state, NO_DOCUMENT);
    };
    let Some(doc) = view.doc.as_ref().filter(|doc| doc.meta.kind == DocKind::Pdf) else {
        return export_failed(state, EXPORT_PDF_ONLY);
    };
    let text: Arc<str> = Arc::from(doc.plain_text());
    let default = VPath {
        path: source.path.with_extension("txt"),
        ..source
    };
    let path = export_path(&cwd, target, default);
    vec![Effect::ExportText {
        path,
        text,
        overwrite: false,
    }]
}

fn export_failed(state: &mut AppState, message: &str) -> Vec<Effect> {
    state.status.set_error(message);
    state.dirty = true;
    Vec::new()
}

pub(super) fn active_tab_search(state: &AppState) -> Option<&DocSearch> {
    if output_panel::has_focus(state) {
        return state.output_panel.result.as_ref().map(|out| &out.search);
    }
    match &state.tabs.active_tab().kind {
        TabKind::Document(doc) => Some(&doc.view.search),
        TabKind::Output(out) => Some(&out.search),
        TabKind::Explorer | TabKind::Settings(_) => None,
    }
}

pub(super) fn search_active_tab(state: &mut AppState, query: &str) -> bool {
    if let Some((out, rows)) = focused_panel(state) {
        let changed = out.search.set_query(query, Some(&out.doc), out.scroll);
        output_reveal(out, rows, true);
        if changed {
            state.dirty = true;
        }
        return changed;
    }
    let rows = host_rows(state, DocHost::Tab(state.tabs.active_id()));
    let changed = match &mut state.tabs.active_tab_mut().kind {
        TabKind::Document(doc) => doc.view.set_search(query, rows),
        TabKind::Output(out) => {
            let changed = out.search.set_query(query, Some(&out.doc), out.scroll);
            output_reveal(out, rows, false);
            changed
        }
        TabKind::Explorer | TabKind::Settings(_) => false,
    };
    if changed {
        state.dirty = true;
    }
    changed
}

pub(super) fn report_search(state: &mut AppState) {
    if let Some(search) = active_tab_search(state)
        && search.is_active()
        && search.matches.is_empty()
    {
        let message = no_matches_message(&search.query);
        state.set_info(message);
        state.dirty = true;
    }
}

pub(super) fn step_active_tab_search(state: &mut AppState, forward: bool) {
    if let Some((out, rows)) = focused_panel(state) {
        let outcome = out.search.step(forward).map(|(_, wrapped)| wrapped);
        output_reveal(out, rows, true);
        let query = out.search.query.clone();
        state.dirty = true;
        report_step(state, &query, outcome, forward);
        return;
    }
    let rows = host_rows(state, DocHost::Tab(state.tabs.active_id()));
    let (query, outcome) = match &mut state.tabs.active_tab_mut().kind {
        TabKind::Document(doc) => (doc.view.search.query.clone(), doc.view.step_search(forward, rows)),
        TabKind::Output(out) => {
            let outcome = out.search.step(forward).map(|(_, wrapped)| wrapped);
            output_reveal(out, rows, false);
            (out.search.query.clone(), outcome)
        }
        TabKind::Explorer | TabKind::Settings(_) => return,
    };
    report_step(state, &query, outcome, forward);
}

pub(super) fn clear_active_tab_search(state: &mut AppState) -> bool {
    if let Some((out, _)) = focused_panel(state) {
        let cleared = out.search.clear();
        if cleared {
            state.dirty = true;
        }
        return cleared;
    }
    let cleared = match &mut state.tabs.active_tab_mut().kind {
        TabKind::Document(doc) => doc.view.search.clear(),
        TabKind::Output(out) => out.search.clear(),
        TabKind::Explorer | TabKind::Settings(_) => false,
    };
    if cleared {
        state.dirty = true;
    }
    cleared
}

pub(super) fn page_step(rows: usize, half: bool) -> isize {
    let step = if half { rows / 2 } else { rows };
    isize::try_from(step.max(1)).unwrap_or(isize::MAX)
}

fn host_rows(state: &AppState, host: DocHost) -> usize {
    match host {
        DocHost::Tab(id) => {
            let banner = state
                .tabs
                .get(id)
                .is_some_and(|tab| matches!(&tab.kind, TabKind::Document(doc) if doc.view.banner.is_some()));
            state.doc_rows().saturating_sub(usize::from(banner)).max(1)
        }
        DocHost::Window(id) => state.windows.get(id).map_or(1, |w| w.rows.max(1)),
    }
}

fn host_parts(state: &mut AppState, host: DocHost) -> Option<(&mut DocView, Option<VPath>)> {
    match host {
        DocHost::Tab(id) => match &mut state.tabs.get_mut(id)?.kind {
            TabKind::Document(doc) => Some((&mut doc.view, doc.source.clone())),
            _ => None,
        },
        DocHost::Window(id) => state
            .windows
            .get_mut(id)
            .map(|w| (&mut w.view, Some(w.source.clone()))),
    }
}

fn is_help_tab(state: &AppState, host: DocHost) -> bool {
    matches!(host, DocHost::Tab(id) if state.tabs.get(id).is_some_and(|tab| matches!(&tab.kind, TabKind::Document(doc) if doc.is_help())))
}

fn render_help(state: &mut AppState, host: DocHost, width: usize) {
    let surface = help::Surface::of(state.windows_supported);
    let doc = help::render(surface, width, &state.config.file.ui.theme);
    if let Some((view, _)) = host_parts(state, host) {
        let req = view.begin_render(width);
        let _ = view.finish_render(req, Ok(doc));
    }
    state.dirty = true;
}

pub(super) fn open_help(state: &mut AppState, topic: Option<&str>) {
    let id = state.tabs.open_help();
    let host = DocHost::Tab(id);
    let rows = host_rows(state, host);
    let width = state.doc_width();
    let Some(TabKind::Document(doc)) = state.tabs.get_mut(id).map(|tab| &mut tab.kind) else {
        return;
    };
    let content = doc.view.content_width(width);
    if doc.view.doc.is_none() || doc.view.width != content {
        render_help(state, host, content);
    }
    let Some(heading) = topic else {
        return;
    };
    if let Some(TabKind::Document(doc)) = state.tabs.get_mut(id).map(|tab| &mut tab.kind)
        && let Some(line) = doc
            .view
            .doc
            .as_ref()
            .and_then(|rendered| rendered.outline.iter().find(|item| item.title == heading))
            .map(|item| item.line)
    {
        let _ = doc.view.scroll_to(line, rows);
    }
    state.dirty = true;
}

pub(super) fn render_host(state: &mut AppState, host: DocHost, width: usize, reload: bool) -> Vec<Effect> {
    if is_help_tab(state, host) {
        render_help(state, host, width);
        return Vec::new();
    }
    let Some((view, Some(path))) = host_parts(state, host) else {
        return Vec::new();
    };
    if reload {
        view.source = None;
        view.banner = None;
    }
    let req = view.begin_render(width);
    let hint = view.render_hint();
    let mode = view.mode;
    let snapshot = view.source.clone();
    vec![Effect::RenderDoc {
        host,
        req,
        path,
        width,
        mode,
        snapshot,
        theme: state.config.file.ui.theme.clone(),
        hint,
    }]
}

pub(super) fn open_doc_tab(state: &mut AppState, source: VPath, canonical: &Path) -> (TabId, Vec<Effect>) {
    open_tab_at(state, source, canonical, None)
}

fn opening_mode(state: &AppState, path: &Path, line: Option<usize>) -> ViewMode {
    if line.is_some() && view_modes(path) == ViewModes::Both {
        ViewMode::Source
    } else {
        state.explorer.preview.doc.mode
    }
}

pub(super) fn open_doc_at(
    state: &mut AppState,
    source: VPath,
    canonical: PathBuf,
    line: Option<usize>,
) -> Vec<Effect> {
    if state.windows_supported {
        return open_window_at(state, source, canonical, line);
    }
    open_tab_at(state, source, &canonical, line).1
}

fn open_tab_at(
    state: &mut AppState,
    source: VPath,
    canonical: &Path,
    line: Option<usize>,
) -> (TabId, Vec<Effect>) {
    let mode = opening_mode(state, &source.path, line);
    let (tab_id, created) = state.tabs.open_doc_canonical(source, canonical);
    state.dirty = true;
    let rows = host_rows(state, DocHost::Tab(tab_id));
    if let Some(TabKind::Document(doc)) = state.tabs.get_mut(tab_id).map(|tab| &mut tab.kind) {
        if created {
            doc.view.mode = mode;
        }
        if let Some(line) = line {
            let _ = doc.view.go_to_source_line(line, rows);
        }
    }
    let effects = if created {
        let width = state.doc_width();
        render_host(state, DocHost::Tab(tab_id), width, false)
    } else {
        Vec::new()
    };
    (tab_id, effects)
}

pub(super) fn open_doc_window(state: &mut AppState, source: VPath, canonical: PathBuf) -> Vec<Effect> {
    open_window_at(state, source, canonical, None)
}

fn open_window_at(
    state: &mut AppState,
    source: VPath,
    canonical: PathBuf,
    line: Option<usize>,
) -> Vec<Effect> {
    let mode = opening_mode(state, &source.path, line);
    state.dirty = true;
    let (id, created) = match state
        .windows
        .open(source, canonical, mode, state.image_windows.list.len())
    {
        Err(message) => {
            state.status.set_error(message);
            return Vec::new();
        }
        Ok(opened) => opened,
    };
    if let Some(line) = line
        && let Some(window) = state.windows.get_mut(id)
    {
        let rows = window.rows.max(1);
        let _ = window.view.go_to_source_line(line, rows);
    }
    if created {
        let width = state.windows.size_hint.0;
        return render_host(state, DocHost::Window(id), width, false);
    }
    Vec::new()
}

pub(super) fn doc_rendered(
    state: &mut AppState,
    host: DocHost,
    req: ReqId,
    result: Result<RenderedDoc, String>,
) -> Vec<Effect> {
    let rows = host_rows(state, host);
    let (result, source, truncated, notice, partial) = match result {
        Ok(rendered) => {
            let pdf = rendered.doc.meta.kind == DocKind::Pdf;
            let source = (!rendered.partial).then_some(rendered.source);
            let notice = pdf.then_some(rendered.notice);
            (
                Ok(rendered.doc),
                source,
                rendered.truncated,
                notice,
                rendered.partial,
            )
        }
        Err(message) => (Err(message), None, false, None, false),
    };
    let error = result.as_ref().err().cloned();
    let Some((view, _)) = host_parts(state, host) else {
        return Vec::new();
    };
    if view.finish_render(req, result) {
        if let Some(source) = source {
            view.source = Some(source);
        }
        if truncated {
            view.banner = Some(TEXT_TRUNCATED_BANNER.to_owned());
        }
        if let Some(notice) = &notice {
            view.banner.clone_from(notice);
        }
        let _ = view.scroll_to(view.scroll, rows);
        if !partial {
            let _ = view.apply_target(rows);
        }
        if let Some(message) = error {
            state.status.set_error(message);
        } else if truncated {
            state.set_warn(TEXT_TRUNCATED_BANNER);
        } else if let Some(Some(message)) = notice.filter(|_| !partial) {
            state.set_warn(message);
        }
        state.dirty = true;
    }
    Vec::new()
}

pub(super) fn doc_highlighted(
    state: &mut AppState,
    host: DocHost,
    req: ReqId,
    patch: &HighlightPatch,
) -> Vec<Effect> {
    let Some((view, _)) = host_parts(state, host) else {
        return Vec::new();
    };
    if !view.req.is_current(req) {
        return Vec::new();
    }
    let applied = view
        .doc
        .as_mut()
        .is_some_and(|doc| patch.apply(Arc::make_mut(doc)));
    if applied {
        state.dirty = true;
    }
    Vec::new()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ViewRequest {
    Set(ViewMode),
    Toggle,
}

impl ViewRequest {
    const fn apply(self, current: ViewMode) -> ViewMode {
        match self {
            Self::Set(mode) => mode,
            Self::Toggle => current.toggled(),
        }
    }
}

pub(super) fn only_view_message(modes: ViewModes) -> Option<String> {
    match modes {
        ViewModes::Both => None,
        ViewModes::SourceOnly => Some(format!("only {} view is available", ViewMode::Source.name())),
        ViewModes::FormattedOnly => Some(format!("only {} view is available", ViewMode::Formatted.name())),
    }
}

pub(super) fn set_view(state: &mut AppState, host: Option<DocHost>, request: ViewRequest) -> Vec<Effect> {
    let Some(host) = host else {
        return set_pane_view(state, request);
    };
    let Some((view, Some(path))) = host_parts(state, host) else {
        return Vec::new();
    };
    if let Some(message) = only_view_message(view_modes(&path.path)) {
        state.set_info(message);
        state.dirty = true;
        return Vec::new();
    }
    let wanted = request.apply(view.mode);
    if wanted == view.mode {
        return Vec::new();
    }
    view.mode = wanted;
    let width = view.width;
    state.dirty = true;
    render_host(state, host, width, false)
}

fn set_pane_view(state: &mut AppState, request: ViewRequest) -> Vec<Effect> {
    let preview = &state.explorer.preview;
    let file = match (&preview.path, &preview.content) {
        (Some(_), Some(PreviewContent::Directory { .. })) | (None, _) => None,
        (Some(path), _) => Some(path.path.clone()),
    };
    if let Some(message) = file.as_deref().map(view_modes).and_then(only_view_message) {
        state.set_info(message);
        state.dirty = true;
        return Vec::new();
    }
    let wanted = request.apply(state.explorer.preview.doc.mode);
    if wanted == state.explorer.preview.doc.mode {
        return Vec::new();
    }
    state.explorer.preview.doc.mode = wanted;
    state.dirty = true;
    if file.is_some() {
        super::update::schedule_preview(state, true);
    }
    Vec::new()
}

pub(super) fn refresh_peek_width(state: &mut AppState) {
    let width = state.preview_text_cols();
    if let Some(PreviewContent::Document { doc, .. }) = &state.explorer.preview.content
        && doc.meta.wrap_width != width
    {
        super::update::schedule_preview(state, true);
    }
}

pub(super) fn toggle_tab_toc(state: &mut AppState) -> Vec<Effect> {
    let id = state.tabs.active_id();
    let width = state.doc_width();
    let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind else {
        return Vec::new();
    };
    doc.view.toggle_toc();
    state.dirty = true;
    let content = doc.view.content_width(width);
    if doc.view.doc.is_none() || content == doc.view.width {
        return Vec::new();
    }
    render_host(state, DocHost::Tab(id), content, false)
}

pub(super) fn toc_key(state: &mut AppState, key: KeyInput) -> Option<Vec<Effect>> {
    let rows = host_rows(state, DocHost::Tab(state.tabs.active_id()));
    let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind else {
        return None;
    };
    let view = &mut doc.view;
    if !view.toc_focus
        || key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    let cursor = view.toc_cursor;
    let changed = match key.code {
        KeyCode::Char('j') | KeyCode::Down => view.toc_select(cursor.saturating_add(1), rows),
        KeyCode::Char('k') | KeyCode::Up => view.toc_select(cursor.saturating_sub(1), rows),
        KeyCode::Char('g') | KeyCode::Home => view.toc_select(0, rows),
        KeyCode::Char('G') | KeyCode::End => view.toc_select(usize::MAX, rows),
        KeyCode::Enter => {
            let _ = view.toc_select(cursor, rows);
            view.toc_focus = false;
            true
        }
        KeyCode::Esc | KeyCode::Tab => {
            view.toc_focus = false;
            true
        }
        _ => return None,
    };
    state.pending_key = None;
    if changed {
        state.dirty = true;
    }
    Some(Vec::new())
}

pub(super) fn request_tab_resizes(state: &mut AppState) {
    let now = state.clock.now();
    let width = state.doc_width();
    for tab in &mut state.tabs.tabs {
        if let TabKind::Document(doc) = &mut tab.kind
            && (doc.source.is_some() || doc.is_help())
        {
            let content = doc.view.content_width(width);
            let _ = doc.view.request_resize(content, now);
        }
    }
}

pub(super) fn render_due_resizes(state: &mut AppState) -> Vec<Effect> {
    let now = state.clock.now();
    let mut due: Vec<(DocHost, usize)> = state
        .tabs
        .tabs
        .iter()
        .filter_map(|tab| match &tab.kind {
            TabKind::Document(doc) => doc
                .view
                .due_resize(now)
                .map(|width| (DocHost::Tab(tab.id), width)),
            _ => None,
        })
        .collect();
    due.extend(
        state
            .windows
            .list
            .iter()
            .filter_map(|w| w.view.due_resize(now).map(|width| (DocHost::Window(w.id), width))),
    );
    due.into_iter()
        .flat_map(|(host, width)| render_host(state, host, width, false))
        .collect()
}

pub(super) fn window_focused(state: &mut AppState, id: DocWindowId) {
    let _ = state.windows.touch(id);
}

pub(super) fn window_closed(state: &mut AppState, id: DocWindowId) {
    if state.windows.close(id) {
        state.dirty = true;
    }
}

pub(super) fn window_resized(state: &mut AppState, id: DocWindowId, cols: usize, rows: usize) {
    let now = state.clock.now();
    let Some(window) = state.windows.get_mut(id) else {
        return;
    };
    let rows = rows.max(1);
    let cols = cols.max(1);
    if window.rows != rows || window.view.width != cols {
        window.rows = rows;
        let _ = window.view.request_resize(cols, now);
        let _ = window.view.scroll_to(window.view.scroll, rows);
        state.windows.size_hint = (cols, rows);
        state.dirty = true;
    }
}

pub(super) fn window_scroll(state: &mut AppState, id: DocWindowId, lines: isize) {
    if let Some(window) = state.windows.get_mut(id)
        && window.view.scroll_by(lines, window.rows)
    {
        state.dirty = true;
    }
}

pub(super) fn window_find(state: &mut AppState, id: DocWindowId, query: &str) {
    if let Some(window) = state.windows.get_mut(id)
        && window.view.set_search(query, window.rows)
    {
        state.dirty = true;
    }
}

pub(super) fn window_reveal(state: &mut AppState, id: DocWindowId) -> Vec<Effect> {
    let Some(window) = state.windows.get(id) else {
        return Vec::new();
    };
    let Some(parent) = window.source.path.parent() else {
        return Vec::new();
    };
    let target = VPath {
        backend: window.source.backend.clone(),
        path: parent.to_path_buf(),
    };
    let name = window
        .source
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let _ = state.tabs.select(0);
    state.dirty = true;
    vec![state.explorer.request_load(target, name)]
}

fn no_ctrl_alt(modifiers: KeyModifiers) -> bool {
    !modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

pub(super) fn window_key(state: &mut AppState, id: DocWindowId, key: KeyInput) -> Vec<Effect> {
    let ctx = KeyContext::DocumentWindow;
    if let Some(pending) = state.pending_key.take() {
        if let KeyCode::Char(ch) = key.code
            && no_ctrl_alt(key.modifiers)
            && let Some(action) = lookup_chord(ctx, pending.prefix, ch)
        {
            return window_action(state, id, action);
        }
        return Vec::new();
    }
    if let KeyCode::Char(ch) = key.code
        && no_ctrl_alt(key.modifiers)
        && is_chord_prefix(ctx, ch)
    {
        state.pending_key = Some(PendingKey {
            prefix: ch,
            expires_at: state.clock.now() + PENDING_KEY_TIMEOUT,
        });
        return Vec::new();
    }
    lookup_key(ctx, key).map_or_else(Vec::new, |action| window_action(state, id, action))
}

pub(super) fn window_action(state: &mut AppState, id: DocWindowId, action: Action) -> Vec<Effect> {
    match action {
        Action::ReloadDoc => {
            let Some(width) = state.windows.get(id).map(|w| w.view.width) else {
                return Vec::new();
            };
            return render_host(state, DocHost::Window(id), width, true);
        }
        Action::CloseWindow => {
            window_closed(state, id);
            return Vec::new();
        }
        Action::ToggleView => return set_view(state, Some(DocHost::Window(id)), ViewRequest::Toggle),
        Action::NextPage | Action::PrevPage => {
            let delta = if action == Action::NextPage { 1 } else { -1 };
            let Some(window) = state.windows.get_mut(id) else {
                return Vec::new();
            };
            match window.view.step_page(delta, window.rows) {
                None => state.set_info(NO_PAGES),
                Some(false) => return Vec::new(),
                Some(true) => {}
            }
            state.dirty = true;
            return Vec::new();
        }
        Action::SearchNext | Action::SearchPrev => {
            let forward = action == Action::SearchNext;
            let Some(window) = state.windows.get_mut(id) else {
                return Vec::new();
            };
            let outcome = window.view.step_search(forward, window.rows);
            let query = window.view.search.query.clone();
            report_step(state, &query, outcome, forward);
            return Vec::new();
        }
        _ => {}
    }
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    let rows = window.rows;
    let view = &mut window.view;
    let changed = match action {
        Action::ScrollDown => view.scroll_by(1, rows),
        Action::ScrollUp => view.scroll_by(-1, rows),
        Action::HalfPageDown => view.scroll_by(page_step(rows, true), rows),
        Action::HalfPageUp => view.scroll_by(-page_step(rows, true), rows),
        Action::PageDown => view.scroll_by(page_step(rows, false), rows),
        Action::PageUp => view.scroll_by(-page_step(rows, false), rows),
        Action::ScrollTop => view.scroll_to(0, rows),
        Action::ScrollBottom => view.scroll_to(usize::MAX, rows),
        Action::ToggleToc => {
            view.toc_visible = !view.toc_visible;
            true
        }
        Action::OpenFind => {
            window.find_open = true;
            true
        }
        Action::ClearSearch => {
            let changed = window.find_open || view.search.is_active();
            window.find_open = false;
            let _ = view.search.clear();
            changed
        }
        _ => false,
    };
    if changed {
        state.dirty = true;
    }
    Vec::new()
}

pub(super) fn focused_window_action(state: &mut AppState, action: Action) -> Vec<Effect> {
    match state.windows.last_focused() {
        Some(id) => window_action(state, id, action),
        None => {
            state.status.set_error(NO_DOC_WINDOW);
            state.dirty = true;
            Vec::new()
        }
    }
}

pub(super) fn scroll_active_doc(
    state: &mut AppState,
    apply: impl FnOnce(&mut DocView, usize) -> bool,
) -> bool {
    let rows = host_rows(state, DocHost::Tab(state.tabs.active_id()));
    let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind else {
        return false;
    };
    let changed = apply(&mut doc.view, rows);
    if changed {
        state.dirty = true;
    }
    changed
}
