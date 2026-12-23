use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use clap::{Parser, ValueHint};
use clifexp_platform::config::{DeleteMode, TrashFallback};
use clifexp_platform::meta::EntryKind;
use clifexp_platform::path::Platform;
use clifexp_platform::vfs::VfsCaps;

use super::{BuiltinArgs, Invocation};
use crate::exec::{Choice, CmdError, ExecContext, Output, PromptRequest, UiEffect};
use crate::journal::{FsOp, TrashItemId};

const RM_NOTES: &str = "By default rm moves files to the OS trash (config general.delete_mode). When the trash is \
unavailable, general.trash_fallback decides: prompt (default), permanent or error.\n\
-f bypasses the trash and deletes permanently, without asking. This cannot be undone.\n\
--permanent deletes permanently and asks before deleting a directory. --trash always uses the trash, even with -f.\n\
rm refuses the root directory, a drive root, the home directory and the current directory or its ancestors, even with -f.";

#[derive(Debug, Parser)]
#[command(after_help = RM_NOTES)]
pub struct Rm {
    #[arg(
        short = 'r',
        short_alias = 'R',
        long = "recursive",
        help = "Remove directories and their contents"
    )]
    recursive: bool,
    #[arg(
        short = 'f',
        long = "force",
        help = "Delete permanently at once: no trash, no prompt, ignore missing files (not undoable)"
    )]
    force: bool,
    #[arg(short = 'v', long = "verbose", help = "Print each removed path")]
    verbose: bool,
    #[arg(
        long = "permanent",
        conflicts_with = "trash",
        help = "Delete permanently instead of using the trash; asks before deleting a directory"
    )]
    permanent: bool,
    #[arg(
        long = "trash",
        help = "Use the trash, even with -f or delete_mode = \"permanent\""
    )]
    trash: bool,
    #[arg(
        long = "no-preserve-root",
        help = "Do not refuse the root, the home directory or the current directory and its ancestors"
    )]
    no_preserve_root: bool,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Trash,
    Permanent { confirm_dirs: bool },
}

impl Rm {
    fn mode(&self, delete_mode: DeleteMode) -> Mode {
        if self.trash {
            Mode::Trash
        } else if self.force {
            Mode::Permanent { confirm_dirs: false }
        } else if self.permanent || delete_mode == DeleteMode::Permanent {
            Mode::Permanent { confirm_dirs: true }
        } else {
            Mode::Trash
        }
    }
}

impl BuiltinArgs for Rm {
    const NAME: &'static str = "rm";
    const SUMMARY: &'static str =
        "Remove files and directories (to the trash by default; -f deletes permanently)";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        if self.paths.is_empty() {
            return if self.force {
                Ok(())
            } else {
                Err(CmdError::usage("missing operand"))
            };
        }
        let mut remover = Remover {
            ctx,
            mode: self.mode(ctx.config.delete_mode),
            several: self.paths.len() > 1,
            verbose: self.verbose,
            all_permanent: false,
            all_fallback: false,
            touched: false,
        };
        let result = self.remove_operands(&mut remover, out);
        if remover.touched {
            out.effect(UiEffect::Reload);
        }
        result
    }
}

impl Rm {
    fn remove_operands(&self, remover: &mut Remover<'_>, out: &mut Output) -> Result<(), CmdError> {
        let ctx = remover.ctx;
        for shown in &self.paths {
            ctx.check_cancel()?;
            let path = ctx.path(shown);
            let meta = match ctx.fs.symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(error) if self.force && error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => {
                    out.fail(&CmdError::io(shown, &error));
                    continue;
                }
            };
            if !self.no_preserve_root
                && let Some(protected) = protected(ctx, &path)
            {
                out.fail(&CmdError::failed(format!(
                    "refusing to remove '{shown}': {protected} (use --no-preserve-root to override)"
                )));
                continue;
            }
            let is_dir = matches!(meta.kind, EntryKind::Dir);
            if is_dir && !self.recursive {
                out.fail(&CmdError::io(
                    shown,
                    &io::Error::from(io::ErrorKind::IsADirectory),
                ));
                continue;
            }
            remover.remove(out, shown, path, is_dir)?;
        }
        Ok(())
    }
}

