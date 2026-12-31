use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use clap::{Parser, ValueHint};
use clifexp_platform::meta::EntryKind;
use clifexp_platform::vfs::{VMetadata, WriteOpts};

use super::copy::{Conflicts, Overwrite, TreeCopy, overwrite_mode, part_path, remove_tree, tree_size};
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output, UiEffect};
use crate::journal::{FsOp, NodeKind};

struct Operands {
    sources: Vec<(String, PathBuf)>,
    dest: PathBuf,
    into_dir: bool,
}

fn operands(ctx: &ExecContext, paths: &[String]) -> Result<Operands, CmdError> {
    let (dest_shown, sources) = match paths {
        [] => return Err(CmdError::usage("missing file operand")),
        [only] => {
            return Err(CmdError::usage(format!(
                "missing destination file operand after '{only}'"
            )));
        }
        [sources @ .., dest] => (dest.clone(), sources),
    };
    let dest = ctx.path(&dest_shown);
    let into_dir = ctx
        .fs
        .metadata(&dest)
        .is_ok_and(|meta| matches!(meta.kind, EntryKind::Dir));
    if sources.len() > 1 && !into_dir {
        return Err(CmdError::failed(format!(
            "target '{dest_shown}' is not a directory"
        )));
    }
    Ok(Operands {
        sources: sources
            .iter()
            .map(|shown| (shown.clone(), ctx.path(shown)))
            .collect(),
        dest,
        into_dir,
    })
}

fn target_for(operands: &Operands, source: &Path) -> PathBuf {
    match (operands.into_dir, source.file_name()) {
        (true, Some(name)) => operands.dest.join(name),
        _ => operands.dest.clone(),
    }
}

