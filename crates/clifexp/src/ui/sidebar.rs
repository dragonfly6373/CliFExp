use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, AppState, SettingId, setting_choices, setting_current};
use egui::{
    Align, Button, CornerRadius, Id, Label, Layout, Popup, RichText, ScrollArea, Ui, UiBuilder, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ADD, ICON_CODE, ICON_DESCRIPTION, ICON_DESKTOP_WINDOWS, ICON_DOWNLOAD, ICON_HARD_DRIVE, ICON_HOME,
    ICON_IMAGE, ICON_MENU, ICON_MOVIE, ICON_MUSIC_NOTE, ICON_REMOVE, ICON_SEARCH,
};

use super::DrawCtx;
use super::header::{self, flat_icon, icon};
use crate::places::{self, Place, PlaceIcon, Places};
use crate::shell::{self, AppMenuAction};
use crate::theme::{self, HEADER_HEIGHT, ICON_SIZE, RADIUS_ROW, ROW_HEIGHT};

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>, decorations: bool) {
    let width = ui.available_width();
    let strip = egui::Rect::from_min_size(ui.max_rect().min, vec2(width, HEADER_HEIGHT));
    let _ = ui.scope_builder(
        UiBuilder::new()
            .max_rect(strip)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if decorations {
                header::drag_area(ui, Id::unique("sidebar-drag"));
            }
            if flat_icon(ui, ICON_SEARCH, true, "Search current folder (/)").clicked() {
                ctx.intents.push(AppEvent::Action(Action::FocusCliFilter));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                app_menu(ui, ctx);
                ui.centered_and_justified(|ui| {
                    ui.add(Label::new(RichText::new("CliFExp").strong()).selectable(false));
                });
            });
        },
    );
    places_list(ui, ctx.state, &ctx.ui_state.places, ctx.intents);
}

fn app_menu(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let button = flat_icon(ui, ICON_MENU, true, "Main menu");
    let _ = Popup::menu(&button).show(|ui| {
        ui.set_min_width(240.0);
        zoom_row(ui);
        appearance_row(ui, ctx);
        ui.separator();
        let mut section = None;
        for item in shell::app_menu(true) {
            if section.is_some_and(|s| s != item.section) {
                ui.separator();
            }
            section = Some(item.section);
            let response = ui.add_enabled(
                item.enabled,
                Button::new(item.label)
                    .shortcut_text(RichText::new(item.hint).weak())
                    .frame_when_inactive(false)
                    .min_size(vec2(ui.available_width(), 28.0)),
            );
            if response.clicked() {
                match item.action {
                    AppMenuAction::Help => ctx.intents.push(AppEvent::Action(Action::OpenHelp)),
                    AppMenuAction::About => ctx.ui_state.about_open = true,
                    AppMenuAction::Quit => ctx.intents.push(AppEvent::Action(Action::Quit)),
                    AppMenuAction::Shortcuts => ctx.open_shortcuts(),
                    AppMenuAction::Preferences => ctx.intents.push(AppEvent::Action(Action::OpenSettings)),
                    AppMenuAction::Undo | AppMenuAction::Redo => {}
                }
                ui.close();
            }
        }
    });
}

fn zoom_row(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label("Zoom");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if flat_icon(ui, ICON_ADD, true, "Zoom in (Ctrl++)").clicked() {
                egui::gui_zoom::zoom_in(ui.ctx());
            }
            if ui
                .add(Button::new(zoom_label(ui.ctx().zoom_factor())).frame_when_inactive(false))
                .on_hover_text("Reset zoom (Ctrl+0)")
                .clicked()
            {
                ui.ctx().set_zoom_factor(1.0);
            }
            if flat_icon(ui, ICON_REMOVE, true, "Zoom out (Ctrl+-)").clicked() {
                egui::gui_zoom::zoom_out(ui.ctx());
            }
        });
    });
}

fn appearance_row(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let current = setting_current(&ctx.state.config.file, SettingId::Appearance);
    ui.horizontal(|ui| {
        ui.label("Style");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, choice) in setting_choices(SettingId::Appearance).iter().enumerate().rev() {
                if ui
                    .add(Button::selectable(index == current, capitalized(choice)))
                    .on_hover_text(theme::appearance_hint(index))
                    .clicked()
                    && index != current
                {
                    ctx.intents.push(AppEvent::SetSetting {
                        id: SettingId::Appearance,
                        index,
                    });
                }
            }
        });
    });
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

#[allow(clippy::cast_possible_truncation)]
fn zoom_label(factor: f32) -> String {
    format!("{}%", (factor * 100.0).round() as i32)
}

fn places_list(ui: &mut Ui, state: &AppState, places: &Places, intents: &mut Vec<AppEvent>) {
    let cwd = &state.explorer.cwd.path;
    let all: Vec<&Place> = places.places.iter().chain(&places.devices).collect();
    let active = places::active_index(all.iter().copied(), cwd);
    let palette = theme::palette(ui.visuals());
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(2.0);
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (idx, place) in all.iter().enumerate() {
                if idx == places.places.len() && idx > 0 {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                let selected = active == Some(idx);
                let text = (
                    icon(glyph(place.icon)).size(ICON_SIZE),
                    "  ",
                    place.label.as_str(),
                );
                let fill = if selected {
                    palette.selected
                } else {
                    palette.sidebar
                };
                let response = ui
                    .add(
                        Button::new(text)
                            .fill(fill)
                            .frame_when_inactive(selected)
                            .corner_radius(CornerRadius::same(RADIUS_ROW))
                            .min_size(vec2(0.0, ROW_HEIGHT + 4.0)),
                    )
                    .on_hover_text(place.path.to_string_lossy());
                if response.clicked() && place.path != *cwd {
                    intents.push(AppEvent::Navigate(place.path.clone()));
                }
            }
        });
    });
}

const fn glyph(icon: PlaceIcon) -> MaterialIcon {
    match icon {
        PlaceIcon::Home => ICON_HOME,
        PlaceIcon::Desktop => ICON_DESKTOP_WINDOWS,
        PlaceIcon::Documents => ICON_DESCRIPTION,
        PlaceIcon::Downloads => ICON_DOWNLOAD,
        PlaceIcon::Pictures => ICON_IMAGE,
        PlaceIcon::Music => ICON_MUSIC_NOTE,
        PlaceIcon::Videos => ICON_MOVIE,
        PlaceIcon::Projects => ICON_CODE,
        PlaceIcon::Filesystem => ICON_HARD_DRIVE,
    }
}