struct Remover<'a> {
    ctx: &'a ExecContext,
    mode: Mode,
    several: bool,
    verbose: bool,
    all_permanent: bool,
    all_fallback: bool,
    touched: bool,
}

enum Answer {
    Go,
    Skip,
}

impl Remover<'_> {
    fn remove(&mut self, out: &mut Output, shown: &str, path: PathBuf, is_dir: bool) -> Result<(), CmdError> {
        match self.mode {
            Mode::Permanent { confirm_dirs } => {
                if confirm_dirs && is_dir && !self.all_permanent {
                    let prompt = format!("Permanently delete '{shown}' and everything in it?");
                    if matches!(self.ask(prompt, Prompted::Permanent)?, Answer::Skip) {
                        return Ok(());
                    }
                }
                self.delete(out, shown, path, is_dir)?;
            }
            Mode::Trash => self.trash(out, shown, path, is_dir)?,
        }
        Ok(())
    }

    fn trash(&mut self, out: &mut Output, shown: &str, path: PathBuf, is_dir: bool) -> Result<(), CmdError> {
        if self.ctx.fs.capabilities().contains(VfsCaps::TRASH)
            && let Ok(item) = self.ctx.trash.trash(&path)
        {
            self.touched = true;
            if self.verbose {
                out.line(format!("trashed '{shown}'"));
            }
            out.op(FsOp::Trash {
                original: path,
                trash_id: TrashItemId(item.id),
            });
            return Ok(());
        }
        match self.ctx.config.trash_fallback {
            TrashFallback::Error => {
                out.fail(&CmdError::failed(format!("{shown}: trash unavailable")));
            }
            TrashFallback::Permanent => {
                if self.delete(out, shown, path, is_dir)? {
                    out.warn(format!("trash unavailable; permanently deleted '{shown}'"));
                }
            }
            TrashFallback::Prompt => {
                if !self.all_fallback {
                    let prompt = format!("Trash unavailable on this filesystem. Permanently delete {shown}?");
                    if matches!(self.ask(prompt, Prompted::Fallback)?, Answer::Skip) {
                        return Ok(());
                    }
                }
                self.delete(out, shown, path, is_dir)?;
            }
        }
        Ok(())
    }

    fn ask(&mut self, prompt: String, kind: Prompted) -> Result<Answer, CmdError> {
        let request = PromptRequest {
            prompt,
            allow_all: self.several,
        };
        match self.ctx.ask(&request) {
            Choice::Yes => Ok(Answer::Go),
            Choice::All => {
                match kind {
                    Prompted::Permanent => self.all_permanent = true,
                    Prompted::Fallback => self.all_fallback = true,
                }
                Ok(Answer::Go)
            }
            Choice::No => Ok(Answer::Skip),
            Choice::Cancel => Err(CmdError::Cancelled),
        }
    }

    fn delete(
        &mut self,
        out: &mut Output,
        shown: &str,
        path: PathBuf,
        is_dir: bool,
    ) -> Result<bool, CmdError> {
        if !self.delete_tree(out, &path, is_dir)? {
            return Ok(false);
        }
        if self.verbose {
            out.line(if is_dir {
                format!("removed directory '{shown}'")
            } else {
                format!("removed '{shown}'")
            });
        }
        out.op(FsOp::DeletePermanent { path });
        Ok(true)
    }

    fn delete_tree(&mut self, out: &mut Output, path: &Path, is_dir: bool) -> Result<bool, CmdError> {
        self.ctx.check_cancel()?;
        let fs = &self.ctx.fs;
        if is_dir {
            let children: Vec<_> = match fs.read_dir(path) {
                Ok(entries) => entries.collect(),
                Err(error) => {
                    out.fail(&CmdError::io(path.display(), &error));
                    return Ok(false);
                }
            };
            let mut complete = true;
            for child in children {
                let child = match child {
                    Ok(child) => child.path,
                    Err(error) => {
                        out.fail(&CmdError::io(path.display(), &error));
                        complete = false;
                        continue;
                    }
                };
                let child_is_dir = match fs.symlink_metadata(&child) {
                    Ok(meta) => matches!(meta.kind, EntryKind::Dir),
                    Err(error) => {
                        out.fail(&CmdError::io(child.display(), &error));
                        complete = false;
                        continue;
                    }
                };
                complete &= self.delete_tree(out, &child, child_is_dir)?;
            }
            if !complete {
                return Ok(false);
            }
        }
        let result = if is_dir {
            fs.remove_dir(path)
        } else {
            fs.remove_file(path)
        };
        match result {
            Ok(()) => {
                self.touched = true;
                Ok(true)
            }
            Err(error) => {
                out.fail(&CmdError::io(path.display(), &error));
                Ok(false)
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Prompted {
    Permanent,
    Fallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protected {
    Root,
    Home,
    Cwd,
    CwdAncestor,
}

impl fmt::Display for Protected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Root => "it is a root directory",
            Self::Home => "it is the home directory",
            Self::Cwd => "it is the current directory",
            Self::CwdAncestor => "it contains the current directory",
        })
    }
}

