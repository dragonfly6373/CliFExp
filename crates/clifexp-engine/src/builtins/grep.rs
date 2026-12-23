use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::{Parser, ValueHint};
use clifexp_platform::meta::EntryKind;
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use grep_matcher::LineTerminator;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};

use super::find::{MAX_RESULT_LINES, child_path};
use super::fsutil::read_dir_sorted;
use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output};

const GREP_NOTES: &str = "PATTERN is a Rust regular expression (-E, the default) or a literal string (-F). Binary files (a NUL \
byte in the data) are skipped. -r does not follow symbolic links below the operands. Exit status 1 and 'no match' when no line \
is selected.";

#[derive(Debug, Parser)]
#[command(after_help = GREP_NOTES)]
pub struct Grep {
    #[arg(
        short = 'r',
        short_alias = 'R',
        long = "recursive",
        help = "Search directories recursively (the current directory without PATH)"
    )]
    recursive: bool,
    #[arg(short = 'i', long = "ignore-case", help = "Ignore case")]
    ignore_case: bool,
    #[arg(
        short = 'n',
        long = "line-number",
        help = "Prefix each line with its line number"
    )]
    line_number: bool,
    #[arg(
        short = 'l',
        long = "files-with-matches",
        conflicts_with = "count",
        help = "Print only the names of files with selected lines"
    )]
    files_with_matches: bool,
    #[arg(
        short = 'c',
        long = "count",
        help = "Print only a count of selected lines per file"
    )]
    count: bool,
    #[arg(short = 'v', long = "invert-match", help = "Select non-matching lines")]
    invert: bool,
    #[arg(short = 'w', long = "word-regexp", help = "Match only whole words")]
    word: bool,
    #[arg(
        short = 'F',
        long = "fixed-strings",
        conflicts_with = "extended",
        help = "PATTERN is a literal string"
    )]
    fixed: bool,
    #[arg(
        short = 'E',
        long = "extended-regexp",
        help = "PATTERN is a regular expression (default)"
    )]
    extended: bool,
    #[arg(
        long = "include",
        value_name = "GLOB",
        help = "Search only files whose base name matches GLOB"
    )]
    include: Vec<String>,
    #[arg(
        long = "exclude",
        value_name = "GLOB",
        help = "Skip files whose base name matches GLOB"
    )]
    exclude: Vec<String>,
    #[arg(
        short = 'm',
        long = "max-count",
        value_name = "N",
        help = "Stop after N selected lines per file"
    )]
    max_count: Option<u64>,
    #[arg(value_name = "PATTERN", required = true, allow_hyphen_values = true)]
    pattern: String,
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Grep {
    const NAME: &'static str = "grep";
    const SUMMARY: &'static str = "Print lines that match a pattern";

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        if self.paths.is_empty() && !self.recursive {
            return Err(CmdError::usage(
                "missing file operand (standard input is not supported)",
            ));
        }
        let matcher = RegexMatcherBuilder::new()
            .case_insensitive(self.ignore_case)
            .word(self.word)
            .fixed_strings(self.fixed)
            .crlf(true)
            .build(&self.pattern)
            .map_err(|error| {
                CmdError::usage(format!("invalid pattern: {}", first_line(&error.to_string())))
            })?;
        let searcher = SearcherBuilder::new()
            .line_number(true)
            .invert_match(self.invert)
            .line_terminator(LineTerminator::crlf())
            .binary_detection(BinaryDetection::quit(0))
            .max_matches(self.max_count)
            .build();
        let mode = if self.files_with_matches {
            Mode::Files
        } else if self.count {
            Mode::Count
        } else {
            Mode::Lines
        };
        let mut grepper = Grepper {
            ctx,
            matcher,
            searcher,
            mode,
            numbers: self.line_number,
            show_names: self.recursive || self.paths.len() > 1,
            recursive: self.recursive,
            include: glob_set(&self.include, ctx)?,
            exclude: glob_set(&self.exclude, ctx)?,
            separator: ctx.platform.separator(),
            selected: 0,
            emitted: 0,
            truncated: false,
        };
        if self.paths.is_empty() {
            grepper.operand(out, ".", "")?;
        }
        for shown in &self.paths {
            grepper.operand(out, shown, shown)?;
            if grepper.truncated {
                break;
            }
        }
        if grepper.truncated {
            out.warn(format!("output truncated after {MAX_RESULT_LINES} lines"));
        } else if grepper.selected == 0 && out.failures() == 0 {
            return Err(CmdError::failed("no match"));
        }
        Ok(())
    }
}

fn first_line(text: &str) -> &str {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(text)
        .trim()
}

fn glob_set(patterns: &[String], ctx: &ExecContext) -> Result<Option<GlobSet>, CmdError> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = GlobBuilder::new(pattern)
            .case_insensitive(ctx.platform.is_windows())
            .backslash_escape(!ctx.platform.is_windows())
            .build()
            .map_err(|error| CmdError::usage(format!("invalid pattern '{pattern}': {}", error.kind())))?;
        builder.add(glob);
    }
    builder
        .build()
        .map(Some)
        .map_err(|error| CmdError::usage(error.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Lines,
    Count,
    Files,
}

struct Grepper<'a> {
    ctx: &'a ExecContext,
    matcher: RegexMatcher,
    searcher: Searcher,
    mode: Mode,
    numbers: bool,
    show_names: bool,
    recursive: bool,
    include: Option<GlobSet>,
    exclude: Option<GlobSet>,
    separator: char,
    selected: u64,
    emitted: usize,
    truncated: bool,
}

