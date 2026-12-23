use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clifexp_engine::builtins::Registry;
use clifexp_engine::exec::{Choice, CommandOutcome, ExecConfig, ExecContext, PromptRequest, Prompter};
use clifexp_engine::expand::Vars;
use clifexp_platform::path::Platform;
use clifexp_platform::trash::{SystemTrash, TrashBackend};
use clifexp_platform::vfs::{VPath, VfsRegistry};
use crossbeam_channel::{RecvTimeoutError, Sender};

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};
use crate::state::ReqId;

const PROMPT_POLL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRequest {
    pub req: ReqId,
    pub line: String,
    pub cwd: VPath,
    pub home: PathBuf,
    pub show_hidden: bool,
    pub config: ExecConfig,
    pub oldpwd: Option<PathBuf>,
    pub utc_offset_secs: i64,
}

#[derive(Clone)]
pub struct ReplyTx(pub Sender<Choice>);

impl ReplyTx {
    pub fn send(&self, choice: Choice) {
        let _ = self.0.send(choice);
    }
}

impl fmt::Debug for ReplyTx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReplyTx")
    }
}

impl PartialEq for ReplyTx {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_channel(&other.0)
    }
}

impl Eq for ReplyTx {}

struct ChannelPrompter {
    req: ReqId,
    tx: Sender<AppEvent>,
    cancel: CancelToken,
}

impl Prompter for ChannelPrompter {
    fn ask(&self, request: &PromptRequest) -> Choice {
        let (reply_tx, reply_rx) = crossbeam_channel::bounded(1);
        let event = AppEvent::ConfirmRequest {
            req: self.req,
            request: request.clone(),
            reply: ReplyTx(reply_tx),
        };
        if self.tx.send(event).is_err() {
            return Choice::Cancel;
        }
        loop {
            match reply_rx.recv_timeout(PROMPT_POLL) {
                Ok(choice) => return choice,
                Err(RecvTimeoutError::Timeout) if !self.cancel.is_cancelled() => {}
                Err(_) => return Choice::Cancel,
            }
        }
    }
}

pub struct RunCommandHandler {
    vfs: Arc<VfsRegistry>,
    registry: Registry,
    platform: Platform,
    trash: Arc<dyn TrashBackend>,
}

impl RunCommandHandler {
    #[must_use]
    pub fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self::with_registry(vfs, Registry::standard())
    }

    #[must_use]
    pub fn with_registry(vfs: Arc<VfsRegistry>, registry: Registry) -> Self {
        Self {
            vfs,
            registry,
            platform: Platform::current(),
            trash: Arc::new(SystemTrash),
        }
    }

    #[must_use]
    pub fn with_trash(mut self, trash: Arc<dyn TrashBackend>) -> Self {
        self.trash = trash;
        self
    }

    fn run(&self, request: &CommandRequest, cancel: &CancelToken, tx: &Sender<AppEvent>) -> CommandOutcome {
        let fs = match self.vfs.resolve(&request.cwd) {
            Ok(fs) => fs,
            Err(error) => {
                return CommandOutcome::error(request.line.trim(), 1, vec![error.to_string()], None);
            }
        };
        let mut ctx = ExecContext::new(fs, request.cwd.clone(), request.home.clone());
        ctx.platform = self.platform;
        ctx.vars = Vars::from_env();
        ctx.show_hidden = request.show_hidden;
        ctx.config = request.config;
        ctx.oldpwd.clone_from(&request.oldpwd);
        ctx.utc_offset_secs = request.utc_offset_secs;
        ctx.cancel = cancel.flag();
        ctx.trash = Arc::clone(&self.trash);
        ctx.prompter = Arc::new(ChannelPrompter {
            req: request.req,
            tx: tx.clone(),
            cancel: cancel.clone(),
        });
        self.registry.execute(&request.line, &ctx)
    }
}

