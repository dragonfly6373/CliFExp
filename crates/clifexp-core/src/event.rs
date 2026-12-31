use std::any::Any;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;
use std::num::NonZero;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use clifexp_platform::bookmarks::ResolvedBookmark;
use clifexp_platform::config::{SettingEdit, SortBy};
use clifexp_platform::git::{GitQueryOptions, GitRepoStatus, GitStatusCache};
use clifexp_platform::hidden::is_hidden_name;
use clifexp_platform::listing::{self, ListOptions};
use clifexp_platform::meta::{Entry, EntryKind};
use clifexp_platform::print::{PrintBackendKind, PrintError, PrintJobOptions, PrintOutcome, PrinterList};
use clifexp_platform::vfs::{VPath, VfsCaps, VfsRegistry};
use clifexp_render::classify::{self, OpenTarget};
use clifexp_render::code::HighlightPatch;
use clifexp_render::pdf::{PageRenderResult, PageRotation};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};

use clifexp_engine::exec::{CommandOutcome, OutputLink, PromptRequest};

use crate::command::{CommandRequest, ReplyTx};
use crate::doc::RenderedDoc;
use crate::image::DecodedImage;
use crate::input::KeyInput;
use crate::pdf_raster::{PdfDocumentInfo, PdfPageRequest};
use crate::preview::PreviewContent;
use crate::state::{
    Action, DocHint, DocHost, DocWindowId, FileClipboardOp, ImageHost, ImageWindowId, PdfContentsMode,
    PdfZoom, ReqId, SettingId, TabId, ViewMode,
};

pub const TICK_INTERVAL: Duration = Duration::from_millis(250);
pub const SHORT_TICK_INTERVAL: Duration = Duration::from_millis(20);
pub const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(200);
pub const CHILD_COUNT_MAX_DIRS: usize = 2_000;
pub const CHILD_COUNT_MAX_ENTRIES: usize = 100_000;

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

