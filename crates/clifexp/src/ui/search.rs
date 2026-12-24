use std::sync::Arc;

use clifexp_core::event::AppEvent;
use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
use clifexp_core::state::{Action, CliMode, Focus};
use egui::text::CCursor;
use egui::{
    CornerRadius, Id, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetText, pos2, vec2,
};
use egui_material_icons::icons::{ICON_CLOSE, ICON_SEARCH};

use super::DrawCtx;
use super::header::icon;
use crate::shell;
use crate::theme::{self, PILL_HEIGHT, RADIUS_ROW, SEARCH_MAX_WIDTH};

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let palette = theme::palette(ui.visuals());
    let area = ui.max_rect();
    let width = (area.width() - 24.0).clamp(120.0, SEARCH_MAX_WIDTH);
    let entry = Rect::from_center_size(area.center(), vec2(width, PILL_HEIGHT));
    let focused = ctx.state.focus == Focus::Cli(CliMode::Filter);
    let stroke = if focused {
        Stroke::new(2.0, palette.focus)
    } else {
        Stroke::new(1.0, palette.border)
    };
    ui.painter().rect(
        entry,
        CornerRadius::same(RADIUS_ROW),
        palette.pill,
        stroke,
        StrokeKind::Inside,
    );
    let response = ui
        .interact(entry, Id::unique("search-entry"), Sense::click())
        .on_hover_text("Search current folder (/)");
    if response.clicked() && !focused {
        ctx.intents.push(AppEvent::Action(Action::FocusCliFilter));
    }
    let glyph = galley(ui, icon(ICON_SEARCH).size(16.0).color(palette.weak));
    let glyph_pos = pos2(entry.left() + 10.0, entry.center().y - glyph.size().y / 2.0);
    ui.painter().galley(glyph_pos, Arc::clone(&glyph), palette.weak);
    let text_left = glyph_pos.x + glyph.size().x + 8.0;
    let clear_rect = Rect::from_center_size(pos2(entry.right() - 18.0, entry.center().y), vec2(24.0, 24.0));
    let content = Rect::from_min_max(
        pos2(text_left, entry.top()),
        pos2(clear_rect.left() - 4.0, entry.bottom()),
    );
    let view = shell::search_view(ctx.state);
    let painter = ui.painter().with_clip_rect(content);
    if view.text.is_empty() {
        let hint = galley(ui, RichText::new("Search current folder").color(palette.weak));
        painter.galley(
            pos2(content.left(), content.center().y - hint.size().y / 2.0),
            hint,
            palette.weak,
        );
    }
    let text = galley(ui, RichText::new(&view.text).color(palette.text));
    let origin_y = content.center().y - text.size().y / 2.0;
    let mut shift = 0.0;
    if let Some(cursor) = view.cursor {
        let chars = view.text[..cursor].chars().count();
        let caret = text.pos_from_cursor(CCursor::new(chars));
        shift = (content.width() - caret.max.x - 4.0).min(0.0);
        let caret = caret.translate(vec2(content.left() + shift, origin_y));
        painter.rect_filled(
            Rect::from_min_size(caret.min, vec2(2.0, caret.height())),
            0.0,
            palette.text,
        );
    }
    painter.galley(pos2(content.left() + shift, origin_y), text, palette.text);
    if !view.text.is_empty() {
        let clear = ui
            .interact(clear_rect, Id::unique("search-clear"), Sense::click())
            .on_hover_text("Clear search (Esc)");
        if clear.hovered() {
            ui.painter()
                .rect_filled(clear_rect, CornerRadius::same(12), palette.hover);
        }
        let mark = galley(ui, icon(ICON_CLOSE).size(16.0).color(palette.weak));
        ui.painter()
            .galley(clear_rect.center() - mark.size() / 2.0, mark, palette.weak);
        if clear.clicked() {
            if focused {
                ctx.intents
                    .push(AppEvent::Key(KeyInput::new(KeyCode::Esc, KeyModifiers::NONE)));
            } else {
                ctx.intents.push(AppEvent::Action(Action::ClearFilter));
            }
        }
    }
}

fn galley(ui: &Ui, text: impl Into<WidgetText>) -> Arc<egui::Galley> {
    text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Body,
    )
}
