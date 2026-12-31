use std::io::Read as _;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use clifexp_platform::listing::{self, ListOptions, is_dir_like};
use clifexp_platform::meta::{EntryKind, Perms};
use clifexp_platform::vfs::{VPath, VfsRegistry, VirtualFs};
pub use clifexp_render::classify::{ImageFormat, parse_image_header};
use clifexp_render::classify::{OpenTarget, classify_by_extension};
use clifexp_render::code::{CodeStyle, highlight_head};
use clifexp_render::doc::{SLine, StyledDoc};
use clifexp_render::pdf::{
    HayroRaster, PageRenderResult, PageRotation, PageText, PdfBackend, PdfExtract, PdfRaster, RenderedPage,
};
use clifexp_render::{html, markdown, pdf};
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};
use crate::pdf_raster::{
    DESKTOP_PDF_CACHE_BYTES, PageSizePt, RasterLimits, SharedPdfPageCache, clamped_scale_milli,
};
use crate::state::ViewMode;

pub const PREVIEW_MAX_BYTES: usize = 64 * 1024;
pub const PREVIEW_MAX_DIR_ENTRIES: usize = 200;
pub const PREVIEW_MAX_TEXT_LINES: usize = 200;
pub const PREVIEW_MAX_DOC_LINES: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewDirEntry {
    pub name: String,
    pub kind: EntryKind,
    pub is_hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewMeta {
    pub kind: EntryKind,
    pub type_label: String,
    pub size: Option<u64>,
    pub mtime: Option<SystemTime>,
    pub perms: Option<Perms>,
    pub link_target: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewContent {
    Directory {
        entries: Vec<PreviewDirEntry>,
        total: usize,
        truncated: bool,
    },
    Text {
        lines: Vec<SLine>,
        truncated: bool,
    },
    Document {
        doc: Arc<StyledDoc>,
        truncated: bool,
    },
    PdfPage {
        page: Arc<RenderedPage>,
        total_pages: usize,
    },
    Image {
        format: ImageFormat,
        width: u32,
        height: u32,
        size: u64,
        mtime: Option<SystemTime>,
        perms: Option<Perms>,
    },
    Metadata(PreviewMeta),
    Error(String),
}

pub struct LoadPreviewHandler {
    vfs: Arc<VfsRegistry>,
    pdf_cache: Option<SharedPdfPageCache>,
}

impl LoadPreviewHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs, pdf_cache: None }
    }

    #[must_use]
    pub const fn with_pdf_cache(vfs: Arc<VfsRegistry>, pdf_cache: SharedPdfPageCache) -> Self {
        Self {
            vfs,
            pdf_cache: Some(pdf_cache),
        }
    }

    fn pdf_budget(&self) -> usize {
        self.pdf_cache.as_ref().map_or(DESKTOP_PDF_CACHE_BYTES, |cache| {
            cache.lock().unwrap_or_else(PoisonError::into_inner).max_bytes()
        })
    }

    fn track_pdf_page(&self, content: &PreviewContent) {
        if let (Some(cache), PreviewContent::PdfPage { page, .. }) = (&self.pdf_cache, content) {
            cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .track_page(page);
        }
    }
}

impl EffectHandler<Effect, AppEvent> for LoadPreviewHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::LoadPreview {
            req,
            path,
            opts,
            theme,
            width,
            mode,
            pdf_preview_px,
            pdf_max_side,
        } = effect
        else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let style = CodeStyle::named(theme);
        let limits = RasterLimits::for_budget(*pdf_max_side, self.pdf_budget());
        if let Some(width_px) = pdf_preview_px
            && let Some(content) =
                peek_pdf_page(&self.vfs, path, *width_px, limits, PREVIEW_PDF_BUDGET, cancel)
        {
            if !cancel.is_cancelled() {
                self.track_pdf_page(&content);
                let _ = tx.send(AppEvent::PreviewLoaded {
                    req: *req,
                    path: path.clone(),
                    result: Ok(content),
                });
            }
            return true;
        }
        if let Some(content) = peek_pdf(&self.vfs, path, *width, PREVIEW_PDF_BUDGET, cancel) {
            let _ = tx.send(AppEvent::PreviewLoaded {
                req: *req,
                path: path.clone(),
                result: Ok(content),
            });
            return true;
        }
        let result = load_preview(&self.vfs, path, opts, cancel).map(|content| {
            if *mode == ViewMode::Formatted {
                format_document(content, &path.path, *width, style)
            } else {
                highlight_text(content, &path.path, style)
            }
        });
        if cancel.is_cancelled() {
            return true;
        }
        let _ = tx.send(AppEvent::PreviewLoaded {
            req: *req,
            path: path.clone(),
            result,
        });
        true
    }
}

