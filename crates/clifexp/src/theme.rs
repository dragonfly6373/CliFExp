use clifexp_core::state::MessageLevel;
use std::sync::OnceLock;

use clifexp_platform::config::Appearance;
use clifexp_platform::git::GitBadge;
use egui::{Color32, Context, CornerRadius, Stroke, Style, Theme, ThemePreference, Visuals, vec2};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ARTICLE, ICON_CODE, ICON_DESCRIPTION, ICON_DRAFT, ICON_ERROR, ICON_FOLDER, ICON_FOLDER_ZIP,
    ICON_HTML, ICON_IMAGE, ICON_LINK, ICON_LINK_OFF, ICON_PICTURE_AS_PDF, ICON_SETTINGS, ICON_TABLE_CHART,
};

use crate::explorer::FileIcon;
use crate::view::Mode;

pub const ACCENT: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);
pub const ON_ACCENT: Color32 = Color32::WHITE;
pub const RADIUS_BUTTON: u8 = 6;
pub const RADIUS_ROW: u8 = 8;
pub const RADIUS_POPOVER: u8 = 12;
pub const SIDEBAR_AUTO_HIDE_WIDTH: f32 = 640.0;
pub const SEARCH_MAX_WIDTH: f32 = 480.0;
pub const SEARCH_BAR_HEIGHT: f32 = 44.0;
pub const PILL_HEIGHT: f32 = 34.0;
pub const THEME_ENV: &str = "CLIFEXP_THEME";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub window: Color32,
    pub sidebar: Color32,
    pub view: Color32,
    pub header: Color32,
    pub popover: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub focus: Color32,
    pub pill: Color32,
    pub border: Color32,
    pub keycap: Color32,
    pub text: Color32,
    pub weak: Color32,
}

pub const DARK: Palette = Palette {
    window: Color32::from_rgb(0x22, 0x22, 0x26),
    sidebar: Color32::from_rgb(0x2e, 0x2e, 0x32),
    view: Color32::from_rgb(0x1d, 0x1d, 0x20),
    header: Color32::from_rgb(0x2e, 0x2e, 0x32),
    popover: Color32::from_rgb(0x36, 0x36, 0x3a),
    hover: Color32::from_rgba_premultiplied(18, 18, 18, 18),
    selected: Color32::from_rgba_premultiplied(30, 30, 30, 30),
    focus: ACCENT,
    pill: Color32::from_rgba_premultiplied(22, 22, 22, 22),
    border: Color32::from_rgb(0x44, 0x44, 0x48),
    keycap: Color32::from_rgb(0x4a, 0x4a, 0x4f),
    text: Color32::from_rgb(0xf0, 0xf0, 0xf2),
    weak: Color32::from_rgb(0xa0, 0xa0, 0xa6),
};

pub const LIGHT: Palette = Palette {
    window: Color32::from_rgb(0xfa, 0xfa, 0xfb),
    sidebar: Color32::from_rgb(0xeb, 0xeb, 0xed),
    view: Color32::from_rgb(0xff, 0xff, 0xff),
    header: Color32::from_rgb(0xff, 0xff, 0xff),
    popover: Color32::from_rgb(0xff, 0xff, 0xff),
    hover: Color32::from_rgba_premultiplied(0, 0, 0, 12),
    selected: Color32::from_rgba_premultiplied(0, 0, 0, 22),
    focus: ACCENT,
    pill: Color32::from_rgba_premultiplied(0, 0, 0, 16),
    border: Color32::from_rgb(0xd8, 0xd8, 0xdc),
    keycap: Color32::from_rgb(0xf2, 0xf2, 0xf4),
    text: Color32::from_rgb(0x1e, 0x1e, 0x22),
    weak: Color32::from_rgb(0x6e, 0x6e, 0x76),
};

pub mod viewer {
    use egui::Color32;

