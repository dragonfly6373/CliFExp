//! PDF text renderer (adr/0010): per-page extraction behind `PdfBackend`, paragraph re-flow and page layout.
//!
//! Spec: previews-and-renderers.md §3. Implemented in T056.

use std::any::Any;
use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;

use hayro::hayro_syntax::object::{Dict as HayroDict, MaybeRef, Object as HayroObject, ObjectIdentifier};
use hayro::hayro_syntax::{LoadPdfError, Pdf as HayroPdf};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream as LopdfStream, StringFormat};
use memchr::memmem;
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

const MAX_OUTLINE_DEPTH: u8 = 32;
const MAX_OUTLINE_ITEMS: usize = 4_096;
const MAX_NAME_TREE_NODES: usize = 4_096;
const MAX_BRIDGE_OBJECTS: usize = 200_000;
const MAX_BRIDGE_DEPTH: u8 = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfOutlineItem {
    pub level: u8,
    pub title: String,
    pub page: usize,
}

#[must_use]
pub fn extract_outline(bytes: &[u8]) -> Vec<PdfOutlineItem> {
    guarded(|| {
        let doc = load_lopdf_doc(bytes)?;
        Ok(extract_outline_from_doc(&doc))
    })
    .unwrap_or_default()
}

fn load_lopdf_doc(bytes: &[u8]) -> Result<Document, String> {
    let first_err = match Document::load_mem(bytes) {
        Ok(mut doc) => {
            if doc.is_encrypted() && doc.decrypt("").is_err() {
                return Err(ENCRYPTED.to_owned());
            }
            return Ok(doc);
        }
        Err(err) => err,
    };

    if let Some(trimmed) = trim_pdf_bounds(bytes)
        && trimmed.len() < bytes.len()
        && let Ok(mut doc) = Document::load_mem(trimmed)
    {
        if doc.is_encrypted() && doc.decrypt("").is_err() {
            return Err(ENCRYPTED.to_owned());
        }
        return Ok(doc);
    }

    load_via_hayro(bytes).map_err(|hayro_err| {
        if hayro_err == ENCRYPTED {
            hayro_err
        } else {
            format!("cannot read the PDF: {first_err}")
        }
    })
}

fn trim_pdf_bounds(bytes: &[u8]) -> Option<&[u8]> {
    let start = memmem::find(bytes, b"%PDF-")?;
    let eof = memmem::rfind(bytes, b"%%EOF")?;
    let end = eof.checked_add(b"%%EOF".len())?;
    (start < end && end <= bytes.len()).then_some(&bytes[start..end])
}

fn to_lopdf_id(id: ObjectIdentifier) -> ObjectId {
    (id.obj_number, u16::try_from(id.gen_number).unwrap_or(0))
}

fn load_via_hayro(bytes: &[u8]) -> Result<Document, String> {
    let pdf = HayroPdf::new(Arc::new(bytes.to_vec())).map_err(|err| match err {
        LoadPdfError::Decryption(_) => ENCRYPTED.to_owned(),
        LoadPdfError::Invalid => "invalid PDF".to_owned(),
    })?;
    let xref = pdf.xref();
    let root_id = xref.root_id();
    let mut doc = Document::with_version("1.7");
    let mut seen: HashSet<ObjectIdentifier> = HashSet::new();
    let mut queue: VecDeque<ObjectIdentifier> = VecDeque::new();
    let _ = seen.insert(root_id);
    queue.push_back(root_id);

    while let Some(id) = queue.pop_front() {
        if doc.objects.len() >= MAX_BRIDGE_OBJECTS {
            break;
        }
        let Some(obj) = xref.get::<HayroObject<'_>>(id) else {
            continue;
        };
        let converted = convert_hayro_object(obj, &mut queue, &mut seen, 0);
        let lopdf_id = to_lopdf_id(id);
        doc.max_id = doc.max_id.max(lopdf_id.0);
        let _ = doc.objects.insert(lopdf_id, converted);
    }
    doc.trailer.set("Root", Object::Reference(to_lopdf_id(root_id)));
    Ok(doc)
}