#[allow(dead_code)]
impl CancelToken {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }

    pub fn in_use(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    Key(KeyInput),
    Resize(u16, u16),
    Paste(String),
    Tick,
    QuitSignal,
    InputError(String),
    WorkerError {
        message: String,
    },
    DirLoaded {
        req: ReqId,
        path: VPath,
        result: Result<Vec<Entry>, String>,
    },
    GitStatusLoaded {
        req: ReqId,
        path: VPath,
        result: Result<Option<GitRepoStatus>, String>,
    },
    PreviewLoaded {
        req: ReqId,
        path: VPath,
        result: Result<PreviewContent, String>,
    },
    OpenClassified {
        req: ReqId,
        path: VPath,
        target: OpenTarget,
        size: Option<u64>,
        image_dimensions: Option<(u32, u32)>,
        how: OpenAs,
    },
    AcceptCompletion(usize),
    CompletionsListed {
        req: ReqId,
        dir: PathBuf,
        result: Result<Vec<ListedEntry>, String>,
    },
    OpenResolved {
        req: ReqId,
        path: VPath,
        display: String,
        mode: OpenMode,
        resolved: Result<ResolvedOpen, String>,
    },
    ImageDecoded {
        host: ImageHost,
        req: ReqId,
        result: Result<Arc<DecodedImage>, String>,
    },
    ImageViewport {
        width: u32,
        height: u32,
    },
    ThumbnailDecoded {
        host: ImageHost,
        path: PathBuf,
        result: Result<Arc<DecodedImage>, String>,
    },
    SelectImage(usize),
    Redraw,
    #[allow(dead_code)]
    OpenTab {
        path: PathBuf,
        canonical: Option<PathBuf>,
    },
    DocRendered {
        host: DocHost,
        req: ReqId,
        result: Result<RenderedDoc, String>,
    },
    Exported {
        path: VPath,
        result: Result<(), String>,
    },
    ExportExists {
        path: VPath,
        text: Arc<str>,
    },
    DocHighlighted {
        host: DocHost,
        req: ReqId,
        patch: HighlightPatch,
    },
    PdfOpened {
        host: DocHost,
        req: ReqId,
        result: Result<PdfDocumentInfo, String>,
    },
    PdfPageRendered {
        host: DocHost,
        req: ReqId,
        page: usize,
        scale_milli: u32,
        rotation: PageRotation,
        thumbnail: bool,
        result: Arc<PageRenderResult>,
    },
    DocWindowFocused(DocWindowId),
    DocWindowClosed(DocWindowId),
    DocWindowKey {
        id: DocWindowId,
        key: KeyInput,
    },
    DocWindowResized {
        id: DocWindowId,
        cols: usize,
        rows: usize,
    },
    PreviewResized {
        cols: usize,
    },
    PreviewPixelWidth(u32),
    PreviewTextureLimit(u32),
    SetDocView {
        host: Option<DocHost>,
        mode: ViewMode,
    },
    DocWindowScroll {
        id: DocWindowId,
        lines: isize,
    },
    DocWindowFind {
        id: DocWindowId,
        query: String,
    },
    DocWindowAction {
        id: DocWindowId,
        action: Action,
    },
    DocWindowReveal(DocWindowId),
    DocWindowExport(DocWindowId),
    DocWindowPdfViewport {
        id: DocWindowId,
        width_centipt: u32,
        height_centipt: u32,
        pixels_per_point_milli: u32,
        max_texture_side: u32,
    },
    DocTabPdfViewport {
        id: TabId,
        width_centipt: u32,
        height_centipt: u32,
        pixels_per_point_milli: u32,
    },
    DocWindowPdfScroll {
        id: DocWindowId,
        scroll_y_centipt: u32,
    },
    DocWindowPdfZoom {
        id: DocWindowId,
        zoom: PdfZoom,
    },
    DocWindowPdfGoPage {
        id: DocWindowId,
        page: usize,
    },
    DocWindowPdfContentsMode {
        id: DocWindowId,
        mode: PdfContentsMode,
    },
    DocWindowPdfThumbsVisible {
        id: DocWindowId,
        start: usize,
        end: usize,
    },
    ImageWindowFocused(ImageWindowId),
    ImageWindowClosed(ImageWindowId),
    ImageWindowKey {
        id: ImageWindowId,
        key: KeyInput,
    },
    ImageWindowAction {
        id: ImageWindowId,
        action: Action,
    },
    ImageWindowViewport {
        id: ImageWindowId,
        width: u32,
        height: u32,
    },
    ImageWindowSelect {
        id: ImageWindowId,
        index: usize,
    },
    ImageWindowReveal(ImageWindowId),
    OutputLineClicked {
        line: usize,
        open: bool,
    },
    OutputPanelClicked {
        line: usize,
        open: bool,
    },
    OutputPanelResized(usize),
    OutputPanelFocus(bool),
    OutputPanelClose,
    UrlOpened {
        url: String,
        result: Result<(), String>,
    },
    SetSetting {
        id: SettingId,
        index: usize,
    },
    ZoomChanged(u16),
    SettingsSaved {
        path: PathBuf,
        result: Result<(), String>,
    },
    #[allow(dead_code)]
    CloseTab {
        id: TabId,
    },
    ChildCountsLoaded {
        req: ReqId,
        path: VPath,
        counts: BTreeMap<String, usize>,
    },
    Action(Action),
    Navigate(PathBuf),
    SelectTab(TabId),
    SelectRow(usize),
    OpenRow(usize),
    SetSort {
        sort: SortBy,
        reverse: bool,
    },
    SetPreviewEnabled(bool),
    NewFolder {
        parent: PathBuf,
        name: String,
    },
    ShowProperties(PathBuf),
    #[allow(dead_code)]
    ShowOutput {
        command: String,
        lines: Vec<String>,
    },
    CommandDone {
        req: ReqId,
        line: String,
        outcome: CommandOutcome,
    },
    ConfirmRequest {
        req: ReqId,
        request: PromptRequest,
        reply: ReplyTx,
    },
    PasteFiles {
        op: FileClipboardOp,
        paths: Vec<PathBuf>,
    },
    SearchHome {
        query: String,
    },
    SearchHomeProgress {
        req: ReqId,
        query: String,
        lines: Vec<String>,
        links: Vec<OutputLink>,
        done: bool,
        capped: bool,
        cancelled: bool,
    },
    FileClipboardCleared,
    RevealPath(PathBuf),
    BookmarksLoaded(Vec<ResolvedBookmark>),
    StatusInfo(String),
    StatusError(String),
    ConfirmWallpaper(PathBuf),
    PrintAvailability(Result<PrintBackendKind, String>),
    PrintFile(PathBuf),
    PrintersListed {
        path: PathBuf,
        title: String,
        result: Result<PrinterList, PrintError>,
    },
    SubmitCupsPrint {
        path: PathBuf,
        title: String,
        options: PrintJobOptions,
    },
    ClosePrintDialog,
    PrintFinished {
        path: PathBuf,
        title: String,
        via_portal: bool,
        result: Result<PrintOutcome, PrintError>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEntry {
    pub name: String,
    pub is_dir: bool,
    pub hidden: bool,
}

pub const COMPLETION_LIST_MAX: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    Open,
    Tab,
    Window,
    Link(Option<usize>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenAs {
    #[default]
    Default,
    Tab,
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedOpen {
    Directory,
    Special,
    File {
        target: OpenTarget,
        size: u64,
        image_dimensions: Option<(u32, u32)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    LoadDir {
        req: ReqId,
        path: VPath,
        opts: ListOptions,
    },
    LoadGitStatus {
        req: ReqId,
        path: VPath,
        force_refresh: bool,
    },
    LoadPreview {
        req: ReqId,
        path: VPath,
        opts: ListOptions,
        theme: String,
        width: usize,
        mode: ViewMode,
        pdf_preview_px: Option<u32>,
        pdf_max_side: u32,
    },
    ClassifyOpen {
        req: ReqId,
        path: VPath,
        size: Option<u64>,
        how: OpenAs,
    },
    ListCompletions {
        req: ReqId,
        dir: VPath,
    },
    ResolveOpen {
        req: ReqId,
        path: VPath,
        display: String,
        mode: OpenMode,
    },
    CountChildren {
        req: ReqId,
        path: VPath,
        dirs: Vec<String>,
        show_hidden: bool,
    },
    DecodeImage {
        host: ImageHost,
        req: ReqId,
        path: PathBuf,
        target: (u32, u32),
    },
    PrefetchImages {
        paths: Vec<PathBuf>,
        target: (u32, u32),
    },
    DecodeThumbnails {
        host: ImageHost,
        paths: Vec<PathBuf>,
        size: (u32, u32),
    },
    RenderDoc {
        host: DocHost,
        req: ReqId,
        path: VPath,
        width: usize,
        mode: ViewMode,
        snapshot: Option<Arc<[u8]>>,
        theme: String,
        hint: DocHint,
    },
    OpenPdfRaster {
        host: DocHost,
        req: ReqId,
        path: VPath,
        reload: bool,
    },
    RenderPdfPages {
        host: DocHost,
        req: ReqId,
        path: VPath,
        requests: Vec<PdfPageRequest>,
        clear_cache: bool,
    },
    TrimPdfCache,
    RenderPdfThumbnails {
        host: DocHost,
        req: ReqId,
        path: VPath,
        pages: Vec<usize>,
        width_px: u32,
        rotation: PageRotation,
        max_side: u32,
    },
    ExportText {
        path: VPath,
        text: Arc<str>,
        overwrite: bool,
    },
    SaveSettings {
        path: PathBuf,
        edits: Vec<SettingEdit>,
    },
    OpenUrl(String),
    SearchHome {
        req: ReqId,
        root: VPath,
        query: String,
        show_hidden: bool,
        max_results: usize,
    },
    SetWallpaper(PathBuf),
    ProbePrintService,
    PrintViaPortal {
        path: PathBuf,
        title: String,
    },
    ListPrinters {
        path: PathBuf,
        title: String,
    },
    PrintViaCups {
        path: PathBuf,
        title: String,
        options: PrintJobOptions,
    },
    RunCommand(CommandRequest),
    CancelCommands,
    Quit,
}

pub trait EffectExecutor<Eff, Ev>: Send + Sync + 'static {
    fn execute(&self, effect: Eff, cancel: &CancelToken, tx: &Sender<Ev>);
}

pub trait EffectHandler<Eff, Ev>: Send + Sync + 'static {
    fn handle(&self, effect: &Eff, cancel: &CancelToken, tx: &Sender<Ev>) -> bool;
}

#[allow(dead_code)]
struct FnHandler<F>(F);

impl<Eff, Ev, F> EffectHandler<Eff, Ev> for FnHandler<F>
where
    F: Fn(&Eff, &CancelToken, &Sender<Ev>) -> bool + Send + Sync + 'static,
{
    fn handle(&self, effect: &Eff, cancel: &CancelToken, tx: &Sender<Ev>) -> bool {
        (self.0)(effect, cancel, tx)
    }
}

pub struct EffectRegistry<Eff, Ev> {
    handlers: Vec<Box<dyn EffectHandler<Eff, Ev>>>,
}

impl<Eff, Ev> Default for EffectRegistry<Eff, Ev> {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)]
impl<Eff, Ev> EffectRegistry<Eff, Ev> {
    pub fn new() -> Self {
        Self { handlers: Vec::new() }
    }

    pub fn register(&mut self, handler: impl EffectHandler<Eff, Ev>) {
        self.handlers.push(Box::new(handler));
    }

    pub fn register_fn<F>(&mut self, handler: F)
    where
        F: Fn(&Eff, &CancelToken, &Sender<Ev>) -> bool + Send + Sync + 'static,
    {
        self.register(FnHandler(handler));
    }
}

impl<Eff: 'static, Ev: 'static> EffectExecutor<Eff, Ev> for EffectRegistry<Eff, Ev> {
    fn execute(&self, effect: Eff, cancel: &CancelToken, tx: &Sender<Ev>) {
        for handler in &self.handlers {
            if handler.handle(&effect, cancel, tx) {
                return;
            }
        }
    }
}

pub struct LoadDirHandler {
    vfs: Arc<VfsRegistry>,
}

impl LoadDirHandler {
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }
}

impl EffectHandler<Effect, AppEvent> for LoadDirHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::LoadDir { req, path, opts } = effect else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let result = listing::list_vpath(&self.vfs, path, opts)
            .map_err(|err| format!("{}: {err}", path.path.display()));
        let _ = tx.send(AppEvent::DirLoaded {
            req: *req,
            path: path.clone(),
            result,
        });
        true
    }
}

