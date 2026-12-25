use clifexp_platform::git::GitBadge;
use clifexp_platform::meta::{Entry, EntryKind, format_mtime, format_perms, format_size};
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Row, Table, TableState};

use crate::ui::{Theme, icons};
use clifexp_core::state::{
    AppState, CachedRow, RowCacheKey, RowFormatCache, match_indices_with, new_matcher, parse_pattern,
};

pub const EMPTY_LABEL: &str = "(empty)";
pub const NO_MATCHES_LABEL: &str = "(no matches)";
pub const WIDTH_PERMS: u16 = 100;
pub const WIDTH_MTIME: u16 = 75;
pub const WIDTH_SIZE: u16 = 55;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnLayout {
    pub show_size: bool,
    pub show_mtime: bool,
    pub show_perms: bool,
}

impl ColumnLayout {
    #[must_use]
    pub const fn for_width(width: u16) -> Self {
        Self {
            show_size: width >= WIDTH_SIZE,
            show_mtime: width >= WIDTH_MTIME,
            show_perms: width >= WIDTH_PERMS,
        }
    }

    #[must_use]
    pub fn constraints(self) -> Vec<Constraint> {
        let mut widths = Vec::with_capacity(5);
        widths.push(Constraint::Length(1));
        widths.push(Constraint::Fill(1));
        if self.show_size {
            widths.push(Constraint::Length(7));
        }
        if self.show_mtime {
            widths.push(Constraint::Length(16));
        }
        if self.show_perms {
            widths.push(Constraint::Length(10));
        }
        widths
    }
}

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    let mut cache = state.explorer.row_cache.borrow_mut();
    render_with_cache(state, frame, area, theme, &mut cache);
}

