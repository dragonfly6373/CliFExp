//! Markdown renderer and table of contents.
//!
//! Spec: previews-and-renderers.md §3.

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use unicode_width::UnicodeWidthChar;

use crate::code::{CodeStyle, LineHighlighter, is_plain_text, plain_pieces, syntax_for_token};
use crate::doc::{DocKind, DocMeta, Link, OutlineItem, SColor, SLine, SStyle, StyledDoc};
use crate::text::expand_into;

pub const ACCENT: SColor = SColor::Ansi(4);
pub const BULLET: &str = "• ";
pub const QUOTE_BAR: &str = "│ ";
pub const TASK_DONE: &str = "☑ ";
pub const TASK_OPEN: &str = "☐ ";
pub const CODE_INDENT: &str = "  ";
pub const MIN_COLUMN: usize = 3;
pub const MAX_WORD_COLUMN: usize = 20;
pub const MIN_TEXT_WIDTH: usize = 8;
pub const UNWRAPPED_RULE: usize = 40;
pub const MAX_HIGHLIGHT_LINES: usize = 2000;

const DIM: SStyle = SStyle {
    dim: true,
    ..SStyle::PLAIN
};

#[derive(Debug, Clone)]
struct Atom {
    text: String,
    style: SStyle,
    link: Option<usize>,
    source: usize,
    space: bool,
}

#[derive(Debug, Clone)]
enum Container {
    Quote,
    Item { marker: String, first: bool },
}

#[derive(Debug, Default)]
struct TableBuf {
    aligns: Vec<Alignment>,
    rows: Vec<(usize, bool, Vec<Vec<Atom>>)>,
}

#[derive(Debug, Default, Clone, Copy)]
struct Inline {
    emphasis: usize,
    strong: usize,
    strike: usize,
    heading: Option<HeadingLevel>,
    link: Option<usize>,
    image: bool,
}

struct Renderer {
    width: usize,
    code_style: CodeStyle,
    out: Vec<SLine>,
    outline: Vec<OutlineItem>,
    links: Vec<Link>,
    targets: Vec<String>,
    containers: Vec<Container>,
    lists: Vec<Option<u64>>,
    inline: Inline,
    atoms: Vec<Atom>,
    gap: bool,
    last_source: usize,
    code: Option<(String, usize, String)>,
    table: Option<TableBuf>,
    image_alt: String,
    highlight_budget: usize,
}

#[must_use]
pub fn render(text: &str, width: usize, code_style: CodeStyle) -> StyledDoc {
    let line_starts = line_starts(text);
    layout(
        events(text, &line_starts),
        text.lines().count(),
        width,
        code_style,
        DocKind::Markdown,
    )
}

#[must_use]
pub fn source_outline(text: &str) -> Vec<OutlineItem> {
    let line_starts = line_starts(text);
    outline_of(events(text, &line_starts))
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(index, _)| index + 1));
    starts
}

fn events<'a>(text: &'a str, line_starts: &'a [usize]) -> impl Iterator<Item = (Event<'a>, usize)> + 'a {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    Parser::new_ext(text, options)
        .into_offset_iter()
        .map(move |(event, range)| {
            let line = line_starts
                .partition_point(|start| *start <= range.start)
                .saturating_sub(1);
            (event, line)
        })
}

pub(crate) fn outline_of<'e>(events: impl IntoIterator<Item = (Event<'e>, usize)>) -> Vec<OutlineItem> {
    let mut outline = Vec::new();
    let mut current: Option<(u8, usize, String)> = None;
    for (event, line) in events {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                current = Some((heading_number(level), line, String::new()));
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, _, title)) = &mut current {
                    title.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, _, title)) = &mut current {
                    title.push(' ');
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, line, title)) = current.take() {
                    outline.push(OutlineItem {
                        level,
                        title: title.split_whitespace().collect::<Vec<_>>().join(" "),
                        line,
                    });
                }
            }
            _ => {}
        }
    }
    outline
}

pub(crate) fn layout<'e>(
    events: impl IntoIterator<Item = (Event<'e>, usize)>,
    source_lines: usize,
    width: usize,
    code_style: CodeStyle,
    kind: DocKind,
) -> StyledDoc {
    let mut renderer = Renderer::new(width, code_style);
    for (event, source) in events {
        renderer.event(event, source);
    }
    renderer.finish(source_lines, kind)
}

