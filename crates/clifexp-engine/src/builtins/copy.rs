use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use clifexp_platform::meta::EntryKind;
use clifexp_platform::vfs::{VMetadata, WriteOpts};

use crate::exec::{Choice, CmdError, ExecContext, Output, PromptRequest};

pub const CHUNK: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overwrite {
    Ask,
    Always,
    Never,
}

pub struct Conflicts {
    mode: Overwrite,
    all: bool,
}

impl Conflicts {
    pub const fn new(mode: Overwrite) -> Self {
        Self { mode, all: false }
    }

    pub fn overwrite(&mut self, ctx: &ExecContext, shown: &str) -> Result<bool, CmdError> {
        match self.mode {
            Overwrite::Never => Ok(false),
            Overwrite::Always => Ok(true),
            Overwrite::Ask if self.all => Ok(true),
            Overwrite::Ask => match ctx.ask(&PromptRequest::with_all(format!("overwrite '{shown}'?"))) {
                Choice::Yes => Ok(true),
                Choice::No => Ok(false),
                Choice::All => {
                    self.all = true;
                    Ok(true)
                }
                Choice::Cancel => Err(CmdError::Cancelled),
            },
        }
    }
}

pub fn overwrite_mode(force: bool, no_clobber: bool, interactive: bool) -> Overwrite {
    if no_clobber {
        Overwrite::Never
    } else if force && !interactive {
        Overwrite::Always
    } else {
        Overwrite::Ask
    }
}

pub enum CopyFail {
    Cancelled,
    Read(io::Error),
    Write(io::Error),
}

pub fn part_path(to: &Path) -> PathBuf {
    let name = to
        .file_name()
        .map_or_else(|| "file".into(), |name| name.to_string_lossy().into_owned());
    to.with_file_name(format!(".{name}.clifexp-part"))
}

pub fn copy_file(
    ctx: &ExecContext,
    from: &Path,
    to: &Path,
    progress: &mut dyn FnMut(u64),
) -> Result<u64, CopyFail> {
    let mut reader = ctx.fs.open_read(from).map_err(CopyFail::Read)?;
    let part = part_path(to);
    let opts = WriteOpts {
        create_new: false,
        truncate: true,
        append: false,
        no_hide: true,
    };
    let mut writer = ctx.fs.create_write(&part, opts).map_err(CopyFail::Write)?;
    let result = pump(ctx, &mut *reader, &mut *writer, progress);
    drop(writer);
    let total = match result {
        Ok(total) => total,
        Err(fail) => {
            let _ = ctx.fs.remove_file(&part);
            return Err(fail);
        }
    };
    if let Err(error) = ctx.fs.rename(&part, to) {
        let _ = ctx.fs.remove_file(&part);
        return Err(CopyFail::Write(error));
    }
    Ok(total)
}

fn pump(
    ctx: &ExecContext,
    reader: &mut dyn io::Read,
    writer: &mut dyn io::Write,
    progress: &mut dyn FnMut(u64),
) -> Result<u64, CopyFail> {
    let mut buf = vec![0u8; CHUNK];
    let mut total = 0u64;
    loop {
        if ctx.is_cancelled() {
            return Err(CopyFail::Cancelled);
        }
        let read = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(CopyFail::Read(error)),
        };
        writer.write_all(&buf[..read]).map_err(CopyFail::Write)?;
        total += u64::try_from(read).unwrap_or(0);
        progress(total);
    }
    writer.flush().map_err(CopyFail::Write)?;
    if ctx.is_cancelled() {
        return Err(CopyFail::Cancelled);
    }
    Ok(total)
}

pub struct TreeCopy<'a> {
    pub ctx: &'a ExecContext,
    pub conflicts: &'a mut Conflicts,
    pub preserve: bool,
    pub links_as_links: bool,
    pub bytes: u64,
    pub created: bool,
}