fn convert_maybe_ref(
    item: MaybeRef<HayroObject<'_>>,
    queue: &mut VecDeque<ObjectIdentifier>,
    seen: &mut HashSet<ObjectIdentifier>,
    depth: u8,
) -> Object {
    match item {
        MaybeRef::Ref(r) => {
            let id = ObjectIdentifier::new(r.obj_number, r.gen_number);
            if seen.len() < MAX_BRIDGE_OBJECTS && seen.insert(id) {
                queue.push_back(id);
            }
            Object::Reference(to_lopdf_id(id))
        }
        MaybeRef::NotRef(obj) => convert_hayro_object(obj, queue, seen, depth.saturating_add(1)),
    }
}

fn convert_hayro_dict(
    dict: &HayroDict<'_>,
    queue: &mut VecDeque<ObjectIdentifier>,
    seen: &mut HashSet<ObjectIdentifier>,
    depth: u8,
) -> Dictionary {
    let mut out = Dictionary::new();
    if depth >= MAX_BRIDGE_DEPTH {
        return out;
    }
    for (key, value) in dict.entries() {
        let converted = convert_maybe_ref(value, queue, seen, depth);
        out.set(key.as_ref().to_vec(), converted);
    }
    out
}

fn convert_hayro_object(
    obj: HayroObject<'_>,
    queue: &mut VecDeque<ObjectIdentifier>,
    seen: &mut HashSet<ObjectIdentifier>,
    depth: u8,
) -> Object {
    if depth >= MAX_BRIDGE_DEPTH {
        return Object::Null;
    }
    match obj {
        HayroObject::Null(_) => Object::Null,
        HayroObject::Boolean(b) => Object::Boolean(b),
        HayroObject::Number(n) => {
            let f = n.as_f64();
            let i = n.as_i64();
            #[allow(clippy::cast_precision_loss)]
            if f.is_finite() && f.fract() == 0.0 && (i as f64) == f {
                Object::Integer(i)
            } else {
                Object::Real(n.as_f32())
            }
        }
        HayroObject::String(s) => Object::String(s.as_bytes().to_vec(), StringFormat::Literal),
        HayroObject::Name(name) => Object::Name(name.as_ref().to_vec()),
        HayroObject::Array(arr) => Object::Array(
            arr.raw_iter()
                .map(|item| convert_maybe_ref(item, queue, seen, depth))
                .collect(),
        ),
        HayroObject::Dict(dict) => Object::Dictionary(convert_hayro_dict(&dict, queue, seen, depth)),
        HayroObject::Stream(stream) => {
            let mut dict = convert_hayro_dict(stream.dict(), queue, seen, depth);
            let is_image = matches!(dict.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Image");
            if is_image {
                let _ = dict.remove(b"Filter");
                let _ = dict.remove(b"DecodeParms");
                dict.set("Length", Object::Integer(0));
                return Object::Stream(LopdfStream::new(dict, Vec::new()));
            }
            if let Ok(decoded) = stream.decoded() {
                let data = decoded.into_owned();
                let _ = dict.remove(b"Filter");
                let _ = dict.remove(b"DecodeParms");
                dict.set(
                    "Length",
                    Object::Integer(i64::try_from(data.len()).unwrap_or(i64::MAX)),
                );
                Object::Stream(LopdfStream::new(dict, data))
            } else {
                Object::Stream(LopdfStream::new(dict, stream.raw_data().into_owned()))
            }
        }
    }
}

fn extract_outline_from_doc(doc: &Document) -> Vec<PdfOutlineItem> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let page_map: HashMap<ObjectId, usize> = doc
        .get_pages()
        .into_values()
        .enumerate()
        .map(|(index, id)| (id, index))
        .collect();
    let page_count = page_map.len();
    if page_count == 0 {
        return Vec::new();
    }
    let Some(outlines_dict) = resolve_dict(doc, catalog.get(b"Outlines").ok()) else {
        return Vec::new();
    };
    let named_dests = collect_named_dests(doc, catalog);
    let mut items = Vec::new();
    let mut visited = HashSet::new();
    let ctx = OutlineCtx {
        doc,
        page_map: &page_map,
        page_count,
        named_dests: &named_dests,
    };
    if let Ok(first) = outlines_dict.get(b"First") {
        walk_outline_chain(&ctx, first, 1, &mut visited, &mut items);
    }
    items
}