impl Renderer {
    fn new(width: usize, code_style: CodeStyle) -> Self {
        Self {
            width,
            code_style,
            out: Vec::new(),
            outline: Vec::new(),
            links: Vec::new(),
            targets: Vec::new(),
            containers: Vec::new(),
            lists: Vec::new(),
            inline: Inline::default(),
            atoms: Vec::new(),
            gap: false,
            last_source: 0,
            code: None,
            table: None,
            image_alt: String::new(),
            highlight_budget: MAX_HIGHLIGHT_LINES,
        }
    }

    fn finish(mut self, source_lines: usize, kind: DocKind) -> StyledDoc {
        self.flush_paragraph();
        StyledDoc {
            lines: self.out,
            outline: self.outline,
            pages: Vec::new(),
            links: self.links,
            meta: DocMeta {
                kind,
                title: None,
                wrap_width: self.width,
                source_lines,
                gutter: 0,
            },
        }
    }

    fn style(&self) -> SStyle {
        let mut style = SStyle {
            italic: self.inline.emphasis > 0,
            bold: self.inline.strong > 0,
            strike: self.inline.strike > 0,
            ..SStyle::PLAIN
        };
        match self.inline.heading {
            Some(HeadingLevel::H1) => {
                style.bold = true;
                style.underline = true;
                style.fg = Some(ACCENT);
            }
            Some(HeadingLevel::H2) => {
                style.bold = true;
                style.fg = Some(ACCENT);
            }
            Some(_) => style.bold = true,
            None => {}
        }
        if self.inline.link.is_some() {
            style.underline = true;
            style.fg = Some(ACCENT);
        }
        style
    }

    fn push_text(&mut self, text: &str, style: SStyle, source: usize) {
        let link = self.inline.link;
        let mut word = String::new();
        let mut column = 0;
        for ch in text.chars() {
            if ch == ' ' || ch == '\t' || ch == '\n' {
                if !word.is_empty() {
                    self.atoms
                        .push(atom(std::mem::take(&mut word), style, link, source, false));
                }
                self.atoms.push(atom(" ".to_owned(), style, link, source, true));
            } else {
                let mut piece = String::new();
                expand_into(ch.encode_utf8(&mut [0; 4]), &mut column, &mut piece);
                word.push_str(&piece);
            }
        }
        if !word.is_empty() {
            self.atoms.push(atom(word, style, link, source, false));
        }
    }

    fn event(&mut self, event: Event<'_>, source: usize) {
        if let Some((_, _, body)) = &mut self.code {
            match event {
                Event::Text(text) => {
                    body.push_str(&text);
                    return;
                }
                Event::End(TagEnd::CodeBlock) => {}
                _ => return,
            }
        }
        if self.inline.image {
            match event {
                Event::Text(text) | Event::Code(text) => {
                    self.image_alt.push_str(&text);
                    return;
                }
                Event::End(TagEnd::Image) => {}
                _ => return,
            }
        }
        match event {
            Event::Start(tag) => self.start(tag, source),
            Event::End(tag) => self.end(tag, source),
            Event::Text(text) => {
                let style = self.style();
                self.push_text(&text, style, source);
            }
            Event::Code(text) => {
                let style = SStyle {
                    code: true,
                    fg: Some(SColor::Ansi(3)),
                    ..self.style()
                };
                let link = self.inline.link;
                let mut column = 0;
                let mut body = String::new();
                expand_into(&text, &mut column, &mut body);
                self.atoms.push(atom(body, style, link, source, false));
            }
            Event::InlineHtml(html) | Event::InlineMath(html) | Event::DisplayMath(html) => {
                self.push_text(&html, DIM, source);
            }
            Event::Html(html) => {
                self.flush_paragraph();
                self.block_gap();
                for (index, line) in html.trim_end_matches('\n').lines().enumerate() {
                    let mut atoms = Vec::new();
                    let mut column = 0;
                    let mut body = String::new();
                    expand_into(line, &mut column, &mut body);
                    if !body.is_empty() {
                        atoms.push(atom(body, DIM, None, source + index, false));
                    }
                    self.emit_hard(&atoms, source + index);
                }
            }
            Event::FootnoteReference(label) => {
                let style = SStyle {
                    fg: Some(ACCENT),
                    ..self.style()
                };
                self.atoms
                    .push(atom(format!("[{label}]"), style, None, source, false));
            }
            Event::SoftBreak => {
                let style = self.style();
                self.atoms
                    .push(atom(" ".to_owned(), style, self.inline.link, source, true));
            }
            Event::HardBreak => {
                self.atoms
                    .push(atom("\n".to_owned(), SStyle::PLAIN, None, source, true));
            }
            Event::Rule => {
                self.flush_paragraph();
                self.block_gap();
                let width = if self.width == 0 {
                    UNWRAPPED_RULE
                } else {
                    self.text_width()
                };
                let rule = atom("─".repeat(width), DIM, None, source, false);
                self.emit_hard(&[rule], source);
                self.gap = true;
            }
            Event::TaskListMarker(done) => {
                let mark = if done { TASK_DONE } else { TASK_OPEN };
                self.atoms.push(atom(
                    mark.trim_end().to_owned(),
                    SStyle::PLAIN,
                    None,
                    source,
                    false,
                ));
                self.atoms
                    .push(atom(" ".to_owned(), SStyle::PLAIN, None, source, true));
            }
        }
    }

