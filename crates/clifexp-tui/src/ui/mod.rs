pub mod cli;
pub mod doc;
pub mod explorer;
pub mod icons;
pub mod layout;
pub mod modal;
pub mod panel;
pub mod preview;
pub mod settings;
pub mod status;
pub mod tabbar;

#[cfg(test)]
mod tests;

use std::ffi::OsStr;

use ratatui::Frame;
use ratatui::layout::Rect;
use std::borrow::Cow;

use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols;

use clifexp_core::state::{AppState, Config, Overlay, TabId, TabKind, ViewMode};

use crate::image::ImageView;

#[derive(Debug, Clone, Copy)]
pub struct Symbols {
    pub sep: &'static str,
    pub overflow_left: &'static str,
    pub overflow_right: &'static str,
    pub ellipsis: &'static str,
    pub cross: &'static str,
}

impl Symbols {
    pub const UTF8: Self = Self {
        sep: " │ ",
        overflow_left: "‹ ",
        overflow_right: " ›",
        ellipsis: "…",
        cross: "×",
    };

    pub const ASCII: Self = Self {
        sep: " | ",
        overflow_left: "< ",
        overflow_right: " >",
        ellipsis: "...",
        cross: "x",
    };
}

pub const ASCII_BORDER: symbols::border::Set<'static> = symbols::border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
};

const ASCII_REPLACEMENTS: [(char, &str); 14] = [
    ('…', "..."),
    ('✓', "ok"),
    ('—', "-"),
    ('–', "-"),
    ('‹', "<"),
    ('›', ">"),
    ('×', "x"),
    ('│', "|"),
    ('•', "*"),
    ('↪', ">"),
    ('☐', "[ ]"),
    ('☑', "[x]"),
    ('→', "->"),
    ('←', "<-"),
];

#[must_use]
pub fn ascii_text(text: &str) -> Cow<'_, str> {
    if !text
        .chars()
        .any(|ch| ASCII_REPLACEMENTS.iter().any(|(glyph, _)| *glyph == ch))
    {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ASCII_REPLACEMENTS.iter().find(|(glyph, _)| *glyph == ch) {
            Some((_, replacement)) => out.push_str(replacement),
            None => out.push(ch),
        }
    }
    Cow::Owned(out)
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub tab_bar: Style,
    pub tab_active: Style,
    pub tab_inactive: Style,
    pub tab_overflow: Style,
    pub status_bar: Style,
    pub status_sep: Style,
    pub msg_info: Style,
    pub msg_warn: Style,
    pub msg_error: Style,
    pub cli_prompt: Style,
    pub cli_text: Style,
    pub cli_hint: Style,
    pub too_small: Style,
    pub explorer_header: Style,
    pub explorer_selected: Style,
    pub explorer_dir: Style,
    pub explorer_file: Style,
    pub explorer_symlink: Style,
    pub explorer_broken: Style,
    pub explorer_error: Style,
    pub explorer_dim: Style,
    pub explorer_match: Style,
    pub doc_match: Style,
    pub doc_match_current: Style,
    pub git_staged: Style,
    pub git_modified: Style,
    pub git_untracked: Style,
    pub git_conflict: Style,
    pub preview_border: Style,
    pub preview_label: Style,
    pub modal_border: Style,
    pub modal_title: Style,
    pub modal_hint: Style,
    pub symbols: Symbols,
    pub ascii: bool,
}