pub struct LoadGitStatusHandler {
    vfs: Arc<VfsRegistry>,
    cache: Arc<GitStatusCache>,
    opts: GitQueryOptions,
}

impl LoadGitStatusHandler {
    #[must_use]
    pub fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self::with_options(vfs, GitQueryOptions::default())
    }

    #[must_use]
    pub fn with_options(vfs: Arc<VfsRegistry>, opts: GitQueryOptions) -> Self {
        Self {
            vfs,
            cache: Arc::new(GitStatusCache::new()),
            opts,
        }
    }

    #[must_use]
    pub fn cache(&self) -> Arc<GitStatusCache> {
        Arc::clone(&self.cache)
    }
}

impl EffectHandler<Effect, AppEvent> for LoadGitStatusHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::LoadGitStatus {
            req,
            path,
            force_refresh,
        } = effect
        else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let supports_git = self
            .vfs
            .resolve(path)
            .ok()
            .is_some_and(|fs| fs.capabilities().contains(VfsCaps::GIT));
        let result = if supports_git {
            self.cache
                .query(&path.path, self.opts, *force_refresh, || cancel.is_cancelled())
        } else {
            Ok(None)
        };
        if cancel.is_cancelled() {
            return true;
        }
        let _ = tx.send(AppEvent::GitStatusLoaded {
            req: *req,
            path: path.clone(),
            result,
        });
        true
    }
}

