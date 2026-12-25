use clifexp_core::event::AppEvent;
use clifexp_core::state::AppState;
use egui::{Align, Button, Layout, RichText, Stroke, Ui};
use egui_material_icons::icons::{ICON_CLOSE, ICON_DESCRIPTION, ICON_FOLDER, ICON_SETTINGS, ICON_TERMINAL};

use super::header::icon;
use crate::theme;
use crate::view::{self, TabIcon};

pub fn show(ui: &mut Ui, state: &AppState, intents: &mut Vec<AppEvent>) {
    let labels = view::tab_labels(state);
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (label, tab) in labels.iter().zip(&state.tabs.tabs) {
            let glyph = match label.icon {
                TabIcon::Folder => ICON_FOLDER,
                TabIcon::Document => ICON_DESCRIPTION,
                TabIcon::Output => ICON_TERMINAL,
                TabIcon::Settings => ICON_SETTINGS,
            };
            let color = if label.active {
                theme::ACCENT
            } else {
                ui.visuals().weak_text_color()
            };
            let mut title = RichText::new(if label.loading {
                format!("{} …", label.title)
            } else {
                label.title.clone()
            });
            if label.active {
                title = title.strong();
            }
            let response = ui
                .add(Button::new((icon(glyph).color(color), " ", title)).frame(label.active))
                .on_hover_text(tab_hint(label.closable));
            if label.active {
                let rect = response.rect;
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() + 2.0,
                    Stroke::new(2.0, theme::ACCENT),
                );
            }
            if response.clicked() && !label.active {
                intents.push(AppEvent::SelectTab(tab.id));
            }
            if response.middle_clicked() && label.closable {
                intents.push(AppEvent::CloseTab { id: tab.id });
            }
            if label.closable {
                if ui
                    .add(Button::new(icon(ICON_CLOSE).size(14.0)).frame(false))
                    .on_hover_text("Close tab (:q)")
                    .clicked()
                {
                    intents.push(AppEvent::CloseTab { id: tab.id });
                }
                ui.add_space(6.0);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("close tab").weak());
            ui.label(RichText::new(":q").strong());
            ui.label(RichText::new(" · ").weak());
            ui.label(RichText::new("next tab").weak());
            ui.label(RichText::new("Ctrl+Tab").strong());
        });
    });
}

const fn tab_hint(closable: bool) -> &'static str {
    if closable {
        "Switch tab · middle-click to close"
    } else {
        "Explorer (Alt+1)"
    }
}