pub const PREVIEW_MAX_PDF_BYTES: u64 = 32 * 1024 * 1024;
pub const PREVIEW_PDF_PAGES: usize = 3;
pub const PREVIEW_PDF_BUDGET: Duration = Duration::from_secs(2);

#[must_use]
pub fn peek_pdf_page(
    registry: &VfsRegistry,
    path: &VPath,
    width_px: u32,
    limits: RasterLimits,
    budget: Duration,
    cancel: &CancelToken,
) -> Option<PreviewContent> {
    if !crate::doc::is_pdf(&path.path) {
        return None;
    }
    let vfs = registry.resolve(path).ok()?;
    let size = vfs.metadata(&path.path).ok()?.size;
    if size > PREVIEW_MAX_PDF_BYTES {
        return None;
    }
    let bytes = crate::doc::read_pdf_bytes(vfs.as_ref(), &path.path).ok()?;
    if cancel.is_cancelled() {
        return None;
    }
    let raster = HayroRaster::with_timeout(budget);
    Some(pdf_page_peek(&raster, bytes, width_px, limits))
}

#[must_use]
pub fn pdf_page_peek(
    backend: &dyn PdfRaster,
    bytes: Vec<u8>,
    width_px: u32,
    limits: RasterLimits,
) -> PreviewContent {
    let mut doc = match backend.open(Arc::new(bytes)) {
        Ok(doc) => doc,
        Err(message) => return PreviewContent::Error(message),
    };
    let total_pages = doc.page_count();
    let Some(first_size) = doc.page_sizes().first().copied() else {
        return PreviewContent::Error(crate::doc::PDF_NO_PAGES.to_owned());
    };
    #[allow(clippy::cast_precision_loss)]
    let target_w = width_px.clamp(120, 2048) as f32;
    let wanted = (target_w / first_size.width_pt.max(1.0)).clamp(0.1, 4.0);
    let scale_milli = clamped_scale_milli(PageSizePt::from_page_size(first_size), wanted, limits);
    #[allow(clippy::cast_precision_loss)]
    let scale = scale_milli as f32 / 1000.0;
    match doc.render(0, scale, PageRotation::Deg0) {
        PageRenderResult::Rendered(page) => PreviewContent::PdfPage {
            page: Arc::new(page),
            total_pages,
        },
        PageRenderResult::Placeholder(placeholder) => {
            PreviewContent::Error(format!("{} — {}", placeholder.message, placeholder.hint))
        }
    }
}

#[must_use]
pub fn peek_pdf(
    registry: &VfsRegistry,
    path: &VPath,
    width: usize,
    budget: Duration,
    cancel: &CancelToken,
) -> Option<PreviewContent> {
    if !crate::doc::is_pdf(&path.path) {
        return None;
    }
    let vfs = registry.resolve(path).ok()?;
    let size = vfs.metadata(&path.path).ok()?.size;
    if size > PREVIEW_MAX_PDF_BYTES {
        return None;
    }
    let bytes = crate::doc::read_pdf_bytes(vfs.as_ref(), &path.path).ok()?;
    Some(pdf_peek(
        &PdfExtract,
        &bytes,
        width,
        budget,
        cancel,
        path.path.file_name(),
    ))
}