fn protected(ctx: &ExecContext, path: &Path) -> Option<Protected> {
    protection(path, &ctx.home, &ctx.cwd.path, ctx.platform).or_else(|| {
        let real = real_path(ctx, path)?;
        let home = ctx
            .fs
            .canonicalize(&ctx.home)
            .unwrap_or_else(|_| ctx.home.clone());
        let cwd = ctx
            .fs
            .canonicalize(&ctx.cwd.path)
            .unwrap_or_else(|_| ctx.cwd.path.clone());
        protection(&real, &home, &cwd, ctx.platform)
    })
}

fn real_path(ctx: &ExecContext, path: &Path) -> Option<PathBuf> {
    let is_link = ctx
        .fs
        .symlink_metadata(path)
        .is_ok_and(|meta| matches!(meta.kind, EntryKind::Link { .. }));
    if is_link {
        let parent = ctx.fs.canonicalize(path.parent()?).ok()?;
        Some(parent.join(path.file_name()?))
    } else {
        ctx.fs.canonicalize(path).ok()
    }
}

#[must_use]
pub fn protection(path: &Path, home: &Path, cwd: &Path, platform: Platform) -> Option<Protected> {
    let target = Key::new(path, platform);
    if target.is_root() {
        return Some(Protected::Root);
    }
    if target == Key::new(home, platform) {
        return Some(Protected::Home);
    }
    let cwd = Key::new(cwd, platform);
    if target == cwd {
        Some(Protected::Cwd)
    } else if cwd.is_inside(&target) {
        Some(Protected::CwdAncestor)
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Key {
    unc: bool,
    parts: Vec<String>,
    windows: bool,
}

impl Key {
    fn new(path: &Path, platform: Platform) -> Self {
        let text = path.to_string_lossy();
        if platform.is_windows() {
            let text = text.replace('/', "\\").to_lowercase();
            let text = text
                .strip_prefix(r"\\?\unc\")
                .map(|rest| format!(r"\\{rest}"))
                .or_else(|| text.strip_prefix(r"\\?\").map(ToOwned::to_owned))
                .unwrap_or(text);
            Self {
                unc: text.starts_with(r"\\"),
                parts: split(&text, '\\'),
                windows: true,
            }
        } else {
            let text = if platform == Platform::MacOs {
                text.to_lowercase()
            } else {
                text.into_owned()
            };
            Self {
                unc: false,
                parts: split(&text, '/'),
                windows: false,
            }
        }
    }

    fn is_root(&self) -> bool {
        match (self.windows, self.unc) {
            (true, true) => self.parts.len() <= 2,
            (true, false) => self.parts.len() <= 1,
            (false, _) => self.parts.is_empty(),
        }
    }

    fn is_inside(&self, ancestor: &Self) -> bool {
        self.unc == ancestor.unc
            && self.parts.len() > ancestor.parts.len()
            && self.parts.starts_with(&ancestor.parts)
    }
}

fn split(text: &str, separator: char) -> Vec<String> {
    text.split(separator)
        .filter(|part| !part.is_empty() && *part != ".")
        .map(ToOwned::to_owned)
        .collect()
}
