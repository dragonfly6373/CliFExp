use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clifexp_platform::meta::{EntryKind, Perms};
use clifexp_platform::vfs::WriteOpts;

use super::copy::{Conflicts, Overwrite, remove_tree};
use crate::exec::{CmdError, ExecContext, Output};
use crate::journal::{FsOp, NodeKind};

const CHUNK: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlipError {
    Empty,
    Absolute,
    ParentDir,
}

impl SlipError {
    pub fn message(&self, entry: &str) -> String {
        match self {
            Self::Empty => format!("{entry}: empty entry name"),
            Self::Absolute => format!("{entry}: absolute path refused (outside the destination)"),
            Self::ParentDir => format!("{entry}: '..' refused (outside the destination)"),
        }
    }
}

pub fn safe_relative(entry: &str) -> Result<PathBuf, SlipError> {
    let normalized = entry.replace('\\', "/");
    if normalized.starts_with('/') || has_drive(&normalized) {
        return Err(SlipError::Absolute);
    }
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(SlipError::ParentDir),
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err(SlipError::Empty);
    }
    Ok(parts.iter().collect())
}

fn has_drive(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub fn link_stays_inside(entry: &Path, target: &str) -> bool {
    let normalized = target.replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') || has_drive(&normalized) {
        return false;
    }
    let mut depth = entry.parent().map_or(0, |parent| {
        parent
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count()
    });
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            _ => depth += 1,
        }
    }
    true
}

pub struct CancelReader<R> {
    pub inner: R,
    pub cancel: Arc<AtomicBool>,
}

impl<R: Read> Read for CancelReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        self.inner.read(buf)
    }
}

pub fn unix_secs(time: Option<SystemTime>) -> u64 {
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub fn from_unix_secs(secs: i64) -> SystemTime {
    if secs >= 0 {
        UNIX_EPOCH + Duration::from_secs(secs.unsigned_abs())
    } else {
        UNIX_EPOCH - Duration::from_secs(secs.unsigned_abs())
    }
}

pub fn to_dos_time(time: Option<SystemTime>, offset_secs: i64) -> zip::DateTime {
    let secs = i64::try_from(unix_secs(time)).unwrap_or(i64::MAX);
    let local = time::OffsetDateTime::from_unix_timestamp(secs.saturating_add(offset_secs)).ok();
    local
        .and_then(|at| {
            zip::DateTime::from_date_and_time(
                u16::try_from(at.year()).ok()?,
                u8::from(at.month()),
                at.day(),
                at.hour(),
                at.minute(),
                at.second(),
            )
            .ok()
        })
        .unwrap_or_default()
}

pub fn from_dos_time(time: zip::DateTime, offset_secs: i64) -> Option<SystemTime> {
    let month = time::Month::try_from(time.month()).ok()?;
    let date = time::Date::from_calendar_date(i32::from(time.year()), month, time.day()).ok()?;
    let clock = time::Time::from_hms(time.hour(), time.minute(), time.second()).ok()?;
    let local = time::PrimitiveDateTime::new(date, clock)
        .assume_utc()
        .unix_timestamp();
    Some(from_unix_secs(local - offset_secs))
}

pub struct Extractor<'a> {
    pub ctx: &'a ExecContext,
    pub dest: PathBuf,
    pub conflicts: Conflicts,
    pub entries: usize,
    dir_times: Vec<(PathBuf, SystemTime)>,
    created_dest: bool,
}

pub enum Prepared {
    Write(PathBuf),
    Skip,
}

impl<'a> Extractor<'a> {
    pub fn new(ctx: &'a ExecContext, dest: PathBuf, overwrite: Overwrite) -> Self {
        Self {
            ctx,
            dest,
            conflicts: Conflicts::new(overwrite),
            entries: 0,
            dir_times: Vec::new(),
            created_dest: false,
        }
    }

