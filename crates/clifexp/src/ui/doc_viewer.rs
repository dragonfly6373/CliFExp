use clifexp_core::state::{DocSearch, DocView, OutputTabState, ViewMode};
use clifexp_render::doc::{SColor, SLine, SStyle, StyledDoc};
use clifexp_render::search::{Hit, pieces};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Button, Color32, CursorIcon, FontId, Label, RichText, ScrollArea, Sense, Stroke, TextStyle, Ui, Visuals,
    vec2,
};

const MEASURE: &str = "MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM";
const MEASURE_LEN: f32 = 40.0;

const ANSI_LIGHT: [(u8, u8, u8); 16] = [
    (0x24, 0x1f, 0x31),
    (0xc0, 0x1c, 0x28),
    (0x1c, 0x7c, 0x46),
    (0x9c, 0x5c, 0x00),
    (0x1a, 0x5f, 0xb4),
    (0x81, 0x3d, 0x9c),
    (0x0f, 0x7c, 0x8a),
    (0x5e, 0x5c, 0x64),
    (0x77, 0x76, 0x7b),
    (0xe0, 0x1b, 0x24),
    (0x26, 0xa2, 0x69),
    (0xb5, 0x83, 0x00),
    (0x35, 0x84, 0xe4),
    (0x91, 0x41, 0xac),
    (0x16, 0x93, 0xa5),
    (0x3d, 0x38, 0x46),
];

const ANSI_DARK: [(u8, u8, u8); 16] = [
    (0x5e, 0x5c, 0x64),
    (0xf6, 0x61, 0x51),
    (0x57, 0xe3, 0x89),
    (0xf8, 0xe4, 0x5c),
    (0x62, 0xa0, 0xea),
    (0xdc, 0x8a, 0xdd),
    (0x5b, 0xc8, 0xaf),
    (0xd0, 0xcf, 0xcc),
    (0x9a, 0x99, 0x96),
    (0xff, 0x7b, 0x63),
    (0x8f, 0xf0, 0xa4),
    (0xf9, 0xf0, 0x6b),
    (0x99, 0xc1, 0xf1),
    (0xf0, 0xaa, 0xf0),
    (0x93, 0xdd, 0xc2),
    (0xff, 0xff, 0xff),
];

#[must_use]
pub fn ansi_color(index: u8, dark: bool) -> Color32 {
    match index {
        0..=15 => {
            let base = if dark { &ANSI_DARK } else { &ANSI_LIGHT };
            let (r, g, b) = base[usize::from(index)];
            Color32::from_rgb(r, g, b)
        }
        16..=231 => {
            let cube = index - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(level(cube / 36), level((cube / 6) % 6), level(cube % 6))
        }
        _ => Color32::from_gray(8 + (index - 232) * 10),
    }
}