fn same_file(ctx: &ExecContext, a: &Path, b: &Path) -> bool {
    match (ctx.fs.canonicalize(a), ctx.fs.canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[derive(Debug, Parser)]
pub struct Cp {
    #[arg(
        short = 'r',
        short_alias = 'R',
        long = "recursive",
        help = "Copy directories recursively (links stay links)"
    )]
    recursive: bool,
    #[arg(short = 'n', long = "no-clobber", help = "Never overwrite an existing file")]
    no_clobber: bool,
    #[arg(short = 'f', long = "force", help = "Overwrite without asking")]
    force: bool,
    #[arg(short = 'i', long = "interactive", help = "Ask before overwriting (default)")]
    interactive: bool,
    #[arg(short = 'v', long = "verbose", help = "Print each copied path")]
    verbose: bool,
    #[arg(
        short = 'p',
        long = "preserve",
        help = "Keep modification time and permissions"
    )]
    preserve: bool,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Cp {
    const NAME: &'static str = "cp";
    const SUMMARY: &'static str = "Copy files and directories (SOURCE... DEST)";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let operands = operands(ctx, &self.paths)?;
        let mut conflicts = Conflicts::new(overwrite_mode(self.force, self.no_clobber, self.interactive));
        for (shown, source) in &operands.sources {
            ctx.check_cancel()?;
            let meta = if self.recursive {
                ctx.fs.symlink_metadata(source)
            } else {
                ctx.fs.metadata(source)
            };
            let meta = match meta {
                Ok(meta) => meta,
                Err(error) => {
                    out.fail(&CmdError::io(shown, &error));
                    continue;
                }
            };
            let target = target_for(&operands, source);
            if matches!(meta.kind, EntryKind::Dir) {
                if !self.recursive {
                    out.fail(&CmdError::failed(format!(
                        "-r not specified; omitting directory '{shown}'"
                    )));
                    continue;
                }
                if target.starts_with(source) {
                    out.fail(&CmdError::failed(format!(
                        "cannot copy a directory, '{shown}', into itself, '{}'",
                        target.display()
                    )));
                    continue;
                }
            }
            if same_file(ctx, source, &target) {
                out.fail(&CmdError::failed(format!(
                    "'{shown}' and '{}' are the same file",
                    target.display()
                )));
                continue;
            }
            let mut copy = TreeCopy {
                ctx,
                conflicts: &mut conflicts,
                preserve: self.preserve,
                links_as_links: self.recursive,
                bytes: 0,
                created: false,
            };
            copy.copy(out, source, &target, &meta)?;
            if copy.created {
                if self.verbose {
                    out.line(format!("'{shown}' -> '{}'", target.display()));
                }
                out.op(FsOp::Copy {
                    from: source.clone(),
                    to: target,
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Parser)]
pub struct Mv {
    #[arg(short = 'n', long = "no-clobber", help = "Never overwrite an existing file")]
    no_clobber: bool,
    #[arg(short = 'f', long = "force", help = "Overwrite without asking")]
    force: bool,
    #[arg(short = 'i', long = "interactive", help = "Ask before overwriting (default)")]
    interactive: bool,
    #[arg(short = 'v', long = "verbose", help = "Print each moved path")]
    verbose: bool,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Mv {
    const NAME: &'static str = "mv";
    const SUMMARY: &'static str = "Move or rename files and directories (SOURCE... DEST)";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let operands = operands(ctx, &self.paths)?;
        let mut conflicts = Conflicts::new(overwrite_mode(self.force, self.no_clobber, self.interactive));
        for (shown, source) in &operands.sources {
            ctx.check_cancel()?;
            let meta = match ctx.fs.symlink_metadata(source) {
                Ok(meta) => meta,
                Err(error) => {
                    out.fail(&CmdError::io(shown, &error));
                    continue;
                }
            };
            let target = target_for(&operands, source);
            if move_one(ctx, out, &mut conflicts, shown, source, &target, &meta)? {
                if self.verbose {
                    out.line(format!("renamed '{shown}' -> '{}'", target.display()));
                }
                out.op(FsOp::Move {
                    from: source.clone(),
                    to: target,
                });
            }
        }
        Ok(())
    }
}

fn move_one(
    ctx: &ExecContext,
    out: &mut Output,
    conflicts: &mut Conflicts,
    shown: &str,
    source: &Path,
    target: &Path,
    meta: &VMetadata,
) -> Result<bool, CmdError> {
    if source == target {
        out.fail(&CmdError::failed(format!(
            "'{shown}' and '{}' are the same file",
            target.display()
        )));
        return Ok(false);
    }
    if matches!(meta.kind, EntryKind::Dir) && target.starts_with(source) {
        out.fail(&CmdError::failed(format!(
            "cannot move '{shown}' to a subdirectory of itself, '{}'",
            target.display()
        )));
        return Ok(false);
    }
    if let Ok(existing) = ctx.fs.symlink_metadata(target) {
        if same_file(ctx, source, target) {
            return case_rename(ctx, out, shown, source, target);
        }
        if matches!(existing.kind, EntryKind::Dir) && !matches!(meta.kind, EntryKind::Dir) {
            out.fail(&CmdError::failed(format!(
                "cannot overwrite directory '{}' with non-directory",
                target.display()
            )));
            return Ok(false);
        }
        if !conflicts.overwrite(ctx, &target.display().to_string())? {
            return Ok(false);
        }
    }
    match ctx.fs.rename(source, target) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            cross_device(ctx, out, shown, source, target, meta)
        }
        Err(error) => {
            out.fail(&CmdError::io(shown, &error));
            Ok(false)
        }
    }
}

fn case_rename(
    ctx: &ExecContext,
    out: &mut Output,
    shown: &str,
    source: &Path,
    target: &Path,
) -> Result<bool, CmdError> {
    let temp = source.with_file_name(format!(
        ".{}.clifexp-mv",
        source
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    ));
    if let Err(error) = ctx.fs.rename(source, &temp) {
        out.fail(&CmdError::io(shown, &error));
        return Ok(false);
    }
    if let Err(error) = ctx.fs.rename(&temp, target) {
        let _ = ctx.fs.rename(&temp, source);
        out.fail(&CmdError::io(target.display(), &error));
        return Ok(false);
    }
    Ok(true)
}

fn cross_device(
    ctx: &ExecContext,
    out: &mut Output,
    shown: &str,
    source: &Path,
    target: &Path,
    meta: &VMetadata,
) -> Result<bool, CmdError> {
    let existing = ctx.fs.symlink_metadata(target).ok();
    if let Some(existing) = &existing
        && matches!(meta.kind, EntryKind::Dir)
        && let Err(error) = directory_replaceable(ctx, existing, target)
    {
        out.fail(&CmdError::io(shown, &error));
        return Ok(false);
    }
    let expected = tree_size(ctx, source).map_err(|error| CmdError::io(shown, &error))?;
    let temp = match reserve_temp(ctx, target, meta) {
        Ok(temp) => temp,
        Err(error) => {
            out.fail(&CmdError::io(target.display(), &error));
            return Ok(false);
        }
    };
    let mut scratch = Output::new(out.name());
    let mut conflicts = Conflicts::new(Overwrite::Always);
    let mut copy = TreeCopy {
        ctx,
        conflicts: &mut conflicts,
        preserve: true,
        links_as_links: true,
        bytes: 0,
        created: false,
    };
    let copied = copy.copy(&mut scratch, source, &temp, meta).map(|()| copy.bytes);
    let temp_text = temp.display().to_string();
    let target_text = target.display().to_string();
    for line in scratch.stderr() {
        out.note(line.replace(&temp_text, &target_text));
    }
    let copied = match copied {
        Ok(copied) => copied,
        Err(error) => {
            discard_temp(ctx, out, &temp);
            return Err(error);
        }
    };
    if scratch.failures() > 0 || copied != expected {
        discard_temp(ctx, out, &temp);
        out.fail(&CmdError::failed(format!(
            "{shown}: copy to '{target_text}' could not be verified; source and destination kept"
        )));
        return Ok(false);
    }
    if let Err(error) = ctx.check_cancel() {
        discard_temp(ctx, out, &temp);
        return Err(error);
    }
    if let Err(error) = put_in_place(ctx, &temp, target, existing.as_ref()) {
        discard_temp(ctx, out, &temp);
        out.fail(&CmdError::io(target.display(), &error));
        return Ok(false);
    }
    if let Err(error) = remove_tree(ctx, source) {
        out.fail(&CmdError::io(shown, &error));
    }
    Ok(true)
}

fn directory_replaceable(ctx: &ExecContext, existing: &VMetadata, target: &Path) -> io::Result<()> {
    if !matches!(existing.kind, EntryKind::Dir) {
        return Err(io::Error::from(io::ErrorKind::NotADirectory));
    }
    if ctx.fs.read_dir(target)?.next().is_some() {
        return Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty));
    }
    Ok(())
}

