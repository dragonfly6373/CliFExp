use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use clap::Parser;
use clifexp_platform::meta::{EntryKind, format_size};
use clifexp_platform::vfs::WriteOpts;

use super::copy::part_path;
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output, UiEffect};
use crate::journal::{FsOp, NodeKind};

const MAX_BLOCK: u64 = 1 << 30;

const DD_NOTES: &str = "Operands: if=FILE of=FILE (both required, regular files only), bs=BYTES (default 512), count=N blocks, \
skip=N input blocks, seek=N output blocks, status=none|progress. BYTES and N accept the suffixes c (1), w (2), b (512), \
k/K/KiB (1024), M/MiB, G/GiB, kB/MB/GB (powers of 1000). The output keeps its first seek blocks and is truncated after the \
copied data (GNU dd without conv=notrunc); it is written to a temporary file and renamed into place.";

#[derive(Debug, Parser)]
#[command(after_help = DD_NOTES)]
pub struct Dd {
    #[arg(value_name = "OPERAND", allow_hyphen_values = true)]
    operands: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Report {
    Summary,
    Silent,
}

#[derive(Debug)]
struct Plan {
    input: String,
    output: String,
    block: u64,
    count: Option<u64>,
    skip: u64,
    seek: u64,
    report: Report,
}

impl Plan {
    fn parse(operands: &[String]) -> Result<Self, CmdError> {
        let mut input = None;
        let mut output = None;
        let mut plan = Self {
            input: String::new(),
            output: String::new(),
            block: 512,
            count: None,
            skip: 0,
            seek: 0,
            report: Report::Summary,
        };
        for operand in operands {
            let Some((key, value)) = operand.split_once('=') else {
                return Err(CmdError::usage(format!("unrecognized operand '{operand}'")));
            };
            match key {
                "if" => input = Some(value.to_owned()),
                "of" => output = Some(value.to_owned()),
                "bs" => plan.block = number(value)?,
                "count" => plan.count = Some(number(value)?),
                "skip" => plan.skip = number(value)?,
                "seek" => plan.seek = number(value)?,
                "status" => {
                    plan.report = match value {
                        "none" => Report::Silent,
                        "progress" | "noxfer" => Report::Summary,
                        _ => return Err(CmdError::usage(format!("invalid status level: '{value}'"))),
                    }
                }
                _ => return Err(CmdError::usage(format!("unrecognized operand '{operand}'"))),
            }
        }
        if plan.block == 0 {
            return Err(CmdError::usage("invalid number: 'bs=0'"));
        }
        if plan.block > MAX_BLOCK {
            return Err(CmdError::usage("bs is too large (at most 1G)"));
        }
        plan.input = input
            .ok_or_else(|| CmdError::usage("missing operand 'if=FILE' (standard input is not supported)"))?;
        plan.output = output
            .ok_or_else(|| CmdError::usage("missing operand 'of=FILE' (standard output is not supported)"))?;
        Ok(plan)
    }
}

fn number(text: &str) -> Result<u64, CmdError> {
    let invalid = || CmdError::usage(format!("invalid number: '{text}'"));
    let split = text.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(text.len());
    let (digits, suffix) = text.split_at(split);
    let base: u64 = digits.parse().map_err(|_| invalid())?;
    let multiplier: u64 = match suffix {
        "" | "c" => 1,
        "w" => 2,
        "b" => 512,
        "k" | "K" | "KiB" => 1 << 10,
        "M" | "MiB" => 1 << 20,
        "G" | "GiB" => 1 << 30,
        "kB" | "KB" => 1000,
        "MB" => 1_000_000,
        "GB" => 1_000_000_000,
        _ => return Err(invalid()),
    };
    base.checked_mul(multiplier).ok_or_else(invalid)
}

fn device_path(text: &str) -> bool {
    text.starts_with(r"\\.\") || text.starts_with("//./")
}

impl BuiltinArgs for Dd {
    const NAME: &'static str = "dd";
    const SUMMARY: &'static str =
        "Copy a regular file block by block (if= of= bs= count= skip= seek= status=)";
    const MUTATES: bool = true;

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        let plan = Plan::parse(&self.operands)?;
        for shown in [&plan.input, &plan.output] {
            if device_path(shown) {
                return Err(CmdError::failed(format!("{shown}: not a regular file")));
            }
        }
        let input = ctx.path(&plan.input);
        let output = ctx.path(&plan.output);
        let input_meta = ctx
            .fs
            .metadata(&input)
            .map_err(|error| CmdError::io(&plan.input, &error))?;
        if !matches!(input_meta.kind, EntryKind::File) {
            return Err(CmdError::failed(format!("{}: not a regular file", plan.input)));
        }
        let existing = match ctx.fs.metadata(&output) {
            Ok(meta) if matches!(meta.kind, EntryKind::File) => Some(meta),
            Ok(_) => return Err(CmdError::failed(format!("{}: not a regular file", plan.output))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(CmdError::io(&plan.output, &error)),
        };
        let part = part_path(&output);
        let result = copy(ctx, &plan, &input, &output, &part, existing.is_some());
        let stats = match result {
            Ok(stats) => stats,
            Err(error) => {
                let _ = ctx.fs.remove_file(&part);
                return Err(error);
            }
        };
        if let Some(perms) = existing.as_ref().and_then(|meta| meta.perms.as_ref()) {
            let _ = ctx.fs.set_permissions(&part, perms);
        }
        if let Err(error) = ctx.fs.rename(&part, &output) {
            let _ = ctx.fs.remove_file(&part);
            return Err(CmdError::io(&plan.output, &error));
        }
        if existing.is_some() {
            out.effect(UiEffect::Reload);
        } else {
            out.op(FsOp::Create {
                path: output,
                kind: NodeKind::File,
            });
        }
        if plan.report == Report::Summary {
            out.line(format!(
                "{} bytes ({}) copied, {}+{} records in, {}+{} records out",
                stats.bytes,
                format_size(Some(stats.bytes)),
                stats.full,
                stats.partial,
                stats.full,
                stats.partial,
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Stats {
    bytes: u64,
    full: u64,
    partial: u64,
}

fn copy(
    ctx: &ExecContext,
    plan: &Plan,
    input: &Path,
    output: &Path,
    part: &Path,
    existed: bool,
) -> Result<Stats, CmdError> {
    let in_err = |error: &io::Error| CmdError::io(&plan.input, error);
    let out_err = |error: &io::Error| CmdError::io(&plan.output, error);
    let opts = WriteOpts {
        no_hide: true,
        ..WriteOpts::default()
    };
    let mut writer = ctx.fs.create_write(part, opts).map_err(|error| out_err(&error))?;
    let keep = plan
        .seek
        .checked_mul(plan.block)
        .ok_or_else(|| CmdError::usage("seek is too large"))?;
    let mut kept = 0;
    if keep > 0 && existed {
        let reader = ctx.fs.open_read(output).map_err(|error| out_err(&error))?;
        kept = io::copy(&mut reader.take(keep), &mut writer).map_err(|error| out_err(&error))?;
    }
    let mut zeros = io::repeat(0).take(keep - kept);
    io::copy(&mut zeros, &mut writer).map_err(|error| out_err(&error))?;

    let mut reader = ctx.fs.open_read(input).map_err(|error| in_err(&error))?;
    let offset = plan
        .skip
        .checked_mul(plan.block)
        .ok_or_else(|| CmdError::usage("skip is too large"))?;
    reader
        .seek(SeekFrom::Start(offset))
        .map_err(|error| in_err(&error))?;
    let size = usize::try_from(plan.block).map_err(|_| CmdError::usage("bs is too large"))?;
    let mut buffer = vec![0; size];
    let mut stats = Stats::default();
    while plan.count.is_none_or(|count| stats.full + stats.partial < count) {
        ctx.check_cancel()?;
        let read = fill(&mut reader, &mut buffer).map_err(|error| in_err(&error))?;
        if read == 0 {
            break;
        }
        writer
            .write_all(&buffer[..read])
            .map_err(|error| out_err(&error))?;
        stats.bytes += u64::try_from(read).unwrap_or(u64::MAX);
        if read == size {
            stats.full += 1;
        } else {
            stats.partial += 1;
            break;
        }
    }
    writer.flush().map_err(|error| out_err(&error))?;
    drop(writer);
    ctx.check_cancel()?;
    Ok(stats)
}

fn fill(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}