#[must_use]
pub fn to_color32(color: SColor, dark: bool) -> Color32 {
    match color {
        SColor::Ansi(index) => ansi_color(index, dark),
        SColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

#[must_use]
pub fn text_format(style: SStyle, font: &FontId, visuals: &Visuals) -> TextFormat {
    let mut color = match style.fg {
        Some(fg) => to_color32(fg, visuals.dark_mode),
        None if style.bold => visuals.strong_text_color(),
        None => visuals.text_color(),
    };
    if style.dim {
        color = color.gamma_multiply(0.6);
    }
    let background = match style.bg {
        Some(bg) => to_color32(bg, visuals.dark_mode),
        None if style.code => visuals.faint_bg_color,
        None => Color32::TRANSPARENT,
    };
    TextFormat {
        font_id: font.clone(),
        color,
        background,
        italics: style.italic,
        underline: if style.underline {
            Stroke::new(1.0, color)
        } else {
            Stroke::NONE
        },
        strikethrough: if style.strike {
            Stroke::new(1.0, color)
        } else {
            Stroke::NONE
        },
        ..TextFormat::default()
    }
}

#[must_use]
pub fn layout_line(line: &SLine, font: &FontId, visuals: &Visuals) -> LayoutJob {
    let mut job = LayoutJob::default();
    for span in &line.spans {
        job.append(&span.text, 0.0, text_format(span.style, font, visuals));
    }
    job
}

#[must_use]
pub fn searched_job(
    line: &SLine,
    search: &DocSearch,
    index: usize,
    font: &FontId,
    visuals: &Visuals,
) -> LayoutJob {
    let hits = if search.matches.is_empty() {
        Vec::new()
    } else {
        search.hits(index)
    };
    if hits.is_empty() {
        return layout_line(line, font, visuals);
    }
    let mut job = LayoutJob::default();
    for piece in pieces(line, &hits) {
        let mut format = text_format(piece.style, font, visuals);
        match piece.hit {
            None => {}
            Some(Hit::Match) => format.background = match_fill(visuals),
            Some(Hit::Current) => {
                format.background = visuals.selection.bg_fill;
                format.color = visuals.selection.stroke.color;
            }
        }
        job.append(piece.text, 0.0, format);
    }
    job
}

#[must_use]
pub fn match_fill(visuals: &Visuals) -> Color32 {
    visuals.warn_fg_color.gamma_multiply(0.35)
}

pub fn show(ui: &mut Ui, id: &str, doc: &StyledDoc, scroll: usize) {
    let font = TextStyle::Monospace.resolve(ui.style());
    let row_height = ui.text_style_height(&TextStyle::Monospace);
    let visuals = ui.visuals().clone();
    let lines = &doc.lines[scroll.min(doc.len())..];
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let _ = ScrollArea::both()
            .id_salt(id)
            .auto_shrink([false, false])
            .show_rows(ui, row_height, lines.len(), |ui, range| {
                for line in &lines[range] {
                    if line.spans.is_empty() {
                        ui.add_space(row_height);
                    } else {
                        let _ = ui.add(Label::new(layout_line(line, &font, &visuals)).extend());
                    }
                }
            });
    });
}

pub fn show_output(ui: &mut Ui, out: &OutputTabState) -> Option<(usize, bool)> {
    let Some(cursor) = out.link_cursor() else {
        show(ui, "output", &out.doc, out.scroll);
        return None;
    };
    let font = TextStyle::Monospace.resolve(ui.style());
    let row_height = ui.text_style_height(&TextStyle::Monospace);
    let visuals = ui.visuals().clone();
    let fill = visuals.selection.bg_fill.gamma_multiply(0.45);
    let start = out.scroll.min(out.doc.len());
    let lines = &out.doc.lines[start..];
    let mut clicked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let _ = ScrollArea::both()
            .id_salt("output")
            .auto_shrink([false, false])
            .show_rows(ui, row_height, lines.len(), |ui, range| {
                for index in range {
                    let line = start + index;
                    let galley = ui
                        .painter()
                        .layout_job(layout_line(&lines[index], &font, &visuals));
                    let width = ui.available_width().max(galley.size().x);
                    let (rect, response) = ui.allocate_exact_size(vec2(width, row_height), Sense::click());
                    if line == cursor {
                        ui.painter().rect_filled(rect, 0.0, fill);
                    }
                    ui.painter().galley(rect.min, galley, visuals.text_color());
                    let linked = out.links.iter().any(|link| link.line == line);
                    let response = if linked {
                        response.on_hover_cursor(CursorIcon::PointingHand)
                    } else {
                        response
                    };
                    if response.double_clicked() {
                        clicked = Some((line, true));
                    } else if response.clicked() {
                        clicked = Some((line, false));
                    }
                }
            });
    });
    clicked
}

#[must_use]
pub fn char_width(ui: &Ui) -> f32 {
    let font = TextStyle::Monospace.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(MEASURE.to_owned(), font, Color32::WHITE)
        .size()
        .x
        / MEASURE_LEN
}

#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn columns(width: f32, char_width: f32) -> usize {
    (width / char_width.max(1.0)).floor().max(1.0) as usize
}

