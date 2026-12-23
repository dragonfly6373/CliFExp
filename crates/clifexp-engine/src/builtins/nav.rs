use std::path::Path;

use clap::{Parser, ValueHint};
use clifexp_platform::meta::{EntryKind, format_mtime_with_offset, format_perms, format_size};
use clifexp_platform::vfs::VMetadata;

use super::fsutil::{DirItem, is_dir, join_display, read_dir_sorted};
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output, UiEffect};

const LS_MAX_DEPTH: usize = 3;
const LS_TIME_FORMAT: &str = "%Y-%m-%d %H:%M";

#[derive(Debug, Parser)]
pub struct Cd {
    #[arg(value_name = "DIR", value_hint = ValueHint::DirPath)]
    dir: Option<String>,
}

impl BuiltinArgs for Cd {
    const NAME: &'static str = "cd";
    const SUMMARY: &'static str = "Change the Explorer directory (no DIR: home, -: previous directory)";

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let (shown, target) = match self.dir.as_deref() {
            None => (ctx.home.display().to_string(), ctx.home.clone()),
            Some("-") => {
                let previous = ctx
                    .oldpwd
                    .clone()
                    .ok_or_else(|| CmdError::failed("OLDPWD not set"))?;
                out.line(previous.display().to_string());
                (previous.display().to_string(), previous)
            }
            Some(dir) => (dir.to_owned(), ctx.path(dir)),
        };
        enter_dir(ctx, &shown, &target)?;
        out.effect(UiEffect::ChangeDir(target));
        Ok(())
    }
}

fn enter_dir(ctx: &ExecContext, shown: &str, target: &Path) -> Result<(), CmdError> {
    let meta = ctx
        .fs
        .metadata(target)
        .map_err(|error| CmdError::io(shown, &error))?;
    if !is_dir(meta.kind) {
        return Err(CmdError::Io {
            path: shown.to_owned(),
            reason: "not a directory".to_owned(),
        });
    }
    drop(
        ctx.fs
            .read_dir(target)
            .map_err(|error| CmdError::io(shown, &error))?,
    );
    Ok(())
}

#[derive(Debug, Parser)]
pub struct Pwd;

impl BuiltinArgs for Pwd {
    const NAME: &'static str = "pwd";
    const SUMMARY: &'static str = "Print the current directory";

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        out.line(ctx.cwd.path.display().to_string());
        Ok(())
    }
}

#[derive(Debug, Parser)]
pub struct Ls {
    #[arg(short = 'l', help = "Long listing: permissions, size, modified time")]
    long: bool,
    #[arg(short = 'a', long = "all", help = "Include entries starting with .")]
    all: bool,
    #[arg(short = 'h', long = "human-readable", help = "Sizes like 4.2K with -l")]
    human: bool,
    #[arg(short = '1', help = "Print the names, one per line, to Output")]
    one: bool,
    #[arg(
        short = 'R',
        long = "recursive",
        help = "List subdirectories (at most 3 levels)"
    )]
    recursive: bool,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl Ls {
    fn view(&self, ctx: &ExecContext, out: &mut Output) -> Result<bool, CmdError> {
        let target = match self.paths.as_slice() {
            [] => None,
            [shown] => {
                let target = ctx.path(shown);
                match ctx.fs.metadata(&target) {
                    Ok(meta) if is_dir(meta.kind) => {}
                    Ok(_) => return Ok(false),
                    Err(error) => return Err(CmdError::io(shown, &error)),
                }
                enter_dir(ctx, shown, &target)?;
                Some(target)
            }
            _ => return Ok(false),
        };
        if self.all {
            out.effect(UiEffect::SetShowHidden(!ctx.show_hidden));
        }
        match target {
            Some(target) if target != ctx.cwd.path => out.effect(UiEffect::ChangeDir(target)),
            _ if !self.all => out.effect(UiEffect::Reload),
            _ => {}
        }
        Ok(true)
    }
}

struct Block {
    header: Option<String>,
    rows: Vec<Row>,
}

struct Row {
    name: String,
    meta: Option<VMetadata>,
}

