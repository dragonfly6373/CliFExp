use clifexp_core::event::AppEvent;
use clifexp_core::state::{AppState, CandidateKind, CliMode, CompletionView, Focus, relative_age};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, FontFamily, FontId, Frame, Id, Order, Pos2, Sense, TextStyle, Ui, pos2, vec2};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ARROW_DOWNWARD, ICON_ARROW_UPWARD, ICON_DESCRIPTION, ICON_FOLDER, ICON_HISTORY, ICON_TERMINAL,
    ICON_TUNE,
};

use crate::theme;

const MAX_WIDTH: f32 = 560.0;
const ROW_HEIGHT: f32 = 26.0;
const VISIBLE_ITEMS: usize = 8;
const FOOTER: [(&str, &str); 3] = [("Tab", "complete"), ("", "select"), ("Enter", "run")];

const fn section(kind: CandidateKind) -> &'static str {
    match kind {
        CandidateKind::Command => "COMMANDS",
        CandidateKind::Flag => "FLAGS",
        CandidateKind::Dir => "DIRECTORIES",
        CandidateKind::File => "FILES",
    }
}

const fn glyph(kind: CandidateKind) -> MaterialIcon {
    match kind {
        CandidateKind::Command => ICON_TERMINAL,
        CandidateKind::Flag => ICON_TUNE,
        CandidateKind::Dir => ICON_FOLDER,
        CandidateKind::File => ICON_DESCRIPTION,
    }
}

pub fn visible(state: &AppState) -> Option<&CompletionView> {
    if state.focus != Focus::Cli(CliMode::Command) {
        return None;
    }
    state
        .cli
        .completion
        .as_ref()
        .filter(|view| view.line == state.cli.buffer && view.rows() > 0)
}

fn item_window(view: &CompletionView) -> (usize, usize) {
    let len = view.items.len();
    let start = if view.selected < len {
        view.selected.saturating_sub(VISIBLE_ITEMS - 1)
    } else {
        0
    };
    (start, (start + VISIBLE_ITEMS).min(len))
}

pub fn show(
    ui: &Ui,
    state: &AppState,
    anchor: Pos2,
    pivot: Align2,
    max_width: f32,
    intents: &mut Vec<AppEvent>,
) {
    let Some(view) = visible(state) else {
        return;
    };
    let width = max_width.clamp(200.0, MAX_WIDTH);
    egui::Area::new(Id::unique("cli-completion"))
        .order(Order::Foreground)
        .fixed_pos(anchor)
        .pivot(pivot)
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                popup(ui, view, width, intents);
            });
        });
}

fn popup(ui: &mut Ui, view: &CompletionView, width: f32, intents: &mut Vec<AppEvent>) {
    let (start, end) = item_window(view);
    let mut last_section = None;
    for (row, item) in view.items.iter().enumerate().take(end).skip(start) {
        let title = section(item.kind);
        if last_section != Some(title) {
            heading(ui, title);
            last_section = Some(title);
        }
        let detail = item.count.map_or_else(|| item.detail.clone(), item_count);
        let row_view = Row {
            icon: glyph(item.kind),
            text: &item.value,
            matched: view.typed.len().min(item.value.len()),
            highlight_at: 0,
            detail: &detail,
            selected: view.selected == row,
        };
        if row_view.show(ui, width).clicked() {
            intents.push(AppEvent::AcceptCompletion(row));
        }
    }
    if view.total > end - start {
        let more = view.total - (end - start);
        ui.label(egui::RichText::new(format!("  … {more} more")).weak().small());
    }
    if !view.history.is_empty() {
        if !view.items.is_empty() {
            ui.separator();
        }
        heading(ui, "HISTORY");
        let needle = view.typed.to_lowercase();
        for (offset, matched) in view.history.iter().enumerate() {
            let row = view.items.len() + offset;
            let at = matched.line.to_lowercase().find(&needle).unwrap_or(0);
            let age = matched.age.map_or_default(relative_age);
            let row_view = Row {
                icon: ICON_HISTORY,
                text: &matched.line,
                matched: if needle.is_empty() { 0 } else { view.typed.len() },
                highlight_at: at,
                detail: &age,
                selected: view.selected == row,
            };
            if row_view.show(ui, width).clicked() {
                intents.push(AppEvent::AcceptCompletion(row));
            }
        }
    }
    ui.separator();
    footer(ui);
}

fn item_count(count: usize) -> String {
    if count == 1 {
        "1 item".to_owned()
    } else {
        format!("{count} items")
    }
}

fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(title)
            .small()
            .strong()
            .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(2.0);
}

struct Row<'a> {
    icon: MaterialIcon,
    text: &'a str,
    matched: usize,
    highlight_at: usize,
    detail: &'a str,
    selected: bool,
}

