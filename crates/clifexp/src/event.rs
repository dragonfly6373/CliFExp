use std::any::Any;
use std::io;
use std::num::NonZero;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use clifexp_platform::meta::Entry;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use crossterm::event::{self as term_event, Event, KeyEvent};

use crate::state::{ReqId, TabId};
use crate::terminal;

pub const TICK_INTERVAL: Duration = Duration::from_millis(250);
pub const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(200);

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    Key(KeyEvent),
    Resize(u16, u16),
    Paste(String),
    Tick,
    QuitSignal,
    InputError(String),
    WorkerError {
        message: String,
    },
    #[allow(dead_code)]
    DirLoaded {
        req: ReqId,
        path: PathBuf,
        result: Result<Vec<Entry>, String>,
    },
    #[allow(dead_code)]
    ImageDecoded {
        req: ReqId,
        result: Result<(u32, u32), String>,
    },
    #[allow(dead_code)]
    OpenTab {
        path: PathBuf,
        canonical: Option<PathBuf>,
    },
    #[allow(dead_code)]
    DocLoaded {
        tab_id: TabId,
    },
    #[allow(dead_code)]
    CloseTab {
        id: TabId,
    },
    #[allow(dead_code)]
    ShowOutput {
        command: String,
        lines: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    DecodeImage {
        req: ReqId,
        path: PathBuf,
    },
    #[allow(dead_code)]
    RenderDoc {
        tab_id: TabId,
        path: PathBuf,
    },
    RunCommand(String),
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
                        let result = terminal::with_worker_panic_guard(|| {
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

// Detached input thread; never joined because crossterm read spins on a hung-up tty.
pub fn spawn_input_thread(tx: Sender<AppEvent>) -> io::Result<()> {
    thread::Builder::new().name("input".into()).spawn(move || {
        loop {
            match term_event::read() {
                Ok(Event::Key(key)) => {
                    if tx.send(AppEvent::Key(key)).is_err() {
                        break;
                    }
                }
                Ok(Event::Resize(w, h)) => {
                    if tx.send(AppEvent::Resize(w, h)).is_err() {
                        break;
                    }
                }
                Ok(Event::Paste(text)) => {
                    if tx.send(AppEvent::Paste(text)).is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                Err(err) => {
                    let _ = tx.send(AppEvent::InputError(err.to_string()));
                    break;
                }
            }
        }
    })?;
    Ok(())
}

pub struct TickThread {
    stop_tx: Option<Sender<()>>,
    handle: Option<JoinHandle<()>>,
}

impl TickThread {
    pub fn spawn(tx: Sender<AppEvent>, interval: Duration) -> io::Result<Self> {
        let (stop_tx, stop_rx) = crossbeam_channel::bounded::<()>(0);
        let handle = thread::Builder::new().name("tick".into()).spawn(move || {
            loop {
                match stop_rx.recv_timeout(interval) {
                    Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        if tx.send(AppEvent::Tick).is_err() {
                            break;
                        }
                    }
                }
            }
        })?;
        Ok(Self {
            stop_tx: Some(stop_tx),
            handle: Some(handle),
        })
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop_tx.take();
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

        let ev = rx.recv_timeout(Duration::from_secs(1)).unwrap();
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

        let ev = rx.recv_timeout(Duration::from_secs(1)).unwrap();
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
}