pub struct CountChildrenHandler {
    vfs: Arc<VfsRegistry>,
}

impl CountChildrenHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }
}

impl EffectHandler<Effect, AppEvent> for CountChildrenHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::CountChildren {
            req,
            path,
            dirs,
            show_hidden,
        } = effect
        else {
            return false;
        };
        let Ok(vfs) = self.vfs.resolve(path) else {
            return true;
        };
        let mut counts = BTreeMap::new();
        for name in dirs.iter().take(CHILD_COUNT_MAX_DIRS) {
            if cancel.is_cancelled() {
                return true;
            }
            if let Ok(iter) = vfs.read_dir(&path.path.join(name)) {
                let count = iter
                    .take(CHILD_COUNT_MAX_ENTRIES)
                    .filter_map(Result::ok)
                    .filter(|de| *show_hidden || !is_hidden_name(&de.name))
                    .count();
                let _ = counts.insert(name.clone(), count);
            }
        }
        if cancel.is_cancelled() {
            return true;
        }
        let _ = tx.send(AppEvent::ChildCountsLoaded {
            req: *req,
            path: path.clone(),
            counts,
        });
        true
    }
}

pub struct ListCompletionsHandler {
    vfs: Arc<VfsRegistry>,
}

impl ListCompletionsHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }

    fn list(&self, dir: &VPath, cancel: &CancelToken) -> Result<Vec<ListedEntry>, String> {
        let vfs = self.vfs.resolve(dir).map_err(|err| err.to_string())?;
        let iter = vfs.read_dir(&dir.path).map_err(|err| err.to_string())?;
        let mut entries = Vec::new();
        for item in iter.take(COMPLETION_LIST_MAX) {
            if cancel.is_cancelled() {
                break;
            }
            let Ok(item) = item else {
                continue;
            };
            let is_dir = match item.metadata.as_ref().map(|meta| meta.kind) {
                Some(EntryKind::Dir) => true,
                Some(EntryKind::Link { .. }) | None => vfs
                    .metadata(&item.path)
                    .is_ok_and(|meta| meta.kind == EntryKind::Dir),
                Some(_) => false,
            };
            entries.push(ListedEntry {
                hidden: item
                    .metadata
                    .as_ref()
                    .map_or_else(|| is_hidden_name(&item.name), |meta| meta.is_hidden),
                name: item.name,
                is_dir,
            });
        }
        Ok(entries)
    }
}

impl EffectHandler<Effect, AppEvent> for ListCompletionsHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::ListCompletions { req, dir } = effect else {
            return false;
        };
        let result = self.list(dir, cancel);
        if !cancel.is_cancelled() {
            let _ = tx.send(AppEvent::CompletionsListed {
                req: *req,
                dir: dir.path.clone(),
                result,
            });
        }
        true
    }
}

pub struct ClassifyOpenHandler {
    vfs: Arc<VfsRegistry>,
}

impl ClassifyOpenHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }
}

impl ClassifyOpenHandler {
    fn resolve(&self, path: &VPath, display: &str) -> Result<ResolvedOpen, String> {
        let vfs = self
            .vfs
            .resolve(path)
            .map_err(|err| format!("{display}: {err}"))?;
        let meta = vfs.metadata(&path.path).map_err(|err| {
            if err.kind() == io::ErrorKind::NotFound {
                format!("no such file or directory: {display}")
            } else {
                format!("{display}: {err}")
            }
        })?;
        match meta.kind {
            EntryKind::Dir => Ok(ResolvedOpen::Directory),
            EntryKind::File => {
                let target = classify::classify_with_vfs(vfs.as_ref(), &path.path);
                let image_dimensions = if target.is_image() {
                    classify::read_image_dimensions_with_vfs(vfs.as_ref(), &path.path)
                } else {
                    None
                };
                Ok(ResolvedOpen::File {
                    target,
                    size: meta.size,
                    image_dimensions,
                })
            }
            _ => Ok(ResolvedOpen::Special),
        }
    }
}

impl EffectHandler<Effect, AppEvent> for ClassifyOpenHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        if let Effect::ResolveOpen {
            req,
            path,
            display,
            mode,
        } = effect
        {
            if cancel.is_cancelled() {
                return true;
            }
            let resolved = self.resolve(path, display);
            if !cancel.is_cancelled() {
                let _ = tx.send(AppEvent::OpenResolved {
                    req: *req,
                    path: path.clone(),
                    display: display.clone(),
                    mode: *mode,
                    resolved,
                });
            }
            return true;
        }
        let Effect::ClassifyOpen { req, path, size, how } = effect else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let (target, image_dimensions) = match self.vfs.resolve(path) {
            Ok(vfs) => {
                let target = classify::classify_with_vfs(vfs.as_ref(), &path.path);
                let dims = if target.is_image() {
                    classify::read_image_dimensions_with_vfs(vfs.as_ref(), &path.path)
                } else {
                    None
                };
                (target, dims)
            }
            Err(_) => (OpenTarget::Binary { mime: None }, None),
        };
        if cancel.is_cancelled() {
            return true;
        }
        let _ = tx.send(AppEvent::OpenClassified {
            req: *req,
            path: path.clone(),
            target,
            size: *size,
            image_dimensions,
            how: *how,
        });
        true
    }
}

