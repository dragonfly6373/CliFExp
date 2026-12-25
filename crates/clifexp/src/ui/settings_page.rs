use clifexp_core::event::AppEvent;
use clifexp_core::state::{
    AppState, MessageLevel, SettingId, SettingsState, setting_choices, setting_current, settings_for,
};
use egui::{Align, Button, ComboBox, Frame, Layout, Margin, RichText, ScrollArea, Ui, vec2};

const PAGE_WIDTH: f32 = 640.0;
const SEGMENTED_MAX: usize = 3;
const LABEL_WIDTH: f32 = 220.0;

pub fn show(ui: &mut Ui, state: &AppState, settings: SettingsState, intents: &mut Vec<AppEvent>) {
    let rows = settings_for(true);
    let cursor = settings.cursor.min(rows.len().saturating_sub(1));
    let fill = ui.visuals().selection.bg_fill.gamma_multiply(0.25);
    let _ = ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let _ = Frame::new()
            .inner_margin(Margin::symmetric(24, 20))
            .show(ui, |ui| {
                ui.set_max_width(PAGE_WIDTH);
                let _ = ui.heading("Settings");
                ui.add_space(12.0);
                for (index, &id) in rows.iter().enumerate() {
                    let frame = Frame::new()
                        .inner_margin(Margin::symmetric(10, 8))
                        .corner_radius(6.0)
                        .fill(if index == cursor {
                            fill
                        } else {
                            egui::Color32::TRANSPARENT
                        });
                    let _ = frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        row(ui, state, id, intents);
                    });
                    ui.add_space(4.0);
                }
                ui.add_space(12.0);
                let saved = state.config_path.as_ref().map_or_else(
                    || "Changes last for this session: there is no config file location".to_owned(),
                    |path| format!("Changes are saved to {}", path.display()),
                );
                let _ = ui.label(RichText::new(saved).weak());
            });
    });
}

fn row(ui: &mut Ui, state: &AppState, id: SettingId, intents: &mut Vec<AppEvent>) {
    let choices = setting_choices(id);
    let current = setting_current(&state.config.file, id);
    ui.horizontal(|ui| {
        let _ = ui.allocate_ui_with_layout(
            vec2(LABEL_WIDTH, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(LABEL_WIDTH);
                let _ = ui.label(RichText::new(id.label()).strong());
            },
        );
        if choices.len() <= SEGMENTED_MAX {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, choice) in choices.iter().enumerate() {
                if ui
                    .add(Button::selectable(index == current, choice.as_str()))
                    .clicked()
                    && index != current
                {
                    intents.push(AppEvent::SetSetting { id, index });
                }
            }
        } else {
            let _ = ComboBox::from_id_salt(("setting", id.label()))
                .selected_text(choices[current].as_str())
                .show_ui(ui, |ui| {
                    for (index, choice) in choices.iter().enumerate() {
                        if ui.selectable_label(index == current, choice.as_str()).clicked()
                            && index != current
                        {
                            intents.push(AppEvent::SetSetting { id, index });
                        }
                    }
                });
        }
    });
    let _ = ui.label(RichText::new(id.help()).weak().small());
    if id == SettingId::Appearance
        && let Some(note) = crate::theme::env_override_note()
    {
        let _ = ui.label(
            RichText::new(note)
                .small()
                .color(crate::theme::message_color(MessageLevel::Warn)),
        );
    }
}