    fn start(&mut self, tag: Tag<'_>, source: usize) {
        match tag {
            Tag::Paragraph => {
                self.flush_paragraph();
                self.block_gap();
            }
            Tag::Heading { level, .. } => {
                self.flush_paragraph();
                self.block_gap();
                self.inline.heading = Some(level);
            }
            Tag::BlockQuote(_) => {
                self.flush_paragraph();
                self.block_gap();
                self.containers.push(Container::Quote);
            }
            Tag::CodeBlock(kind) => {
                self.flush_paragraph();
                self.block_gap();
                let (lang, first) = match kind {
                    CodeBlockKind::Fenced(info) => (
                        info.split_whitespace().next().unwrap_or_default().to_owned(),
                        source + 1,
                    ),
                    CodeBlockKind::Indented => (String::new(), source),
                };
                self.code = Some((lang, first, String::new()));
            }
            Tag::HtmlBlock => {
                self.flush_paragraph();
            }
            Tag::List(start) => {
                self.flush_paragraph();
                if !matches!(self.containers.last(), Some(Container::Item { .. })) {
                    self.block_gap();
                }
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush_paragraph();
                if self.gap {
                    self.emit_blank(source);
                    self.gap = false;
                }
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}. ");
                        *number += 1;
                        marker
                    }
                    _ => BULLET.to_owned(),
                };
                self.containers.push(Container::Item { marker, first: true });
            }
            Tag::FootnoteDefinition(label) => {
                self.flush_paragraph();
                self.block_gap();
                self.containers.push(Container::Item {
                    marker: format!("[{label}] "),
                    first: true,
                });
            }
            Tag::Table(aligns) => {
                self.flush_paragraph();
                self.block_gap();
                self.table = Some(TableBuf {
                    aligns,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {
                let head = matches!(tag, Tag::TableHead);
                if let Some(table) = &mut self.table {
                    table.rows.push((source, head, Vec::new()));
                }
                if head {
                    self.inline.strong += 1;
                }
            }
            Tag::TableCell => self.atoms.clear(),
            Tag::Emphasis => self.inline.emphasis += 1,
            Tag::Strong => self.inline.strong += 1,
            Tag::Strikethrough => self.inline.strike += 1,
            Tag::Link { dest_url, .. } => {
                self.targets.push(dest_url.into_string());
                self.inline.link = Some(self.targets.len() - 1);
            }
            Tag::Image { .. } => {
                self.inline.image = true;
                self.image_alt.clear();
            }
            Tag::Superscript
            | Tag::Subscript
            | Tag::MetadataBlock(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition => {}
        }
    }

    fn end(&mut self, tag: TagEnd, source: usize) {
        match tag {
            TagEnd::Paragraph => {
                self.flush_paragraph();
                self.gap = true;
            }
            TagEnd::Heading(level) => {
                let line = self.out.len();
                let title: String = self.atoms.iter().map(|atom| atom.text.as_str()).collect();
                self.flush_paragraph();
                self.inline.heading = None;
                self.outline.push(OutlineItem {
                    level: heading_number(level),
                    title: title.trim().to_owned(),
                    line,
                });
                self.gap = true;
            }
            TagEnd::BlockQuote(_) => {
                self.flush_paragraph();
                self.containers.pop();
                self.gap = true;
            }
            TagEnd::CodeBlock => {
                if let Some((lang, first, body)) = self.code.take() {
                    self.emit_code(&lang, first, &body);
                }
                self.gap = true;
            }
            TagEnd::HtmlBlock => self.gap = true,
            TagEnd::List(_) => {
                self.flush_paragraph();
                self.lists.pop();
                if !matches!(self.containers.last(), Some(Container::Item { .. })) {
                    self.gap = true;
                }
            }
            TagEnd::Item | TagEnd::FootnoteDefinition => {
                self.flush_paragraph();
                if let Some(Container::Item { first: true, .. }) = self.containers.last() {
                    self.emit_hard(&[], source);
                }
                self.containers.pop();
                if matches!(tag, TagEnd::FootnoteDefinition) {
                    self.gap = true;
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.emit_table(&table);
                }
                self.gap = true;
            }
            TagEnd::TableHead => {
                self.inline.strong = self.inline.strong.saturating_sub(1);
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.atoms);
                if let Some((_, _, cells)) = self.table.as_mut().and_then(|table| table.rows.last_mut()) {
                    cells.push(cell);
                }
            }
            TagEnd::Emphasis => self.inline.emphasis = self.inline.emphasis.saturating_sub(1),
            TagEnd::Strong => self.inline.strong = self.inline.strong.saturating_sub(1),
            TagEnd::Strikethrough => self.inline.strike = self.inline.strike.saturating_sub(1),
            TagEnd::Link => self.inline.link = None,
            TagEnd::Image => {
                self.inline.image = false;
                let alt = std::mem::take(&mut self.image_alt);
                let style = SStyle { italic: true, ..DIM };
                self.atoms
                    .push(atom(format!("[image: {alt}]"), style, None, source, false));
            }
            TagEnd::TableRow
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::MetadataBlock(_)
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition => {}
        }
    }

    fn block_gap(&mut self) {
        let item_start = matches!(self.containers.last(), Some(Container::Item { first: true, .. }));
        if self.gap && !item_start && !self.out.is_empty() {
            let source = self.last_source;
            self.emit_blank(source);
        }
        self.gap = false;
    }

    fn prefix_width(&self) -> usize {
        self.containers
            .iter()
            .map(|container| match container {
                Container::Quote => QUOTE_BAR.chars().count(),
                Container::Item { marker, .. } => text_width(marker),
            })
            .sum()
    }

    fn text_width(&self) -> usize {
        self.width.saturating_sub(self.prefix_width()).max(MIN_TEXT_WIDTH)
    }

    fn line_with_prefix(&mut self, source: usize, consume: bool) -> SLine {
        let source = source.max(self.last_source);
        self.last_source = source;
        let mut line = SLine::new(source);
        for container in &mut self.containers {
            match container {
                Container::Quote => line.push(QUOTE_BAR, DIM),
                Container::Item { marker, first } => {
                    if *first && consume {
                        line.push(marker.as_str(), SStyle::PLAIN);
                        *first = false;
                    } else {
                        line.push(" ".repeat(text_width(marker)), SStyle::PLAIN);
                    }
                }
            }
        }
        line
    }

    fn emit_blank(&mut self, source: usize) {
        let mut line = self.line_with_prefix(source, false);
        let trimmed: Vec<_> = line
            .spans
            .iter()
            .filter(|span| !span.text.trim().is_empty())
            .cloned()
            .collect();
        line.spans = trimmed;
        if let Some(last) = line.spans.last_mut() {
            last.text = last.text.trim_end().to_owned();
        }
        self.out.push(line);
    }

    fn emit_hard(&mut self, atoms: &[Atom], source: usize) {
        let mut line = self.line_with_prefix(source, true);
        let column = line.width();
        self.push_atoms(&mut line, column, atoms);
        self.out.push(line);
    }

    fn push_atoms(&mut self, line: &mut SLine, start: usize, atoms: &[Atom]) {
        let mut column = start;
        let index = self.out.len();
        for piece in atoms {
            let width = text_width(&piece.text);
            if let Some(target) = piece.link {
                match self.links.last_mut() {
                    Some(link)
                        if link.line == index
                            && link.end == column
                            && self.targets[target] == link.target =>
                    {
                        link.end = column + width;
                    }
                    _ => self.links.push(Link {
                        line: index,
                        start: column,
                        end: column + width,
                        target: self.targets[target].clone(),
                    }),
                }
            }
            line.push(piece.text.as_str(), piece.style);
            column += width;
        }
    }

    fn flush_paragraph(&mut self) {
        if self.atoms.is_empty() || self.table.is_some() {
            return;
        }
        let atoms = std::mem::take(&mut self.atoms);
        let limit = if self.width == 0 { 0 } else { self.text_width() };
        for line_atoms in wrap(&atoms, limit) {
            let source = line_atoms.first().map_or(self.last_source, |atom| atom.source);
            self.emit_hard(&line_atoms, source);
        }
    }

    fn emit_code(&mut self, lang: &str, first: usize, body: &str) {
        let syntax = syntax_for_token(lang);
        let plain = lang.is_empty() || is_plain_text(syntax) || self.highlight_budget == 0;
        if !plain {
            self.highlight_budget = self.highlight_budget.saturating_sub(body.lines().count());
        }
        let mut highlighter = LineHighlighter::new(syntax, self.code_style);
        let limit = if self.width == 0 {
            0
        } else {
            self.text_width().saturating_sub(CODE_INDENT.len()).max(1)
        };
        for (index, raw) in body.trim_end_matches('\n').split('\n').enumerate() {
            let raw = raw.trim_end_matches('\r');
            let pieces = if plain {
                plain_pieces(raw)
            } else {
                highlighter.highlight(raw)
            };
            let source = first + index;
            let atoms: Vec<Atom> = pieces
                .into_iter()
                .map(|(style, text)| atom(text, SStyle { code: true, ..style }, None, source, false))
                .collect();
            for chunk in split_cells(&atoms, limit) {
                let mut line = vec![atom(CODE_INDENT.to_owned(), SStyle::PLAIN, None, source, true)];
                line.extend(chunk);
                self.emit_hard(&line, source);
            }
        }
    }

    fn emit_table(&mut self, table: &TableBuf) {
        let columns = table
            .rows
            .iter()
            .map(|(_, _, cells)| cells.len())
            .max()
            .unwrap_or(0)
            .max(table.aligns.len());
        if columns == 0 {
            return;
        }
        let mut natural = vec![1; columns];
        let mut minimum = vec![1; columns];
        for (_, _, cells) in &table.rows {
            for (index, cell) in cells.iter().enumerate() {
                natural[index] = natural[index].max(atoms_width(cell));
                let longest = longest_word(cell);
                minimum[index] = minimum[index].max(longest.min(MAX_WORD_COLUMN));
            }
        }
        let widths = if self.width == 0 {
            natural
        } else {
            let frame = 3 * columns + 1;
            fit_columns(&natural, &minimum, self.text_width().saturating_sub(frame))
        };
        let source = table.rows.first().map_or(self.last_source, |row| row.0);
        self.emit_border(&widths, ('┌', '┬', '┐'), source);
        let mut after_head = false;
        for (row_source, head, cells) in &table.rows {
            if after_head && !*head {
                self.emit_border(&widths, ('├', '┼', '┤'), *row_source);
            }
            after_head = *head;
            let wrapped: Vec<Vec<Vec<Atom>>> = (0..columns)
                .map(|index| {
                    let cell = cells.get(index).map_or(&[][..], Vec::as_slice);
                    wrap(cell, widths[index])
                })
                .collect();
            let height = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);
            for row in 0..height {
                let mut atoms = vec![atom("│".to_owned(), DIM, None, *row_source, false)];
                for (index, lines) in wrapped.iter().enumerate() {
                    let content = lines.get(row).cloned().unwrap_or_default();
                    let used = atoms_width(&content);
                    let pad = widths[index].saturating_sub(used);
                    let (left, right) = match table.aligns.get(index) {
                        Some(Alignment::Right) => (pad, 0),
                        Some(Alignment::Center) => (pad / 2, pad - pad / 2),
                        _ => (0, pad),
                    };
                    atoms.push(atom(" ".repeat(left + 1), SStyle::PLAIN, None, *row_source, true));
                    atoms.extend(content);
                    atoms.push(atom(
                        " ".repeat(right + 1),
                        SStyle::PLAIN,
                        None,
                        *row_source,
                        true,
                    ));
                    atoms.push(atom("│".to_owned(), DIM, None, *row_source, false));
                }
                self.emit_hard(&atoms, *row_source);
            }
        }
        let last = table.rows.last().map_or(source, |row| row.0);
        self.emit_border(&widths, ('└', '┴', '┘'), last);
    }

    fn emit_border(&mut self, widths: &[usize], (left, middle, right): (char, char, char), source: usize) {
        let mut text = String::new();
        text.push(left);
        for (index, width) in widths.iter().enumerate() {
            if index > 0 {
                text.push(middle);
            }
            text.extend(std::iter::repeat_n('─', width + 2));
        }
        text.push(right);
        self.emit_hard(&[atom(text, DIM, None, source, false)], source);
    }
}

