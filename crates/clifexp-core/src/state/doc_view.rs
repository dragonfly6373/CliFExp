use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use clifexp_platform::config::DocViewMode;
use clifexp_render::classify::{OpenTarget, classify_by_extension};
use clifexp_render::doc::StyledDoc;
use clifexp_render::search::{self, Hit, SearchMatch};

use crate::state::pdf_view::PdfViewState;
use crate::state::req::{ReqId, ReqSlot};

/// How a Markdown, HTML or PDF document is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ViewMode {
    /// Rendered with headings, emphasis, lists and tables.
    #[default]
    Formatted,
    /// The source text.
    Source,
    /// Rasterized PDF pages.
    Page,
    /// Extracted reflowed PDF text.
    Text,
}

impl ViewMode {
    /// The other mode.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Formatted => Self::Source,
            Self::Source => Self::Formatted,
            Self::Page => Self::Text,
            Self::Text => Self::Page,
        }
    }

    /// Lowercase name used by `:view` and in messages.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Formatted => "formatted",
            Self::Source => "source",
            Self::Page => "page",
            Self::Text => "text",
        }
    }
}

impl From<DocViewMode> for ViewMode {
    fn from(mode: DocViewMode) -> Self {
        match mode {
            DocViewMode::Formatted => Self::Formatted,
            DocViewMode::Source => Self::Source,
        }
    }
}

/// View modes a file offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewModes {
    /// Markdown and HTML: formatted and source.
    Both,
    /// PDF: raster page view and extracted text view.
    PageAndText,
    /// Code, text and data: source only.
    SourceOnly,
}

impl ViewModes {
    /// Mode actually shown when `wanted` is requested.
    #[must_use]
    pub const fn resolve(self, wanted: ViewMode) -> ViewMode {
        match self {
            Self::Both => match wanted {
                ViewMode::Formatted | ViewMode::Page => ViewMode::Formatted,
                ViewMode::Source | ViewMode::Text => ViewMode::Source,
            },
            Self::PageAndText => match wanted {
                ViewMode::Page | ViewMode::Formatted => ViewMode::Page,
                ViewMode::Text | ViewMode::Source => ViewMode::Text,
            },
            Self::SourceOnly => ViewMode::Source,
        }
    }
}

/// View modes offered by the file at `path`, from its extension.
#[must_use]
pub fn view_modes(path: &Path) -> ViewModes {
    match classify_by_extension(path) {
        Some(OpenTarget::Markdown | OpenTarget::Html) => ViewModes::Both,
        Some(OpenTarget::Pdf) => ViewModes::PageAndText,
        _ => ViewModes::SourceOnly,
    }
}

/// Delay between the last width change of a host and the re-render at the new width.
pub const DOC_RESIZE_DEBOUNCE: Duration = Duration::from_millis(100);

/// Widest table of contents panel of a TUI document tab, in cells.
pub const TOC_MAX_COLUMNS: usize = 40;

/// Columns the table of contents panel takes from a document tab `width` cells wide.
#[must_use]
pub const fn toc_columns(width: usize) -> usize {
    let columns = width * 3 / 10;
    if columns < TOC_MAX_COLUMNS {
        columns
    } else {
        TOC_MAX_COLUMNS
    }
}

/// A width change waiting for its debounce deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingResize {
    /// Wrap width the document is re-rendered at.
    pub width: usize,
    /// Monotonic time at which the re-render starts.
    pub deadline: Instant,
}

/// Source line a host shows on top, shared with its render worker so highlighting starts there.
#[derive(Debug, Clone, Default)]
pub struct DocHint(Arc<AtomicUsize>);

