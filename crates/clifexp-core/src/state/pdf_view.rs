use std::collections::BTreeMap;
use std::sync::Arc;

use clifexp_render::pdf::{MAX_RASTER_DIM, PageRenderResult, PageRotation, PdfOutlineItem};

use crate::pdf_raster::{
    DESKTOP_PDF_CACHE_BYTES, PDF_DEFAULT_TEXTURE_SIDE, PDF_PAGE_BUDGET_DIVISOR, PageSizePt, PdfDocumentInfo,
    PdfPageRequest, RasterLimits, TUI_PDF_CACHE_BYTES, clamped_scale_milli,
};
use crate::state::req::{ReqId, ReqSlot};

/// Minimum explicit PDF zoom percentage.
pub const PDF_ZOOM_MIN: u16 = 25;

/// Maximum explicit PDF zoom percentage.
pub const PDF_ZOOM_MAX: u16 = 400;

/// Ordered zoom percentage steps for `+` / `-` in PDF Page view.
pub const PDF_ZOOM_STEPS: &[u16] = &[25, 33, 50, 67, 75, 100, 125, 150, 200, 250, 300, 400];

/// Vertical gap between consecutive pages in continuous scroll, in logical points.
pub const PDF_PAGE_GAP: f32 = 16.0;

/// Canvas padding around the pages in continuous scroll, in logical points.
pub const PDF_CANVAS_PAD: f32 = 20.0;

/// Vertical scroll step for `j` / `k` in PDF Page view, in logical points.
pub const PDF_SCROLL_STEP: f32 = 48.0;

/// Default canvas viewport size in centipoints before the window reports its real size.
pub const DEFAULT_PDF_VIEWPORT_CENTIPT: (u32, u32) = (86_000, 62_000);

/// Pages kept beside the visible ones, equal to the prefetch distance.
pub const PDF_PREFETCH_PAGES: usize = 1;

/// Thumbnails kept beside the visible thumbnail range.
pub const PDF_THUMB_KEEP_MARGIN: usize = 4;

const DEFAULT_THUMB_RANGE: (usize, usize) = (0, 10);
const MIN_TEXTURE_SIDE: u32 = 256;

/// Zoom mode of a PDF document in Page view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PdfZoom {
    /// Fit the page width inside the canvas (desktop default).
    #[default]
    FitWidth,
    /// Fit the full page inside the canvas.
    FitPage,
    /// Explicit zoom percentage, clamped to `25..=400`.
    Percent(u16),
}

impl PdfZoom {
    /// Creates an explicit percentage zoom clamped to [`PDF_ZOOM_MIN`]..=[`PDF_ZOOM_MAX`].
    #[must_use]
    pub const fn percent(value: u16) -> Self {
        if value < PDF_ZOOM_MIN {
            Self::Percent(PDF_ZOOM_MIN)
        } else if value > PDF_ZOOM_MAX {
            Self::Percent(PDF_ZOOM_MAX)
        } else {
            Self::Percent(value)
        }
    }

    /// Next zoom step above `current_percent`.
    #[must_use]
    pub fn zoom_in(current_percent: u16) -> Self {
        let next = PDF_ZOOM_STEPS
            .iter()
            .copied()
            .find(|&step| step > current_percent)
            .unwrap_or(PDF_ZOOM_MAX);
        Self::Percent(next)
    }

    /// Previous zoom step below `current_percent`.
    #[must_use]
    pub fn zoom_out(current_percent: u16) -> Self {
        let prev = PDF_ZOOM_STEPS
            .iter()
            .rev()
            .copied()
            .find(|&step| step < current_percent)
            .unwrap_or(PDF_ZOOM_MIN);
        Self::Percent(prev)
    }

    /// Cycles between Fit Width and Fit Page (`0` shortcut).
    #[must_use]
    pub const fn cycle_fit(self) -> Self {
        match self {
            Self::FitWidth => Self::FitPage,
            Self::FitPage | Self::Percent(_) => Self::FitWidth,
        }
    }

    /// Logical scale factor (logical points per PDF point) for `rotated` inside `(vp_w, vp_h)`.
    #[must_use]
    pub fn scale_for(self, rotated: PageSizePt, vp_w: f32, vp_h: f32) -> f32 {
        let avail_w = (vp_w - 2.0 * PDF_CANVAS_PAD).max(64.0);
        let avail_h = (vp_h - 2.0 * PDF_CANVAS_PAD).max(64.0);
        let w = rotated.width_pt().max(1.0);
        let h = rotated.height_pt().max(1.0);
        let raw = match self {
            Self::FitWidth => avail_w / w,
            Self::FitPage => (avail_w / w).min(avail_h / h),
            Self::Percent(pct) => f32::from(pct) / 100.0,
        };
        raw.clamp(f32::from(PDF_ZOOM_MIN) / 100.0, f32::from(PDF_ZOOM_MAX) / 100.0)
    }

    /// Human-readable zoom label for the header dropdown and footer.
    #[must_use]
    pub fn label(self, effective_percent: u16) -> String {
        match self {
            Self::FitWidth => format!("Fit Width ({effective_percent}%)"),
            Self::FitPage => format!("Fit Page ({effective_percent}%)"),
            Self::Percent(pct) => format!("{pct}%"),
        }
    }

