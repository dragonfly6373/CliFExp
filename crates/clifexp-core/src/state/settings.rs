use clifexp_platform::config::{
    Appearance, Config as FileConfig, Density, DocViewMode, IconTheme, ImageOpenIn, SettingEdit,
    SettingValue, TabBarMode, ZOOM_MAX_PERCENT, ZOOM_MIN_PERCENT,
};

use crate::event::{AppEvent, Effect};
use crate::state::doc_view::ViewMode;
use crate::state::keymap::Action;
use crate::state::types::{AppState, TabKind};
use crate::state::update::{dispatch_action, update};

pub(super) const NO_CONFIG_PATH: &str =
    "settings apply to this session only: there is no config file location";

const ZOOM_STEP_PERCENT: u16 = 10;

/// One adjustable setting on the Settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingId {
    /// TUI Explorer icons: none, monospace symbols or color emoji (`[ui] icon_theme`).
    IconTheme,
    /// Desktop window theme: follow the OS, dark or light (`[ui] appearance`).
    Appearance,
    /// Show hidden files at launch and now (`[general] show_hidden`).
    ShowHidden,
    /// Show the preview pane (`[preview] enabled`).
    PreviewPane,
    /// View mode for Markdown and HTML documents (`[preview] doc_view`).
    DocView,
    /// Where `Enter`, a double-click and `:open` show images on the desktop (`[image] open_in`).
    ImageOpenIn,
    /// Desktop tab bar visibility (`[ui] tab_bar`).
    TabBar,
    /// Desktop Explorer row height (`[ui] density`).
    Density,
    /// Desktop GUI zoom (`[ui] zoom`).
    Zoom,
    /// Desktop window size restored at launch (`[ui] remember_window_size`).
    RememberWindowSize,
}

impl SettingId {
    /// Every setting in page order.
    pub const ALL: [Self; 10] = [
        Self::IconTheme,
        Self::Appearance,
        Self::ShowHidden,
        Self::PreviewPane,
        Self::DocView,
        Self::ImageOpenIn,
        Self::TabBar,
        Self::Density,
        Self::Zoom,
        Self::RememberWindowSize,
    ];

    /// Row label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::IconTheme => "Explorer icons",
            Self::Appearance => "Appearance",
            Self::ShowHidden => "Hidden files",
            Self::PreviewPane => "Preview pane",
            Self::DocView => "Markdown and HTML view",
            Self::ImageOpenIn => "Open images in",
            Self::TabBar => "Tab bar",
            Self::Density => "Row density",
            Self::Zoom => "Zoom",
            Self::RememberWindowSize => "Remember window size",
        }
    }

    /// One-line explanation shown under the list for the selected row.
    #[must_use]
    pub const fn help(self) -> &'static str {
        match self {
            Self::IconTheme => "none: names only · unicode: one-cell symbols · emoji: two-cell color emoji",
            Self::Appearance => {
                "system: follow the OS light/dark setting · dark · light; all windows switch at once"
            }
            Self::ShowHidden => "Show dot files; also the default at launch",
            Self::PreviewPane => "Show the preview pane beside the Explorer",
            Self::DocView => "How new documents and the preview open: formatted or as source",
            Self::ImageOpenIn => {
                "Enter, a double-click and :open show an image in the modal or in its own window"
            }
            Self::TabBar => "auto: hidden while only the Explorer is open; always: always shown",
            Self::Density => "Explorer row height: comfortable (48 px) or compact (28 px)",
            Self::Zoom => "Zoom of the whole window; Ctrl + + / - / 0 change it too",
            Self::RememberWindowSize => "Save the window size on exit and restore it at launch",
        }
    }

    /// Whether the setting applies on this surface.
    #[must_use]
    pub const fn applies(self, desktop: bool) -> bool {
        match self {
            Self::IconTheme => !desktop,
            Self::ShowHidden | Self::PreviewPane | Self::DocView => true,
            Self::Appearance
            | Self::ImageOpenIn
            | Self::TabBar
            | Self::Density
            | Self::Zoom
            | Self::RememberWindowSize => desktop,
        }
    }
}

/// Settings shown on the desktop (`true`) or in the terminal, in page order.
#[must_use]
pub fn settings_for(desktop: bool) -> Vec<SettingId> {
    SettingId::ALL
        .into_iter()
        .filter(|id| id.applies(desktop))
        .collect()
}