impl DocHint {
    /// Returns the source line last published by the host.
    #[must_use]
    pub fn get(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    /// Publishes the source line now shown on top.
    pub fn set(&self, line: usize) {
        self.0.store(line, Ordering::Relaxed);
    }
}

impl PartialEq for DocHint {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl Eq for DocHint {}

/// In-document search of one view: the query, its matches and the current match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocSearch {
    /// Query as typed; empty when no search is active.
    pub query: String,
    /// Matches in document order.
    pub matches: Arc<[SearchMatch]>,
    /// Index of the current match in `matches`.
    pub current: Option<usize>,
}

impl DocSearch {
    /// Whether a query is active.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        !self.query.is_empty()
    }

    /// Sets the query and finds it in `doc`, starting at the first match on or after display line `top`;
    /// returns `true` when the query changed.
    pub fn set_query(&mut self, query: &str, doc: Option<&StyledDoc>, top: usize) -> bool {
        if self.query == query {
            return false;
        }
        query.clone_into(&mut self.query);
        self.refresh(doc, top);
        true
    }

    /// Runs the query again on `doc`, such as after a re-render, starting at display line `top`.
    pub fn refresh(&mut self, doc: Option<&StyledDoc>, top: usize) {
        self.matches = match doc {
            Some(doc) if self.is_active() => search::find(doc, &self.query).into(),
            _ => Arc::default(),
        };
        self.current = self.first_from(top);
    }

    fn first_from(&self, top: usize) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        let index = self.matches.partition_point(|m| m.line < top);
        Some(if index == self.matches.len() { 0 } else { index })
    }

    /// Clears the query and its matches; returns `true` when a search was active.
    pub fn clear(&mut self) -> bool {
        let active = self.is_active();
        *self = Self::default();
        active
    }

    /// Moves to the next (`forward`) or previous match with wraparound; returns the new match and whether it wrapped.
    pub fn step(&mut self, forward: bool) -> Option<(SearchMatch, bool)> {
        let count = self.matches.len();
        if count == 0 {
            return None;
        }
        let (next, wrapped) = match (self.current, forward) {
            (None, true) => (0, false),
            (None, false) => (count - 1, false),
            (Some(index), true) if index + 1 == count => (0, true),
            (Some(index), true) => (index + 1, false),
            (Some(0), false) => (count - 1, true),
            (Some(index), false) => (index - 1, false),
        };
        self.current = Some(next);
        Some((self.matches[next], wrapped))
    }

    /// The current match.
    #[must_use]
    pub fn current_match(&self) -> Option<SearchMatch> {
        self.current.and_then(|index| self.matches.get(index).copied())
    }

    /// Highlight ranges on display line `line`, in character offsets.
    #[must_use]
    pub fn hits(&self, line: usize) -> Vec<(Range<usize>, Hit)> {
        let first = self.matches.partition_point(|m| m.line < line);
        self.matches[first..]
            .iter()
            .enumerate()
            .take_while(|(_, m)| m.line == line)
            .map(|(offset, m)| {
                let hit = if self.current == Some(first + offset) {
                    Hit::Current
                } else {
                    Hit::Match
                };
                (m.start..m.end, hit)
            })
            .collect()
    }

    /// Status text: `match i/n`, `no matches`, or `None` without a query.
    #[must_use]
    pub fn status(&self) -> Option<String> {
        if !self.is_active() {
            return None;
        }
        Some(match self.current {
            Some(index) => format!("match {}/{}", index + 1, self.matches.len()),
            None => NO_MATCHES.to_owned(),
        })
    }
}

/// Status text of a search without matches.
pub const NO_MATCHES: &str = "no matches";

/// Rows kept above a match that a search scrolls into view.
#[must_use]
pub const fn match_margin(rows: usize) -> usize {
    rows / 3
}

/// Scroll offset that shows display line `line` in `rows` rows from `scroll`: unchanged when it is visible, else with
/// [`match_margin`] rows above it.
#[must_use]
pub const fn reveal(scroll: usize, line: usize, rows: usize) -> usize {
    if line >= scroll && line < scroll + rows {
        scroll
    } else {
        line.saturating_sub(match_margin(rows))
    }
}