fn reserve_temp(ctx: &ExecContext, target: &Path, meta: &VMetadata) -> io::Result<PathBuf> {
    let parent = target.parent().unwrap_or_else(|| Path::new(""));
    let pid = std::process::id();
    for attempt in 0..10_000u32 {
        let temp = parent.join(format!(".clifexp-tmp-{pid}-{attempt}"));
        if ctx.fs.symlink_metadata(&temp).is_ok() || ctx.fs.symlink_metadata(&part_path(&temp)).is_ok() {
            continue;
        }
        let reserved = if matches!(meta.kind, EntryKind::Dir) {
            ctx.fs.create_dir(&temp)
        } else {
            let opts = WriteOpts {
                create_new: true,
                no_hide: true,
                ..WriteOpts::default()
            };
            ctx.fs.create_write(&temp, opts).map(drop)
        };
        match reserved {
            Ok(()) => return Ok(temp),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

fn put_in_place(
    ctx: &ExecContext,
    temp: &Path,
    target: &Path,
    existing: Option<&VMetadata>,
) -> io::Result<()> {
    let error = match ctx.fs.rename(temp, target) {
        Ok(()) => return Ok(()),
        Err(error) => error,
    };
    let denied = matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::AlreadyExists
    );
    let Some(existing) = existing.filter(|meta| denied && matches!(meta.kind, EntryKind::Dir)) else {
        return Err(error);
    };
    if ctx.fs.remove_dir(target).is_err() {
        return Err(error);
    }
    match ctx.fs.rename(temp, target) {
        Ok(()) => Ok(()),
        Err(second) => {
            if ctx.fs.create_dir(target).is_ok()
                && let Some(perms) = &existing.perms
            {
                let _ = ctx.fs.set_permissions(target, perms);
            }
            Err(second)
        }
    }
}

fn discard_temp(ctx: &ExecContext, out: &mut Output, temp: &Path) {
    if ctx.fs.symlink_metadata(temp).is_err() {
        return;
    }
    if remove_tree(ctx, temp).is_err() {
        out.fail(&CmdError::failed(format!(
            "could not remove the temporary copy '{}'",
            temp.display()
        )));
    }
}

#[derive(Debug, Parser)]
pub struct Mkdir {
    #[arg(
        short = 'p',
        long = "parents",
        help = "Create parent directories; no error if the directory exists"
    )]
    parents: bool,
    #[arg(short = 'v', long = "verbose", help = "Print each created directory")]
    verbose: bool,
    #[arg(required = true, value_name = "DIR", value_hint = ValueHint::DirPath)]
    dirs: Vec<String>,
}

