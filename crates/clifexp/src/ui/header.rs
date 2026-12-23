use clifexp_core::event::AppEvent;
use clifexp_core::state::Action;
use egui::{Align, Align2, Button, FontId, Layout, RichText, Ui};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ARROW_BACK, ICON_ARROW_FORWARD, ICON_GRID_VIEW, ICON_HOME, ICON_MENU, ICON_SEARCH, ICON_TERMINAL,
    ICON_VERTICAL_SPLIT, ICON_VIEW_LIST,
};

use super::{DrawCtx, ViewMode};
use crate::theme::{self, ICON_SIZE};
use crate::view::{self, Crumb};

const MAX_CRUMBS: usize = 5;

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let state = ctx.state;
    let panel = ui.max_rect();
    let mut left_end = panel.left();
    let mut right_start = panel.right();
    ui.horizontal_centered(|ui| {
        ui.label(icon(ICON_TERMINAL).size(22.0).color(theme::ACCENT));
        ui.add_space(8.0);
        let history = &state.explorer.history;
        if icon_button(ui, ICON_ARROW_BACK, history.can_go_back(), "Back (Alt+←)").clicked() {
            ctx.intents.push(AppEvent::Action(Action::HistoryBack));
        }
        if icon_button(
            ui,
            ICON_ARROW_FORWARD,
            history.can_go_forward(),
            "Forward (Alt+→)",
        )
        .clicked()
        {
            ctx.intents.push(AppEvent::Action(Action::HistoryForward));
        }
        ui.add_space(8.0);
        let crumbs = view::breadcrumbs(&state.explorer.cwd.path, state.config.home_dir.as_deref());
        breadcrumbs(ui, &crumbs, ctx.intents);
        left_end = ui.min_rect().right();

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            menu(ui, ctx);
            ui.add_space(4.0);
            let preview_on = state.config.file.preview.enabled;
            if ui
                .add(Button::selectable(
                    preview_on,
                    icon(ICON_VERTICAL_SPLIT).size(ICON_SIZE),
                ))
                .on_hover_text(preview_hint(state))
                .clicked()
            {
                ctx.intents.push(AppEvent::SetPreviewEnabled(!preview_on));
            }
            ui.add_space(4.0);
            let grid = ctx.ui_state.view_mode == ViewMode::Grid;
            if ui
                .add(Button::selectable(grid, icon(ICON_GRID_VIEW).size(ICON_SIZE)))
                .on_hover_text("Grid view")
                .clicked()
            {
                ctx.ui_state.view_mode = ViewMode::Grid;
            }
            if ui
                .add(Button::selectable(!grid, icon(ICON_VIEW_LIST).size(ICON_SIZE)))
                .on_hover_text("List view")
                .clicked()
            {
                ctx.ui_state.view_mode = ViewMode::List;
            }
            ui.add_space(4.0);
            if icon_button(ui, ICON_SEARCH, true, "Filter (/)").clicked() {
                ctx.intents.push(AppEvent::Action(Action::FocusCliFilter));
            }
            right_start = ui.min_rect().left();
        });
    });
    title(ui, ctx, left_end, right_start);
}

fn title(ui: &Ui, ctx: &DrawCtx<'_>, left_end: f32, right_start: f32) {
    let state = ctx.state;
    let panel = ui.max_rect();
    let name = view::folder_title(&state.explorer.cwd.path);
    let path = view::tilde_path(&state.explorer.cwd.path, view::home_or_empty(state));
    let painter = ui.painter();
    let strong = ui.visuals().strong_text_color();
    let weak = ui.visuals().weak_text_color();
    let name_galley = painter.layout_no_wrap(name, FontId::proportional(15.0), strong);
    let path_galley = painter.layout_no_wrap(path, FontId::proportional(12.0), weak);
    let width = name_galley.size().x.max(path_galley.size().x);
    let center = panel.center();
    if center.x - width / 2.0 < left_end + 12.0 || center.x + width / 2.0 > right_start - 12.0 {
        return;
    }
    let top = center.y - (name_galley.size().y + path_galley.size().y) / 2.0;
    let name_rect = Align2::CENTER_TOP.anchor_size(egui::pos2(center.x, top), name_galley.size());
    let path_rect = Align2::CENTER_TOP.anchor_size(
        egui::pos2(center.x, top + name_galley.size().y),
        path_galley.size(),
    );
    painter.galley(name_rect.min, name_galley, strong);
    painter.galley(path_rect.min, path_galley, weak);
}