struct OutlineCtx<'a> {
    doc: &'a Document,
    page_map: &'a HashMap<ObjectId, usize>,
    page_count: usize,
    named_dests: &'a HashMap<Vec<u8>, Object>,
}

fn walk_outline_chain(
    ctx: &OutlineCtx<'_>,
    start: &Object,
    level: u8,
    visited: &mut HashSet<ObjectId>,
    out: &mut Vec<PdfOutlineItem>,
) {
    if level > MAX_OUTLINE_DEPTH || out.len() >= MAX_OUTLINE_ITEMS {
        return;
    }
    let mut current = Some(start.clone());
    while let Some(obj) = current {
        if out.len() >= MAX_OUTLINE_ITEMS {
            break;
        }
        let dict = match &obj {
            Object::Reference(id) => {
                if !visited.insert(*id) {
                    break;
                }
                match ctx.doc.get_object(*id) {
                    Ok(Object::Dictionary(dict)) => dict,
                    _ => break,
                }
            }
            Object::Dictionary(dict) => dict,
            _ => break,
        };
        let title = dict
            .get(b"Title")
            .ok()
            .and_then(|value| resolve_object(ctx.doc, value))
            .and_then(decode_pdf_text)
            .unwrap_or_default();
        let direct_page = resolve_outline_page(ctx, dict);
        let child_start_idx = out.len();
        let placeholder_idx = if title.is_empty() {
            None
        } else if let Some(page) = direct_page {
            out.push(PdfOutlineItem {
                level,
                title: title.clone(),
                page,
            });
            None
        } else {
            out.push(PdfOutlineItem {
                level,
                title: title.clone(),
                page: 0,
            });
            Some(child_start_idx)
        };
        let before_children = out.len();
        if let Ok(first_child) = dict.get(b"First") {
            walk_outline_chain(ctx, first_child, level.saturating_add(1), visited, out);
        }
        if let Some(idx) = placeholder_idx {
            if out.len() > before_children {
                out[idx].page = out[before_children].page;
            } else {
                let _ = out.remove(idx);
            }
        }
        current = dict.get(b"Next").ok().cloned();
    }
}

fn resolve_outline_page(ctx: &OutlineCtx<'_>, dict: &Dictionary) -> Option<usize> {
    if let Ok(dest) = dict.get(b"Dest")
        && let Some(page) = resolve_dest(ctx, dest, 0)
    {
        return Some(page);
    }
    let action = resolve_dict(ctx.doc, dict.get(b"A").ok())?;
    let subtype = action
        .get(b"S")
        .ok()
        .and_then(|obj| resolve_object(ctx.doc, obj))
        .and_then(|obj| match obj {
            Object::Name(name) => Some(name.as_slice()),
            _ => None,
        })?;
    if subtype != b"GoTo" {
        return None;
    }
    let dest = action.get(b"D").ok()?;
    resolve_dest(ctx, dest, 0)
}

fn resolve_dest(ctx: &OutlineCtx<'_>, obj: &Object, depth: u8) -> Option<usize> {
    if depth > 4 {
        return None;
    }
    let resolved = resolve_object(ctx.doc, obj)?;
    match resolved {
        Object::Array(items) => {
            let first = items.first()?;
            match first {
                Object::Reference(page_id) => ctx.page_map.get(page_id).copied(),
                Object::Integer(index) => usize::try_from(*index)
                    .ok()
                    .filter(|index| *index < ctx.page_count),
                _ => None,
            }
        }
        Object::Name(name) => ctx
            .named_dests
            .get(name)
            .and_then(|target| resolve_dest(ctx, target, depth + 1)),
        Object::String(bytes, _) => ctx
            .named_dests
            .get(bytes)
            .and_then(|target| resolve_dest(ctx, target, depth + 1)),
        Object::Dictionary(dict) => dict
            .get(b"D")
            .ok()
            .and_then(|target| resolve_dest(ctx, target, depth + 1)),
        _ => None,
    }
}

