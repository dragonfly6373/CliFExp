use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::ui::Theme;
use clifexp_core::state::{AppState, CliMode, Focus};

const IDLE_HINT: &str = "Press : for commands, / to filter";

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let Focus::Cli(mode) = state.focus else {
        let line = Line::styled(IDLE_HINT, theme.cli_hint);
        frame.render_widget(Paragraph::new(line), area);
        return;
    };

    let prompt = match mode {
        CliMode::Command => ": ",
        CliMode::Filter => "/ ",
    };
    let prompt_w = UnicodeWidthStr::width(prompt);
    let avail = usize::from(area.width).saturating_sub(prompt_w);
    let (visible, cursor_col) = visible_slice(&state.cli.buffer, state.cli.cursor, avail);

    let line = Line::from(vec![
        Span::styled(prompt, theme.cli_prompt),
        Span::styled(visible, theme.cli_text),
    ]);
    frame.render_widget(Paragraph::new(line), area);

    let max_x = area.x.saturating_add(area.width.saturating_sub(1));
    let offset = u16::try_from(prompt_w + cursor_col).unwrap_or(area.width);
    let cx = area.x.saturating_add(offset).min(max_x);
    frame.set_cursor_position(Position::new(cx, area.y));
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