    pub fn ensure_dest(&mut self, out: &mut Output, shown: &str, create: bool) -> Result<(), CmdError> {
        match self.ctx.fs.metadata(&self.dest) {
            Ok(meta) if matches!(meta.kind, EntryKind::Dir) => Ok(()),
            Ok(_) => Err(CmdError::failed(format!("{shown}: not a directory"))),
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                let mut missing = Vec::new();
                let mut current = Some(self.dest.as_path());
                while let Some(dir) = current {
                    if self.ctx.fs.metadata(dir).is_ok() {
                        break;
                    }
                    missing.push(dir.to_path_buf());
                    current = dir.parent();
                }
                for dir in missing.iter().rev() {
                    self.ctx
                        .fs
                        .create_dir(dir)
                        .map_err(|error| CmdError::io(shown, &error))?;
                }
                self.created_dest = !missing.is_empty();
                if let Some(top) = missing.last() {
                    out.op(FsOp::Create {
                        path: top.clone(),
                        kind: NodeKind::Dir,
                    });
                }
                Ok(())
            }
            Err(error) => Err(CmdError::io(shown, &error)),
        }
    }

    fn record(&self, out: &mut Output, path: &Path, kind: NodeKind) {
        if !self.created_dest && path.parent() == Some(self.dest.as_path()) {
            out.op(FsOp::Create {
                path: path.to_path_buf(),
                kind,
            });
        }
    }

    fn parents(&self, out: &mut Output, rel: &Path, entry: &str) -> Result<bool, CmdError> {
        let mut current = self.dest.clone();
        let Some(parent) = rel.parent() else {
            return Ok(true);
        };
        for part in parent.components() {
            current.push(part);
            match self.ctx.fs.symlink_metadata(&current) {
                Ok(meta) if matches!(meta.kind, EntryKind::Dir) => {}
                Ok(meta) if matches!(meta.kind, EntryKind::Link { .. }) => {
                    out.fail(&CmdError::failed(format!(
                        "{entry}: refusing to extract through the symbolic link '{}'",
                        current.display()
                    )));
                    return Ok(false);
                }
                Ok(_) => {
                    out.fail(&CmdError::io(
                        current.display(),
                        &io::Error::from(io::ErrorKind::NotADirectory),
                    ));
                    return Ok(false);
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    if let Err(error) = self.ctx.fs.create_dir(&current) {
                        out.fail(&CmdError::io(current.display(), &error));
                        return Ok(false);
                    }
                    self.record(out, &current, NodeKind::Dir);
                }
                Err(error) => {
                    out.fail(&CmdError::io(current.display(), &error));
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    pub fn prepare(
        &mut self,
        out: &mut Output,
        entry: &str,
        rel: &Path,
        is_dir: bool,
    ) -> Result<Prepared, CmdError> {
        self.ctx.check_cancel()?;
        if !self.parents(out, rel, entry)? {
            return Ok(Prepared::Skip);
        }
        let target = self.dest.join(rel);
        match self.ctx.fs.symlink_metadata(&target) {
            Err(_) => Ok(Prepared::Write(target)),
            Ok(meta) if is_dir && matches!(meta.kind, EntryKind::Dir) => Ok(Prepared::Write(target)),
            Ok(_) => {
                if !self
                    .conflicts
                    .overwrite(self.ctx, &target.display().to_string())?
                {
                    return Ok(Prepared::Skip);
                }
                if let Err(error) = remove_tree(self.ctx, &target) {
                    out.fail(&CmdError::io(target.display(), &error));
                    return Ok(Prepared::Skip);
                }
                Ok(Prepared::Write(target))
            }
        }
    }

    pub fn dir(
        &mut self,
        out: &mut Output,
        entry: &str,
        rel: &Path,
        mtime: Option<SystemTime>,
    ) -> Result<(), CmdError> {
        let Prepared::Write(target) = self.prepare(out, entry, rel, true)? else {
            return Ok(());
        };
        if self.ctx.fs.symlink_metadata(&target).is_err() {
            if let Err(error) = self.ctx.fs.create_dir(&target) {
                out.fail(&CmdError::io(target.display(), &error));
                return Ok(());
            }
            self.record(out, &target, NodeKind::Dir);
        }
        if let Some(mtime) = mtime {
            self.dir_times.push((target, mtime));
        }
        self.entries += 1;
        Ok(())
    }

    pub fn file(
        &mut self,
        out: &mut Output,
        entry: &str,
        rel: &Path,
        data: &mut dyn Read,
        mtime: Option<SystemTime>,
        mode: Option<u32>,
    ) -> Result<(), CmdError> {
        let Prepared::Write(target) = self.prepare(out, entry, rel, false)? else {
            return Ok(());
        };
        let opts = WriteOpts {
            create_new: true,
            ..WriteOpts::default()
        };
        let written = self
            .ctx
            .fs
            .create_write(&target, opts)
            .and_then(|mut writer| self.pump(data, &mut writer).and_then(|()| writer.flush()));
        if let Err(error) = written {
            let _ = self.ctx.fs.remove_file(&target);
            self.ctx.check_cancel()?;
            out.fail(&CmdError::io(entry, &error));
            return Ok(());
        }
        if let Some(mode) = mode.filter(|_| cfg!(unix)) {
            let _ = self.ctx.fs.set_permissions(&target, &Perms::Unix(mode & 0o7777));
        }
        if mtime.is_some() {
            let _ = self.ctx.fs.set_times(&target, mtime, mtime);
        }
        self.record(out, &target, NodeKind::File);
        self.entries += 1;
        Ok(())
    }

    pub fn symlink(
        &mut self,
        out: &mut Output,
        entry: &str,
        rel: &Path,
        link_target: &str,
    ) -> Result<(), CmdError> {
        if !link_stays_inside(rel, link_target) {
            out.fail(&CmdError::failed(format!(
                "{entry}: symbolic link to '{link_target}' refused (outside the destination)"
            )));
            return Ok(());
        }
        let Prepared::Write(target) = self.prepare(out, entry, rel, false)? else {
            return Ok(());
        };
        match self.ctx.fs.symlink(Path::new(link_target), &target) {
            Ok(()) => {
                self.record(out, &target, NodeKind::File);
                self.entries += 1;
            }
            Err(error) => out.fail(&CmdError::io(entry, &error)),
        }
        Ok(())
    }

    fn pump(&self, data: &mut dyn Read, writer: &mut dyn Write) -> io::Result<()> {
        let mut buffer = vec![0; CHUNK];
        loop {
            if self.ctx.is_cancelled() {
                return Err(io::Error::other("cancelled"));
            }
            let read = data.read(&mut buffer)?;
            if read == 0 {
                return Ok(());
            }
            writer.write_all(&buffer[..read])?;
        }
    }

    pub fn finish(&mut self) {
        for (dir, mtime) in self.dir_times.drain(..).rev() {
            let _ = self.ctx.fs.set_times(&dir, Some(mtime), Some(mtime));
        }
    }
}

pub fn stored_name(operand: &str) -> Option<String> {
    let normalized = operand.replace('\\', "/");
    let normalized = if has_drive(&normalized) {
        normalized[2..].to_owned()
    } else {
        normalized
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                let _ = parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return (!normalized.starts_with('/')).then(|| ".".to_owned());
    }
    Some(parts.join("/"))
}
