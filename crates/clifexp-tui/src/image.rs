use std::ffi::OsStr;
use std::io;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use clifexp_core::image::DecodedImage;
use clifexp_core::state::{ImageModalState, MessageLevel, PdfViewState};
use clifexp_platform::config::ImageProtocol;
use clifexp_render::pdf::{PageRenderResult, RenderedPage};
use image::imageops::{FilterType, resize};
use image::{DynamicImage, RgbaImage};
use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};
use ratatui::widgets::StatefulWidget;
use ratatui_image::errors::Errors;
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::thread::{ResizeRequest, ResizeResponse, ThreadProtocol};
use ratatui_image::{FontSize, Resize, StatefulImage};

use crate::ascii::AsciiArt;
use crate::term_caps::ColorDepth;

pub const KITTY_DELETE_ALL: &str = "\x1b_Ga=d,d=A,q=2\x1b\\";

pub const ENV_PROTOCOL: &str = "CLIFEXP_IMAGE_PROTOCOL";
pub const QUERY_TIMEOUT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Kitty,
    Sixel,
    Iterm2,
    Halfblocks,
    Ascii,
    None,
}

impl Protocol {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Kitty => "kitty",
            Self::Sixel => "sixel",
            Self::Iterm2 => "iterm2",
            Self::Halfblocks => "halfblocks",
            Self::Ascii => "ascii",
            Self::None => "none",
        }
    }

    const fn from_picker(protocol: ProtocolType) -> Self {
        match protocol {
            ProtocolType::Kitty => Self::Kitty,
            ProtocolType::Sixel => Self::Sixel,
            ProtocolType::Iterm2 => Self::Iterm2,
            ProtocolType::Halfblocks => Self::Halfblocks,
        }
    }

    const fn picker_type(self) -> Option<ProtocolType> {
        match self {
            Self::Kitty => Some(ProtocolType::Kitty),
            Self::Sixel => Some(ProtocolType::Sixel),
            Self::Iterm2 => Some(ProtocolType::Iterm2),
            Self::Halfblocks => Some(ProtocolType::Halfblocks),
            Self::Ascii | Self::None => None,
        }
    }

    const fn from_setting(setting: ImageProtocol) -> Option<Self> {
        match setting {
            ImageProtocol::Auto => None,
            ImageProtocol::Kitty => Some(Self::Kitty),
            ImageProtocol::Sixel => Some(Self::Sixel),
            ImageProtocol::Iterm2 => Some(Self::Iterm2),
            ImageProtocol::Halfblocks => Some(Self::Halfblocks),
            ImageProtocol::Ascii => Some(Self::Ascii),
            ImageProtocol::None => Some(Self::None),
        }
    }

    const fn needs_query(self) -> bool {
        matches!(self, Self::Kitty | Self::Sixel | Self::Iterm2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Env,
    Config,
    Tmux,
    AsciiAuto,
    Detected,
    Fallback,
}

impl Source {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Env => "env CLIFEXP_IMAGE_PROTOCOL",
            Self::Config => "config image.protocol",
            Self::Tmux => "tmux",
            Self::AsciiAuto => "ascii auto rule",
            Self::Detected => "detected",
            Self::Fallback => "detection failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Forced(Protocol, Source),
    Detect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Overrides {
    pub env: Option<ImageProtocol>,
    pub config: ImageProtocol,
    pub tmux: bool,
    pub ascii_auto: bool,
}

impl Overrides {
    #[must_use]
    pub fn from_env(config: ImageProtocol, ascii_auto: bool) -> (Self, Option<String>) {
        let env_value = std::env::var_os(ENV_PROTOCOL);
        let tmux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty());
        Self::from_parts(config, env_value.as_deref(), tmux, ascii_auto)
    }

    #[must_use]
    pub fn from_parts(
        config: ImageProtocol,
        env_value: Option<&OsStr>,
        tmux: bool,
        ascii_auto: bool,
    ) -> (Self, Option<String>) {
        let (env, warning) = match env_value.map(parse_env) {
            None => (None, None),
            Some(Ok(protocol)) => (Some(protocol), None),
            Some(Err(warning)) => (None, Some(warning)),
        };
        let overrides = Self {
            env,
            config,
            tmux,
            ascii_auto,
        };
        (overrides, warning)
    }
}

fn parse_env(value: &OsStr) -> Result<ImageProtocol, String> {
    let text = value.to_string_lossy();
    let protocol = match text.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => ImageProtocol::Auto,
        "kitty" => ImageProtocol::Kitty,
        "sixel" => ImageProtocol::Sixel,
        "iterm2" => ImageProtocol::Iterm2,
        "halfblocks" => ImageProtocol::Halfblocks,
        "ascii" => ImageProtocol::Ascii,
        "none" => ImageProtocol::None,
        _ => {
            return Err(format!(
                "{ENV_PROTOCOL}={text:?} ignored: expected auto|kitty|sixel|iterm2|halfblocks|ascii|none"
            ));
        }
    };
    Ok(protocol)
}