/// Viewer state of one document host: the preview pane, a document window or a TUI document tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocView {
    /// Rendered document, kept while a re-render is in flight.
    pub doc: Option<Arc<StyledDoc>>,
    /// View mode of Markdown and HTML documents.
    pub mode: ViewMode,
    /// First visible display line.
    pub scroll: usize,
    /// Wrap width of the latest render request, in cells.
    pub width: usize,
    /// Width change waiting for the debounce deadline.
    pub resize: Option<PendingResize>,
    /// In-document search.
    pub search: DocSearch,
    /// Whether the table of contents is shown.
    pub toc_visible: bool,
    /// Whether keys move the table of contents cursor instead of scrolling.
    pub toc_focus: bool,
    /// Selected outline entry of the table of contents.
    pub toc_cursor: usize,
    /// Whether the first render is still in flight.
    pub loading: bool,
    /// Error of the latest render.
    pub error: Option<String>,
    /// Request tracker for dropping stale renders.
    pub req: ReqSlot,
    /// File bytes of the first render; later renders reuse them until a reload.
    pub source: Option<Arc<[u8]>>,
    /// Warning shown above the document, such as the 20 MB size guard.
    pub banner: Option<String>,
    /// Top source line shared with the render worker; created by the first render.
    pub hint: Option<DocHint>,
    /// Source line to center once the next complete render arrives, for result links (T058).
    pub target: Option<usize>,
    /// Page-view state for PDF documents.
    pub pdf: Option<Box<PdfViewState>>,
}

impl DocView {
    /// Creates an empty view in `mode`.
    #[must_use]
    pub fn new(mode: ViewMode) -> Self {
        Self {
            doc: None,
            mode,
            scroll: 0,
            width: 0,
            resize: None,
            search: DocSearch::default(),
            toc_visible: false,
            toc_focus: false,
            toc_cursor: 0,
            loading: false,
            error: None,
            req: ReqSlot::new(),
            source: None,
            banner: None,
            hint: None,
            target: None,
            pdf: None,
        }
    }

    /// Creates a view showing `doc`.
    #[must_use]
    pub fn with_doc(doc: StyledDoc) -> Self {
        Self {
            width: doc.meta.wrap_width,
            doc: Some(Arc::new(doc)),
            ..Self::default()
        }
    }

    /// Wrap width of the document beside the table of contents in a tab `width` cells wide.
    #[must_use]
    pub const fn content_width(&self, width: usize) -> usize {
        if self.toc_visible {
            width - toc_columns(width)
        } else {
            width
        }
    }

    /// Number of headings in the outline.
    #[must_use]
    pub fn outline_len(&self) -> usize {
        self.doc.as_ref().map_or(0, |doc| doc.outline.len())
    }

    #[doc = "Outline entry of the section holding the first visible line or active PDF page."]
    #[must_use]
    pub fn active_section(&self) -> Option<usize> {
        if self.mode == ViewMode::Page
            && let Some(pdf) = &self.pdf
        {
            return pdf.active_outline_index();
        }
        let doc = self.doc.as_ref()?;
        let after = doc.outline.partition_point(|item| item.line <= self.scroll);
        after.checked_sub(1)
    }

    /// Shows or hides the table of contents; showing it focuses it on the active section.
    pub fn toggle_toc(&mut self) {
        self.toc_visible = !self.toc_visible;
        self.toc_focus = self.toc_visible;
        if self.toc_visible {
            self.toc_cursor = self.active_section().unwrap_or(0);
        }
    }

    /// Focuses the table of contents when it is shown, or returns focus to the document; returns `true` on change.
    pub fn swap_toc_focus(&mut self) -> bool {
        if !self.toc_visible {
            return false;
        }
        self.toc_focus = !self.toc_focus;
        if self.toc_focus {
            self.toc_cursor = self.active_section().unwrap_or(0);
        }
        true
    }

