//! PDF text renderer (adr/0010): per-page extraction behind `PdfBackend`, paragraph re-flow and page layout.
//!
//! Spec: previews-and-renderers.md §3. Implemented in T056.

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};

use lopdf::Document;
use pdf_extract::{PlainTextOutput, output_doc_page};
use unicode_normalization::UnicodeNormalization;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::doc::{DocKind, DocMeta, SLine, SStyle, StyledDoc};
pub use crate::pdf_raster::{
    DEFAULT_PAGE_TIMEOUT, HayroRaster, MAX_RASTER_DIM, PLACEHOLDER_HINT, PagePlaceholder, PageRenderResult,
    PageRotation, PageSize, PdfRaster, PdfRasterDoc, RenderedPage,
};

pub const ENCRYPTED: &str = "the PDF is encrypted with a password";
pub const NO_TEXT: &str = "(no text on this page)";
pub const PAGE_MARK: &str = "\u{c}";

const DIM: SStyle = SStyle {
    dim: true,
    ..SStyle::PLAIN
};

pub trait PdfBackend {
    fn open(&self, bytes: &[u8]) -> Result<Box<dyn PdfPages>, String>;
}

pub trait PdfPages {
    fn count(&self) -> usize;
    fn page_text(&mut self, index: usize) -> Result<String, String>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PdfExtract;

struct ExtractPages {
    doc: Document,
    numbers: Vec<u32>,
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the extractor panicked".to_owned())
}

fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|payload| Err(panic_message(payload.as_ref())))
}

impl PdfBackend for PdfExtract {
    fn open(&self, bytes: &[u8]) -> Result<Box<dyn PdfPages>, String> {
        guarded(|| {
            let mut doc = Document::load_mem(bytes).map_err(|err| format!("cannot read the PDF: {err}"))?;
            if doc.is_encrypted() && doc.decrypt("").is_err() {
                return Err(ENCRYPTED.to_owned());
            }
            let numbers = doc.get_pages().keys().copied().collect();
            Ok(Box::new(ExtractPages { doc, numbers }) as Box<dyn PdfPages>)
        })
    }
}

impl PdfPages for ExtractPages {
    fn count(&self) -> usize {
        self.numbers.len()
    }

