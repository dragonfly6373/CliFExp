//! Source-code renderer (syntect, fancy-regex) with line numbers.
//!
//! Spec: previews-and-renderers.md §3.

use std::ops::Range;
use std::path::Path;
use std::str::FromStr as _;
use std::sync::LazyLock;

use syntect::highlighting::{
    Color, FontStyle, HighlightIterator, HighlightState, Highlighter, ScopeSelectors, Style, StyleModifier,
    Theme, ThemeItem, ThemeSet, ThemeSettings,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};
use unicode_width::UnicodeWidthChar;

use crate::doc::{DocKind, DocMeta, SColor, SLine, SStyle, StyledDoc};
use crate::text::expand_into;

pub const TERMINAL_THEME: &str = "terminal";
pub const WRAP_MARK: char = '↪';
pub const MAX_HIGHLIGHT_BYTES: usize = 16 * 1024;
pub const LOOKBACK_LINES: usize = 200;

const ANSI_ALPHA: u8 = 0;
const DEFAULT_ALPHA: u8 = 1;
const GUTTER_STYLE: SStyle = SStyle {
    dim: true,
    ..SStyle::PLAIN
};

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);
static TERMINAL: LazyLock<Theme> = LazyLock::new(terminal_theme);

const TERMINAL_SCOPES: [(&str, Option<u8>, bool, bool, bool); 20] = [
    (
        "comment, punctuation.definition.comment",
        Some(8),
        false,
        true,
        false,
    ),
    (
        "string, punctuation.definition.string",
        Some(2),
        false,
        false,
        false,
    ),
    ("constant.character.escape", Some(6), false, false, false),
    (
        "constant.numeric, constant.language, constant.character, constant.other, variable.other.constant, support.constant",
        Some(3),
        false,
        false,
        false,
    ),
    (
        "keyword, storage.type, storage.modifier, variable.language",
        Some(5),
        false,
        false,
        false,
    ),
    ("keyword.operator, punctuation", None, false, false, false),
    (
        "entity.name.function, support.function, variable.function",
        Some(4),
        false,
        false,
        false,
    ),
    (
        "entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, entity.name.interface, entity.other.inherited-class, support.type, support.class",
        Some(6),
        false,
        false,
        false,
    ),
    (
        "entity.name.namespace, entity.name.module",
        Some(6),
        false,
        false,
        false,
    ),
    ("entity.name.tag", Some(4), false, false, false),
    (
        "entity.other.attribute-name, meta.attribute",
        Some(3),
        false,
        false,
        false,
    ),
    (
        "meta.mapping.key string, meta.structure.dictionary.key string, meta.structure.dictionary.key punctuation.definition.string, support.type.property-name, meta.object-literal.key",
        Some(4),
        false,
        false,
        false,
    ),
    ("markup.heading, entity.name.section", Some(4), true, false, false),
    ("markup.bold", None, true, false, false),
    ("markup.italic", None, false, true, false),
    ("markup.raw, markup.inline.raw", Some(2), false, false, false),
    (
        "markup.underline.link, string.other.link",
        Some(4),
        false,
        false,
        true,
    ),
    ("markup.inserted", Some(2), false, false, false),
    ("markup.deleted, invalid", Some(1), false, false, false),
    ("markup.changed", Some(3), false, false, false),
];

