use std::io::{self, Read, Write};
use std::path::Path;

use clap::{Parser, ValueHint};
use clifexp_platform::meta::{EntryKind, Perms};
use clifexp_platform::vfs::{VMetadata, WriteOpts};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::archive::{CancelReader, Extractor, from_dos_time, safe_relative, stored_name, to_dos_time};
use super::copy::{Conflicts, Overwrite, overwrite_mode, part_path};
use super::fsutil::read_dir_sorted;
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output, UiEffect};
use crate::journal::{FsOp, NodeKind};

const ZIP_NOTES: &str = "Files are deflated. Without -r a directory operand adds only the directory entry. Symbolic links are \
stored as links (Info-ZIP -y). Leading '/' and '../' are removed from stored names. An existing ARCHIVE is replaced after \
confirmation.";

const UNZIP_NOTES: &str = "Without -o or -n, each existing file asks before it is overwritten. Entries with absolute names, \
'..', symbolic links pointing outside the destination or paths through symbolic links are refused.";

#[derive(Debug, Parser)]
#[command(after_help = ZIP_NOTES)]
pub struct Zip {
    #[arg(
        short = 'r',
        long = "recurse-paths",
        help = "Add directories with their contents"
    )]
    recursive: bool,
    #[arg(short = 'q', long = "quiet", help = "Do not print each added entry")]
    quiet: bool,
    #[arg(value_name = "ARCHIVE", required = true, value_hint = ValueHint::FilePath)]
    archive: String,
    #[arg(value_name = "PATH", required = true, value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Zip {
    const NAME: &'static str = "zip";
    const SUMMARY: &'static str = "Create a zip archive (ARCHIVE PATH...)";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let archive = ctx.path(&self.archive);
        let existed = ctx.fs.symlink_metadata(&archive).is_ok();
        if existed && !Conflicts::new(Overwrite::Ask).overwrite(ctx, &self.archive)? {
            return Ok(());
        }
        let part = part_path(&archive);
        let opts = WriteOpts {
            no_hide: true,
            ..WriteOpts::default()
        };
        let writer = ctx
            .fs
            .create_write(&part, opts)
            .map_err(|error| CmdError::io(&self.archive, &error))?;
        let mut packer = ZipPacker {
            ctx,
            writer: ZipWriter::new_stream(writer),
            skip: [archive.clone(), part.clone()],
            recursive: self.recursive,
            quiet: self.quiet,
        };
        let result = self.pack_all(&mut packer, out).and_then(|()| {
            packer
                .writer
                .finish()
                .map_err(|error| CmdError::failed(format!("{}: {error}", self.archive)))
                .and_then(|mut writer| {
                    writer
                        .flush()
                        .map_err(|error| CmdError::io(&self.archive, &error))
                })
        });
        if let Err(error) = result {
            let _ = ctx.fs.remove_file(&part);
            ctx.check_cancel()?;
            return Err(error);
        }
        if let Err(error) = ctx.fs.rename(&part, &archive) {
            let _ = ctx.fs.remove_file(&part);
            return Err(CmdError::io(&self.archive, &error));
        }
        if existed {
            out.effect(UiEffect::Reload);
        } else {
            out.op(FsOp::Create {
                path: archive,
                kind: NodeKind::File,
            });
        }
        Ok(())
    }
}

impl Zip {
    fn pack_all(&self, packer: &mut ZipPacker<'_, impl Write>, out: &mut Output) -> Result<(), CmdError> {
        for operand in &self.paths {
            packer.ctx.check_cancel()?;
            let path = packer.ctx.path(operand);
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
            packer.add(out, &path, &name, &meta, true)?;
        }
        Ok(())
    }
}

struct ZipPacker<'a, W: Write> {
    ctx: &'a ExecContext,
    writer: ZipWriter<zip::write::StreamWriter<W>>,
    skip: [std::path::PathBuf; 2],
    recursive: bool,
    quiet: bool,
}

impl<W: Write> ZipPacker<'_, W> {
    fn options(&self, meta: &VMetadata, default_mode: u32) -> SimpleFileOptions {
        let mode = match meta.perms {
            Some(Perms::Unix(mode)) => mode & 0o7777,
            _ => default_mode,
        };
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(to_dos_time(meta.mtime, self.ctx.utc_offset_secs))
            .unix_permissions(mode)
            .large_file(meta.size >= u64::from(u32::MAX))
    }

    fn add(
        &mut self,
        out: &mut Output,
        path: &Path,
        name: &str,
        meta: &VMetadata,
        top: bool,
    ) -> Result<(), CmdError> {
        self.ctx.check_cancel()?;
        if self.skip.iter().any(|skip| skip == path) {
            return Ok(());
        }
        let zip_err = |error: zip::result::ZipError| CmdError::failed(format!("{name}: {error}"));
        match &meta.kind {
            EntryKind::Dir => {
                let options = self.options(meta, 0o755);
                self.writer
                    .add_directory(format!("{name}/"), options)
                    .map_err(zip_err)?;
                self.added(out, &format!("{name}/"));
                if !self.recursive && top {
                    return Ok(());
                }
                let items = match read_dir_sorted(self.ctx, path, true) {
                    Ok(items) => items,
                    Err(error) => {
                        out.fail(&CmdError::io(name, &error));
                        return Ok(());
                    }
                };
                for item in items {
                    let Some(child) = item.meta else { continue };
                    self.add(out, &item.path, &format!("{name}/{}", item.name), &child, false)?;
                }
            }
            EntryKind::Link { .. } => {
                let Some(target) = &meta.link_target else {
                    out.fail(&CmdError::failed(format!("{name}: cannot read the link target")));
                    return Ok(());
                };
                let options = self.options(meta, 0o777);
                self.writer
                    .add_symlink(name, target.to_string_lossy().replace('\\', "/"), options)
                    .map_err(zip_err)?;
                self.added(out, name);
            }
            EntryKind::File => {
                let reader = match self.ctx.fs.open_read(path) {
                    Ok(reader) => reader,
                    Err(error) => {
                        out.fail(&CmdError::io(name, &error));
                        return Ok(());
                    }
                };
                let options = self.options(meta, 0o644);
                self.writer.start_file(name, options).map_err(zip_err)?;
                let mut reader = CancelReader {
                    inner: reader,
                    cancel: self.ctx.cancel.clone(),
                };
                io::copy(&mut reader, &mut self.writer).map_err(|error| CmdError::io(name, &error))?;
                self.added(out, name);
            }
            _ => out.fail(&CmdError::failed(format!("{name}: not a regular file, skipped"))),
        }
        Ok(())
    }

    fn added(&self, out: &mut Output, name: &str) {
        if !self.quiet {
            out.line(format!("  adding: {name}"));
        }
    }
}