    fn page_text(&mut self, index: usize) -> Result<String, String> {
        let number = *self
            .numbers
            .get(index)
            .ok_or_else(|| format!("no page {}", index + 1))?;
        let doc = &self.doc;
        guarded(|| {
            let mut text = String::new();
            {
                let mut output = PlainTextOutput::new(&mut text);
                output_doc_page(doc, &mut output, number).map_err(|err| format!("{err:?}"))?;
            }
            Ok(text.nfkc().collect())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageText {
    Text(String),
    Failed(String),
}

impl PageText {
    #[must_use]
    pub fn encode(pages: &[Self]) -> String {
        let mut out = String::new();
        for page in pages {
            out.push_str(PAGE_MARK);
            match page {
                Self::Text(text) => out.push_str(text),
                Self::Failed(reason) => {
                    out.push('\u{0}');
                    out.push_str(reason);
                }
            }
        }
        out
    }

    #[must_use]
    pub fn decode(text: &str) -> Vec<Self> {
        text.split(PAGE_MARK)
            .skip(1)
            .map(|page| match page.strip_prefix('\u{0}') {
                Some(reason) => Self::Failed(reason.to_owned()),
                None => Self::Text(page.to_owned()),
            })
            .collect()
    }
}

#[must_use]
pub fn reflow(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            continue;
        }
        let joins = current
            .chars()
            .last()
            .is_some_and(|last| !matches!(last, '.' | '!' | '?' | ':' | ';'))
            && line.chars().next().is_some_and(char::is_lowercase);
        if current.is_empty() {
            current.push_str(line);
        } else if joins {
            current.push(' ');
            current.push_str(line);
        } else {
            paragraphs.push(std::mem::replace(&mut current, line.to_owned()));
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    paragraphs
}

fn wrap(text: &str, width: usize, source: usize, style: SStyle, out: &mut Vec<SLine>) {
    let width = width.max(1);
    let mut line = String::new();
    let mut used = 0;
    let flush = |line: &mut String, used: &mut usize, out: &mut Vec<SLine>| {
        let mut done = SLine::new(source);
        done.push(std::mem::take(line), style);
        out.push(done);
        *used = 0;
    };
    for word in text.split_whitespace() {
        let cells = word.width();
        let gap = usize::from(used > 0);
        if used + gap + cells <= width {
            if gap == 1 {
                line.push(' ');
            }
            line.push_str(word);
            used += gap + cells;
            continue;
        }
        if used > 0 {
            flush(&mut line, &mut used, out);
        }
        if cells <= width {
            line.push_str(word);
            used = cells;
            continue;
        }
        for ch in word.chars() {
            let cell = ch.width().unwrap_or(0);
            if used + cell > width && used > 0 {
                flush(&mut line, &mut used, out);
            }
            line.push(ch);
            used += cell;
        }
    }
    if used > 0 || line.is_empty() {
        flush(&mut line, &mut used, out);
    }
}

fn separator(number: usize, width: usize) -> String {
    let label = format!(" page {number} ");
    let side = width.saturating_sub(label.width()) / 2;
    let side = side.clamp(2, 40);
    format!("{}{label}{}", "─".repeat(side), "─".repeat(side))
}

#[must_use]
pub fn layout(pages: &[PageText], width: usize) -> StyledDoc {
    let mut lines = Vec::new();
    let mut starts = Vec::with_capacity(pages.len());
    let mut source = 0;
    for (index, page) in pages.iter().enumerate() {
        if index > 0 {
            lines.push(SLine::new(source));
        }
        starts.push(lines.len());
        let mut rule = SLine::new(source);
        rule.push(separator(index + 1, width), DIM);
        lines.push(rule);
        lines.push(SLine::new(source));
        let paragraphs = match page {
            PageText::Text(text) => reflow(text),
            PageText::Failed(reason) => {
                let mut failed = SLine::new(source);
                failed.push(format!("(text could not be extracted: {reason})"), DIM);
                lines.push(failed);
                source += 1;
                continue;
            }
        };
        if paragraphs.is_empty() {
            let mut empty = SLine::new(source);
            empty.push(NO_TEXT, DIM);
            lines.push(empty);
            source += 1;
            continue;
        }
        for (number, paragraph) in paragraphs.iter().enumerate() {
            if number > 0 {
                lines.push(SLine::new(source));
            }
            wrap(paragraph, width, source, SStyle::PLAIN, &mut lines);
            source += 1;
        }
    }
    StyledDoc {
        lines,
        pages: starts,
        meta: DocMeta {
            kind: DocKind::Pdf,
            title: None,
            wrap_width: width,
            source_lines: source,
            gutter: 0,
        },
        ..StyledDoc::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflow_joins_wrapped_sentences_and_keeps_paragraphs() {
        let text =
            "The quick brown\nfox jumps over the\nlazy dog.\nNext sentence starts\nhere.\n\nA new paragraph";
        assert_eq!(
            reflow(text),
            vec![
                "The quick brown fox jumps over the lazy dog.".to_owned(),
                "Next sentence starts here.".to_owned(),
                "A new paragraph".to_owned(),
            ]
        );
        assert_eq!(
            reflow("Title\nBody starts here"),
            vec!["Title".to_owned(), "Body starts here".to_owned()]
        );
        assert!(reflow("  \n\n").is_empty());
    }

    #[test]
    fn layout_puts_a_dim_separator_at_every_page_start() {
        let pages = vec![
            PageText::Text("Hello world.".to_owned()),
            PageText::Text(String::new()),
            PageText::Failed("bad font".to_owned()),
        ];
        let doc = layout(&pages, 30);
        assert_eq!(doc.pages, vec![0, 4, 8]);
        assert_eq!(doc.meta.kind, DocKind::Pdf);
        let text = doc.plain_text();
        assert_eq!(
            text,
            "─────────── page 1 ───────────\n\nHello world.\n\n─────────── page 2 ───────────\n\n(no text on this page)\n\n\
             ─────────── page 3 ───────────\n\n(text could not be extracted: bad font)"
        );
        assert!(doc.lines[0].spans[0].style.dim);
        let sources: Vec<usize> = doc.lines.iter().map(|line| line.source_line).collect();
        assert!(sources.windows(2).all(|pair| pair[0] <= pair[1]));
    }

    #[test]
    fn long_paragraphs_wrap_at_words_and_split_unbroken_text_by_cells() {
        let doc = layout(&[PageText::Text("alpha beta gamma delta".to_owned())], 11);
        let body: Vec<String> = doc.lines.iter().skip(2).map(SLine::text).collect();
        assert_eq!(body, vec!["alpha beta", "gamma delta"]);
        let doc = layout(&[PageText::Text("日本語の文章です".to_owned())], 6);
        let body: Vec<String> = doc.lines.iter().skip(2).map(SLine::text).collect();
        assert_eq!(body, vec!["日本語", "の文章", "です"]);
    }

    #[test]
    fn page_texts_round_trip_through_the_snapshot_encoding() {
        let pages = vec![
            PageText::Text("one\ntwo".to_owned()),
            PageText::Failed("why".to_owned()),
            PageText::Text(String::new()),
        ];
        assert_eq!(PageText::decode(&PageText::encode(&pages)), pages);
    }

    #[test]
    fn broken_bytes_and_panics_are_errors_not_crashes() {
        assert!(PdfExtract.open(b"not a pdf at all").is_err());
        let result = guarded::<()>(|| panic!("inside the extractor"));
        assert_eq!(result, Err("inside the extractor".to_owned()));
    }
}
