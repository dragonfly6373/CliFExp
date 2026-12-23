use clifexp_core::state::MessageLevel;
use egui::{Color32, Context, Stroke, vec2};

use crate::view::Mode;

pub const ACCENT: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);
pub const ROW_HEIGHT: f32 = 28.0;
pub const ICON_SIZE: f32 = 18.0;
pub const HEADER_HEIGHT: f32 = 48.0;
pub const TAB_BAR_HEIGHT: f32 = 34.0;
pub const STATUS_HEIGHT: f32 = 26.0;
pub const CLI_HEIGHT: f32 = 40.0;
pub const SIDEBAR_WIDTH: f32 = 200.0;

pub const fn mode_color(mode: Mode) -> Color32 {
    match mode {
        Mode::Normal => ACCENT,
        Mode::Viewer => Color32::from_rgb(0x26, 0xa2, 0x69),
        Mode::Command => Color32::from_rgb(0xe6, 0x61, 0x00),
        Mode::Preview => Color32::from_rgb(0x91, 0x41, 0xac),
    }
}

pub const fn message_color(level: MessageLevel) -> Color32 {
    match level {
        MessageLevel::Info => ACCENT,
        MessageLevel::Warn => Color32::from_rgb(0xc6, 0x46, 0x00),
        MessageLevel::Error => Color32::from_rgb(0xe0, 0x1b, 0x24),
    }
}

pub fn apply(ctx: &Context) {
    egui_material_icons::initialize(ctx);
    ctx.all_styles_mut(|style| {
        style.visuals.selection.bg_fill = ACCENT;
        style.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        style.visuals.hyperlink_color = ACCENT;
        style.spacing.item_spacing = vec2(6.0, 4.0);
        style.spacing.button_padding = vec2(8.0, 4.0);
        style.spacing.interact_size.y = 26.0;
    });
}
