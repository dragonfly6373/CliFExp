use clifexp_platform::meta::{EntryKind, format_mtime, format_perms, format_size};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding, Paragraph};

use crate::ui::{Theme, doc};
use clifexp_core::preview::{PreviewContent, PreviewDirEntry, PreviewMeta};
use clifexp_core::state::{AppState, preview_pane_columns};
use clifexp_render::doc::SLine;

pub const EMPTY_DIR_LABEL: &str = "(empty directory)";
pub const EMPTY_FILE_LABEL: &str = "(empty file)";
pub const NO_SELECTION_LABEL: &str = "(no selection)";
pub const TRUNCATED_TEXT_LABEL: &str = "(truncated at 64 KB)";
pub const READ_THE_REST_LABEL: &str = "Open to read the rest (Enter)";

#[must_use]
pub const fn is_visible(state: &AppState, width: u16) -> bool {
    state.config.file.preview.enabled && width >= state.config.file.preview.min_width
}

#[must_use]
pub fn split_viewport(area: Rect) -> [Rect; 2] {
    Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(preview_pane_columns(area.width)),
    ])
    .areas(area)
}

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let block = if theme.ascii {
        let border_set = symbols::border::Set {
            vertical_left: "|",
            ..symbols::border::PLAIN
        };
        Block::default()
            .borders(Borders::LEFT)
            .border_set(border_set)
            .border_style(theme.preview_border)
            .padding(Padding::new(1, 1, 0, 0))
    } else {
        Block::default()
            .borders(Borders::LEFT)
            .border_type(BorderType::Plain)
            .border_style(theme.preview_border)
            .padding(Padding::new(1, 1, 0, 0))
    };

    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let header_title = preview_title(state);
    let mut lines: Vec<Line<'_>> = Vec::with_capacity(usize::from(inner.height));
    lines.push(Line::styled(header_title, theme.explorer_header));

    let body_rows = usize::from(inner.height.saturating_sub(1));
    if body_rows > 0 {
        let date_format = state.config.file.ui.date_format.as_str();
        match &state.explorer.preview.content {
            Some(PreviewContent::Directory {
                entries,
                total,
                truncated,
            }) => append_dir_lines(&mut lines, entries, *total, *truncated, body_rows, theme),
            Some(PreviewContent::Text {
                lines: text_lines,
                truncated,
            }) => append_text_lines(
                &mut lines,
                text_lines,
                *truncated,
                body_rows,
                theme,
                !state.config.no_color,
            ),
            Some(PreviewContent::Document { doc, truncated }) => append_doc_lines(
                &mut lines,
                &doc.lines,
                *truncated,
                body_rows,
                theme,
                !state.config.no_color,
            ),
            Some(PreviewContent::PdfPage { total_pages, .. }) => {
                lines.push(kv_line("Type:       ", "PDF document".to_owned(), theme));
                lines.push(kv_line("Pages:      ", total_pages.to_string(), theme));
            }
            Some(PreviewContent::Image {
                format,
                width,
                height,
                size,
                mtime,
                perms,
            }) => {
                lines.push(kv_line("Format:     ", format.label(), theme));
                lines.push(kv_line(
                    "Dimensions: ",
                    format!("{width}{}{height}", theme.symbols.cross),
                    theme,
                ));
                lines.push(kv_line(
                    "Size:       ",
                    format!("{} ({size} B)", format_size(Some(*size))),
                    theme,
                ));
                lines.push(kv_line("Modified:   ", format_mtime(*mtime, date_format), theme));
                lines.push(kv_line(
                    "Perms:      ",
                    format_perms(EntryKind::File, perms.as_ref()),
                    theme,
                ));
            }
            Some(PreviewContent::Metadata(meta)) => {
                append_meta_lines(&mut lines, meta, date_format, theme);
            }
            Some(PreviewContent::Error(err)) => {
                lines.push(Line::styled(err.as_str(), theme.explorer_error));
            }
            None => {
                if state.explorer.preview.loading {
                    lines.push(Line::styled(
                        format!("Loading{}", theme.symbols.ellipsis),
                        theme.explorer_dim,
                    ));
                } else if state.explorer.selected_entry().is_none() {
                    lines.push(Line::styled(NO_SELECTION_LABEL, theme.explorer_dim));
                }
            }
        }
    }

    lines.truncate(usize::from(inner.height));
    frame.render_widget(Paragraph::new(lines), inner);
}

