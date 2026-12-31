use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use clifexp_platform::git::GitStatusCache;
use clifexp_platform::print::{CupsPrintClient, PrintService};
use clifexp_platform::vfs::VfsRegistry;
use crossbeam_channel::Sender;

use crate::command::RunCommandHandler;
use crate::doc::RenderDocHandler;
use crate::event::{
    self, AppEvent, CancelToken, ClassifyOpenHandler, CountChildrenHandler, Effect, EffectRegistry,
    ListCompletionsHandler, LoadDirHandler, LoadGitStatusHandler, SearchHomeHandler, WorkerPool,
};
use crate::export::ExportTextHandler;
use crate::image::DecodeImageHandler;
use crate::launch::OpenUrlHandler;
use crate::pdf_raster::{DESKTOP_PDF_CACHE_BYTES, PdfRasterHandler};
use crate::preview::LoadPreviewHandler;
use crate::print::PrintHandler;
use crate::settings_store::SaveSettingsHandler;
use crate::state::{DocHost, ImageHost};

/// Worker pool with the default effect handlers and the per-kind cancellation shared by every frontend.
pub struct EffectRuntime {
    pool: WorkerPool<Effect>,
    git_cache: Arc<GitStatusCache>,
    preview_cancel: Option<CancelToken>,
    git_cancel: Option<CancelToken>,
    open_cancel: Option<CancelToken>,
    completion_cancel: Option<CancelToken>,
    count_cancel: Option<CancelToken>,
    image_cancels: HashMap<ImageHost, CancelToken>,
    prefetch_cancel: Option<CancelToken>,
    thumbnail_cancels: HashMap<ImageHost, CancelToken>,
    command_cancels: Vec<CancelToken>,
    search_home_cancel: Option<CancelToken>,
    render_cancels: HashMap<DocHost, CancelToken>,
    pdf_open_cancels: HashMap<DocHost, CancelToken>,
    pdf_page_cancels: HashMap<DocHost, CancelToken>,
    pdf_thumb_cancels: HashMap<DocHost, CancelToken>,
}

impl EffectRuntime {
    /// Starts the worker pool over `vfs`; workers report results and panics on `event_tx`.
    ///
    /// # Errors
    /// Returns an error when a worker thread cannot be spawned.
    pub fn new(vfs: &Arc<VfsRegistry>, event_tx: &Sender<AppEvent>) -> io::Result<Self> {
        Self::with_image_handler(vfs, event_tx, DecodeImageHandler::new())
    }

    /// Like [`EffectRuntime::new`], with `images` serving the image decode effects.
    ///
    /// # Errors
    /// Returns an error when a worker thread cannot be spawned.
    pub fn with_image_handler(
        vfs: &Arc<VfsRegistry>,
        event_tx: &Sender<AppEvent>,
        images: DecodeImageHandler,
    ) -> io::Result<Self> {
        Self::with_handlers(vfs, event_tx, images, DESKTOP_PDF_CACHE_BYTES)
    }

    /// Like [`EffectRuntime::with_image_handler`], with an explicit PDF raster cache budget in bytes.
    ///
    /// # Errors
    /// Returns an error when a worker thread cannot be spawned.
    pub fn with_handlers(
        vfs: &Arc<VfsRegistry>,
        event_tx: &Sender<AppEvent>,
        images: DecodeImageHandler,
        pdf_cache_bytes: usize,
    ) -> io::Result<Self> {
        Self::with_services(
            vfs,
            event_tx,
            images,
            pdf_cache_bytes,
            Arc::new(CupsPrintClient::from_env()),
        )
    }

    pub fn with_print_service(
        vfs: &Arc<VfsRegistry>,
        event_tx: &Sender<AppEvent>,
        print_service: Arc<dyn PrintService>,
    ) -> io::Result<Self> {
        Self::with_services(
            vfs,
            event_tx,
            DecodeImageHandler::new(),
            DESKTOP_PDF_CACHE_BYTES,
            print_service,
        )
    }