impl TreeCopy<'_> {
    pub fn copy(
        &mut self,
        out: &mut Output,
        from: &Path,
        to: &Path,
        meta: &VMetadata,
    ) -> Result<(), CmdError> {
        self.ctx.check_cancel()?;
        match meta.kind {
            EntryKind::Dir => self.copy_dir(out, from, to, meta),
            EntryKind::Link { .. } if self.links_as_links => self.copy_link(out, from, to, meta),
            _ => self.copy_one_file(out, from, to, meta),
        }
    }

    fn copy_dir(
        &mut self,
        out: &mut Output,
        from: &Path,
        to: &Path,
        meta: &VMetadata,
    ) -> Result<(), CmdError> {
        match self.ctx.fs.symlink_metadata(to) {
            Ok(existing) if matches!(existing.kind, EntryKind::Dir) => {}
            Ok(_) => {
                out.fail(&CmdError::failed(format!(
                    "cannot overwrite non-directory '{}' with directory '{}'",
                    to.display(),
                    from.display()
                )));
                return Ok(());
            }
            Err(_) => {
                if let Err(error) = self.ctx.fs.create_dir(to) {
                    out.fail(&CmdError::io(to.display(), &error));
                    return Ok(());
                }
                self.created = true;
            }
        }
        let entries = match self.ctx.fs.read_dir(from) {
            Ok(entries) => entries,
            Err(error) => {
                out.fail(&CmdError::io(from.display(), &error));
                return Ok(());
            }
        };
        let mut children = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => children.push(entry),
                Err(error) => out.fail(&CmdError::io(from.display(), &error)),
            }
        }
        children.sort_by(|a, b| a.name.cmp(&b.name));
        for child in children {
            let child_meta = match self.ctx.fs.symlink_metadata(&child.path) {
                Ok(child_meta) => child_meta,
                Err(error) => {
                    out.fail(&CmdError::io(child.path.display(), &error));
                    continue;
                }
            };
            let child_meta = if self.links_as_links || !matches!(child_meta.kind, EntryKind::Link { .. }) {
                child_meta
            } else {
                match self.ctx.fs.metadata(&child.path) {
                    Ok(followed) => followed,
                    Err(error) => {
                        out.fail(&CmdError::io(child.path.display(), &error));
                        continue;
                    }
                }
            };
            self.copy(out, &child.path, &to.join(&child.name), &child_meta)?;
        }
        if self.preserve {
            self.preserve_attrs(to, meta);
        }
        Ok(())
    }

    fn copy_link(
        &mut self,
        out: &mut Output,
        from: &Path,
        to: &Path,
        meta: &VMetadata,
    ) -> Result<(), CmdError> {
        let Some(target) = meta.link_target.as_ref() else {
            out.fail(&CmdError::failed(format!(
                "cannot read link '{}'",
                from.display()
            )));
            return Ok(());
        };
        if self.ctx.fs.symlink_metadata(to).is_ok() {
            if !self.conflicts.overwrite(self.ctx, &to.display().to_string())? {
                return Ok(());
            }
            if let Err(error) = self.ctx.fs.remove_file(to) {
                out.fail(&CmdError::io(to.display(), &error));
                return Ok(());
            }
        }
        match self.ctx.fs.symlink(target, to) {
            Ok(()) => self.created = true,
            Err(error) => out.fail(&CmdError::io(to.display(), &error)),
        }
        Ok(())
    }

    fn copy_one_file(
        &mut self,
        out: &mut Output,
        from: &Path,
        to: &Path,
        meta: &VMetadata,
    ) -> Result<(), CmdError> {
        if let Ok(existing) = self.ctx.fs.symlink_metadata(to) {
            if matches!(existing.kind, EntryKind::Dir) {
                out.fail(&CmdError::failed(format!(
                    "cannot overwrite directory '{}' with non-directory",
                    to.display()
                )));
                return Ok(());
            }
            if !self.conflicts.overwrite(self.ctx, &to.display().to_string())? {
                return Ok(());
            }
        }
        match copy_file(self.ctx, from, to, &mut |_| {}) {
            Ok(bytes) => {
                self.bytes += bytes;
                self.created = true;
                if self.preserve {
                    self.preserve_attrs(to, meta);
                }
                Ok(())
            }
            Err(CopyFail::Cancelled) => Err(CmdError::Cancelled),
            Err(CopyFail::Read(error)) => {
                out.fail(&CmdError::io(from.display(), &error));
                Ok(())
            }
            Err(CopyFail::Write(error)) => {
                out.fail(&CmdError::io(to.display(), &error));
                Ok(())
            }
        }
    }

    fn preserve_attrs(&self, to: &Path, meta: &VMetadata) {
        if let Some(mtime) = meta.mtime {
            let _ = self.ctx.fs.set_times(to, Some(SystemTime::now()), Some(mtime));
        }
        if let Some(perms) = &meta.perms {
            let _ = self.ctx.fs.set_permissions(to, perms);
        }
    }
}

pub fn remove_tree(ctx: &ExecContext, path: &Path) -> io::Result<()> {
    let meta = ctx.fs.symlink_metadata(path)?;
    if matches!(meta.kind, EntryKind::Dir) {
        let children: Vec<_> = ctx.fs.read_dir(path)?.collect::<io::Result<_>>()?;
        for child in children {
            remove_tree(ctx, &child.path)?;
        }
        ctx.fs.remove_dir(path)
    } else {
        ctx.fs.remove_file(path)
    }
}

pub fn tree_size(ctx: &ExecContext, path: &Path) -> io::Result<u64> {
    let meta = ctx.fs.symlink_metadata(path)?;
    match meta.kind {
        EntryKind::Dir => {
            let mut total = 0;
            for child in ctx.fs.read_dir(path)? {
                total += tree_size(ctx, &child?.path)?;
            }
            Ok(total)
        }
        EntryKind::Link { .. } => Ok(0),
        _ => Ok(meta.size),
    }
}
