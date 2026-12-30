use std::path::Path;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, SettingId, setting_choices, setting_current};
use clifexp_platform::bookmarks::ResolvedBookmark;
use egui::{
    Align, Button, CornerRadius, Id, Key, Label, Layout, Popup, RichText, ScrollArea, TextEdit, Ui,
    UiBuilder, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ADD, ICON_BOOKMARK, ICON_CLOSE, ICON_CODE, ICON_DESCRIPTION, ICON_DESKTOP_WINDOWS, ICON_DOWNLOAD,
    ICON_HARD_DRIVE, ICON_HOME, ICON_IMAGE, ICON_MENU, ICON_MOVIE, ICON_MUSIC_NOTE, ICON_REMOVE, ICON_SEARCH,
};

use super::header::{self, flat_icon, icon};
use super::{BookmarkPrompt, DesktopRequest, DrawCtx};
use crate::explorer::HIDDEN_ALPHA;
use crate::places::{self, Place, PlaceIcon, Places};
use crate::shell::{self, AppMenuAction};
use crate::theme::{self, HEADER_HEIGHT, ICON_SIZE, RADIUS_ROW, ROW_HEIGHT};

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>, decorations: bool) {
    let width = ui.available_width();
    let window_width = ui.ctx().content_rect().width();
    let strip = egui::Rect::from_min_size(ui.max_rect().min, vec2(width, HEADER_HEIGHT));
    let _ = ui.scope_builder(
        UiBuilder::new()
            .max_rect(strip)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if decorations {
                header::drag_area(ui, Id::unique("sidebar-drag"));
            }
            app_menu(ui, ctx);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if flat_icon(ui, ICON_SEARCH, true, "Search Home (Ctrl+Shift+F)").clicked() {
                    if ctx.ui_state.search_home_open {
                        ctx.ui_state.close_search_home();
                    } else {
                        ctx.ui_state.open_search_home(window_width);
                    }
                }
                ui.centered_and_justified(|ui| {
                    ui.add(Label::new(RichText::new("CliFExp").strong()).selectable(false));
                });
            });
        },
    );
    if ctx.ui_state.search_home_open {
        search_home_input(ui, ctx);
    }
    places_and_bookmarks(
        ui,
        &ctx.state.explorer.cwd.path,
        &ctx.state.bookmarks,
        &ctx.ui_state.places,
        &mut ctx.ui_state.bookmark_dialog,
        ctx.intents,
        ctx.desktop_requests,
    );
}

fn search_home_input(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    ui.add_space(4.0);
    let mut close = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let edit_width = (ui.available_width() - 28.0).max(60.0);
        let edit = ui.add(
            TextEdit::singleline(&mut ctx.ui_state.search_home_query)
                .hint_text("Search ~ (Enter)")
                .desired_width(edit_width),
        );
        let requested_focus = std::mem::take(&mut ctx.ui_state.search_home_request_focus);
        if requested_focus {
            edit.request_focus();
        }
        let esc = ui.input(|i| i.key_pressed(Key::Escape));
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        if (edit.has_focus() || edit.lost_focus()) && esc {
            close = true;
        } else if edit.lost_focus() && enter {
            let query = ctx.ui_state.search_home_query.trim().to_owned();
            if !query.is_empty() {
                ctx.intents.push(AppEvent::SearchHome { query });
            }
            ctx.ui_state.search_home_has_focus = false;
        } else {
            ctx.ui_state.search_home_has_focus = edit.has_focus() || requested_focus;
        }
        if ui
            .add(
                Button::new(icon(ICON_CLOSE).size(16.0))
                    .frame_when_inactive(false)
                    .min_size(vec2(22.0, 22.0)),
            )
            .on_hover_text("Close Search Home (Esc)")
            .clicked()
        {
            close = true;
        }
    });
    if close {
        ctx.ui_state.close_search_home();
    }
    ui.add_space(2.0);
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