    /// Moves the table of contents cursor to `entry`, clamped, and scrolls to its heading.
    pub fn toc_select(&mut self, entry: usize, rows: usize) -> bool {
        let Some(last) = self.outline_len().checked_sub(1) else {
            return false;
        };
        let entry = entry.min(last);
        let moved = entry != self.toc_cursor;
        self.toc_cursor = entry;
        let line = self.doc.as_ref().map_or(0, |doc| doc.outline[entry].line);
        self.scroll_to(line, rows) || moved
    }

    /// Number of display lines of the rendered document.
    #[must_use]
    pub fn total_lines(&self) -> usize {
        self.doc.as_ref().map_or(0, |doc| doc.len())
    }

    /// Source line of the first visible display line, kept across re-renders.
    #[must_use]
    pub fn anchor(&self) -> usize {
        self.doc.as_ref().map_or(0, |doc| doc.source_line(self.scroll))
    }

    /// Starts a render at `width` and returns its request id.
    pub fn begin_render(&mut self, width: usize) -> ReqId {
        let anchor = self.target.unwrap_or_else(|| self.anchor());
        self.hint.get_or_insert_with(DocHint::default).set(anchor);
        self.width = width;
        self.resize = None;
        self.loading = self.doc.is_none();
        self.req.next()
    }

    /// Applies the result of render `req`, keeping the anchor line first; returns `false` for a stale result.
    pub fn finish_render(&mut self, req: ReqId, result: Result<StyledDoc, String>) -> bool {
        if !self.req.is_current(req) {
            return false;
        }
        match result {
            Ok(doc) => {
                let anchor = self.anchor();
                let had_doc = self.doc.is_some();
                let doc = Arc::new(doc);
                self.scroll = if had_doc { doc.display_line(anchor) } else { 0 };
                self.search.refresh(Some(&doc), self.scroll);
                self.doc = Some(doc);
                self.publish_hint();
                self.error = None;
            }
            Err(message) => self.error = Some(message),
        }
        self.loading = false;
        true
    }

    /// Centers source line `line` (0-based) now, or after the first render when nothing is shown yet.
    pub fn go_to_source_line(&mut self, line: usize, rows: usize) -> bool {
        let Some(doc) = self.doc.as_ref().filter(|_| !self.loading) else {
            self.target = Some(line);
            return false;
        };
        let display = doc.display_line(line);
        self.target = None;
        self.scroll_to(display.saturating_sub(rows / 2), rows)
    }

    /// Centers the pending target line after a complete render; returns `true` when there was one.
    pub fn apply_target(&mut self, rows: usize) -> bool {
        match self.target.take() {
            Some(line) => {
                let _ = self.go_to_source_line(line, rows);
                true
            }
            None => false,
        }
    }

    /// Page shown at the top (1-based) and the page count, for documents with pages.
    #[must_use]
    pub fn page_position(&self) -> Option<(usize, usize)> {
        if self.mode == ViewMode::Page
            && let Some(pdf) = &self.pdf
            && pdf.page_count() > 0
        {
            return Some((pdf.current_page + 1, pdf.page_count()));
        }
        let doc = self.doc.as_ref().filter(|doc| !doc.pages.is_empty())?;
        let current = doc.pages.partition_point(|&start| start <= self.scroll).max(1);
        Some((current, doc.pages.len()))
    }

    /// Scrolls to the start of page `number` (1-based, clamped); returns `None` without pages, else whether it moved.
    pub fn go_to_page(&mut self, number: usize, rows: usize) -> Option<bool> {
        let doc = self.doc.as_ref().filter(|doc| !doc.pages.is_empty())?;
        let index = number.clamp(1, doc.pages.len()) - 1;
        let line = doc.pages[index];
        Some(self.scroll_to(line, rows))
    }

    /// Moves `delta` pages from the page shown at the top; returns `None` without pages, else whether it moved.
    pub fn step_page(&mut self, delta: isize, rows: usize) -> Option<bool> {
        let (current, _) = self.page_position()?;
        let target = current.saturating_add_signed(delta).max(1);
        self.go_to_page(target, rows)
    }