fn terminal_theme() -> Theme {
    let default = Color {
        r: 0,
        g: 0,
        b: 0,
        a: DEFAULT_ALPHA,
    };
    let scopes = TERMINAL_SCOPES
        .iter()
        .filter_map(|&(selector, ansi, bold, italic, underline)| {
            let scope = ScopeSelectors::from_str(selector).ok()?;
            let mut font = FontStyle::empty();
            for (on, flag) in [
                (bold, FontStyle::BOLD),
                (italic, FontStyle::ITALIC),
                (underline, FontStyle::UNDERLINE),
            ] {
                if on {
                    font |= flag;
                }
            }
            let foreground = ansi.map_or(default, |index| Color {
                r: index,
                g: 0,
                b: 0,
                a: ANSI_ALPHA,
            });
            Some(ThemeItem {
                scope,
                style: StyleModifier {
                    foreground: Some(foreground),
                    background: None,
                    font_style: Some(font),
                },
            })
        })
        .collect();
    Theme {
        name: Some(TERMINAL_THEME.to_owned()),
        author: None,
        settings: ThemeSettings {
            foreground: Some(default),
            ..ThemeSettings::default()
        },
        scopes,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CodeStyle {
    theme: &'static Theme,
    terminal: bool,
}

impl CodeStyle {
    #[must_use]
    pub fn named(name: &str) -> Self {
        let name = name.trim();
        match THEMES.themes.get(name) {
            Some(theme) if !name.eq_ignore_ascii_case(TERMINAL_THEME) => Self {
                theme,
                terminal: false,
            },
            _ => Self::terminal(),
        }
    }

    #[must_use]
    pub fn terminal() -> Self {
        Self {
            theme: &TERMINAL,
            terminal: true,
        }
    }

    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.terminal
    }

    fn convert(&self, style: Style) -> SStyle {
        let color = style.foreground;
        let fg = if self.terminal {
            (color.a == ANSI_ALPHA).then_some(SColor::Ansi(color.r))
        } else if self.theme.settings.foreground == Some(color) {
            None
        } else {
            Some(SColor::Rgb(color.r, color.g, color.b))
        };
        SStyle {
            fg,
            bold: style.font_style.contains(FontStyle::BOLD),
            italic: style.font_style.contains(FontStyle::ITALIC),
            underline: style.font_style.contains(FontStyle::UNDERLINE),
            ..SStyle::PLAIN
        }
    }
}

pub fn warm_up() {
    let _ = (&*SYNTAXES, &*THEMES, &*TERMINAL);
}

#[must_use]
pub fn theme_names() -> Vec<&'static str> {
    std::iter::once(TERMINAL_THEME)
        .chain(THEMES.themes.keys().map(String::as_str))
        .collect()
}

#[must_use]
pub fn is_known_theme(name: &str) -> bool {
    let name = name.trim();
    name.eq_ignore_ascii_case(TERMINAL_THEME) || THEMES.themes.contains_key(name)
}

#[must_use]
pub fn syntax_for(path: &Path, first_line: &str) -> &'static SyntaxReference {
    let set = &*SYNTAXES;
    let by_token = |token: &str| {
        set.find_syntax_by_extension(token)
            .or_else(|| set.find_syntax_by_extension(&token.to_ascii_lowercase()))
    };
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(by_token)
        .or_else(|| path.extension().and_then(|ext| ext.to_str()).and_then(by_token))
        .or_else(|| set.find_syntax_by_first_line(first_line))
        .unwrap_or_else(|| set.find_syntax_plain_text())
}

#[must_use]
pub fn syntax_for_token(token: &str) -> &'static SyntaxReference {
    let set = &*SYNTAXES;
    set.find_syntax_by_token(token)
        .unwrap_or_else(|| set.find_syntax_plain_text())
}

#[must_use]
pub fn is_plain_text(syntax: &SyntaxReference) -> bool {
    syntax.name == SYNTAXES.find_syntax_plain_text().name
}

pub type Pieces = Vec<(SStyle, String)>;

pub struct LineHighlighter {
    style: CodeStyle,
    highlighter: Highlighter<'static>,
    parse: ParseState,
    state: HighlightState,
}

impl LineHighlighter {
    #[must_use]
    pub fn new(syntax: &'static SyntaxReference, style: CodeStyle) -> Self {
        let highlighter = Highlighter::new(style.theme);
        let state = HighlightState::new(&highlighter, ScopeStack::new());
        Self {
            style,
            highlighter,
            parse: ParseState::new(syntax),
            state,
        }
    }

    pub fn highlight(&mut self, line: &str) -> Pieces {
        if line.len() > MAX_HIGHLIGHT_BYTES {
            return plain_pieces(line);
        }
        let mut input = String::with_capacity(line.len() + 1);
        input.push_str(line);
        input.push('\n');
        let Ok(ops) = self.parse.parse_line(&input, &SYNTAXES) else {
            return plain_pieces(line);
        };
        let mut column = 0;
        let mut pieces: Pieces = Vec::new();
        for (style, piece) in HighlightIterator::new(&mut self.state, &ops, &input, &self.highlighter) {
            let mut text = String::new();
            expand_into(piece.trim_end_matches('\n'), &mut column, &mut text);
            if text.is_empty() {
                continue;
            }
            let style = self.style.convert(style);
            match pieces.last_mut() {
                Some((last, last_text)) if *last == style => last_text.push_str(&text),
                _ => pieces.push((style, text)),
            }
        }
        pieces
    }
}

