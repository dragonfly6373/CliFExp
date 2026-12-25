use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use clifexp_core::state::AppState;

use crate::ui::{Theme, ascii_text, doc};

pub const PANEL_HINT: &str =
    "Press : for commands, / to search, Enter: Open, o: Browser, y: Copy, v: Select, t: Tab, Esc: Close";

#[must_use]
pub fn controls(state: &AppState) -> &'static str {
    if state.commands.running.is_empty() {
        "r: Re-run  t: Open in Tab  Esc: Close"
    } else {
        "running…  Ctrl+C: Stop"
    }
}

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    let Some(out) = state.output_panel.shown() else {
        return;
    };
    if area.height == 0 {
        return;
    }
    let [title, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let focused = state.output_panel.focused;
    frame.buffer_mut().set_style(title, theme.tab_bar);
    let count = out.lines.len();
    let noun = if count == 1 { "line" } else { "lines" };
    let header = format!(" $ {} ", out.command);
    let header_style = if focused { theme.tab_active } else { theme.tab_bar };
    let left = Line::from(vec![
        Span::styled(ascii_or(theme, &header), header_style),
        Span::styled(format!(" {count} {noun}"), theme.tab_bar),
    ]);
    let right = Line::styled(ascii_or(theme, &format!("{} ", controls(state))), theme.tab_bar);
    let right_width = u16::try_from(right.width()).unwrap_or(u16::MAX).min(title.width);
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(right_width)]).areas(title);
    frame.render_widget(Paragraph::new(left), left_area);
    frame.render_widget(Paragraph::new(right).alignment(Alignment::Right), right_area);

    doc::render(
        frame,
        body,
        &out.doc,
        out.scroll,
        &out.search,
        theme,
        !state.config.no_color,
    );
    if let Some((first, last)) = state.output_panel.selection() {
        for line in first..=last {
            doc::mark_row(frame, body, line, out.scroll, theme.doc_match);
        }
    }
    if focused {
        doc::mark_row(frame, body, out.cursor, out.scroll, theme.explorer_selected);
    }
}

fn ascii_or(theme: &Theme, text: &str) -> String {
    if theme.ascii {
        ascii_text(text).into_owned()
    } else {
        text.to_owned()
    }
}
