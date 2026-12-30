use std::path::Path;

use clifexp_platform::path::display_path;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::ui::Theme;
use clifexp_core::state::{AppState, TabKind, ViewMode};

const EXPLORER_CWD_MAX: usize = 32;

struct TabLabel {
    text: String,
    width: usize,
    active: bool,
}

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let max_width = usize::from(area.width);
    let home = state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""));

    let items: Vec<TabLabel> = state
        .tabs
        .tabs
        .iter()
        .enumerate()
        .map(|(idx, tab)| {
            let num = idx + 1;
            let raw = match &tab.kind {
                TabKind::Explorer => {
                    let cwd = display_path(&state.explorer.cwd.path, home, EXPLORER_CWD_MAX);
                    format!("{num}: Explorer {cwd}")
                }
                TabKind::Document(doc) => {
                    let loading = if doc.view.mode == ViewMode::Page {
                        doc.view.pdf.as_ref().is_some_and(|pdf| pdf.loading)
                    } else {
                        doc.view.loading
                    };
                    if loading {
                        format!("{num}: {} *", tab.title)
                    } else {
                        format!("{num}: {}", tab.title)
                    }
                }
                TabKind::Output(out) => {
                    if out.loading {
                        format!("{num}: {} *", tab.title)
                    } else {
                        format!("{num}: {}", tab.title)
                    }
                }
                TabKind::Settings(_) => format!("{num}: {}", tab.title),
            };
            let raw = if theme.ascii {
                crate::ui::ascii_text(&raw).into_owned()
            } else {
                raw
            };
            let active = idx == state.tabs.active;
            let text = if active { format!("[{raw}]") } else { raw };
            let width = text.chars().count();
            TabLabel { text, width, active }
        })
        .collect();

    if items.is_empty() {
        frame.render_widget(Paragraph::new("").style(theme.tab_bar), area);
        return;
    }

    let left_w = theme.symbols.overflow_left.chars().count();
    let right_w = theme.symbols.overflow_right.chars().count();
    let active = state.tabs.active.min(items.len() - 1);
    let (start, end) = visible_window(&items, active, max_width, left_w, right_w);

    let has_left = start > 0;
    let has_right = end + 1 < items.len();
    let mut spans: Vec<Span<'_>> = Vec::new();

    if has_left {
        spans.push(Span::styled(theme.symbols.overflow_left, theme.tab_overflow));
    }

    let marker_w = usize::from(has_left) * left_w + usize::from(has_right) * right_w;
    let avail_for_tabs = max_width.saturating_sub(marker_w);

    for (pos, item) in items[start..=end].iter().enumerate() {
        if pos > 0 {
            spans.push(Span::styled(" ", theme.tab_bar));
        }
        let style = if item.active {
            theme.tab_active
        } else {
            theme.tab_inactive
        };
        let text = if start == end && item.width > avail_for_tabs {
            truncate_tab(&item.text, avail_for_tabs, theme.symbols.ellipsis)
        } else {
            item.text.clone()
        };
        spans.push(Span::styled(text, style));
    }

    if has_right {
        spans.push(Span::styled(theme.symbols.overflow_right, theme.tab_overflow));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)).style(theme.tab_bar), area);
}

fn visible_window(
    items: &[TabLabel],
    active: usize,
    max_width: usize,
    left_w: usize,
    right_w: usize,
) -> (usize, usize) {
    let mut start = active;
    let mut end = active;
    let total = items.len();

    loop {
        let mut expanded = false;
        if end + 1 < total && window_width(items, start, end + 1, total, left_w, right_w) <= max_width {
            end += 1;
            expanded = true;
        }
        if start > 0 && window_width(items, start - 1, end, total, left_w, right_w) <= max_width {
            start -= 1;
            expanded = true;
        }
        if !expanded {
            break;
        }
    }
    (start, end)
}

fn window_width(
    items: &[TabLabel],
    start: usize,
    end: usize,
    total: usize,
    left_w: usize,
    right_w: usize,
) -> usize {
    let tabs_w: usize = items[start..=end].iter().map(|t| t.width).sum();
    let sep_w = end - start;
    let left_marker = if start > 0 { left_w } else { 0 };
    let right_marker = if end + 1 < total { right_w } else { 0 };
    tabs_w + sep_w + left_marker + right_marker
}

fn truncate_tab(text: &str, max_width: usize, ellipsis: &str) -> String {
    if max_width == 0 {
        return String::new();
    }
    let ell_w = ellipsis.chars().count();
    let is_bracketed = text.starts_with('[') && text.ends_with(']');
    if is_bracketed && max_width >= ell_w + 2 {
        let inner = &text[1..text.len() - 1];
        let keep = max_width - ell_w - 2;
        let head: String = inner.chars().take(keep).collect();
        return format!("[{head}{ellipsis}]");
    }
    if max_width <= ell_w {
        return ellipsis.chars().take(max_width).collect();
    }
    let head: String = text.chars().take(max_width - ell_w).collect();
    format!("{head}{ellipsis}")
}