#[must_use]
pub fn plain_pieces(line: &str) -> Pieces {
    let mut text = String::with_capacity(line.len());
    let mut column = 0;
    expand_into(line, &mut column, &mut text);
    if text.is_empty() {
        Vec::new()
    } else {
        vec![(SStyle::PLAIN, text)]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeLayout {
    width: usize,
    digits: usize,
}

impl CodeLayout {
    #[must_use]
    pub fn new(width: usize, source_lines: usize) -> Self {
        Self {
            width,
            digits: source_lines.max(1).to_string().len(),
        }
    }

    #[must_use]
    pub const fn gutter_width(&self) -> usize {
        self.digits + 1
    }

    const fn text_width(&self) -> usize {
        if self.width == 0 {
            0
        } else {
            let text = self.width.saturating_sub(self.gutter_width());
            if text == 0 { 1 } else { text }
        }
    }

    fn gutter(&self, source: usize, first: bool) -> SLine {
        let mut label = String::with_capacity(self.digits + 4);
        if first {
            let number = (source + 1).to_string();
            label.extend(std::iter::repeat_n(' ', self.digits.saturating_sub(number.len())));
            label.push_str(&number);
        } else {
            label.extend(std::iter::repeat_n(' ', self.digits.saturating_sub(1)));
            label.push(WRAP_MARK);
        }
        label.push(' ');
        let mut line = SLine::new(source);
        line.push(label, GUTTER_STYLE);
        line
    }

    pub fn push_line(&self, source: usize, pieces: Pieces, out: &mut Vec<SLine>) {
        let limit = self.text_width();
        let mut line = self.gutter(source, true);
        let mut used = 0;
        for (style, text) in pieces {
            let cells = text_cells(&text);
            if limit == 0 || used + cells <= limit {
                used += cells;
                line.push(text, style);
                continue;
            }
            let mut chunk = String::new();
            for ch in text.chars() {
                let cells = ch.width().unwrap_or(0);
                if used + cells > limit && used > 0 {
                    line.push(std::mem::take(&mut chunk), style);
                    out.push(std::mem::replace(&mut line, self.gutter(source, false)));
                    used = 0;
                }
                chunk.push(ch);
                used += cells;
            }
            line.push(chunk, style);
        }
        out.push(line);
    }
}

fn text_cells(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().map(|ch| ch.width().unwrap_or(0)).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightPatch {
    pub start: usize,
    pub end: usize,
    pub lines: Vec<SLine>,
    pub exact: bool,
}

impl HighlightPatch {
    pub fn apply(&self, doc: &mut StyledDoc) -> bool {
        let lo = doc.lines.partition_point(|line| line.source_line < self.start);
        let hi = doc.lines.partition_point(|line| line.source_line < self.end);
        if hi - lo != self.lines.len() {
            return false;
        }
        doc.lines[lo..hi].clone_from_slice(&self.lines);
        true
    }
}

pub struct CodeRender {
    text: String,
    lines: Vec<Range<usize>>,
    syntax: &'static SyntaxReference,
    style: CodeStyle,
    layout: CodeLayout,
    sequential: LineHighlighter,
    next: usize,
}

impl CodeRender {
    #[must_use]
    pub fn new(path: &Path, text: String, width: usize, style: CodeStyle) -> Self {
        let lines = line_ranges(&text);
        let first = lines.first().map_or("", |range| &text[range.clone()]);
        let syntax = syntax_for(path, first);
        let layout = CodeLayout::new(width, lines.len());
        let plain = is_plain_text(syntax);
        Self {
            next: if plain { lines.len() } else { 0 },
            sequential: LineHighlighter::new(syntax, style),
            text,
            lines,
            syntax,
            style,
            layout,
        }
    }

    #[must_use]
    pub const fn source_lines(&self) -> usize {
        self.lines.len()
    }

    #[must_use]
    pub const fn frontier(&self) -> usize {
        self.next
    }

    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.next >= self.lines.len()
    }

    #[must_use]
    pub fn syntax_name(&self) -> &'static str {
        &self.syntax.name
    }

    fn line(&self, index: usize) -> &str {
        &self.text[self.lines[index].clone()]
    }

    #[must_use]
    pub fn plain_doc(&self) -> StyledDoc {
        let mut out = Vec::with_capacity(self.lines.len());
        for index in 0..self.lines.len() {
            self.layout
                .push_line(index, plain_pieces(self.line(index)), &mut out);
        }
        StyledDoc {
            lines: out,
            meta: DocMeta {
                kind: if is_plain_text(self.syntax) {
                    DocKind::Text
                } else {
                    DocKind::Code
                },
                title: None,
                wrap_width: self.layout.width,
                source_lines: self.lines.len(),
                gutter: self.layout.gutter_width(),
            },
            ..StyledDoc::default()
        }
    }

    pub fn advance(&mut self, count: usize) -> Option<HighlightPatch> {
        if self.is_done() || count == 0 {
            return None;
        }
        let start = self.next;
        let end = start.saturating_add(count).min(self.lines.len());
        let mut lines = Vec::new();
        for index in start..end {
            let range = self.lines[index].clone();
            let pieces = self.sequential.highlight(&self.text[range]);
            self.layout.push_line(index, pieces, &mut lines);
        }
        self.next = end;
        Some(HighlightPatch {
            start,
            end,
            lines,
            exact: true,
        })
    }

    #[must_use]
    pub fn window(&self, start: usize, count: usize) -> Option<HighlightPatch> {
        let start = start.min(self.lines.len());
        let end = start.saturating_add(count).min(self.lines.len());
        if start >= end || is_plain_text(self.syntax) {
            return None;
        }
        let from = start.saturating_sub(LOOKBACK_LINES);
        let mut highlighter = LineHighlighter::new(self.syntax, self.style);
        for index in from..start {
            let _ = highlighter.highlight(self.line(index));
        }
        let mut lines = Vec::new();
        for index in start..end {
            let pieces = highlighter.highlight(self.line(index));
            self.layout.push_line(index, pieces, &mut lines);
        }
        Some(HighlightPatch {
            start,
            end,
            lines,
            exact: from == 0,
        })
    }
}

fn line_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            let end = if index > start && text.as_bytes()[index - 1] == b'\r' {
                index - 1
            } else {
                index
            };
            ranges.push(start..end);
            start = index + 1;
        }
    }
    if start < text.len() {
        ranges.push(start..text.len());
    }
    ranges
}