#[must_use]
pub fn resolve(overrides: &Overrides) -> Resolution {
    if let Some(protocol) = overrides.env.and_then(Protocol::from_setting) {
        return Resolution::Forced(protocol, Source::Env);
    }
    if let Some(protocol) = Protocol::from_setting(overrides.config) {
        return Resolution::Forced(protocol, Source::Config);
    }
    if overrides.tmux {
        return Resolution::Forced(Protocol::Halfblocks, Source::Tmux);
    }
    if overrides.ascii_auto {
        return Resolution::Forced(Protocol::Ascii, Source::AsciiAuto);
    }
    Resolution::Detect
}

#[derive(Debug, Clone)]
pub struct ImageSupport {
    pub protocol: Protocol,
    pub source: Source,
    pub picker: Option<Picker>,
    pub query_time: Option<Duration>,
    pub warning: Option<String>,
}

impl ImageSupport {
    #[must_use]
    pub fn font_size(&self) -> Option<FontSize> {
        self.picker.as_ref().map(Picker::font_size)
    }

    #[must_use]
    pub fn messages(&self) -> Vec<(MessageLevel, String)> {
        let mut details = vec![self.source.label().to_owned()];
        if let Some(size) = self.font_size() {
            details.push(format!("cell {}x{} px", size.width, size.height));
        }
        if let Some(elapsed) = self.query_time {
            details.push(format!("query {} ms", elapsed.as_millis()));
        }
        if self.source == Source::Detected
            && self.picker.as_ref().is_some_and(|p| p.capabilities().is_empty())
        {
            details.push("no capabilities reported".to_owned());
        }
        let mut out = vec![(
            MessageLevel::Info,
            format!(
                "image protocol: {} ({})",
                self.protocol.name(),
                details.join(", ")
            ),
        )];
        if let Some(warning) = &self.warning {
            out.push((MessageLevel::Warn, warning.clone()));
        }
        out
    }
}

impl Default for ImageSupport {
    fn default() -> Self {
        Self {
            protocol: Protocol::Halfblocks,
            source: Source::Fallback,
            picker: None,
            query_time: None,
            warning: None,
        }
    }
}

#[must_use]
pub fn detect(overrides: &Overrides) -> ImageSupport {
    detect_with(overrides, query_stdio, Picker::halfblocks)
}

fn query_stdio() -> Result<Picker, String> {
    let options = QueryStdioOptions {
        timeout_ms: i32::try_from(QUERY_TIMEOUT.as_millis()).unwrap_or(i32::MAX),
        ..QueryStdioOptions::default()
    };
    Picker::from_query_stdio_with_options(options).map_err(|err| err.to_string())
}