fn collect_named_dests(doc: &Document, catalog: &Dictionary) -> HashMap<Vec<u8>, Object> {
    let mut dests = HashMap::new();
    if let Some(dict) = resolve_dict(doc, catalog.get(b"Dests").ok()) {
        for (key, value) in dict {
            let _ = dests.insert(key.clone(), value.clone());
        }
    }
    if let Some(names) = resolve_dict(doc, catalog.get(b"Names").ok())
        && let Some(dests_tree) = resolve_dict(doc, names.get(b"Dests").ok())
    {
        let mut visited = HashSet::new();
        let mut nodes = 0;
        walk_name_tree(doc, dests_tree, &mut visited, &mut nodes, &mut dests);
    }
    dests
}

fn walk_name_tree(
    doc: &Document,
    dict: &Dictionary,
    visited: &mut HashSet<ObjectId>,
    nodes: &mut usize,
    out: &mut HashMap<Vec<u8>, Object>,
) {
    if *nodes >= MAX_NAME_TREE_NODES {
        return;
    }
    *nodes += 1;
    if let Ok(names_obj) = dict.get(b"Names")
        && let Some(Object::Array(pairs)) = resolve_object(doc, names_obj)
    {
        for [k, v] in pairs.as_chunks::<2>().0 {
            let key = match resolve_object(doc, k) {
                Some(Object::String(bytes, _)) => bytes.clone(),
                Some(Object::Name(bytes)) => bytes.clone(),
                _ => continue,
            };
            let _ = out.insert(key, v.clone());
        }
    }
    if let Ok(kids_obj) = dict.get(b"Kids")
        && let Some(Object::Array(kids)) = resolve_object(doc, kids_obj)
    {
        for kid in kids {
            if *nodes >= MAX_NAME_TREE_NODES {
                break;
            }
            match kid {
                Object::Reference(id) => {
                    if !visited.insert(*id) {
                        continue;
                    }
                    if let Ok(Object::Dictionary(child)) = doc.get_object(*id) {
                        walk_name_tree(doc, child, visited, nodes, out);
                    }
                }
                Object::Dictionary(child) => walk_name_tree(doc, child, visited, nodes, out),
                _ => {}
            }
        }
    }
}

fn resolve_object<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Object> {
    let mut current = obj;
    for _ in 0..8 {
        match current {
            Object::Reference(id) => current = doc.get_object(*id).ok()?,
            other => return Some(other),
        }
    }
    None
}

fn resolve_dict<'a>(doc: &'a Document, obj: Option<&'a Object>) -> Option<&'a Dictionary> {
    match resolve_object(doc, obj?)? {
        Object::Dictionary(dict) => Some(dict),
        _ => None,
    }
}

