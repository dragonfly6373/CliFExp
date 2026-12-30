use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use clifexp_platform::vfs::{VPath, VfsRegistry};
use clifexp_render::pdf::{
    HayroRaster, MAX_RASTER_DIM, PageRenderResult, PageRotation, PageSize, PdfOutlineItem, PdfRaster,
    PdfRasterDoc, extract_outline,
};
use crossbeam_channel::Sender;

use crate::doc::read_pdf_bytes;
use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub const DESKTOP_PDF_CACHE_BYTES: usize = 256 * 1024 * 1024;
pub const TUI_PDF_CACHE_BYTES: usize = 64 * 1024 * 1024;
pub const PDF_THUMBNAIL_WIDTH_PX: u32 = 160;
pub const PDF_OPEN_DOC_CACHE_CAPACITY: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageSizePt {
    pub width_centipt: u32,
    pub height_centipt: u32,
}

impl PageSizePt {
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn from_pt(width_pt: f32, height_pt: f32) -> Self {
        let to_centipt = |value: f32| {
            if value.is_finite() && value > 0.0 {
                (value * 100.0).round().clamp(100.0, 2_000_000_000.0) as u32
            } else {
                100
            }
        };
        Self {
            width_centipt: to_centipt(width_pt),
            height_centipt: to_centipt(height_pt),
        }
    }

    #[must_use]
    pub fn from_page_size(size: PageSize) -> Self {
        Self::from_pt(size.width_pt, size.height_pt)
    }

    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub const fn width_pt(self) -> f32 {
        self.width_centipt as f32 / 100.0
    }

    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub const fn height_pt(self) -> f32 {
        self.height_centipt as f32 / 100.0
    }