pub fn detect_with(
    overrides: &Overrides,
    query: impl FnOnce() -> Result<Picker, String>,
    halfblocks: impl FnOnce() -> Picker,
) -> ImageSupport {
    let forced = match resolve(overrides) {
        Resolution::Forced(protocol, source) if !protocol.needs_query() => {
            let picker = protocol.picker_type().map(|_| halfblocks());
            return ImageSupport {
                protocol,
                source,
                picker,
                ..ImageSupport::default()
            };
        }
        Resolution::Forced(protocol, source) => Some((protocol, source)),
        Resolution::Detect => None,
    };

    let started = Instant::now();
    let queried = query();
    let query_time = Some(started.elapsed());

    match (queried, forced) {
        (Ok(mut picker), Some((protocol, source))) => {
            if let Some(kind) = protocol.picker_type() {
                picker.set_protocol_type(kind);
            }
            ImageSupport {
                protocol,
                source,
                picker: Some(picker),
                query_time,
                warning: None,
            }
        }
        (Ok(picker), None) => ImageSupport {
            protocol: Protocol::from_picker(picker.protocol_type()),
            source: Source::Detected,
            picker: Some(picker),
            query_time,
            warning: None,
        },
        (Err(err), Some((protocol, source))) => {
            let mut picker = halfblocks();
            if let Some(kind) = protocol.picker_type() {
                picker.set_protocol_type(kind);
            }
            ImageSupport {
                protocol,
                source,
                picker: Some(picker),
                query_time,
                warning: Some(format!(
                    "terminal graphics query failed ({err}); using {} with a default cell size",
                    protocol.name()
                )),
            }
        }
        (Err(err), None) => ImageSupport {
            protocol: Protocol::Halfblocks,
            source: Source::Fallback,
            picker: Some(halfblocks()),
            query_time,
            warning: Some(format!(
                "terminal graphics query failed ({err}); using halfblocks"
            )),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownKey {
    Modal {
        image: usize,
        quarter_turns: u8,
        zoom: Option<u16>,
        area: Rect,
    },
    PdfPage {
        image: usize,
        crop: (u32, u32, u32, u32),
        target: Rect,
        area: Rect,
    },
}

enum Proto {
    Sync(StatefulProtocol),
    Threaded(ThreadProtocol),
    Ascii(AsciiArt),
}

struct Shown {
    key: ShownKey,
    proto: Proto,
    size: Option<Size>,
}

struct ResizeWorker {
    tx: mpsc::Sender<ResizeRequest>,
    rx: mpsc::Receiver<Result<ResizeResponse, Errors>>,
}

pub struct ImageView {
    pub support: ImageSupport,
    pub color: ColorDepth,
    worker: Option<ResizeWorker>,
    shown: Option<Shown>,
    drawn: Option<ShownKey>,
    last_drawn: Option<ShownKey>,
}

impl ImageView {
    #[must_use]
    pub const fn new(support: ImageSupport) -> Self {
        Self {
            support,
            color: ColorDepth::TrueColor,
            worker: None,
            shown: None,
            drawn: None,
            last_drawn: None,
        }
    }

    #[must_use]
    pub fn halfblocks() -> Self {
        Self::new(ImageSupport {
            protocol: Protocol::Halfblocks,
            source: Source::Config,
            picker: Some(Picker::halfblocks()),
            query_time: None,
            warning: None,
        })
    }

    pub fn spawn_worker(&mut self, wake: impl Fn() + Send + 'static) -> io::Result<()> {
        let (request_tx, request_rx) = mpsc::channel::<ResizeRequest>();
        let (response_tx, response_rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("clifexp-image-encode".to_owned())
            .spawn(move || {
                while let Ok(request) = request_rx.recv() {
                    if response_tx.send(request.resize_encode()).is_err() {
                        break;
                    }
                    wake();
                }
            })?;
        self.worker = Some(ResizeWorker {
            tx: request_tx,
            rx: response_rx,
        });
        Ok(())
    }

    #[must_use]
    pub const fn protocol_name(&self) -> &'static str {
        self.support.protocol.name()
    }

    #[must_use]
    pub const fn is_graphics(&self) -> bool {
        matches!(
            self.support.protocol,
            Protocol::Kitty | Protocol::Sixel | Protocol::Iterm2
        )
    }

    #[must_use]
    pub fn cell_pixels(&self) -> (u32, u32) {
        self.support.font_size().map_or((1, 2), |size| {
            (u32::from(size.width.max(1)), u32::from(size.height.max(1)))
        })
    }

    #[must_use]
    pub fn pdf_cell_pixels(&self) -> (u32, u32) {
        self.support.font_size().map_or((10, 20), |size| {
            (u32::from(size.width.max(1)), u32::from(size.height.max(1)))
        })
    }

    #[must_use]
    pub fn pdf_viewport_centipt(&self, area: Rect) -> (u32, u32, u32) {
        let (cw, ch) = self.pdf_cell_pixels();
        let width_centipt = u32::from(area.width).saturating_mul(cw).saturating_mul(100);
        let height_centipt = u32::from(area.height).saturating_mul(ch).saturating_mul(100);
        PdfViewState::normalize_viewport(width_centipt, height_centipt, 1000)
    }

    #[must_use]
    pub fn pixel_box(&self, inner: Rect) -> (u32, u32) {
        let (cw, ch) = self.cell_pixels();
        (
            (u32::from(inner.width) * cw).max(1),
            (u32::from(inner.height) * ch).max(1),
        )
    }

    pub fn poll(&mut self) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        let mut applied = false;
        while let Ok(response) = worker.rx.try_recv() {
            if let (
                Ok(response),
                Some(Shown {
                    proto: Proto::Threaded(proto),
                    ..
                }),
            ) = (response, self.shown.as_mut())
            {
                applied |= proto.update_resized_protocol(response);
            }
        }
        applied
    }

    pub fn begin_frame(&mut self) {
        self.drawn = None;
    }

    pub fn end_frame(&mut self) -> bool {
        let stale = self.is_graphics() && self.last_drawn.is_some() && self.last_drawn != self.drawn;
        self.last_drawn = self.drawn;
        if self.drawn.is_none() {
            self.shown = None;
        }
        stale
    }

    pub fn render(
        &mut self,
        modal: &ImageModalState,
        image: &Arc<DecodedImage>,
        area: Rect,
        buf: &mut Buffer,
    ) {
        let key = ShownKey::Modal {
            image: Arc::as_ptr(image) as usize,
            quarter_turns: modal.quarter_turns,
            zoom: modal.zoom,
            area,
        };
        if self.support.protocol == Protocol::Ascii {
            if self.shown.as_ref().is_none_or(|shown| shown.key != key) {
                let prepared = prepare(image, modal, self.pixel_box(area)).into_rgba8();
                let art = AsciiArt::new(&prepared, self.color, area.as_size());
                let size = Some(art.size());
                self.shown = Some(Shown {
                    key,
                    proto: Proto::Ascii(art),
                    size,
                });
            }
        } else if self.shown.as_ref().is_none_or(|shown| shown.key != key) {
            let Some(picker) = self.support.picker.as_ref() else {
                return;
            };
            let prepared = prepare(image, modal, self.pixel_box(area));
            let protocol = picker.new_resize_protocol(prepared);
            let size = Some(protocol.size_for(Resize::Fit(None), area.as_size()));
            let proto = match &self.worker {
                Some(worker) => Proto::Threaded(ThreadProtocol::new(worker.tx.clone(), Some(protocol))),
                None => Proto::Sync(protocol),
            };
            self.shown = Some(Shown { key, proto, size });
        }
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        let size = match &shown.proto {
            Proto::Sync(proto) => Some(proto.size_for(Resize::Fit(None), area.as_size())),
            Proto::Threaded(proto) => proto.size_for(Resize::Fit(None), area.as_size()),
            Proto::Ascii(art) => Some(art.size()),
        };
        if size.is_some() {
            shown.size = size;
        }
        let target = centered(area, shown.size.unwrap_or_else(|| area.as_size()));
        match &mut shown.proto {
            Proto::Sync(proto) => StatefulImage::default().render(target, buf, proto),
            Proto::Threaded(proto) => StatefulImage::default().render(target, buf, proto),
            Proto::Ascii(art) => art.render(target, buf),
        }
        self.drawn = Some(key);
    }

    pub fn render_pdf_page(
        &mut self,
        pdf: &PdfViewState,
        page_result: &Arc<PageRenderResult>,
        page: &RenderedPage,
        area: Rect,
        buf: &mut Buffer,
    ) {
        if area.width == 0 || area.height == 0 || page.width == 0 || page.height == 0 {
            return;
        }
        let (crop, target) = pdf_page_slice(pdf, page, area, self.pdf_cell_pixels());
        let key = ShownKey::PdfPage {
            image: Arc::as_ptr(page_result) as usize,
            crop,
            target,
            area,
        };
        if self.support.protocol == Protocol::Ascii {
            if self.shown.as_ref().is_none_or(|shown| shown.key != key) {
                let cropped = crop_page(page, crop).into_rgba8();
                let dst_w = u32::from(target.width).max(1);
                let dst_h = u32::from(target.height).saturating_mul(2).max(1);
                let resized = if cropped.width() == dst_w && cropped.height() == dst_h {
                    cropped
                } else {
                    resize(&cropped, dst_w, dst_h, FilterType::Triangle)
                };
                let art = AsciiArt::new(&resized, self.color, target.as_size());
                let size = Some(art.size());
                self.shown = Some(Shown {
                    key,
                    proto: Proto::Ascii(art),
                    size,
                });
            }
        } else if self.shown.as_ref().is_none_or(|shown| shown.key != key) {
            let Some(picker) = self.support.picker.as_ref() else {
                return;
            };
            let cropped = crop_page(page, crop);
            let protocol = picker.new_resize_protocol(cropped);
            let size = Some(protocol.size_for(Resize::Fit(None), target.as_size()));
            let proto = match &self.worker {
                Some(worker) => Proto::Threaded(ThreadProtocol::new(worker.tx.clone(), Some(protocol))),
                None => Proto::Sync(protocol),
            };
            self.shown = Some(Shown { key, proto, size });
        }
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        let size = match &shown.proto {
            Proto::Sync(proto) => Some(proto.size_for(Resize::Fit(None), target.as_size())),
            Proto::Threaded(proto) => proto.size_for(Resize::Fit(None), target.as_size()),
            Proto::Ascii(art) => Some(art.size()),
        };
        if size.is_some() {
            shown.size = size;
        }
        let draw_rect = centered(target, shown.size.unwrap_or_else(|| target.as_size()));
        match &mut shown.proto {
            Proto::Sync(proto) => StatefulImage::default().render(draw_rect, buf, proto),
            Proto::Threaded(proto) => StatefulImage::default().render(draw_rect, buf, proto),
            Proto::Ascii(art) => art.render(draw_rect, buf),
        }
        self.drawn = Some(key);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn pdf_page_slice(
    pdf: &PdfViewState,
    page: &RenderedPage,
    area: Rect,
    cell_px: (u32, u32),
) -> ((u32, u32, u32, u32), Rect) {
    let cw = cell_px.0.max(1) as f32;
    let ch = cell_px.1.max(1) as f32;
    let vp_w = f32::from(area.width) * cw;
    let vp_h = f32::from(area.height) * ch;
    let (page_w, page_h) = pdf
        .current_page_size_pt()
        .unwrap_or((page.width as f32, page.height as f32));
    let (x0, x1, box_w) = if page_w <= vp_w {
        let cols = (page_w / cw).round().clamp(1.0, f32::from(area.width)) as u16;
        (0.0f32, 1.0f32, cols)
    } else {
        let vis_w = (vp_w / page_w.max(1.0)).clamp(0.0, 1.0);
        let start = ((1.0 - vis_w) * 0.5).clamp(0.0, 1.0);
        (start, (start + vis_w).min(1.0), area.width)
    };
    let (y0, y1, box_h) = if page_h <= vp_h {
        let rows = (page_h / ch).round().clamp(1.0, f32::from(area.height)) as u16;
        (0.0f32, 1.0f32, rows)
    } else {
        let vis_h = (vp_h / page_h.max(1.0)).clamp(0.0, 1.0);
        let max_start = (1.0 - vis_h).max(0.0);
        let start = (pdf.scroll_y() / page_h.max(1.0)).clamp(0.0, max_start);
        (start, (start + vis_h).min(1.0), area.height)
    };
    let img_w = page.width as f32;
    let img_h = page.height as f32;
    let crop_x = (x0 * img_w).round().clamp(0.0, (page.width - 1) as f32) as u32;
    let crop_y = (y0 * img_h).round().clamp(0.0, (page.height - 1) as f32) as u32;
    let crop_w = ((x1 - x0) * img_w)
        .round()
        .clamp(1.0, (page.width - crop_x) as f32) as u32;
    let crop_h = ((y1 - y0) * img_h)
        .round()
        .clamp(1.0, (page.height - crop_y) as f32) as u32;
    let target = centered(area, Size::new(box_w, box_h));
    ((crop_x, crop_y, crop_w, crop_h), target)
}

fn crop_page(page: &RenderedPage, (x, y, w, h): (u32, u32, u32, u32)) -> DynamicImage {
    let rgba = RgbaImage::from_raw(page.width, page.height, page.rgba.clone())
        .unwrap_or_else(|| RgbaImage::new(1, 1));
    let img = DynamicImage::ImageRgba8(rgba);
    if x == 0 && y == 0 && w == page.width && h == page.height {
        img
    } else {
        img.crop_imm(x, y, w, h)
    }
}

fn centered(area: Rect, size: Size) -> Rect {
    let width = size.width.min(area.width);
    let height = size.height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn prepare(image: &DecodedImage, modal: &ImageModalState, view_box: (u32, u32)) -> DynamicImage {
    let rgba = RgbaImage::from_raw(image.width, image.height, image.rgba.clone())
        .unwrap_or_else(|| RgbaImage::new(1, 1));
    let mut prepared = DynamicImage::ImageRgba8(rgba);
    prepared = match modal.quarter_turns % 4 {
        1 => prepared.rotate90(),
        2 => prepared.rotate180(),
        3 => prepared.rotate270(),
        _ => prepared,
    };
    let (w, h) = (prepared.width(), prepared.height());
    if modal.zoom.is_some() && (w > view_box.0 || h > view_box.1) {
        let cw = w.min(view_box.0);
        let ch = h.min(view_box.1);
        prepared = prepared.crop_imm((w - cw) / 2, (h - ch) / 2, cw, ch);
    }
    prepared
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::ffi::OsString;

    use super::*;

    fn overrides(
        env: Option<ImageProtocol>,
        config: ImageProtocol,
        tmux: bool,
        ascii_auto: bool,
    ) -> Overrides {
        Overrides {
            env,
            config,
            tmux,
            ascii_auto,
        }
    }

    fn picker(protocol: ProtocolType) -> Picker {
        let mut picker = Picker::halfblocks();
        picker.set_protocol_type(protocol);
        picker
    }

    #[test]
    fn env_beats_config_tmux_and_ascii() {
        let o = overrides(Some(ImageProtocol::Sixel), ImageProtocol::Kitty, true, true);
        assert_eq!(resolve(&o), Resolution::Forced(Protocol::Sixel, Source::Env));
    }

    #[test]
    fn config_beats_tmux_and_ascii() {
        let o = overrides(None, ImageProtocol::Kitty, true, true);
        assert_eq!(resolve(&o), Resolution::Forced(Protocol::Kitty, Source::Config));
    }

    #[test]
    fn env_auto_falls_through_to_config() {
        let o = overrides(Some(ImageProtocol::Auto), ImageProtocol::Iterm2, false, false);
        assert_eq!(resolve(&o), Resolution::Forced(Protocol::Iterm2, Source::Config));
    }

    #[test]
    fn tmux_beats_ascii_rule() {
        let o = overrides(None, ImageProtocol::Auto, true, true);
        assert_eq!(
            resolve(&o),
            Resolution::Forced(Protocol::Halfblocks, Source::Tmux)
        );
    }

    #[test]
    fn ascii_rule_beats_detection() {
        let o = overrides(None, ImageProtocol::Auto, false, true);
        assert_eq!(
            resolve(&o),
            Resolution::Forced(Protocol::Ascii, Source::AsciiAuto)
        );
    }

    #[test]
    fn detection_when_nothing_overrides() {
        assert_eq!(resolve(&Overrides::default()), Resolution::Detect);
    }

    #[test]
    fn config_none_and_ascii_are_explicit() {
        let none = overrides(None, ImageProtocol::None, true, false);
        assert_eq!(resolve(&none), Resolution::Forced(Protocol::None, Source::Config));
        let ascii = overrides(Some(ImageProtocol::Ascii), ImageProtocol::Auto, false, false);
        assert_eq!(resolve(&ascii), Resolution::Forced(Protocol::Ascii, Source::Env));
    }

    #[test]
    fn env_value_parses_case_insensitively() {
        let value = OsString::from("  KiTTy ");
        let (o, warning) = Overrides::from_parts(ImageProtocol::Auto, Some(&value), false, false);
        assert_eq!(o.env, Some(ImageProtocol::Kitty));
        assert_eq!(warning, None);
    }

    #[test]
    fn invalid_env_value_is_ignored_with_warning() {
        let value = OsString::from("png");
        let (o, warning) = Overrides::from_parts(ImageProtocol::Sixel, Some(&value), false, false);
        assert_eq!(o.env, None);
        assert!(
            warning
                .expect("warning")
                .contains("CLIFEXP_IMAGE_PROTOCOL=\"png\" ignored")
        );
        assert_eq!(resolve(&o), Resolution::Forced(Protocol::Sixel, Source::Config));
    }

    #[test]
    fn forced_halfblocks_ascii_and_none_skip_the_query() {
        for (config, expected, has_picker) in [
            (ImageProtocol::Halfblocks, Protocol::Halfblocks, true),
            (ImageProtocol::Ascii, Protocol::Ascii, false),
            (ImageProtocol::None, Protocol::None, false),
        ] {
            let o = overrides(None, config, false, false);
            let support = detect_with(&o, || panic!("query must not run"), Picker::halfblocks);
            assert_eq!(support.protocol, expected);
            assert_eq!(support.source, Source::Config);
            assert_eq!(support.picker.is_some(), has_picker);
            assert_eq!(support.query_time, None);
        }
    }

    #[test]
    fn tmux_skips_the_query() {
        let o = overrides(None, ImageProtocol::Auto, true, false);
        let support = detect_with(&o, || panic!("query must not run"), Picker::halfblocks);
        assert_eq!(support.protocol, Protocol::Halfblocks);
        assert_eq!(support.source, Source::Tmux);
    }

    #[test]
    fn detection_uses_the_picker_protocol() {
        let support = detect_with(
            &Overrides::default(),
            || Ok(picker(ProtocolType::Kitty)),
            || panic!("fallback must not run"),
        );
        assert_eq!(support.protocol, Protocol::Kitty);
        assert_eq!(support.source, Source::Detected);
        assert!(support.query_time.is_some());
        assert_eq!(support.warning, None);
    }

    #[test]
    fn forced_graphics_protocol_queries_for_cell_size_and_overrides_detection() {
        let queried = Cell::new(false);
        let o = overrides(Some(ImageProtocol::Iterm2), ImageProtocol::Auto, true, false);
        let support = detect_with(
            &o,
            || {
                queried.set(true);
                Ok(picker(ProtocolType::Halfblocks))
            },
            || panic!("fallback must not run"),
        );
        assert!(queried.get());
        assert_eq!(support.protocol, Protocol::Iterm2);
        assert_eq!(support.source, Source::Env);
        assert_eq!(
            support.picker.as_ref().map(Picker::protocol_type),
            Some(ProtocolType::Iterm2)
        );
    }

    #[test]
    fn query_error_falls_back_to_halfblocks_with_warning() {
        let support = detect_with(
            &Overrides::default(),
            || Err("No response from stdin".to_owned()),
            Picker::halfblocks,
        );
        assert_eq!(support.protocol, Protocol::Halfblocks);
        assert_eq!(support.source, Source::Fallback);
        assert!(
            support
                .warning
                .as_deref()
                .is_some_and(|w| w.contains("No response"))
        );
    }

    #[test]
    fn query_error_keeps_an_explicit_protocol() {
        let o = overrides(None, ImageProtocol::Sixel, false, false);
        let support = detect_with(&o, || Err("io".to_owned()), Picker::halfblocks);
        assert_eq!(support.protocol, Protocol::Sixel);
        assert_eq!(
            support.picker.as_ref().map(Picker::protocol_type),
            Some(ProtocolType::Sixel)
        );
        assert!(support.warning.is_some());
    }

    #[test]
    fn messages_report_protocol_source_and_cell_size() {
        let support = ImageSupport {
            protocol: Protocol::Kitty,
            source: Source::Detected,
            picker: Some(picker(ProtocolType::Kitty)),
            query_time: Some(Duration::from_millis(12)),
            warning: Some("careful".to_owned()),
        };
        assert_eq!(
            support.messages(),
            vec![
                (
                    MessageLevel::Info,
                    "image protocol: kitty (detected, cell 10x20 px, query 12 ms, no capabilities reported)"
                        .to_owned()
                ),
                (MessageLevel::Warn, "careful".to_owned()),
            ]
        );
    }

    #[test]
    fn query_timeout_is_capped_at_200_ms() {
        assert_eq!(QUERY_TIMEOUT, Duration::from_millis(200));
    }
}
