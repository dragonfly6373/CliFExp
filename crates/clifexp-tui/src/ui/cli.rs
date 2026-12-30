use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::ui::Theme;
use clifexp_core::state::{AppState, CliMode, ConfirmAction, Focus, Overlay, TabKind, ViewMode};
use ratatui::style::Modifier;

const IDLE_HINT: &str = "Press : for commands, / to filter";
const DOC_IDLE_HINT: &str = "Press : for commands, / to search, n / N for matches";
const PDF_PAGE_IDLE_HINT: &str = "Press : for commands, v for Text view, ]/[ page, +/-/0 zoom, R rotate";

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let Focus::Cli(mode) = state.focus else {
        frame.render_widget(Paragraph::new(idle_line(state, theme)), area);
        return;
    };

    let prompt = match mode {
        CliMode::Command => ": ",
        CliMode::Filter => "/ ",
    };
    let prompt_w = UnicodeWidthStr::width(prompt);
    let avail = usize::from(area.width).saturating_sub(prompt_w);
    let (visible, cursor_col) = visible_slice(&state.cli.buffer, state.cli.cursor, avail);

    let mut spans = vec![
        Span::styled(prompt, theme.cli_prompt),
        Span::styled(visible, theme.cli_text),
    ];
    let shown_to_end = state.cli.buffer.ends_with(visible) && state.cli.cursor == state.cli.buffer.len();
    if let Some(view) = completion_ghost(state).filter(|_| shown_to_end) {
        let room = avail.saturating_sub(UnicodeWidthStr::width(visible));
        let (ghost, _) = visible_slice(view, 0, room);
        spans.push(Span::styled(ghost, theme.cli_hint));
    }
    let line = Line::from(spans);
    frame.render_widget(Paragraph::new(line), area);

    let max_x = area.x.saturating_add(area.width.saturating_sub(1));
    let offset = u16::try_from(prompt_w + cursor_col).unwrap_or(area.width);
    let cx = area.x.saturating_add(offset).min(max_x);
    frame.set_cursor_position(Position::new(cx, area.y));
}

fn completion_ghost(state: &AppState) -> Option<&str> {
    state
        .cli
        .completion
        .as_ref()
        .filter(|view| view.line == state.cli.buffer && !view.ghost.is_empty())
        .map(|view| view.ghost.as_str())
}

fn idle_line<'a>(state: &'a AppState, theme: &Theme) -> Line<'a> {
    if let Overlay::Confirm(confirm) = &state.overlay {
        let keys = if matches!(confirm.action, ConfirmAction::Command { allow_all: true, .. }) {
            " [y]es [n]o [a]ll [c]ancel"
        } else {
            " [y/n]"
        };
        return Line::from(vec![
            Span::styled(confirm.prompt.as_str(), theme.msg_warn),
            Span::styled(keys, theme.cli_hint),
        ]);
    }
    if let Some(caret) = &state.cli.error_caret {
        let line = caret.line.as_str();
        let start = line.floor_char_boundary(caret.start);
        let end = line.floor_char_boundary(caret.end).max(start);
        let marked = if start == end { " " } else { &line[start..end] };
        return Line::from(vec![
            Span::styled(": ", theme.msg_error),
            Span::styled(&line[..start], theme.cli_text),
            Span::styled(
                marked,
                theme
                    .msg_error
                    .add_modifier(Modifier::UNDERLINED | Modifier::REVERSED),
            ),
            Span::styled(&line[end..], theme.cli_text),
        ]);
    }
    if state.output_panel.focused && state.output_panel.shown().is_some() {
        return Line::styled(crate::ui::panel::PANEL_HINT, theme.cli_hint);
    }
    let hint = match &state.tabs.active_tab().kind {
        TabKind::Explorer => IDLE_HINT,
        TabKind::Document(doc) if doc.view.mode == ViewMode::Page => PDF_PAGE_IDLE_HINT,
        TabKind::Document(_) | TabKind::Output(_) => DOC_IDLE_HINT,
        TabKind::Settings(_) => crate::ui::settings::SETTINGS_HINT,
    };
    Line::styled(hint, theme.cli_hint)
}

pub(crate) fn visible_slice(buffer: &str, cursor: usize, avail: usize) -> (&str, usize) {
    if avail == 0 {
        return ("", 0);
    }
    let cursor_byte = cursor.min(buffer.len());
    let cursor_total_w = UnicodeWidthStr::width(&buffer[..cursor_byte]);
    let cursor_char_w = UnicodeSegmentation::graphemes(&buffer[cursor_byte..], true)
        .next()
        .map_or(1, |g| UnicodeWidthStr::width(g).max(1))
        .min(avail);
    let target_skip = (cursor_total_w + cursor_char_w).saturating_sub(avail);

    let mut start_byte = 0;
    let mut skipped_w = 0;
    for (idx, g) in UnicodeSegmentation::grapheme_indices(buffer, true) {
        if skipped_w >= target_skip || idx >= cursor_byte {
            start_byte = idx;
            break;
        }
        skipped_w += UnicodeWidthStr::width(g);
        start_byte = idx + g.len();
    }

    let mut end_byte = start_byte;
    let mut used_w = 0;
    for (idx, g) in UnicodeSegmentation::grapheme_indices(&buffer[start_byte..], true) {
        let w = UnicodeWidthStr::width(g);
        if used_w + w > avail {
            break;
        }
        used_w += w;
        end_byte = start_byte + idx + g.len();
    }

    let cursor_col = cursor_total_w.saturating_sub(skipped_w);
    (&buffer[start_byte..end_byte], cursor_col)
}