    pub fn with_services(
        vfs: &Arc<VfsRegistry>,
        event_tx: &Sender<AppEvent>,
        images: DecodeImageHandler,
        pdf_cache_bytes: usize,
        print_service: Arc<dyn PrintService>,
    ) -> io::Result<Self> {
        let git_handler = LoadGitStatusHandler::new(Arc::clone(vfs));
        let git_cache = git_handler.cache();
        let mut registry = EffectRegistry::<Effect, AppEvent>::new();
        registry.register(LoadDirHandler::new(Arc::clone(vfs)));
        registry.register(git_handler);
        let pdf_handler = PdfRasterHandler::new(Arc::clone(vfs), pdf_cache_bytes);
        registry.register(LoadPreviewHandler::with_pdf_cache(
            Arc::clone(vfs),
            pdf_handler.cache(),
        ));
        registry.register(ClassifyOpenHandler::new(Arc::clone(vfs)));
        registry.register(ListCompletionsHandler::new(Arc::clone(vfs)));
        registry.register(CountChildrenHandler::new(Arc::clone(vfs)));
        registry.register(RunCommandHandler::new(Arc::clone(vfs)));
        registry.register(SearchHomeHandler::new(Arc::clone(vfs)));
        registry.register(RenderDocHandler::new(Arc::clone(vfs)));
        registry.register(pdf_handler);
        registry.register(ExportTextHandler::new(Arc::clone(vfs)));
        registry.register(SaveSettingsHandler);
        registry.register(OpenUrlHandler);
        registry.register(PrintHandler::new(print_service));
        registry.register(images);
        let _ = std::thread::Builder::new()
            .name("syntax-warmup".to_owned())
            .spawn(clifexp_render::code::warm_up);
        let pool = WorkerPool::new(event::default_worker_count(), registry, event_tx, |message| {
            AppEvent::WorkerError { message }
        })?;
        Ok(Self {
            pool,
            git_cache,
            preview_cancel: None,
            git_cancel: None,
            open_cancel: None,
            completion_cancel: None,
            count_cancel: None,
            image_cancels: HashMap::new(),
            prefetch_cancel: None,
            thumbnail_cancels: HashMap::new(),
            command_cancels: Vec::new(),
            search_home_cancel: None,
            render_cancels: HashMap::new(),
            pdf_open_cancels: HashMap::new(),
            pdf_page_cancels: HashMap::new(),
            pdf_thumb_cancels: HashMap::new(),
        })
    }

    /// Submits `effect`, cancelling the previous request of the same kind for previews, git status and open.
    pub fn dispatch(&mut self, effect: Effect) {
        match effect {
            Effect::Quit | Effect::SetWallpaper(_) => {}
            Effect::RenderDoc { host, .. } => {
                let token = self.pool.submit(effect);
                replace_doc_token(&mut self.render_cancels, host, token);
            }
            Effect::OpenPdfRaster { host, .. } => {
                let token = self.pool.submit(effect);
                replace_doc_token(&mut self.pdf_open_cancels, host, token);
            }
            Effect::RenderPdfPages { host, .. } => {
                let token = self.pool.submit(effect);
                replace_doc_token(&mut self.pdf_page_cancels, host, token);
            }
            Effect::RenderPdfThumbnails { host, .. } => {
                let token = self.pool.submit(effect);
                replace_doc_token(&mut self.pdf_thumb_cancels, host, token);
            }
            Effect::DecodeImage { host, .. } => {
                let token = self.pool.submit(effect);
                replace_host_token(&mut self.image_cancels, host, token);
            }
            Effect::PrefetchImages { .. } => {
                replace_token(&mut self.prefetch_cancel, self.pool.submit(effect));
            }
            Effect::DecodeThumbnails { host, .. } => {
                let token = self.pool.submit(effect);
                replace_host_token(&mut self.thumbnail_cancels, host, token);
            }
            Effect::LoadPreview { .. } => {
                replace_token(&mut self.preview_cancel, self.pool.submit(effect));
            }
            Effect::LoadGitStatus { .. } => {
                replace_token(&mut self.git_cancel, self.pool.submit(effect));
            }
            Effect::ClassifyOpen { .. } | Effect::ResolveOpen { .. } => {
                replace_token(&mut self.open_cancel, self.pool.submit(effect));
            }
            Effect::ListCompletions { .. } => {
                replace_token(&mut self.completion_cancel, self.pool.submit(effect));
            }
            Effect::CountChildren { .. } => {
                replace_token(&mut self.count_cancel, self.pool.submit(effect));
            }
            Effect::RunCommand(_) => {
                self.git_cache.invalidate_all();
                self.command_cancels.retain(CancelToken::in_use);
                self.command_cancels.push(self.pool.submit(effect));
            }
            Effect::SearchHome { .. } => {
                replace_token(&mut self.search_home_cancel, self.pool.submit(effect));
            }
            Effect::CancelCommands => {
                for token in self.command_cancels.drain(..) {
                    token.cancel();
                }
                if let Some(token) = self.search_home_cancel.take() {
                    token.cancel();
                }
            }
            Effect::LoadDir { .. }
            | Effect::ExportText { .. }
            | Effect::SaveSettings { .. }
            | Effect::OpenUrl(_)
            | Effect::TrimPdfCache
            | Effect::ProbePrintService
            | Effect::PrintViaPortal { .. }
            | Effect::ListPrinters { .. }
            | Effect::PrintViaCups { .. } => {
                let _ = self.pool.submit(effect);
            }
        }
    }