impl Row<'_> {
    fn show(&self, ui: &mut Ui, width: f32) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
        let visuals = ui.visuals();
        let (text_color, strong, weak, icon_color) = if self.selected {
            ui.painter().rect_filled(rect, 4.0, theme::ACCENT);
            (
                theme::ON_ACCENT,
                theme::ON_ACCENT,
                theme::ON_ACCENT.gamma_multiply(0.8),
                theme::ON_ACCENT,
            )
        } else {
            if response.hovered() {
                ui.painter()
                    .rect_filled(rect, 4.0, visuals.widgets.hovered.weak_bg_fill);
            }
            (
                visuals.text_color(),
                visuals.strong_text_color(),
                visuals.weak_text_color(),
                theme::ACCENT,
            )
        };
        let font = TextStyle::Monospace.resolve(ui.style());
        let icon_font = FontId::new(16.0, FontFamily::Name(egui_material_icons::FONT_FAMILY.into()));
        let center = rect.left_center();
        ui.painter().text(
            pos2(center.x + 10.0, center.y),
            Align2::LEFT_CENTER,
            self.icon.codepoint,
            icon_font,
            icon_color,
        );
        let detail_galley =
            ui.painter()
                .layout_no_wrap(self.detail.to_owned(), TextStyle::Small.resolve(ui.style()), weak);
        let detail_pos = pos2(
            rect.right() - 10.0 - detail_galley.size().x,
            center.y - detail_galley.size().y / 2.0,
        );
        let text_left = center.x + 34.0;
        let mut job = LayoutJob::default();
        let text = self.text;
        let start = text.floor_char_boundary(self.highlight_at.min(text.len()));
        let end = text.floor_char_boundary((start + self.matched).min(text.len()));
        job.append(&text[..start], 0.0, TextFormat::simple(font.clone(), text_color));
        job.append(&text[start..end], 0.0, TextFormat::simple(font.clone(), strong));
        job.append(&text[end..], 0.0, TextFormat::simple(font, text_color));
        job.wrap.max_width = (detail_pos.x - text_left - 12.0).max(40.0);
        job.wrap.max_rows = 1;
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            pos2(text_left, center.y - galley.size().y / 2.0),
            galley,
            text_color,
        );
        ui.painter().galley(detail_pos, detail_galley, weak);
        response
    }
}

fn footer(ui: &mut Ui) {
    let font = TextStyle::Small.resolve(ui.style());
    let strong = ui.visuals().strong_text_color();
    let weak = ui.visuals().weak_text_color();
    let mut job = LayoutJob::default();
    for (idx, (key, desc)) in FOOTER.iter().enumerate() {
        if idx > 0 {
            job.append("  ·  ", 0.0, TextFormat::simple(font.clone(), weak));
        }
        if key.is_empty() {
            let arrows = FontId::new(
                font.size,
                FontFamily::Name(egui_material_icons::FONT_FAMILY.into()),
            );
            let glyphs = format!("{}{}", ICON_ARROW_UPWARD.codepoint, ICON_ARROW_DOWNWARD.codepoint);
            job.append(&glyphs, 0.0, TextFormat::simple(arrows, strong));
        } else {
            job.append(key, 0.0, TextFormat::simple(font.clone(), strong));
        }
        job.append(&format!(" {desc}"), 0.0, TextFormat::simple(font.clone(), weak));
    }
    ui.add_space(4.0);
    ui.label(job);
    ui.add_space(2.0);
}

#[cfg(test)]
mod tests {
    use clifexp_core::state::{CompletionItem, HistoryMatch};

    use super::*;

    fn view(items: usize, selected: usize) -> CompletionView {
        CompletionView {
            line: "cp f".to_owned(),
            start: 3,
            end: 4,
            typed: "f".to_owned(),
            common: "f".to_owned(),
            items: (0..items)
                .map(|i| CompletionItem {
                    value: format!("f{i}"),
                    kind: CandidateKind::File,
                    detail: String::new(),
                    count: None,
                })
                .collect(),
            total: items,
            history: vec![HistoryMatch {
                line: "cp f0 x".to_owned(),
                age: None,
            }],
            selected,
            moved: selected > 0,
            ghost: String::new(),
        }
    }

    #[test]
    fn item_window_keeps_the_selection_visible() {
        assert_eq!(item_window(&view(3, 0)), (0, 3));
        assert_eq!(item_window(&view(20, 0)), (0, 8));
        assert_eq!(item_window(&view(20, 12)), (5, 13));
        assert_eq!(item_window(&view(20, 20)), (0, 8));
    }

    #[test]
    fn item_counts_are_pluralised() {
        assert_eq!(item_count(1), "1 item");
        assert_eq!(item_count(6), "6 items");
    }

    #[test]
    fn sections_and_glyphs_follow_the_candidate_kind() {
        assert_eq!(section(CandidateKind::Dir), "DIRECTORIES");
        assert_eq!(section(CandidateKind::Flag), "FLAGS");
        assert_eq!(glyph(CandidateKind::Command).codepoint, ICON_TERMINAL.codepoint);
    }
}
