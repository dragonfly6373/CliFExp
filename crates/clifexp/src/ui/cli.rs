use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::state::{AppState, CliMode, Focus};
use crate::ui::Theme;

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
    let prompt_w = prompt.chars().count();
    let avail = usize::from(area.width).saturating_sub(prompt_w);
    let cursor_byte = state.cli.cursor.min(state.cli.buffer.len());
    let cursor_chars = state.cli.buffer[..cursor_byte].chars().count();

    let skip = if avail > 0 && cursor_chars >= avail {
        cursor_chars - avail + 1
    } else {
        0
    };
    let visible: String = state.cli.buffer.chars().skip(skip).take(avail).collect();
    let cursor_col = cursor_chars.saturating_sub(skip);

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