fn decode_pdf_text(obj: &Object) -> Option<String> {
    let Object::String(bytes, _) = obj else {
        return None;
    };
    let raw = if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_be_bytes(pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Ok(text) = std::str::from_utf8(bytes) {
        text.to_owned()
    } else {
        bytes.iter().map(|byte| char::from(*byte)).collect()
    };
    let cleaned = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (!cleaned.is_empty()).then_some(cleaned)
}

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
            let doc = load_lopdf_doc(bytes)?;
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
        assert!(extract_outline(b"not a pdf").is_empty());
    }

    #[test]
    fn invalid_trailer_pdf_falls_back_to_hayro_object_bridge_for_text_and_outline() {
        use lopdf::content::{Content, Operation};
        use lopdf::dictionary;

        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal("Trailer fallback works")]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(LopdfStream::new(
            dictionary! {},
            content.encode().expect("encode"),
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => dictionary! {
                "Font" => dictionary! { "F1" => font_id },
            },
            "Contents" => content_id,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
            }),
        );
        let outlines_id = doc.new_object_id();
        let item_id = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Recovered Heading"),
            "Parent" => outlines_id,
            "Dest" => vec![page_id.into(), Object::Name(b"Fit".to_vec())],
        });
        doc.objects.insert(
            outlines_id,
            Object::Dictionary(dictionary! {
                "Type" => "Outlines",
                "First" => item_id,
                "Last" => item_id,
                "Count" => 1,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
            "Outlines" => outlines_id,
        });
        doc.trailer.set("Root", catalog_id);
        doc.trailer.set("Prev", Object::Integer(12));

        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save");
        assert!(Document::load_mem(&bytes).is_err());

        let mut pages = PdfExtract.open(&bytes).expect("fallback opens broken trailer");
        assert_eq!(pages.count(), 1);
        let text = pages.page_text(0).expect("extract text");
        assert!(text.contains("Trailer fallback works"), "got: {text}");

        let outline = extract_outline(&bytes);
        assert_eq!(
            outline,
            vec![PdfOutlineItem {
                level: 1,
                title: "Recovered Heading".to_owned(),
                page: 0,
            }]
        );
    }

    #[test]
    fn outline_extraction_reads_nested_outlines_goto_actions_utf16_and_named_dests() {
        use lopdf::{StringFormat, dictionary};

        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let page1_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        let page2_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        let page3_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page1_id.into(), page2_id.into(), page3_id.into()],
                "Count" => 3,
            }),
        );

        let outlines_id = doc.new_object_id();
        let ch1_id = doc.new_object_id();
        let sec1_id = doc.new_object_id();
        let ch2_id = doc.new_object_id();
        let ch3_id = doc.new_object_id();

        let mut utf16_title = vec![0xFE, 0xFF];
        for unit in "Section 1.1".encode_utf16() {
            utf16_title.extend_from_slice(&unit.to_be_bytes());
        }

        doc.objects.insert(
            sec1_id,
            Object::Dictionary(dictionary! {
                "Title" => Object::String(utf16_title, StringFormat::Hexadecimal),
                "Parent" => ch1_id,
                "A" => dictionary! {
                    "S" => "GoTo",
                    "D" => vec![page2_id.into(), Object::Name(b"Fit".to_vec())],
                },
            }),
        );
        doc.objects.insert(
            ch1_id,
            Object::Dictionary(dictionary! {
                "Title" => Object::String(b"Chapter 1".to_vec(), StringFormat::Literal),
                "Parent" => outlines_id,
                "Next" => ch2_id,
                "First" => sec1_id,
                "Last" => sec1_id,
                "Dest" => vec![page1_id.into(), Object::Name(b"Fit".to_vec())],
            }),
        );
        doc.objects.insert(
            ch2_id,
            Object::Dictionary(dictionary! {
                "Title" => Object::String(b"Chapter 2".to_vec(), StringFormat::Literal),
                "Parent" => outlines_id,
                "Prev" => ch1_id,
                "Next" => ch3_id,
                "Dest" => Object::String(b"chap2".to_vec(), StringFormat::Literal),
            }),
        );
        doc.objects.insert(
            ch3_id,
            Object::Dictionary(dictionary! {
                "Title" => Object::String(b"Chapter 3".to_vec(), StringFormat::Literal),
                "Parent" => outlines_id,
                "Prev" => ch2_id,
                "Next" => ch1_id,
                "Dest" => vec![Object::Integer(2), Object::Name(b"Fit".to_vec())],
            }),
        );
        doc.objects.insert(
            outlines_id,
            Object::Dictionary(dictionary! {
                "Type" => "Outlines",
                "First" => ch1_id,
                "Last" => ch3_id,
                "Count" => 4,
            }),
        );
        let names_dests_id = doc.add_object(dictionary! {
            "Names" => vec![
                Object::String(b"chap2".to_vec(), StringFormat::Literal),
                Object::Array(vec![page2_id.into(), Object::Name(b"Fit".to_vec())]),
            ],
        });
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
            "Outlines" => outlines_id,
            "Names" => dictionary! {
                "Dests" => names_dests_id,
            },
        });
        doc.trailer.set("Root", catalog_id);

        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save pdf");

        let outline = extract_outline(&bytes);
        assert_eq!(
            outline,
            vec![
                PdfOutlineItem {
                    level: 1,
                    title: "Chapter 1".to_owned(),
                    page: 0,
                },
                PdfOutlineItem {
                    level: 2,
                    title: "Section 1.1".to_owned(),
                    page: 1,
                },
                PdfOutlineItem {
                    level: 1,
                    title: "Chapter 2".to_owned(),
                    page: 1,
                },
                PdfOutlineItem {
                    level: 1,
                    title: "Chapter 3".to_owned(),
                    page: 2,
                },
            ]
        );
    }
}
