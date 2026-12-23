use std::path::PathBuf;
use std::time::SystemTime;

use super::error::CmdError;
use crate::journal::{FsOp, Transaction};
use crate::syntax::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Err(i32),
}

impl Status {
    #[must_use]
    pub const fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }

    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Self::Ok => 0,
            Self::Err(code) => code,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiEffect {
    ChangeDir(PathBuf),
    Reload,
    SetShowHidden(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputLink {
    pub line: usize,
    pub path: PathBuf,
    pub line_number: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutcome {
    pub command_line: String,
    pub status: Status,
    pub stdout: Vec<String>,
    pub links: Vec<OutputLink>,
    pub stderr: Vec<String>,
    pub warnings: Vec<String>,
    pub help: bool,
    pub error_span: Option<Span>,
    pub effects: Vec<UiEffect>,
    pub journal: Option<Transaction>,
}

impl CommandOutcome {
    #[must_use]
    pub fn new(command_line: impl Into<String>) -> Self {
        Self {
            command_line: command_line.into(),
            status: Status::Ok,
            stdout: Vec::new(),
            links: Vec::new(),
            stderr: Vec::new(),
            warnings: Vec::new(),
            help: false,
            error_span: None,
            effects: Vec::new(),
            journal: None,
        }
    }

    #[must_use]
    pub fn error(command_line: impl Into<String>, code: i32, lines: Vec<String>, span: Option<Span>) -> Self {
        Self {
            status: Status::Err(code),
            stderr: lines,
            error_span: span,
            ..Self::new(command_line)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    name: String,
    stdout: Vec<String>,
    links: Vec<OutputLink>,
    stderr: Vec<String>,
    warnings: Vec<String>,
    failures: usize,
    ops: Vec<FsOp>,
    effects: Vec<UiEffect>,
    help: bool,
}

impl Output {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn line(&mut self, line: impl Into<String>) {
        self.stdout.push(line.into());
    }

    pub fn link_line(&mut self, line: impl Into<String>, path: PathBuf, line_number: Option<u64>) {
        self.links.push(OutputLink {
            line: self.stdout.len(),
            path,
            line_number,
        });
        self.stdout.push(line.into());
    }

    pub fn text(&mut self, text: &str) {
        self.stdout
            .extend(text.trim_end().lines().map(|line| line.trim_end().to_owned()));
    }

    pub fn fail(&mut self, error: &CmdError) {
        self.failures += 1;
        self.stderr.push(format!("{}: {error}", self.name));
    }

    pub fn note(&mut self, line: impl Into<String>) {
        self.stderr.push(line.into());
    }

    pub fn warn(&mut self, line: impl Into<String>) {
        self.warnings.push(format!("{}: {}", self.name, line.into()));
    }

    pub fn op(&mut self, op: FsOp) {
        self.ops.push(op);
    }

    pub fn effect(&mut self, effect: UiEffect) {
        self.effects.push(effect);
    }

    pub(crate) fn mark_help(&mut self) {
        self.help = true;
    }

    #[must_use]
    pub const fn failures(&self) -> usize {
        self.failures
    }

    #[must_use]
    pub fn stdout(&self) -> &[String] {
        &self.stdout
    }

    #[must_use]
    pub fn links(&self) -> &[OutputLink] {
        &self.links
    }

    #[must_use]
    pub fn stderr(&self) -> &[String] {
        &self.stderr
    }

    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    #[must_use]
    pub fn ops(&self) -> &[FsOp] {
        &self.ops
    }

    #[must_use]
    pub fn effects(&self) -> &[UiEffect] {
        &self.effects
    }

    pub(crate) fn finish(
        self,
        command_line: &str,
        result: Result<(), CmdError>,
        at: SystemTime,
    ) -> CommandOutcome {
        let mut outcome = CommandOutcome::new(command_line);
        outcome.stdout = self.stdout;
        outcome.links = self.links;
        outcome.stderr = self.stderr;
        outcome.warnings = self.warnings;
        outcome.effects = self.effects;
        outcome.help = self.help;
        outcome.status = match result {
            Ok(()) if self.failures == 0 => Status::Ok,
            Ok(()) => Status::Err(1),
            Err(error) => {
                outcome.stderr.push(format!("{}: {error}", self.name));
                if matches!(error, CmdError::Usage(_)) {
                    outcome
                        .stderr
                        .push(format!("Try '{} --help' for more information.", self.name));
                }
                Status::Err(error.exit_code())
            }
        };
        if !self.ops.is_empty() {
            outcome.journal = Some(Transaction::new(command_line, self.ops, at));
        }
        outcome
    }
}
