use clifexp_core::state::{EXPLORER_CHROME_ROWS, TabKind};
use egui::{CentralPanel, Frame, Layout, Panel, RichText, Ui};

use super::{DrawCtx, explorer, preview};
use crate::theme::{LIST_HEADER_HEIGHT, PREVIEW_DEFAULT_FRACTION, PREVIEW_MIN_WIDTH, ROW_HEIGHT};

const CELL_WIDTH: f32 = 8.0;

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>) -> (u16, u16) {
    let rect = ui.max_rect();
    let cells = (
        cells(rect.width(), CELL_WIDTH),
        cells(rect.height() - LIST_HEADER_HEIGHT, ROW_HEIGHT).saturating_add(EXPLORER_CHROME_ROWS),
    );
    let state = ctx.state;
    match &state.tabs.active_tab().kind {
        TabKind::Explorer => {
            if state.is_preview_visible() {
                let max = (rect.width() * 0.7).max(PREVIEW_MIN_WIDTH);
                let _ = Panel::right("preview")
                    .resizable(true)
                    .default_size((rect.width() * PREVIEW_DEFAULT_FRACTION).max(PREVIEW_MIN_WIDTH))
                    .size_range(PREVIEW_MIN_WIDTH..=max)
                    .show(ui, |ui| preview::show(ui, state, ctx.ui_state));
            }
            let _ = CentralPanel::default()
                .frame(Frame::new())
                .show(ui, |ui| explorer::show(ui, ctx));
        }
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

fn output(ui: &mut Ui, lines: &[String], scroll: usize) {
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for line in lines.iter().skip(scroll) {
                ui.label(RichText::new(line).monospace());
            }
        });
}

pub fn placeholder(ui: &mut Ui, title: &str, detail: &str) {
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
