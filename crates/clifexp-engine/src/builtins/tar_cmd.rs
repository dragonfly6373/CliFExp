use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use clap::{ArgGroup, Parser, ValueHint};
use clifexp_platform::meta::{EntryKind, Perms, format_mtime_with_offset};
use clifexp_platform::vfs::{VMetadata, WriteOpts};
use flate2::Compression;
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;

use super::archive::{CancelReader, Extractor, from_unix_secs, safe_relative, stored_name, unix_secs};
use super::copy::{Conflicts, Overwrite, part_path};
use super::fsutil::read_dir_sorted;
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output, UiEffect};
use crate::expand::normalize_operand;
use crate::journal::{FsOp, NodeKind};

const TAR_NOTES: &str = "Exactly one of -c, -x, -t. gzip is used with -z or an archive named .tar.gz/.tgz, and is detected \
automatically when reading. Leading '/' and '../' are removed from stored names. Extraction refuses absolute names, '..', \
symbolic links pointing outside the destination and paths through symbolic links; existing files are overwritten only after \
confirmation.";

#[derive(Debug, Parser)]
#[command(after_help = TAR_NOTES, group(ArgGroup::new("mode").required(true).args(["create", "extract", "list"])))]
pub struct Tar {
    #[arg(short = 'c', long = "create", help = "Create an archive from PATHs")]
    create: bool,
    #[arg(short = 'x', long = "extract", help = "Extract the archive")]
    extract: bool,
    #[arg(short = 't', long = "list", help = "List the archive")]
    list: bool,
    #[arg(short = 'z', long = "gzip", help = "Compress with gzip")]
    gzip: bool,
    #[arg(
        short = 'f',
        long = "file",
        value_name = "ARCHIVE",
        required = true,
        value_hint = ValueHint::FilePath,
        help = "The archive file"
    )]
    file: String,
    #[arg(
        short = 'C',
        long = "directory",
        value_name = "DIR",
        value_hint = ValueHint::DirPath,
        help = "Work in DIR (source base for -c, destination for -x)"
    )]
    directory: Option<String>,
    #[arg(short = 'v', long = "verbose", help = "Print each entry")]
    verbose: bool,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Tar {
    const NAME: &'static str = "tar";
    const SUMMARY: &'static str = "Create (-c), extract (-x) or list (-t) tar and tar.gz archives";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let archive = ctx.path(&self.file);
        let base = self
            .directory
            .as_deref()
            .map_or_else(|| ctx.cwd.path.clone(), |dir| ctx.path(dir));
        if self.create {
            self.create(ctx, out, &archive, &base)
        } else {
            if !self.paths.is_empty() {
                return Err(CmdError::usage(format!("extra operand '{}'", self.paths[0])));
            }
            let reader = open_archive(ctx, &archive).map_err(|error| CmdError::io(&self.file, &error))?;
            let reader = CancelReader {
                inner: reader,
                cancel: ctx.cancel.clone(),
            };
            let result = if self.list {
                self.list(ctx, out, reader)
            } else {
                self.extract(ctx, out, reader, base)
            };
            ctx.check_cancel()?;
            result
        }
    }
}

fn open_archive(ctx: &ExecContext, archive: &Path) -> io::Result<Box<dyn Read + Send>> {
    let mut reader = ctx.fs.open_read(archive)?;
    let mut magic = [0; 2];
    let read = reader.read(&mut magic)?;
    reader.seek(SeekFrom::Start(0))?;
    if read == 2 && magic == [0x1f, 0x8b] {
        Ok(Box::new(MultiGzDecoder::new(BufReader::new(reader))))
    } else {
        Ok(Box::new(BufReader::new(reader)))
    }
}

fn wants_gzip(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".tar.gz") || lower.ends_with(".tgz")
}

fn archive_error(shown: &str, error: &io::Error) -> CmdError {
    CmdError::failed(format!("{shown}: {error}"))
}