impl Theme {
    #[must_use]
    pub fn for_config(config: &Config) -> Self {
        let symbols = if config.ascii {
            Symbols::ASCII
        } else {
            Symbols::UTF8
        };
        if config.no_color {
            Self {
                tab_bar: Style::default(),
                tab_active: Style::default().add_modifier(Modifier::REVERSED),
                tab_inactive: Style::default(),
                tab_overflow: Style::default().add_modifier(Modifier::BOLD),
                status_bar: Style::default().add_modifier(Modifier::REVERSED),
                status_sep: Style::default().add_modifier(Modifier::REVERSED),
                msg_info: Style::default().add_modifier(Modifier::BOLD),
                msg_warn: Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                msg_error: Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD),
                cli_prompt: Style::default().add_modifier(Modifier::BOLD),
                cli_text: Style::default(),
                cli_hint: Style::default(),
                too_small: Style::default().add_modifier(Modifier::BOLD),
                explorer_header: Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                explorer_selected: Style::default().add_modifier(Modifier::REVERSED),
                explorer_dir: Style::default().add_modifier(Modifier::BOLD),
                explorer_file: Style::default(),
                explorer_symlink: Style::default().add_modifier(Modifier::DIM),
                explorer_broken: Style::default().add_modifier(Modifier::UNDERLINED),
                explorer_error: Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                explorer_dim: Style::default().add_modifier(Modifier::DIM),
                explorer_match: Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                doc_match: Style::default().add_modifier(Modifier::REVERSED),
                doc_match_current: Style::default()
                    .add_modifier(Modifier::REVERSED | Modifier::BOLD | Modifier::UNDERLINED),
                git_staged: Style::default().add_modifier(Modifier::BOLD),
                git_modified: Style::default().add_modifier(Modifier::BOLD),
                git_untracked: Style::default().add_modifier(Modifier::DIM),
                git_conflict: Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                preview_border: Style::default(),
                preview_label: Style::default().add_modifier(Modifier::BOLD),
                modal_border: Style::default(),
                modal_title: Style::default().add_modifier(Modifier::BOLD),
                modal_hint: Style::default().add_modifier(Modifier::DIM),
                symbols,
                ascii: config.ascii,
            }
        } else {
            Self {
                tab_bar: Style::default().bg(Color::DarkGray).fg(Color::White),
                tab_active: Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::REVERSED | Modifier::BOLD),
                tab_inactive: Style::default().bg(Color::DarkGray).fg(Color::Gray),
                tab_overflow: Style::default()
                    .bg(Color::DarkGray)
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
                status_bar: Style::default().bg(Color::DarkGray).fg(Color::White),
                status_sep: Style::default().bg(Color::DarkGray).fg(Color::Gray),
                msg_info: Style::default()
                    .bg(Color::DarkGray)
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
                msg_warn: Style::default()
                    .bg(Color::DarkGray)
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
                msg_error: Style::default()
                    .bg(Color::Red)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
                cli_prompt: Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                cli_text: Style::default(),
                cli_hint: Style::default().fg(Color::DarkGray),
                too_small: Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                explorer_header: Style::default().fg(Color::DarkGray).add_modifier(Modifier::BOLD),
                explorer_selected: Style::default().add_modifier(Modifier::REVERSED),
                explorer_dir: Style::default().fg(Color::Blue).add_modifier(Modifier::BOLD),
                explorer_file: Style::default(),
                explorer_symlink: Style::default().add_modifier(Modifier::DIM),
                explorer_broken: Style::default().fg(Color::Red),
                explorer_error: Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                explorer_dim: Style::default().fg(Color::DarkGray),
                explorer_match: Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                doc_match: Style::default().add_modifier(Modifier::REVERSED),
                doc_match_current: Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
                git_staged: Style::default().fg(Color::Green),
                git_modified: Style::default().fg(Color::Yellow),
                git_untracked: Style::default().fg(Color::Red).add_modifier(Modifier::DIM),
                git_conflict: Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                preview_border: Style::default().fg(Color::DarkGray),
                preview_label: Style::default().fg(Color::Cyan),
                modal_border: Style::default().fg(Color::Cyan),
                modal_title: Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                modal_hint: Style::default().fg(Color::DarkGray),
                symbols,
                ascii: config.ascii,
            }
        }
    }
}

#[must_use]
pub fn is_no_color_env(val: Option<&OsStr>) -> bool {
    val.is_some_and(|v| !v.is_empty())
}

#[must_use]
pub fn no_color_from_env() -> bool {
    is_no_color_env(std::env::var_os("NO_COLOR").as_deref())
}

pub fn draw(state: &AppState, frame: &mut Frame<'_>, images: &mut ImageView) {
    let theme = Theme::for_config(&state.config);
    let area = frame.area();
    if layout::is_too_small(area) {
        layout::render_too_small(frame, area, &theme);
        return;
    }
    let areas = layout::split(area, state.panel_rows());
    tabbar::render(state, frame, areas.tabbar, &theme);
    match &state.tabs.active_tab().kind {
        TabKind::Explorer => {
            if preview::is_visible(state, areas.viewport.width) {
                let [list_area, preview_area] = preview::split_viewport(areas.viewport);
                explorer::render(state, frame, list_area, &theme);
                preview::render(state, frame, preview_area, &theme);
            } else {
                explorer::render(state, frame, areas.viewport, &theme);
            }
        }
        TabKind::Output(out) => {
            doc::render(
                frame,
                areas.viewport,
                &out.doc,
                out.scroll,
                &out.search,
                &theme,
                !state.config.no_color,
            );
            if let Some(cursor) = out.link_cursor() {
                doc::mark_row(frame, areas.viewport, cursor, out.scroll, theme.explorer_selected);
            }
        }
        TabKind::Document(tab) => {
            doc::render_view(
                frame,
                areas.viewport,
                &tab.view,
                &theme,
                !state.config.no_color,
                images,
            );
        }
        TabKind::Settings(settings) => settings::render(state, frame, areas.viewport, *settings, &theme),
    }
    panel::render(state, frame, areas.panel, &theme);
    status::render(state, frame, areas.status, &theme, images.protocol_name());
    cli::render(state, frame, areas.cli, &theme);
    modal::render(state, frame, area, areas.viewport, &theme, images);
}

#[must_use]
pub fn image_view_box(state: &AppState, area: Rect, images: &ImageView) -> Option<(u32, u32)> {
    let Overlay::Image(modal_state) = &state.overlay else {
        return None;
    };
    if layout::is_too_small(area) {
        return None;
    }
    let areas = layout::split(area, state.panel_rows());
    let inner = modal::inner_area(modal::outer_area(state, modal_state, area, areas.viewport));
    Some(images.pixel_box(inner))
}

#[must_use]
pub fn pdf_tab_viewport(state: &AppState, area: Rect, images: &ImageView) -> Option<(TabId, u32, u32, u32)> {
    if layout::is_too_small(area) {
        return None;
    }
    let TabKind::Document(tab) = &state.tabs.active_tab().kind else {
        return None;
    };
    if tab.view.mode != ViewMode::Page {
        return None;
    }
    let areas = layout::split(area, state.panel_rows());
    let body = doc::body_area(areas.viewport, &tab.view);
    if body.width == 0 || body.height == 0 {
        return None;
    }
    let (width_centipt, height_centipt, ppp_milli) = images.pdf_viewport_centipt(body);
    Some((state.tabs.active_id(), width_centipt, height_centipt, ppp_milli))
}
