use std::sync::OnceLock;

use clifexp_core::state::{DocSearch, DocView, ViewMode, toc_columns};
use clifexp_render::doc::{SColor, SLine, SStyle, StyledDoc};
use clifexp_render::pdf::PageRenderResult;
use clifexp_render::search::{Hit, pieces};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::Theme;
use crate::ascii::quantize;
use crate::image::{ImageView, Protocol};
use crate::term_caps::ColorDepth;

pub const LOADING_TEXT: &str = "Rendering…";
pub const TOC_TITLE: &str = "Contents";
pub const TOC_EMPTY: &str = "No headings";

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
        (s.strike, Modifier::CROSSED_OUT),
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

#[must_use]
pub fn searched_line<'a>(
    sline: &'a SLine,
    search: &DocSearch,
    index: usize,
    theme: &Theme,
    color: bool,
) -> Line<'a> {
    if search.matches.is_empty() {
        return line(sline, color);
    }
    let hits = search.hits(index);
    if hits.is_empty() {
        return line(sline, color);
    }
    Line::from(
        pieces(sline, &hits)
            .into_iter()
            .map(|piece| {
                let base = style(piece.style, color);
                let style = match piece.hit {
                    None => base,
                    Some(Hit::Match) => base.patch(theme.doc_match),
                    Some(Hit::Current) => base.patch(theme.doc_match_current),
                };
                Span::styled(piece.text, style)
            })
            .collect::<Vec<_>>(),
    )
}