impl Tar {
    fn create(
        &self,
        ctx: &ExecContext,
        out: &mut Output,
        archive: &Path,
        base: &Path,
    ) -> Result<(), CmdError> {
        if self.paths.is_empty() {
            return Err(CmdError::usage("cowardly refusing to create an empty archive"));
        }
        let existed = ctx.fs.symlink_metadata(archive).is_ok();
        if existed && !Conflicts::new(Overwrite::Ask).overwrite(ctx, &self.file)? {
            return Ok(());
        }
        let part = part_path(archive);
        let opts = WriteOpts {
            no_hide: true,
            ..WriteOpts::default()
        };
        let writer = ctx
            .fs
            .create_write(&part, opts)
            .map_err(|error| CmdError::io(&self.file, &error))?;
        let writer: Box<dyn Write + Send> = if self.gzip || wants_gzip(&self.file) {
            Box::new(GzEncoder::new(writer, Compression::default()))
        } else {
            writer
        };
        let mut packer = Packer {
            ctx,
            builder: tar::Builder::new(writer),
            skip: [archive.to_path_buf(), part.clone()],
            verbose: self.verbose,
        };
        let result = self.pack_all(&mut packer, out, base);
        let finished = result.and_then(|()| {
            packer
                .builder
                .into_inner()
                .and_then(|mut writer| writer.flush())
                .map_err(|error| CmdError::io(&self.file, &error))
        });
        if let Err(error) = finished {
            let _ = ctx.fs.remove_file(&part);
            ctx.check_cancel()?;
            return Err(error);
        }
        if let Err(error) = ctx.fs.rename(&part, archive) {
            let _ = ctx.fs.remove_file(&part);
            return Err(CmdError::io(&self.file, &error));
        }
        if existed {
            out.effect(UiEffect::Reload);
        } else {
            out.op(FsOp::Create {
                path: archive.to_path_buf(),
                kind: NodeKind::File,
            });
        }
        Ok(())
    }

    fn pack_all(&self, packer: &mut Packer<'_>, out: &mut Output, base: &Path) -> Result<(), CmdError> {
        for operand in &self.paths {
            packer.ctx.check_cancel()?;
            let path = normalize_operand(operand, base, packer.ctx.platform);
            let Some(name) = stored_name(operand) else {
                out.fail(&CmdError::failed(format!("{operand}: nothing to store")));
                continue;
            };
            let meta = match packer.ctx.fs.symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(error) => {
                    out.fail(&CmdError::io(operand, &error));
                    continue;
                }
            };
            packer.add(out, &path, &name, &meta)?;
        }
        Ok(())
    }

    fn list(&self, ctx: &ExecContext, out: &mut Output, reader: impl Read) -> Result<(), CmdError> {
        let mut archive = tar::Archive::new(reader);
        let entries = archive
            .entries()
            .map_err(|error| archive_error(&self.file, &error))?;
        for entry in entries {
            let entry = entry.map_err(|error| archive_error(&self.file, &error))?;
            let header = entry.header();
            let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
            if !self.verbose {
                out.line(name);
                continue;
            }
            let kind = match header.entry_type() {
                tar::EntryType::Directory => EntryKind::Dir,
                tar::EntryType::Symlink => EntryKind::Link {
                    target_is_dir: false,
                    broken: false,
                },
                _ => EntryKind::File,
            };
            let perms = header.mode().ok().map(Perms::Unix);
            let mtime = header
                .mtime()
                .ok()
                .map(|secs| from_unix_secs(i64::try_from(secs).unwrap_or(i64::MAX)));
            let size = header.size().unwrap_or(0);
            let when = format_mtime_with_offset(mtime, ctx.utc_offset_secs, "%Y-%m-%d %H:%M");
            let perms = clifexp_platform::meta::format_perms(kind, perms.as_ref());
            let link = entry.link_name_bytes().map_or_else(String::new, |target| {
                format!(" -> {}", String::from_utf8_lossy(&target))
            });
            out.line(format!("{perms} {size:>10} {when} {name}{link}"));
        }
        Ok(())
    }

    fn extract(
        &self,
        ctx: &ExecContext,
        out: &mut Output,
        reader: impl Read,
        dest: PathBuf,
    ) -> Result<(), CmdError> {
        let shown = self.directory.clone().unwrap_or_else(|| ".".to_owned());
        let mut extractor = Extractor::new(ctx, dest, Overwrite::Ask);
        extractor.ensure_dest(out, &shown, false)?;
        let mut archive = tar::Archive::new(reader);
        let entries = archive
            .entries()
            .map_err(|error| archive_error(&self.file, &error))?;
        for entry in entries {
            ctx.check_cancel()?;
            let mut entry = entry.map_err(|error| archive_error(&self.file, &error))?;
            let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
            let rel = match safe_relative(&name) {
                Ok(rel) => rel,
                Err(error) => {
                    out.fail(&CmdError::failed(error.message(&name)));
                    continue;
                }
            };
            let header = entry.header();
            let mtime = header
                .mtime()
                .ok()
                .map(|secs| from_unix_secs(i64::try_from(secs).unwrap_or(i64::MAX)));
            let mode = header.mode().ok();
            match header.entry_type() {
                tar::EntryType::Directory => extractor.dir(out, &name, &rel, mtime)?,
                tar::EntryType::Regular | tar::EntryType::Continuous | tar::EntryType::GNUSparse => {
                    extractor.file(out, &name, &rel, &mut entry, mtime, mode)?;
                }
                tar::EntryType::Symlink => {
                    let target = entry.link_name_bytes().map_or_else(String::new, |target| {
                        String::from_utf8_lossy(&target).into_owned()
                    });
                    extractor.symlink(out, &name, &rel, &target)?;
                }
                tar::EntryType::Link => {
                    out.fail(&CmdError::failed(format!("{name}: hard links are not extracted")));
                    continue;
                }
                _ => {
                    out.fail(&CmdError::failed(format!("{name}: unsupported entry type")));
                    continue;
                }
            }
            if self.verbose {
                out.line(name);
            }
        }
        extractor.finish();
        if !self.verbose {
            out.line(format!("extracted {} entries", extractor.entries));
        }
        out.effect(UiEffect::Reload);
        Ok(())
    }
}