#[must_use]
pub fn pdf_peek(
    backend: &dyn PdfBackend,
    bytes: &[u8],
    width: usize,
    budget: Duration,
    cancel: &CancelToken,
    name: Option<&std::ffi::OsStr>,
) -> PreviewContent {
    let started = Instant::now();
    let mut reader = match backend.open(bytes) {
        Ok(reader) => reader,
        Err(message) => return PreviewContent::Error(message),
    };
    let total = reader.count();
    let mut pages = Vec::new();
    let mut lines = 0;
    while pages.len() < total.min(PREVIEW_PDF_PAGES)
        && lines < PREVIEW_MAX_DOC_LINES
        && (pages.is_empty() || started.elapsed() < budget)
        && !cancel.is_cancelled()
    {
        pages.push(match reader.page_text(pages.len()) {
            Ok(text) => PageText::Text(text),
            Err(reason) => PageText::Failed(reason),
        });
        lines = pdf::layout(&pages, width).len();
    }
    let mut doc = pdf::layout(&pages, width);
    let over = doc.lines.len() > PREVIEW_MAX_DOC_LINES;
    doc.lines.truncate(PREVIEW_MAX_DOC_LINES);
    doc.meta.title = name.map(|name| name.to_string_lossy().into_owned());
    PreviewContent::Document {
        doc: Arc::new(doc),
        truncated: over || pages.len() < total,
    }
}

#[must_use]
pub fn format_document(
    content: PreviewContent,
    path: &std::path::Path,
    width: usize,
    style: CodeStyle,
) -> PreviewContent {
    let render = match classify_by_extension(path) {
        Some(OpenTarget::Markdown) => markdown::render,
        Some(OpenTarget::Html) => html::render,
        _ => return highlight_text(content, path, style),
    };
    let PreviewContent::Text { lines, truncated } = content else {
        return content;
    };
    let text: String = lines.iter().map(|line| line.text() + "\n").collect();
    let mut doc = render(&text, width, style);
    let over = doc.lines.len() > PREVIEW_MAX_DOC_LINES;
    doc.lines.truncate(PREVIEW_MAX_DOC_LINES);
    doc.outline.retain(|item| item.line < PREVIEW_MAX_DOC_LINES);
    doc.links.retain(|link| link.line < PREVIEW_MAX_DOC_LINES);
    doc.meta.title = path.file_name().map(|name| name.to_string_lossy().into_owned());
    PreviewContent::Document {
        doc: Arc::new(doc),
        truncated: truncated || over,
    }
}

#[must_use]
pub fn highlight_text(content: PreviewContent, path: &std::path::Path, style: CodeStyle) -> PreviewContent {
    match content {
        PreviewContent::Text { lines, truncated } => {
            let over = lines.len() > PREVIEW_MAX_TEXT_LINES;
            let texts: Vec<String> = lines
                .iter()
                .take(PREVIEW_MAX_TEXT_LINES)
                .map(SLine::text)
                .collect();
            PreviewContent::Text {
                lines: highlight_head(path, &texts, style),
                truncated: truncated || over,
            }
        }
        other => other,
    }
}

pub fn load_preview(
    registry: &VfsRegistry,
    vpath: &VPath,
    opts: &ListOptions,
    cancel: &CancelToken,
) -> Result<PreviewContent, String> {
    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }
    let vfs = registry
        .resolve(vpath)
        .map_err(|err| format!("{}: {err}", vpath.path.display()))?;
    load_preview_with_vfs(vfs.as_ref(), &vpath.path, opts, cancel)
}

