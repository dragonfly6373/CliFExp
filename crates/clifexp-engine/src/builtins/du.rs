use std::collections::HashSet;
use std::path::PathBuf;

use clap::{Parser, ValueHint};
use clifexp_platform::meta::{EntryKind, format_size};
use clifexp_platform::vfs::{FileId, VMetadata};
use rayon::prelude::*;

use super::find::child_path;
use super::fsutil::read_dir_sorted;
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output};

const DU_NOTES: &str = "Sizes are apparent sizes (file lengths) in KiB, rounded up, or human-readable with -h. Directories \
count the files below them, not their own entries. Hard-linked files are counted once (Unix). Symbolic links are not followed.";

#[derive(Debug, Parser)]
#[command(after_help = DU_NOTES)]
pub struct Du {
    #[arg(
        short = 's',
        long = "summarize",
        conflicts_with = "max_depth",
        help = "Print only a total for each operand"
    )]
    summarize: bool,
    #[arg(
        short = 'h',
        long = "human-readable",
        help = "Print sizes like 1.5K, 23M, 2.1G"
    )]
    human: bool,
    #[arg(short = 'a', long = "all", help = "Print files too, not only directories")]
    all: bool,
    #[arg(
        short = 'd',
        long = "max-depth",
        value_name = "N",
        help = "Print totals only N or fewer levels below the operands"
    )]
    max_depth: Option<usize>,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Du {
    const NAME: &'static str = "du";
    const SUMMARY: &'static str = "Summarize the size of files and directories";

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let operands = if self.paths.is_empty() {
            vec![".".to_owned()]
        } else {
            self.paths.clone()
        };
        let max_depth = if self.summarize { Some(0) } else { self.max_depth };
        let mut totals = Totals {
            max_depth,
            all: self.all,
            seen: HashSet::new(),
            rows: Vec::new(),
        };
        for shown in &operands {
            ctx.check_cancel()?;
            let path = ctx.path(shown);
            let meta = match ctx.fs.symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(error) => {
                    out.fail(&CmdError::io(shown, &error));
                    continue;
                }
            };
            let node = scan(ctx, path, shown.clone(), meta)?;
            let _ = totals.add(out, &node, 0);
        }
        let sizes: Vec<String> = totals
            .rows
            .iter()
            .map(|row| {
                if self.human {
                    format_size(Some(row.bytes))
                } else {
                    row.bytes.div_ceil(1024).to_string()
                }
            })
            .collect();
        let width = sizes.iter().map(String::len).max().unwrap_or(0);
        for (row, size) in totals.rows.into_iter().zip(sizes) {
            out.link_line(format!("{size:>width$}  {}", row.shown), row.path, None);
        }
        Ok(())
    }
}

struct Node {
    path: PathBuf,
    shown: String,
    meta: VMetadata,
    children: Vec<Node>,
    error: Option<CmdError>,
}

fn scan(ctx: &ExecContext, path: PathBuf, shown: String, meta: VMetadata) -> Result<Node, CmdError> {
    ctx.check_cancel()?;
    let mut node = Node {
        path,
        shown,
        meta,
        children: Vec::new(),
        error: None,
    };
    if !matches!(node.meta.kind, EntryKind::Dir) {
        return Ok(node);
    }
    let items = match read_dir_sorted(ctx, &node.path, true) {
        Ok(items) => items,
        Err(error) => {
            node.error = Some(CmdError::io(&node.shown, &error));
            return Ok(node);
        }
    };
    let separator = ctx.platform.separator();
    let parent = node.shown.as_str();
    node.children = items
        .into_par_iter()
        .filter_map(|item| {
            let shown = child_path(parent, &item.name, separator);
            let meta = item.meta?;
            Some(scan(ctx, item.path, shown, meta))
        })
        .collect::<Result<_, _>>()?;
    Ok(node)
}

struct Row {
    bytes: u64,
    shown: String,
    path: PathBuf,
}

struct Totals {
    max_depth: Option<usize>,
    all: bool,
    seen: HashSet<FileId>,
    rows: Vec<Row>,
}

impl Totals {
    fn add(&mut self, out: &mut Output, node: &Node, depth: usize) -> u64 {
        let is_dir = matches!(node.meta.kind, EntryKind::Dir);
        if !is_dir
            && let Some(id) = node.meta.hard_link
            && !self.seen.insert(id)
        {
            return 0;
        }
        let mut bytes = if is_dir { 0 } else { node.meta.size };
        for child in &node.children {
            bytes += self.add(out, child, depth + 1);
        }
        if let Some(error) = &node.error {
            out.fail(error);
        }
        let shown_depth = self.max_depth.is_none_or(|max| depth <= max);
        if shown_depth && (is_dir || self.all || depth == 0) {
            self.rows.push(Row {
                bytes,
                shown: node.shown.clone(),
                path: node.path.clone(),
            });
        }
        bytes
    }
}
