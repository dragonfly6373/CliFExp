//! HTML renderer: html5ever tokens translated into the Markdown layout events.
//!
//! Spec: previews-and-renderers.md §3.

use std::cell::RefCell;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, Tag as HtmlTag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Tag, TagEnd};

use crate::code::CodeStyle;
use crate::doc::OutlineItem;
use crate::doc::{DocKind, StyledDoc};
use crate::markdown::{layout, outline_of};

type Item = (Event<'static>, usize);

const SKIPPED: &[&str] = &[
    "script", "style", "title", "template", "svg", "math", "iframe", "object", "select", "textarea", "head",
];
const BLOCKS: &[&str] = &[
    "p",
    "div",
    "section",
    "article",
    "main",
    "header",
    "footer",
    "nav",
    "aside",
    "figure",
    "figcaption",
    "address",
    "details",
    "summary",
    "form",
    "fieldset",
    "legend",
    "center",
    "hgroup",
    "dl",
    "dt",
    "dd",
    "body",
    "html",
    "caption",
    "noscript",
    "search",
    "menu",
];

#[must_use]
pub fn render(text: &str, width: usize, code_style: CodeStyle) -> StyledDoc {
    layout(
        events(text),
        text.lines().count(),
        width,
        code_style,
        DocKind::Html,
    )
}

#[must_use]
pub fn source_outline(text: &str) -> Vec<OutlineItem> {
    outline_of(events(text))
}

#[must_use]
pub fn events(text: &str) -> Vec<(Event<'static>, usize)> {
    let sink = Sink(RefCell::new(Translator::default()));
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(text));
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.0.into_inner().finish()
}

struct Sink(RefCell<Translator>);

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, line_number: u64) -> TokenSinkResult<()> {
        let line = usize::try_from(line_number.saturating_sub(1)).unwrap_or(usize::MAX);
        self.0.borrow_mut().token(token, line)
    }
}

#[derive(Default)]
struct Pre {
    line: usize,
    lang: String,
    body: String,
}

#[derive(Default)]
struct Row {
    line: usize,
    head: bool,
    only_th: bool,
    cells: usize,
    events: Vec<Item>,
}

struct List {
    ordered: bool,
    item: bool,
    blocks: bool,
}

#[derive(Default)]
struct Translator {
    out: Vec<Item>,
    skip: Option<(String, usize)>,
    para: bool,
    space: bool,
    heading: Option<HeadingLevel>,
    pre: Option<Pre>,
    code: Option<String>,
    link: bool,
    quotes: usize,
    lists: Vec<List>,
    table: usize,
    thead: bool,
    row: Option<Row>,
    cell: bool,
}

impl Translator {
    fn token(&mut self, token: Token, line: usize) -> TokenSinkResult<()> {
        match token {
            Token::TagToken(tag) => return self.tag(&tag, line),
            Token::CharacterTokens(text) => self.text(&text, line),
            Token::DoctypeToken(_)
            | Token::CommentToken(_)
            | Token::NullCharacterToken
            | Token::EOFToken
            | Token::ParseError(_) => {}
        }
        TokenSinkResult::Continue
    }

    fn finish(mut self) -> Vec<Item> {
        let line = self.out.last().map_or(0, |item| item.1);
        self.close_table(line);
        self.close_block(line);
        while !self.lists.is_empty() {
            self.close_list(line);
        }
        while self.quotes > 0 {
            self.quotes -= 1;
            self.emit(Event::End(TagEnd::BlockQuote(None)), line);
        }
        self.out
    }

    fn emit(&mut self, event: Event<'static>, line: usize) {
        match &mut self.row {
            Some(row) => row.events.push((event, line)),
            None => self.out.push((event, line)),
        }
    }

    fn tag(&mut self, tag: &HtmlTag, line: usize) -> TokenSinkResult<()> {
        let name: &str = &tag.name;
        let start = tag.kind == TagKind::StartTag;
        if let Some((skipped, depth)) = &mut self.skip {
            if name == skipped.as_str() {
                if start && !tag.self_closing {
                    *depth += 1;
                } else if !start {
                    *depth -= 1;
                    if *depth == 0 {
                        self.skip = None;
                    }
                }
            }
            return TokenSinkResult::Continue;
        }
        if let Some(pre) = &mut self.pre {
            match (name, start) {
                ("pre", false) => self.close_pre(line),
                ("code", true) if pre.lang.is_empty() => pre.lang = language(tag),
                ("br", true) => pre.body.push('\n'),
                _ => {}
            }
            return TokenSinkResult::Continue;
        }
        if start && SKIPPED.contains(&name) {
            let raw = match name {
                "script" => Some(RawKind::ScriptData),
                "style" | "iframe" => Some(RawKind::Rawtext),
                "title" | "textarea" => Some(RawKind::Rcdata),
                _ => None,
            };
            if name != "head" && (raw.is_some() || !tag.self_closing) {
                self.skip = Some((name.to_owned(), 1));
            }
            return raw.map_or(TokenSinkResult::Continue, TokenSinkResult::RawData);
        }
        if start {
            self.start(name, tag, line);
        } else {
            self.end(name, line);
        }
        TokenSinkResult::Continue
    }

