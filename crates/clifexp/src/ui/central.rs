use clifexp_core::state::{AppState, EXPLORER_CHROME_ROWS, TabKind};
use clifexp_platform::listing::is_dir_like;
use clifexp_platform::meta::Entry;
use egui::{Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Ui, pos2, vec2};
use egui_material_icons::icons::{ICON_DRAFT, ICON_FOLDER};

use super::ViewMode;
use super::header::icon;
use crate::theme::{self, ROW_HEIGHT};
use crate::view;

const CELL_WIDTH: f32 = 8.0;
const GRID_TILE: f32 = 112.0;

pub fn show(ui: &mut Ui, state: &AppState, view_mode: ViewMode) -> (u16, u16) {
    let rect = ui.max_rect();
    let cells = (
        cells(rect.width(), CELL_WIDTH),
        cells(rect.height(), ROW_HEIGHT).saturating_add(EXPLORER_CHROME_ROWS),
    );
    match &state.tabs.active_tab().kind {
        TabKind::Explorer => match view_mode {
            ViewMode::List => explorer_list(ui, state, rect),
            ViewMode::Grid => explorer_grid(ui, state),
        },
        TabKind::Document(doc) => placeholder(
            ui,
            &doc.path.to_string_lossy(),
            "Document rendering arrives with the desktop DocViewer (T051).",
        ),
        TabKind::Output(out) => output(ui, &out.lines, out.scroll),
    }
    cells
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn cells(len: f32, cell: f32) -> u16 {
    (len / cell).floor().clamp(0.0, f32::from(u16::MAX)) as u16
}

fn entry_glyph(entry: &Entry) -> egui_material_icons::MaterialIcon {
    if is_dir_like(entry.kind) {
        ICON_FOLDER
    } else {
        ICON_DRAFT
    }
}

fn explorer_list(ui: &mut Ui, state: &AppState, rect: Rect) {
    let explorer = &state.explorer;
    if explorer.visible_len() == 0 {
        let text = if explorer.is_filtered() {
            "No matches"
        } else {
            "Empty folder"
        };
        placeholder(ui, text, "");
        return;
    }
    let rows = view_rows(rect.height());
    let painter = ui.painter_at(rect);
    let text_color = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let font = FontId::proportional(14.0);
    let icon_font = FontId::new(
        theme::ICON_SIZE,
        egui::FontFamily::Name(egui_material_icons::FONT_FAMILY.into()),
    );
    for (offset, row) in (explorer.scroll..explorer.visible_len()).take(rows).enumerate() {
        let Some(entry) = explorer.visible_entry(row) else {
            continue;
        };
        #[allow(clippy::cast_precision_loss)]
        let top = rect.top() + offset as f32 * ROW_HEIGHT;
        let row_rect = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), ROW_HEIGHT));
        let selected = row == explorer.cursor;
        if selected {
            painter.rect_filled(row_rect, 0.0, theme::ACCENT);
        }
        let fg = if selected { Color32::WHITE } else { text_color };
        let dir = is_dir_like(entry.kind);
        let icon_color = if selected {
            Color32::WHITE
        } else if dir {
            theme::ACCENT
        } else {
            weak
        };
        let mid = row_rect.center().y;
        let _ = painter.text(
            pos2(row_rect.left() + 12.0, mid),
            Align2::LEFT_CENTER,
            entry_glyph(entry).codepoint,
            icon_font.clone(),
            icon_color,
        );
        let _ = painter.text(
            pos2(row_rect.left() + 40.0, mid),
            Align2::LEFT_CENTER,
            &entry.name,
            font.clone(),
            fg,
        );
        if !dir && let Some(size) = entry.size {
            let _ = painter.text(
                pos2(row_rect.right() - 12.0, mid),
                Align2::RIGHT_CENTER,
                view::size_label(size),
                font.clone(),
                if selected { Color32::WHITE } else { weak },
            );
        }
    }
    let _ = ui.allocate_rect(rect, Sense::hover());
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn view_rows(height: f32) -> usize {
    (height / ROW_HEIGHT).floor().max(1.0) as usize
}

fn explorer_grid(ui: &mut Ui, state: &AppState) {
    let explorer = &state.explorer;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for row in 0..explorer.visible_len() {
                    let Some(entry) = explorer.visible_entry(row) else {
                        continue;
                    };
                    let selected = row == explorer.cursor;
                    let color = if is_dir_like(entry.kind) {
                        theme::ACCENT
                    } else {
                        ui.visuals().weak_text_color()
                    };
                    let _ = ui.allocate_ui_with_layout(
                        vec2(GRID_TILE, GRID_TILE * 0.8),
                        Layout::top_down(Align::Center),
                        |ui| {
                            let frame = egui::Frame::new()
                                .fill(if selected {
                                    theme::ACCENT.gamma_multiply(0.25)
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(4)
                                .inner_margin(6);
                            let _ = frame.show(ui, |ui| {
                                ui.set_width(GRID_TILE - 12.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(icon(entry_glyph(entry)).size(36.0).color(color));
                                    ui.add(egui::Label::new(&entry.name).truncate());
                                });
                            });
                            if selected {
                                ui.scroll_to_cursor(None);
                            }
                        },
                    );
                }
            });
        });
}

fn output(ui: &mut Ui, lines: &[String], scroll: usize) {
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for line in lines.iter().skip(scroll) {
                ui.label(RichText::new(line).monospace());
            }
        });
}

fn placeholder(ui: &mut Ui, title: &str, detail: &str) {
    ui.with_layout(Layout::centered_and_justified(egui::Direction::TopDown), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() / 3.0);
            ui.label(RichText::new(title).heading().weak());
            if !detail.is_empty() {
                ui.label(RichText::new(detail).weak());
            }
        });
    });
}