#[allow(clippy::too_many_arguments)]
fn places_and_bookmarks(
    ui: &mut Ui,
    cwd: &Path,
    bookmarks: &[ResolvedBookmark],
    places: &Places,
    bookmark_dialog: &mut Option<BookmarkPrompt>,
    intents: &mut Vec<AppEvent>,
    desktop_requests: &mut Vec<DesktopRequest>,
) {
    let all: Vec<&Place> = places.places.iter().chain(&places.devices).collect();
    let active = places::active_index(all.iter().copied(), cwd);
    let palette = theme::palette(ui.visuals());
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(2.0);
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (idx, place) in places.places.iter().enumerate() {
                place_row(ui, place, active == Some(idx), cwd, palette, intents);
            }
            if !bookmarks.is_empty() {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
                for bm in bookmarks {
                    bookmark_row(
                        ui,
                        bm,
                        active.is_none() && bm.exists && bm.path.as_deref() == Some(cwd),
                        cwd,
                        palette,
                        bookmark_dialog,
                        intents,
                        desktop_requests,
                    );
                }
            }
            if !places.devices.is_empty() {
                if !places.places.is_empty() || !bookmarks.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                let offset = places.places.len();
                for (idx, place) in places.devices.iter().enumerate() {
                    place_row(ui, place, active == Some(offset + idx), cwd, palette, intents);
                }
            }
        });
    });
}

fn place_row(
    ui: &mut Ui,
    place: &Place,
    selected: bool,
    cwd: &Path,
    palette: &theme::Palette,
    intents: &mut Vec<AppEvent>,
) {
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
    if response.clicked() && place.path != cwd {
        intents.push(AppEvent::Navigate(place.path.clone()));
    }
}

#[allow(clippy::too_many_arguments)]
fn bookmark_row(
    ui: &mut Ui,
    bm: &ResolvedBookmark,
    selected: bool,
    cwd: &Path,
    palette: &theme::Palette,
    bookmark_dialog: &mut Option<BookmarkPrompt>,
    intents: &mut Vec<AppEvent>,
    desktop_requests: &mut Vec<DesktopRequest>,
) {
    let fill = if selected {
        palette.selected
    } else {
        palette.sidebar
    };
    let hover = match (&bm.path, bm.exists) {
        (Some(path), true) => path.to_string_lossy().into_owned(),
        (Some(path), false) => format!("{} (missing)", path.display()),
        (None, _) => "No path configured for this OS".to_owned(),
    };
    let response = if bm.exists {
        let text = (icon(ICON_BOOKMARK).size(ICON_SIZE), "  ", bm.name.as_str());
        ui.add(
            Button::new(text)
                .fill(fill)
                .frame_when_inactive(selected)
                .corner_radius(CornerRadius::same(RADIUS_ROW))
                .min_size(vec2(0.0, ROW_HEIGHT + 4.0)),
        )
        .on_hover_text(hover)
    } else {
        let dim = palette.weak.gamma_multiply(HIDDEN_ALPHA);
        let label = format!("{}  ?", bm.name);
        let text = (
            icon(ICON_BOOKMARK).size(ICON_SIZE).color(dim),
            "  ",
            RichText::new(label).color(dim),
        );
        ui.add(
            Button::new(text)
                .fill(palette.sidebar)
                .frame_when_inactive(false)
                .corner_radius(CornerRadius::same(RADIUS_ROW))
                .min_size(vec2(0.0, ROW_HEIGHT + 4.0)),
        )
        .on_hover_text(hover)
    };
    if response.clicked() {
        if bm.exists
            && let Some(path) = &bm.path
        {
            if path != cwd {
                intents.push(AppEvent::Navigate(path.clone()));
            }
        } else {
            intents.push(AppEvent::StatusError(format!(
                "bookmark '{}' target not found",
                bm.name
            )));
        }
    }
    let _ = response.context_menu(|ui| {
        ui.set_min_width(180.0);
        if ui
            .add(
                Button::new("Rename…")
                    .frame_when_inactive(false)
                    .min_size(vec2(ui.available_width(), 28.0)),
            )
            .clicked()
        {
            *bookmark_dialog = Some(BookmarkPrompt::rename(bm.name.clone()));
            ui.close();
        }
        if ui
            .add(
                Button::new("Remove")
                    .frame_when_inactive(false)
                    .min_size(vec2(ui.available_width(), 28.0)),
            )
            .clicked()
        {
            desktop_requests.push(DesktopRequest::RemoveBookmark(bm.name.clone()));
            ui.close();
        }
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