    fn start(&mut self, name: &str, tag: &HtmlTag, line: usize) {
        if self.table > 0 && self.table_start(name, line) {
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if self.cell {
                    return self.emit(Event::Start(Tag::Strong), line);
                }
                self.close_block(line);
                self.mark_item_block();
                let level = heading(name);
                self.heading = Some(level);
                self.space = true;
                self.emit(
                    Event::Start(Tag::Heading {
                        level,
                        id: None,
                        classes: Vec::new(),
                        attrs: Vec::new(),
                    }),
                    line,
                );
            }
            "ul" | "ol" if !self.cell => {
                self.close_block(line);
                if let Some(list) = self.lists.last_mut() {
                    list.blocks = true;
                }
                let start = (name == "ol").then(|| {
                    attr(tag, "start")
                        .and_then(|value| value.trim().parse::<u64>().ok())
                        .unwrap_or(1)
                });
                self.lists.push(List {
                    ordered: name == "ol",
                    item: false,
                    blocks: false,
                });
                self.emit(Event::Start(Tag::List(start)), line);
            }
            "li" if !self.cell && !self.lists.is_empty() => {
                self.close_block(line);
                self.close_item(line);
                if let Some(list) = self.lists.last_mut() {
                    list.item = true;
                    list.blocks = false;
                }
                self.space = true;
                self.emit(Event::Start(Tag::Item), line);
            }
            "blockquote" if !self.cell => {
                self.close_block(line);
                self.mark_item_block();
                self.quotes += 1;
                self.emit(Event::Start(Tag::BlockQuote(None::<BlockQuoteKind>)), line);
            }
            "pre" => {
                if self.cell {
                    return;
                }
                self.close_block(line);
                self.mark_item_block();
                self.pre = Some(Pre {
                    line,
                    ..Pre::default()
                });
            }
            "hr" if !self.cell => {
                self.close_block(line);
                self.mark_item_block();
                self.emit(Event::Rule, line);
            }
            "br" => {
                if self.cell {
                    self.text(" ", line);
                } else if self.para || self.heading.is_some() || self.in_item() {
                    self.emit(Event::HardBreak, line);
                    self.space = true;
                }
            }
            "table" => {
                self.close_block(line);
                self.mark_item_block();
                self.table = 1;
                self.thead = false;
                self.emit(Event::Start(Tag::Table(Vec::new())), line);
            }
            "a" => {
                if let Some(href) = attr(tag, "href") {
                    self.open_inline(line);
                    if self.link {
                        self.emit(Event::End(TagEnd::Link), line);
                    }
                    self.link = true;
                    self.emit(
                        Event::Start(Tag::Link {
                            link_type: LinkType::Inline,
                            dest_url: CowStr::from(href.trim().to_owned()),
                            title: CowStr::from(""),
                            id: CowStr::from(""),
                        }),
                        line,
                    );
                }
            }
            "img" => {
                let alt = attr(tag, "alt").unwrap_or_default();
                self.open_inline(line);
                self.emit(
                    Event::Start(Tag::Image {
                        link_type: LinkType::Inline,
                        dest_url: CowStr::from(attr(tag, "src").unwrap_or_default()),
                        title: CowStr::from(""),
                        id: CowStr::from(""),
                    }),
                    line,
                );
                self.emit(Event::Text(CowStr::from(collapse(&alt))), line);
                self.emit(Event::End(TagEnd::Image), line);
                self.space = false;
            }
            "b" | "strong" => self.emit(Event::Start(Tag::Strong), line),
            "i" | "em" | "cite" | "var" | "dfn" => self.emit(Event::Start(Tag::Emphasis), line),
            "s" | "del" | "strike" => self.emit(Event::Start(Tag::Strikethrough), line),
            "code" | "kbd" | "samp" | "tt" => {
                if self.code.is_none() {
                    self.code = Some(String::new());
                }
            }
            _ if BLOCKS.contains(&name) => {
                if name == "dt" && !self.cell {
                    self.close_block(line);
                    self.open_inline(line);
                    self.emit(Event::Start(Tag::Strong), line);
                    return;
                }
                if self.cell {
                    self.text(" ", line);
                } else {
                    self.close_block(line);
                    self.mark_item_block();
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, name: &str, line: usize) {
        if self.table > 0 && self.table_end(name, line) {
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if self.cell {
                    self.emit(Event::End(TagEnd::Strong), line);
                } else {
                    self.close_block(line);
                }
            }
            "ul" | "ol" if !self.cell => {
                if self.lists.is_empty() {
                    return;
                }
                self.close_block(line);
                self.close_list(line);
            }
            "li" if !self.cell => {
                self.close_block(line);
                self.close_item(line);
            }
            "blockquote" if !self.cell => {
                if self.quotes == 0 {
                    return;
                }
                self.close_block(line);
                self.quotes -= 1;
                self.emit(Event::End(TagEnd::BlockQuote(None)), line);
            }
            "a" => {
                if self.link {
                    self.link = false;
                    self.emit(Event::End(TagEnd::Link), line);
                }
            }
            "b" | "strong" => self.emit(Event::End(TagEnd::Strong), line),
            "i" | "em" | "cite" | "var" | "dfn" => self.emit(Event::End(TagEnd::Emphasis), line),
            "s" | "del" | "strike" => self.emit(Event::End(TagEnd::Strikethrough), line),
            "code" | "kbd" | "samp" | "tt" => {
                if let Some(code) = self.code.take() {
                    let code = collapse(&code);
                    if !code.trim().is_empty() {
                        self.open_inline(line);
                        self.emit(Event::Code(CowStr::from(code.trim().to_owned())), line);
                        self.space = false;
                    }
                }
            }
            _ if BLOCKS.contains(&name) => {
                if name == "dt" && !self.cell {
                    self.emit(Event::End(TagEnd::Strong), line);
                }
                if self.cell {
                    self.text(" ", line);
                } else {
                    self.close_block(line);
                }
            }
            _ => {}
        }
    }

    fn table_start(&mut self, name: &str, line: usize) -> bool {
        match name {
            "table" => {
                self.table += 1;
                self.text(" ", line);
            }
            _ if self.table > 1 => match name {
                "td" | "th" | "tr" => self.text(" ", line),
                _ => return false,
            },
            "thead" => self.thead = true,
            "tbody" | "tfoot" => {
                self.close_row(line);
                self.thead = false;
            }
            "tr" => {
                self.close_row(line);
                self.row = Some(Row {
                    line,
                    head: self.thead,
                    only_th: true,
                    ..Row::default()
                });
            }
            "td" | "th" => {
                self.close_cell(line);
                if self.row.is_none() {
                    self.row = Some(Row {
                        line,
                        head: self.thead,
                        only_th: true,
                        ..Row::default()
                    });
                }
                if let Some(row) = &mut self.row {
                    row.only_th &= name == "th";
                    row.cells += 1;
                }
                self.cell = true;
                self.space = true;
                self.emit(Event::Start(Tag::TableCell), line);
            }
            "caption" | "colgroup" | "col" => {}
            _ => return !self.cell,
        }
        true
    }

    fn table_end(&mut self, name: &str, line: usize) -> bool {
        match name {
            "table" => {
                if self.table > 1 {
                    self.table -= 1;
                    self.text(" ", line);
                } else {
                    self.close_table(line);
                }
            }
            _ if self.table > 1 => return false,
            "thead" => {
                self.close_row(line);
                self.thead = false;
            }
            "tr" => self.close_row(line),
            "td" | "th" => self.close_cell(line),
            "tbody" | "tfoot" | "caption" | "colgroup" => {}
            _ => return !self.cell,
        }
        true
    }

    fn close_table(&mut self, line: usize) {
        if self.table == 0 {
            return;
        }
        self.close_row(line);
        self.table = 0;
        self.thead = false;
        self.emit(Event::End(TagEnd::Table), line);
    }

    fn close_cell(&mut self, line: usize) {
        if self.cell {
            self.close_code(line);
            if self.link {
                self.link = false;
                self.emit(Event::End(TagEnd::Link), line);
            }
            self.cell = false;
            self.emit(Event::End(TagEnd::TableCell), line);
        }
    }

    fn close_row(&mut self, line: usize) {
        self.close_cell(line);
        let Some(row) = self.row.take() else {
            return;
        };
        if row.cells == 0 {
            return;
        }
        let first = !self
            .out
            .iter()
            .rev()
            .take_while(|item| !matches!(item.0, Event::Start(Tag::Table(_))))
            .any(|item| matches!(item.0, Event::End(TagEnd::TableHead | TagEnd::TableRow)));
        let head = row.head || (first && row.only_th);
        let (open, close) = if head {
            (Tag::TableHead, TagEnd::TableHead)
        } else {
            (Tag::TableRow, TagEnd::TableRow)
        };
        self.out.push((Event::Start(open), row.line));
        self.out.extend(row.events);
        self.out.push((Event::End(close), line));
    }

    fn close_code(&mut self, line: usize) {
        if self.code.is_some() {
            self.end("code", line);
        }
    }

    fn close_pre(&mut self, line: usize) {
        let Some(pre) = self.pre.take() else {
            return;
        };
        let body = pre.body.strip_prefix('\n').map_or(pre.body.as_str(), |rest| rest);
        let first = if pre.body.starts_with('\n') {
            pre.line
        } else {
            pre.line.saturating_sub(1)
        };
        self.emit(
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(CowStr::from(pre.lang)))),
            first,
        );
        self.emit(Event::Text(CowStr::from(body.to_owned())), first);
        self.emit(Event::End(TagEnd::CodeBlock), line);
        self.space = true;
    }

    fn close_block(&mut self, line: usize) {
        self.close_code(line);
        if let Some(level) = self.heading.take() {
            if self.link {
                self.link = false;
                self.emit(Event::End(TagEnd::Link), line);
            }
            self.emit(Event::End(TagEnd::Heading(level)), line);
        }
        if self.para {
            if self.link {
                self.link = false;
                self.emit(Event::End(TagEnd::Link), line);
            }
            self.para = false;
            self.emit(Event::End(TagEnd::Paragraph), line);
        }
        self.space = true;
    }

    fn close_item(&mut self, line: usize) {
        if let Some(list) = self.lists.last_mut()
            && list.item
        {
            list.item = false;
            self.emit(Event::End(TagEnd::Item), line);
        }
    }

    fn close_list(&mut self, line: usize) {
        self.close_item(line);
        if let Some(list) = self.lists.pop() {
            self.emit(Event::End(TagEnd::List(list.ordered)), line);
        }
    }

    fn in_item(&self) -> bool {
        self.lists.last().is_some_and(|list| list.item)
    }

    fn mark_item_block(&mut self) {
        if let Some(list) = self.lists.last_mut()
            && list.item
        {
            list.blocks = true;
        }
    }

    fn open_inline(&mut self, line: usize) {
        if self.para || self.heading.is_some() || self.cell {
            return;
        }
        let tight = self.lists.last().is_some_and(|list| list.item && !list.blocks);
        if !tight {
            self.para = true;
            self.space = true;
            self.emit(Event::Start(Tag::Paragraph), line);
        }
    }

    fn text(&mut self, text: &str, line: usize) {
        if let Some(pre) = &mut self.pre {
            pre.body.push_str(text);
            return;
        }
        if self.skip.is_some() {
            return;
        }
        if let Some(code) = &mut self.code {
            code.push_str(text);
            return;
        }
        if self.table > 0 && !self.cell {
            return;
        }
        let mut collapsed = collapse(text);
        let open = self.para || self.heading.is_some() || self.cell || self.in_item();
        if self.space || !open {
            collapsed = collapsed.trim_start().to_owned();
        }
        if collapsed.is_empty() {
            return;
        }
        self.open_inline(line);
        self.space = collapsed.ends_with(' ');
        self.emit(Event::Text(CowStr::from(collapsed)), line);
    }
}

fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for ch in text.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(ch);
            space = false;
        }
    }
    out
}

fn attr(tag: &HtmlTag, name: &str) -> Option<String> {
    tag.attrs
        .iter()
        .find(|attr| &*attr.name.local == name)
        .map(|attr| attr.value.to_string())
}

fn language(tag: &HtmlTag) -> String {
    attr(tag, "class")
        .unwrap_or_default()
        .split_whitespace()
        .find_map(|class| {
            class
                .strip_prefix("language-")
                .or_else(|| class.strip_prefix("lang-"))
                .map(ToOwned::to_owned)
        })
        .unwrap_or_default()
}

fn heading(name: &str) -> HeadingLevel {
    match name {
        "h1" => HeadingLevel::H1,
        "h2" => HeadingLevel::H2,
        "h3" => HeadingLevel::H3,
        "h4" => HeadingLevel::H4,
        "h5" => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}