    /// Stops the workers, waiting at most `event::SHUTDOWN_TIMEOUT` for running jobs.
    pub fn shutdown(self) {
        self.pool.shutdown();
    }
}

fn replace_token(slot: &mut Option<CancelToken>, token: CancelToken) {
    if let Some(prev) = slot.replace(token) {
        prev.cancel();
    }
}

fn replace_host_token(slots: &mut HashMap<ImageHost, CancelToken>, host: ImageHost, token: CancelToken) {
    if let Some(prev) = slots.insert(host, token) {
        prev.cancel();
    }
    slots.retain(|_, token| token.in_use());
}

fn replace_doc_token(slots: &mut HashMap<DocHost, CancelToken>, host: DocHost, token: CancelToken) {
    if let Some(prev) = slots.insert(host, token) {
        prev.cancel();
    }
    slots.retain(|_, token| token.in_use());
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use clifexp_platform::listing::ListOptions;
    use clifexp_platform::vfs::VPath;

    use super::*;
    use crate::state::ReqSlot;

    #[test]
    fn holding_next_across_fifty_images_decodes_only_the_latest_and_its_neighbors() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use crate::image::DecodedImage;
        use crate::input::{KeyCode, KeyInput, KeyModifiers};
        use crate::state::{AppState, ImageModalState, Overlay, update};

        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let (release_tx, release_rx) = crossbeam_channel::bounded::<()>(0);
        let decoder = DecodeImageHandler::with_decoder(Arc::new(move |path: &Path, _| {
            let _ = counter.fetch_add(1, Ordering::SeqCst);
            let _ = release_rx.recv();
            let number: u32 = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.parse().ok())
                .unwrap_or(0);
            Ok(DecodedImage {
                width: number + 1,
                height: 1,
                source_width: number + 1,
                source_height: 1,
                rgba: vec![0; ((number + 1) * 4) as usize],
            })
        }));
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut runtime =
            EffectRuntime::with_image_handler(&Arc::new(VfsRegistry::with_local()), &tx, decoder)
                .expect("runtime");

        let mut state = AppState::new("/pics".into());
        let gallery = (0..60)
            .map(|i| Path::new("/pics").join(format!("{i}.png")))
            .collect();
        state.overlay = Overlay::Image(ImageModalState::new(gallery, 0));
        let next = AppEvent::Key(KeyInput::new(KeyCode::Char('n'), KeyModifiers::NONE));
        for _ in 0..50 {
            for effect in update(&mut state, next.clone()) {
                runtime.dispatch(effect);
            }
        }
        std::thread::sleep(Duration::from_millis(200));
        let workers = event::default_worker_count();
        assert!(calls.load(Ordering::SeqCst) <= workers);
        drop(release_tx);

        let mut shown = None;
        while let Ok(event) = rx.recv_timeout(Duration::from_millis(500)) {
            let _ = update(&mut state, event);
            if let Overlay::Image(modal) = &state.overlay
                && let Some(image) = &modal.decoded
            {
                shown = Some(image.width - 1);
            }
        }
        let Overlay::Image(modal) = &state.overlay else {
            panic!("modal closed");
        };
        assert_eq!(modal.index, 50);
        assert_eq!(shown, Some(50));
        assert!(calls.load(Ordering::SeqCst) <= workers + 3);
        runtime.shutdown();
    }

    #[test]
    fn dispatch_runs_load_dir_and_ignores_unhandled_effects() {
        let dir = std::env::temp_dir();
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut runtime = EffectRuntime::new(&Arc::new(VfsRegistry::with_local()), &tx).expect("runtime");
        runtime.dispatch(Effect::Quit);
        let req = ReqSlot::new().next();
        runtime.dispatch(Effect::LoadDir {
            req,
            path: VPath::local(&dir),
            opts: ListOptions::default(),
        });
        let event = rx.recv_timeout(Duration::from_secs(5)).expect("dir event");
        assert!(matches!(event, AppEvent::DirLoaded { req: r, .. } if r == req));
        runtime.shutdown();
    }

    #[test]
    fn render_doc_reports_the_rendered_document_for_its_tab() {
        use std::io::Write as _;

        use clifexp_platform::vfs::{MemFs, VirtualFs as _, WriteOpts};

        let mem = MemFs::new();
        let backend = mem.id();
        let mut writer = mem
            .create_write(Path::new("/doc.md"), WriteOpts::default())
            .expect("create");
        writer.write_all(b"# Title\nbody").expect("write");
        drop(writer);
        let mut registry = VfsRegistry::with_local();
        registry.register(Arc::new(mem));
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut runtime = EffectRuntime::new(&Arc::new(registry), &tx).expect("runtime");
        let host = DocHost::Tab(crate::state::TabSet::new().active_id());
        let req = ReqSlot::new().next();
        runtime.dispatch(Effect::RenderDoc {
            host,
            req,
            path: VPath {
                backend,
                path: Path::new("/doc.md").to_path_buf(),
            },
            width: 4,
            mode: crate::state::ViewMode::Formatted,
            snapshot: None,
            theme: "terminal".to_owned(),
            hint: crate::state::DocHint::default(),
        });
        let event = rx.recv_timeout(Duration::from_secs(5)).expect("render event");
        let AppEvent::DocRendered {
            host: h,
            req: r,
            result,
        } = event
        else {
            panic!("expected DocRendered, got {event:?}");
        };
        assert_eq!((h, r), (host, req));
        let rendered = result.expect("rendered");
        assert_eq!(rendered.doc.plain_text(), "Title\n\nbody");
        assert_eq!(&*rendered.source, b"# Title\nbody");
        runtime.shutdown();
    }

    #[test]
    fn count_children_counts_entries_and_honours_hidden() {
        use clifexp_platform::vfs::{MemFs, VirtualFs as _, WriteOpts};

        let mem = MemFs::new();
        let backend = mem.id();
        for dir in ["/p", "/p/a", "/p/a/sub", "/p/b"] {
            mem.create_dir(Path::new(dir)).expect("mkdir");
        }
        for file in ["/p/a/one.txt", "/p/a/.hidden"] {
            drop(
                mem.create_write(Path::new(file), WriteOpts::default())
                    .expect("write"),
            );
        }
        let mut registry = VfsRegistry::with_local();
        registry.register(Arc::new(mem));
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut runtime = EffectRuntime::new(&Arc::new(registry), &tx).expect("runtime");
        for show_hidden in [false, true] {
            let req = ReqSlot::new().next();
            runtime.dispatch(Effect::CountChildren {
                req,
                path: VPath {
                    backend: backend.clone(),
                    path: Path::new("/p").to_path_buf(),
                },
                dirs: vec!["a".to_owned(), "b".to_owned(), "missing".to_owned()],
                show_hidden,
            });
            let event = rx.recv_timeout(Duration::from_secs(5)).expect("count event");
            let AppEvent::ChildCountsLoaded { counts, .. } = event else {
                panic!("expected ChildCountsLoaded, got {event:?}");
            };
            let expected_a = if show_hidden { 3 } else { 2 };
            assert_eq!(counts.get("a"), Some(&expected_a));
            assert_eq!(counts.get("b"), Some(&0));
            assert!(!counts.contains_key("missing"));
        }
        runtime.shutdown();
    }

    #[test]
    fn print_handler_runs_probe_portal_and_cups_through_fake_service() {
        use clifexp_platform::print::{
            FakePrintService, PrintBackendKind, PrintJobOptions, PrintOutcome, PrinterInfo, PrinterState,
        };

        let fake = Arc::new(FakePrintService::cups_only(
            vec![PrinterInfo {
                name: "Lab_PDF".to_owned(),
                info: "Virtual PDF".to_owned(),
                is_default: true,
                accepting_jobs: true,
                state: PrinterState::Idle,
            }],
            "build-host",
        ));
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut runtime = EffectRuntime::with_print_service(
            &Arc::new(VfsRegistry::with_local()),
            &tx,
            Arc::clone(&fake) as Arc<dyn PrintService>,
        )
        .expect("runtime");

        runtime.dispatch(Effect::ProbePrintService);
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("probe event");
        assert_eq!(ev, AppEvent::PrintAvailability(Ok(PrintBackendKind::Cups)));

        let pdf = Path::new("/tmp/manual.pdf").to_path_buf();
        runtime.dispatch(Effect::ListPrinters {
            path: pdf.clone(),
            title: "manual.pdf".to_owned(),
        });
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("list event");
        assert!(
            matches!(ev, AppEvent::PrintersListed { result: Ok(ref list), .. } if list.host == "build-host" && list.printers[0].name == "Lab_PDF")
        );

        let opts = PrintJobOptions::single_copy("Lab_PDF");
        runtime.dispatch(Effect::PrintViaCups {
            path: pdf.clone(),
            title: "manual.pdf".to_owned(),
            options: opts.clone(),
        });
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("cups print event");
        assert!(matches!(
            ev,
            AppEvent::PrintFinished {
                via_portal: false,
                result: Ok(PrintOutcome::Submitted { job_id: Some(42), .. }),
                ..
            }
        ));
        assert_eq!(fake.cups_calls(), vec![(pdf, "manual.pdf".to_owned(), opts)]);
        runtime.shutdown();
    }
}