pub fn default_worker_count() -> usize {
    let count = thread::available_parallelism().map_or(2, NonZero::get);
    clamp_worker_count(count)
}

pub fn clamp_worker_count(count: usize) -> usize {
    count.clamp(2, 8)
}

struct Job<Eff> {
    effect: Eff,
    cancel: CancelToken,
}

pub struct WorkerPool<Eff> {
    job_tx: Option<Sender<Job<Eff>>>,
    done_rx: Receiver<()>,
    workers: Vec<JoinHandle<()>>,
}

impl<Eff: Send + 'static> WorkerPool<Eff> {
    pub fn new<Ev, E, P>(size: usize, executor: E, event_tx: &Sender<Ev>, on_panic: P) -> io::Result<Self>
    where
        Ev: Send + 'static,
        E: EffectExecutor<Eff, Ev>,
        P: Fn(String) -> Ev + Send + Sync + 'static,
    {
        let size = size.max(1);
        let (job_tx, job_rx) = crossbeam_channel::unbounded::<Job<Eff>>();
        let (done_tx, done_rx) = crossbeam_channel::bounded::<()>(size);
        let executor = Arc::new(executor);
        let on_panic = Arc::new(on_panic);
        let mut workers = Vec::with_capacity(size);

        for idx in 0..size {
            let job_rx = job_rx.clone();
            let event_tx = event_tx.clone();
            let executor = Arc::clone(&executor);
            let on_panic = Arc::clone(&on_panic);
            let done_tx = done_tx.clone();

            let handle = thread::Builder::new()
                .name(format!("worker-{idx}"))
                .spawn(move || {
                    for job in &job_rx {
                        let result = with_worker_panic_guard(|| {
                            panic::catch_unwind(AssertUnwindSafe(|| {
                                executor.execute(job.effect, &job.cancel, &event_tx);
                            }))
                        });
                        if let Err(payload) = result {
                            let message = panic_payload_to_string(payload.as_ref());
                            let _ = event_tx.send(on_panic(message));
                        }
                    }
                    let _ = done_tx.send(());
                })?;
            workers.push(handle);
        }

        Ok(Self {
            job_tx: Some(job_tx),
            done_rx,
            workers,
        })
    }

    #[allow(dead_code)]
    pub fn size(&self) -> usize {
        self.workers.len()
    }

    #[allow(dead_code)]
    pub fn submit(&self, effect: Eff) -> CancelToken {
        let cancel = CancelToken::new();
        self.submit_with_token(effect, cancel.clone());
        cancel
    }

    #[allow(dead_code)]
    pub fn submit_with_token(&self, effect: Eff, cancel: CancelToken) {
        if let Some(tx) = &self.job_tx {
            let _ = tx.send(Job { effect, cancel });
        }
    }

    pub fn shutdown(self) {
        self.shutdown_within(SHUTDOWN_TIMEOUT);
    }

    pub fn shutdown_within(mut self, timeout: Duration) {
        self.shutdown_inner(timeout);
    }
}

impl<Eff> WorkerPool<Eff> {
    fn shutdown_inner(&mut self, timeout: Duration) {
        self.job_tx.take();
        if self.workers.is_empty() {
            return;
        }
        let deadline = Instant::now() + timeout;
        let mut finished = 0;
        while finished < self.workers.len() {
            if self.done_rx.recv_deadline(deadline).is_ok() {
                finished += 1;
            } else {
                break;
            }
        }
        if finished == self.workers.len() {
            for handle in self.workers.drain(..) {
                let _ = handle.join();
            }
        } else {
            self.workers.clear();
        }
    }
}

impl<Eff> Drop for WorkerPool<Eff> {
    fn drop(&mut self) {
        self.shutdown_inner(SHUTDOWN_TIMEOUT);
    }
}

fn panic_payload_to_string(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "worker panicked".to_owned()
    }
}

thread_local! {
    static IN_WORKER_JOB: Cell<bool> = const { Cell::new(false) };
}

pub fn in_worker_job() -> bool {
    IN_WORKER_JOB.with(Cell::get)
}

fn with_worker_panic_guard<R>(f: impl FnOnce() -> R) -> R {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            IN_WORKER_JOB.with(|flag| flag.set(false));
        }
    }
    IN_WORKER_JOB.with(|flag| flag.set(true));
    let _reset = Reset;
    f()
}

enum TickCmd {
    SetFast(bool),
}

pub struct TickThread {
    cmd_tx: Option<Sender<TickCmd>>,
    fast: AtomicBool,
    handle: Option<JoinHandle<()>>,
}

impl TickThread {
    pub fn spawn(tx: Sender<AppEvent>, interval: Duration) -> io::Result<Self> {
        Self::spawn_with_short(tx, interval, SHORT_TICK_INTERVAL.min(interval))
    }