    /// Sets the search query and scrolls its first match into view; returns `true` when anything changed.
    pub fn set_search(&mut self, query: &str, rows: usize) -> bool {
        if !self.search.set_query(query, self.doc.as_deref(), self.scroll) {
            return false;
        }
        self.reveal_current(rows);
        true
    }

    /// Moves to the next or previous match and scrolls it into view; returns whether the search wrapped, or `None`
    /// without matches.
    pub fn step_search(&mut self, forward: bool, rows: usize) -> Option<bool> {
        let (_, wrapped) = self.search.step(forward)?;
        self.reveal_current(rows);
        Some(wrapped)
    }

    fn reveal_current(&mut self, rows: usize) {
        if let Some(found) = self.search.current_match() {
            let _ = self.scroll_to(reveal(self.scroll, found.line, rows), rows);
        }
    }

    /// Schedules a re-render at `width` after [`DOC_RESIZE_DEBOUNCE`]; returns `true` when one is pending.
    pub fn request_resize(&mut self, width: usize, now: Instant) -> bool {
        if width == self.width {
            self.resize = None;
            return false;
        }
        self.resize = Some(PendingResize {
            width,
            deadline: now + DOC_RESIZE_DEBOUNCE,
        });
        true
    }

    /// Width of a pending re-render whose deadline has passed.
    #[must_use]
    pub fn due_resize(&self, now: Instant) -> Option<usize> {
        self.resize
            .filter(|pending| now >= pending.deadline)
            .map(|pending| pending.width)
    }

    /// Largest scroll offset that still fills `rows` visible rows.
    #[must_use]
    pub fn max_scroll(&self, rows: usize) -> usize {
        self.total_lines().saturating_sub(rows.max(1))
    }

    /// Scrolls so `line` is the first visible line, clamped; returns `true` when the offset changed.
    pub fn scroll_to(&mut self, line: usize, rows: usize) -> bool {
        let target = line.min(self.max_scroll(rows));
        if target == self.scroll {
            return false;
        }
        self.scroll = target;
        self.publish_hint();
        true
    }

    /// Returns the hint shared with render workers, creating it on first use.
    pub fn render_hint(&mut self) -> DocHint {
        self.hint.get_or_insert_with(DocHint::default).clone()
    }

    fn publish_hint(&self) {
        if let Some(hint) = &self.hint {
            hint.set(self.anchor());
        }
    }

    /// Scrolls by `delta` lines, clamped; returns `true` when the offset changed.
    pub fn scroll_by(&mut self, delta: isize, rows: usize) -> bool {
        let line = if delta < 0 {
            self.scroll.saturating_sub(delta.unsigned_abs())
        } else {
            self.scroll.saturating_add(delta.unsigned_abs())
        };
        self.scroll_to(line, rows)
    }

    /// Footer position `(line, total, percent)`: the first visible line, the line count and how much has been seen.
    #[must_use]
    pub fn position(&self, rows: usize) -> (usize, usize, usize) {
        let total = self.total_lines();
        if total == 0 {
            return (0, 0, 100);
        }
        let line = (self.scroll + 1).min(total);
        let seen = (self.scroll + rows.max(1)).min(total);
        (line, total, seen * 100 / total)
    }
}

#[cfg(test)]
mod tests {
    use clifexp_render::text;

    use super::*;

