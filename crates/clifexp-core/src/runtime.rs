use std::io;
use std::sync::Arc;

use clifexp_platform::git::GitStatusCache;
use clifexp_platform::vfs::VfsRegistry;
use crossbeam_channel::Sender;

use crate::event::{
    self, AppEvent, CancelToken, ClassifyOpenHandler, Effect, EffectRegistry, LoadDirHandler,
    LoadGitStatusHandler, WorkerPool,
};
use crate::preview::LoadPreviewHandler;

/// Worker pool with the default effect handlers and the per-kind cancellation shared by every frontend.
pub struct EffectRuntime {
    pool: WorkerPool<Effect>,
    git_cache: Arc<GitStatusCache>,
    preview_cancel: Option<CancelToken>,
    git_cancel: Option<CancelToken>,
    open_cancel: Option<CancelToken>,
}

impl EffectRuntime {
    /// Starts the worker pool over `vfs`; workers report results and panics on `event_tx`.
    ///
    /// # Errors
    /// Returns an error when a worker thread cannot be spawned.
    pub fn new(vfs: &Arc<VfsRegistry>, event_tx: &Sender<AppEvent>) -> io::Result<Self> {
        let git_handler = LoadGitStatusHandler::new(Arc::clone(vfs));
        let git_cache = git_handler.cache();
        let mut registry = EffectRegistry::<Effect, AppEvent>::new();
        registry.register(LoadDirHandler::new(Arc::clone(vfs)));
        registry.register(git_handler);
        registry.register(LoadPreviewHandler::new(Arc::clone(vfs)));
        registry.register(ClassifyOpenHandler::new(Arc::clone(vfs)));
        registry.register_fn(|effect: &Effect, _cancel, _tx| matches!(effect, Effect::RunCommand(_)));
        let pool = WorkerPool::new(event::default_worker_count(), registry, event_tx, |message| {
            AppEvent::WorkerError { message }
        })?;
        Ok(Self {
            pool,
            git_cache,
            preview_cancel: None,
            git_cancel: None,
            open_cancel: None,
        })
    }

    /// Submits `effect`, cancelling the previous request of the same kind for previews, git status and open.
    pub fn dispatch(&mut self, effect: Effect) {
        match effect {
            Effect::DecodeImage { .. } | Effect::RenderDoc { .. } | Effect::Quit => {}
            Effect::LoadPreview { .. } => {
                replace_token(&mut self.preview_cancel, self.pool.submit(effect));
            }
            Effect::LoadGitStatus { .. } => {
                replace_token(&mut self.git_cancel, self.pool.submit(effect));
            }
            Effect::ClassifyOpen { .. } => {
                replace_token(&mut self.open_cancel, self.pool.submit(effect));
            }
            Effect::RunCommand(_) => {
                self.git_cache.invalidate_all();
                let _ = self.pool.submit(effect);
            }
            Effect::LoadDir { .. } => {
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

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use clifexp_platform::listing::ListOptions;
    use clifexp_platform::vfs::VPath;

    use super::*;
    use crate::state::ReqSlot;

    #[test]
    fn dispatch_runs_load_dir_and_ignores_unhandled_effects() {
        let dir = std::env::temp_dir();
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut runtime = EffectRuntime::new(&Arc::new(VfsRegistry::with_local()), &tx).expect("runtime");
        runtime.dispatch(Effect::Quit);
        runtime.dispatch(Effect::RenderDoc {
            tab_id: crate::state::TabSet::new().active_id(),
            path: Path::new("x.md").to_path_buf(),
        });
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
}
