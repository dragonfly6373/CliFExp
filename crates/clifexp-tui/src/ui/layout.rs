use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use crate::ui::Theme;

pub const MIN_WIDTH: u16 = 40;
pub const MIN_HEIGHT: u16 = 12;
pub const TOO_SMALL_MSG: &str = "Terminal too small";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutAreas {
    pub tabbar: Rect,
    pub viewport: Rect,
    pub panel: Rect,
    pub status: Rect,
    pub cli: Rect,
}

#[must_use]
pub const fn is_too_small(area: Rect) -> bool {
    area.width < MIN_WIDTH || area.height < MIN_HEIGHT
}

#[must_use]
pub fn split(area: Rect, panel_rows: u16) -> LayoutAreas {
    let [tabbar, viewport, panel, status, cli] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(panel_rows),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    LayoutAreas {
        tabbar,
        viewport,
        panel,
        status,
        cli,
    }
}

pub fn render_too_small(frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let [_, middle, _] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    let line = Line::styled(TOO_SMALL_MSG, theme.too_small);
    frame.render_widget(Paragraph::new(line).alignment(Alignment::Center), middle);
}
