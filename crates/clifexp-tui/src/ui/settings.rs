use clifexp_core::state::{
    AppState, SettingId, SettingsState, setting_choices, setting_current, settings_for,
};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::ui::Theme;
use crate::ui::icons::{SAMPLES, glyph};

const LABEL_WIDTH: usize = 26;

pub const SETTINGS_HINT: &str = "Press : for commands, h / l or Enter to change a setting, q to close";

#[must_use]
pub fn lines(state: &AppState, settings: SettingsState, theme: &Theme) -> Vec<Line<'static>> {
    let rows = settings_for(false);
    let cursor = settings.cursor.min(rows.len().saturating_sub(1));
    let (marker, open, close) = if theme.ascii {
        (">", "<", ">")
    } else {
        ("›", "‹", "›")
    };
    let mut out = vec![
        Line::styled(" Settings", theme.explorer_header.add_modifier(Modifier::BOLD)),
        Line::default(),
    ];
    for (index, &id) in rows.iter().enumerate() {
        let selected = index == cursor;
        let current = setting_current(&state.config.file, id);
        let mut spans = vec![
            Span::raw(format!(" {} ", if selected { marker } else { " " })),
            Span::styled(
                format!("{:<LABEL_WIDTH$}", id.label()),
                if selected {
                    theme.explorer_selected
                } else {
                    Style::default()
                },
            ),
            Span::raw(" "),
        ];
        for (choice_index, choice) in setting_choices(id).into_iter().enumerate() {
            if choice_index > 0 {
                spans.push(Span::raw(" "));
            }
            if choice_index == current {
                spans.push(Span::styled(
                    format!("{open}{choice}{close}"),
                    Style::default().add_modifier(Modifier::BOLD),
                ));
            } else {
                spans.push(Span::styled(format!(" {choice} "), theme.explorer_dim));
            }
        }
        out.push(Line::from(spans));
    }
    out.push(Line::default());
    if let Some(&id) = rows.get(cursor) {
        out.push(Line::styled(format!("   {}", id.help()), theme.explorer_dim));
        if id == SettingId::IconTheme {
            out.push(Line::default());
            let icon_theme = state.config.file.ui.icon_theme();
            for (kind, name) in SAMPLES {
                let icon = glyph(kind, icon_theme, theme.ascii);
                let text = if icon.is_empty() {
                    format!("     {name}")
                } else {
                    format!("     {icon} {name}")
                };
                out.push(Line::raw(text));
            }
        }
    }
    out.push(Line::default());
    let saved = state.config_path.as_ref().map_or_else(
        || "   Changes last for this session: there is no config file location".to_owned(),
        |path| format!("   Changes are saved to {}", path.display()),
    );
    out.push(Line::styled(saved, theme.explorer_dim));
    out
}

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, settings: SettingsState, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    frame.render_widget(Paragraph::new(lines(state, settings, theme)), area);
}
