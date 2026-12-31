use std::any::Any;
use std::borrow::Cow;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::peniko::ImageAlphaType;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

use crate::pdf::ENCRYPTED;

pub const DEFAULT_PAGE_TIMEOUT: Duration = Duration::from_secs(10);
pub const PLACEHOLDER_HINT: &str = "Text view may still work";
pub const MAX_RASTER_DIM: u32 = 8192;

const MAX_RASTER_DIM_F32: f32 = 8192.0;
const DEFAULT_PLACEHOLDER_WIDTH: u32 = 595;
const DEFAULT_PLACEHOLDER_HEIGHT: u32 = 842;
const PLACEHOLDER_FILL: [u8; 4] = [214, 214, 214, 255];
const PLACEHOLDER_BORDER: [u8; 4] = [160, 160, 160, 255];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width_pt: f32,
    pub height_pt: f32,
}

impl PageSize {
    #[must_use]
    pub const fn rotated(self, rotation: PageRotation) -> Self {
        match rotation {
            PageRotation::Deg0 | PageRotation::Deg180 => self,
            PageRotation::Deg90 | PageRotation::Deg270 => Self {
                width_pt: self.height_pt,
                height_pt: self.width_pt,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PageRotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl PageRotation {
    #[must_use]
    pub const fn from_quarter_turns(turns: u8) -> Self {
        match turns % 4 {
            0 => Self::Deg0,
            1 => Self::Deg90,
            2 => Self::Deg180,
            _ => Self::Deg270,
        }
    }

    #[must_use]
    pub const fn next_cw(self) -> Self {
        match self {
            Self::Deg0 => Self::Deg90,
            Self::Deg90 => Self::Deg180,
            Self::Deg180 => Self::Deg270,
            Self::Deg270 => Self::Deg0,
        }
    }

    #[must_use]
    pub const fn degrees(self) -> u16 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 90,
            Self::Deg180 => 180,
            Self::Deg270 => 270,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RenderedPage {
    #[must_use]
    pub const fn byte_len(&self) -> usize {
        self.rgba.len()
    }

    #[must_use]
    pub fn is_well_formed(&self) -> bool {
        let pixels = u64::from(self.width) * u64::from(self.height);
        self.width > 0
            && self.height > 0
            && u64::try_from(self.rgba.len()).is_ok_and(|len| len == pixels.saturating_mul(4))
    }

    #[must_use]
    pub fn fitted(&self, max_side: u32) -> Option<Cow<'_, Self>> {
        if max_side == 0 || !self.is_well_formed() {
            return None;
        }
        if self.width <= max_side && self.height <= max_side {
            return Some(Cow::Borrowed(self));
        }
        let longest = u64::from(self.width.max(self.height));
        let reduce = |side: u32| {
            u32::try_from((u64::from(side) * u64::from(max_side) / longest).max(1)).unwrap_or(max_side)
        };
        Some(Cow::Owned(
            self.box_resized(reduce(self.width), reduce(self.height)),
        ))
    }

    fn box_resized(&self, target_w: u32, target_h: u32) -> Self {
        let src_w = self.width as usize;
        let src_h = self.height as usize;
        let dst_w = target_w as usize;
        let dst_h = target_h as usize;
        let mut rgba = Vec::with_capacity(dst_w * dst_h * 4);
        for y in 0..dst_h {
            let y0 = y * src_h / dst_h;
            let y1 = ((y + 1) * src_h / dst_h).clamp(y0 + 1, src_h);
            for x in 0..dst_w {
                let x0 = x * src_w / dst_w;
                let x1 = ((x + 1) * src_w / dst_w).clamp(x0 + 1, src_w);
                let mut sum = [0u32; 4];
                for row in y0..y1 {
                    let base = row * src_w * 4;
                    for col in x0..x1 {
                        let at = base + col * 4;
                        for (channel, total) in sum.iter_mut().enumerate() {
                            *total += u32::from(self.rgba[at + channel]);
                        }
                    }
                }
                let count = u32::try_from((y1 - y0) * (x1 - x0)).unwrap_or(u32::MAX);
                for total in sum {
                    rgba.push(u8::try_from(total / count).unwrap_or(u8::MAX));
                }
            }
        }
        Self {
            width: target_w,
            height: target_h,
            rgba,
        }
    }
}

impl fmt::Debug for RenderedPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RenderedPage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("rgba_len", &self.rgba.len())
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePlaceholder {
    pub page_index: usize,
    pub width: u32,
    pub height: u32,
    pub message: String,
    pub hint: &'static str,
    pub reason: String,
}

impl PagePlaceholder {
    #[must_use]
    pub fn new(page_index: usize, width: u32, height: u32, reason: impl Into<String>) -> Self {
        Self {
            page_index,
            width: width.clamp(1, MAX_RASTER_DIM),
            height: height.clamp(1, MAX_RASTER_DIM),
            message: format!("page {} could not be drawn", page_index + 1),
            hint: PLACEHOLDER_HINT,
            reason: reason.into(),
        }
    }

    #[must_use]
    pub fn to_grey_rgba(&self) -> RenderedPage {
        let width = self.width.clamp(1, MAX_RASTER_DIM);
        let height = self.height.clamp(1, MAX_RASTER_DIM);
        let w = usize::try_from(width).unwrap_or(1);
        let h = usize::try_from(height).unwrap_or(1);
        let mut rgba = Vec::with_capacity(w.saturating_mul(h).saturating_mul(4));
        for y in 0..h {
            let edge_y = y == 0 || y + 1 == h;
            for x in 0..w {
                let pixel = if edge_y || x == 0 || x + 1 == w {
                    PLACEHOLDER_BORDER
                } else {
                    PLACEHOLDER_FILL
                };
                rgba.extend_from_slice(&pixel);
            }
        }
        RenderedPage { width, height, rgba }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageRenderResult {
    Rendered(RenderedPage),
    Placeholder(PagePlaceholder),
}

impl PageRenderResult {
    #[must_use]
    pub const fn is_rendered(&self) -> bool {
        matches!(self, Self::Rendered(_))
    }

    #[must_use]
    pub const fn is_placeholder(&self) -> bool {
        matches!(self, Self::Placeholder(_))
    }

    #[must_use]
    pub const fn rendered(&self) -> Option<&RenderedPage> {
        match self {
            Self::Rendered(page) => Some(page),
            Self::Placeholder(_) => None,
        }
    }

    #[must_use]
    pub const fn placeholder(&self) -> Option<&PagePlaceholder> {
        match self {
            Self::Rendered(_) => None,
            Self::Placeholder(placeholder) => Some(placeholder),
        }
    }

    #[must_use]
    pub const fn byte_len(&self) -> usize {
        match self {
            Self::Rendered(page) => page.byte_len(),
            Self::Placeholder(_) => 0,
        }
    }
}

pub trait PdfRaster: Send + Sync {
    fn open(&self, bytes: Arc<Vec<u8>>) -> Result<Box<dyn PdfRasterDoc>, String>;
}

pub trait PdfRasterDoc: Send {
    fn page_count(&self) -> usize;
    fn page_sizes(&self) -> &[PageSize];
    fn render(&mut self, page: usize, scale: f32, rotation: PageRotation) -> PageRenderResult;
}

#[derive(Debug, Clone, Copy)]
pub struct HayroRaster {
    pub page_timeout: Duration,
}

impl Default for HayroRaster {
    fn default() -> Self {
        Self {
            page_timeout: DEFAULT_PAGE_TIMEOUT,
        }
    }
}

impl HayroRaster {
    #[must_use]
    pub const fn with_timeout(page_timeout: Duration) -> Self {
        Self { page_timeout }
    }
}

struct RenderRequest {
    page: usize,
    scale: f32,
    rotation: PageRotation,
    reply: Sender<Result<RenderedPage, String>>,
}

struct HayroDoc {
    pdf: Arc<Pdf>,
    sizes: Vec<PageSize>,
    page_timeout: Duration,
    worker: Option<Sender<RenderRequest>>,
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the PDF rasterizer panicked".to_owned())
}

fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|payload| Err(panic_message(payload.as_ref())))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn clamp_dim_f32(value: f32) -> u32 {
    if !value.is_finite() || value <= 1.0 {
        return 1;
    }
    value.min(MAX_RASTER_DIM_F32).floor() as u32
}

fn placeholder_dims(size: Option<PageSize>, scale: f32, rotation: PageRotation) -> (u32, u32) {
    let Some(size) = size else {
        return (DEFAULT_PLACEHOLDER_WIDTH, DEFAULT_PLACEHOLDER_HEIGHT);
    };
    let rotated = size.rotated(rotation);
    let safe_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let max_side = rotated.width_pt.max(rotated.height_pt).max(1.0);
    let capped = safe_scale.min(MAX_RASTER_DIM_F32 / max_side);
    (
        clamp_dim_f32(rotated.width_pt * capped),
        clamp_dim_f32(rotated.height_pt * capped),
    )
}

fn effective_scale(width_pt: f32, height_pt: f32, requested: f32) -> Result<f32, String> {
    if !requested.is_finite() || requested <= 0.0 {
        return Err("invalid render scale".to_owned());
    }
    if !width_pt.is_finite() || !height_pt.is_finite() || width_pt <= 0.0 || height_pt <= 0.0 {
        return Err("invalid page dimensions".to_owned());
    }
    let max_side = width_pt.max(height_pt);
    let scale = if max_side * requested > MAX_RASTER_DIM_F32 {
        MAX_RASTER_DIM_F32 / max_side
    } else {
        requested
    };
    if width_pt * scale < 1.0 || height_pt * scale < 1.0 {
        return Err("page dimensions too small to rasterize".to_owned());
    }
    Ok(scale)
}

fn rotate_rgba(width: u32, height: u32, rgba: Vec<u8>, rotation: PageRotation) -> RenderedPage {
    if rotation == PageRotation::Deg0 {
        return RenderedPage { width, height, rgba };
    }
    let w = usize::try_from(width).unwrap_or(0);
    let h = usize::try_from(height).unwrap_or(0);
    let (out_w, out_h) = match rotation {
        PageRotation::Deg0 | PageRotation::Deg180 => (width, height),
        PageRotation::Deg90 | PageRotation::Deg270 => (height, width),
    };
    let out_w_usize = usize::try_from(out_w).unwrap_or(0);
    let mut out = vec![0u8; rgba.len()];
    for y in 0..h {
        for x in 0..w {
            let (dst_x, dst_y) = match rotation {
                PageRotation::Deg0 => (x, y),
                PageRotation::Deg90 => (h - 1 - y, x),
                PageRotation::Deg180 => (w - 1 - x, h - 1 - y),
                PageRotation::Deg270 => (y, w - 1 - x),
            };
            let src = (y * w + x) * 4;
            let dst = (dst_y * out_w_usize + dst_x) * 4;
            if src + 4 <= rgba.len() && dst + 4 <= out.len() {
                out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
    }
    RenderedPage {
        width: out_w,
        height: out_h,
        rgba: out,
    }
}

fn spawn_worker(pdf: Arc<Pdf>) -> Result<Sender<RenderRequest>, String> {
    let (tx, rx) = mpsc::channel::<RenderRequest>();
    thread::Builder::new()
        .name("clifexp-pdf-raster".to_owned())
        .spawn(move || worker_loop(&pdf, &rx))
        .map_err(|err| format!("cannot start PDF raster worker: {err}"))?;
    Ok(tx)
}

fn worker_loop(pdf: &Pdf, rx: &Receiver<RenderRequest>) {
    let mut cache = RenderCache::new();
    let interpreter_settings = InterpreterSettings::default();
    let render_settings = RenderSettings::default();
    while let Ok(request) = rx.recv() {
        let mut panicked = false;
        let outcome = match panic::catch_unwind(AssertUnwindSafe(|| {
            render_one_page(
                pdf,
                &cache,
                &interpreter_settings,
                &render_settings,
                request.page,
                request.scale,
                request.rotation,
            )
        })) {
            Ok(result) => result,
            Err(payload) => {
                panicked = true;
                Err(panic_message(payload.as_ref()))
            }
        };
        if panicked {
            cache = RenderCache::new();
        }
        let _ = request.reply.send(outcome);
    }
}

fn render_one_page<'a>(
    pdf: &'a Pdf,
    cache: &RenderCache<'a>,
    interpreter_settings: &InterpreterSettings,
    render_settings: &RenderSettings,
    page_index: usize,
    scale: f32,
    rotation: PageRotation,
) -> Result<RenderedPage, String> {
    let page = pdf
        .pages()
        .get(page_index)
        .ok_or_else(|| format!("no page {}", page_index + 1))?;
    let (width_pt, height_pt) = page.render_dimensions();
    let clamped_scale = effective_scale(width_pt, height_pt, scale)?;
    let pixmap_settings = PixmapSettings {
        x_scale: clamped_scale,
        y_scale: clamped_scale,
        bg_color: WHITE,
    };
    let pixmap = render(
        page,
        cache,
        interpreter_settings,
        render_settings,
        &pixmap_settings,
    );
    let width = u32::from(pixmap.width());
    let height = u32::from(pixmap.height());
    if width == 0 || height == 0 {
        return Err("rendered page is empty".to_owned());
    }
    let rgba = pixmap.take_rgba8(ImageAlphaType::Alpha);
    Ok(rotate_rgba(width, height, rgba, rotation))
}

fn wait_for_reply(
    rx: &Receiver<Result<RenderedPage, String>>,
    timeout: Duration,
) -> Result<RenderedPage, String> {
    match rx.recv_timeout(timeout) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => {
            Err(format!("rendering timed out after {} ms", timeout.as_millis()))
        }
        Err(RecvTimeoutError::Disconnected) => Err("PDF raster worker stopped unexpectedly".to_owned()),
    }
}

impl PdfRaster for HayroRaster {
    fn open(&self, bytes: Arc<Vec<u8>>) -> Result<Box<dyn PdfRasterDoc>, String> {
        let timeout = self.page_timeout;
        guarded(|| {
            let pdf = Pdf::new(bytes).map_err(|err| match err {
                LoadPdfError::Decryption(_) => ENCRYPTED.to_owned(),
                LoadPdfError::Invalid => "cannot read the PDF: invalid PDF".to_owned(),
            })?;
            let sizes = pdf
                .pages()
                .iter()
                .map(|page| {
                    let (width_pt, height_pt) = page.render_dimensions();
                    PageSize { width_pt, height_pt }
                })
                .collect();
            Ok(Box::new(HayroDoc {
                pdf: Arc::new(pdf),
                sizes,
                page_timeout: timeout,
                worker: None,
            }) as Box<dyn PdfRasterDoc>)
        })
    }
}

impl PdfRasterDoc for HayroDoc {
    fn page_count(&self) -> usize {
        self.sizes.len()
    }

    fn page_sizes(&self) -> &[PageSize] {
        &self.sizes
    }

    fn render(&mut self, page: usize, scale: f32, rotation: PageRotation) -> PageRenderResult {
        let (ph_w, ph_h) = placeholder_dims(self.sizes.get(page).copied(), scale, rotation);
        if page >= self.sizes.len() {
            return PageRenderResult::Placeholder(PagePlaceholder::new(
                page,
                ph_w,
                ph_h,
                format!("no page {}", page + 1),
            ));
        }
        if !scale.is_finite() || scale <= 0.0 {
            return PageRenderResult::Placeholder(PagePlaceholder::new(
                page,
                ph_w,
                ph_h,
                "invalid render scale",
            ));
        }
        if self.worker.is_none() {
            match spawn_worker(Arc::clone(&self.pdf)) {
                Ok(tx) => self.worker = Some(tx),
                Err(reason) => {
                    return PageRenderResult::Placeholder(PagePlaceholder::new(page, ph_w, ph_h, reason));
                }
            }
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let req = RenderRequest {
            page,
            scale,
            rotation,
            reply: reply_tx,
        };
        if let Some(worker) = &self.worker
            && worker.send(req).is_err()
        {
            self.worker = None;
            return PageRenderResult::Placeholder(PagePlaceholder::new(
                page,
                ph_w,
                ph_h,
                "PDF raster worker disconnected",
            ));
        }
        match wait_for_reply(&reply_rx, self.page_timeout) {
            Ok(rendered) => PageRenderResult::Rendered(rendered),
            Err(reason) => {
                if reason.starts_with("rendering timed out") || reason.contains("worker stopped") {
                    self.worker = None;
                }
                PageRenderResult::Placeholder(PagePlaceholder::new(page, ph_w, ph_h, reason))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_carries_message_hint_and_grey_pixels() {
        let placeholder = PagePlaceholder::new(2, 10, 8, "bad stream");
        assert_eq!(placeholder.message, "page 3 could not be drawn");
        assert_eq!(placeholder.hint, PLACEHOLDER_HINT);
        let grey = placeholder.to_grey_rgba();
        assert_eq!((grey.width, grey.height), (10, 8));
        assert_eq!(grey.rgba.len(), 10 * 8 * 4);
        assert_eq!(&grey.rgba[0..4], &PLACEHOLDER_BORDER);
        let center = (4 * 10 + 5) * 4;
        assert_eq!(&grey.rgba[center..center + 4], &PLACEHOLDER_FILL);
    }

    #[test]
    fn rotation_transforms_rgba_coordinates_clockwise() {
        let src = vec![
            1, 0, 0, 255, 2, 0, 0, 255, 3, 0, 0, 255, 4, 0, 0, 255, 5, 0, 0, 255, 6, 0, 0, 255,
        ];
        let r90 = rotate_rgba(3, 2, src.clone(), PageRotation::Deg90);
        assert_eq!((r90.width, r90.height), (2, 3));
        assert_eq!(
            [
                r90.rgba[0],
                r90.rgba[4],
                r90.rgba[8],
                r90.rgba[12],
                r90.rgba[16],
                r90.rgba[20]
            ],
            [4, 1, 5, 2, 6, 3]
        );
        let r180 = rotate_rgba(3, 2, src.clone(), PageRotation::Deg180);
        assert_eq!((r180.width, r180.height), (3, 2));
        assert_eq!(
            [
                r180.rgba[0],
                r180.rgba[4],
                r180.rgba[8],
                r180.rgba[12],
                r180.rgba[16],
                r180.rgba[20]
            ],
            [6, 5, 4, 3, 2, 1]
        );
        let r270 = rotate_rgba(3, 2, src, PageRotation::Deg270);
        assert_eq!((r270.width, r270.height), (2, 3));
        assert_eq!(
            [
                r270.rgba[0],
                r270.rgba[4],
                r270.rgba[8],
                r270.rgba[12],
                r270.rgba[16],
                r270.rgba[20]
            ],
            [3, 6, 2, 5, 1, 4]
        );
    }

    fn gradient(width: u32, height: u32) -> RenderedPage {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                rgba.extend_from_slice(&[
                    u8::try_from(x % 256).unwrap(),
                    u8::try_from(y % 256).unwrap(),
                    7,
                    255,
                ]);
            }
        }
        RenderedPage { width, height, rgba }
    }

    #[test]
    fn fitted_keeps_a_small_page_and_reduces_an_oversized_one_with_its_aspect() {
        let small = gradient(40, 30);
        assert!(matches!(small.fitted(64), Some(Cow::Borrowed(_))));

        let wide = gradient(300, 100);
        let reduced = wide.fitted(100).expect("fits");
        assert!(matches!(reduced, Cow::Owned(_)));
        assert_eq!((reduced.width, reduced.height), (100, 33));
        assert!(reduced.is_well_formed());
        assert!(reduced.rgba.chunks(4).all(|px| px[3] == 255 && px[2] == 7));

        let tall = gradient(10, 1000);
        let reduced = tall.fitted(256).expect("fits");
        assert_eq!((reduced.width, reduced.height), (2, 256));
    }

    #[test]
    fn fitted_averages_a_flat_colour_exactly_and_refuses_malformed_input() {
        let flat = RenderedPage {
            width: 90,
            height: 90,
            rgba: [10, 20, 30, 255].repeat(90 * 90),
        };
        let reduced = flat.fitted(30).expect("fits");
        assert!(reduced.rgba.chunks(4).all(|px| px == [10, 20, 30, 255]));

        let broken = RenderedPage {
            width: 10,
            height: 10,
            rgba: vec![0; 12],
        };
        assert!(broken.fitted(5).is_none());
        assert!(gradient(4, 4).fitted(0).is_none());
    }

    #[test]
    fn guarded_turns_panics_into_errors() {
        let err = guarded::<()>(|| panic!("boom in rasterizer")).unwrap_err();
        assert_eq!(err, "boom in rasterizer");
    }

    #[test]
    fn wait_for_reply_enforces_per_page_timeout() {
        let (_tx, rx) = mpsc::channel::<Result<RenderedPage, String>>();
        let err = wait_for_reply(&rx, Duration::from_millis(15)).unwrap_err();
        assert!(err.starts_with("rendering timed out"), "{err}");
    }

    #[test]
    fn invalid_bytes_return_error_not_panic() {
        let err = HayroRaster::default()
            .open(Arc::new(b"not a pdf".to_vec()))
            .err()
            .expect("error");
        assert!(err.starts_with("cannot read the PDF"), "{err}");
    }

    #[test]
    fn page_size_swaps_on_quarter_turns() {
        let size = PageSize {
            width_pt: 612.0,
            height_pt: 792.0,
        };
        assert_eq!(size.rotated(PageRotation::Deg0), size);
        assert_eq!(size.rotated(PageRotation::Deg180), size);
        let swapped = PageSize {
            width_pt: 792.0,
            height_pt: 612.0,
        };
        assert_eq!(size.rotated(PageRotation::Deg90), swapped);
        assert_eq!(size.rotated(PageRotation::Deg270), swapped);
    }
}