    #[must_use]
    pub const fn rotated(self, rotation: PageRotation) -> Self {
        match rotation {
            PageRotation::Deg0 | PageRotation::Deg180 => self,
            PageRotation::Deg90 | PageRotation::Deg270 => Self {
                width_centipt: self.height_centipt,
                height_centipt: self.width_centipt,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfDocumentInfo {
    pub page_sizes: Vec<PageSizePt>,
    pub outline: Vec<PdfOutlineItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PdfPageRequest {
    pub page: usize,
    pub scale_milli: u32,
    pub rotation: PageRotation,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PdfPageKey {
    pub path: PathBuf,
    pub mtime: Option<SystemTime>,
    pub page: usize,
    pub scale_milli: u32,
    pub rotation: PageRotation,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PdfCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub renders: u64,
    pub evictions: u64,
}

#[derive(Debug)]
pub struct PdfPageCache {
    entries: VecDeque<(PdfPageKey, Arc<PageRenderResult>, usize)>,
    used_bytes: usize,
    max_bytes: usize,
    stats: PdfCacheStats,
}

impl Default for PdfPageCache {
    fn default() -> Self {
        Self::new(DESKTOP_PDF_CACHE_BYTES)
    }
}

impl PdfPageCache {
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            used_bytes: 0,
            max_bytes,
            stats: PdfCacheStats::default(),
        }
    }

    pub fn get(&mut self, key: &PdfPageKey) -> Option<Arc<PageRenderResult>> {
        let Some(pos) = self.entries.iter().position(|(k, _, _)| k == key) else {
            self.stats.misses += 1;
            return None;
        };
        self.stats.hits += 1;
        let entry = self.entries.remove(pos)?;
        let result = Arc::clone(&entry.1);
        self.entries.push_back(entry);
        Some(result)
    }

    pub fn insert(&mut self, key: PdfPageKey, result: Arc<PageRenderResult>) {
        let bytes = result.byte_len();
        if let Some(pos) = self.entries.iter().position(|(k, _, _)| *k == key)
            && let Some((_, _, old_bytes)) = self.entries.remove(pos)
        {
            self.used_bytes = self.used_bytes.saturating_sub(old_bytes);
        }
        if bytes > self.max_bytes {
            return;
        }
        while self.used_bytes.saturating_add(bytes) > self.max_bytes {
            let Some((_, _, evicted_bytes)) = self.entries.pop_front() else {
                break;
            };
            self.used_bytes = self.used_bytes.saturating_sub(evicted_bytes);
            self.stats.evictions += 1;
        }
        self.used_bytes = self.used_bytes.saturating_add(bytes);
        self.entries.push_back((key, result, bytes));
    }

    pub fn clear_path(&mut self, path: &Path) {
        let mut kept = VecDeque::with_capacity(self.entries.len());
        let mut used = 0usize;
        for entry in self.entries.drain(..) {
            if entry.0.path != path {
                used = used.saturating_add(entry.2);
                kept.push_back(entry);
            }
        }
        self.entries = kept;
        self.used_bytes = used;
    }

    #[must_use]
    pub fn contains(&self, key: &PdfPageKey) -> bool {
        self.entries.iter().any(|(k, _, _)| k == key)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub const fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[must_use]
    pub const fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    #[must_use]
    pub const fn stats(&self) -> PdfCacheStats {
        self.stats
    }

    fn record_render(&mut self) {
        self.stats.renders += 1;
    }
}

pub type SharedPdfPageCache = Arc<Mutex<PdfPageCache>>;
type SharedRasterDoc = Arc<Mutex<Box<dyn PdfRasterDoc>>>;
type OpenedDoc = (SharedRasterDoc, Vec<PageSizePt>, Vec<PdfOutlineItem>);

struct OpenDocEntry {
    path: PathBuf,
    mtime: Option<SystemTime>,
    sizes: Vec<PageSizePt>,
    doc: SharedRasterDoc,
}

pub struct PdfRasterHandler {
    vfs: Arc<VfsRegistry>,
    backend: Arc<dyn PdfRaster>,
    cache: SharedPdfPageCache,
    docs: Mutex<VecDeque<OpenDocEntry>>,
}

impl PdfRasterHandler {
    #[must_use]
    pub fn new(vfs: Arc<VfsRegistry>, max_cache_bytes: usize) -> Self {
        Self::with_backend(vfs, Arc::new(HayroRaster::default()), max_cache_bytes)
    }

    #[must_use]
    pub fn with_backend(vfs: Arc<VfsRegistry>, backend: Arc<dyn PdfRaster>, max_cache_bytes: usize) -> Self {
        Self {
            vfs,
            backend,
            cache: Arc::new(Mutex::new(PdfPageCache::new(max_cache_bytes))),
            docs: Mutex::new(VecDeque::with_capacity(PDF_OPEN_DOC_CACHE_CAPACITY)),
        }
    }

    #[must_use]
    pub fn cache(&self) -> SharedPdfPageCache {
        Arc::clone(&self.cache)
    }

    fn lock_cache(&self) -> std::sync::MutexGuard<'_, PdfPageCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_docs(&self) -> std::sync::MutexGuard<'_, VecDeque<OpenDocEntry>> {
        self.docs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file_mtime(&self, vpath: &VPath) -> Option<SystemTime> {
        self.vfs
            .resolve(vpath)
            .ok()
            .and_then(|vfs| vfs.metadata(&vpath.path).ok())
            .and_then(|meta| meta.mtime)
    }

    fn evict_path(&self, path: &Path) {
        self.lock_docs().retain(|entry| entry.path != path);
        self.lock_cache().clear_path(path);
    }

    fn open_doc(&self, vpath: &VPath, reload: bool) -> Result<OpenedDoc, String> {
        if reload {
            self.evict_path(&vpath.path);
        }
        let vfs = self
            .vfs
            .resolve(vpath)
            .map_err(|err| format!("{}: {err}", vpath.path.display()))?;
        let mtime = vfs.metadata(&vpath.path).ok().and_then(|meta| meta.mtime);
        let bytes = read_pdf_bytes(vfs.as_ref(), &vpath.path)?;
        let outline = extract_outline(&bytes);
        let doc = self.backend.open(Arc::new(bytes))?;
        let sizes: Vec<PageSizePt> = doc
            .page_sizes()
            .iter()
            .copied()
            .map(PageSizePt::from_page_size)
            .collect();
        let shared = Arc::new(Mutex::new(doc));
        self.insert_open_doc(vpath.path.clone(), mtime, sizes.clone(), Arc::clone(&shared));
        Ok((shared, sizes, outline))
    }

    fn insert_open_doc(
        &self,
        path: PathBuf,
        mtime: Option<SystemTime>,
        sizes: Vec<PageSizePt>,
        doc: SharedRasterDoc,
    ) {
        let mut docs = self.lock_docs();
        docs.retain(|entry| entry.path != path);
        while docs.len() >= PDF_OPEN_DOC_CACHE_CAPACITY {
            let _ = docs.pop_front();
        }
        docs.push_back(OpenDocEntry {
            path,
            mtime,
            sizes,
            doc,
        });
    }

    fn get_or_open_doc(
        &self,
        vpath: &VPath,
        mtime: Option<SystemTime>,
    ) -> Result<(SharedRasterDoc, Vec<PageSizePt>), String> {
        {
            let mut docs = self.lock_docs();
            if let Some(pos) = docs
                .iter()
                .position(|entry| entry.path == vpath.path && entry.mtime == mtime)
                && let Some(entry) = docs.remove(pos)
            {
                let doc = Arc::clone(&entry.doc);
                let sizes = entry.sizes.clone();
                docs.push_back(entry);
                return Ok((doc, sizes));
            }
        }
        let (doc, sizes, _) = self.open_doc(vpath, false)?;
        Ok((doc, sizes))
    }

    fn render_page(
        &self,
        vpath: &VPath,
        mtime: Option<SystemTime>,
        page: usize,
        scale_milli: u32,
        rotation: PageRotation,
        cancel: &CancelToken,
    ) -> Option<Arc<PageRenderResult>> {
        let key = PdfPageKey {
            path: vpath.path.clone(),
            mtime,
            page,
            scale_milli,
            rotation,
        };
        if let Some(cached) = self.lock_cache().get(&key) {
            return Some(cached);
        }
        if cancel.is_cancelled() {
            return None;
        }
        let (doc, _) = match self.get_or_open_doc(vpath, mtime) {
            Ok(doc) => doc,
            Err(reason) => {
                return Some(Arc::new(PageRenderResult::Placeholder(
                    clifexp_render::pdf::PagePlaceholder::new(page, 595, 842, reason),
                )));
            }
        };
        if cancel.is_cancelled() {
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        let scale = scale_milli as f32 / 1000.0;
        let rendered = {
            let mut guard = doc.lock().unwrap_or_else(PoisonError::into_inner);
            guard.render(page, scale, rotation)
        };
        let result = Arc::new(rendered);
        let mut cache = self.lock_cache();
        cache.record_render();
        cache.insert(key, Arc::clone(&result));
        drop(cache);
        if cancel.is_cancelled() {
            return None;
        }
        Some(result)
    }
}

#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn clamped_scale_milli(size: PageSizePt, requested_scale: f32) -> u32 {
    let safe = if requested_scale.is_finite() && requested_scale > 0.0 {
        requested_scale
    } else {
        1.0
    };
    let max_side = size.width_pt().max(size.height_pt()).max(1.0);
    let capped = safe.min(MAX_RASTER_DIM as f32 / max_side);
    (capped * 1000.0).round().clamp(50.0, 16_000.0) as u32
}

impl EffectHandler<Effect, AppEvent> for PdfRasterHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        match effect {
            Effect::OpenPdfRaster {
                host,
                req,
                path,
                reload,
            } => {
                if cancel.is_cancelled() {
                    return true;
                }
                let result = self
                    .open_doc(path, *reload)
                    .map(|(_, page_sizes, outline)| PdfDocumentInfo { page_sizes, outline });
                if !cancel.is_cancelled() {
                    let _ = tx.send(AppEvent::PdfOpened {
                        host: *host,
                        req: *req,
                        result,
                    });
                }
                true
            }
            Effect::RenderPdfPages {
                host,
                req,
                path,
                requests,
                clear_cache,
            } => {
                if *clear_cache {
                    self.lock_cache().clear_path(&path.path);
                }
                let mtime = self.file_mtime(path);
                for item in requests {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let Some(result) =
                        self.render_page(path, mtime, item.page, item.scale_milli, item.rotation, cancel)
                    else {
                        break;
                    };
                    if tx
                        .send(AppEvent::PdfPageRendered {
                            host: *host,
                            req: *req,
                            page: item.page,
                            scale_milli: item.scale_milli,
                            rotation: item.rotation,
                            thumbnail: false,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                true
            }
            Effect::RenderPdfThumbnails {
                host,
                req,
                path,
                pages,
                width_px,
                rotation,
            } => {
                let mtime = self.file_mtime(path);
                let Ok((_, sizes)) = self.get_or_open_doc(path, mtime) else {
                    return true;
                };
                for &page in pages {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let Some(size) = sizes.get(page).copied() else {
                        continue;
                    };
                    let rotated = size.rotated(*rotation);
                    #[allow(clippy::cast_precision_loss)]
                    let scale = (*width_px as f32 / rotated.width_pt().max(1.0)).clamp(0.05, 2.0);
                    let scale_milli = clamped_scale_milli(rotated, scale);
                    let Some(result) = self.render_page(path, mtime, page, scale_milli, *rotation, cancel)
                    else {
                        break;
                    };
                    if tx
                        .send(AppEvent::PdfPageRendered {
                            host: *host,
                            req: *req,
                            page,
                            scale_milli,
                            rotation: *rotation,
                            thumbnail: true,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use clifexp_platform::vfs::{MemFs, VirtualFs as _, WriteOpts};
    use clifexp_render::pdf::RenderedPage;

    use super::*;
    use crate::state::{DocHost, DocWindowId, ReqSlot};

    fn page_result(width: u32, height: u32) -> Arc<PageRenderResult> {
        Arc::new(PageRenderResult::Rendered(RenderedPage {
            width,
            height,
            rgba: vec![255; (width * height * 4) as usize],
        }))
    }

    fn key(path: &str, page: usize, scale_milli: u32) -> PdfPageKey {
        PdfPageKey {
            path: PathBuf::from(path),
            mtime: None,
            page,
            scale_milli,
            rotation: PageRotation::Deg0,
        }
    }

    #[test]
    fn byte_bounded_lru_cache_evicts_oldest_entries_to_stay_within_budget() {
        let mut cache = PdfPageCache::new(100);
        cache.insert(key("/a.pdf", 0, 1000), page_result(5, 2));
        cache.insert(key("/a.pdf", 1, 1000), page_result(5, 2));
        assert_eq!(cache.used_bytes(), 80);
        assert!(cache.get(&key("/a.pdf", 0, 1000)).is_some());

        cache.insert(key("/a.pdf", 2, 1000), page_result(5, 2));
        assert!(cache.used_bytes() <= cache.max_bytes());
        assert_eq!(cache.used_bytes(), 80);
        assert!(cache.contains(&key("/a.pdf", 0, 1000)));
        assert!(!cache.contains(&key("/a.pdf", 1, 1000)));
        assert!(cache.contains(&key("/a.pdf", 2, 1000)));
        assert_eq!(cache.stats().evictions, 1);
    }

    #[test]
    fn cache_rejects_items_larger_than_budget_and_clears_by_path() {
        let mut cache = PdfPageCache::new(64);
        cache.insert(key("/a.pdf", 0, 1000), page_result(4, 2));
        cache.insert(key("/b.pdf", 0, 1000), page_result(4, 2));
        assert_eq!(cache.used_bytes(), 64);
        cache.insert(key("/c.pdf", 0, 1000), page_result(10, 10));
        assert!(!cache.contains(&key("/c.pdf", 0, 1000)));
        assert_eq!(cache.used_bytes(), 64);

        cache.clear_path(Path::new("/a.pdf"));
        assert!(!cache.contains(&key("/a.pdf", 0, 1000)));
        assert!(cache.contains(&key("/b.pdf", 0, 1000)));
        assert_eq!(cache.used_bytes(), 32);
    }

    struct FakeDoc {
        sizes: Vec<PageSize>,
        calls: Arc<AtomicUsize>,
    }

    impl PdfRasterDoc for FakeDoc {
        fn page_count(&self) -> usize {
            self.sizes.len()
        }

        fn page_sizes(&self) -> &[PageSize] {
            &self.sizes
        }

        fn render(&mut self, page: usize, _scale: f32, rotation: PageRotation) -> PageRenderResult {
            let _ = self.calls.fetch_add(1, Ordering::SeqCst);
            let _ = (page, rotation);
            PageRenderResult::Rendered(RenderedPage {
                width: 4,
                height: 4,
                rgba: vec![128; 64],
            })
        }
    }

    struct FakeRaster {
        calls: Arc<AtomicUsize>,
    }

    impl PdfRaster for FakeRaster {
        fn open(&self, _bytes: Arc<Vec<u8>>) -> Result<Box<dyn PdfRasterDoc>, String> {
            Ok(Box::new(FakeDoc {
                sizes: vec![
                    PageSize {
                        width_pt: 612.0,
                        height_pt: 792.0,
                    },
                    PageSize {
                        width_pt: 612.0,
                        height_pt: 792.0,
                    },
                ],
                calls: Arc::clone(&self.calls),
            }))
        }
    }

    #[test]
    fn handler_opens_caches_renders_and_clears_on_reload() {
        let mem = MemFs::new();
        let backend_id = mem.id();
        let mut writer = mem
            .create_write(Path::new("/doc.pdf"), WriteOpts::default())
            .expect("create");
        writer.write_all(b"%PDF-1.5").expect("write");
        drop(writer);
        let mut registry = VfsRegistry::new();
        registry.register(Arc::new(mem));

        let calls = Arc::new(AtomicUsize::new(0));
        let handler = PdfRasterHandler::with_backend(
            Arc::new(registry),
            Arc::new(FakeRaster {
                calls: Arc::clone(&calls),
            }),
            DESKTOP_PDF_CACHE_BYTES,
        );
        let host = DocHost::Window(DocWindowId::default());
        let vpath = VPath {
            backend: backend_id,
            path: PathBuf::from("/doc.pdf"),
        };
        let (tx, rx) = crossbeam_channel::unbounded();
        let req = ReqSlot::new().next();

        assert!(handler.handle(
            &Effect::OpenPdfRaster {
                host,
                req,
                path: vpath.clone(),
                reload: false,
            },
            &CancelToken::new(),
            &tx,
        ));
        let opened = rx.try_recv().expect("opened");
        assert!(matches!(
            opened,
            AppEvent::PdfOpened { result: Ok(ref info), .. } if info.page_sizes.len() == 2
        ));

        let render_eff = Effect::RenderPdfPages {
            host,
            req,
            path: vpath.clone(),
            requests: vec![PdfPageRequest {
                page: 0,
                scale_milli: 1000,
                rotation: PageRotation::Deg0,
            }],
            clear_cache: false,
        };
        assert!(handler.handle(&render_eff, &CancelToken::new(), &tx));
        assert!(rx.try_recv().is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        assert!(handler.handle(&render_eff, &CancelToken::new(), &tx));
        assert!(rx.try_recv().is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        assert!(handler.handle(
            &Effect::OpenPdfRaster {
                host,
                req,
                path: vpath,
                reload: true,
            },
            &CancelToken::new(),
            &tx,
        ));
        assert!(rx.try_recv().is_ok());
        assert!(handler.handle(&render_eff, &CancelToken::new(), &tx));
        assert!(rx.try_recv().is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn clamped_scale_keeps_renders_within_texture_limit() {
        let huge = PageSizePt::from_pt(4000.0, 2000.0);
        let scale = clamped_scale_milli(huge, 4.0);
        assert!(scale <= 2048);
    }
}