impl Grepper<'_> {
    fn operand(&mut self, out: &mut Output, shown: &str, display: &str) -> Result<(), CmdError> {
        self.ctx.check_cancel()?;
        let path = self.ctx.path(shown);
        let meta = match self.ctx.fs.metadata(&path) {
            Ok(meta) => meta,
            Err(error) => {
                out.fail(&CmdError::io(shown, &error));
                return Ok(());
            }
        };
        match meta.kind {
            EntryKind::Dir if self.recursive => self.walk(out, &path, display),
            EntryKind::Dir => {
                out.fail(&CmdError::io(
                    shown,
                    &io::Error::from(io::ErrorKind::IsADirectory),
                ));
                Ok(())
            }
            EntryKind::File => {
                let name = path
                    .file_name()
                    .map_or_else(|| shown.to_owned(), |name| name.to_string_lossy().into_owned());
                if self.wanted(&name) {
                    self.search(out, &path, display)?;
                }
                Ok(())
            }
            _ => {
                out.fail(&CmdError::failed(format!("{shown}: not a regular file")));
                Ok(())
            }
        }
    }

    fn walk(&mut self, out: &mut Output, dir: &Path, display: &str) -> Result<(), CmdError> {
        self.ctx.check_cancel()?;
        let items = match read_dir_sorted(self.ctx, dir, true) {
            Ok(items) => items,
            Err(error) => {
                let shown = if display.is_empty() { "." } else { display };
                out.fail(&CmdError::io(shown, &error));
                return Ok(());
            }
        };
        for item in items {
            if self.truncated {
                break;
            }
            let child = if display.is_empty() {
                item.name.clone()
            } else {
                child_path(display, &item.name, self.separator)
            };
            match item.meta.map(|meta| meta.kind) {
                Some(EntryKind::Dir) => self.walk(out, &item.path, &child)?,
                Some(EntryKind::File) if self.wanted(&item.name) => self.search(out, &item.path, &child)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn wanted(&self, name: &str) -> bool {
        self.include.as_ref().is_none_or(|include| include.is_match(name))
            && !self
                .exclude
                .as_ref()
                .is_some_and(|exclude| exclude.is_match(name))
    }

    fn search(&mut self, out: &mut Output, path: &Path, display: &str) -> Result<(), CmdError> {
        self.ctx.check_cancel()?;
        let reader = match self.ctx.fs.open_read(path) {
            Ok(reader) => reader,
            Err(error) => {
                out.fail(&CmdError::io(display, &error));
                return Ok(());
            }
        };
        let reader = CancelReader {
            inner: reader,
            cancel: Arc::clone(&self.ctx.cancel),
        };
        let mut sink = FileSink {
            mode: self.mode,
            budget: MAX_RESULT_LINES - self.emitted,
            matched: 0,
            lines: Vec::new(),
            binary: false,
            truncated: false,
        };
        let result = self.searcher.search_reader(&self.matcher, reader, &mut sink);
        self.ctx.check_cancel()?;
        if let Err(error) = result {
            out.fail(&CmdError::io(display, &error));
            return Ok(());
        }
        if sink.binary {
            return Ok(());
        }
        self.selected += sink.matched;
        self.truncated = sink.truncated;
        let prefix = if self.show_names {
            format!("{display}:")
        } else {
            String::new()
        };
        match self.mode {
            Mode::Lines => {
                for (text, number) in sink.lines {
                    let line = if self.numbers {
                        format!("{prefix}{number}:{text}")
                    } else {
                        format!("{prefix}{text}")
                    };
                    out.link_line(line, path.to_path_buf(), Some(number));
                    self.emitted += 1;
                }
            }
            Mode::Count => {
                out.link_line(format!("{prefix}{}", sink.matched), path.to_path_buf(), None);
                self.emitted += 1;
            }
            Mode::Files if sink.matched > 0 => {
                out.link_line(display.to_owned(), path.to_path_buf(), None);
                self.emitted += 1;
            }
            Mode::Files => {}
        }
        if self.emitted >= MAX_RESULT_LINES {
            self.truncated = true;
        }
        Ok(())
    }
}

struct CancelReader<R> {
    inner: R,
    cancel: Arc<AtomicBool>,
}

impl<R: Read> Read for CancelReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        self.inner.read(buf)
    }
}

struct FileSink {
    mode: Mode,
    budget: usize,
    matched: u64,
    lines: Vec<(String, u64)>,
    binary: bool,
    truncated: bool,
}

impl Sink for FileSink {
    type Error = io::Error;

    fn matched(&mut self, _searcher: &Searcher, mat: &SinkMatch<'_>) -> Result<bool, io::Error> {
        self.matched += 1;
        match self.mode {
            Mode::Files => Ok(false),
            Mode::Count => Ok(true),
            Mode::Lines => {
                let bytes = mat.bytes();
                let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
                let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
                self.lines.push((
                    String::from_utf8_lossy(bytes).into_owned(),
                    mat.line_number().unwrap_or(0),
                ));
                if self.lines.len() >= self.budget {
                    self.truncated = true;
                    return Ok(false);
                }
                Ok(true)
            }
        }
    }

    fn binary_data(&mut self, _searcher: &Searcher, _offset: u64) -> Result<bool, io::Error> {
        self.binary = true;
        Ok(false)
    }
}