    fn numbered(count: usize) -> String {
        (0..count)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn rendered(view: &mut DocView, text_body: &str, width: usize) {
        let req = view.begin_render(width);
        assert!(view.finish_render(req, Ok(text::render(text_body, width))));
    }

    #[test]
    fn first_render_starts_at_the_top_and_clears_loading() {
        let mut view = DocView::new(ViewMode::Formatted);
        let req = view.begin_render(80);
        assert!(view.loading);
        assert!(view.finish_render(req, Ok(text::render(&numbered(5), 80))));
        assert!(!view.loading);
        assert_eq!(view.scroll, 0);
        assert_eq!(view.total_lines(), 5);
    }

    #[test]
    fn stale_render_results_are_dropped() {
        let mut view = DocView::default();
        let old = view.begin_render(80);
        let new = view.begin_render(60);
        assert!(!view.finish_render(old, Ok(text::render("old", 80))));
        assert!(view.finish_render(new, Ok(text::render("new", 60))));
        assert_eq!(
            view.doc.as_ref().map(|doc| doc.plain_text()),
            Some("new".to_owned())
        );
    }

    #[test]
    fn re_render_keeps_the_doc_and_is_not_loading() {
        let mut view = DocView::default();
        rendered(&mut view, "abc", 80);
        let _ = view.begin_render(40);
        assert!(!view.loading);
        assert!(view.doc.is_some());
    }

    #[test]
    fn resize_keeps_the_anchor_line_first_visible() {
        let long = format!("{}\nanchor\n{}", "x".repeat(400), numbered(40));
        let mut view = DocView::default();
        rendered(&mut view, &long, 100);
        assert_eq!(view.total_lines(), 4 + 1 + 40);
        assert!(view.scroll_to(4, 10));
        assert_eq!(view.anchor(), 1);

        rendered(&mut view, &long, 20);
        let doc = view.doc.clone().unwrap_or_default();
        assert_eq!(view.scroll, 20);
        assert_eq!(doc.lines[view.scroll].text(), "anchor");

        rendered(&mut view, &long, 200);
        let doc = view.doc.clone().unwrap_or_default();
        assert_eq!(view.scroll, 2);
        assert_eq!(doc.lines[view.scroll].text(), "anchor");
    }

    #[test]
    fn failed_render_keeps_the_previous_doc_and_records_the_error() {
        let mut view = DocView::default();
        rendered(&mut view, "kept", 80);
        let req = view.begin_render(40);
        assert!(view.finish_render(req, Err("gone".to_owned())));
        assert_eq!(view.error.as_deref(), Some("gone"));
        assert_eq!(view.total_lines(), 1);
    }

    #[test]
    fn resize_is_debounced_and_ignored_at_the_same_width() {
        let now = Instant::now();
        let mut view = DocView::default();
        rendered(&mut view, "abc", 80);
        assert!(!view.request_resize(80, now));
        assert!(view.request_resize(60, now));
        assert_eq!(view.due_resize(now + Duration::from_millis(99)), None);
        assert!(view.request_resize(50, now + Duration::from_millis(50)));
        assert_eq!(view.due_resize(now + Duration::from_millis(120)), None);
        assert_eq!(view.due_resize(now + Duration::from_millis(150)), Some(50));
        assert!(!view.request_resize(80, now));
        assert_eq!(view.resize, None);
    }

    #[test]
    fn scrolling_is_clamped_to_the_last_full_page() {
        let mut view = DocView::default();
        rendered(&mut view, &numbered(100), 80);
        assert!(!view.scroll_by(-3, 30));
        assert!(view.scroll_by(5, 30));
        assert_eq!(view.scroll, 5);
        assert!(view.scroll_to(usize::MAX, 30));
        assert_eq!(view.scroll, 70);
        assert!(!view.scroll_by(1, 30));
        assert!(view.scroll_by(-100, 30));
        assert_eq!(view.scroll, 0);
    }

    #[test]
    fn position_reports_line_total_and_seen_percent() {
        let mut view = DocView::default();
        assert_eq!(view.position(30), (0, 0, 100));
        rendered(&mut view, &numbered(200), 80);
        assert_eq!(view.position(30), (1, 200, 15));
        let _ = view.scroll_to(85, 30);
        assert_eq!(view.position(30), (86, 200, 57));
        let _ = view.scroll_to(usize::MAX, 30);
        assert_eq!(view.position(30), (171, 200, 100));
    }
}