pub fn render_with_cache(
    state: &AppState,
    frame: &mut Frame<'_>,
    area: Rect,
    theme: &Theme,
    cache_slot: &mut Option<RowFormatCache>,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let cols = ColumnLayout::for_width(area.width);
    let widths = cols.constraints();
    let header = build_header(cols, theme);

    let entries = &state.explorer.entries;
    let total = state.explorer.visible_len();
    if entries.is_empty() || total == 0 {
        let label = if entries.is_empty() {
            EMPTY_LABEL
        } else {
            NO_MATCHES_LABEL
        };
        let mut cells = Vec::with_capacity(5);
        cells.push(Cell::from(" "));
        cells.push(Cell::from(label));
        if cols.show_size {
            cells.push(Cell::from(""));
        }
        if cols.show_mtime {
            cells.push(Cell::from(""));
        }
        if cols.show_perms {
            cells.push(Cell::from(""));
        }
        let table = Table::new([Row::new(cells).style(theme.explorer_dim)], widths)
            .header(header)
            .column_spacing(1);
        frame.render_widget(table, area);
        return;
    }

    let visible_rows = usize::from(area.height.saturating_sub(1));
    if visible_rows == 0 {
        let table = Table::new(Vec::<Row<'_>>::new(), widths)
            .header(header)
            .column_spacing(1);
        frame.render_widget(table, area);
        return;
    }

    let cursor = state.explorer.cursor.min(total - 1);
    let offset = compute_offset(state.explorer.scroll, cursor, total, visible_rows);
    let end = (offset + visible_rows).min(total);

    let date_format = state.config.file.ui.date_format.as_str();
    let key = RowCacheKey {
        width: area.width,
        sort: state.explorer.sort,
        sort_reverse: state.explorer.sort_reverse,
        dirs_first: state.explorer.dirs_first,
        filter_gen: state.explorer.filter_gen,
        entries_gen: state.explorer.entries_gen,
        git_gen: state.explorer.git_gen,
        entries_len: entries.len(),
        date_format: date_format.to_owned(),
        ascii: theme.ascii,
        no_color: state.config.no_color,
        icon_theme: state.config.file.ui.icon_theme(),
    };
    let icon_theme = key.icon_theme;

    let cache = cache_slot.get_or_insert_with(|| RowFormatCache::new(key.clone()));
    cache.ensure_key(&key);

    let active_pattern = state
        .explorer
        .is_filtered()
        .then(|| parse_pattern(&state.explorer.filter));
    let mut matcher_slot = state.explorer.matcher.borrow_mut();
    let mut char_buf = Vec::new();

    for row_idx in offset..end {
        let Some(entry_idx) = state.explorer.visible_entry_index(row_idx) else {
            continue;
        };
        let entry = &entries[entry_idx];
        cache.rows.entry(entry_idx).or_insert_with(|| {
            let indices = if let Some(pattern) = &active_pattern {
                let matcher = matcher_slot.get_or_insert_with(new_matcher);
                match_indices_with(&entry.name, pattern, matcher, &mut char_buf)
            } else {
                Vec::new()
            };
            let badge = state.explorer.git.as_ref().and_then(|g| g.badge_for(&entry.path));
            let mut row = format_entry_with_badge(entry, date_format, indices, badge);
            row.icon = icons::icon(entry, icon_theme, theme.ascii);
            row
        });
    }
    drop(matcher_slot);

    let mut rows = Vec::with_capacity(end - offset);
    for row_idx in offset..end {
        let Some(entry_idx) = state.explorer.visible_entry_index(row_idx) else {
            continue;
        };
        let entry = &entries[entry_idx];
        if let Some(cached) = cache.rows.get(&entry_idx) {
            let style = entry_style(entry, theme);
            rows.push(build_row(cached, cols, style, theme));
        }
    }

    let selected = cursor.checked_sub(offset).filter(|&i| i < rows.len());
    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        .row_highlight_style(theme.explorer_selected);
    let mut table_state = TableState::default().with_selected(selected);
    frame.render_stateful_widget(table, area, &mut table_state);
}

#[must_use]
pub fn compute_offset(scroll: usize, cursor: usize, total: usize, visible_rows: usize) -> usize {
    if total == 0 || visible_rows == 0 {
        return 0;
    }
    let mut offset = scroll;
    if cursor < offset {
        offset = cursor;
    } else if cursor >= offset + visible_rows {
        offset = cursor + 1 - visible_rows;
    }
    let max_offset = total.saturating_sub(visible_rows);
    offset.min(max_offset)
}

#[must_use]
pub fn format_entry(entry: &Entry, date_format: &str) -> CachedRow {
    format_entry_with_matches(entry, date_format, Vec::new())
}

#[must_use]
pub fn format_entry_with_matches(entry: &Entry, date_format: &str, match_indices: Vec<u32>) -> CachedRow {
    format_entry_with_badge(entry, date_format, match_indices, None)
}

#[must_use]
pub fn format_entry_with_badge(
    entry: &Entry,
    date_format: &str,
    match_indices: Vec<u32>,
    badge: Option<GitBadge>,
) -> CachedRow {
    let name = if let Some(err) = &entry.error {
        format!("{} [{err}]", entry.name)
    } else if matches!(entry.kind, EntryKind::Dir) {
        format!("{}/", entry.name)
    } else if matches!(entry.kind, EntryKind::Link { .. }) {
        match &entry.link_target {
            Some(target) => format!("{} -> {}", entry.name, target.display()),
            None => entry.name.clone(),
        }
    } else {
        entry.name.clone()
    };

    let size = if entry.error.is_some() {
        format!("{:>7}", "?")
    } else if matches!(entry.kind, EntryKind::Dir) {
        format!("{:>7}", "-")
    } else {
        format!("{:>7}", format_size(entry.size))
    };

    let mtime = format_mtime(entry.mtime, date_format);
    let perms = format_perms(entry.kind, entry.perms.as_ref());

    CachedRow {
        badge: badge.map_or(" ", GitBadge::symbol).to_owned(),
        badge_kind: badge,
        icon: "",
        name,
        match_indices,
        size,
        mtime,
        perms,
    }
}

fn build_header(cols: ColumnLayout, theme: &Theme) -> Row<'static> {
    let mut cells = Vec::with_capacity(5);
    cells.push(Cell::from(" "));
    cells.push(Cell::from("Name"));
    if cols.show_size {
        cells.push(Cell::from(format!("{:>7}", "Size")));
    }
    if cols.show_mtime {
        cells.push(Cell::from("Modified"));
    }
    if cols.show_perms {
        cells.push(Cell::from("Perms"));
    }
    Row::new(cells).style(theme.explorer_header)
}