fn atom(text: String, style: SStyle, link: Option<usize>, source: usize, space: bool) -> Atom {
    Atom {
        text,
        style,
        link,
        source,
        space,
    }
}

const fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn text_width(text: &str) -> usize {
    text.chars().map(|ch| ch.width().unwrap_or(0)).sum()
}

fn atoms_width(atoms: &[Atom]) -> usize {
    atoms.iter().map(|atom| text_width(&atom.text)).sum()
}

fn longest_word(atoms: &[Atom]) -> usize {
    let mut longest = 0;
    let mut word = 0;
    for piece in atoms {
        if piece.space {
            word = 0;
        } else {
            word += text_width(&piece.text);
            longest = longest.max(word);
        }
    }
    longest
}

fn fit_columns(natural: &[usize], minimum: &[usize], available: usize) -> Vec<usize> {
    let total: usize = natural.iter().sum();
    if total <= available {
        return natural.to_vec();
    }
    let mut fixed = vec![false; natural.len()];
    let mut remaining = available;
    loop {
        let open = fixed.iter().filter(|done| !**done).count();
        if open == 0 {
            break;
        }
        let share = remaining / open;
        let fits: Vec<usize> = (0..natural.len())
            .filter(|index| !fixed[*index] && natural[*index] <= share)
            .collect();
        if fits.is_empty() {
            break;
        }
        for index in fits {
            fixed[index] = true;
            remaining -= natural[index];
        }
    }
    let open_total: usize = (0..natural.len())
        .filter(|index| !fixed[*index])
        .map(|index| natural[index])
        .sum();
    let mut widths: Vec<usize> = (0..natural.len())
        .map(|index| {
            if fixed[index] {
                natural[index]
            } else {
                (natural[index] * remaining / open_total.max(1))
                    .max(minimum[index])
                    .max(1)
            }
        })
        .collect();
    for floor in [minimum.to_vec(), vec![MIN_COLUMN; minimum.len()]] {
        while widths.iter().sum::<usize>() > available {
            let Some((index, _)) = widths
                .iter()
                .enumerate()
                .filter(|(index, width)| **width > floor[*index].max(1))
                .max_by_key(|(_, width)| **width)
            else {
                break;
            };
            widths[index] -= 1;
        }
    }
    widths
}

