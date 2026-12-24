use clifexp_core::state::AppState;
use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Ui};

use crate::theme;
use crate::view;

pub fn show(ui: &mut Ui, state: &AppState) {
    let status = view::status_view(state);
    ui.horizontal_centered(|ui| {
        let _ = Frame::new()
            .fill(theme::mode_color(status.mode))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin::symmetric(8, 1))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(status.mode.label())
                        .strong()
                        .color(theme::ON_ACCENT),
                );
            });
        ui.add_space(6.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(status.right.join(" · ")).weak());
            ui.add_space(12.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                if let Some((level, text)) = &status.message {
                    ui.label(RichText::new(text).color(theme::message_color(*level)));
                } else {
                    ui.label(status.context.join(" · "));
                    for (key, desc) in &status.hints {
                        ui.add_space(6.0);
                        ui.label(RichText::new(*key).strong());
                        ui.label(RichText::new(*desc).weak());
                    }
                }
            });
        });
    });
}
