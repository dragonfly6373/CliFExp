use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

pub use clifexp_render::image_decode::{DecodedImage, fit_within};
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub const IMAGE_CACHE_CAPACITY: usize = 8;
pub const DEFAULT_IMAGE_TARGET: (u32, u32) = (1600, 900);
pub const THUMBNAIL_SIZE: (u32, u32) = (160, 120);
pub const MAX_DECODE_SIDE: u32 = 8192;
pub const FILMSTRIP_LEN: usize = 9;
pub const ZOOM_STEP: u16 = 25;
pub const ZOOM_MIN: u16 = 10;
pub const ZOOM_MAX: u16 = 800;

#[must_use]
pub const fn zoom_in_step(current: u16) -> u16 {
    let next = (current / ZOOM_STEP + 1) * ZOOM_STEP;
    if next > ZOOM_MAX { ZOOM_MAX } else { next }
}

#[must_use]
pub const fn zoom_out_step(current: u16) -> u16 {
    let steps = current.div_ceil(ZOOM_STEP);
    let next = if steps > 1 {
        (steps - 1) * ZOOM_STEP
    } else {
        ZOOM_MIN
    };
    if next < ZOOM_MIN { ZOOM_MIN } else { next }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImageKey {
    pub path: PathBuf,
    pub mtime: Option<SystemTime>,
    pub target: (u32, u32),
}

impl ImageKey {
    #[must_use]
    pub fn for_file(path: &Path, target: (u32, u32)) -> Self {
        Self {
            path: path.to_path_buf(),
            mtime: std::fs::metadata(path).and_then(|m| m.modified()).ok(),
            target,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub decodes: u64,
}

#[derive(Debug)]
pub struct ImageCache {
    entries: VecDeque<(ImageKey, Arc<DecodedImage>)>,
    capacity: usize,
    stats: CacheStats,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(IMAGE_CACHE_CAPACITY)
    }
}

impl ImageCache {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity),
            capacity: capacity.max(1),
            stats: CacheStats::default(),
        }
    }

    pub fn get(&mut self, key: &ImageKey) -> Option<Arc<DecodedImage>> {
        let Some(pos) = self.entries.iter().position(|(k, _)| k == key) else {
            self.stats.misses += 1;
            return None;
        };
        self.stats.hits += 1;
        let entry = self.entries.remove(pos)?;
        let image = Arc::clone(&entry.1);
        self.entries.push_back(entry);
        Some(image)
    }

    pub fn insert(&mut self, key: ImageKey, image: Arc<DecodedImage>) {
        self.entries.retain(|(k, _)| *k != key);
        while self.entries.len() >= self.capacity {
            let _ = self.entries.pop_front();
        }
        self.entries.push_back((key, image));
    }

    #[must_use]
    pub fn contains(&self, key: &ImageKey) -> bool {
        self.entries.iter().any(|(k, _)| k == key)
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
    pub const fn stats(&self) -> CacheStats {
        self.stats
    }

    fn record_decode(&mut self) {
        self.stats.decodes += 1;
    }
}

pub type SharedImageCache = Arc<Mutex<ImageCache>>;
pub type ImageDecoder = Arc<dyn Fn(&Path, (u32, u32)) -> Result<DecodedImage, String> + Send + Sync>;

pub struct DecodeImageHandler {
    cache: SharedImageCache,
    decoder: ImageDecoder,
}

impl Default for DecodeImageHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl DecodeImageHandler {
    #[must_use]
    pub fn new() -> Self {
        Self::with_decoder(Arc::new(clifexp_render::image_decode::decode_file))
    }

    #[must_use]
    pub fn with_decoder(decoder: ImageDecoder) -> Self {
        Self {
            cache: Arc::new(Mutex::new(ImageCache::default())),
            decoder,
        }
    }

