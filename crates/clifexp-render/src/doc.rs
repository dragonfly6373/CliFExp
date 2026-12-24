//! `StyledDoc` model: lines, spans, styles, outline, pages and links.
//!
//! Spec: architecture.md §7, adr/0009.

use std::fmt::Write as _;

use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SColor {
    Ansi(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SStyle {
    pub fg: Option<SColor>,
    pub bg: Option<SColor>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub dim: bool,
    pub code: bool,
    pub strike: bool,
}

impl SStyle {
    pub const PLAIN: Self = Self {
        fg: None,
        bg: None,
        bold: false,
        italic: false,
        underline: false,
        dim: false,
        code: false,
        strike: false,
    };

    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::PLAIN
    }

    fn tags(&self) -> String {
        let mut tags = Vec::new();
        for (on, tag) in [
            (self.bold, "b"),
            (self.italic, "i"),
            (self.underline, "u"),
            (self.dim, "dim"),
            (self.code, "code"),
            (self.strike, "s"),
        ] {
            if on {
                tags.push(tag.to_owned());
            }
        }
        if let Some(fg) = self.fg {
            tags.push(format!("fg={}", color_tag(fg)));
        }
        if let Some(bg) = self.bg {
            tags.push(format!("bg={}", color_tag(bg)));
        }
        tags.join(" ")
    }
}

fn color_tag(color: SColor) -> String {
    match color {
        SColor::Ansi(index) => index.to_string(),
        SColor::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SSpan {
    pub text: String,
    pub style: SStyle,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SLine {
    pub spans: Vec<SSpan>,
    pub source_line: usize,
}

impl SLine {
    #[must_use]
    pub fn new(source_line: usize) -> Self {
        Self {
            spans: Vec::new(),
            source_line,
        }
    }

    #[must_use]
    pub fn plain(text: impl Into<String>, source_line: usize) -> Self {
        let mut line = Self::new(source_line);
        line.push(text, SStyle::PLAIN);
        line
    }

    pub fn push(&mut self, text: impl Into<String>, style: SStyle) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.spans.last_mut()
            && last.style == style
        {
            last.text.push_str(&text);
            return;
        }
        self.spans.push(SSpan { text, style });
    }

    #[must_use]
    pub fn text(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }

    #[must_use]
    pub fn width(&self) -> usize {
        self.spans.iter().map(|span| span.text.width()).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    pub level: u8,
    pub title: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub target: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DocKind {
    #[default]
    Text,
    Markdown,
    Html,
    Pdf,
    Code,
    Message,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocMeta {
    pub kind: DocKind,
    pub title: Option<String>,
    pub wrap_width: usize,
    pub source_lines: usize,
    pub gutter: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyledDoc {
    pub lines: Vec<SLine>,
    pub outline: Vec<OutlineItem>,
    pub pages: Vec<usize>,
    pub links: Vec<Link>,
    pub meta: DocMeta,
}

impl StyledDoc {
    #[must_use]
    pub fn message(text: &str) -> Self {
        let lines: Vec<SLine> = text
            .lines()
            .enumerate()
            .map(|(index, line)| SLine::plain(line, index))
            .collect();
        Self {
            meta: DocMeta {
                kind: DocKind::Message,
                title: None,
                wrap_width: 0,
                source_lines: lines.len(),
                gutter: 0,
            },
            lines,
            ..Self::default()
        }
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.lines.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    #[must_use]
    pub fn source_line(&self, display: usize) -> usize {
        self.lines
            .get(display)
            .or_else(|| self.lines.last())
            .map_or(0, |line| line.source_line)
    }

    #[must_use]
    pub fn display_line(&self, source: usize) -> usize {
        let index = self.lines.partition_point(|line| line.source_line < source);
        index.min(self.lines.len().saturating_sub(1))
    }

    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            out.push_str(&line.text());
        }
        out
    }

    #[must_use]
    pub fn dump(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "meta kind={:?} width={} source_lines={} title={}",
            self.meta.kind,
            self.meta.wrap_width,
            self.meta.source_lines,
            self.meta.title.as_deref().unwrap_or("-")
        );
        for (index, line) in self.lines.iter().enumerate() {
            let _ = write!(out, "{index:>4} @{:<4}|", line.source_line);
            for span in &line.spans {
                if span.style.is_plain() {
                    out.push_str(&span.text);
                } else {
                    let _ = write!(out, "[{}]{}[/]", span.style.tags(), span.text);
                }
            }
            out.push('\n');
        }
        for item in &self.outline {
            let _ = writeln!(out, "outline {} {} -> {}", item.level, item.title, item.line);
        }
        if !self.pages.is_empty() {
            let pages: Vec<String> = self.pages.iter().map(ToString::to_string).collect();
            let _ = writeln!(out, "pages {}", pages.join(" "));
        }
        for link in &self.links {
            let _ = writeln!(
                out,
                "link {}:{}-{} {}",
                link.line, link.start, link.end, link.target
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_sources(sources: &[usize]) -> StyledDoc {
        StyledDoc {
            lines: sources
                .iter()
                .map(|source| SLine::plain(format!("line {source}"), *source))
                .collect(),
            ..StyledDoc::default()
        }
    }

    #[test]
    fn push_merges_spans_with_the_same_style_and_skips_empty_text() {
        let mut line = SLine::new(0);
        line.push("ab", SStyle::PLAIN);
        line.push(
            "",
            SStyle {
                bold: true,
                ..SStyle::PLAIN
            },
        );
        line.push("cd", SStyle::PLAIN);
        line.push(
            "ef",
            SStyle {
                bold: true,
                ..SStyle::PLAIN
            },
        );
        assert_eq!(line.spans.len(), 2);
        assert_eq!(line.text(), "abcdef");
    }

    #[test]
    fn width_counts_terminal_cells() {
        assert_eq!(SLine::plain("日本a", 0).width(), 5);
    }

    #[test]
    fn display_line_finds_the_first_line_of_a_wrapped_source_line() {
        let doc = doc_with_sources(&[0, 1, 1, 1, 2, 4]);
        assert_eq!(doc.display_line(0), 0);
        assert_eq!(doc.display_line(1), 1);
        assert_eq!(doc.display_line(2), 4);
        assert_eq!(doc.display_line(3), 5);
        assert_eq!(doc.display_line(99), 5);
        assert_eq!(StyledDoc::default().display_line(3), 0);
    }

    #[test]
    fn source_line_clamps_past_the_end() {
        let doc = doc_with_sources(&[0, 1, 1, 2]);
        assert_eq!(doc.source_line(2), 1);
        assert_eq!(doc.source_line(40), 2);
        assert_eq!(StyledDoc::default().source_line(3), 0);
    }

    #[test]
    fn dump_shows_styles_outline_pages_and_links() {
        let mut line = SLine::new(0);
        line.push(
            "Title",
            SStyle {
                bold: true,
                fg: Some(SColor::Ansi(4)),
                ..SStyle::PLAIN
            },
        );
        line.push(" text ", SStyle::PLAIN);
        line.push(
            "code",
            SStyle {
                code: true,
                bg: Some(SColor::Rgb(240, 239, 238)),
                ..SStyle::PLAIN
            },
        );
        let doc = StyledDoc {
            lines: vec![line, SLine::plain("next", 2)],
            outline: vec![OutlineItem {
                level: 1,
                title: "Title".into(),
                line: 0,
            }],
            pages: vec![0, 1],
            links: vec![Link {
                line: 1,
                start: 0,
                end: 4,
                target: "https://example.com".into(),
            }],
            meta: DocMeta {
                kind: DocKind::Markdown,
                title: Some("t".into()),
                wrap_width: 40,
                source_lines: 3,
                gutter: 0,
            },
        };
        assert_eq!(
            doc.dump(),
            "meta kind=Markdown width=40 source_lines=3 title=t\n   0 @0   |[b fg=4]Title[/] text [code bg=#f0efee]code[/]\n   1 @2   |next\noutline 1 Title -> 0\npages 0 1\nlink 1:0-4 https://example.com\n"
        );
    }

    #[test]
    fn message_has_one_line_per_text_line() {
        let doc = StyledDoc::message("a\nb");
        assert_eq!(doc.meta.kind, DocKind::Message);
        assert_eq!(doc.plain_text(), "a\nb");
        assert_eq!(doc.lines[1].source_line, 1);
    }
}