pub fn load_preview_with_vfs(
    vfs: &dyn VirtualFs,
    path: &std::path::Path,
    opts: &ListOptions,
    cancel: &CancelToken,
) -> Result<PreviewContent, String> {
    let smeta = vfs
        .symlink_metadata(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;

    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }

    if is_dir_like(smeta.kind) {
        let entries =
            listing::list_dir(vfs, path, opts).map_err(|err| format!("{}: {err}", path.display()))?;
        let total = entries.len();
        let truncated = total > PREVIEW_MAX_DIR_ENTRIES;
        let preview_entries = entries
            .into_iter()
            .take(PREVIEW_MAX_DIR_ENTRIES)
            .map(|e| PreviewDirEntry {
                name: e.name,
                kind: e.kind,
                is_hidden: e.is_hidden,
            })
            .collect();
        return Ok(PreviewContent::Directory {
            entries: preview_entries,
            total,
            truncated,
        });
    }

    let is_readable_file = matches!(
        smeta.kind,
        EntryKind::File
            | EntryKind::Link {
                target_is_dir: false,
                broken: false
            }
    );
    if !is_readable_file {
        return Ok(PreviewContent::Metadata(PreviewMeta {
            kind: smeta.kind,
            type_label: entry_kind_label(smeta.kind).to_owned(),
            size: Some(smeta.size),
            mtime: smeta.mtime,
            perms: smeta.perms,
            link_target: smeta.link_target,
        }));
    }

    let target_meta = if matches!(smeta.kind, EntryKind::Link { .. }) {
        vfs.metadata(path).unwrap_or(smeta.clone())
    } else {
        smeta.clone()
    };

    let reader = vfs
        .open_read(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let cap = usize::try_from(target_meta.size.min(PREVIEW_MAX_BYTES as u64)).unwrap_or(0);
    let mut buf = Vec::with_capacity(cap);
    reader
        .take(PREVIEW_MAX_BYTES as u64)
        .read_to_end(&mut buf)
        .map_err(|err| format!("{}: {err}", path.display()))?;

    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }

    if let Some((format, width, height)) = parse_image_header(&buf) {
        return Ok(PreviewContent::Image {
            format,
            width,
            height,
            size: target_meta.size,
            mtime: target_meta.mtime,
            perms: target_meta.perms,
        });
    }

    let truncated_bytes = target_meta.size > PREVIEW_MAX_BYTES as u64;
    if !is_binary_magic(&buf)
        && let Some(text) = decode_preview_utf8(&buf, truncated_bytes)
    {
        let max_lines = if matches!(
            classify_by_extension(path),
            Some(OpenTarget::Markdown | OpenTarget::Html)
        ) {
            usize::MAX
        } else {
            PREVIEW_MAX_TEXT_LINES
        };
        let mut lines = Vec::new();
        let mut truncated_lines = false;
        for line in text.lines() {
            if lines.len() >= max_lines {
                truncated_lines = true;
                break;
            }
            lines.push(SLine::plain(sanitize_text_line(line), lines.len()));
        }
        return Ok(PreviewContent::Text {
            lines,
            truncated: truncated_bytes || truncated_lines,
        });
    }

    Ok(PreviewContent::Metadata(PreviewMeta {
        kind: smeta.kind,
        type_label: binary_type_label(&buf).to_owned(),
        size: Some(target_meta.size),
        mtime: target_meta.mtime,
        perms: target_meta.perms,
        link_target: smeta.link_target,
    }))
}

fn entry_kind_label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::File => "File",
        EntryKind::Dir => "Directory",
        EntryKind::Link { broken: true, .. } => "Broken symlink",
        EntryKind::Link { .. } => "Symlink",
        EntryKind::Fifo => "Named pipe (FIFO)",
        EntryKind::Socket => "Socket",
        EntryKind::BlockDevice => "Block device",
        EntryKind::CharDevice => "Character device",
        EntryKind::Other | EntryKind::Unknown => "Special file",
    }
}

fn is_binary_magic(buf: &[u8]) -> bool {
    buf.starts_with(b"%PDF-")
        || buf.starts_with(b"PK\x03\x04")
        || buf.starts_with(b"\x1f\x8b")
        || buf.starts_with(b"7z\xbc\xaf\x27\x1c")
        || buf.starts_with(b"\x7fELF")
        || buf.starts_with(b"\x00asm")
}

fn binary_type_label(buf: &[u8]) -> &'static str {
    if buf.starts_with(b"%PDF-") {
        "PDF document"
    } else if buf.starts_with(b"PK\x03\x04") {
        "ZIP archive"
    } else if buf.starts_with(b"\x1f\x8b") {
        "Gzip archive"
    } else if buf.starts_with(b"7z\xbc\xaf\x27\x1c") {
        "7z archive"
    } else if buf.starts_with(b"\x7fELF") {
        "ELF binary"
    } else if buf.starts_with(b"\x00asm") {
        "WebAssembly binary"
    } else {
        "Binary file"
    }
}