impl BuiltinArgs for Ls {
    const NAME: &'static str = "ls";
    const SUMMARY: &'static str = "Show a directory in the Explorer like cd (-a toggles hidden files); -l, -R, -1 or file operands list to Output";

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        if !self.long && !self.recursive && !self.one && self.view(ctx, out)? {
            return Ok(());
        }
        let operands = if self.paths.is_empty() {
            vec![".".to_owned()]
        } else {
            self.paths.clone()
        };
        let mut files = Vec::new();
        let mut dirs = Vec::new();
        for operand in &operands {
            let path = ctx.path(operand);
            match ctx.fs.metadata(&path) {
                Ok(meta) if is_dir(meta.kind) => dirs.push((operand.clone(), path)),
                Ok(_) => files.push(Row {
                    name: operand.clone(),
                    meta: ctx.fs.symlink_metadata(&path).ok(),
                }),
                Err(error) => out.fail(&CmdError::io(operand, &error)),
            }
        }
        let headers = operands.len() > 1 || self.recursive;
        let mut blocks = Vec::new();
        if !files.is_empty() {
            blocks.push(Block {
                header: None,
                rows: files,
            });
        }
        for (operand, path) in dirs {
            self.collect(ctx, out, &operand, &path, 0, headers, &mut blocks)?;
        }
        for (index, block) in blocks.iter().enumerate() {
            if index > 0 {
                out.line("");
            }
            if let Some(header) = &block.header {
                out.line(format!("{header}:"));
            }
            self.print_rows(ctx, out, &block.rows);
        }
        Ok(())
    }
}

impl Ls {
    #[allow(clippy::too_many_arguments)]
    fn collect(
        &self,
        ctx: &ExecContext,
        out: &mut Output,
        shown: &str,
        path: &Path,
        depth: usize,
        headers: bool,
        blocks: &mut Vec<Block>,
    ) -> Result<(), CmdError> {
        ctx.check_cancel()?;
        let items = match read_dir_sorted(ctx, path, self.all) {
            Ok(items) => items,
            Err(error) => {
                out.fail(&CmdError::io(shown, &error));
                return Ok(());
            }
        };
        let subdirs: Vec<(String, std::path::PathBuf)> = if self.recursive && depth < LS_MAX_DEPTH {
            items
                .iter()
                .filter(|item| item.meta.as_ref().is_some_and(|meta| is_dir(meta.kind)))
                .map(|item| {
                    (
                        join_display(shown, &item.name, ctx.platform.separator()),
                        item.path.clone(),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        blocks.push(Block {
            header: headers.then(|| shown.to_owned()),
            rows: items
                .into_iter()
                .map(|DirItem { name, meta, .. }| Row { name, meta })
                .collect(),
        });
        for (sub_shown, sub_path) in subdirs {
            self.collect(ctx, out, &sub_shown, &sub_path, depth + 1, headers, blocks)?;
        }
        Ok(())
    }

    fn print_rows(&self, ctx: &ExecContext, out: &mut Output, rows: &[Row]) {
        if !self.long {
            for row in rows {
                out.line(row.name.clone());
            }
            return;
        }
        let cells: Vec<(String, String, String, String)> = rows
            .iter()
            .map(|row| {
                let meta = row.meta.as_ref();
                let kind = meta.map_or(EntryKind::Unknown, |meta| meta.kind);
                let perms = format_perms(kind, meta.and_then(|meta| meta.perms.as_ref()));
                let size = meta.map_or_else(
                    || "?".to_owned(),
                    |meta| {
                        if self.human {
                            format_size(Some(meta.size))
                        } else {
                            meta.size.to_string()
                        }
                    },
                );
                let mtime = format_mtime_with_offset(
                    meta.and_then(|meta| meta.mtime),
                    ctx.utc_offset_secs,
                    LS_TIME_FORMAT,
                );
                let name = match meta.and_then(|meta| meta.link_target.as_ref()) {
                    Some(target) => format!("{} -> {}", row.name, target.display()),
                    None => row.name.clone(),
                };
                (perms, size, mtime, name)
            })
            .collect();
        let perms_width = cells.iter().map(|cell| cell.0.chars().count()).max().unwrap_or(0);
        let size_width = cells.iter().map(|cell| cell.1.chars().count()).max().unwrap_or(0);
        for (perms, size, mtime, name) in cells {
            out.line(format!(
                "{perms:<perms_width$} {size:>size_width$} {mtime} {name}"
            ));
        }
    }
}
