//! Plain-text renderer.
//!
//! Spec: previews-and-renderers.md §3.

use unicode_width::UnicodeWidthChar;

use crate::doc::{DocKind, DocMeta, SLine, SStyle, StyledDoc};

pub const TAB_WIDTH: usize = 4;

#[must_use]
pub fn render(text: &str, width: usize) -> StyledDoc {
    render_lines(text.lines(), width)
}

#[must_use]
pub fn render_lines<'a>(lines: impl IntoIterator<Item = &'a str>, width: usize) -> StyledDoc {
    let mut out = Vec::new();
    let mut source_lines = 0;
    for (source, line) in lines.into_iter().enumerate() {
        source_lines = source + 1;
        wrap_line(&expand(line), width, source, &mut out);
    }
    StyledDoc {
        lines: out,
        meta: DocMeta {
            kind: DocKind::Text,
            title: None,
            wrap_width: width,
            source_lines,
            gutter: 0,
        },
        ..StyledDoc::default()
    }
}

fn expand(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    expand_into(line, &mut column, &mut out);
    out
}

pub(crate) fn expand_into(piece: &str, column: &mut usize, out: &mut String) {
    if piece.bytes().all(|byte| (0x20..0x7f).contains(&byte)) {
        out.push_str(piece);
        *column += piece.len();
        return;
    }
    for ch in piece.chars() {
        if ch == '\t' {
            let pad = TAB_WIDTH - *column % TAB_WIDTH;
            out.extend(std::iter::repeat_n(' ', pad));
            *column += pad;
        } else if ch.is_control() {
            out.push('\u{fffd}');
            *column += 1;
        } else {
            out.push(ch);
            *column += ch.width().unwrap_or(0);
        }
    }
}

fn wrap_line(line: &str, width: usize, source: usize, out: &mut Vec<SLine>) {
    if width == 0 || line.is_empty() {
        out.push(SLine::plain(line, source));
        return;
    }
    let mut current = String::new();
    let mut used = 0;
    for ch in line.chars() {
        let cells = ch.width().unwrap_or(0);
        if used + cells > width && !current.is_empty() {
            out.push(SLine::plain(std::mem::take(&mut current), source));
            used = 0;
        }
        current.push(ch);
        used += cells;
    }
    let mut last = SLine::new(source);
    last.push(current, SStyle::PLAIN);
    out.push(last);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lines_keep_one_display_line_per_source_line() {
        let doc = render("alpha\n\nbeta", 80);
        assert_eq!(doc.plain_text(), "alpha\n\nbeta");
        let sources: Vec<usize> = doc.lines.iter().map(|l| l.source_line).collect();
        assert_eq!(sources, vec![0, 1, 2]);
        assert_eq!(doc.meta.source_lines, 3);
        assert_eq!(doc.meta.wrap_width, 80);
    }

    #[test]
    fn long_lines_wrap_at_the_width_and_keep_their_source_line() {
        let doc = render("abcdefghij\nxy", 4);
        assert_eq!(doc.plain_text(), "abcd\nefgh\nij\nxy");
        let sources: Vec<usize> = doc.lines.iter().map(|l| l.source_line).collect();
        assert_eq!(sources, vec![0, 0, 0, 1]);
    }

    #[test]
    fn zero_width_disables_wrapping() {
        let doc = render(&"x".repeat(300), 0);
        assert_eq!(doc.len(), 1);
        assert_eq!(doc.lines[0].width(), 300);
    }

    #[test]
    fn wide_characters_never_split_across_the_width() {
        let doc = render("日本語です", 5);
        assert_eq!(doc.plain_text(), "日本\n語で\nす");
        assert!(doc.lines.iter().all(|line| line.width() <= 5));
    }

    #[test]
    fn tabs_expand_to_the_next_stop_and_controls_are_replaced() {
        let doc = render("a\tb\u{1b}[0m", 0);
        assert_eq!(doc.lines[0].text(), "a   b\u{fffd}[0m");
    }

    #[test]
    fn crlf_and_trailing_newline_do_not_add_lines() {
        let doc = render("one\r\ntwo\n", 10);
        assert_eq!(doc.plain_text(), "one\ntwo");
    }

    #[test]
    fn empty_text_is_an_empty_doc() {
        let doc = render("", 10);
        assert!(doc.is_empty());
        assert_eq!(doc.meta.source_lines, 0);
    }

    #[test]
    fn render_lines_numbers_sources_like_render() {
        let doc = render_lines(["$ ls", "a.txt"], 0);
        assert_eq!(
            doc.dump(),
            "meta kind=Text width=0 source_lines=2 title=-\n   0 @0   |$ ls\n   1 @1   |a.txt\n"
        );
    }
}