    /// Short mode label for the zoom dropdown button.
    #[must_use]
    pub fn short_label(self) -> String {
        match self {
            Self::FitWidth => "Fit Width".to_owned(),
            Self::FitPage => "Fit Page".to_owned(),
            Self::Percent(pct) => format!("{pct}%"),
        }
    }
}

/// Which tab is active in the PDF `CONTENTS` side panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PdfContentsMode {
    /// Show the PDF outline when present, otherwise page thumbnails.
    #[default]
    Auto,
    /// Show the PDF outline.
    Outline,
    /// Show page thumbnails.
    Thumbnails,
}

/// Computed logical geometry of one page in the continuous vertical stack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageLayout {
    /// Zero-based page index.
    pub page: usize,
    /// Top Y coordinate in logical points from the top of the document canvas.
    pub top: f32,
    /// Display width in logical points.
    pub width: f32,
    /// Display height in logical points.
    pub height: f32,
    /// Logical scale factor (logical points per PDF point).
    pub scale: f32,
}

/// Cached raster result kept by a single open PDF host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedPdfPage {
    /// Raster scale in thousandths of 1×.
    pub scale_milli: u32,
    /// Rotation applied when rendered.
    pub rotation: PageRotation,
    /// Rendered RGBA bitmap or failure placeholder.
    pub result: Arc<PageRenderResult>,
}

/// State of a PDF document's Page view inside a document host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfViewState {
    /// Page sizes in PDF points (hundredths of a point).
    pub page_sizes: Vec<PageSizePt>,
    /// PDF `/Outlines` entries extracted with `lopdf`.
    pub outline: Vec<PdfOutlineItem>,
    /// Whether `OpenPdfRaster` is in flight.
    pub loading: bool,
    /// Raster open error, if any.
    pub error: Option<String>,
    /// Request slot for opening the PDF raster document.
    pub open_req: ReqSlot,
    /// Request slot for full-page raster batches.
    pub page_req: ReqSlot,
    /// Request slot for thumbnail raster batches.
    pub thumb_req: ReqSlot,
    /// Active zoom mode.
    pub zoom: PdfZoom,
    /// Clockwise page rotation.
    pub rotation: PageRotation,
    /// Zero-based current page index shown in the footer.
    pub current_page: usize,
    /// Vertical scroll offset in centipoints.
    pub scroll_y_centipt: u32,
    /// Last reported canvas viewport size `(width, height)` in centipoints.
    pub viewport_centipt: (u32, u32),
    /// Last reported display `pixels_per_point` in thousandths (1000 = 1.0).
    pub pixels_per_point_milli: u32,
    /// Active `CONTENTS` panel mode.
    pub contents_mode: PdfContentsMode,
    /// Rendered full pages currently held by this window, keyed by 0-based page index.
    pub rendered_pages: BTreeMap<usize, CachedPdfPage>,
    /// Rendered page thumbnails currently held by this window, keyed by 0-based page index.
    pub thumbnails: BTreeMap<usize, Arc<PageRenderResult>>,
    /// Last visible thumbnail range `(start, end)` reported by the UI.
    pub thumb_range: Option<(usize, usize)>,
    #[doc = "Incremented whenever core updates `scroll_y_centipt` programmatically."]
    pub scroll_revision: u64,
    #[doc = "Whether this host shows one page at a time (TUI) instead of continuous scroll."]
    pub single_page: bool,
    #[doc = "Largest raster side in pixels the renderer accepts as a texture, as reported by the UI."]
    pub max_texture_side: u32,
    #[doc = "Largest raster of one page in bytes: a quarter of the worker cache budget."]
    pub max_page_bytes: usize,
    #[doc = "Set when a bitmap left this view since the last [`PdfViewState::take_released`]."]
    released: bool,
}

impl Default for PdfViewState {
    fn default() -> Self {
        Self::new()
    }
}

impl PdfViewState {
    /// Creates an empty loading PDF Page view state.
    #[must_use]
    pub fn new() -> Self {
        Self {
            page_sizes: Vec::new(),
            outline: Vec::new(),
            loading: true,
            error: None,
            open_req: ReqSlot::new(),
            page_req: ReqSlot::new(),
            thumb_req: ReqSlot::new(),
            zoom: PdfZoom::FitWidth,
            rotation: PageRotation::Deg0,
            current_page: 0,
            scroll_y_centipt: 0,
            viewport_centipt: DEFAULT_PDF_VIEWPORT_CENTIPT,
            pixels_per_point_milli: 1000,
            contents_mode: PdfContentsMode::Auto,
            rendered_pages: BTreeMap::new(),
            thumbnails: BTreeMap::new(),
            thumb_range: None,
            scroll_revision: 0,
            single_page: false,
            max_texture_side: PDF_DEFAULT_TEXTURE_SIDE,
            max_page_bytes: DESKTOP_PDF_CACHE_BYTES / PDF_PAGE_BUDGET_DIVISOR,
            released: false,
        }
    }

