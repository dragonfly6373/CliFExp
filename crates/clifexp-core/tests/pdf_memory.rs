use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use clifexp_core::event::{AppEvent, CancelToken, Effect, EffectHandler};
use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
use clifexp_core::pdf_raster::PdfRasterHandler;
use clifexp_core::state::{
    Action, AppState, DocHost, DocWindowId, PdfContentsMode, PdfViewState, PdfZoom, TabId, TabKind, ViewMode,
    update,
};
use clifexp_platform::meta::{Entry, EntryKind};
use clifexp_platform::vfs::VfsRegistry;
use clifexp_render::pdf::{PageRenderResult, PageRotation, PageSize, PdfRaster, PdfRasterDoc, RenderedPage};

const PAGE_PT: f32 = 100.0;

struct FakeDoc {
    sizes: Vec<PageSize>,
}

impl PdfRasterDoc for FakeDoc {
    fn page_count(&self) -> usize {
        self.sizes.len()
    }

    fn page_sizes(&self) -> &[PageSize] {
        &self.sizes
    }

    fn render(&mut self, page: usize, scale: f32, _rotation: PageRotation) -> PageRenderResult {
        let size = self.sizes[page];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let width = (size.width_pt * scale).ceil().max(1.0) as u32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let height = (size.height_pt * scale).ceil().max(1.0) as u32;
        PageRenderResult::Rendered(RenderedPage {
            width,
            height,
            rgba: vec![255; width as usize * height as usize * 4],
        })
    }
}

struct FakeRaster;

impl PdfRaster for FakeRaster {
    fn open(&self, bytes: Arc<Vec<u8>>) -> Result<Box<dyn PdfRasterDoc>, String> {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let pages: usize = text
            .split("pages=")
            .nth(1)
            .and_then(|rest| rest.trim().parse().ok())
            .unwrap_or(1);
        Ok(Box::new(FakeDoc {
            sizes: vec![
                PageSize {
                    width_pt: PAGE_PT,
                    height_pt: PAGE_PT,
                };
                pages
            ],
        }))
    }
}

fn entry(path: &std::path::Path) -> Entry {
    Entry {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        path: path.to_path_buf(),
        kind: EntryKind::File,
        size: Some(32),
        mtime: None,
        perms: None,
        is_hidden: false,
        link_target: None,
        error: None,
    }
}

