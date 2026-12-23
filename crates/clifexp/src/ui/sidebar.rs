use clifexp_core::event::AppEvent;
use clifexp_core::state::AppState;
use egui::{Align, Button, Layout, RichText, ScrollArea, Ui, vec2};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_CODE, ICON_DESCRIPTION, ICON_DESKTOP_WINDOWS, ICON_DOWNLOAD, ICON_HARD_DRIVE, ICON_HOME, ICON_IMAGE,
    ICON_MOVIE, ICON_MUSIC_NOTE,
};

use super::DrawCtx;
use super::header::{self, icon};
use crate::places::{self, Place, PlaceIcon, Places};
use crate::theme::{HEADER_HEIGHT, ICON_SIZE, ROW_HEIGHT};

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let width = ui.available_width();
    let _ = ui.allocate_ui_with_layout(
        vec2(width, HEADER_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_size(vec2(width, HEADER_HEIGHT));
            header::nav(ui, ctx);
        },
    );
    let panel = ui.max_rect();
    let y = panel.top() + HEADER_HEIGHT;
    ui.painter().hline(
        (panel.left() - 8.0)..=(panel.right() + 8.0),
        y,
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    places_list(ui, ctx.state, &ctx.ui_state.places, ctx.intents);
}

fn places_list(ui: &mut Ui, state: &AppState, places: &Places, intents: &mut Vec<AppEvent>) {
    let cwd = &state.explorer.cwd.path;
    let all: Vec<&Place> = places.places.iter().chain(&places.devices).collect();
    let active = places::active_index(all.iter().copied(), cwd);
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(6.0);
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            for (idx, place) in all.iter().enumerate() {
                if idx == places.places.len() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.label(RichText::new("Devices").small().weak());
                }
                let text = (
                    icon(glyph(place.icon)).size(ICON_SIZE),
                    "  ",
                    place.label.as_str(),
                );
                let response = ui
                    .add(Button::selectable(active == Some(idx), text).min_size(vec2(0.0, ROW_HEIGHT)))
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
