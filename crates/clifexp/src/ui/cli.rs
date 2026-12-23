use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, AppState};
use egui::{
    Align, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, TextStyle, Ui, vec2,
};
use egui_material_icons::icons::ICON_TERMINAL;

use super::header::icon;
use crate::theme::{self, ICON_SIZE};
use crate::view::{self, CliView};

const PLACEHOLDER: &str = "Type a command — ls, cd, cp, mv, rm, grep, open …";

pub fn show(ui: &mut Ui, state: &AppState, intents: &mut Vec<AppEvent>) {
    let cli = view::cli_view(state);
    let active = matches!(cli, CliView::Active { .. });
    let stroke = if active {
        Stroke::new(1.5, theme::ACCENT)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    let response = Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_size(vec2(ui.available_width(), ui.available_height()));
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let color = if active {
                    theme::ACCENT
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.label(icon(ICON_TERMINAL).size(ICON_SIZE).color(color));
                ui.add_space(10.0);
                match &cli {
                    CliView::Idle => idle(ui),
                    CliView::Active {
                        prompt,
                        before,
                        after,
                    } => editing(ui, *prompt, before, after),
                }
            });
        })
        .response
        .interact(Sense::click());
    if response.clicked() && !active {
        intents.push(AppEvent::Action(Action::FocusCliCommand));
    }
}

fn idle(ui: &mut Ui) {
    ui.label(RichText::new(PLACEHOLDER).weak());
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new("help").weak());
        ui.label(RichText::new("?").strong());
        ui.label(RichText::new(" · ").weak());
        ui.label(RichText::new("focus").weak());
        ui.label(RichText::new(":").strong());
    });
}

fn editing(ui: &mut Ui, prompt: char, before: &str, after: &str) {
    let font = TextStyle::Monospace.resolve(ui.style());
    let font = FontId::monospace(font.size + 1.0);
    ui.label(
        RichText::new(format!("{prompt} "))
            .font(font.clone())
            .strong()
            .color(theme::ACCENT),
    );
    ui.label(RichText::new(before).font(font.clone()));
    let height = ui.fonts_mut(|f| f.row_height(&font));
    let (rect, _) = ui.allocate_exact_size(vec2(2.0, height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, ui.visuals().text_color());
    ui.label(RichText::new(after).font(font));
}