fn build_row<'a>(cached: &'a CachedRow, cols: ColumnLayout, style: Style, theme: &Theme) -> Row<'a> {
    let mut cells = Vec::with_capacity(5);
    if let Some(kind) = cached.badge_kind {
        cells.push(Cell::from(Span::styled(
            cached.badge.as_str(),
            badge_style(kind, theme),
        )));
    } else {
        cells.push(Cell::from(cached.badge.as_str()));
    }
    let mut name = if cached.match_indices.is_empty() {
        Line::from(cached.name.as_str())
    } else {
        build_highlighted_name(&cached.name, &cached.match_indices, theme.explorer_match)
    };
    if !cached.icon.is_empty() {
        name.spans.insert(0, Span::raw(" "));
        name.spans.insert(0, Span::raw(cached.icon));
    }
    cells.push(Cell::from(name));
    if cols.show_size {
        cells.push(Cell::from(cached.size.as_str()));
    }
    if cols.show_mtime {
        cells.push(Cell::from(cached.mtime.as_str()));
    }
    if cols.show_perms {
        cells.push(Cell::from(cached.perms.as_str()));
    }
    Row::new(cells).style(style)
}

const fn badge_style(badge: GitBadge, theme: &Theme) -> Style {
    match badge {
        GitBadge::Staged => theme.git_staged,
        GitBadge::Modified => theme.git_modified,
        GitBadge::Untracked => theme.git_untracked,
        GitBadge::Conflict => theme.git_conflict,
    }
}

fn build_highlighted_name<'a>(name: &'a str, match_indices: &[u32], highlight: Style) -> Line<'a> {
    let mut spans = Vec::new();
    let mut m_pos = 0usize;
    let mut run_start = 0usize;
    let mut run_matched = false;
    let mut started = false;

    for (char_idx, (byte_idx, _)) in name.char_indices().enumerate() {
        while m_pos < match_indices.len()
            && usize::try_from(match_indices[m_pos]).unwrap_or(usize::MAX) < char_idx
        {
            m_pos += 1;
        }
        let is_match = m_pos < match_indices.len()
            && usize::try_from(match_indices[m_pos]).unwrap_or(usize::MAX) == char_idx;
        if !started {
            run_start = byte_idx;
            run_matched = is_match;
            started = true;
        } else if is_match != run_matched {
            let slice = &name[run_start..byte_idx];
            if run_matched {
                spans.push(Span::styled(slice, highlight));
            } else {
                spans.push(Span::raw(slice));
            }
            run_start = byte_idx;
            run_matched = is_match;
        }
    }

    if started && run_start < name.len() {
        let slice = &name[run_start..];
        if run_matched {
            spans.push(Span::styled(slice, highlight));
        } else {
            spans.push(Span::raw(slice));
        }
    }

    Line::from(spans)
}

fn entry_style(entry: &Entry, theme: &Theme) -> Style {
    if entry.error.is_some() {
        return theme.explorer_error;
    }
    match entry.kind {
        EntryKind::Link { broken: true, .. } => theme.explorer_broken,
        EntryKind::Link { broken: false, .. } => theme.explorer_symlink,
        EntryKind::Dir => {
            if entry.is_hidden {
                theme.explorer_dir.add_modifier(Modifier::DIM)
            } else {
                theme.explorer_dir
            }
        }
        _ => {
            if entry.is_hidden {
                theme.explorer_dim
            } else {
                theme.explorer_file
            }
        }
    }
}