pub fn view_switch(ui: &mut Ui, current: ViewMode) -> Option<ViewMode> {
    let mut picked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for mode in [ViewMode::Source, ViewMode::Formatted].into_iter().rev() {
            let label = match mode {
                ViewMode::Formatted => "Formatted",
                ViewMode::Source => "Source",
                ViewMode::Page => "Page",
                ViewMode::Text => "Text",
            };
            let hint = format!("Show the {} view (v)", mode.name());
            if ui
                .add(Button::selectable(mode == current, label).small())
                .on_hover_text(hint)
                .clicked()
                && mode != current
            {
                picked = Some(mode);
            }
        }
    });
    picked
}

pub fn pdf_view_switch(ui: &mut Ui, current: ViewMode) -> Option<ViewMode> {
    let mut picked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for mode in [ViewMode::Page, ViewMode::Text] {
            let label = match mode {
                ViewMode::Page => "Page",
                _ => "Text",
            };
            let hint = format!("Show the {} view (v)", mode.name());
            if ui
                .add(Button::selectable(mode == current, label).small())
                .on_hover_text(hint)
                .clicked()
                && mode != current
            {
                picked = Some(mode);
            }
        }
    });
    picked
}

pub fn show_view(ui: &mut Ui, id: &str, view: &DocView) {
    match (&view.doc, &view.error) {
        (Some(doc), _) => show(ui, id, doc, view.scroll),
        (None, Some(error)) => {
            let _ = ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
        }
        (None, None) if view.loading => {
            let _ = ui.label(RichText::new("Rendering…").weak());
        }
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_palette_covers_base_cube_and_grays() {
        assert_eq!(ansi_color(15, true), Color32::WHITE);
        assert_eq!(ansi_color(16, true), Color32::from_rgb(0, 0, 0));
        assert_eq!(ansi_color(196, false), Color32::from_rgb(255, 0, 0));
        assert_eq!(ansi_color(231, true), Color32::from_rgb(255, 255, 255));
        assert_eq!(ansi_color(232, false), Color32::from_gray(8));
        assert_eq!(ansi_color(255, true), Color32::from_gray(238));
    }

    #[test]
    fn base_colors_stay_readable_on_their_theme_background() {
        let luma = |color: Color32| {
            0.2126 * f32::from(color.r()) + 0.7152 * f32::from(color.g()) + 0.0722 * f32::from(color.b())
        };
        for index in 1..=14 {
            assert!(luma(ansi_color(index, false)) < 170.0, "light {index}");
            assert!(luma(ansi_color(index, true)) > 90.0, "dark {index}");
        }
    }

    #[test]
    fn text_format_maps_style_flags() {
        let visuals = Visuals::dark();
        let font = FontId::monospace(13.0);
        let plain = text_format(SStyle::PLAIN, &font, &visuals);
        assert_eq!(plain.color, visuals.text_color());
        assert_eq!(plain.background, Color32::TRANSPARENT);
        assert!(!plain.italics);

        let bold = text_format(
            SStyle {
                bold: true,
                ..SStyle::PLAIN
            },
            &font,
            &visuals,
        );
        assert_eq!(bold.color, visuals.strong_text_color());

        let styled = text_format(
            SStyle {
                fg: Some(SColor::Rgb(1, 2, 3)),
                italic: true,
                underline: true,
                code: true,
                ..SStyle::PLAIN
            },
            &font,
            &visuals,
        );
        assert_eq!(styled.color, Color32::from_rgb(1, 2, 3));
        assert_eq!(styled.background, visuals.faint_bg_color);
        assert!(styled.italics);
        assert_eq!(styled.underline, Stroke::new(1.0, Color32::from_rgb(1, 2, 3)));
    }

    #[test]
    fn layout_line_has_one_section_per_span() {
        let mut line = SLine::new(0);
        line.push("ab", SStyle::PLAIN);
        line.push(
            "cd",
            SStyle {
                italic: true,
                ..SStyle::PLAIN
            },
        );
        let job = layout_line(&line, &FontId::monospace(13.0), &Visuals::light());
        assert_eq!(job.text, "abcd");
        assert_eq!(job.sections.len(), 2);
        assert!(job.sections[1].format.italics);
    }
}