impl BuiltinArgs for Mkdir {
    const NAME: &'static str = "mkdir";
    const SUMMARY: &'static str = "Create directories";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        for shown in &self.dirs {
            ctx.check_cancel()?;
            let path = ctx.path(shown);
            let missing = if self.parents {
                match missing_ancestors(ctx, &path) {
                    Ok(missing) => missing,
                    Err(error) => {
                        out.fail(&CmdError::io(shown, &error));
                        continue;
                    }
                }
            } else {
                vec![path]
            };
            for dir in missing {
                match ctx.fs.create_dir(&dir) {
                    Ok(()) => {
                        if self.verbose {
                            out.line(format!("mkdir: created directory '{}'", dir.display()));
                        }
                        out.op(FsOp::Create {
                            path: dir,
                            kind: NodeKind::Dir,
                        });
                    }
                    Err(error) => {
                        out.fail(&CmdError::io(shown, &error));
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}

fn missing_ancestors(ctx: &ExecContext, path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut missing = Vec::new();
    let mut current = Some(path);
    while let Some(dir) = current {
        match ctx.fs.metadata(dir) {
            Ok(meta) if matches!(meta.kind, EntryKind::Dir) => break,
            Ok(_) => return Err(io::Error::from(io::ErrorKind::NotADirectory)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                missing.push(dir.to_path_buf());
                current = dir.parent().filter(|parent| !parent.as_os_str().is_empty());
            }
            Err(error) => return Err(error),
        }
    }
    missing.reverse();
    Ok(missing)
}

#[derive(Debug, Parser)]
pub struct Touch {
    #[arg(short = 'c', long = "no-create", help = "Do not create missing files")]
    no_create: bool,
    #[arg(required = true, value_name = "FILE", value_hint = ValueHint::FilePath)]
    files: Vec<String>,
}

impl BuiltinArgs for Touch {
    const NAME: &'static str = "touch";
    const SUMMARY: &'static str = "Create empty files or update their modification time";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let mut changed = false;
        for shown in &self.files {
            ctx.check_cancel()?;
            let path = ctx.path(shown);
            if ctx.fs.symlink_metadata(&path).is_ok() {
                let now = SystemTime::now();
                match ctx.fs.set_times(&path, Some(now), Some(now)) {
                    Ok(()) => changed = true,
                    Err(error) => out.fail(&CmdError::io(shown, &error)),
                }
                continue;
            }
            if self.no_create {
                continue;
            }
            let opts = WriteOpts {
                create_new: true,
                ..WriteOpts::default()
            };
            match ctx.fs.create_write(&path, opts) {
                Ok(writer) => {
                    drop(writer);
                    out.op(FsOp::Create {
                        path,
                        kind: NodeKind::File,
                    });
                }
                Err(error) => out.fail(&CmdError::io(shown, &error)),
            }
        }
        if changed {
            out.effect(UiEffect::Reload);
        }
        Ok(())
    }
}