struct Packer<'a> {
    ctx: &'a ExecContext,
    builder: tar::Builder<Box<dyn Write + Send>>,
    skip: [PathBuf; 2],
    verbose: bool,
}

impl Packer<'_> {
    fn header(meta: &VMetadata, entry_type: tar::EntryType, default_mode: u32) -> tar::Header {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(entry_type);
        header.set_mtime(unix_secs(meta.mtime));
        let mode = match meta.perms {
            Some(Perms::Unix(mode)) => mode & 0o7777,
            _ => default_mode,
        };
        header.set_mode(mode);
        header.set_size(0);
        header
    }

    fn add(&mut self, out: &mut Output, path: &Path, name: &str, meta: &VMetadata) -> Result<(), CmdError> {
        self.ctx.check_cancel()?;
        if self.skip.iter().any(|skip| skip == path) {
            return Ok(());
        }
        let io_err = |error: &io::Error| CmdError::io(name, error);
        match &meta.kind {
            EntryKind::Dir => {
                let mut header = Self::header(meta, tar::EntryType::Directory, 0o755);
                self.builder
                    .append_data(&mut header, format!("{name}/"), io::empty())
                    .map_err(|error| io_err(&error))?;
                self.verbose_line(out, &format!("{name}/"));
                let items = match read_dir_sorted(self.ctx, path, true) {
                    Ok(items) => items,
                    Err(error) => {
                        out.fail(&io_err(&error));
                        return Ok(());
                    }
                };
                for item in items {
                    let Some(child_meta) = item.meta else { continue };
                    self.add(out, &item.path, &format!("{name}/{}", item.name), &child_meta)?;
                }
            }
            EntryKind::Link { .. } => {
                let Some(target) = meta.link_target.clone() else {
                    out.fail(&CmdError::failed(format!("{name}: cannot read the link target")));
                    return Ok(());
                };
                let mut header = Self::header(meta, tar::EntryType::Symlink, 0o777);
                self.builder
                    .append_link(&mut header, name, &target)
                    .map_err(|error| io_err(&error))?;
                self.verbose_line(out, name);
            }
            EntryKind::File => {
                let reader = match self.ctx.fs.open_read(path) {
                    Ok(reader) => reader,
                    Err(error) => {
                        out.fail(&io_err(&error));
                        return Ok(());
                    }
                };
                let mut header = Self::header(meta, tar::EntryType::Regular, 0o644);
                header.set_size(meta.size);
                let reader = CancelReader {
                    inner: reader,
                    cancel: self.ctx.cancel.clone(),
                };
                self.builder
                    .append_data(&mut header, name, reader)
                    .map_err(|error| io_err(&error))?;
                self.verbose_line(out, name);
            }
            _ => out.fail(&CmdError::failed(format!("{name}: not a regular file, skipped"))),
        }
        Ok(())
    }

    fn verbose_line(&self, out: &mut Output, name: &str) {
        if self.verbose {
            out.line(name.to_owned());
        }
    }
}
