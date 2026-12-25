//! In-document search over `StyledDoc` line texts: smart-case literal matching and match pieces for highlighting.
//!
//! Spec: previews-and-renderers.md §5 (search).

use std::ops::Range;

use memchr::memmem::Finder;

use crate::doc::{SLine, SStyle, StyledDoc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Match,
    Current,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece<'a> {
    pub text: &'a str,
    pub style: SStyle,
    pub hit: Option<Hit>,
}

#[must_use]
pub fn is_case_sensitive(query: &str) -> bool {
    query.chars().any(char::is_uppercase)
}

fn fold(ch: char) -> char {
    let mut lower = ch.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(single), None) => single,
        _ => ch,
    }
}

#[must_use]
pub fn find(doc: &StyledDoc, query: &str) -> Vec<SearchMatch> {
    if query.is_empty() {
        return Vec::new();
    }
    let sensitive = is_case_sensitive(query);
    let needle: Vec<char> = if sensitive {
        query.chars().collect()
    } else {
        query.chars().map(fold).collect()
    };
    let ascii_needle: String = needle.iter().collect();
    let finder = query.is_ascii().then(|| Finder::new(ascii_needle.as_bytes()));
    let gutter = doc.meta.gutter;
    let mut bytes: Vec<u8> = Vec::new();
    let mut hay: Vec<char> = Vec::new();
    let mut out = Vec::new();
    for (index, line) in doc.lines.iter().enumerate() {
        let mut push = |start: usize| {
            out.push(SearchMatch {
                line: index,
                start,
                end: start + needle.len(),
            });
        };
        if let Some(finder) = &finder
            && line.spans.iter().all(|span| span.text.is_ascii())
        {
            bytes.clear();
            for span in &line.spans {
                bytes.extend_from_slice(span.text.as_bytes());
            }
            if !sensitive {
                bytes.make_ascii_lowercase();
            }
            let mut at = gutter;
            while let Some(found) = bytes.get(at..).and_then(|rest| finder.find(rest)) {
                push(at + found);
                at += found + needle.len();
            }
            continue;
        }
        hay.clear();
        for span in &line.spans {
            if sensitive {
                hay.extend(span.text.chars());
            } else {
                hay.extend(span.text.chars().map(fold));
            }
        }
        let mut at = gutter;
        while at + needle.len() <= hay.len() {
            if hay[at] == needle[0] && hay[at..at + needle.len()] == needle[..] {
                push(at);
                at += needle.len();
            } else {
                at += 1;
            }
        }
    }
    out
}

#[must_use]
pub fn pieces<'a>(line: &'a SLine, hits: &[(Range<usize>, Hit)]) -> Vec<Piece<'a>> {
    let mut out = Vec::new();
    let mut offset = 0;
    for span in &line.spans {
        let chars = span.text.chars().count();
        let span_range = offset..offset + chars;
        let mut cut = span_range.start;
        let mut push = |from: usize, to: usize, hit: Option<Hit>| {
            if from < to {
                out.push(Piece {
                    text: slice_chars(&span.text, from - span_range.start, to - span_range.start),
                    style: span.style,
                    hit,
                });
            }
        };
        for (range, hit) in hits {
            let from = range.start.max(span_range.start);
            let to = range.end.min(span_range.end);
            if from >= to {
                continue;
            }
            push(cut, from, None);
            push(from, to, Some(*hit));
            cut = to;
        }
        push(cut, span_range.end, None);
        offset = span_range.end;
    }
    out
}

fn slice_chars(text: &str, from: usize, to: usize) -> &str {
    let mut indices = text
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()));
    let start = indices.nth(from).unwrap_or(text.len());
    let end = if to > from {
        indices.nth(to - from - 1).unwrap_or(text.len())
    } else {
        start
    };
    &text[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::DocMeta;

    fn styled(parts: &[(&str, bool)]) -> SLine {
        let mut line = SLine::new(0);
        for (text, bold) in parts {
            line.push(
                *text,
                SStyle {
                    bold: *bold,
                    ..SStyle::PLAIN
                },
            );
        }
        line
    }

    fn doc(lines: Vec<SLine>, gutter: usize) -> StyledDoc {
        StyledDoc {
            lines,
            meta: DocMeta {
                gutter,
                ..DocMeta::default()
            },
            ..StyledDoc::default()
        }
    }

    fn at(line: usize, start: usize, end: usize) -> SearchMatch {
        SearchMatch { line, start, end }
    }

    #[test]
    fn a_match_spans_two_styled_spans() {
        let doc = doc(vec![styled(&[("say hel", false), ("lo world", true)])], 0);
        assert_eq!(find(&doc, "hello"), vec![at(0, 4, 9)]);
        let line = &doc.lines[0];
        let parts = pieces(line, &[(4..9, Hit::Current)]);
        let texts: Vec<(&str, bool, Option<Hit>)> =
            parts.iter().map(|p| (p.text, p.style.bold, p.hit)).collect();
        assert_eq!(
            texts,
            vec![
                ("say ", false, None),
                ("hel", false, Some(Hit::Current)),
                ("lo", true, Some(Hit::Current)),
                (" world", true, None),
            ]
        );
    }

    #[test]
    fn lowercase_queries_ignore_case_and_uppercase_queries_do_not() {
        let doc = doc(vec![SLine::plain("Rust rust RUST", 0)], 0);
        assert_eq!(find(&doc, "rust").len(), 3);
        assert_eq!(find(&doc, "Rust"), vec![at(0, 0, 4)]);
        assert_eq!(find(&doc, "RUST"), vec![at(0, 10, 14)]);
        assert!(find(&doc, "").is_empty());
        assert!(find(&doc, "go").is_empty());
    }

    #[test]
    fn matches_do_not_overlap_and_count_chars_not_bytes() {
        let doc = doc(vec![SLine::plain("aaaa", 0), SLine::plain("ünïcödé café", 1)], 0);
        assert_eq!(find(&doc, "aa"), vec![at(0, 0, 2), at(0, 2, 4)]);
        assert_eq!(find(&doc, "CAFÉ"), Vec::new());
        assert_eq!(find(&doc, "café"), vec![at(1, 8, 12)]);
        let parts = pieces(&doc.lines[1], &[(8..12, Hit::Match)]);
        assert_eq!(parts[1].text, "café");
    }

    #[test]
    fn the_gutter_is_not_searched() {
        let doc = doc(vec![SLine::plain(" 12 x = 12", 0)], 4);
        assert_eq!(find(&doc, "12"), vec![at(0, 8, 10)]);
    }

    #[test]
    fn pieces_keep_text_without_hits_and_split_several_hits() {
        let line = SLine::plain("one two one", 0);
        assert_eq!(pieces(&line, &[]).len(), 1);
        let parts = pieces(&line, &[(0..3, Hit::Match), (8..11, Hit::Current)]);
        let texts: Vec<(&str, Option<Hit>)> = parts.iter().map(|p| (p.text, p.hit)).collect();
        assert_eq!(
            texts,
            vec![
                ("one", Some(Hit::Match)),
                (" two ", None),
                ("one", Some(Hit::Current))
            ]
        );
    }
}
