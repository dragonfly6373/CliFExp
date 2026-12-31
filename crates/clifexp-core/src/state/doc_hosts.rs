use std::path::{Path, PathBuf};
use std::sync::Arc;

use clifexp_platform::vfs::VPath;
use clifexp_render::code::HighlightPatch;
use clifexp_render::doc::DocKind;
use clifexp_render::pdf::{PageRenderResult, PageRotation};

use crate::doc::RenderedDoc;
use crate::event::Effect;
use crate::input::{KeyCode, KeyInput, KeyModifiers};
use crate::pdf_raster::{PDF_THUMBNAIL_WIDTH_PX, PdfDocumentInfo};
use crate::preview::PreviewContent;
use crate::state::doc_view::{DocSearch, DocView, ViewMode, ViewModes, reveal, view_modes};
use crate::state::doc_windows::{DocHost, DocWindowId, NO_DOC_WINDOW};
use crate::state::help;
use crate::state::keymap::{
    Action, KeyContext, PENDING_KEY_TIMEOUT, PendingKey, is_chord_prefix, lookup_chord, lookup_key,
};
use crate::state::output_panel;
use crate::state::pdf_view::{PDF_SCROLL_STEP, PdfContentsMode, PdfViewState, PdfZoom};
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
    if view.mode == ViewMode::Page
        && let Some(pdf) = view.pdf.as_mut()
        && pdf.page_count() > 0
    {
        let moved = match page {
            PageMove::Step(delta) => pdf.step_page(delta),
            PageMove::Go(number) => pdf.go_to_page(number),
        };
        let target = pdf.current_page + 1;
        let _ = view.go_to_page(target, rows);
        return Some(moved);
    }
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
    let mut effects = Vec::new();
    let outcome = host_parts(state, host).and_then(|(view, path)| {
        let moved = move_view_page(view, page, rows)?;
        if let Some(path) = path {
            effects = request_pdf_pages(view, host, path, false);
        }
        Some(moved)
    });
    match outcome {
        None => state.set_info(NO_PAGES),
        Some(false) => return effects,
        Some(true) => {}
    }
    state.dirty = true;
    effects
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