fn breadcrumbs(ui: &mut Ui, crumbs: &[Crumb], intents: &mut Vec<AppEvent>) {
    let last = crumbs.len().saturating_sub(1);
    let skip = crumbs.len().saturating_sub(MAX_CRUMBS);
    ui.spacing_mut().item_spacing.x = 2.0;
    for (idx, crumb) in crumbs.iter().enumerate() {
        if idx > 0 && idx <= skip {
            if idx == 1 {
                ui.label(RichText::new("…").weak());
            }
            continue;
        }
        let text = if crumb.is_home {
            icon(ICON_HOME).size(ICON_SIZE)
        } else {
            RichText::new(&crumb.label)
        };
        let response = ui
            .add(Button::selectable(idx == last, text))
            .on_hover_text(crumb.path.to_string_lossy());
        if response.clicked() && idx != last {
            intents.push(AppEvent::Navigate(crumb.path.clone()));
        }
    }
}

fn menu(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let state = ctx.state;
    let _ = ui.menu_button(icon(ICON_MENU).size(ICON_SIZE), |ui| {
        let mut preview = state.config.file.preview.enabled;
        if ui.checkbox(&mut preview, "Preview pane").clicked() {
            ctx.intents.push(AppEvent::SetPreviewEnabled(preview));
        }
        let mut hidden = state.explorer.show_hidden;
        if ui.checkbox(&mut hidden, "Show hidden files (.)").clicked() {
            ctx.intents.push(AppEvent::Action(Action::ToggleHidden));
        }
        if ui.button("Reload (r)").clicked() {
            ctx.intents.push(AppEvent::Action(Action::Reload));
        }
        if ui.button("Keyboard help (?)").clicked() {
            ctx.intents.push(AppEvent::Action(Action::OpenHelp));
        }
        ui.separator();
        ui.label(RichText::new(zoom_label(ui.ctx().zoom_factor())).weak());
        egui::gui_zoom::zoom_menu_buttons(ui);
        ui.separator();
        if ui.button("Quit (q)").clicked() {
            ctx.intents.push(AppEvent::Action(Action::Quit));
        }
    });
}

fn preview_hint(state: &clifexp_core::state::AppState) -> String {
    let min = state.config.file.preview.min_width;
    if state.config.file.preview.enabled && !state.is_preview_visible() && state.tabs.is_explorer_active() {
        format!("Preview pane (window too narrow: needs {min} columns)")
    } else {
        "Preview pane".to_owned()
    }
}

#[allow(clippy::cast_possible_truncation)]
fn zoom_label(factor: f32) -> String {
    format!("Zoom {}%", (factor * 100.0).round() as i32)
}

pub fn icon(icon: MaterialIcon) -> RichText {
    icon.rich_text()
}

pub fn icon_button(ui: &mut Ui, glyph: MaterialIcon, enabled: bool, hint: &str) -> egui::Response {
    ui.add_enabled(enabled, Button::new(icon(glyph).size(ICON_SIZE)))
        .on_hover_text(hint)
        .on_disabled_hover_text(hint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_label_rounds_to_whole_percent() {
        assert_eq!(zoom_label(1.0), "Zoom 100%");
        assert_eq!(zoom_label(1.1_f32), "Zoom 110%");
        assert_eq!(zoom_label(0.7_f32), "Zoom 70%");
    }
}