    pub fn spawn_with_short(
        tx: Sender<AppEvent>,
        interval: Duration,
        short_interval: Duration,
    ) -> io::Result<Self> {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded::<TickCmd>();
        let handle = thread::Builder::new().name("tick".into()).spawn(move || {
            let mut current = interval;
            loop {
                match cmd_rx.recv_timeout(current) {
                    Ok(TickCmd::SetFast(fast)) => {
                        current = if fast { short_interval } else { interval };
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        if tx.send(AppEvent::Tick).is_err() {
                            break;
                        }
                    }
                }
            }
        })?;
        Ok(Self {
            cmd_tx: Some(cmd_tx),
            fast: AtomicBool::new(false),
            handle: Some(handle),
        })
    }

    pub fn set_fast(&self, fast: bool) {
        let prev = self.fast.swap(fast, Ordering::Relaxed);
        if prev != fast
            && let Some(tx) = &self.cmd_tx
        {
            let _ = tx.send(TickCmd::SetFast(fast));
        }
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.cmd_tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TickThread {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

pub fn run_event_loop<S, Eff, U, X, Dirty, D, Q>(
    state: &mut S,
    event_rx: &Receiver<AppEvent>,
    mut update: U,
    mut dispatch: X,
    mut is_dirty: Dirty,
    mut draw: D,
    mut should_quit: Q,
) -> io::Result<()>
where
    U: FnMut(&mut S, AppEvent) -> Vec<Eff>,
    X: FnMut(Eff),
    Dirty: FnMut(&S) -> bool,
    D: FnMut(&mut S) -> io::Result<()>,
    Q: FnMut(&S) -> bool,
{
    while !should_quit(state) {
        let Ok(event) = event_rx.recv() else {
            break;
        };
        let effects = update(state, event);
        for effect in effects {
            dispatch(effect);
        }
        if should_quit(state) {
            break;
        }
        if is_dirty(state) {
            draw(state)?;
        }
    }
    Ok(())
}

pub struct SearchHomeHandler {
    vfs: Arc<VfsRegistry>,
}

impl SearchHomeHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }
}

impl EffectHandler<Effect, AppEvent> for SearchHomeHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::SearchHome {
            req,
            root,
            query,
            show_hidden,
            max_results,
        } = effect
        else {
            return false;
        };
        let needle = query.to_lowercase();
        let mut stack = vec![root.clone()];
        let mut lines = Vec::new();
        let mut links = Vec::new();
        let mut capped = false;
        let mut last_flush = Instant::now();
        let mut last_sent = 0usize;

        while let Some(dir) = stack.pop() {
            if cancel.is_cancelled() {
                break;
            }
            let Ok(vfs) = self.vfs.resolve(&dir) else {
                continue;
            };
            let Ok(entries) = vfs.read_dir(&dir.path) else {
                continue;
            };
            let mut subdirs = Vec::new();
            for entry in entries {
                if cancel.is_cancelled() {
                    break;
                }
                let Ok(entry) = entry else {
                    continue;
                };
                let is_hidden = entry
                    .metadata
                    .as_ref()
                    .map_or_else(|| is_hidden_name(&entry.name), |meta| meta.is_hidden);
                if !show_hidden && (is_hidden || is_search_home_skipped(&entry.name)) {
                    continue;
                }
                let child = VPath {
                    backend: dir.backend.clone(),
                    path: entry.path.clone(),
                };
                if entry.name.to_lowercase().contains(&needle) {
                    if lines.len() >= *max_results {
                        capped = true;
                        break;
                    }
                    let line_idx = lines.len();
                    let display = display_under_home(&entry.path, &root.path);
                    lines.push(display);
                    links.push(OutputLink {
                        line: line_idx,
                        path: entry.path.clone(),
                        line_number: None,
                    });
                    if lines.len() - last_sent >= 25 || last_flush.elapsed() >= Duration::from_millis(60) {
                        let _ = tx.send(AppEvent::SearchHomeProgress {
                            req: *req,
                            query: query.clone(),
                            lines: lines.clone(),
                            links: links.clone(),
                            done: false,
                            capped: false,
                            cancelled: false,
                        });
                        last_sent = lines.len();
                        last_flush = Instant::now();
                    }
                }
                let is_dir = match entry.metadata.as_ref().map(|meta| meta.kind) {
                    Some(EntryKind::Dir) => true,
                    None => vfs
                        .symlink_metadata(&entry.path)
                        .is_ok_and(|meta| meta.kind == EntryKind::Dir),
                    Some(_) => false,
                };
                if is_dir {
                    subdirs.push(child);
                }
            }
            if capped {
                break;
            }
            for sub in subdirs.into_iter().rev() {
                stack.push(sub);
            }
        }
        let cancelled = cancel.is_cancelled();
        let _ = tx.send(AppEvent::SearchHomeProgress {
            req: *req,
            query: query.clone(),
            lines,
            links,
            done: true,
            capped,
            cancelled,
        });
        true
    }
}

fn is_search_home_skipped(name: &str) -> bool {
    is_hidden_name(name) || name == ".git" || name == "node_modules"
}