fn preview_title(state: &AppState) -> String {
    if let Some(path) = &state.explorer.preview.path
        && let Some(name) = path.path.file_name()
    {
        return name.to_string_lossy().into_owned();
    }
    if let Some(name) = state.explorer.selected_name() {
        return name.to_owned();
    }
    "Preview".to_owned()
}

fn append_dir_lines<'a>(
    out: &mut Vec<Line<'a>>,
    entries: &'a [PreviewDirEntry],
    total: usize,
    truncated: bool,
    body_rows: usize,
    theme: &Theme,
) {
    if entries.is_empty() {
        out.push(Line::styled(EMPTY_DIR_LABEL, theme.explorer_dim));
        return;
    }

    let has_more = total > body_rows || (truncated && entries.len() >= body_rows);
    let show_count = if has_more && body_rows > 1 {
        (body_rows - 1).min(entries.len())
    } else {
        body_rows.min(entries.len())
    };

    for entry in entries.iter().take(show_count) {
        let style = dir_entry_style(entry, theme);
        let label = if matches!(entry.kind, EntryKind::Dir) {
            format!("{}/", entry.name)
        } else {
            entry.name.clone()
        };
        out.push(Line::styled(label, style));
    }

    if has_more && body_rows > 1 {
        let remaining = total.saturating_sub(show_count);
        let suffix = if remaining > 0 {
            format!("{} and {remaining} more", theme.symbols.ellipsis)
        } else {
            format!("{} (more entries)", theme.symbols.ellipsis)
        };
        out.push(Line::styled(suffix, theme.explorer_dim));
    }
}

fn append_text_lines<'a>(
    out: &mut Vec<Line<'a>>,
    text_lines: &'a [SLine],
    truncated: bool,
    body_rows: usize,
    theme: &Theme,
    color: bool,
) {
    if text_lines.is_empty() {
        out.push(Line::styled(EMPTY_FILE_LABEL, theme.explorer_dim));
        return;
    }

    let reserve_trunc = truncated && body_rows > 1 && text_lines.len() >= body_rows;
    let show_count = if reserve_trunc {
        body_rows - 1
    } else {
        body_rows.min(text_lines.len())
    };

    for line in text_lines.iter().take(show_count) {
        out.push(doc::line(line, color).patch_style(theme.explorer_file));
    }

    if truncated && (reserve_trunc || show_count < body_rows) {
        out.push(Line::styled(TRUNCATED_TEXT_LABEL, theme.explorer_dim));
    }
}

fn append_doc_lines<'a>(
    out: &mut Vec<Line<'a>>,
    doc_lines: &'a [SLine],
    truncated: bool,
    body_rows: usize,
    theme: &Theme,
    color: bool,
) {
    if doc_lines.is_empty() {
        out.push(Line::styled(EMPTY_FILE_LABEL, theme.explorer_dim));
        return;
    }
    let more = truncated || doc_lines.len() > body_rows;
    let shown = if more && body_rows > 1 {
        body_rows - 1
    } else {
        body_rows.min(doc_lines.len())
    };
    out.extend(doc_lines.iter().take(shown).map(|line| doc::line(line, color)));
    if more && body_rows > 1 {
        out.push(Line::styled(READ_THE_REST_LABEL, theme.explorer_dim));
    }
}

fn append_meta_lines<'a>(out: &mut Vec<Line<'a>>, meta: &'a PreviewMeta, date_format: &str, theme: &Theme) {
    out.push(kv_line("Type:       ", meta.type_label.as_str(), theme));
    if let Some(target) = &meta.link_target {
        out.push(kv_line("Target:     ", target.display().to_string(), theme));
    }
    if let Some(size) = meta.size {
        out.push(kv_line(
            "Size:       ",
            format!("{} ({size} B)", format_size(Some(size))),
            theme,
        ));
    }
    out.push(kv_line(
        "Modified:   ",
        format_mtime(meta.mtime, date_format),
        theme,
    ));
    out.push(kv_line(
        "Perms:      ",
        format_perms(meta.kind, meta.perms.as_ref()),
        theme,
    ));
}

fn kv_line<'a>(label: &'static str, value: impl Into<String>, theme: &Theme) -> Line<'a> {
    Line::from(vec![
        Span::styled(label, theme.preview_label),
        Span::styled(value.into(), theme.explorer_file),
    ])
}

fn dir_entry_style(entry: &PreviewDirEntry, theme: &Theme) -> Style {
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
