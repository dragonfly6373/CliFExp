use std::collections::HashMap;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, AppState, ImageHost, ImageWindow, ImageWindowId};
use egui::{
    Align, Button, CentralPanel, Context, Frame, Label, Layout, Margin, Panel, Popup, RichText, Ui,
    ViewportBuilder, ViewportCommand, ViewportId, vec2,
};
use egui_material_icons::icons::ICON_MORE_VERT;

use super::header::icon;
use super::image_modal::{ImageTextures, Viewer, WINDOW_HINTS};
use crate::input::KeyTranslator;
use crate::theme::{self, ICON_SIZE};

pub const WINDOW_SIZE: [f32; 2] = [1024.0, 768.0];
pub const WINDOW_MIN_SIZE: [f32; 2] = [360.0, 280.0];
const MENU_WIDTH: f32 = 220.0;

#[derive(Debug, Default)]
struct WindowUi {
    keys: KeyTranslator,
    focus_seq: u64,
    focused: bool,
    title: String,
    fullscreen: bool,
    textures: ImageTextures,
}

#[derive(Debug, Default)]
pub struct ImageWindowsUi {
    windows: HashMap<ImageWindowId, WindowUi>,
}

#[must_use]
pub fn viewport_id(id: ImageWindowId) -> ViewportId {
    ViewportId::from_hash_of(("image-window", id.raw()))
}

#[must_use]
pub fn window_title(window: &ImageWindow) -> String {
    format!("{} — clifexp", window.title())
}

pub fn show_all(ctx: &Context, state: &AppState, ui_state: &mut ImageWindowsUi, intents: &mut Vec<AppEvent>) {
    ui_state
        .windows
        .retain(|id, _| state.image_windows.get(*id).is_some());
    for window in &state.image_windows.list {
        let window_ui = ui_state.windows.entry(window.id).or_insert_with(|| WindowUi {
            focus_seq: window.focus_seq,
            title: window_title(window),
            ..WindowUi::default()
        });
        let id = viewport_id(window.id);
        if window_ui.focus_seq != window.focus_seq {
            window_ui.focus_seq = window.focus_seq;
            ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
        }
        let title = window_title(window);
        if window_ui.title != title {
            ctx.send_viewport_cmd_to(id, ViewportCommand::Title(title.clone()));
            window_ui.title = title;
        }
        if window_ui.fullscreen != window.viewer.fullscreen {
            window_ui.fullscreen = window.viewer.fullscreen;
            ctx.send_viewport_cmd_to(id, ViewportCommand::Fullscreen(window_ui.fullscreen));
        }
        let builder = ViewportBuilder::default()
            .with_title(window_ui.title.clone())
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(WINDOW_MIN_SIZE);
        ctx.show_viewport_immediate(id, builder, |ui, _| {
            contents(ui, window, window_ui, intents);
        });
    }
}

fn contents(ui: &mut Ui, window: &ImageWindow, window_ui: &mut WindowUi, intents: &mut Vec<AppEvent>) {
    let id = window.id;
    let ctx = ui.ctx().clone();
    let (events, close, focused) = ctx.input(|i| {
        (
            i.events.clone(),
            i.viewport().close_requested(),
            i.viewport().focused.unwrap_or(false),
        )
    });
    if close {
        intents.push(AppEvent::ImageWindowClosed(id));
        return;
    }
    if focused && !window_ui.focused {
        intents.push(AppEvent::ImageWindowFocused(id));
    }
    window_ui.focused = focused;
    if !Popup::is_any_open(&ctx) {
        let mut keys = Vec::new();
        for event in &events {
            let _ = window_ui.keys.translate(event, &mut keys);
        }
        window_ui.keys.shell.clear();
        intents.extend(keys.into_iter().filter_map(|event| match event {
            AppEvent::Key(key) => Some(AppEvent::ImageWindowKey { id, key }),
            _ => None,
        }));
    }
    if !window.viewer.fullscreen {
        let palette = theme::palette(ui.visuals());
        let _ = Panel::top(("image-window-header", id.raw()))
            .frame(
                Frame::new()
                    .fill(palette.header)
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| header(ui, window, intents));
    }
    let _ = CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
        let viewer = Viewer {
            state: &window.viewer,
            host: ImageHost::Window(id),
            target: window.target,
            pop_out: false,
            hints: WINDOW_HINTS,
        };
        viewer.show(ui, ui.max_rect(), &mut window_ui.textures, intents);
    });
}

fn header(ui: &mut Ui, window: &ImageWindow, intents: &mut Vec<AppEvent>) {
    let path = window.viewer.current_path();
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width() - 36.0, 38.0),
            Layout::top_down(Align::Center),
            |ui| {
                let _ = ui.add(Label::new(RichText::new(window.title()).strong()).truncate());
                if let Some(parent) = path.and_then(std::path::Path::parent) {
                    let _ =
                        ui.add(Label::new(RichText::new(parent.to_string_lossy()).weak().small()).truncate());
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let menu = ui
                .add(Button::new(icon(ICON_MORE_VERT).size(ICON_SIZE)).frame_when_inactive(false))
                .on_hover_text("Image menu");
            let _ = Popup::menu(&menu).show(|ui| image_menu(ui, window, intents));
        });
    });
}

fn image_menu(ui: &mut Ui, window: &ImageWindow, intents: &mut Vec<AppEvent>) {
    ui.set_width(MENU_WIDTH);
    let id = window.id;
    let item = |ui: &mut Ui, label: &str, hint: &str| {
        ui.add(
            Button::new(label)
                .shortcut_text(RichText::new(hint).weak())
                .frame_when_inactive(false)
                .min_size(vec2(MENU_WIDTH, 28.0)),
        )
    };
    if item(ui, "Copy Path", "").clicked() {
        if let Some(path) = window.viewer.current_path() {
            ui.ctx().copy_text(path.to_string_lossy().into_owned());
        }
        ui.close();
    }
    if item(ui, "Show in Explorer", "").clicked() {
        intents.push(AppEvent::ImageWindowReveal(id));
        ui.close();
    }
    ui.separator();
    if item(ui, "Close", "q").clicked() {
        intents.push(AppEvent::ImageWindowAction {
            id,
            action: Action::CloseWindow,
        });
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use clifexp_core::state::{ImageModalState, ImageWindows};

    use super::*;

    #[test]
    fn title_and_viewport_follow_the_window() {
        let mut windows = ImageWindows::new();
        let gallery = vec![PathBuf::from("/pics/a.png"), PathBuf::from("/pics/b.png")];
        let (a, _) = windows
            .open(ImageModalState::new(gallery.clone(), 1), 0)
            .expect("a");
        let (b, _) = windows.open(ImageModalState::new(gallery, 0), 0).expect("b");
        let window = windows.get(a).expect("window");
        assert_eq!(window_title(window), "b.png (2/2) — clifexp");
        assert_ne!(viewport_id(a), viewport_id(b));
        assert_ne!(
            viewport_id(a),
            super::super::doc_window::viewport_id(Default::default())
        );
    }
}