    pub const BACKDROP: Color32 = Color32::from_black_alpha(150);
    pub const CHROME: Color32 = Color32::from_rgba_premultiplied(12, 18, 34, 235);
    pub const DOCK: Color32 = Color32::from_rgba_premultiplied(24, 26, 30, 240);
    pub const TEXT: Color32 = Color32::WHITE;
    pub const WEAK: Color32 = Color32::from_gray(190);
    pub const FAINT: Color32 = Color32::from_gray(150);
    pub const DIVIDER: Color32 = Color32::from_gray(90);
    pub const PLACEHOLDER: Color32 = Color32::from_gray(60);
    pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x7b, 0x72);
}

pub const fn palette_for(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub const fn palette(visuals: &Visuals) -> &'static Palette {
    palette_for(visuals.dark_mode)
}

pub fn theme_override(value: Option<&str>) -> ThemePreference {
    match value.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("dark") => ThemePreference::Dark,
        Some("light") => ThemePreference::Light,
        _ => ThemePreference::System,
    }
}

pub fn env_theme() -> ThemePreference {
    static FORCED: OnceLock<ThemePreference> = OnceLock::new();
    *FORCED.get_or_init(|| theme_override(std::env::var(THEME_ENV).ok().as_deref()))
}

pub const fn appearance_hint(index: usize) -> &'static str {
    match index {
        0 => "Follow the system light/dark setting",
        1 => "Dark windows",
        _ => "Light windows",
    }
}

pub fn env_override_note() -> Option<String> {
    let name = match env_theme() {
        ThemePreference::Dark => "dark",
        ThemePreference::Light => "light",
        ThemePreference::System => return None,
    };
    Some(format!("{THEME_ENV}={name} is set: it overrides this setting"))
}

pub const fn preference(appearance: Appearance, forced: ThemePreference) -> ThemePreference {
    match (forced, appearance) {
        (ThemePreference::Dark, _) | (ThemePreference::System, Appearance::Dark) => ThemePreference::Dark,
        (ThemePreference::Light, _) | (ThemePreference::System, Appearance::Light) => ThemePreference::Light,
        (ThemePreference::System, Appearance::System) => ThemePreference::System,
    }
}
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
        Mode::Command | Mode::Output => ORANGE,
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
    for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |style| configure(style, palette));
    }
}

fn configure(style: &mut Style, palette: &Palette) {
    style.spacing.item_spacing = vec2(6.0, 4.0);
    style.spacing.button_padding = vec2(8.0, 4.0);
    style.spacing.interact_size.y = 26.0;
    style.spacing.menu_margin = egui::Margin::same(6);
    let visuals = &mut style.visuals;
    visuals.panel_fill = palette.window;
    visuals.window_fill = palette.popover;
    visuals.extreme_bg_color = palette.view;
    visuals.faint_bg_color = palette.hover;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_POPOVER);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_POPOVER);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, ON_ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.hovered.weak_bg_fill = palette.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.weak_bg_fill = palette.selected;
    visuals.widgets.open.weak_bg_fill = palette.selected;
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(RADIUS_BUTTON);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_override_accepts_dark_and_light_only() {
        assert_eq!(theme_override(Some("dark")), ThemePreference::Dark);
        assert_eq!(theme_override(Some(" Light ")), ThemePreference::Light);
        assert_eq!(theme_override(Some("solarized")), ThemePreference::System);
        assert_eq!(theme_override(None), ThemePreference::System);
    }

    #[test]
    fn the_environment_overrides_the_appearance_setting() {
        let system = ThemePreference::System;
        assert_eq!(preference(Appearance::System, system), ThemePreference::System);
        assert_eq!(preference(Appearance::Dark, system), ThemePreference::Dark);
        assert_eq!(preference(Appearance::Light, system), ThemePreference::Light);
        for appearance in Appearance::ALL {
            assert_eq!(
                preference(appearance, ThemePreference::Dark),
                ThemePreference::Dark
            );
            assert_eq!(
                preference(appearance, ThemePreference::Light),
                ThemePreference::Light
            );
        }
    }

    #[test]
    fn palettes_differ_and_follow_dark_mode() {
        assert_eq!(palette_for(true), &DARK);
        assert_eq!(palette_for(false), &LIGHT);
        assert_ne!(DARK.view, LIGHT.view);
        assert_eq!(DARK.focus, ACCENT);
    }
}
