use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clifexp_platform::config::{Config, DeleteMode, TrashFallback};
use clifexp_platform::path::Platform;
use clifexp_platform::trash::{NoTrash, TrashBackend};
use clifexp_platform::vfs::{VPath, VirtualFs};

use super::error::CmdError;
use super::prompt::{Choice, NoPrompter, PromptRequest, Prompter};
use crate::expand::{Vars, normalize_operand};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecConfig {
    pub delete_mode: DeleteMode,
    pub trash_fallback: TrashFallback,
}

impl Default for ExecConfig {
    fn default() -> Self {
        Self::from(&Config::default())
    }
}

impl From<&Config> for ExecConfig {
    fn from(config: &Config) -> Self {
        Self {
            delete_mode: config.general.delete_mode,
            trash_fallback: config.general.trash_fallback,
        }
    }
}

#[derive(Clone)]
pub struct ExecContext {
    pub fs: Arc<dyn VirtualFs>,
    pub cwd: VPath,
    pub home: PathBuf,
    pub platform: Platform,
    pub vars: Vars,
    pub selection: Vec<PathBuf>,
    pub show_hidden: bool,
    pub config: ExecConfig,
    pub cancel: Arc<AtomicBool>,
    pub prompter: Arc<dyn Prompter>,
    pub trash: Arc<dyn TrashBackend>,
    pub oldpwd: Option<PathBuf>,
    pub utc_offset_secs: i64,
}

impl ExecContext {
    #[must_use]
    pub fn new(fs: Arc<dyn VirtualFs>, cwd: VPath, home: impl Into<PathBuf>) -> Self {
        Self {
            fs,
            cwd,
            home: home.into(),
            platform: Platform::current(),
            vars: Vars::default(),
            selection: Vec::new(),
            show_hidden: false,
            config: ExecConfig::default(),
            cancel: Arc::new(AtomicBool::new(false)),
            prompter: Arc::new(NoPrompter),
            trash: Arc::new(NoTrash),
            oldpwd: None,
            utc_offset_secs: 0,
        }
    }

    #[must_use]
    pub fn path(&self, operand: &str) -> PathBuf {
        normalize_operand(operand, &self.cwd.path, self.platform)
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn ask(&self, request: &PromptRequest) -> Choice {
        if self.is_cancelled() {
            return Choice::Cancel;
        }
        self.prompter.ask(request)
    }

    pub fn confirm(&self, prompt: impl Into<String>) -> bool {
        self.ask(&PromptRequest::yes_no(prompt)) == Choice::Yes
    }

    pub fn check_cancel(&self) -> Result<(), CmdError> {
        if self.is_cancelled() {
            Err(CmdError::Cancelled)
        } else {
            Ok(())
        }
    }
}

impl fmt::Debug for ExecContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExecContext")
            .field("fs", &self.fs.id())
            .field("cwd", &self.cwd)
            .field("home", &self.home)
            .field("platform", &self.platform)
            .field("selection", &self.selection)
            .field("show_hidden", &self.show_hidden)
            .field("config", &self.config)
            .field("cancelled", &self.is_cancelled())
            .finish_non_exhaustive()
    }
}