    #[doc = "Creates a single-page loading PDF Page view state fitted to the tab."]
    #[must_use]
    pub fn new_single_page() -> Self {
        Self {
            zoom: PdfZoom::FitPage,
            single_page: true,
            max_texture_side: MAX_RASTER_DIM,
            max_page_bytes: TUI_PDF_CACHE_BYTES / PDF_PAGE_BUDGET_DIVISOR,
            ..Self::new()
        }
    }

    #[doc = "Normalizes raw viewport centipoints and pixels-per-point into valid bounds."]
    #[must_use]
    pub const fn normalize_viewport(
        width_centipt: u32,
        height_centipt: u32,
        ppp_milli: u32,
    ) -> (u32, u32, u32) {
        let width = if width_centipt < 6_400 {
            6_400
        } else {
            width_centipt
        };
        let height = if height_centipt < 6_400 {
            6_400
        } else {
            height_centipt
        };
        let ppp = if ppp_milli < 500 {
            500
        } else if ppp_milli > 8_000 {
            8_000
        } else {
            ppp_milli
        };
        (width, height, ppp)
    }

    #[doc = "Logical scale factor for a rotated page inside the current viewport."]
    #[must_use]
    pub fn page_scale(&self, rotated: PageSizePt) -> f32 {
        let (vp_w, vp_h) = self.viewport_pt();
        if !self.single_page {
            return self.zoom.scale_for(rotated, vp_w, vp_h);
        }
        let avail_w = vp_w.max(1.0);
        let avail_h = vp_h.max(1.0);
        let w = rotated.width_pt().max(1.0);
        let h = rotated.height_pt().max(1.0);
        match self.zoom {
            PdfZoom::FitWidth => (avail_w / w).clamp(0.05, f32::from(PDF_ZOOM_MAX) / 100.0),
            PdfZoom::FitPage => (avail_w / w)
                .min(avail_h / h)
                .clamp(0.05, f32::from(PDF_ZOOM_MAX) / 100.0),
            PdfZoom::Percent(pct) => (f32::from(pct) / 100.0)
                .clamp(f32::from(PDF_ZOOM_MIN) / 100.0, f32::from(PDF_ZOOM_MAX) / 100.0),
        }
    }

    #[doc = "Scaled width and height in logical points of the current page."]
    #[must_use]
    pub fn current_page_size_pt(&self) -> Option<(f32, f32)> {
        let size = self.page_sizes.get(self.current_page).copied()?;
        let rotated = size.rotated(self.rotation);
        let scale = self.page_scale(rotated);
        Some((rotated.width_pt() * scale, rotated.height_pt() * scale))
    }

