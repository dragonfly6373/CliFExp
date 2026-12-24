use std::sync::OnceLock;

use clifexp_core::state::DocView;
use clifexp_render::doc::{SColor, SLine, SStyle, StyledDoc};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::Theme;
use crate::ascii::quantize;
use crate::term_caps::ColorDepth;

pub const LOADING_TEXT: &str = "Rendering…";

#[must_use]
pub fn style(s: SStyle, color: bool) -> Style {
    let mut style = Style::default();
    if color {
        if let Some(fg) = s.fg.and_then(to_color) {
            style = style.fg(fg);
        }
        if let Some(bg) = s.bg.and_then(to_color) {
            style = style.bg(bg);
        }
    }
    for (on, modifier) in [
        (s.bold, Modifier::BOLD),
        (s.italic, Modifier::ITALIC),
        (s.underline, Modifier::UNDERLINED),
        (s.dim, Modifier::DIM),
    ] {
        if on {
            style = style.add_modifier(modifier);
        }
    }
    style
}

static COLOR_DEPTH: OnceLock<ColorDepth> = OnceLock::new();

pub fn set_color_depth(depth: ColorDepth) {
    let _ = COLOR_DEPTH.set(depth);
}

fn to_color(color: SColor) -> Option<Color> {
    match color {
        SColor::Ansi(index) => Some(Color::Indexed(index)),
        SColor::Rgb(r, g, b) => quantize([r, g, b], *COLOR_DEPTH.get().unwrap_or(&ColorDepth::TrueColor)),
    }
}

#[must_use]
pub fn line(line: &SLine, color: bool) -> Line<'_> {
    Line::from(
        line.spans
            .iter()
            .map(|span| Span::styled(span.text.as_str(), style(span.style, color)))
            .collect::<Vec<_>>(),
    )
}

pub fn render(frame: &mut Frame<'_>, area: Rect, doc: &StyledDoc, scroll: usize, color: bool) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let lines: Vec<Line<'_>> = doc
        .lines
        .iter()
        .skip(scroll)
        .take(usize::from(area.height))
        .map(|sline| line(sline, color))
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

pub fn render_view(frame: &mut Frame<'_>, area: Rect, view: &DocView, theme: &Theme, color: bool) {
    let mut area = area;
    if let Some(banner) = &view.banner
        && area.height > 1
    {
        let row = Rect { height: 1, ..area };
        frame.render_widget(Paragraph::new(Line::styled(banner.as_str(), theme.msg_warn)), row);
        area.y += 1;
        area.height -= 1;
    }
    match (&view.doc, &view.error) {
        (Some(doc), _) => render(frame, area, doc, view.scroll, color),
        (None, Some(error)) => {
            frame.render_widget(
                Paragraph::new(Line::styled(error.as_str(), theme.msg_error)),
                area,
            );
        }
        (None, None) if view.loading => {
            frame.render_widget(
                Paragraph::new(Line::styled(LOADING_TEXT, theme.explorer_dim)),
                area,
            );
        }
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use clifexp_render::doc::SStyle;

    use super::*;

    #[test]
    fn styles_map_colors_and_modifiers_and_drop_colors_without_color() {
        let s = SStyle {
            fg: Some(SColor::Ansi(4)),
            bg: Some(SColor::Rgb(1, 2, 3)),
            bold: true,
            italic: true,
            underline: true,
            dim: true,
            code: true,
        };
        let colored = style(s, true);
        assert_eq!(colored.fg, Some(Color::Indexed(4)));
        assert_eq!(colored.bg, Some(Color::Rgb(1, 2, 3)));
        assert!(
            colored
                .add_modifier
                .contains(Modifier::BOLD | Modifier::ITALIC | Modifier::UNDERLINED | Modifier::DIM)
        );
        let plain = style(s, false);
        assert_eq!((plain.fg, plain.bg), (None, None));
        assert_eq!(plain.add_modifier, colored.add_modifier);
        assert_eq!(style(SStyle::PLAIN, true), Style::default());
    }

    #[test]
    fn line_keeps_one_span_per_styled_span() {
        let mut sline = SLine::new(0);
        sline.push("a", SStyle::PLAIN);
        sline.push(
            "b",
            SStyle {
                bold: true,
                ..SStyle::PLAIN
            },
        );
        let out = line(&sline, true);
        assert_eq!(out.spans.len(), 2);
        assert_eq!(out.spans[1].content, "b");
    }
}