pub fn render(
    frame: &mut Frame<'_>,
    area: Rect,
    doc: &StyledDoc,
    scroll: usize,
    search: &DocSearch,
    theme: &Theme,
    color: bool,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let lines: Vec<Line<'_>> = doc
        .lines
        .iter()
        .enumerate()
        .skip(scroll)
        .take(usize::from(area.height))
        .map(|(index, sline)| searched_line(sline, search, index, theme, color))
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

pub fn mark_row(frame: &mut Frame<'_>, area: Rect, line: usize, scroll: usize, style: Style) {
    let Some(offset) = line.checked_sub(scroll) else {
        return;
    };
    let Ok(offset) = u16::try_from(offset) else {
        return;
    };
    if offset >= area.height {
        return;
    }
    let row = Rect {
        y: area.y + offset,
        height: 1,
        ..area
    };
    frame.buffer_mut().set_style(row, style);
}

#[must_use]
pub fn body_area(area: Rect, view: &DocView) -> Rect {
    let mut area = area;
    if view.banner.is_some() && area.height > 1 {
        area.y += 1;
        area.height -= 1;
    }
    if view.toc_visible {
        let columns = u16::try_from(toc_columns(usize::from(area.width))).unwrap_or(area.width);
        area.x += columns;
        area.width = area.width.saturating_sub(columns);
    }
    area
}

pub fn render_view(
    frame: &mut Frame<'_>,
    area: Rect,
    view: &DocView,
    theme: &Theme,
    color: bool,
    images: &mut ImageView,
) {
    let mut area = area;
    if let Some(banner) = &view.banner
        && area.height > 1
    {
        let row = Rect { height: 1, ..area };
        frame.render_widget(Paragraph::new(Line::styled(banner.as_str(), theme.msg_warn)), row);
        area.y += 1;
        area.height -= 1;
    }
    if view.toc_visible {
        let columns = u16::try_from(toc_columns(usize::from(area.width))).unwrap_or(area.width);
        let panel = Rect {
            width: columns,
            ..area
        };
        render_toc(frame, panel, view, theme);
        area.x += columns;
        area.width -= columns;
    }
    if view.mode == ViewMode::Page {
        render_pdf_page(frame, area, view, theme, images);
        return;
    }
    match (&view.doc, &view.error) {
        (Some(doc), _) => render(frame, area, doc, view.scroll, &view.search, theme, color),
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

fn render_pdf_page(frame: &mut Frame<'_>, area: Rect, view: &DocView, theme: &Theme, images: &mut ImageView) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    if images.support.protocol == Protocol::None {
        let msg = if theme.ascii {
            "image preview is off (image.protocol = none) - press v for Text view"
        } else {
            "image preview is off (image.protocol = none) — press v for Text view"
        };
        centered_lines(frame, area, vec![Line::styled(msg, theme.modal_hint)]);
        return;
    }
    let Some(pdf) = view.pdf.as_deref() else {
        let loading = if theme.ascii { "Rendering..." } else { LOADING_TEXT };
        centered_lines(frame, area, vec![Line::styled(loading, theme.explorer_dim)]);
        return;
    };
    if let Some(error) = &pdf.error {
        centered_lines(frame, area, vec![Line::styled(error.as_str(), theme.msg_error)]);
        return;
    }
    if pdf.loading || pdf.page_sizes.is_empty() {
        let loading = if theme.ascii { "Rendering..." } else { LOADING_TEXT };
        centered_lines(frame, area, vec![Line::styled(loading, theme.explorer_dim)]);
        return;
    }
    let Some(cached) = pdf.rendered_pages.get(&pdf.current_page) else {
        let loading = if theme.ascii { "Rendering..." } else { LOADING_TEXT };
        centered_lines(frame, area, vec![Line::styled(loading, theme.explorer_dim)]);
        return;
    };
    match cached.result.as_ref() {
        PageRenderResult::Rendered(page) => {
            images.render_pdf_page(pdf, &cached.result, page, area, frame.buffer_mut());
        }
        PageRenderResult::Placeholder(placeholder) => {
            centered_lines(
                frame,
                area,
                vec![
                    Line::styled(placeholder.message.as_str(), theme.msg_warn),
                    Line::styled(placeholder.hint, theme.explorer_dim),
                    Line::styled("Press v for Text view", theme.modal_hint),
                ],
            );
        }
    }
}

fn centered_lines(frame: &mut Frame<'_>, area: Rect, lines: Vec<Line<'_>>) {
    let height = u16::try_from(lines.len()).unwrap_or(area.height).min(area.height);
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        row,
    );
}

fn render_toc(frame: &mut Frame<'_>, area: Rect, view: &DocView, theme: &Theme) {
    if area.width < 2 || area.height == 0 {
        return;
    }
    let text = usize::from(area.width - 1);
    let rule = if theme.ascii { "|" } else { "│" };
    let rows = usize::from(area.height);
    let mut lines = vec![Line::styled(clip(TOC_TITLE, text, theme), theme.explorer_header)];
    let items: Vec<(u8, &str)> = if view.mode == ViewMode::Page {
        view.pdf.as_deref().map_or_default(|pdf| {
            pdf.outline
                .iter()
                .map(|item| (item.level, item.title.as_str()))
                .collect()
        })
    } else {
        view.doc.as_ref().map_or_default(|doc| {
            doc.outline
                .iter()
                .map(|item| (item.level, item.title.as_str()))
                .collect()
        })
    };
    if items.is_empty() {
        lines.push(Line::styled(clip(TOC_EMPTY, text, theme), theme.explorer_dim));
    }
    let active = view.active_section();
    let visible = rows.saturating_sub(1).max(1);
    let focus = if view.toc_focus {
        view.toc_cursor
    } else {
        active.unwrap_or(0)
    };
    let first = focus.saturating_sub(visible - 1);
    for (index, (level, title)) in items.iter().enumerate().skip(first).take(visible) {
        let indent = "  ".repeat(usize::from(level.saturating_sub(1)).min(4));
        let label = clip(&format!("{indent}{title}"), text, theme);
        let style = if view.toc_focus && index == view.toc_cursor {
            theme.explorer_selected
        } else if Some(index) == active {
            theme.explorer_dir
        } else {
            theme.explorer_file
        };
        lines.push(Line::styled(label, style));
    }
    let body = Rect {
        width: area.width - 1,
        ..area
    };
    frame.render_widget(Paragraph::new(lines), body);
    let edge = Rect {
        x: area.x + area.width - 1,
        width: 1,
        ..area
    };
    let bar: Vec<Line<'_>> = (0..rows)
        .map(|_| Line::styled(rule, theme.preview_border))
        .collect();
    frame.render_widget(Paragraph::new(bar), edge);
}

fn clip(text: &str, width: usize, theme: &Theme) -> String {
    if text.width() <= width {
        return text.to_owned();
    }
    let ellipsis = theme.symbols.ellipsis;
    let budget = width.saturating_sub(ellipsis.width());
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let cell = ch.width().unwrap_or(0);
        if used + cell > budget {
            break;
        }
        used += cell;
        out.push(ch);
    }
    out.push_str(ellipsis);
    out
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
            strike: true,
        };
        let colored = style(s, true);
        assert_eq!(colored.fg, Some(Color::Indexed(4)));
        assert_eq!(colored.bg, Some(Color::Rgb(1, 2, 3)));
        assert!(colored.add_modifier.contains(
            Modifier::BOLD | Modifier::ITALIC | Modifier::UNDERLINED | Modifier::DIM | Modifier::CROSSED_OUT
        ));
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
