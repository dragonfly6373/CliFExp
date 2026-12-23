use clifexp_core::state::MessageLevel;
use clifexp_platform::git::GitBadge;
use egui::{Color32, Context, Stroke, vec2};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ARTICLE, ICON_CODE, ICON_DESCRIPTION, ICON_DRAFT, ICON_ERROR, ICON_FOLDER, ICON_FOLDER_ZIP,
    ICON_HTML, ICON_IMAGE, ICON_LINK, ICON_LINK_OFF, ICON_PICTURE_AS_PDF, ICON_SETTINGS, ICON_TABLE_CHART,
};

use crate::explorer::FileIcon;
use crate::view::Mode;

pub const ACCENT: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);
pub const ROW_HEIGHT: f32 = 28.0;
pub const ICON_SIZE: f32 = 18.0;
pub const HEADER_HEIGHT: f32 = 48.0;
pub const TAB_BAR_HEIGHT: f32 = 34.0;
pub const STATUS_HEIGHT: f32 = 26.0;
pub const CLI_HEIGHT: f32 = 40.0;
pub const SIDEBAR_WIDTH: f32 = 200.0;
pub const LIST_HEADER_HEIGHT: f32 = 28.0;
pub const PREVIEW_MIN_WIDTH: f32 = 220.0;
pub const PREVIEW_DEFAULT_FRACTION: f32 = 0.38;

const GREEN: Color32 = Color32::from_rgb(0x26, 0xa2, 0x69);
const RED: Color32 = Color32::from_rgb(0xe0, 0x1b, 0x24);
const ORANGE: Color32 = Color32::from_rgb(0xe6, 0x61, 0x00);
const PURPLE: Color32 = Color32::from_rgb(0x91, 0x41, 0xac);
const TEAL: Color32 = Color32::from_rgb(0x21, 0x90, 0xa4);
const BROWN: Color32 = Color32::from_rgb(0x98, 0x6a, 0x44);
const AMBER: Color32 = Color32::from_rgb(0xc8, 0x88, 0x00);

pub const fn file_glyph(icon: FileIcon) -> MaterialIcon {
    match icon {
        FileIcon::Folder => ICON_FOLDER,
        FileIcon::Image => ICON_IMAGE,
        FileIcon::Pdf => ICON_PICTURE_AS_PDF,
        FileIcon::Html => ICON_HTML,
        FileIcon::Markdown => ICON_ARTICLE,
        FileIcon::Code => ICON_CODE,
        FileIcon::Text => ICON_DESCRIPTION,
        FileIcon::Data => ICON_TABLE_CHART,
        FileIcon::Archive => ICON_FOLDER_ZIP,
        FileIcon::Link => ICON_LINK,
        FileIcon::BrokenLink => ICON_LINK_OFF,
        FileIcon::Special => ICON_SETTINGS,
        FileIcon::Binary => ICON_DRAFT,
        FileIcon::Error => ICON_ERROR,
    }
}

pub const fn file_color(icon: FileIcon, weak: Color32) -> Color32 {
    match icon {
        FileIcon::Folder | FileIcon::Markdown => ACCENT,
        FileIcon::Image => GREEN,
        FileIcon::Pdf | FileIcon::BrokenLink | FileIcon::Error => RED,
        FileIcon::Html => ORANGE,
        FileIcon::Code => PURPLE,
        FileIcon::Data => TEAL,
        FileIcon::Archive => BROWN,
        FileIcon::Text | FileIcon::Link | FileIcon::Special | FileIcon::Binary => weak,
    }
}

pub const fn badge_color(badge: GitBadge) -> Color32 {
    match badge {
        GitBadge::Staged => GREEN,
        GitBadge::Modified => AMBER,
        GitBadge::Untracked => Color32::from_rgb(0xc0, 0x4b, 0x4b),
        GitBadge::Conflict => RED,
    }
}

pub const fn badge_hint(badge: GitBadge) -> &'static str {
    match badge {
        GitBadge::Staged => "Staged",
        GitBadge::Modified => "Modified",
        GitBadge::Untracked => "Untracked",
        GitBadge::Conflict => "Conflicted",
    }
}

pub const fn mode_color(mode: Mode) -> Color32 {
    match mode {
        Mode::Normal => ACCENT,
        Mode::Viewer => GREEN,
        Mode::Command => ORANGE,
        Mode::Preview => PURPLE,
    }
}

pub const fn message_color(level: MessageLevel) -> Color32 {
    match level {
        MessageLevel::Info => ACCENT,
        MessageLevel::Warn => Color32::from_rgb(0xc6, 0x46, 0x00),
        MessageLevel::Error => RED,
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