fn viewport(id: DocWindowId, width: u32, height: u32) -> AppEvent {
    AppEvent::DocWindowPdfViewport {
        id,
        width_centipt: width * 100,
        height_centipt: height * 100,
        pixels_per_point_milli: 1000,
        max_texture_side: 2048,
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn scroll_event(id: DocWindowId, y: f32) -> AppEvent {
    AppEvent::DocWindowPdfScroll {
        id,
        scroll_y_centipt: (y * 100.0) as u32,
    }
}

fn limit_view(pdf: &mut PdfViewState, side: u32) {
    pdf.set_texture_limit(side);
}

struct Rig {
    state: AppState,
    handler: PdfRasterHandler,
    tx: crossbeam_channel::Sender<AppEvent>,
    rx: crossbeam_channel::Receiver<AppEvent>,
    delivered: Vec<(Weak<PageRenderResult>, usize)>,
    windows: Vec<DocWindowId>,
    tabs: Vec<TabId>,
    _dir: tempfile::TempDir,
}

impl Rig {
    fn new(docs: &[usize], budget: usize) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut entries = Vec::new();
        for (index, pages) in docs.iter().enumerate() {
            let path = root.join(format!("doc{index}.pdf"));
            std::fs::write(&path, format!("%PDF-1.5 pages={pages}")).unwrap();
            entries.push(entry(&path));
        }
        let mut state = AppState::new(root);
        state.windows_supported = true;
        state.explorer.entries = entries;
        let (tx, rx) = crossbeam_channel::unbounded();
        let handler =
            PdfRasterHandler::with_backend(Arc::new(VfsRegistry::with_local()), Arc::new(FakeRaster), budget);
        let mut rig = Self {
            state,
            handler,
            tx,
            rx,
            delivered: Vec::new(),
            windows: Vec::new(),
            tabs: Vec::new(),
            _dir: dir,
        };
        for index in 0..docs.len() {
            rig.state.explorer.cursor = index;
            let effects = update(
                &mut rig.state,
                AppEvent::Key(KeyInput::new(KeyCode::Enter, KeyModifiers::NONE)),
            );
            let id = effects
                .iter()
                .find_map(|effect| match effect {
                    Effect::OpenPdfRaster {
                        host: DocHost::Window(id),
                        ..
                    } => Some(*id),
                    _ => None,
                })
                .expect("a PDF window opens");
            rig.windows.push(id);
            rig.run(effects);
        }
        rig
    }

    fn tabs(docs: &[usize], budget: usize) -> Self {
        let mut rig = Self::new(&[], budget);
        rig.state.windows_supported = false;
        rig.state.viewport_size = (100, 30);
        for (index, pages) in docs.iter().enumerate() {
            let path = rig
                ._dir
                .path()
                .canonicalize()
                .unwrap()
                .join(format!("tab{index}.pdf"));
            std::fs::write(&path, format!("%PDF-1.5 pages={pages}")).unwrap();
            rig.dispatch(AppEvent::OpenTab {
                path,
                canonical: None,
            });
            let id = rig.state.tabs.active_id();
            rig.tabs.push(id);
            rig.dispatch(AppEvent::SetDocView {
                host: Some(DocHost::Tab(id)),
                mode: ViewMode::Page,
            });
            rig.dispatch(AppEvent::DocTabPdfViewport {
                id,
                width_centipt: 30_000,
                height_centipt: 30_000,
                pixels_per_point_milli: 1000,
            });
        }
        rig
    }

    fn tab_pdf(&self, id: TabId) -> &PdfViewState {
        match &self.state.tabs.get(id).expect("tab").kind {
            TabKind::Document(doc) => doc.view.pdf.as_deref().expect("pdf view"),
            _ => panic!("not a document tab"),
        }
    }

    fn run(&mut self, effects: Vec<Effect>) {
        let mut queue: VecDeque<AppEvent> = VecDeque::new();
        let mut pending = VecDeque::from(effects);
        loop {
            while let Some(effect) = pending.pop_front() {
                if self.handler.handle(&effect, &CancelToken::new(), &self.tx) {
                    while let Ok(event) = self.rx.try_recv() {
                        queue.push_back(event);
                    }
                }
            }
            let Some(event) = queue.pop_front() else {
                break;
            };
            self.record(&event);
            pending.extend(update(&mut self.state, event));
        }
    }

    fn record(&mut self, event: &AppEvent) {
        if let AppEvent::PdfPageRendered { result, .. } = event {
            let weak = Arc::downgrade(result);
            if !self.delivered.iter().any(|(known, _)| Weak::ptr_eq(known, &weak)) {
                self.delivered.push((weak, result.byte_len()));
            }
        }
    }

    fn send(&mut self, event: AppEvent) -> Vec<Effect> {
        update(&mut self.state, event)
    }

    fn dispatch(&mut self, event: AppEvent) {
        let effects = self.send(event);
        self.run(effects);
    }

    fn live_bytes(&mut self) -> usize {
        self.delivered.retain(|(weak, _)| weak.strong_count() > 0);
        self.delivered.iter().map(|(_, bytes)| *bytes).sum()
    }

    fn largest_bitmap(&self) -> usize {
        self.delivered.iter().map(|(_, bytes)| *bytes).max().unwrap_or(0)
    }

    fn pdf(&self, id: DocWindowId) -> &PdfViewState {
        self.state
            .windows
            .get(id)
            .and_then(|window| window.view.pdf.as_deref())
            .expect("pdf view")
    }

    fn held_by_views(&self) -> usize {
        let mut seen: Vec<*const PageRenderResult> = Vec::new();
        let mut total = 0;
        for &id in &self.windows {
            if self.state.windows.get(id).is_none() {
                continue;
            }
            let pdf = self.pdf(id);
            let pages = pdf.rendered_pages.values().map(|cached| &cached.result);
            for result in pages.chain(pdf.thumbnails.values()) {
                let ptr = Arc::as_ptr(result);
                if !seen.contains(&ptr) {
                    seen.push(ptr);
                    total += result.byte_len();
                }
            }
        }
        total
    }

    fn open_view(&mut self, id: DocWindowId, zoom: PdfZoom, width: u32, height: u32) {
        self.dispatch(viewport(id, width, height));
        self.dispatch(AppEvent::DocWindowPdfZoom { id, zoom });
    }

    fn scroll_to(&mut self, id: DocWindowId, y: f32) {
        self.dispatch(scroll_event(id, y));
    }

    fn renders(&self) -> u64 {
        self.handler.cache().lock().unwrap().stats().renders
    }
}

fn visible_pages_present(rig: &Rig, id: DocWindowId) -> bool {
    let pdf = rig.pdf(id);
    let Some((first, last)) = pdf.visible_range() else {
        return true;
    };
    (first..=last).all(|page| pdf.rendered_pages.contains_key(&page))
}

fn scroll_full_document(rig: &mut Rig, id: DocWindowId, step: f32, budget: usize) {
    let total = rig.pdf(id).max_scroll_y();
    let mut y = 0.0;
    while y <= total {
        rig.scroll_to(id, y);
        let live = rig.live_bytes();
        assert!(live <= budget, "live {live} > budget {budget} at scroll {y}");
        assert!(
            visible_pages_present(rig, id),
            "visible page missing at scroll {y}"
        );
        y += step;
    }
    while y > 0.0 {
        rig.scroll_to(id, y);
        let live = rig.live_bytes();
        assert!(live <= budget, "live {live} > budget {budget} back at scroll {y}");
        y -= step;
    }
}

#[test]
fn long_scroll_at_high_zoom_keeps_live_bytes_within_the_budget() {
    let budget = 3_840_000;
    let mut rig = Rig::new(&[60], budget);
    let id = rig.windows[0];
    rig.open_view(id, PdfZoom::Percent(400), 600, 400);
    scroll_full_document(&mut rig, id, 150.0, budget);
    assert!(rig.largest_bitmap() <= budget / 4);
}

#[test]
fn a_page_larger_than_a_quarter_of_the_budget_is_rendered_smaller_and_not_requested_again() {
    let budget = 640_000;
    let mut rig = Rig::new(&[40], budget);
    let id = rig.windows[0];
    rig.open_view(id, PdfZoom::Percent(400), 600, 400);
    assert!(
        rig.largest_bitmap() <= budget / 4,
        "bitmap {}",
        rig.largest_bitmap()
    );
    assert!(rig.pdf(id).missing_page_requests().is_empty());
    let renders = rig.renders();
    rig.dispatch(viewport(id, 600, 400));
    rig.dispatch(AppEvent::DocWindowPdfZoom {
        id,
        zoom: PdfZoom::Percent(400),
    });
    rig.scroll_to(id, 0.0);
    assert_eq!(rig.renders(), renders);
    scroll_full_document(&mut rig, id, 150.0, budget);
    assert!(rig.pdf(id).missing_page_requests().is_empty());
}

#[test]
fn several_windows_together_stay_within_the_budget() {
    let budget = 3_000_000;
    let mut rig = Rig::new(&[30, 30, 30], budget);
    let ids = rig.windows.clone();
    for &id in &ids {
        rig.open_view(id, PdfZoom::Percent(200), 600, 300);
    }
    for round in 0..3 {
        for &id in &ids {
            let total = rig.pdf(id).max_scroll_y();
            let mut y = 0.0;
            while y <= total {
                rig.scroll_to(id, y);
                let live = rig.live_bytes();
                assert!(live <= budget, "round {round}: live {live} > budget {budget}");
                y += 120.0;
            }
        }
    }
    for &id in &ids {
        assert!(visible_pages_present(&rig, id));
    }
}

#[test]
fn a_document_with_many_thumbnails_keeps_only_those_near_the_visible_range() {
    let budget = 6_000_000;
    let mut rig = Rig::new(&[300], budget);
    let id = rig.windows[0];
    rig.open_view(id, PdfZoom::FitWidth, 600, 400);
    rig.dispatch(AppEvent::DocWindowPdfContentsMode {
        id,
        mode: PdfContentsMode::Thumbnails,
    });
    let mut start = 0;
    let mut last_start = 0;
    while start < 290 {
        last_start = start;
        rig.dispatch(AppEvent::DocWindowPdfThumbsVisible {
            id,
            start,
            end: start + 10,
        });
        assert!(
            rig.pdf(id).thumbnails.len() <= 10 + 2 * 4,
            "{} thumbnails held at {start}",
            rig.pdf(id).thumbnails.len()
        );
        let live = rig.live_bytes();
        assert!(live <= budget, "live {live} > budget {budget} at thumbs {start}");
        start += 8;
    }
    for page in last_start..last_start + 10 {
        assert!(rig.pdf(id).thumbnails.contains_key(&page));
    }
}

#[test]
fn visible_pages_survive_budget_pressure_and_nothing_else_is_kept() {
    let budget = 100_000;
    let mut rig = Rig::new(&[20, 20, 20], budget);
    let ids = rig.windows.clone();
    for &id in &ids {
        rig.open_view(id, PdfZoom::Percent(400), 600, 400);
    }
    for round in 0..2 {
        for &id in &ids {
            let total = rig.pdf(id).max_scroll_y();
            let mut y = 0.0;
            while y <= total {
                rig.scroll_to(id, y);
                assert!(
                    visible_pages_present(&rig, id),
                    "round {round}: visible page dropped"
                );
                y += 200.0;
            }
        }
    }
    for &id in &ids {
        rig.scroll_to(id, 0.0);
        rig.scroll_to(id, 1000.0);
    }
    let held = rig.held_by_views();
    let live = rig.live_bytes();
    assert!(held > budget, "the views alone must exceed the budget: {held}");
    assert!(live <= held, "live {live} held {held}");
    for &id in &ids {
        assert!(visible_pages_present(&rig, id));
    }
}

#[test]
fn scrolling_back_and_forth_within_the_prefetch_band_neither_rerenders_nor_blanks_pages() {
    let budget = 3_840_000;
    let mut rig = Rig::new(&[40], budget);
    let id = rig.windows[0];
    rig.open_view(id, PdfZoom::Percent(400), 600, 400);
    for y in [4000.0, 4200.0, 4416.0, 4300.0] {
        rig.scroll_to(id, y);
    }
    let renders = rig.renders();
    for round in 0..20 {
        for y in [4416.0, 4300.0, 4200.0, 4300.0] {
            let effects = rig.send(scroll_event(id, y));
            assert!(
                visible_pages_present(&rig, id),
                "round {round}: blank page at {y} before the render lands"
            );
            rig.run(effects);
        }
    }
    assert_eq!(rig.renders(), renders);
}

#[test]
fn a_zoom_change_keeps_showing_the_old_bitmap_until_the_new_one_arrives() {
    let budget = 3_840_000;
    let mut rig = Rig::new(&[10], budget);
    let id = rig.windows[0];
    rig.open_view(id, PdfZoom::Percent(200), 600, 400);
    let before: Vec<usize> = rig.pdf(id).rendered_pages.keys().copied().collect();
    assert!(!before.is_empty());
    let effects = rig.send(AppEvent::DocWindowPdfZoom {
        id,
        zoom: PdfZoom::Percent(300),
    });
    assert!(!effects.is_empty());
    for page in &before {
        assert!(rig.pdf(id).rendered_pages.contains_key(page));
    }
    rig.run(effects);
    for page in &before {
        assert_eq!(rig.pdf(id).rendered_pages[page].scale_milli, 3000);
    }
}

#[test]
fn a_texture_limit_caps_the_raster_scale_without_changing_the_page_layout() {
    let mut view = PdfViewState::new();
    view.page_sizes = vec![clifexp_core::pdf_raster::PageSizePt::from_pt(1000.0, 1000.0)];
    view.loading = false;
    view.set_viewport(120_000, 120_000, 2000);
    view.zoom = PdfZoom::Percent(400);
    let layout_before = view.layout();
    for side in [2048_u32, 4096] {
        limit_view(&mut view, side);
        let scale = view.raster_scale_milli(0).unwrap();
        let pixels = scale;
        assert!(pixels <= side, "{pixels}px on a {side}px limit");
        assert!(pixels + 8 >= side, "{pixels}px is far below {side}");
        assert_eq!(view.layout(), layout_before);
    }
    limit_view(&mut view, 2048);
    let capped = view.raster_scale_milli(0).unwrap();
    let req = view.page_req.next();
    let bitmap = Arc::new(PageRenderResult::Rendered(RenderedPage {
        width: 1,
        height: 1,
        rgba: vec![255; 4],
    }));
    assert!(view.accept_page(req, 0, capped, PageRotation::Deg0, false, bitmap));
    assert!(view.missing_page_requests().is_empty());
}

#[test]
fn the_tui_budget_bounds_a_single_page_view_while_paging_through_a_document() {
    let budget = 600_000;
    let mut view = PdfViewState::new_single_page();
    view.page_sizes = vec![clifexp_core::pdf_raster::PageSizePt::from_pt(PAGE_PT, PAGE_PT); 50];
    view.loading = false;
    view.set_viewport(30_000, 30_000, 1000);
    view.zoom = PdfZoom::Percent(300);
    let handler =
        PdfRasterHandler::with_backend(Arc::new(VfsRegistry::with_local()), Arc::new(FakeRaster), budget);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tui.pdf");
    std::fs::write(&file, "%PDF-1.5 pages=50").unwrap();
    let vpath = clifexp_platform::vfs::VPath::local(&file);
    let (tx, rx) = crossbeam_channel::unbounded();
    let mut delivered: Vec<(Weak<PageRenderResult>, usize)> = Vec::new();
    for page in 1..=50 {
        let _ = view.go_to_page(page);
        let requests = view.missing_page_requests();
        let page_req = view.page_req.next();
        assert!(handler.handle(
            &Effect::RenderPdfPages {
                host: DocHost::Window(DocWindowId::default()),
                req: page_req,
                path: vpath.clone(),
                requests,
                clear_cache: false,
            },
            &CancelToken::new(),
            &tx,
        ));
        while let Ok(AppEvent::PdfPageRendered {
            req,
            page,
            scale_milli,
            rotation,
            thumbnail,
            result,
            ..
        }) = rx.try_recv()
        {
            let weak = Arc::downgrade(&result);
            if !delivered.iter().any(|(known, _)| Weak::ptr_eq(known, &weak)) {
                delivered.push((weak, result.byte_len()));
            }
            let _ = view.accept_page(req, page, scale_milli, rotation, thumbnail, result);
        }
        delivered.retain(|(weak, _)| weak.strong_count() > 0);
        let live: usize = delivered.iter().map(|(_, bytes)| *bytes).sum();
        assert!(live <= budget, "live {live} > budget {budget} at page {page}");
        assert!(view.rendered_pages.contains_key(&view.current_page));
    }
}

fn pressure_budget_windows(budget: usize) -> Rig {
    let mut rig = Rig::new(&[10, 10, 10], budget);
    let ids = rig.windows.clone();
    for &id in &ids {
        rig.open_view(id, PdfZoom::Percent(400), 600, 300);
        rig.scroll_to(id, 1000.0);
    }
    rig
}

#[test]
fn closing_windows_that_held_the_cache_over_budget_frees_it_without_another_pdf_request() {
    let budget = 200_000;
    let mut rig = pressure_budget_windows(budget);
    let ids = rig.windows.clone();
    assert!(
        rig.held_by_views() > budget,
        "the views alone must exceed the budget"
    );
    for id in ids {
        let effects = rig.send(AppEvent::DocWindowClosed(id));
        assert!(
            effects
                .iter()
                .all(|effect| !matches!(effect, Effect::RenderPdfPages { .. }))
        );
        rig.run(effects);
    }
    let live = rig.live_bytes();
    assert!(
        live <= budget,
        "live {live} > budget {budget} after every window closed"
    );
}

#[test]
fn closing_tui_tabs_by_event_and_by_action_frees_the_cache_without_another_pdf_request() {
    let budget = 60_000;
    let mut rig = Rig::tabs(&[10, 10, 10], budget);
    let tabs = rig.tabs.clone();
    for &id in &tabs {
        assert!(!rig.tab_pdf(id).rendered_pages.is_empty());
    }
    let held: usize = tabs
        .iter()
        .flat_map(|&id| {
            rig.tab_pdf(id)
                .rendered_pages
                .values()
                .map(|cached| cached.result.byte_len())
        })
        .sum();
    assert!(held > budget, "the tabs alone must exceed the budget: {held}");
    rig.dispatch(AppEvent::CloseTab { id: tabs[0] });
    rig.dispatch(AppEvent::SelectTab(tabs[1]));
    rig.dispatch(AppEvent::Action(Action::CloseTab));
    rig.dispatch(AppEvent::SelectTab(tabs[2]));
    rig.dispatch(AppEvent::Action(Action::CloseTab));
    assert_eq!(rig.state.tabs.len(), 1);
    let live = rig.live_bytes();
    assert!(
        live <= budget,
        "live {live} > budget {budget} after every tab closed"
    );
}

#[test]
fn a_scroll_that_only_prunes_pages_still_trims_the_cache() {
    let budget = 200_000;
    let mut rig = Rig::new(&[10, 10], budget);
    let (first, second) = (rig.windows[0], rig.windows[1]);
    rig.open_view(second, PdfZoom::Percent(400), 600, 300);
    rig.scroll_to(second, 3884.0);
    rig.open_view(first, PdfZoom::Percent(400), 600, 300);
    rig.scroll_to(first, 3358.0);
    assert!(
        rig.held_by_views() > budget,
        "the views alone must exceed the budget"
    );
    let effects = rig.send(scroll_event(first, 3884.0));
    assert!(
        effects
            .iter()
            .all(|effect| !matches!(effect, Effect::RenderPdfPages { .. })),
        "the last scroll must need no new page"
    );
    rig.run(effects);
    let held = rig.held_by_views();
    let live = rig.live_bytes();
    assert!(held <= budget, "the views alone must fit after the prune: {held}");
    assert!(live <= budget, "live {live} > budget {budget}");
}

#[test]
fn a_page_delivered_to_a_view_closed_meanwhile_does_not_leave_the_cache_over_budget() {
    let budget = 200_000;
    let mut rig = Rig::new(&[10, 10], budget);
    let (first, second) = (rig.windows[0], rig.windows[1]);
    rig.open_view(second, PdfZoom::Percent(400), 600, 300);
    rig.scroll_to(second, 3884.0);
    rig.open_view(first, PdfZoom::Percent(400), 600, 300);
    rig.scroll_to(first, 3358.0);
    let effects = rig.send(scroll_event(first, 500.0));
    for effect in &effects {
        let _ = rig.handler.handle(effect, &CancelToken::new(), &rig.tx);
    }
    let mut late = Vec::new();
    while let Ok(event) = rig.rx.try_recv() {
        late.push(event);
    }
    for event in &late {
        rig.record(event);
    }
    assert!(!late.is_empty());
    let close = rig.send(AppEvent::DocWindowClosed(first));
    rig.run(close);
    for event in late {
        let effects = rig.send(event);
        rig.run(effects);
    }
    let live = rig.live_bytes();
    assert!(live <= budget, "live {live} > budget {budget}");
}