fn decode_preview_utf8(buf: &[u8], truncated: bool) -> Option<&str> {
    if buf.contains(&0) {
        return None;
    }
    match std::str::from_utf8(buf) {
        Ok(s) => Some(s),
        Err(err) if truncated && err.error_len().is_none() => {
            std::str::from_utf8(&buf[..err.valid_up_to()]).ok()
        }
        Err(_) => None,
    }
}

fn sanitize_text_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        if ch == '\t' {
            out.push_str("    ");
        } else if ch.is_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::{self, Read, Seek, SeekFrom, Write as _};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use clifexp_platform::vfs::{BackendId, MemFs, ReadSeek, VDirEntry, VMetadata, VfsCaps, WriteOpts};

    use clifexp_render::pdf::{PageSize, PdfRasterDoc};

    use super::*;
    use crate::event::{EffectRegistry, WorkerPool};
    use crate::state::ReqSlot;

    struct SizedDoc {
        sizes: Vec<PageSize>,
    }

    impl PdfRasterDoc for SizedDoc {
        fn page_count(&self) -> usize {
            self.sizes.len()
        }

        fn page_sizes(&self) -> &[PageSize] {
            &self.sizes
        }

        fn render(&mut self, page: usize, scale: f32, _rotation: PageRotation) -> PageRenderResult {
            let size = self.sizes[page];
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (width, height) = (
                (size.width_pt * scale).ceil() as u32,
                (size.height_pt * scale).ceil() as u32,
            );
            PageRenderResult::Rendered(RenderedPage {
                width,
                height,
                rgba: vec![255; width as usize * height as usize * 4],
            })
        }
    }

    struct SizedRaster(PageSize);

    impl PdfRaster for SizedRaster {
        fn open(&self, _bytes: Arc<Vec<u8>>) -> Result<Box<dyn PdfRasterDoc>, String> {
            Ok(Box::new(SizedDoc {
                sizes: vec![self.0; 3],
            }))
        }
    }

    fn preview_page(content: &PreviewContent) -> &Arc<RenderedPage> {
        match content {
            PreviewContent::PdfPage { page, .. } => page,
            other => panic!("not a PDF page: {other:?}"),
        }
    }

    #[test]
    fn pdf_first_page_peek_fits_the_texture_limit_and_the_page_byte_cap() {
        let letter = SizedRaster(PageSize {
            width_pt: 612.0,
            height_pt: 792.0,
        });
        for side in [2048_u32, 4096] {
            let limits = RasterLimits::new(side, 8 << 20);
            let content = pdf_page_peek(&letter, Vec::new(), 2048, limits);
            let page = preview_page(&content);
            assert!(
                page.width <= side && page.height <= side,
                "{}x{}",
                page.width,
                page.height
            );
            assert!(page.byte_len() <= 8 << 20, "{}", page.byte_len());
        }
        let strip = SizedRaster(PageSize {
            width_pt: 50.0,
            height_pt: 20_000.0,
        });
        let content = pdf_page_peek(&strip, Vec::new(), 400, RasterLimits::new(2048, usize::MAX));
        let page = preview_page(&content);
        assert!(
            page.width <= 2048 && page.height <= 2048,
            "{}x{}",
            page.width,
            page.height
        );
    }

    #[test]
    fn the_preview_handler_counts_its_page_in_the_shared_pdf_cache() {
        let cache: SharedPdfPageCache = Arc::new(std::sync::Mutex::new(
            crate::pdf_raster::PdfPageCache::new(1 << 20),
        ));
        let handler = LoadPreviewHandler::with_pdf_cache(Arc::new(VfsRegistry::new()), Arc::clone(&cache));
        let raster = SizedRaster(PageSize {
            width_pt: 100.0,
            height_pt: 100.0,
        });
        let content = pdf_page_peek(&raster, Vec::new(), 200, RasterLimits::for_budget(2048, 1 << 20));
        handler.track_pdf_page(&content);
        let bytes = preview_page(&content).byte_len();
        assert!(bytes > 0);
        assert_eq!(cache.lock().unwrap().live_bytes(), bytes);
        assert_eq!(handler.pdf_budget(), 1 << 20);
        drop(content);
        assert_eq!(cache.lock().unwrap().live_bytes(), 0);
    }

    struct CountingReader {
        inner: Box<dyn ReadSeek + Send>,
        bytes_read: Arc<AtomicUsize>,
    }

    impl Read for CountingReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.bytes_read.fetch_add(n, Ordering::Relaxed);
            Ok(n)
        }
    }

    impl Seek for CountingReader {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.inner.seek(pos)
        }
    }

    struct CountingFs {
        inner: MemFs,
        bytes_read: Arc<AtomicUsize>,
    }

    impl VirtualFs for CountingFs {
        fn id(&self) -> BackendId {
            BackendId::Remote("counting".to_owned())
        }

        fn capabilities(&self) -> VfsCaps {
            self.inner.capabilities()
        }

        fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>> {
            self.inner.read_dir(p)
        }

        fn metadata(&self, p: &Path) -> io::Result<VMetadata> {
            self.inner.metadata(p)
        }

        fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata> {
            self.inner.symlink_metadata(p)
        }

        fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>> {
            let inner = self.inner.open_read(p)?;
            Ok(Box::new(CountingReader {
                inner,
                bytes_read: Arc::clone(&self.bytes_read),
            }))
        }

        fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn io::Write + Send>> {
            self.inner.create_write(p, opts)
        }

        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.inner.rename(from, to)
        }

        fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64> {
            self.inner.copy_file(from, to, progress)
        }

        fn remove_file(&self, p: &Path) -> io::Result<()> {
            self.inner.remove_file(p)
        }

        fn remove_dir(&self, p: &Path) -> io::Result<()> {
            self.inner.remove_dir(p)
        }

        fn create_dir(&self, p: &Path) -> io::Result<()> {
            self.inner.create_dir(p)
        }

        fn set_times(
            &self,
            p: &Path,
            atime: Option<SystemTime>,
            mtime: Option<SystemTime>,
        ) -> io::Result<()> {
            self.inner.set_times(p, atime, mtime)
        }

        fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
            self.inner.canonicalize(p)
        }
    }

    #[test]
    fn preview_reads_at_most_64kb() {
        let bytes_read = Arc::new(AtomicUsize::new(0));
        let fs = CountingFs {
            inner: MemFs::new(),
            bytes_read: Arc::clone(&bytes_read),
        };
        let payload = "hello world line\n".repeat(10_000);
        assert!(payload.len() > PREVIEW_MAX_BYTES * 2);
        {
            let mut w = fs
                .create_write(Path::new("/big.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(payload.as_bytes()).unwrap();
        }

        let cancel = CancelToken::new();
        let content =
            load_preview_with_vfs(&fs, Path::new("/big.txt"), &ListOptions::default(), &cancel).unwrap();
        assert!(bytes_read.load(Ordering::Relaxed) <= PREVIEW_MAX_BYTES);
        match content {
            PreviewContent::Text { lines, truncated } => {
                assert!(truncated);
                assert!(!lines.is_empty());
                assert_eq!(lines[0].text(), "hello world line");
            }
            other => panic!("expected Text preview, got {other:?}"),
        }
    }

    fn text_content(text: &str) -> PreviewContent {
        PreviewContent::Text {
            lines: text
                .lines()
                .enumerate()
                .map(|(n, line)| SLine::plain(line, n))
                .collect(),
            truncated: false,
        }
    }

    const TEST_BUDGET: Duration = Duration::from_mins(1);

    #[test]
    fn pdf_peeks_extract_the_first_pages_and_report_the_rest() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../clifexp-render/tests/fixtures/pdf");
        let registry = VfsRegistry::with_local();
        let cancel = CancelToken::new();
        let large = VPath::local(fixtures.join("large.pdf"));
        let Some(PreviewContent::Document { doc, truncated }) =
            peek_pdf(&registry, &large, 40, TEST_BUDGET, &cancel)
        else {
            panic!("expected a document peek");
        };
        assert!(truncated);
        assert_eq!(doc.pages.len(), PREVIEW_PDF_PAGES);
        assert!(doc.plain_text().contains("Page 1. The large document"));
        let short = VPath::local(fixtures.join("text-heavy.pdf"));
        let Some(PreviewContent::Document { doc, truncated }) =
            peek_pdf(&registry, &short, 60, TEST_BUDGET, &cancel)
        else {
            panic!("expected a document peek");
        };
        assert!(!truncated);
        assert_eq!(doc.pages.len(), 2);
        let locked = VPath::local(fixtures.join("encrypted.pdf"));
        assert_eq!(
            peek_pdf(&registry, &locked, 40, TEST_BUDGET, &cancel),
            Some(PreviewContent::Error(pdf::ENCRYPTED.to_owned()))
        );
        assert_eq!(
            peek_pdf(
                &registry,
                &VPath::local("/tmp/notes.md"),
                40,
                TEST_BUDGET,
                &cancel
            ),
            None
        );
    }

    #[test]
    fn markdown_peeks_render_formatted_and_cap_at_400_lines() {
        let body: String = (0..300)
            .map(|n| format!("# Heading {n}\n\nParagraph {n}.\n\n"))
            .collect();
        let content = format_document(text_content(&body), Path::new("/a.md"), 40, CodeStyle::terminal());
        let PreviewContent::Document { doc, truncated } = content else {
            panic!("expected a document peek");
        };
        assert!(truncated);
        assert_eq!(doc.lines.len(), PREVIEW_MAX_DOC_LINES);
        assert_eq!(doc.lines[0].text(), "Heading 0");
        assert_eq!(doc.meta.wrap_width, 40);
        assert!(doc.outline.iter().all(|item| item.line < PREVIEW_MAX_DOC_LINES));
        let short = format_document(
            text_content("# One\n\ntext\n"),
            Path::new("/a.md"),
            40,
            CodeStyle::terminal(),
        );
        assert!(matches!(short, PreviewContent::Document { truncated: false, .. }));
    }

    #[test]
    fn source_mode_and_code_files_stay_highlighted_text_capped_at_200_lines() {
        let body: String = (0..300).map(|n| format!("line {n}\n")).collect();
        let code = format_document(text_content(&body), Path::new("/a.rs"), 40, CodeStyle::terminal());
        assert!(
            matches!(&code, PreviewContent::Text { lines, truncated: true } if lines.len() == PREVIEW_MAX_TEXT_LINES)
        );
        let source = highlight_text(text_content(&body), Path::new("/a.md"), CodeStyle::terminal());
        assert!(
            matches!(&source, PreviewContent::Text { lines, truncated: true } if lines.len() == PREVIEW_MAX_TEXT_LINES)
        );
    }

    #[test]
    fn html_peeks_skip_scripts_styles_and_remote_resources() {
        let page = "<html><head><link rel=stylesheet href=https://cdn.example/x.css>\n<style>body{color:red}</style>\n\
            <script src=https://cdn.example/x.js></script><script>alert(1)</script></head>\n\
            <body><h1>Title</h1><p>Text <img src=https://cdn.example/x.png alt=Logo></p></body></html>\n";
        let content = format_document(
            text_content(page),
            Path::new("/p.html"),
            60,
            CodeStyle::terminal(),
        );
        let PreviewContent::Document { doc, .. } = content else {
            panic!("expected a document peek");
        };
        let text = doc.plain_text();
        assert_eq!(text, "Title\n\nText [image: Logo]");
        assert!(doc.links.is_empty());
    }

    #[test]
    fn preview_loads_directory_and_binary_metadata() {
        let mem = MemFs::new();
        mem.create_dir(Path::new("/sub")).unwrap();
        {
            let mut w = mem
                .create_write(Path::new("/sub/notes.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(b"line1\nline2\n").unwrap();
        }
        {
            let mut w = mem
                .create_write(Path::new("/blob.bin"), WriteOpts::default())
                .unwrap();
            w.write_all(&[0x7f, b'E', b'L', b'F', 0, 1, 2, 3]).unwrap();
        }

        let cancel = CancelToken::new();
        let dir = load_preview_with_vfs(&mem, Path::new("/sub"), &ListOptions::default(), &cancel).unwrap();
        match dir {
            PreviewContent::Directory {
                entries,
                total,
                truncated,
            } => {
                assert_eq!(total, 1);
                assert!(!truncated);
                assert_eq!(entries[0].name, "notes.txt");
            }
            other => panic!("expected Directory preview, got {other:?}"),
        }

        let bin =
            load_preview_with_vfs(&mem, Path::new("/blob.bin"), &ListOptions::default(), &cancel).unwrap();
        match bin {
            PreviewContent::Metadata(meta) => {
                assert_eq!(meta.type_label, "ELF binary");
                assert_eq!(meta.size, Some(8));
            }
            other => panic!("expected Metadata preview, got {other:?}"),
        }
    }

    #[test]
    fn parses_png_gif_bmp_webp_jpeg_headers() {
        let mut png = vec![0u8; 24];
        png[0..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[12..16].copy_from_slice(b"IHDR");
        png[16..20].copy_from_slice(&1920u32.to_be_bytes());
        png[20..24].copy_from_slice(&1080u32.to_be_bytes());
        assert_eq!(parse_image_header(&png), Some((ImageFormat::Png, 1920, 1080)));

        let mut gif = vec![0u8; 10];
        gif[0..6].copy_from_slice(b"GIF89a");
        gif[6..8].copy_from_slice(&320u16.to_le_bytes());
        gif[8..10].copy_from_slice(&240u16.to_le_bytes());
        assert_eq!(parse_image_header(&gif), Some((ImageFormat::Gif, 320, 240)));

        let mut bmp = vec![0u8; 26];
        bmp[0..2].copy_from_slice(b"BM");
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&640i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&(-480i32).to_le_bytes());
        assert_eq!(parse_image_header(&bmp), Some((ImageFormat::Bmp, 640, 480)));

        let mut webp = vec![0u8; 30];
        webp[0..4].copy_from_slice(b"RIFF");
        webp[8..12].copy_from_slice(b"WEBP");
        webp[12..16].copy_from_slice(b"VP8L");
        webp[20] = 0x2f;
        let bits = (800u32 - 1) | ((600u32 - 1) << 14);
        webp[21..25].copy_from_slice(&bits.to_le_bytes());
        assert_eq!(parse_image_header(&webp), Some((ImageFormat::WebP, 800, 600)));

        let jpeg = [
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x08, 0x08, 0x02, 0x58, 0x03, 0x20, 0x01, 0xff, 0xd9,
        ];
        assert_eq!(parse_image_header(&jpeg), Some((ImageFormat::Jpeg, 800, 600)));
    }

    #[test]
    fn load_preview_handler_runs_async_on_worker_pool() {
        let mem = Arc::new(MemFs::new());
        {
            let mut w = mem
                .create_write(Path::new("/hello.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(b"hi from worker\n").unwrap();
        }
        let mut vfs_reg = VfsRegistry::new();
        vfs_reg.register(mem);
        let mut eff_reg = EffectRegistry::new();
        eff_reg.register(LoadPreviewHandler::new(Arc::new(vfs_reg)));

        let (tx, rx) = crossbeam_channel::unbounded();
        let pool = WorkerPool::new(2, eff_reg, &tx, |message| AppEvent::WorkerError { message }).unwrap();

        let mut slot = ReqSlot::new();
        let req = slot.next();
        let path = VPath {
            backend: BackendId::Remote("mem".to_owned()),
            path: PathBuf::from("/hello.txt"),
        };
        pool.submit(Effect::LoadPreview {
            req,
            path: path.clone(),
            opts: ListOptions::default(),
            theme: "terminal".to_owned(),
            width: 40,
            mode: ViewMode::Formatted,
            pdf_preview_px: None,
            pdf_max_side: crate::pdf_raster::PDF_DEFAULT_TEXTURE_SIDE,
        });

        let ev = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        match ev {
            AppEvent::PreviewLoaded {
                req: got_req,
                path: got_path,
                result,
            } => {
                assert_eq!(got_req, req);
                assert_eq!(got_path, path);
                assert_eq!(
                    result.unwrap(),
                    PreviewContent::Text {
                        lines: vec![SLine::plain("hi from worker", 0)],
                        truncated: false,
                    }
                );
            }
            other => panic!("unexpected event: {other:?}"),
        }

        pool.shutdown();
    }
}
