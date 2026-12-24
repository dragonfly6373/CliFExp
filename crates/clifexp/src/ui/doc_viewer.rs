use clifexp_core::state::DocView;
use clifexp_render::doc::{SColor, SLine, SStyle, StyledDoc};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Label, RichText, ScrollArea, Stroke, TextStyle, Ui, Visuals};

const ANSI_BASE: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00),
    (0xc0, 0x1c, 0x28),
    (0x26, 0xa2, 0x69),
    (0xa2, 0x73, 0x4c),
    (0x12, 0x48, 0x8b),
    (0xa3, 0x47, 0xba),
    (0x2a, 0xa1, 0xb3),
    (0xd0, 0xcf, 0xcc),
    (0x5e, 0x5c, 0x64),
    (0xf6, 0x61, 0x51),
    (0x33, 0xd1, 0x7a),
    (0xe9, 0xad, 0x0c),
    (0x2a, 0x7b, 0xde),
    (0xc0, 0x61, 0xcb),
    (0x33, 0xc7, 0xde),
    (0xff, 0xff, 0xff),
];

#[must_use]
pub fn ansi_color(index: u8) -> Color32 {
    match index {
        0..=15 => {
            let (r, g, b) = ANSI_BASE[usize::from(index)];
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
pub fn to_color32(color: SColor) -> Color32 {
    match color {
        SColor::Ansi(index) => ansi_color(index),
        SColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

#[must_use]
pub fn text_format(style: SStyle, font: &FontId, visuals: &Visuals) -> TextFormat {
    let mut color = match style.fg {
        Some(fg) => to_color32(fg),
        None if style.bold => visuals.strong_text_color(),
        None => visuals.text_color(),
    };
    if style.dim {
        color = color.gamma_multiply(0.6);
    }
    let background = match style.bg {
        Some(bg) => to_color32(bg),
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
        assert_eq!(ansi_color(0), Color32::BLACK);
        assert_eq!(ansi_color(15), Color32::WHITE);
        assert_eq!(ansi_color(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(ansi_color(196), Color32::from_rgb(255, 0, 0));
        assert_eq!(ansi_color(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(ansi_color(232), Color32::from_gray(8));
        assert_eq!(ansi_color(255), Color32::from_gray(238));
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