pub(super) fn search_active_tab(state: &mut AppState, query: &str) -> Vec<Effect> {
    if let Some((out, rows)) = focused_panel(state) {
        let changed = out.search.set_query(query, Some(&out.doc), out.scroll);
        output_reveal(out, rows, true);
        if changed {
            state.dirty = true;
        }
        return Vec::new();
    }
    let id = state.tabs.active_id();
    let rows = host_rows(state, DocHost::Tab(id));
    let mut effects = Vec::new();
    let changed = match &mut state.tabs.active_tab_mut().kind {
        TabKind::Document(doc) => {
            let changed = doc.view.set_search(query, rows);
            if changed && let Some(path) = doc.source.clone() {
                effects = sync_search_match_page(&mut doc.view, DocHost::Tab(id), path);
            }
            changed
        }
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
    effects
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

pub(super) fn step_active_tab_search(state: &mut AppState, forward: bool) -> Vec<Effect> {
    if let Some((out, rows)) = focused_panel(state) {
        let outcome = out.search.step(forward).map(|(_, wrapped)| wrapped);
        output_reveal(out, rows, true);
        let query = out.search.query.clone();
        state.dirty = true;
        report_step(state, &query, outcome, forward);
        return Vec::new();
    }
    let id = state.tabs.active_id();
    let rows = host_rows(state, DocHost::Tab(id));
    let mut effects = Vec::new();
    let (query, outcome) = match &mut state.tabs.active_tab_mut().kind {
        TabKind::Document(doc) => {
            let outcome = doc.view.step_search(forward, rows);
            if let Some(path) = doc.source.clone() {
                effects = sync_search_match_page(&mut doc.view, DocHost::Tab(id), path);
            }
            (doc.view.search.query.clone(), outcome)
        }
        TabKind::Output(out) => {
            let outcome = out.search.step(forward).map(|(_, wrapped)| wrapped);
            output_reveal(out, rows, false);
            (out.search.query.clone(), outcome)
        }
        TabKind::Explorer | TabKind::Settings(_) => return Vec::new(),
    };
    report_step(state, &query, outcome, forward);
    effects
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
    let is_pdf = view_modes(&path.path) == ViewModes::PageAndText;
    let mut effects = Vec::new();
    if is_pdf && (matches!(host, DocHost::Window(_)) || view.mode == ViewMode::Page) {
        let single_page = matches!(host, DocHost::Tab(_));
        let pdf = view.pdf.get_or_insert_with(|| {
            Box::new(if single_page {
                PdfViewState::new_single_page()
            } else {
                PdfViewState::new()
            })
        });
        if reload || (pdf.page_sizes.is_empty() && pdf.error.is_none()) {
            let open_req = pdf.begin_open(reload);
            effects.push(Effect::OpenPdfRaster {
                host,
                req: open_req,
                path: path.clone(),
                reload,
            });
        }
    }
    if reload {
        view.source = None;
        view.banner = None;
    }
    let req = view.begin_render(width);
    let hint = view.render_hint();
    let mode = if is_pdf { ViewMode::Text } else { view.mode };
    let snapshot = view.source.clone();
    effects.push(Effect::RenderDoc {
        host,
        req,
        path,
        width,
        mode,
        snapshot,
        theme: state.config.file.ui.theme.clone(),
        hint,
    });
    effects
}

pub(super) fn open_doc_tab(state: &mut AppState, source: VPath, canonical: &Path) -> (TabId, Vec<Effect>) {
    open_tab_at(state, source, canonical, None)
}

fn opening_mode(state: &AppState, path: &Path, line: Option<usize>) -> ViewMode {
    match view_modes(path) {
        ViewModes::PageAndText => {
            if state.windows_supported {
                ViewMode::Page
            } else {
                ViewMode::Text
            }
        }
        ViewModes::Both if line.is_some() => ViewMode::Source,
        ViewModes::Both => state.explorer.preview.doc.mode,
        ViewModes::SourceOnly => ViewMode::Source,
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
    let Some((view, path)) = host_parts(state, host) else {
        return Vec::new();
    };
    let mut effects = Vec::new();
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
        let pdf_page_healthy =
            view.mode == ViewMode::Page && view.pdf.as_ref().is_some_and(|pdf| pdf.error.is_none());
        if view.mode == ViewMode::Page
            && view.search.is_active()
            && let Some(path) = path
        {
            effects = sync_search_match_page(view, host, path);
        }
        if let Some(message) = error {
            if !pdf_page_healthy {
                state.status.set_error(message);
            }
        } else if truncated {
            state.set_warn(TEXT_TRUNCATED_BANNER);
        } else if let Some(Some(message)) = notice.filter(|_| !partial) {
            state.set_warn(message);
        }
        state.dirty = true;
    }
    effects
}

pub(super) fn pdf_opened(
    state: &mut AppState,
    host: DocHost,
    req: ReqId,
    result: Result<PdfDocumentInfo, String>,
) -> Vec<Effect> {
    let error = result.as_ref().err().cloned();
    let Some((view, Some(path))) = host_parts(state, host) else {
        return Vec::new();
    };
    let Some(pdf) = view.pdf.as_mut() else {
        return Vec::new();
    };
    if !pdf.finish_open(req, result) {
        return Vec::new();
    }
    let mut effects = request_pdf_pages(view, host, path.clone(), false);
    let thumbs = (view.toc_visible
        && view
            .pdf
            .as_ref()
            .is_some_and(|pdf| pdf.effective_contents_mode() == PdfContentsMode::Thumbnails))
    .then(|| view.pdf.as_ref().map_or((0, 0), |pdf| pdf.thumb_window()));
    if let Some((start, end)) = thumbs {
        effects.extend(request_pdf_thumbnails(view, host, path, start, end));
    }
    if let Some(message) = error {
        state.status.set_error(message);
    }
    state.dirty = true;
    effects
}

pub(super) struct PdfPageDelivery {
    pub page: usize,
    pub scale_milli: u32,
    pub rotation: PageRotation,
    pub thumbnail: bool,
    pub result: Arc<PageRenderResult>,
}

pub(super) fn held_pdf_bitmaps(state: &AppState) -> Vec<usize> {
    let mut held = Vec::new();
    let mut add = |view: &DocView| {
        if let Some(pdf) = view.pdf.as_deref() {
            held.extend(
                pdf.rendered_pages
                    .values()
                    .map(|cached| Arc::as_ptr(&cached.result) as usize),
            );
            held.extend(pdf.thumbnails.values().map(|result| Arc::as_ptr(result) as usize));
        }
    };
    for window in &state.windows.list {
        add(&window.view);
    }
    for tab in &state.tabs.tabs {
        if let TabKind::Document(doc) = &tab.kind {
            add(&doc.view);
        }
    }
    held.sort_unstable();
    held
}

pub(super) fn pdf_page_rendered(
    state: &mut AppState,
    host: DocHost,
    req: ReqId,
    delivery: PdfPageDelivery,
) -> Vec<Effect> {
    let Some((view, _)) = host_parts(state, host) else {
        return vec![Effect::TrimPdfCache];
    };
    let Some(pdf) = view.pdf.as_mut() else {
        return vec![Effect::TrimPdfCache];
    };
    let accepted = pdf.accept_page(
        req,
        delivery.page,
        delivery.scale_milli,
        delivery.rotation,
        delivery.thumbnail,
        delivery.result,
    );
    let released = pdf.take_released();
    if accepted {
        state.dirty = true;
    }
    if released || !accepted {
        return vec![Effect::TrimPdfCache];
    }
    Vec::new()
}

fn request_pdf_pages(view: &mut DocView, host: DocHost, path: VPath, clear_cache: bool) -> Vec<Effect> {
    if view.mode != ViewMode::Page {
        return Vec::new();
    }
    let Some(pdf) = view.pdf.as_mut() else {
        return Vec::new();
    };
    if pdf.page_sizes.is_empty() {
        return Vec::new();
    }
    pdf.prune_rendered();
    let requests = pdf.missing_page_requests();
    if requests.is_empty() {
        return Vec::new();
    }
    let req = pdf.page_req.next();
    vec![Effect::RenderPdfPages {
        host,
        req,
        path,
        requests,
        clear_cache,
    }]
}

fn request_pdf_thumbnails(
    view: &mut DocView,
    host: DocHost,
    path: VPath,
    start: usize,
    end: usize,
) -> Vec<Effect> {
    let Some(pdf) = view.pdf.as_mut() else {
        return Vec::new();
    };
    if pdf.page_sizes.is_empty() {
        return Vec::new();
    }
    let pages = pdf.missing_thumbnails(start, end);
    if pages.is_empty() {
        return Vec::new();
    }
    let req = pdf.thumb_req.next();
    vec![Effect::RenderPdfThumbnails {
        host,
        req,
        path,
        pages,
        width_px: PDF_THUMBNAIL_WIDTH_PX,
        rotation: pdf.rotation,
        max_side: pdf.max_texture_side,
    }]
}

fn sync_search_match_page(view: &mut DocView, host: DocHost, path: VPath) -> Vec<Effect> {
    if view.mode != ViewMode::Page {
        return Vec::new();
    }
    let Some(found) = view.search.current_match() else {
        return Vec::new();
    };
    let Some(doc) = view.doc.as_ref().filter(|doc| !doc.pages.is_empty()) else {
        return Vec::new();
    };
    let page = doc.pages.partition_point(|&start| start <= found.line).max(1);
    if let Some(pdf) = view.pdf.as_mut() {
        let _ = pdf.go_to_page(page);
    }
    request_pdf_pages(view, host, path, false)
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
        ViewModes::Both | ViewModes::PageAndText => None,
        ViewModes::SourceOnly => Some(format!("only {} view is available", ViewMode::Source.name())),
    }
}

pub(super) fn set_view(state: &mut AppState, host: Option<DocHost>, request: ViewRequest) -> Vec<Effect> {
    let Some(host) = host else {
        return set_pane_view(state, request);
    };
    let rows = host_rows(state, host);
    let Some((view, Some(path))) = host_parts(state, host) else {
        return Vec::new();
    };
    let modes = view_modes(&path.path);
    if let Some(message) = only_view_message(modes) {
        state.set_info(message);
        state.dirty = true;
        return Vec::new();
    }
    match (modes, request) {
        (ViewModes::Both, ViewRequest::Set(ViewMode::Page | ViewMode::Text)) => {
            state.set_info("only formatted and source views are available");
            state.dirty = true;
            return Vec::new();
        }
        (ViewModes::PageAndText, ViewRequest::Set(ViewMode::Formatted | ViewMode::Source)) => {
            state.set_info("only page and text views are available");
            state.dirty = true;
            return Vec::new();
        }
        _ => {}
    }
    let wanted = match (modes, request) {
        (ViewModes::PageAndText, ViewRequest::Toggle) => match view.mode {
            ViewMode::Page => ViewMode::Text,
            _ => ViewMode::Page,
        },
        (ViewModes::Both, ViewRequest::Toggle) => match view.mode {
            ViewMode::Source => ViewMode::Formatted,
            _ => ViewMode::Source,
        },
        (_, ViewRequest::Set(mode)) => mode,
        (ViewModes::SourceOnly, ViewRequest::Toggle) => ViewMode::Source,
    };
    if wanted == view.mode {
        return Vec::new();
    }
    if modes == ViewModes::PageAndText {
        let prev_page = view.page_position().map(|(page, _)| page);
        view.mode = wanted;
        if wanted == ViewMode::Text {
            if let Some(page) = prev_page {
                let _ = view.go_to_page(page, rows);
            }
            let need_render = (view.doc.is_none() && !view.loading).then(|| view.width.max(40));
            state.dirty = true;
            if let Some(width) = need_render {
                return render_host(state, host, width, false);
            }
            return Vec::new();
        }
        let single_page = matches!(host, DocHost::Tab(_));
        let pdf = view.pdf.get_or_insert_with(|| {
            Box::new(if single_page {
                PdfViewState::new_single_page()
            } else {
                PdfViewState::new()
            })
        });
        let effects = if pdf.page_sizes.is_empty() && pdf.error.is_none() {
            if let Some(page) = prev_page {
                pdf.current_page = page.saturating_sub(1);
            }
            let open_req = pdf.begin_open(false);
            vec![Effect::OpenPdfRaster {
                host,
                req: open_req,
                path,
                reload: false,
            }]
        } else {
            if let Some(page) = prev_page {
                let _ = pdf.go_to_page(page);
            }
            request_pdf_pages(view, host, path, false)
        };
        state.dirty = true;
        return effects;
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
    if let Some(path) = file.as_deref() {
        match view_modes(path) {
            ViewModes::SourceOnly => {
                state.set_info(format!("only {} view is available", ViewMode::Source.name()));
                state.dirty = true;
                return Vec::new();
            }
            ViewModes::PageAndText => {
                state.set_info("PDF view mode switches in the document window");
                state.dirty = true;
                return Vec::new();
            }
            ViewModes::Both => {}
        }
    }
    if matches!(request, ViewRequest::Set(ViewMode::Page | ViewMode::Text)) {
        state.set_info("only formatted and source views are available");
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
    let id = state.tabs.active_id();
    let rows = host_rows(state, DocHost::Tab(id));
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
    if view.mode == ViewMode::Page
        && let Some(pdf) = view.pdf.as_mut()
    {
        let outline_len = pdf.outline.len();
        let mut jump_page = None;
        let mut changed = match key.code {
            KeyCode::Char('j') | KeyCode::Down if outline_len > 0 => {
                let next = cursor.saturating_add(1).min(outline_len - 1);
                let moved = next != view.toc_cursor;
                view.toc_cursor = next;
                jump_page = Some(pdf.outline[next].page + 1);
                moved
            }
            KeyCode::Char('k') | KeyCode::Up if outline_len > 0 => {
                let next = cursor.saturating_sub(1).min(outline_len - 1);
                let moved = next != view.toc_cursor;
                view.toc_cursor = next;
                jump_page = Some(pdf.outline[next].page + 1);
                moved
            }
            KeyCode::Char('g') | KeyCode::Home if outline_len > 0 => {
                let moved = view.toc_cursor != 0;
                view.toc_cursor = 0;
                jump_page = Some(pdf.outline[0].page + 1);
                moved
            }
            KeyCode::Char('G') | KeyCode::End if outline_len > 0 => {
                let last = outline_len - 1;
                let moved = view.toc_cursor != last;
                view.toc_cursor = last;
                jump_page = Some(pdf.outline[last].page + 1);
                moved
            }
            KeyCode::Enter => {
                if outline_len > 0 {
                    let idx = cursor.min(outline_len - 1);
                    jump_page = Some(pdf.outline[idx].page + 1);
                }
                view.toc_focus = false;
                true
            }
            KeyCode::Esc | KeyCode::Tab => {
                view.toc_focus = false;
                true
            }
            _ => return None,
        };
        let mut effects = Vec::new();
        if let Some(page) = jump_page {
            if move_view_page(view, PageMove::Go(page), rows) == Some(true) {
                changed = true;
            }
            if let Some(path) = doc.source.clone() {
                effects = request_pdf_pages(view, DocHost::Tab(id), path, false);
            }
        }
        state.pending_key = None;
        if changed || !effects.is_empty() {
            state.dirty = true;
        }
        return Some(effects);
    }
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

pub(super) fn window_find(state: &mut AppState, id: DocWindowId, query: &str) -> Vec<Effect> {
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    if !window.view.set_search(query, window.rows) {
        return Vec::new();
    }
    let path = window.source.clone();
    let effects = sync_search_match_page(&mut window.view, DocHost::Window(id), path);
    state.dirty = true;
    effects
}

pub(super) fn window_pdf_viewport(
    state: &mut AppState,
    id: DocWindowId,
    (width_centipt, height_centipt, pixels_per_point_milli): (u32, u32, u32),
    max_texture_side: u32,
) -> Vec<Effect> {
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    let Some(pdf) = window.view.pdf.as_mut() else {
        return Vec::new();
    };
    let resized = pdf.set_viewport(width_centipt, height_centipt, pixels_per_point_milli);
    let limited = pdf.set_texture_limit(max_texture_side);
    if !resized && !limited {
        return Vec::new();
    }
    let path = window.source.clone();
    let effects = request_pdf_pages(&mut window.view, DocHost::Window(id), path, false);
    state.dirty = true;
    effects
}

pub(super) fn window_pdf_scroll(state: &mut AppState, id: DocWindowId, scroll_y_centipt: u32) -> Vec<Effect> {
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    let Some(pdf) = window.view.pdf.as_mut() else {
        return Vec::new();
    };
    if !pdf.sync_scroll_from_ui(scroll_y_centipt) {
        return Vec::new();
    }
    let path = window.source.clone();
    let effects = request_pdf_pages(&mut window.view, DocHost::Window(id), path, false);
    state.dirty = true;
    effects
}

pub(super) fn window_pdf_zoom(state: &mut AppState, id: DocWindowId, zoom: PdfZoom) -> Vec<Effect> {
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    if window.view.mode != ViewMode::Page {
        return Vec::new();
    }
    let Some(pdf) = window.view.pdf.as_mut() else {
        return Vec::new();
    };
    if !pdf.set_zoom(zoom) {
        return Vec::new();
    }
    let path = window.source.clone();
    let effects = request_pdf_pages(&mut window.view, DocHost::Window(id), path, false);
    state.dirty = true;
    effects
}

pub(super) fn window_pdf_go_page(state: &mut AppState, id: DocWindowId, page: usize) -> Vec<Effect> {
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    let rows = window.rows;
    let moved = move_view_page(&mut window.view, PageMove::Go(page), rows);
    let path = window.source.clone();
    let effects = request_pdf_pages(&mut window.view, DocHost::Window(id), path, false);
    if moved == Some(true) || !effects.is_empty() {
        state.dirty = true;
    }
    effects
}

pub(super) fn window_pdf_contents_mode(
    state: &mut AppState,
    id: DocWindowId,
    mode: PdfContentsMode,
) -> Vec<Effect> {
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    let Some(pdf) = window.view.pdf.as_mut() else {
        return Vec::new();
    };
    if pdf.contents_mode == mode {
        return Vec::new();
    }
    pdf.contents_mode = mode;
    let path = window.source.clone();
    let effects = if pdf.effective_contents_mode() == PdfContentsMode::Thumbnails {
        let (start, end) = pdf.thumb_window();
        request_pdf_thumbnails(&mut window.view, DocHost::Window(id), path, start, end)
    } else {
        pdf.thumbnails.clear();
        Vec::new()
    };
    state.dirty = true;
    effects
}

pub(super) fn window_pdf_thumbs_visible(
    state: &mut AppState,
    id: DocWindowId,
    start: usize,
    end: usize,
) -> Vec<Effect> {
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    let Some(pdf) = window.view.pdf.as_mut() else {
        return Vec::new();
    };
    if pdf.thumb_range == Some((start, end)) && pdf.missing_thumbnails(start, end).is_empty() {
        return Vec::new();
    }
    pdf.set_thumb_range(start, end);
    let path = window.source.clone();
    request_pdf_thumbnails(&mut window.view, DocHost::Window(id), path, start, end)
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
        Action::PrintDocument => {
            let Some(path) = state.windows.get(id).map(|w| w.source.path.clone()) else {
                return Vec::new();
            };
            return crate::state::update::start_print_path(state, path);
        }
        Action::ToggleView => return set_view(state, Some(DocHost::Window(id)), ViewRequest::Toggle),
        Action::NextPage | Action::PrevPage => {
            let delta = if action == Action::NextPage { 1 } else { -1 };
            let Some(window) = state.windows.get_mut(id) else {
                return Vec::new();
            };
            let rows = window.rows;
            let outcome = move_view_page(&mut window.view, PageMove::Step(delta), rows);
            let path = window.source.clone();
            let effects = request_pdf_pages(&mut window.view, DocHost::Window(id), path, false);
            match outcome {
                None => state.set_info(NO_PAGES),
                Some(false) => return effects,
                Some(true) => {}
            }
            state.dirty = true;
            return effects;
        }
        Action::DocZoomIn | Action::DocZoomOut | Action::DocZoomFit => {
            let Some(window) = state.windows.get_mut(id) else {
                return Vec::new();
            };
            if window.view.mode != ViewMode::Page {
                return Vec::new();
            }
            let Some(pdf) = window.view.pdf.as_mut() else {
                return Vec::new();
            };
            let changed = match action {
                Action::DocZoomIn => pdf.zoom_in(),
                Action::DocZoomOut => pdf.zoom_out(),
                Action::DocZoomFit => pdf.cycle_fit(),
                _ => false,
            };
            if !changed {
                return Vec::new();
            }
            let path = window.source.clone();
            let effects = request_pdf_pages(&mut window.view, DocHost::Window(id), path, false);
            state.dirty = true;
            return effects;
        }
        Action::DocRotate => {
            let Some(window) = state.windows.get_mut(id) else {
                return Vec::new();
            };
            if window.view.mode != ViewMode::Page {
                return Vec::new();
            }
            let Some(pdf) = window.view.pdf.as_mut() else {
                return Vec::new();
            };
            pdf.rotate_cw();
            let thumbs = (window.view.toc_visible
                && pdf.effective_contents_mode() == PdfContentsMode::Thumbnails)
                .then(|| pdf.thumb_window());
            let path = window.source.clone();
            let mut effects = request_pdf_pages(&mut window.view, DocHost::Window(id), path.clone(), false);
            if let Some((start, end)) = thumbs {
                effects.extend(request_pdf_thumbnails(
                    &mut window.view,
                    DocHost::Window(id),
                    path,
                    start,
                    end,
                ));
            }
            state.dirty = true;
            return effects;
        }
        Action::SearchNext | Action::SearchPrev => {
            let forward = action == Action::SearchNext;
            let Some(window) = state.windows.get_mut(id) else {
                return Vec::new();
            };
            let outcome = window.view.step_search(forward, window.rows);
            let query = window.view.search.query.clone();
            let path = window.source.clone();
            let effects = sync_search_match_page(&mut window.view, DocHost::Window(id), path);
            report_step(state, &query, outcome, forward);
            return effects;
        }
        _ => {}
    }
    let Some(window) = state.windows.get_mut(id) else {
        return Vec::new();
    };
    let rows = window.rows;
    let path = window.source.clone();
    if window.view.mode == ViewMode::Page && window.view.pdf.is_some() {
        let (changed, request_pages, request_thumbs) = match action {
            Action::ScrollDown
            | Action::ScrollUp
            | Action::HalfPageDown
            | Action::HalfPageUp
            | Action::PageDown
            | Action::PageUp
            | Action::ScrollTop
            | Action::ScrollBottom => {
                let Some(pdf) = window.view.pdf.as_mut() else {
                    return Vec::new();
                };
                let (_, vp_h) = pdf.viewport_pt();
                let half = (vp_h * 0.5).max(PDF_SCROLL_STEP);
                let full = (vp_h * 0.9).max(PDF_SCROLL_STEP);
                let moved = match action {
                    Action::ScrollDown => pdf.scroll_by_pt(PDF_SCROLL_STEP),
                    Action::ScrollUp => pdf.scroll_by_pt(-PDF_SCROLL_STEP),
                    Action::HalfPageDown => pdf.scroll_by_pt(half),
                    Action::HalfPageUp => pdf.scroll_by_pt(-half),
                    Action::PageDown => pdf.scroll_by_pt(full),
                    Action::PageUp => pdf.scroll_by_pt(-full),
                    Action::ScrollTop => pdf.scroll_top(),
                    Action::ScrollBottom => pdf.scroll_bottom(),
                    _ => false,
                };
                (moved, true, false)
            }
            Action::ToggleToc => {
                window.view.toc_visible = !window.view.toc_visible;
                let thumbs = window.view.toc_visible
                    && window
                        .view
                        .pdf
                        .as_ref()
                        .is_some_and(|p| p.effective_contents_mode() == PdfContentsMode::Thumbnails);
                (true, false, thumbs)
            }
            Action::OpenFind => {
                window.find_open = true;
                (true, false, false)
            }
            Action::ClearSearch => {
                let changed = window.find_open || window.view.search.is_active();
                window.find_open = false;
                let _ = window.view.search.clear();
                (changed, false, false)
            }
            _ => (false, false, false),
        };
        let mut effects = Vec::new();
        if request_pages {
            effects.extend(request_pdf_pages(
                &mut window.view,
                DocHost::Window(id),
                path.clone(),
                false,
            ));
        }
        if request_thumbs {
            let (start, end) = window.view.pdf.as_ref().map_or((0, 0), |p| p.thumb_window());
            effects.extend(request_pdf_thumbnails(
                &mut window.view,
                DocHost::Window(id),
                path,
                start,
                end,
            ));
        }
        if changed || !effects.is_empty() {
            state.dirty = true;
        }
        return effects;
    }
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

pub(super) fn active_tab_is_pdf_page(state: &AppState) -> bool {
    matches!(
        &state.tabs.active_tab().kind,
        TabKind::Document(doc) if doc.view.mode == ViewMode::Page && doc.view.pdf.is_some()
    )
}

pub(super) fn tab_pdf_viewport(
    state: &mut AppState,
    id: TabId,
    width_centipt: u32,
    height_centipt: u32,
    pixels_per_point_milli: u32,
) -> Vec<Effect> {
    let Some((view, Some(path))) = host_parts(state, DocHost::Tab(id)) else {
        return Vec::new();
    };
    let Some(pdf) = view.pdf.as_mut() else {
        return Vec::new();
    };
    if !pdf.set_viewport(width_centipt, height_centipt, pixels_per_point_milli) {
        return Vec::new();
    }
    let effects = request_pdf_pages(view, DocHost::Tab(id), path, false);
    state.dirty = true;
    effects
}

pub(super) fn active_tab_pdf_zoom(state: &mut AppState, zoom: PdfZoom) -> Vec<Effect> {
    let id = state.tabs.active_id();
    let Some((view, Some(path))) = host_parts(state, DocHost::Tab(id)) else {
        return Vec::new();
    };
    if view.mode != ViewMode::Page {
        return Vec::new();
    }
    let Some(pdf) = view.pdf.as_mut() else {
        return Vec::new();
    };
    if !pdf.set_zoom(zoom) {
        return Vec::new();
    }
    let effects = request_pdf_pages(view, DocHost::Tab(id), path, false);
    state.dirty = true;
    effects
}

pub(super) fn active_tab_pdf_action(state: &mut AppState, action: Action) -> Vec<Effect> {
    let id = state.tabs.active_id();
    let rows = host_rows(state, DocHost::Tab(id));
    let Some((view, Some(path))) = host_parts(state, DocHost::Tab(id)) else {
        return Vec::new();
    };
    if view.mode != ViewMode::Page {
        return Vec::new();
    }
    let Some(pdf) = view.pdf.as_mut() else {
        return Vec::new();
    };
    let (changed, request_pages) = match action {
        Action::DocZoomIn => (pdf.zoom_in(), true),
        Action::DocZoomOut => (pdf.zoom_out(), true),
        Action::DocZoomFit => (pdf.cycle_fit(), true),
        Action::DocRotate => {
            pdf.rotate_cw();
            (true, true)
        }
        Action::ScrollDown => (pdf.scroll_by_pt(PDF_SCROLL_STEP), false),
        Action::ScrollUp => (pdf.scroll_by_pt(-PDF_SCROLL_STEP), false),
        Action::HalfPageDown => {
            let (_, vp_h) = pdf.viewport_pt();
            let half = (vp_h * 0.5).max(PDF_SCROLL_STEP);
            (pdf.scroll_by_pt(half), false)
        }
        Action::HalfPageUp => {
            let (_, vp_h) = pdf.viewport_pt();
            let half = (vp_h * 0.5).max(PDF_SCROLL_STEP);
            (pdf.scroll_by_pt(-half), false)
        }
        Action::PageDown => {
            let (_, vp_h) = pdf.viewport_pt();
            let full = (vp_h * 0.9).max(PDF_SCROLL_STEP);
            (pdf.scroll_by_pt(full), false)
        }
        Action::PageUp => {
            let (_, vp_h) = pdf.viewport_pt();
            let full = (vp_h * 0.9).max(PDF_SCROLL_STEP);
            (pdf.scroll_by_pt(-full), false)
        }
        Action::ScrollTop => {
            let prev = pdf.current_page;
            let moved = pdf.scroll_top();
            let page_changed = pdf.current_page != prev;
            if page_changed {
                let target = pdf.current_page + 1;
                let _ = view.go_to_page(target, rows);
            }
            (moved, page_changed)
        }
        Action::ScrollBottom => {
            let prev = pdf.current_page;
            let moved = pdf.scroll_bottom();
            let page_changed = pdf.current_page != prev;
            if page_changed {
                let target = pdf.current_page + 1;
                let _ = view.go_to_page(target, rows);
            }
            (moved, page_changed)
        }
        _ => (false, false),
    };
    let effects = if request_pages {
        request_pdf_pages(view, DocHost::Tab(id), path, false)
    } else {
        Vec::new()
    };
    if changed || !effects.is_empty() {
        state.dirty = true;
    }
    effects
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