fn display_under_home(path: &std::path::Path, home: &std::path::Path) -> String {
    if let Ok(rel) = path.strip_prefix(home) {
        if rel.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rel.to_string_lossy())
        }
    } else {
        path.to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum FakeEffect {
        Echo(String),
        CheckCancel,
        Panic(&'static str),
        Sleep(Duration),
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum FakeEvent {
        Echoed(String),
        Cancelled(bool),
        Panicked(String),
    }

    #[test]
    fn worker_count_clamps_between_2_and_8() {
        assert_eq!(clamp_worker_count(1), 2);
        assert_eq!(clamp_worker_count(2), 2);
        assert_eq!(clamp_worker_count(4), 4);
        assert_eq!(clamp_worker_count(8), 8);
        assert_eq!(clamp_worker_count(32), 8);
        assert!((2..=8).contains(&default_worker_count()));
    }

    #[test]
    fn pool_executes_fake_effect_and_returns_event() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut registry = EffectRegistry::new();
        registry.register_fn(|effect: &FakeEffect, _cancel, tx: &Sender<FakeEvent>| {
            if let FakeEffect::Echo(msg) = effect {
                let _ = tx.send(FakeEvent::Echoed(msg.clone()));
                true
            } else {
                false
            }
        });

        let pool = WorkerPool::new(2, registry, &tx, FakeEvent::Panicked).unwrap();
        assert_eq!(pool.size(), 2);
        pool.submit(FakeEffect::Echo("hello".to_owned()));

        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(ev, FakeEvent::Echoed("hello".to_owned()));
        pool.shutdown();
    }

    #[test]
    fn pool_catches_worker_panic_and_survives() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut registry = EffectRegistry::new();
        registry.register_fn(
            |effect: &FakeEffect, _cancel, tx: &Sender<FakeEvent>| match effect {
                FakeEffect::Panic(msg) => panic!("{msg}"),
                FakeEffect::Echo(msg) => {
                    let _ = tx.send(FakeEvent::Echoed(msg.clone()));
                    true
                }
                _ => false,
            },
        );

        let pool = WorkerPool::new(1, registry, &tx, FakeEvent::Panicked).unwrap();
        pool.submit(FakeEffect::Panic("boom"));

        let err_ev = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(err_ev, FakeEvent::Panicked("boom".to_owned()));

        pool.submit(FakeEffect::Echo("still alive".to_owned()));
        let ok_ev = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(ok_ev, FakeEvent::Echoed("still alive".to_owned()));
        pool.shutdown();
    }

    #[test]
    fn cancel_token_is_visible_to_worker() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut registry = EffectRegistry::new();
        registry.register_fn(|effect: &FakeEffect, cancel, tx: &Sender<FakeEvent>| {
            if matches!(effect, FakeEffect::CheckCancel) {
                let _ = tx.send(FakeEvent::Cancelled(cancel.is_cancelled()));
                true
            } else {
                false
            }
        });

        let pool = WorkerPool::new(2, registry, &tx, FakeEvent::Panicked).unwrap();
        let token = CancelToken::new();
        token.cancel();
        pool.submit_with_token(FakeEffect::CheckCancel, token);

        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(ev, FakeEvent::Cancelled(true));
        pool.shutdown();
    }

    #[test]
    fn event_loop_draws_only_when_dirty() {
        struct State {
            dirty: bool,
            should_quit: bool,
            draws: usize,
        }

        let (tx, rx) = crossbeam_channel::unbounded();
        tx.send(AppEvent::Tick).unwrap();
        tx.send(AppEvent::Tick).unwrap();
        tx.send(AppEvent::Resize(80, 24)).unwrap();
        tx.send(AppEvent::Tick).unwrap();
        tx.send(AppEvent::QuitSignal).unwrap();

        let mut state = State {
            dirty: false,
            should_quit: false,
            draws: 0,
        };

        run_event_loop(
            &mut state,
            &rx,
            |s, ev| match ev {
                AppEvent::Resize(_, _) => {
                    s.dirty = true;
                    Vec::new()
                }
                AppEvent::QuitSignal => {
                    s.should_quit = true;
                    vec![Effect::Quit]
                }
                _ => Vec::new(),
            },
            |_eff| {},
            |s| s.dirty,
            |s| {
                s.draws += 1;
                s.dirty = false;
                Ok(())
            },
            |s| s.should_quit,
        )
        .unwrap();

        assert_eq!(state.draws, 1);
        assert!(state.should_quit);
    }

    #[test]
    fn tick_and_pool_shutdown_within_200ms() {
        let (tx, _rx) = crossbeam_channel::unbounded();
        let tick = TickThread::spawn(tx.clone(), TICK_INTERVAL).unwrap();
        let pool = WorkerPool::new(
            default_worker_count(),
            EffectRegistry::<Effect, AppEvent>::new(),
            &tx,
            |message| AppEvent::WorkerError { message },
        )
        .unwrap();

        let start = Instant::now();
        tick.stop();
        pool.shutdown();
        assert!(start.elapsed() < SHUTDOWN_TIMEOUT);
    }

    #[test]
    fn stuck_worker_is_detached_within_timeout() {
        let (tx, _rx) = crossbeam_channel::unbounded();
        let mut registry = EffectRegistry::new();
        registry.register_fn(|effect: &FakeEffect, _cancel, _tx: &Sender<FakeEvent>| {
            if let FakeEffect::Sleep(dur) = effect {
                thread::sleep(*dur);
                true
            } else {
                false
            }
        });

        let pool = WorkerPool::new(1, registry, &tx, FakeEvent::Panicked).unwrap();
        pool.submit(FakeEffect::Sleep(Duration::from_secs(2)));

        let start = Instant::now();
        pool.shutdown_within(Duration::from_millis(50));
        assert!(start.elapsed() < SHUTDOWN_TIMEOUT);
    }

    #[test]
    fn load_dir_handler_lists_vfs_and_reports_errors() {
        use std::io::Write as _;
        use std::path::Path;

        use clifexp_platform::vfs::{BackendId, MemFs, VirtualFs, WriteOpts};

        let mem = Arc::new(MemFs::new());
        mem.create_dir(Path::new("/docs")).unwrap();
        {
            let mut w = mem
                .create_write(Path::new("/docs/file10.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(b"10").unwrap();
        }
        {
            let mut w = mem
                .create_write(Path::new("/docs/file2.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(b"2").unwrap();
        }

        let mut vfs_reg = VfsRegistry::new();
        vfs_reg.register(mem);
        let mut eff_reg = EffectRegistry::new();
        eff_reg.register(LoadDirHandler::new(Arc::new(vfs_reg)));

        let (tx, rx) = crossbeam_channel::unbounded();
        let pool = WorkerPool::new(2, eff_reg, &tx, |message| AppEvent::WorkerError { message }).unwrap();

        let ok_path = VPath {
            backend: BackendId::Remote("mem".to_owned()),
            path: PathBuf::from("/docs"),
        };
        let mut slot = crate::state::ReqSlot::new();
        let req1 = slot.next();
        pool.submit(Effect::LoadDir {
            req: req1,
            path: ok_path.clone(),
            opts: ListOptions::default(),
        });

        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        match ev {
            AppEvent::DirLoaded { req, path, result } => {
                assert_eq!(req, req1);
                assert_eq!(path, ok_path);
                let entries = result.unwrap();
                let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
                assert_eq!(names, vec!["file2.txt", "file10.txt"]);
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let missing_path = VPath {
            backend: BackendId::Remote("mem".to_owned()),
            path: PathBuf::from("/missing"),
        };
        let req2 = slot.next();
        pool.submit(Effect::LoadDir {
            req: req2,
            path: missing_path.clone(),
            opts: ListOptions::default(),
        });

        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        match ev {
            AppEvent::DirLoaded { req, path, result } => {
                assert_eq!(req, req2);
                assert_eq!(path, missing_path);
                assert!(result.is_err());
            }
            other => panic!("unexpected event: {other:?}"),
        }

        pool.shutdown();
    }

    #[test]
    fn classify_open_handler_sniffs_content_and_image_dimensions() {
        use std::io::Write as _;
        use std::path::Path;

        use clifexp_platform::vfs::{BackendId, MemFs, VirtualFs, WriteOpts};

        let mem = Arc::new(MemFs::new());
        {
            let mut w = mem.create_write(Path::new("/run"), WriteOpts::default()).unwrap();
            w.write_all(b"#!/usr/bin/env python3\nprint(1)\n").unwrap();
        }
        {
            let mut png = vec![0u8; 24];
            png[0..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
            png[12..16].copy_from_slice(b"IHDR");
            png[16..20].copy_from_slice(&640u32.to_be_bytes());
            png[20..24].copy_from_slice(&480u32.to_be_bytes());
            let mut w = mem.create_write(Path::new("/img"), WriteOpts::default()).unwrap();
            w.write_all(&png).unwrap();
        }

        let mut vfs_reg = VfsRegistry::new();
        vfs_reg.register(mem);
        let mut eff_reg = EffectRegistry::new();
        eff_reg.register(ClassifyOpenHandler::new(Arc::new(vfs_reg)));

        let (tx, rx) = crossbeam_channel::unbounded();
        let pool = WorkerPool::new(2, eff_reg, &tx, |message| AppEvent::WorkerError { message }).unwrap();

        let mut slot = crate::state::ReqSlot::new();
        let req1 = slot.next();
        let script_path = VPath {
            backend: BackendId::Remote("mem".to_owned()),
            path: PathBuf::from("/run"),
        };
        pool.submit(Effect::ClassifyOpen {
            req: req1,
            path: script_path.clone(),
            size: Some(31),
            how: OpenAs::Default,
        });

        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        match ev {
            AppEvent::OpenClassified {
                req,
                path,
                target,
                image_dimensions,
                ..
            } => {
                assert_eq!(req, req1);
                assert_eq!(path, script_path);
                assert!(matches!(target, OpenTarget::Code { syntax: Some(_) }));
                assert_eq!(image_dimensions, None);
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let req2 = slot.next();
        let img_path = VPath {
            backend: BackendId::Remote("mem".to_owned()),
            path: PathBuf::from("/img"),
        };
        pool.submit(Effect::ClassifyOpen {
            req: req2,
            path: img_path.clone(),
            size: Some(24),
            how: OpenAs::Default,
        });

        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        match ev {
            AppEvent::OpenClassified {
                req,
                path,
                target,
                image_dimensions,
                ..
            } => {
                assert_eq!(req, req2);
                assert_eq!(path, img_path);
                assert_eq!(target, OpenTarget::Image);
                assert_eq!(image_dimensions, Some((640, 480)));
            }
            other => panic!("unexpected event: {other:?}"),
        }

        pool.shutdown();
    }
}