#[must_use]
pub fn render(path: &Path, text: &str, width: usize, style: CodeStyle) -> StyledDoc {
    let mut code = CodeRender::new(path, text.to_owned(), width, style);
    let mut doc = code.plain_doc();
    if let Some(patch) = code.advance(code.source_lines()) {
        let _ = patch.apply(&mut doc);
    }
    doc
}

#[must_use]
pub fn highlight_head(path: &Path, lines: &[String], style: CodeStyle) -> Vec<SLine> {
    let syntax = syntax_for(path, lines.first().map_or("", String::as_str));
    let plain = is_plain_text(syntax);
    let mut highlighter = LineHighlighter::new(syntax, style);
    lines
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let pieces = if plain {
                plain_pieces(text)
            } else {
                highlighter.highlight(text)
            };
            let mut line = SLine::new(index);
            for (style, piece) in pieces {
                line.push(piece, style);
            }
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(path: &str, text: &str, width: usize) -> StyledDoc {
        render(Path::new(path), text, width, CodeStyle::terminal())
    }

    #[test]
    fn syntax_is_found_by_extension_name_and_first_line() {
        assert_eq!(syntax_for(Path::new("main.rs"), "").name, "Rust");
        assert_eq!(syntax_for(Path::new("Makefile"), "").name, "Makefile");
        assert_eq!(syntax_for(Path::new("MAIN.RS"), "").name, "Rust");
        assert_eq!(
            syntax_for(Path::new("run"), "#!/usr/bin/env python3").name,
            "Python"
        );
        assert_eq!(
            syntax_for(Path::new("notes.unknownext"), "hello").name,
            "Plain Text"
        );
    }

    #[test]
    fn gutter_has_the_digits_of_the_last_line_plus_one_and_is_dim() {
        let text: String = (1..=12).map(|n| format!("x{n}\n")).collect();
        let doc = terminal("a.txt", &text, 0);
        assert_eq!(doc.meta.gutter, 3);
        assert_eq!(doc.lines[0].text(), " 1 x1");
        assert_eq!(doc.lines[11].text(), "12 x12");
        assert!(doc.lines[0].spans[0].style.dim);
        assert_eq!(doc.meta.kind, DocKind::Text);
    }

    #[test]
    fn long_lines_wrap_with_the_mark_in_the_gutter_and_keep_their_source_line() {
        let doc = terminal("a.txt", "abcdefgh\nij", 6);
        let texts: Vec<String> = doc.lines.iter().map(SLine::text).collect();
        assert_eq!(texts, ["1 abcd", "↪ efgh", "2 ij"]);
        assert_eq!(
            doc.lines.iter().map(|line| line.source_line).collect::<Vec<_>>(),
            [0, 0, 1]
        );
    }

    #[test]
    fn tabs_expand_to_stops_of_four_after_highlighting() {
        let doc = terminal("Makefile", "all:\n\techo hi\n", 0);
        assert_eq!(doc.lines[1].text(), "2     echo hi");
    }

    #[test]
    fn rust_keywords_strings_and_comments_get_terminal_colors() {
        let doc = terminal("main.rs", "fn main() { let s = \"hi\"; } // done\n", 0);
        let styled: Vec<(String, Option<SColor>)> = doc.lines[0]
            .spans
            .iter()
            .map(|span| (span.text.clone(), span.style.fg))
            .collect();
        assert!(styled.contains(&("fn".to_owned(), Some(SColor::Ansi(5)))));
        assert!(
            styled
                .iter()
                .any(|(text, fg)| text.contains("hi") && *fg == Some(SColor::Ansi(2)))
        );
        assert!(
            styled
                .iter()
                .any(|(text, fg)| text.contains("done") && *fg == Some(SColor::Ansi(8)))
        );
        assert_eq!(doc.meta.kind, DocKind::Code);
    }

    #[test]
    fn named_themes_give_truecolor_and_unknown_names_fall_back_to_terminal() {
        let style = CodeStyle::named("base16-ocean.dark");
        assert!(!style.is_terminal());
        let doc = render(Path::new("main.rs"), "fn main() {}\n", 0, style);
        assert!(
            doc.lines[0]
                .spans
                .iter()
                .any(|span| matches!(span.style.fg, Some(SColor::Rgb(..))))
        );
        assert!(CodeStyle::named("no-such-theme").is_terminal());
        assert!(CodeStyle::named("terminal").is_terminal());
        assert!(is_known_theme("InspiredGitHub"));
        assert!(!is_known_theme("no-such-theme"));
        assert_eq!(theme_names()[0], TERMINAL_THEME);
    }

    #[test]
    fn patches_replace_exactly_the_display_lines_of_their_source_lines() {
        let text = "fn a() {}\nfn b() {}\nfn c() {}\n";
        let mut code = CodeRender::new(Path::new("x.rs"), text.to_owned(), 0, CodeStyle::terminal());
        let mut doc = code.plain_doc();
        assert!(doc.lines.iter().all(|line| line.spans.len() == 2));
        let first = code.advance(2).expect("patch");
        assert_eq!((first.start, first.end), (0, 2));
        assert!(first.apply(&mut doc));
        assert!(doc.lines[0].spans.len() > 2);
        assert_eq!(doc.lines[2].spans.len(), 2);
        let rest = code.advance(10).expect("patch");
        assert!(rest.apply(&mut doc));
        assert!(code.is_done());
        assert!(code.advance(1).is_none());
        assert_eq!(doc, terminal("x.rs", text, 0));
    }

    #[test]
    fn a_window_far_from_the_start_is_approximate_and_near_the_start_exact() {
        let text: String = (0..1000).map(|n| format!("let v{n} = {n};\n")).collect();
        let code = CodeRender::new(Path::new("x.rs"), text, 0, CodeStyle::terminal());
        let near = code.window(10, 5).expect("window");
        assert!(near.exact);
        let far = code.window(900, 30).expect("window");
        assert!(!far.exact);
        assert_eq!((far.start, far.end, far.lines.len()), (900, 930, 30));
        let mut doc = code.plain_doc();
        assert!(far.apply(&mut doc));
    }

    #[test]
    fn plain_text_needs_no_highlighting() {
        let code = CodeRender::new(
            Path::new("a.unknownext"),
            "one\ntwo".to_owned(),
            0,
            CodeStyle::terminal(),
        );
        assert!(code.is_done());
        assert!(code.window(0, 2).is_none());
        assert_eq!(code.plain_doc().plain_text(), "1 one\n2 two");
    }

    #[test]
    fn crlf_and_a_final_newline_do_not_add_lines_or_characters() {
        let doc = terminal("a.txt", "a\r\nb\r\n", 0);
        assert_eq!(doc.plain_text(), "1 a\n2 b");
        assert_eq!(doc.meta.source_lines, 2);
    }

    #[test]
    fn very_long_lines_are_shown_plain() {
        let long = format!("let x = \"{}\";", "a".repeat(MAX_HIGHLIGHT_BYTES));
        let doc = terminal("x.rs", &long, 0);
        assert_eq!(doc.lines[0].spans.len(), 2);
    }

    #[test]
    fn heads_are_highlighted_without_a_gutter() {
        let lines = vec!["fn main() {}".to_owned(), "// end".to_owned()];
        let head = highlight_head(Path::new("main.rs"), &lines, CodeStyle::terminal());
        assert_eq!(head[0].text(), "fn main() {}");
        assert_eq!(head[0].spans[0].style.fg, Some(SColor::Ansi(5)));
        assert_eq!(head[1].source_line, 1);
    }
}