fn zoom_steps() -> impl Iterator<Item = u16> {
    (ZOOM_MIN_PERCENT..=ZOOM_MAX_PERCENT).step_by(usize::from(ZOOM_STEP_PERCENT))
}

/// Value labels of `id`, in cycling order.
#[must_use]
pub fn choices(id: SettingId) -> Vec<String> {
    let names: &[&str] = match id {
        SettingId::IconTheme => &["none", "unicode", "emoji"],
        SettingId::Appearance => &["system", "dark", "light"],
        SettingId::ShowHidden | SettingId::PreviewPane | SettingId::RememberWindowSize => &["off", "on"],
        SettingId::DocView => &["formatted", "source"],
        SettingId::ImageOpenIn => &["modal", "window"],
        SettingId::TabBar => &["auto", "always"],
        SettingId::Density => &["comfortable", "compact"],
        SettingId::Zoom => return zoom_steps().map(|percent| format!("{percent}%")).collect(),
    };
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Index of the current value of `id` in [`choices`].
#[must_use]
pub fn current(config: &FileConfig, id: SettingId) -> usize {
    match id {
        SettingId::IconTheme => IconTheme::ALL
            .iter()
            .position(|theme| *theme == config.ui.icon_theme())
            .unwrap_or(0),
        SettingId::Appearance => Appearance::ALL
            .iter()
            .position(|appearance| *appearance == config.ui.appearance)
            .unwrap_or(0),
        SettingId::ShowHidden => usize::from(config.general.show_hidden),
        SettingId::PreviewPane => usize::from(config.preview.enabled),
        SettingId::DocView => usize::from(config.preview.doc_view == DocViewMode::Source),
        SettingId::ImageOpenIn => usize::from(config.image.open_in == ImageOpenIn::Window),
        SettingId::TabBar => usize::from(config.ui.tab_bar == TabBarMode::Always),
        SettingId::Density => usize::from(config.ui.density == Density::Compact),
        SettingId::Zoom => zoom_steps()
            .position(|percent| percent >= config.ui.zoom)
            .unwrap_or_else(|| zoom_steps().count() - 1),
        SettingId::RememberWindowSize => usize::from(config.ui.remember_window_size),
    }
}

pub(super) fn open(state: &mut AppState) -> Vec<Effect> {
    if matches!(state.overlay, crate::state::types::Overlay::Image(_)) {
        state.overlay = crate::state::types::Overlay::None;
    }
    let _ = state.tabs.open_settings();
    state.dirty = true;
    Vec::new()
}

fn rows(state: &AppState) -> Vec<SettingId> {
    settings_for(state.windows_supported)
}

pub(super) fn cursor_action(state: &mut AppState, action: Action) -> Option<Vec<Effect>> {
    let count = rows(state).len();
    let TabKind::Settings(settings) = &mut state.tabs.active_tab_mut().kind else {
        return None;
    };
    let last = count.saturating_sub(1);
    let cursor = settings.cursor.min(last);
    let target = match action {
        Action::ScrollDown | Action::HalfPageDown | Action::PageDown => (cursor + 1).min(last),
        Action::ScrollUp | Action::HalfPageUp | Action::PageUp => cursor.saturating_sub(1),
        Action::ScrollTop => 0,
        Action::ScrollBottom => last,
        Action::SettingNext => return Some(step(state, 1)),
        Action::SettingPrev => return Some(step(state, -1)),
        _ => return None,
    };
    if target != settings.cursor {
        settings.cursor = target;
        state.dirty = true;
    }
    Some(Vec::new())
}

fn step(state: &mut AppState, delta: isize) -> Vec<Effect> {
    let rows = rows(state);
    let TabKind::Settings(settings) = &state.tabs.active_tab().kind else {
        return Vec::new();
    };
    let Some(&id) = rows.get(settings.cursor) else {
        return Vec::new();
    };
    let count = choices(id).len();
    let now = current(&state.config.file, id);
    let next = if id == SettingId::Zoom {
        now.saturating_add_signed(delta).min(count - 1)
    } else {
        now.checked_add_signed(delta).unwrap_or(count - 1) % count
    };
    if next == now {
        return Vec::new();
    }
    set(state, id, next)
}

pub(super) fn set(state: &mut AppState, id: SettingId, index: usize) -> Vec<Effect> {
    let options = choices(id);
    if index >= options.len() || !id.applies(state.windows_supported) {
        return Vec::new();
    }
    state.dirty = true;
    let on = index == 1;
    let (mut effects, edit) = match id {
        SettingId::IconTheme => {
            let theme = IconTheme::ALL[index];
            state.config.file.ui.icon_theme = Some(theme);
            (Vec::new(), text("ui", "icon_theme", theme.name()))
        }
        SettingId::Appearance => {
            let appearance = Appearance::ALL[index];
            state.config.file.ui.appearance = appearance;
            (Vec::new(), text("ui", "appearance", appearance.name()))
        }
        SettingId::ShowHidden => {
            state.config.file.general.show_hidden = on;
            state.config.show_hidden = on;
            let effects = if state.explorer.show_hidden == on {
                Vec::new()
            } else {
                dispatch_action(state, Action::ToggleHidden)
            };
            (
                effects,
                SettingEdit::new("general", "show_hidden", SettingValue::Bool(on)),
            )
        }
        SettingId::PreviewPane => (
            update(state, AppEvent::SetPreviewEnabled(on)),
            SettingEdit::new("preview", "enabled", SettingValue::Bool(on)),
        ),
        SettingId::DocView => {
            let (mode, name) = if on {
                (DocViewMode::Source, "source")
            } else {
                (DocViewMode::Formatted, "formatted")
            };
            state.config.file.preview.doc_view = mode;
            let effects = update(
                state,
                AppEvent::SetDocView {
                    host: None,
                    mode: ViewMode::from(mode),
                },
            );
            (effects, text("preview", "doc_view", name))
        }
        SettingId::ImageOpenIn => {
            state.config.file.image.open_in = if on {
                ImageOpenIn::Window
            } else {
                ImageOpenIn::Modal
            };
            (Vec::new(), text("image", "open_in", &options[index]))
        }
        SettingId::TabBar => {
            state.config.file.ui.tab_bar = if on { TabBarMode::Always } else { TabBarMode::Auto };
            (Vec::new(), text("ui", "tab_bar", &options[index]))
        }
        SettingId::Density => {
            state.config.file.ui.density = if on {
                Density::Compact
            } else {
                Density::Comfortable
            };
            (Vec::new(), text("ui", "density", &options[index]))
        }
        SettingId::Zoom => {
            let percent = zoom_steps().nth(index).unwrap_or(100);
            state.config.file.ui.zoom = percent;
            (
                Vec::new(),
                SettingEdit::new("ui", "zoom", SettingValue::Int(i64::from(percent))),
            )
        }
        SettingId::RememberWindowSize => {
            state.config.file.ui.remember_window_size = on;
            (
                Vec::new(),
                SettingEdit::new("ui", "remember_window_size", SettingValue::Bool(on)),
            )
        }
    };
    effects.extend(save(state, vec![edit]));
    effects
}

pub(super) fn zoom_changed(state: &mut AppState, percent: u16) -> Vec<Effect> {
    let percent = percent.clamp(ZOOM_MIN_PERCENT, ZOOM_MAX_PERCENT);
    if state.config.file.ui.zoom == percent {
        return Vec::new();
    }
    state.config.file.ui.zoom = percent;
    state.dirty = true;
    save(
        state,
        vec![SettingEdit::new(
            "ui",
            "zoom",
            SettingValue::Int(i64::from(percent)),
        )],
    )
    .into_iter()
    .collect()
}

fn text(table: &'static str, key: &'static str, value: &str) -> SettingEdit {
    SettingEdit::new(table, key, SettingValue::Text(value.to_owned()))
}

fn save(state: &mut AppState, edits: Vec<SettingEdit>) -> Option<Effect> {
    let Some(path) = state.config_path.clone() else {
        state.set_warn(NO_CONFIG_PATH);
        return None;
    };
    Some(Effect::SaveSettings { path, edits })
}

pub(super) fn saved(state: &mut AppState, path: &std::path::Path, result: Result<(), String>) {
    match result {
        Ok(()) => state.set_info(format!("saved settings to {}", path.display())),
        Err(message) => state.status.set_error(format!("cannot save settings: {message}")),
    }
    state.dirty = true;
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::input::{KeyCode, KeyInput, KeyModifiers};
    use crate::state::types::SETTINGS_TITLE;

    fn state() -> AppState {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        state.viewport_size = (100, 30);
        state.config_path = Some(PathBuf::from("/cfg/config.toml"));
        state
    }

    fn key(state: &mut AppState, code: KeyCode) -> Vec<Effect> {
        update(state, AppEvent::Key(KeyInput::new(code, KeyModifiers::NONE)))
    }

    fn saved_edits(effects: &[Effect]) -> Vec<SettingEdit> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::SaveSettings { path, edits } => {
                    assert_eq!(path, Path::new("/cfg/config.toml"));
                    Some(edits.clone())
                }
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn cursor(state: &AppState) -> usize {
        match state.tabs.active_tab().kind {
            TabKind::Settings(settings) => settings.cursor,
            _ => panic!("expected the Settings tab"),
        }
    }

    #[test]
    fn settings_opens_once_by_command_chord_or_action() {
        let mut state = state();
        let _ = crate::state::ui_commands::dispatch(&mut state, ":settings");
        assert_eq!(state.tabs.active_tab().title, SETTINGS_TITLE);
        let tabs = state.tabs.tabs.len();
        let _ = state.tabs.select(0);
        let _ = key(&mut state, KeyCode::Char('g'));
        let _ = key(&mut state, KeyCode::Char('s'));
        assert_eq!(state.tabs.active_tab().title, SETTINGS_TITLE);
        let _ = dispatch_action(&mut state, Action::OpenSettings);
        assert_eq!(state.tabs.tabs.len(), tabs);
        let _ = key(&mut state, KeyCode::Char('q'));
        assert!(state.tabs.is_explorer_active());
    }

    #[test]
    fn keys_choose_rows_and_cycle_the_icon_theme_with_a_save_each_time() {
        let mut state = state();
        let _ = open(&mut state);
        assert_eq!(settings_for(false)[0], SettingId::IconTheme);
        let effects = key(&mut state, KeyCode::Char('l'));
        assert_eq!(state.config.file.ui.icon_theme(), IconTheme::Unicode);
        assert_eq!(saved_edits(&effects), [text("ui", "icon_theme", "unicode")]);
        let _ = key(&mut state, KeyCode::Enter);
        assert_eq!(state.config.file.ui.icon_theme(), IconTheme::Emoji);
        let _ = key(&mut state, KeyCode::Right);
        assert_eq!(state.config.file.ui.icon_theme(), IconTheme::None);
        let _ = key(&mut state, KeyCode::Char('h'));
        assert_eq!(state.config.file.ui.icon_theme(), IconTheme::Emoji);

        let _ = key(&mut state, KeyCode::Char('k'));
        assert_eq!(cursor(&state), 0);
        let _ = key(&mut state, KeyCode::Char('G'));
        assert_eq!(cursor(&state), settings_for(false).len() - 1);
        let _ = key(&mut state, KeyCode::Char('j'));
        assert_eq!(cursor(&state), settings_for(false).len() - 1);
        let _ = key(&mut state, KeyCode::Char('g'));
        let _ = key(&mut state, KeyCode::Char('g'));
        assert_eq!(cursor(&state), 0);
        let effects = crate::state::ui_commands::dispatch(&mut state, ":settings prev").expect("ui command");
        assert_eq!(saved_edits(&effects), [text("ui", "icon_theme", "unicode")]);
    }

    #[test]
    fn hidden_files_and_the_preview_apply_live_and_persist() {
        let mut state = state();
        let _ = open(&mut state);
        let _ = key(&mut state, KeyCode::Char('j'));
        let effects = key(&mut state, KeyCode::Char('l'));
        assert!(state.explorer.show_hidden && state.config.file.general.show_hidden);
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::LoadDir { .. }))
        );
        assert_eq!(
            saved_edits(&effects),
            [SettingEdit::new(
                "general",
                "show_hidden",
                SettingValue::Bool(true)
            )]
        );
        let _ = key(&mut state, KeyCode::Char('j'));
        let effects = key(&mut state, KeyCode::Char('l'));
        assert!(!state.config.file.preview.enabled);
        assert_eq!(
            saved_edits(&effects),
            [SettingEdit::new("preview", "enabled", SettingValue::Bool(false))]
        );
        let _ = key(&mut state, KeyCode::Char('j'));
        let effects = key(&mut state, KeyCode::Char('l'));
        assert_eq!(state.explorer.preview.doc.mode, ViewMode::Source);
        assert_eq!(saved_edits(&effects), [text("preview", "doc_view", "source")]);
    }

    #[test]
    fn desktop_rows_zoom_clamps_and_saves_and_terminal_only_rows_are_refused() {
        let mut state = state();
        state.windows_supported = true;
        assert!(!settings_for(true).contains(&SettingId::IconTheme));
        assert!(set(&mut state, SettingId::IconTheme, 2).is_empty());
        let effects = update(
            &mut state,
            AppEvent::SetSetting {
                id: SettingId::Zoom,
                index: 0,
            },
        );
        assert_eq!(state.config.file.ui.zoom, ZOOM_MIN_PERCENT);
        assert_eq!(
            saved_edits(&effects),
            [SettingEdit::new("ui", "zoom", SettingValue::Int(50))]
        );
        let effects = update(&mut state, AppEvent::ZoomChanged(20));
        assert!(effects.is_empty());
        let effects = update(&mut state, AppEvent::ZoomChanged(120));
        assert_eq!(current(&state.config.file, SettingId::Zoom), 7);
        assert_eq!(saved_edits(&effects).len(), 1);
        let _ = update(
            &mut state,
            AppEvent::SetSetting {
                id: SettingId::Density,
                index: 1,
            },
        );
        assert_eq!(state.config.file.ui.density, Density::Compact);
        let _ = update(
            &mut state,
            AppEvent::SetSetting {
                id: SettingId::TabBar,
                index: 1,
            },
        );
        assert_eq!(state.config.file.ui.tab_bar, TabBarMode::Always);
    }

    #[test]
    fn image_open_in_is_a_desktop_row_that_applies_live_and_persists() {
        let mut state = state();
        assert!(!settings_for(false).contains(&SettingId::ImageOpenIn));
        assert!(set(&mut state, SettingId::ImageOpenIn, 1).is_empty());
        assert_eq!(state.config.file.image.open_in, ImageOpenIn::Modal);
        state.windows_supported = true;
        assert_eq!(choices(SettingId::ImageOpenIn), ["modal", "window"]);
        let effects = set(&mut state, SettingId::ImageOpenIn, 1);
        assert_eq!(state.config.file.image.open_in, ImageOpenIn::Window);
        assert_eq!(current(&state.config.file, SettingId::ImageOpenIn), 1);
        assert_eq!(saved_edits(&effects), [text("image", "open_in", "window")]);
    }

    #[test]
    fn appearance_is_the_first_desktop_row_and_applies_live_and_persists() {
        let mut state = state();
        assert!(!settings_for(false).contains(&SettingId::Appearance));
        assert!(set(&mut state, SettingId::Appearance, 1).is_empty());
        assert_eq!(state.config.file.ui.appearance, Appearance::System);
        state.windows_supported = true;
        assert_eq!(settings_for(true)[0], SettingId::Appearance);
        assert_eq!(choices(SettingId::Appearance), ["system", "dark", "light"]);
        for (index, appearance) in Appearance::ALL.into_iter().enumerate().rev() {
            let effects = update(
                &mut state,
                AppEvent::SetSetting {
                    id: SettingId::Appearance,
                    index,
                },
            );
            assert_eq!(state.config.file.ui.appearance, appearance);
            assert_eq!(current(&state.config.file, SettingId::Appearance), index);
            assert_eq!(
                saved_edits(&effects),
                [text("ui", "appearance", appearance.name())]
            );
        }
    }

    #[test]
    fn without_a_config_path_changes_stay_live_and_warn() {
        let mut state = state();
        state.config_path = None;
        let effects = set(&mut state, SettingId::IconTheme, 1);
        assert!(effects.is_empty());
        assert_eq!(state.config.file.ui.icon_theme(), IconTheme::Unicode);
        assert_eq!(
            state.status.message.as_ref().map(|m| m.text.as_str()),
            Some(NO_CONFIG_PATH)
        );
    }

    #[test]
    fn save_results_are_reported() {
        let mut state = state();
        let path = PathBuf::from("/cfg/config.toml");
        let _ = update(
            &mut state,
            AppEvent::SettingsSaved {
                path: path.clone(),
                result: Ok(()),
            },
        );
        assert_eq!(
            state.status.message.as_ref().map(|m| m.text.as_str()),
            Some("saved settings to /cfg/config.toml")
        );
        let _ = update(
            &mut state,
            AppEvent::SettingsSaved {
                path,
                result: Err("denied".to_owned()),
            },
        );
        assert_eq!(
            state.status.message.as_ref().map(|m| m.text.as_str()),
            Some("cannot save settings: denied")
        );
    }
}