impl EffectHandler<Effect, AppEvent> for RunCommandHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::RunCommand(request) = effect else {
            return false;
        };
        let outcome = self.run(request, cancel, tx);
        let _ = tx.send(AppEvent::CommandDone {
            req: request.req,
            line: request.line.clone(),
            outcome,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::thread;

    use clap::Parser;
    use clifexp_engine::builtins::{Builtin, BuiltinArgs, Echo, Invocation};
    use clifexp_engine::exec::{CmdError, Output, Status};
    use clifexp_platform::vfs::{MemFs, VirtualFs as _};

    use super::*;
    use crate::event::{EffectRegistry, WorkerPool};
    use crate::state::ReqSlot;

    #[derive(Debug, Parser)]
    struct Ask;

    impl BuiltinArgs for Ask {
        const NAME: &'static str = "ask";
        const SUMMARY: &'static str = "Asks twice and prints the answers";

        fn run(
            self,
            _invocation: &Invocation<'_>,
            ctx: &ExecContext,
            out: &mut Output,
        ) -> Result<(), CmdError> {
            let first = ctx.ask(&PromptRequest::with_all("overwrite a?"));
            let second = ctx.confirm("really?");
            out.line(format!("{first:?} {second}"));
            Ok(())
        }
    }

    #[derive(Debug, Parser)]
    struct Spin;

    impl BuiltinArgs for Spin {
        const NAME: &'static str = "spin";
        const SUMMARY: &'static str = "Runs until cancelled";

        fn run(
            self,
            _invocation: &Invocation<'_>,
            ctx: &ExecContext,
            _out: &mut Output,
        ) -> Result<(), CmdError> {
            loop {
                ctx.check_cancel()?;
                thread::sleep(Duration::from_millis(2));
            }
        }
    }

    static TEST_BUILTINS: [Builtin; 3] = [Builtin::of::<Echo>(), Builtin::of::<Ask>(), Builtin::of::<Spin>()];

    fn pool() -> (WorkerPool<Effect>, crossbeam_channel::Receiver<AppEvent>, VPath) {
        let mem = MemFs::new();
        mem.create_dir(Path::new("/w")).unwrap();
        let cwd = VPath {
            backend: mem.id(),
            path: PathBuf::from("/w"),
        };
        let mut vfs = VfsRegistry::with_local();
        vfs.register(Arc::new(mem));
        let mut registry = EffectRegistry::<Effect, AppEvent>::new();
        registry.register(RunCommandHandler::with_registry(
            Arc::new(vfs),
            Registry::new(&TEST_BUILTINS),
        ));
        let (tx, rx) = crossbeam_channel::unbounded();
        let pool = WorkerPool::new(2, registry, &tx, |message| AppEvent::WorkerError { message }).unwrap();
        (pool, rx, cwd)
    }

    fn request(req: ReqId, line: &str, cwd: &VPath) -> Effect {
        Effect::RunCommand(CommandRequest {
            req,
            line: line.to_owned(),
            cwd: cwd.clone(),
            home: PathBuf::from("/w"),
            show_hidden: false,
            config: ExecConfig::default(),
            oldpwd: None,
            utc_offset_secs: 0,
        })
    }

    fn recv(rx: &crossbeam_channel::Receiver<AppEvent>) -> AppEvent {
        rx.recv_timeout(Duration::from_secs(5))
            .expect("event from worker")
    }

    #[test]
    fn worker_runs_a_command_and_reports_the_outcome() {
        let (pool, rx, cwd) = pool();
        let req = ReqSlot::new().next();
        let _ = pool.submit(request(req, " echo $PWD 'a b' ", &cwd));
        let AppEvent::CommandDone {
            req: done,
            line,
            outcome,
        } = recv(&rx)
        else {
            panic!("expected CommandDone");
        };
        assert_eq!((done, line.as_str()), (req, " echo $PWD 'a b' "));
        assert_eq!(outcome.stdout, vec!["/w a b"]);
        assert_eq!(outcome.command_line, "echo $PWD 'a b'");
        pool.shutdown();
    }

    #[test]
    fn worker_blocks_on_confirm_until_answered() {
        let (pool, rx, cwd) = pool();
        let req = ReqSlot::new().next();
        let _ = pool.submit(request(req, "ask", &cwd));
        let AppEvent::ConfirmRequest {
            req: asking,
            request,
            reply,
        } = recv(&rx)
        else {
            panic!("expected ConfirmRequest");
        };
        assert_eq!(asking, req);
        assert_eq!(request, PromptRequest::with_all("overwrite a?"));
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
        reply.send(Choice::All);
        let AppEvent::ConfirmRequest { request, reply, .. } = recv(&rx) else {
            panic!("expected second ConfirmRequest");
        };
        assert_eq!(request, PromptRequest::yes_no("really?"));
        reply.send(Choice::Yes);
        let AppEvent::CommandDone { outcome, .. } = recv(&rx) else {
            panic!("expected CommandDone");
        };
        assert_eq!(outcome.stdout, vec!["All true"]);
        pool.shutdown();
    }

    #[test]
    fn dropped_reply_counts_as_cancel_and_cancel_unblocks_a_prompt() {
        let (pool, rx, cwd) = pool();
        let mut slot = ReqSlot::new();
        let _ = pool.submit(request(slot.next(), "ask", &cwd));
        let AppEvent::ConfirmRequest { reply, .. } = recv(&rx) else {
            panic!("expected ConfirmRequest");
        };
        drop(reply);
        let AppEvent::ConfirmRequest { reply, .. } = recv(&rx) else {
            panic!("expected second ConfirmRequest");
        };
        drop(reply);
        let AppEvent::CommandDone { outcome, .. } = recv(&rx) else {
            panic!("expected CommandDone");
        };
        assert_eq!(outcome.stdout, vec!["Cancel false"]);

        let token = pool.submit(request(slot.next(), "ask", &cwd));
        let AppEvent::ConfirmRequest { reply: _held, .. } = recv(&rx) else {
            panic!("expected ConfirmRequest");
        };
        token.cancel();
        let AppEvent::CommandDone { outcome, .. } = recv(&rx) else {
            panic!("expected CommandDone after cancel");
        };
        assert_eq!(outcome.stdout, vec!["Cancel false"]);
        pool.shutdown();
    }

    #[test]
    fn cancel_stops_a_long_running_command() {
        let (pool, rx, cwd) = pool();
        let token = pool.submit(request(ReqSlot::new().next(), "spin", &cwd));
        thread::sleep(Duration::from_millis(30));
        assert!(token.in_use());
        token.cancel();
        let AppEvent::CommandDone { outcome, .. } = recv(&rx) else {
            panic!("expected CommandDone");
        };
        assert_eq!(outcome.status, Status::Err(130));
        assert_eq!(outcome.stderr, vec!["spin: cancelled"]);
        pool.shutdown();
    }
}