    #[must_use]
    pub fn cache(&self) -> SharedImageCache {
        Arc::clone(&self.cache)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ImageCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn load(
        &self,
        path: &Path,
        target: (u32, u32),
        cancel: &CancelToken,
    ) -> Option<Result<Arc<DecodedImage>, String>> {
        let key = ImageKey::for_file(path, target);
        if let Some(image) = self.lock().get(&key) {
            return Some(Ok(image));
        }
        if cancel.is_cancelled() {
            return None;
        }
        let result = (self.decoder)(path, target).map(Arc::new);
        let mut cache = self.lock();
        cache.record_decode();
        if let Ok(image) = &result {
            cache.insert(key, Arc::clone(image));
        }
        drop(cache);
        if cancel.is_cancelled() {
            return None;
        }
        Some(result)
    }
}

impl EffectHandler<Effect, AppEvent> for DecodeImageHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        match effect {
            Effect::DecodeImage {
                host,
                req,
                path,
                target,
            } => {
                if cancel.is_cancelled() {
                    return true;
                }
                if let Some(result) = self.load(path, *target, cancel) {
                    let _ = tx.send(AppEvent::ImageDecoded {
                        host: *host,
                        req: *req,
                        result,
                    });
                }
                true
            }
            Effect::DecodeThumbnails { host, paths, size } => {
                for path in paths {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let result = (self.decoder)(path, *size).map(Arc::new);
                    if cancel.is_cancelled() {
                        break;
                    }
                    let _ = tx.send(AppEvent::ThumbnailDecoded {
                        host: *host,
                        path: path.clone(),
                        result,
                    });
                }
                true
            }
            Effect::PrefetchImages { paths, target } => {
                for path in paths {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let _ = self.load(path, *target, cancel);
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use std::time::{Duration, Instant};

    use super::*;
    use crate::event::{EffectRegistry, WorkerPool};
    use crate::input::{KeyCode, KeyInput, KeyModifiers};
    use crate::state::ImageHost;
    use crate::state::{AppState, ImageModalState, Overlay, ReqSlot, update};

    fn image(width: u32, height: u32) -> DecodedImage {
        DecodedImage {
            width,
            height,
            source_width: width,
            source_height: height,
            rgba: vec![0; (width * height * 4) as usize],
        }
    }

    fn key(name: &str) -> ImageKey {
        ImageKey {
            path: PathBuf::from(name),
            mtime: None,
            target: DEFAULT_IMAGE_TARGET,
        }
    }

    fn counting_handler() -> (DecodeImageHandler, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let handler = DecodeImageHandler::with_decoder(Arc::new(move |path: &Path, _| {
            let _ = counter.fetch_add(1, Ordering::SeqCst);
            if path.ends_with("bad.png") {
                Err("cannot decode image: corrupt".to_owned())
            } else {
                Ok(image(2, 2))
            }
        }));
        (handler, calls)
    }

    #[test]
    fn lru_evicts_the_least_recently_used_entry() {
        let mut cache = ImageCache::new(2);
        cache.insert(key("a"), Arc::new(image(1, 1)));
        cache.insert(key("b"), Arc::new(image(1, 1)));
        assert!(cache.get(&key("a")).is_some());
        cache.insert(key("c"), Arc::new(image(1, 1)));
        assert!(cache.contains(&key("a")));
        assert!(!cache.contains(&key("b")));
        assert!(cache.contains(&key("c")));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn default_capacity_is_eight() {
        let mut cache = ImageCache::default();
        for i in 0..10 {
            cache.insert(key(&format!("{i}")), Arc::new(image(1, 1)));
        }
        assert_eq!(cache.len(), IMAGE_CACHE_CAPACITY);
        assert!(!cache.contains(&key("0")));
        assert!(!cache.contains(&key("1")));
        assert!(cache.contains(&key("9")));
    }

    #[test]
    fn key_includes_target_size() {
        let mut cache = ImageCache::default();
        cache.insert(key("a"), Arc::new(image(1, 1)));
        let other = ImageKey {
            target: (800, 600),
            ..key("a")
        };
        assert!(cache.get(&other).is_none());
        assert_eq!(cache.stats().misses, 1);
    }

    #[test]
    fn next_prev_next_hits_the_cache() {
        let (handler, calls) = counting_handler();
        let (tx, rx) = crossbeam_channel::unbounded();
        let cancel = CancelToken::new();
        let mut slot = ReqSlot::new();
        for name in ["a.png", "b.png", "a.png", "b.png"] {
            let effect = Effect::DecodeImage {
                host: ImageHost::Modal,
                req: slot.next(),
                path: PathBuf::from(name),
                target: DEFAULT_IMAGE_TARGET,
            };
            assert!(handler.handle(&effect, &cancel, &tx));
            assert!(matches!(
                rx.try_recv(),
                Ok(AppEvent::ImageDecoded { result: Ok(_), .. })
            ));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let stats = handler.cache().lock().unwrap().stats();
        assert_eq!((stats.hits, stats.misses, stats.decodes), (2, 2, 2));
    }

    #[test]
    fn prefetch_fills_the_cache_without_events() {
        let (handler, calls) = counting_handler();
        let (tx, rx) = crossbeam_channel::unbounded();
        let prefetch = Effect::PrefetchImages {
            paths: vec![PathBuf::from("b.png"), PathBuf::from("c.png")],
            target: DEFAULT_IMAGE_TARGET,
        };
        assert!(handler.handle(&prefetch, &CancelToken::new(), &tx));
        assert!(rx.try_recv().is_err());
        let decode = Effect::DecodeImage {
            host: ImageHost::Modal,
            req: ReqSlot::new().next(),
            path: PathBuf::from("b.png"),
            target: DEFAULT_IMAGE_TARGET,
        };
        assert!(handler.handle(&decode, &CancelToken::new(), &tx));
        assert!(rx.try_recv().is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn cancelled_prefetch_stops_before_decoding() {
        let (handler, calls) = counting_handler();
        let (tx, _rx) = crossbeam_channel::unbounded();
        let cancel = CancelToken::new();
        cancel.cancel();
        let prefetch = Effect::PrefetchImages {
            paths: vec![PathBuf::from("b.png"), PathBuf::from("c.png")],
            target: DEFAULT_IMAGE_TARGET,
        };
        assert!(handler.handle(&prefetch, &cancel, &tx));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn cancelled_decode_sends_nothing() {
        let (handler, calls) = counting_handler();
        let (tx, rx) = crossbeam_channel::unbounded();
        let cancel = CancelToken::new();
        cancel.cancel();
        let decode = Effect::DecodeImage {
            host: ImageHost::Modal,
            req: ReqSlot::new().next(),
            path: PathBuf::from("a.png"),
            target: DEFAULT_IMAGE_TARGET,
        };
        assert!(handler.handle(&decode, &cancel, &tx));
        assert!(rx.try_recv().is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn errors_are_reported_and_not_cached() {
        let (handler, calls) = counting_handler();
        let (tx, rx) = crossbeam_channel::unbounded();
        for _ in 0..2 {
            let decode = Effect::DecodeImage {
                host: ImageHost::Modal,
                req: ReqSlot::new().next(),
                path: PathBuf::from("bad.png"),
                target: DEFAULT_IMAGE_TARGET,
            };
            assert!(handler.handle(&decode, &CancelToken::new(), &tx));
            assert!(matches!(
                rx.try_recv(),
                Ok(AppEvent::ImageDecoded { result: Err(ref e), .. }) if e.contains("corrupt")
            ));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn keys_are_handled_while_a_decode_runs_and_its_late_result_is_dropped() {
        let (started_tx, started_rx) = crossbeam_channel::bounded::<()>(1);
        let (release_tx, release_rx) = crossbeam_channel::bounded::<()>(0);
        let handler = DecodeImageHandler::with_decoder(Arc::new(move |_: &Path, _| {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
            Ok(image(2, 2))
        }));
        let mut registry = EffectRegistry::<Effect, AppEvent>::new();
        registry.register(handler);
        let (tx, rx) = crossbeam_channel::unbounded();
        let pool =
            WorkerPool::new(2, registry, &tx, |message| AppEvent::WorkerError { message }).expect("pool");

        let mut state = AppState::new(PathBuf::from("/pics"));
        let gallery = ["a.png", "b.png", "c.png"].map(|n| PathBuf::from("/pics").join(n));
        state.overlay = Overlay::Image(ImageModalState::new(gallery.to_vec(), 0));
        let next = || AppEvent::Key(KeyInput::new(KeyCode::Char('n'), KeyModifiers::NONE));

        for effect in update(&mut state, next()) {
            if matches!(effect, Effect::DecodeImage { .. }) {
                let _ = pool.submit(effect);
            }
        }
        started_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("decode started");

        let started = Instant::now();
        let effects = update(&mut state, next());
        assert!(started.elapsed() < Duration::from_millis(50));
        assert!(matches!(effects.first(), Some(Effect::DecodeImage { .. })));
        assert!(matches!(&state.overlay, Overlay::Image(m) if m.index == 2));
        assert!(rx.try_recv().is_err());

        release_tx.send(()).expect("release");
        let event = rx.recv_timeout(Duration::from_secs(5)).expect("decoded");
        assert!(matches!(event, AppEvent::ImageDecoded { .. }));
        let _ = update(&mut state, event);
        assert!(matches!(&state.overlay, Overlay::Image(m) if m.is_loading()));
        pool.shutdown();
    }

    #[test]
    fn thumbnails_are_sent_per_path_and_stop_when_cancelled() {
        let (handler, calls) = counting_handler();
        let (tx, rx) = crossbeam_channel::unbounded();
        let effect = Effect::DecodeThumbnails {
            host: ImageHost::Modal,
            paths: vec![PathBuf::from("a.png"), PathBuf::from("bad.png")],
            size: THUMBNAIL_SIZE,
        };
        assert!(handler.handle(&effect, &CancelToken::new(), &tx));
        let events: Vec<_> = rx.try_iter().collect();
        assert!(matches!(
            events.as_slice(),
            [
                AppEvent::ThumbnailDecoded { result: Ok(_), .. },
                AppEvent::ThumbnailDecoded { result: Err(_), .. }
            ]
        ));
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(handler.handle(&effect, &cancel, &tx));
        assert!(rx.try_recv().is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(handler.cache().lock().unwrap().is_empty());
    }

    #[test]
    fn zoom_steps_move_on_the_25_percent_grid() {
        assert_eq!(zoom_in_step(100), 125);
        assert_eq!(zoom_in_step(37), 50);
        assert_eq!(zoom_in_step(790), 800);
        assert_eq!(zoom_in_step(800), 800);
        assert_eq!(zoom_out_step(100), 75);
        assert_eq!(zoom_out_step(37), 25);
        assert_eq!(zoom_out_step(25), 10);
        assert_eq!(zoom_out_step(10), 10);
    }

    #[test]
    fn other_effects_are_not_handled() {
        let (handler, _) = counting_handler();
        let (tx, _rx) = crossbeam_channel::unbounded();
        assert!(!handler.handle(&Effect::Quit, &CancelToken::new(), &tx));
    }

    #[test]
    fn real_decoder_reads_files_and_refreshes_on_mtime_change() {
        let dir = tempfile_dir();
        let path = dir.join("pic.bmp");
        write_bmp(&path, 4, 2);
        let handler = DecodeImageHandler::new();
        let cancel = CancelToken::new();
        let first = handler
            .load(&path, (100, 100), &cancel)
            .expect("loaded")
            .expect("decoded");
        assert_eq!((first.width, first.height), (4, 2));
        let again = handler
            .load(&path, (100, 100), &cancel)
            .expect("loaded")
            .expect("decoded");
        assert!(Arc::ptr_eq(&first, &again));
        write_bmp(&path, 6, 2);
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(later))
            .expect("set mtime");
        let changed = handler
            .load(&path, (100, 100), &cancel)
            .expect("loaded")
            .expect("decoded");
        assert_eq!((changed.width, changed.height), (6, 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn tempfile_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clifexp-core-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn write_bmp(path: &Path, width: u32, height: u32) {
        let row = (width * 3).div_ceil(4) * 4;
        let data_len = row * height;
        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(54 + data_len).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&width.to_le_bytes());
        bmp.extend_from_slice(&height.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&data_len.to_le_bytes());
        bmp.extend_from_slice(&[0u8; 16]);
        bmp.extend(std::iter::repeat_n(0x7Fu8, data_len as usize));
        std::fs::write(path, bmp).expect("write bmp");
    }
}