fn wrap(atoms: &[Atom], limit: usize) -> Vec<Vec<Atom>> {
    let mut lines: Vec<Vec<Atom>> = Vec::new();
    let mut line: Vec<Atom> = Vec::new();
    let mut used = 0;
    let mut words: Vec<Vec<&Atom>> = Vec::new();
    let mut current: Vec<&Atom> = Vec::new();
    for piece in atoms {
        if piece.space {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            words.push(vec![piece]);
        } else {
            current.push(piece);
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    for word in words {
        let first = word[0];
        if first.space {
            if first.text == "\n" {
                trim_trailing_space(&mut line);
                lines.push(std::mem::take(&mut line));
                used = 0;
            } else if used > 0 && (limit == 0 || used < limit) {
                line.push(first.clone());
                used += 1;
            }
            continue;
        }
        let width: usize = word.iter().map(|atom| text_width(&atom.text)).sum();
        if limit > 0 && used > 0 && used + width > limit {
            trim_trailing_space(&mut line);
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        if limit > 0 && width > limit {
            let owned: Vec<Atom> = word.into_iter().cloned().collect();
            let mut chunks = split_cells(&owned, limit).into_iter().peekable();
            while let Some(chunk) = chunks.next() {
                used += atoms_width(&chunk);
                line.extend(chunk);
                if chunks.peek().is_some() {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
            }
            continue;
        }
        used += width;
        line.extend(word.into_iter().cloned());
    }
    trim_trailing_space(&mut line);
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

fn trim_trailing_space(line: &mut Vec<Atom>) {
    while line.last().is_some_and(|atom| atom.space) {
        line.pop();
    }
}

fn split_cells(atoms: &[Atom], limit: usize) -> Vec<Vec<Atom>> {
    let mut lines = vec![Vec::new()];
    if limit == 0 {
        lines[0] = atoms.to_vec();
        return lines;
    }
    let mut used = 0;
    for piece in atoms {
        let mut chunk = String::new();
        for ch in piece.text.chars() {
            let cells = ch.width().unwrap_or(0);
            if used + cells > limit && used > 0 {
                if !chunk.is_empty() {
                    let mut part = piece.clone();
                    part.text = std::mem::take(&mut chunk);
                    if let Some(line) = lines.last_mut() {
                        line.push(part);
                    }
                }
                lines.push(Vec::new());
                used = 0;
            }
            chunk.push(ch);
            used += cells;
        }
        if !chunk.is_empty() {
            let mut part = piece.clone();
            part.text = chunk;
            if let Some(line) = lines.last_mut() {
                line.push(part);
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(text: &str, width: usize) -> StyledDoc {
        render(text, width, CodeStyle::terminal())
    }

    fn texts(doc: &StyledDoc) -> Vec<String> {
        doc.lines.iter().map(SLine::text).collect()
    }

    #[test]
    fn headings_are_styled_by_level_and_fill_the_outline() {
        let doc = md("# One\n\n## Two\n\n### Three\n", 40);
        assert_eq!(texts(&doc), ["One", "", "Two", "", "Three"]);
        let h1 = doc.lines[0].spans[0].style;
        assert!(h1.bold && h1.underline && h1.fg == Some(ACCENT));
        let h2 = doc.lines[2].spans[0].style;
        assert!(h2.bold && !h2.underline && h2.fg == Some(ACCENT));
        let h3 = doc.lines[4].spans[0].style;
        assert!(h3.bold && h3.fg.is_none());
        let outline: Vec<(u8, &str, usize)> = doc
            .outline
            .iter()
            .map(|item| (item.level, item.title.as_str(), item.line))
            .collect();
        assert_eq!(outline, [(1, "One", 0), (2, "Two", 2), (3, "Three", 4)]);
        assert_eq!(doc.meta.kind, DocKind::Markdown);
    }

    #[test]
    fn paragraphs_word_wrap_and_keep_inline_styles() {
        let doc = md("Some *soft* and **bold** words with `code` that wrap here.", 20);
        assert_eq!(
            texts(&doc),
            ["Some soft and bold", "words with code that", "wrap here."]
        );
        let style_of = |word: &str| {
            doc.lines
                .iter()
                .flat_map(|line| &line.spans)
                .find(|span| span.text == word)
                .map(|span| span.style)
                .expect("span")
        };
        assert!(style_of("soft").italic);
        assert!(style_of("bold").bold);
        assert!(style_of("code").code);
    }

    #[test]
    fn lists_nest_with_bullets_numbers_and_tasks() {
        let doc = md("- a\n  - b\n- [x] done\n- [ ] open\n\n1. one\n2. two\n", 40);
        assert_eq!(
            texts(&doc),
            ["• a", "  • b", "• ☑ done", "• ☐ open", "", "1. one", "2. two"]
        );
    }

    #[test]
    fn long_list_items_hang_under_their_marker() {
        let doc = md("- alpha beta gamma delta\n", 12);
        assert_eq!(texts(&doc), ["• alpha beta", "  gamma", "  delta"]);
    }

    #[test]
    fn quotes_get_a_bar_and_rules_fill_the_width() {
        let doc = md("> quoted text\n> more\n\n---\n", 10);
        assert_eq!(texts(&doc), ["│ quoted", "│ text", "│ more", "", "──────────"]);
    }

    #[test]
    fn code_fences_are_highlighted_indented_and_keep_their_source_lines() {
        let doc = md("text\n\n```rust\nfn main() {}\n```\n", 40);
        assert_eq!(texts(&doc), ["text", "", "  fn main() {}"]);
        let fence = &doc.lines[2];
        assert_eq!(fence.source_line, 3);
        assert!(
            fence
                .spans
                .iter()
                .any(|span| span.style.fg == Some(SColor::Ansi(5)))
        );
        assert!(fence.spans.iter().skip(1).all(|span| span.style.code));
    }

    #[test]
    fn links_are_underlined_and_collected_with_their_columns() {
        let doc = md("See [the docs](https://example.com/docs) now.", 40);
        assert_eq!(texts(&doc), ["See the docs now."]);
        assert_eq!(
            doc.links,
            [Link {
                line: 0,
                start: 4,
                end: 12,
                target: "https://example.com/docs".to_owned(),
            }]
        );
    }

    #[test]
    fn images_become_placeholders_and_footnotes_hang() {
        let doc = md("![a cat](cat.png) and a note[^n].\n\n[^n]: The note.\n", 40);
        assert_eq!(
            texts(&doc),
            ["[image: a cat] and a note[n].", "", "[n] The note."]
        );
    }

    #[test]
    fn strikethrough_sets_the_strike_style() {
        let doc = md("~~gone~~", 20);
        assert!(doc.lines[0].spans[0].style.strike);
    }

    #[test]
    fn tables_fit_the_width_shrinking_columns_and_wrapping_cells() {
        let text = "| Name | Description |\n|:-----|------------:|\n| a | short |\n| b | a much longer description |\n";
        let wide = md(text, 60);
        assert_eq!(
            texts(&wide),
            [
                "┌──────┬───────────────────────────┐",
                "│ Name │               Description │",
                "├──────┼───────────────────────────┤",
                "│ a    │                     short │",
                "│ b    │ a much longer description │",
                "└──────┴───────────────────────────┘",
            ]
        );
        let narrow = md(text, 24);
        assert!(
            narrow.lines.iter().all(|line| line.width() <= 24),
            "{:?}",
            texts(&narrow)
        );
        assert!(narrow.lines.len() > wide.lines.len());
        assert!(wide.lines[1].spans.iter().any(|span| span.style.bold));
    }

    #[test]
    fn source_lines_never_go_backwards() {
        let doc = md("# T\n\npara\n\n| a |\n|---|\n| b |\n\n> q\n\n- x\n", 30);
        let sources: Vec<usize> = doc.lines.iter().map(|line| line.source_line).collect();
        assert!(sources.windows(2).all(|pair| pair[0] <= pair[1]), "{sources:?}");
        assert_eq!(doc.lines[0].source_line, 0);
        assert_eq!(doc.meta.source_lines, 11);
    }

    #[test]
    fn unwrapped_width_keeps_long_lines() {
        let doc = md("a long paragraph that is not wrapped\n", 0);
        assert_eq!(texts(&doc), ["a long paragraph that is not wrapped"]);
    }

    #[test]
    fn code_fences_past_the_highlight_budget_stay_plain() {
        let fence = "```rust\nlet x = 1;\n```\n\n";
        let doc = md(&fence.repeat(MAX_HIGHLIGHT_LINES + 1), 40);
        let colored = |line: &SLine| line.spans.iter().any(|span| span.style.fg.is_some());
        let code: Vec<&SLine> = doc
            .lines
            .iter()
            .filter(|line| line.spans.iter().any(|span| span.style.code))
            .collect();
        assert!(colored(code[0]));
        assert!(!colored(code[code.len() - 1]));
    }

    #[test]
    fn source_outline_keeps_source_lines_and_titles() {
        let outline = source_outline("intro\n\n# One `code`\n\ntext\n\nTwo\n---\n");
        let items: Vec<(u8, &str, usize)> = outline
            .iter()
            .map(|item| (item.level, item.title.as_str(), item.line))
            .collect();
        assert_eq!(items, [(1, "One code", 2), (2, "Two", 6)]);
    }

    #[test]
    fn html_blocks_are_shown_dim() {
        let doc = md("<div>\nhi\n</div>\n", 40);
        assert_eq!(texts(&doc), ["<div>", "hi", "</div>"]);
        assert!(doc.lines[0].spans[0].style.dim);
    }
}