#[derive(Debug, Parser)]
#[command(after_help = UNZIP_NOTES)]
pub struct Unzip {
    #[arg(short = 'l', help = "List the archive")]
    list: bool,
    #[arg(
        short = 'o',
        conflicts_with = "never",
        help = "Overwrite existing files without asking"
    )]
    overwrite: bool,
    #[arg(short = 'n', help = "Never overwrite existing files")]
    never: bool,
    #[arg(short = 'd', value_name = "DIR", value_hint = ValueHint::DirPath, help = "Extract into DIR (created if missing)")]
    dir: Option<String>,
    #[arg(value_name = "ARCHIVE", required = true, value_hint = ValueHint::FilePath)]
    archive: String,
}

impl BuiltinArgs for Unzip {
    const NAME: &'static str = "unzip";
    const SUMMARY: &'static str = "List (-l) or extract a zip archive";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let path = ctx.path(&self.archive);
        let reader = ctx
            .fs
            .open_read(&path)
            .map_err(|error| CmdError::io(&self.archive, &error))?;
        let mut archive = ZipArchive::new(io::BufReader::new(reader))
            .map_err(|error| CmdError::failed(format!("{}: {error}", self.archive)))?;
        if self.list {
            return self.list(ctx, out, &mut archive);
        }
        self.extract(ctx, out, &mut archive)
    }
}

impl Unzip {
    fn list<R: Read + io::Seek>(
        &self,
        ctx: &ExecContext,
        out: &mut Output,
        archive: &mut ZipArchive<R>,
    ) -> Result<(), CmdError> {
        out.line("  Length      Date    Time    Name");
        out.line("---------  ---------- -----   ----");
        let mut total = 0u64;
        for index in 0..archive.len() {
            ctx.check_cancel()?;
            let file = archive
                .by_index(index)
                .map_err(|error| CmdError::failed(format!("{}: {error}", self.archive)))?;
            let when = file.last_modified().map_or_else(
                || "                ".to_owned(),
                |at| {
                    format!(
                        "{:04}-{:02}-{:02} {:02}:{:02}",
                        at.year(),
                        at.month(),
                        at.day(),
                        at.hour(),
                        at.minute()
                    )
                },
            );
            let name = String::from_utf8_lossy(file.name_raw()).into_owned();
            total += file.size();
            out.line(format!("{:>9}  {when}   {name}", file.size()));
        }
        out.line("---------                     -------");
        let count = archive.len();
        let noun = if count == 1 { "file" } else { "files" };
        out.line(format!("{total:>9}                     {count} {noun}"));
        Ok(())
    }

    fn extract<R: Read + io::Seek>(
        &self,
        ctx: &ExecContext,
        out: &mut Output,
        archive: &mut ZipArchive<R>,
    ) -> Result<(), CmdError> {
        let shown = self.dir.clone().unwrap_or_else(|| ".".to_owned());
        let dest = self
            .dir
            .as_deref()
            .map_or_else(|| ctx.cwd.path.clone(), |dir| ctx.path(dir));
        let mut extractor = Extractor::new(ctx, dest, overwrite_mode(self.overwrite, self.never, false));
        extractor.ensure_dest(out, &shown, true)?;
        for index in 0..archive.len() {
            ctx.check_cancel()?;
            let mut file = archive
                .by_index(index)
                .map_err(|error| CmdError::failed(format!("{}: {error}", self.archive)))?;
            let name = String::from_utf8_lossy(file.name_raw()).into_owned();
            let rel = match safe_relative(&name) {
                Ok(rel) => rel,
                Err(error) => {
                    out.fail(&CmdError::failed(error.message(&name)));
                    continue;
                }
            };
            let mtime = file
                .last_modified()
                .and_then(|at| from_dos_time(at, ctx.utc_offset_secs));
            if file.is_dir() {
                extractor.dir(out, &name, &rel, mtime)?;
            } else if file.is_symlink() {
                let mut target = String::new();
                if let Err(error) = file.read_to_string(&mut target) {
                    out.fail(&CmdError::io(&name, &error));
                    continue;
                }
                extractor.symlink(out, &name, &rel, &target)?;
            } else {
                let mode = file.unix_mode();
                extractor.file(out, &name, &rel, &mut file, mtime, mode)?;
            }
        }
        extractor.finish();
        out.line(format!("extracted {} entries to {shown}", extractor.entries));
        out.effect(UiEffect::Reload);
        Ok(())
    }
}