    /// Number of pages in the opened PDF.
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    /// Canvas viewport size `(width, height)` in logical points.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub const fn viewport_pt(&self) -> (f32, f32) {
        (
            self.viewport_centipt.0 as f32 / 100.0,
            self.viewport_centipt.1 as f32 / 100.0,
        )
    }

    /// Current vertical scroll offset in logical points.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub const fn scroll_y(&self) -> f32 {
        self.scroll_y_centipt as f32 / 100.0
    }

    /// Display pixels per logical point.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub const fn pixels_per_point(&self) -> f32 {
        self.pixels_per_point_milli as f32 / 1000.0
    }

    /// Starts an `OpenPdfRaster` request and returns its request id.
    pub fn begin_open(&mut self, reload: bool) -> ReqId {
        if reload {
            self.rendered_pages.clear();
            self.thumbnails.clear();
            self.error = None;
        }
        self.loading = self.page_sizes.is_empty();
        self.open_req.next()
    }

    /// Applies the result of `OpenPdfRaster`; returns `false` if stale.
    pub fn finish_open(&mut self, req: ReqId, result: Result<PdfDocumentInfo, String>) -> bool {
        if !self.open_req.is_current(req) {
            return false;
        }
        self.loading = false;
        match result {
            Ok(info) => {
                self.page_sizes = info.page_sizes;
                self.outline = info.outline;
                self.error = None;
                if self.page_sizes.is_empty() {
                    self.current_page = 0;
                    self.scroll_y_centipt = 0;
                } else {
                    self.current_page = self.current_page.min(self.page_sizes.len() - 1);
                    if !self.single_page && self.current_page > 0 && self.scroll_y_centipt == 0 {
                        let target = self.current_page + 1;
                        let _ = self.go_to_page(target);
                    } else {
                        let max_y = self.max_scroll_y();
                        self.scroll_y_centipt = to_centipt(self.scroll_y().clamp(0.0, max_y));
                    }
                }
            }
            Err(message) => {
                self.error = Some(message);
            }
        }
        true
    }

    /// Records a rendered page or thumbnail; returns `true` if accepted.
    pub fn accept_page(
        &mut self,
        req: ReqId,
        page: usize,
        scale_milli: u32,
        rotation: PageRotation,
        thumbnail: bool,
        result: Arc<PageRenderResult>,
    ) -> bool {
        if thumbnail {
            if !self.thumb_req.is_current(req) || rotation != self.rotation {
                return false;
            }
            self.released |= self.thumbnails.insert(page, result).is_some();
            self.prune_thumbnails();
            return true;
        }
        if !self.page_req.is_current(req) || rotation != self.rotation {
            return false;
        }
        self.released |= self
            .rendered_pages
            .insert(
                page,
                CachedPdfPage {
                    scale_milli,
                    rotation,
                    result,
                },
            )
            .is_some();
        self.prune_rendered();
        true
    }

    #[doc = "Whether a bitmap was dropped or replaced since the last call; clears the flag."]
    pub fn take_released(&mut self) -> bool {
        std::mem::take(&mut self.released)
    }

    /// Computes vertical page positions, total document height and widest line width in logical points.
    #[must_use]
    pub fn layout(&self) -> (Vec<PageLayout>, f32, f32) {
        if self.page_sizes.is_empty() {
            return (Vec::new(), 0.0, 0.0);
        }
        let (vp_w, vp_h) = self.viewport_pt();
        let mut pages = Vec::with_capacity(self.page_sizes.len());
        let mut y = PDF_CANVAS_PAD;
        let mut max_w = 0.0f32;
        for (index, raw_size) in self.page_sizes.iter().copied().enumerate() {
            let rotated = raw_size.rotated(self.rotation);
            let scale = self.zoom.scale_for(rotated, vp_w, vp_h);
            let width = rotated.width_pt() * scale;
            let height = rotated.height_pt() * scale;
            pages.push(PageLayout {
                page: index,
                top: y,
                width,
                height,
                scale,
            });
            max_w = max_w.max(width);
            y += height;
            if index + 1 < self.page_sizes.len() {
                y += PDF_PAGE_GAP;
            }
        }
        let total_height = y + PDF_CANVAS_PAD;
        let content_width = max_w + 2.0 * PDF_CANVAS_PAD;
        (pages, total_height, content_width)
    }

    #[doc = "Largest vertical scroll offset in logical points."]
    #[must_use]
    pub fn max_scroll_y(&self) -> f32 {
        if self.single_page {
            let Some((_, page_h)) = self.current_page_size_pt() else {
                return 0.0;
            };
            let (_, vp_h) = self.viewport_pt();
            return (page_h - vp_h).max(0.0);
        }
        let (_, total_height, _) = self.layout();
        let (_, vp_h) = self.viewport_pt();
        (total_height - vp_h).max(0.0)
    }

    #[doc = "Effective zoom percentage of the current page."]
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn effective_zoom_percent(&self) -> u16 {
        let Some(size) = self
            .page_sizes
            .get(self.current_page)
            .or_else(|| self.page_sizes.first())
            .copied()
        else {
            return match self.zoom {
                PdfZoom::Percent(pct) => pct,
                PdfZoom::FitWidth | PdfZoom::FitPage => 100,
            };
        };
        let scale = self.page_scale(size.rotated(self.rotation));
        (scale * 100.0).round().clamp(1.0, 1000.0) as u16
    }

    #[doc = "Display zoom label such as Fit Width (108%) or 150%."]
    #[must_use]
    pub fn display_zoom_label(&self) -> String {
        self.zoom.label(self.effective_zoom_percent())
    }

    #[doc = "Inclusive zero-based indices of pages intersecting the current viewport."]
    #[must_use]
    pub fn visible_range(&self) -> Option<(usize, usize)> {
        if self.page_sizes.is_empty() {
            return None;
        }
        if self.single_page {
            let page = self.current_page.min(self.page_sizes.len() - 1);
            return Some((page, page));
        }
        let (pages, _, _) = self.layout();
        let scroll_y = self.scroll_y();
        let (_, vp_h) = self.viewport_pt();
        let bottom = scroll_y + vp_h.max(1.0);
        let first = pages
            .partition_point(|p| p.top + p.height < scroll_y)
            .min(pages.len() - 1);
        let mut last = first;
        for item in &pages[first..] {
            if item.top > bottom {
                break;
            }
            last = item.page;
        }
        Some((first, last))
    }

    #[doc = "Raster scale in thousandths of 1x for page, accounting for `HiDPI` and texture limits."]
    #[must_use]
    pub fn raster_scale_milli(&self, page: usize) -> Option<u32> {
        let size = self.page_sizes.get(page).copied()?;
        let rotated = size.rotated(self.rotation);
        let logical = self.page_scale(rotated);
        let raster = logical * self.pixels_per_point().max(0.5);
        Some(clamped_scale_milli(rotated, raster, self.raster_limits()))
    }

    #[doc = "Pixel side and byte limits every raster of this view must stay within."]
    #[must_use]
    pub fn raster_limits(&self) -> RasterLimits {
        RasterLimits::new(self.max_texture_side, self.max_page_bytes)
    }

    #[doc = "Sets the largest texture side the renderer accepts; returns true when the raster scale may change."]
    pub fn set_texture_limit(&mut self, side: u32) -> bool {
        let side = side.clamp(MIN_TEXTURE_SIDE, MAX_RASTER_DIM);
        if side == self.max_texture_side {
            return false;
        }
        self.max_texture_side = side;
        true
    }

    #[doc = "Thumbnail range the list last reported, or the first screenful before it reports."]
    #[must_use]
    pub fn thumb_window(&self) -> (usize, usize) {
        self.thumb_range.unwrap_or(DEFAULT_THUMB_RANGE)
    }

    #[doc = "Records the visible thumbnail range and drops thumbnails far outside it."]
    pub fn set_thumb_range(&mut self, start: usize, end: usize) {
        self.thumb_range = Some((start, end));
        self.prune_thumbnails();
    }

    #[doc = "Drops thumbnail bitmaps further than the keep margin from the visible thumbnail range."]
    pub fn prune_thumbnails(&mut self) {
        let (start, end) = self.thumb_window();
        let low = start.saturating_sub(PDF_THUMB_KEEP_MARGIN);
        let high = end.saturating_add(PDF_THUMB_KEEP_MARGIN);
        let before = self.thumbnails.len();
        self.thumbnails.retain(|&page, _| page >= low && page < high);
        self.released |= self.thumbnails.len() != before;
    }

    /// Visible pages ±1 that are missing or stale at the current zoom and rotation, visible pages first.
    #[must_use]
    pub fn missing_page_requests(&self) -> Vec<PdfPageRequest> {
        let Some((first, last)) = self.visible_range() else {
            return Vec::new();
        };
        let mut ordered = Vec::with_capacity((last - first) + 3);
        for page in first..=last {
            ordered.push(page);
        }
        for distance in 1..=PDF_PREFETCH_PAGES {
            if last + distance < self.page_sizes.len() {
                ordered.push(last + distance);
            }
            if let Some(prev) = first.checked_sub(distance) {
                ordered.push(prev);
            }
        }
        let mut requests = Vec::new();
        for page in ordered {
            let Some(scale_milli) = self.raster_scale_milli(page) else {
                continue;
            };
            let up_to_date = self
                .rendered_pages
                .get(&page)
                .is_some_and(|cached| cached.scale_milli == scale_milli && cached.rotation == self.rotation);
            if !up_to_date {
                requests.push(PdfPageRequest {
                    page,
                    scale_milli,
                    rotation: self.rotation,
                });
            }
        }
        requests
    }

    /// Drops rendered page bitmaps outside the visible pages and the prefetch band to bound per-window memory.
    pub fn prune_rendered(&mut self) {
        let Some((first, last)) = self.visible_range() else {
            return;
        };
        let low = first.saturating_sub(PDF_PREFETCH_PAGES);
        let high = last.saturating_add(PDF_PREFETCH_PAGES);
        let before = self.rendered_pages.len();
        self.rendered_pages.retain(|&page, _| page >= low && page <= high);
        self.released |= self.rendered_pages.len() != before;
    }

    fn center_anchor(&self) -> Option<(usize, f32)> {
        if self.single_page {
            let (_, page_h) = self.current_page_size_pt()?;
            let (_, vp_h) = self.viewport_pt();
            let frac = if page_h <= vp_h {
                0.5
            } else {
                ((self.scroll_y() + vp_h * 0.5) / page_h.max(1.0)).clamp(0.0, 1.0)
            };
            return Some((self.current_page, frac));
        }
        let (pages, _, _) = self.layout();
        if pages.is_empty() {
            return None;
        }
        let (_, vp_h) = self.viewport_pt();
        let probe = self.scroll_y() + vp_h * 0.5;
        let idx = pages
            .partition_point(|p| p.top + p.height < probe)
            .min(pages.len() - 1);
        let p = pages[idx];
        let frac = ((probe - p.top) / p.height.max(1.0)).clamp(0.0, 1.0);
        Some((p.page, frac))
    }

    fn restore_anchor(&mut self, anchor: Option<(usize, f32)>) {
        let Some((page, frac)) = anchor else {
            return;
        };
        if self.single_page {
            if page >= self.page_sizes.len() {
                return;
            }
            self.current_page = page;
            let Some((_, page_h)) = self.current_page_size_pt() else {
                self.scroll_y_centipt = 0;
                return;
            };
            let (_, vp_h) = self.viewport_pt();
            let max_y = (page_h - vp_h).max(0.0);
            let new_y = (page_h * frac - vp_h * 0.5).clamp(0.0, max_y);
            self.scroll_y_centipt = to_centipt(new_y);
            self.scroll_revision = self.scroll_revision.wrapping_add(1);
            return;
        }
        let (pages, total_height, _) = self.layout();
        let Some(p) = pages.get(page) else {
            return;
        };
        let (_, vp_h) = self.viewport_pt();
        let target_probe = p.top + p.height * frac;
        let max_y = (total_height - vp_h).max(0.0);
        let new_y = (target_probe - vp_h * 0.5).clamp(0.0, max_y);
        self.scroll_y_centipt = to_centipt(new_y);
        self.update_current_page_from_layout(&pages);
        self.scroll_revision = self.scroll_revision.wrapping_add(1);
    }

    fn update_current_page_from_layout(&mut self, pages: &[PageLayout]) {
        if pages.is_empty() {
            self.current_page = 0;
            return;
        }
        let (_, vp_h) = self.viewport_pt();
        let probe = self.scroll_y() + vp_h.min(200.0) * 0.35;
        let idx = pages
            .partition_point(|p| p.top + p.height < probe)
            .min(pages.len() - 1);
        self.current_page = pages[idx].page;
    }

    /// Sets `zoom` while keeping the same page point anchored in the viewport.
    pub fn set_zoom(&mut self, zoom: PdfZoom) -> bool {
        let normalized = match zoom {
            PdfZoom::Percent(pct) => PdfZoom::percent(pct),
            other => other,
        };
        if normalized == self.zoom {
            return false;
        }
        let anchor = self.center_anchor();
        self.zoom = normalized;
        self.restore_anchor(anchor);
        true
    }

    /// Zooms in one step, preserving the viewport anchor.
    pub fn zoom_in(&mut self) -> bool {
        let target = PdfZoom::zoom_in(self.effective_zoom_percent());
        self.set_zoom(target)
    }

    /// Zooms out one step, preserving the viewport anchor.
    pub fn zoom_out(&mut self) -> bool {
        let target = PdfZoom::zoom_out(self.effective_zoom_percent());
        self.set_zoom(target)
    }

    #[doc = "Cycles Fit Width and Fit Page while preserving the viewport anchor."]
    pub fn cycle_fit(&mut self) -> bool {
        let target = if self.single_page {
            match self.zoom {
                PdfZoom::FitPage => PdfZoom::FitWidth,
                PdfZoom::FitWidth | PdfZoom::Percent(_) => PdfZoom::FitPage,
            }
        } else {
            self.zoom.cycle_fit()
        };
        self.set_zoom(target)
    }

    #[doc = "Rotates every page 90 degrees clockwise, preserving the viewport anchor."]
    pub fn rotate_cw(&mut self) {
        let anchor = self.center_anchor();
        self.rotation = self.rotation.next_cw();
        self.rendered_pages.clear();
        self.thumbnails.clear();
        self.restore_anchor(anchor);
    }

    #[doc = "Navigates to 1-based `page_number` (clamped); returns true when anything changed."]
    pub fn go_to_page(&mut self, page_number: usize) -> bool {
        if self.page_sizes.is_empty() {
            return false;
        }
        if self.single_page {
            let index = page_number.clamp(1, self.page_sizes.len()) - 1;
            let changed = self.current_page != index || self.scroll_y_centipt != 0;
            self.current_page = index;
            self.scroll_y_centipt = 0;
            self.scroll_revision = self.scroll_revision.wrapping_add(1);
            return changed;
        }
        let (pages, total_height, _) = self.layout();
        let index = page_number.clamp(1, pages.len()) - 1;
        let (_, vp_h) = self.viewport_pt();
        let max_y = (total_height - vp_h).max(0.0);
        let target_y = (pages[index].top - PDF_CANVAS_PAD * 0.5).clamp(0.0, max_y);
        let target_centipt = to_centipt(target_y);
        let changed = self.current_page != index || self.scroll_y_centipt != target_centipt;
        self.current_page = index;
        self.scroll_y_centipt = target_centipt;
        self.scroll_revision = self.scroll_revision.wrapping_add(1);
        changed
    }

    #[doc = "Moves delta pages from `current_page` (clamped)."]
    pub fn step_page(&mut self, delta: isize) -> bool {
        if self.page_sizes.is_empty() {
            return false;
        }
        let current_1based = self.current_page + 1;
        let target = current_1based.saturating_add_signed(delta).max(1);
        self.go_to_page(target)
    }

    #[doc = "Scrolls vertically by `delta_pt` logical points (clamped); returns true when moved."]
    pub fn scroll_by_pt(&mut self, delta_pt: f32) -> bool {
        if self.page_sizes.is_empty() {
            return false;
        }
        if self.single_page {
            let max_y = self.max_scroll_y();
            let next_y = (self.scroll_y() + delta_pt).clamp(0.0, max_y);
            let next_centipt = to_centipt(next_y);
            if next_centipt == self.scroll_y_centipt {
                return false;
            }
            self.scroll_y_centipt = next_centipt;
            self.scroll_revision = self.scroll_revision.wrapping_add(1);
            return true;
        }
        let (pages, total_height, _) = self.layout();
        let (_, vp_h) = self.viewport_pt();
        let max_y = (total_height - vp_h).max(0.0);
        let next_y = (self.scroll_y() + delta_pt).clamp(0.0, max_y);
        let next_centipt = to_centipt(next_y);
        if next_centipt == self.scroll_y_centipt {
            return false;
        }
        self.scroll_y_centipt = next_centipt;
        self.update_current_page_from_layout(&pages);
        self.scroll_revision = self.scroll_revision.wrapping_add(1);
        true
    }

    #[doc = "Scrolls to the top of the current page or first page."]
    pub fn scroll_top(&mut self) -> bool {
        if self.page_sizes.is_empty() {
            return false;
        }
        if self.single_page && self.scroll_y_centipt > 0 {
            self.scroll_y_centipt = 0;
            self.scroll_revision = self.scroll_revision.wrapping_add(1);
            return true;
        }
        self.go_to_page(1)
    }

    #[doc = "Scrolls to the bottom of the current page or last page."]
    pub fn scroll_bottom(&mut self) -> bool {
        if self.page_sizes.is_empty() {
            return false;
        }
        if self.single_page {
            let max_centipt = to_centipt(self.max_scroll_y());
            if self.scroll_y_centipt < max_centipt {
                self.scroll_y_centipt = max_centipt;
                self.scroll_revision = self.scroll_revision.wrapping_add(1);
                return true;
            }
            let last = self.page_sizes.len();
            return self.go_to_page(last);
        }
        let (pages, total_height, _) = self.layout();
        let (_, vp_h) = self.viewport_pt();
        let max_centipt = to_centipt((total_height - vp_h).max(0.0));
        let last_page = pages.len() - 1;
        let changed = self.scroll_y_centipt != max_centipt || self.current_page != last_page;
        self.scroll_y_centipt = max_centipt;
        self.current_page = last_page;
        self.scroll_revision = self.scroll_revision.wrapping_add(1);
        changed
    }

    #[doc = "Records the manual scroll offset from the UI without forcing a scroll reset."]
    pub fn sync_scroll_from_ui(&mut self, scroll_y_centipt: u32) -> bool {
        let (pages, total_height, _) = self.layout();
        if pages.is_empty() {
            return false;
        }
        let (_, vp_h) = self.viewport_pt();
        let clamped = scroll_y_centipt.min(to_centipt((total_height - vp_h).max(0.0)));
        if clamped == self.scroll_y_centipt {
            return false;
        }
        self.scroll_y_centipt = clamped;
        self.update_current_page_from_layout(&pages);
        true
    }

    #[doc = "Updates the canvas viewport geometry, preserving the scroll anchor on resize."]
    pub fn set_viewport(&mut self, width_centipt: u32, height_centipt: u32, ppp_milli: u32) -> bool {
        let (width_centipt, height_centipt, ppp_milli) =
            Self::normalize_viewport(width_centipt, height_centipt, ppp_milli);
        if self.viewport_centipt == (width_centipt, height_centipt)
            && self.pixels_per_point_milli == ppp_milli
        {
            return false;
        }
        let size_changed = self.viewport_centipt != (width_centipt, height_centipt);
        let anchor = if size_changed && !self.page_sizes.is_empty() {
            self.center_anchor()
        } else {
            None
        };
        self.viewport_centipt = (width_centipt, height_centipt);
        self.pixels_per_point_milli = ppp_milli;
        if size_changed && (self.single_page || matches!(self.zoom, PdfZoom::FitWidth | PdfZoom::FitPage)) {
            self.restore_anchor(anchor);
        }
        true
    }

    /// Resolved `CONTENTS` panel mode (`Outline` when present unless user picked `Thumbnails`).
    #[must_use]
    pub fn effective_contents_mode(&self) -> PdfContentsMode {
        match self.contents_mode {
            PdfContentsMode::Thumbnails => PdfContentsMode::Thumbnails,
            PdfContentsMode::Auto | PdfContentsMode::Outline if !self.outline.is_empty() => {
                PdfContentsMode::Outline
            }
            PdfContentsMode::Auto | PdfContentsMode::Outline => PdfContentsMode::Thumbnails,
        }
    }

    /// Outline item index corresponding to `current_page`.
    #[must_use]
    pub fn active_outline_index(&self) -> Option<usize> {
        self.outline
            .iter()
            .rposition(|item| item.page <= self.current_page)
            .or_else(|| (!self.outline.is_empty()).then_some(0))
    }

    /// Thumbnail pages in `start..end` that are not yet cached in this window.
    #[must_use]
    pub fn missing_thumbnails(&self, start: usize, end: usize) -> Vec<usize> {
        let end = end.min(self.page_sizes.len());
        let start = start.min(end);
        (start..end)
            .filter(|page| !self.thumbnails.contains_key(page))
            .collect()
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_centipt(points: f32) -> u32 {
    if points.is_finite() && points > 0.0 {
        (points * 100.0).round().clamp(0.0, 2_000_000_000.0) as u32
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pdf(pages: usize) -> PdfViewState {
        let mut pdf = PdfViewState::new();
        let req = pdf.begin_open(false);
        assert!(pdf.finish_open(
            req,
            Ok(PdfDocumentInfo {
                page_sizes: vec![PageSizePt::from_pt(612.0, 792.0); pages],
                outline: Vec::new(),
            })
        ));
        let _ = pdf.set_viewport(80_000, 60_000, 1000);
        pdf
    }

    #[test]
    fn zoom_steps_clamping_and_fit_cycle() {
        assert_eq!(PdfZoom::percent(10), PdfZoom::Percent(PDF_ZOOM_MIN));
        assert_eq!(PdfZoom::percent(900), PdfZoom::Percent(PDF_ZOOM_MAX));
        assert_eq!(PdfZoom::zoom_in(100), PdfZoom::Percent(125));
        assert_eq!(PdfZoom::zoom_in(400), PdfZoom::Percent(400));
        assert_eq!(PdfZoom::zoom_out(100), PdfZoom::Percent(75));
        assert_eq!(PdfZoom::zoom_out(25), PdfZoom::Percent(25));
        assert_eq!(PdfZoom::FitWidth.cycle_fit(), PdfZoom::FitPage);
        assert_eq!(PdfZoom::FitPage.cycle_fit(), PdfZoom::FitWidth);
        assert_eq!(PdfZoom::Percent(150).cycle_fit(), PdfZoom::FitWidth);
    }

    #[test]
    fn zoom_preserves_the_centered_page_point_across_changes() {
        let mut pdf = sample_pdf(5);
        assert!(pdf.set_zoom(PdfZoom::Percent(100)));
        assert!(pdf.go_to_page(3));
        let _ = pdf.scroll_by_pt(200.0);
        let before = pdf.center_anchor().expect("anchor before");

        assert!(pdf.set_zoom(PdfZoom::Percent(200)));
        let after = pdf.center_anchor().expect("anchor after");
        assert_eq!(before.0, after.0);
        assert!((before.1 - after.1).abs() < 0.02, "{before:?} vs {after:?}");

        assert!(pdf.set_zoom(PdfZoom::Percent(50)));
        let zoomed_out = pdf.center_anchor().expect("anchor zoomed out");
        assert_eq!(before.0, zoomed_out.0);
        assert!(
            (before.1 - zoomed_out.1).abs() < 0.03,
            "{before:?} vs {zoomed_out:?}"
        );
    }

    #[test]
    fn missing_page_requests_cover_only_visible_plus_minus_one() {
        let mut pdf = sample_pdf(10);
        assert!(pdf.set_zoom(PdfZoom::Percent(100)));
        assert!(pdf.go_to_page(5));
        let reqs = pdf.missing_page_requests();
        let pages: Vec<usize> = reqs.iter().map(|r| r.page).collect();
        assert!(pages.contains(&4));
        assert!(pages.contains(&3));
        assert!(pages.contains(&5));
        assert!(!pages.contains(&0));
        assert!(!pages.contains(&9));
    }

    #[test]
    fn rotation_swaps_page_dimensions_and_clears_cached_pages() {
        let mut pdf = sample_pdf(2);
        assert!(pdf.set_zoom(PdfZoom::Percent(100)));
        let (before, _, _) = pdf.layout();
        assert!(before[0].height > before[0].width);
        pdf.rotate_cw();
        assert_eq!(pdf.rotation, PageRotation::Deg90);
        let (after, _, _) = pdf.layout();
        assert!(after[0].width > after[0].height);
        assert!(pdf.rendered_pages.is_empty());
        assert!(pdf.thumbnails.is_empty());
    }

    #[test]
    fn contents_mode_prefers_outline_when_present_and_thumbnails_otherwise() {
        let mut pdf = sample_pdf(3);
        assert_eq!(pdf.effective_contents_mode(), PdfContentsMode::Thumbnails);
        pdf.outline.push(PdfOutlineItem {
            level: 1,
            title: "Intro".to_owned(),
            page: 0,
        });
        assert_eq!(pdf.effective_contents_mode(), PdfContentsMode::Outline);
        pdf.contents_mode = PdfContentsMode::Thumbnails;
        assert_eq!(pdf.effective_contents_mode(), PdfContentsMode::Thumbnails);
    }

    #[test]
    fn single_page_mode_fits_zooms_scrolls_and_prefetches_neighbors() {
        let mut pdf = PdfViewState::new_single_page();
        assert!(pdf.single_page);
        assert_eq!(pdf.zoom, PdfZoom::FitPage);
        let req = pdf.begin_open(false);
        assert!(pdf.finish_open(
            req,
            Ok(PdfDocumentInfo {
                page_sizes: vec![PageSizePt::from_pt(612.0, 792.0); 4],
                outline: Vec::new(),
            })
        ));
        assert!(pdf.set_viewport(100_000, 54_000, 1000));
        assert_eq!(pdf.effective_zoom_percent(), 68);
        assert_eq!(pdf.max_scroll_y(), 0.0);
        assert!(!pdf.scroll_by_pt(PDF_SCROLL_STEP));

        assert!(pdf.go_to_page(2));
        assert_eq!(pdf.visible_range(), Some((1, 1)));
        let reqs: Vec<usize> = pdf.missing_page_requests().iter().map(|r| r.page).collect();
        assert_eq!(reqs, vec![1, 2, 0]);

        assert!(pdf.set_zoom(PdfZoom::Percent(150)));
        assert!(pdf.max_scroll_y() > 0.0);
        assert!(pdf.scroll_by_pt(PDF_SCROLL_STEP));
        assert_eq!(pdf.current_page, 1);
        assert!(pdf.scroll_y() > 0.0);

        assert!(pdf.scroll_top());
        assert_eq!(pdf.scroll_y(), 0.0);
        assert_eq!(pdf.current_page, 1);
        assert!(pdf.scroll_top());
        assert_eq!(pdf.current_page, 0);

        assert!(pdf.cycle_fit());
        assert_eq!(pdf.zoom, PdfZoom::FitPage);
        assert_eq!(pdf.scroll_y(), 0.0);
        assert!(pdf.cycle_fit());
        assert_eq!(pdf.zoom, PdfZoom::FitWidth);
        assert!(pdf.max_scroll_y() > 0.0);
    }
}
