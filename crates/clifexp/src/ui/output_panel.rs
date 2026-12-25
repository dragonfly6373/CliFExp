use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, AppState, OUTPUT_PANEL_MIN_ROWS, OutputTabState, ResultTarget};
use egui::text::LayoutJob;
use egui::{
    Align, Button, CursorIcon, FontSelection, Frame, Layout, Margin, Panel, Rect, RichText, ScrollArea,
    Sense, TextStyle, Ui, WidgetText, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_CLOSE, ICON_CONTENT_COPY, ICON_OPEN_IN_BROWSER, ICON_OPEN_IN_NEW, ICON_REPLAY, ICON_STOP, ICON_TAB,
};

use super::DrawCtx;
use super::doc_viewer::searched_job;
use crate::theme;

const HEADER_HEIGHT: f32 = 30.0;
const MARGIN: Margin = Margin::symmetric(8, 4);
const MAX_FRACTION: f32 = 0.7;
const ROW_BUTTON_WIDTH: f32 = 64.0;

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>) -> Option<Rect> {
    let state = ctx.state;
    let out = state.output_panel.shown()?;
    let row_height = ui.text_style_height(&TextStyle::Monospace);
    let chrome = HEADER_HEIGHT + MARGIN.sum().y;
    let rows = state.output_panel.height;
    let wanted = chrome + rows_height(rows, row_height);
    let available = ui.available_rect_before_wrap().height();
    let mut panel = Panel::bottom("output_panel")
        .resizable(true)
        .min_size(chrome + rows_height(OUTPUT_PANEL_MIN_ROWS, row_height))
        .max_size((available * MAX_FRACTION).max(wanted.min(available)))
        .frame(
            Frame::side_top_panel(ui.style())
                .fill(ui.visuals().extreme_bg_color)
                .inner_margin(MARGIN),
        );
    panel = if ctx.ui_state.panel_rows == Some(rows) {
        panel.default_size(wanted)
    } else {
        panel.exact_size(wanted)
    };
    let intents = &mut *ctx.intents;
    let rect = panel
        .show(ui, |ui| {
            header(ui, state, out, intents);
            body(ui, state, out, row_height, intents);
        })
        .response
        .rect;
    let shown = rows_in(rect.height() - chrome, row_height).unwrap_or(rows);
    if ctx.ui_state.panel_rows == Some(rows) && shown != rows {
        ctx.intents.push(AppEvent::OutputPanelResized(shown));
        ctx.ui_state.panel_rows = Some(shown);
    } else {
        ctx.ui_state.panel_rows = Some(rows);
    }
    Some(rect)
}

pub fn unfocus_on_outside_click(ui: &Ui, state: &AppState, rect: Option<Rect>, intents: &mut Vec<AppEvent>) {
    let Some(rect) = rect else {
        return;
    };
    if !state.output_panel.focused {
        return;
    }
    let outside = ui.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !rect.contains(pos))
    });
    if outside {
        intents.push(AppEvent::OutputPanelFocus(false));
    }
}

#[allow(clippy::cast_precision_loss)]
fn rows_height(rows: usize, row_height: f32) -> f32 {
    rows as f32 * row_height
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rows_in(height: f32, row_height: f32) -> Option<usize> {
    let rows = (height / row_height).floor();
    (rows.is_finite() && rows >= 1.0).then_some(rows as usize)
}

fn header(ui: &mut Ui, state: &AppState, out: &OutputTabState, intents: &mut Vec<AppEvent>) {
    let focused = state.output_panel.focused;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), HEADER_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            let command = RichText::new(format!("$ {}", out.command)).monospace().strong();
            let command = if focused {
                command.color(theme::ACCENT)
            } else {
                command
            };
            if ui.add(egui::Label::new(command).sense(Sense::click())).clicked() {
                intents.push(AppEvent::OutputPanelFocus(true));
            }
            let count = out.lines.len();
            let noun = if count == 1 { "line" } else { "lines" };
            ui.weak(format!("{count} {noun}"));
            if let Some((first, last)) = state.output_panel.selection() {
                ui.weak(format!("· {} selected", last - first + 1));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = |ui: &mut Ui, icon: MaterialIcon, label: &str, hint: &str| {
                    let text = icon_label(ui, icon, RichText::new(label));
                    ui.add(Button::new(text)).on_hover_text(hint).clicked()
                };
                if ui
                    .add(Button::new(ICON_CLOSE.rich_text()).frame(false))
                    .on_hover_text("Close the output panel (Esc)")
                    .clicked()
                {
                    intents.push(AppEvent::OutputPanelClose);
                }
                if button(
                    ui,
                    ICON_TAB,
                    "Open in Tab",
                    "Move this result into the Output tab (t)",
                ) {
                    intents.push(AppEvent::Action(Action::OutputToTab));
                }
                if button(ui, ICON_CONTENT_COPY, "Copy All", "Copy every line (Y)") {
                    intents.push(AppEvent::Action(Action::CopyOutput));
                }
                if state.commands.running.is_empty() {
                    if button(ui, ICON_REPLAY, "Re-run", "Run the command again (r)") {
                        intents.push(AppEvent::Action(Action::RerunCommand));
                    }
                } else {
                    let error = ui.visuals().error_fg_color;
                    let stop = Button::new(icon_label(ui, ICON_STOP, RichText::new("Stop").color(error)));
                    if ui
                        .add(stop)
                        .on_hover_text("Stop the running command (Ctrl+C)")
                        .clicked()
                    {
                        intents.push(AppEvent::Action(Action::CancelOrClearMessage));
                    }
                    ui.spinner();
                }
            });
        },
    );
}

fn body(ui: &mut Ui, state: &AppState, out: &OutputTabState, row_height: f32, intents: &mut Vec<AppEvent>) {
    let font = TextStyle::Monospace.resolve(ui.style());
    let visuals = ui.visuals().clone();
    let focused = state.output_panel.focused;
    let cursor_fill = if focused {
        visuals.selection.bg_fill.gamma_multiply(0.45)
    } else {
        visuals.widgets.hovered.bg_fill
    };
    let selection_fill = visuals.selection.bg_fill.gamma_multiply(0.25);
    let selection = state.output_panel.selection();
    let start = out.scroll.min(out.doc.len());
    let lines = &out.doc.lines[start..];
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let _ = ScrollArea::both()
            .id_salt("output_panel")
            .auto_shrink([false, false])
            .show_rows(ui, row_height, lines.len(), |ui, range| {
                for index in range {
                    let line = start + index;
                    let job = searched_job(&lines[index], &out.search, line, &font, &visuals);
                    let galley = ui.painter().layout_job(job);
                    let width = ui.available_width().max(galley.size().x);
                    let (rect, response) = ui.allocate_exact_size(vec2(width, row_height), Sense::click());
                    if selection.is_some_and(|(first, last)| (first..=last).contains(&line)) {
                        ui.painter().rect_filled(rect, 0.0, selection_fill);
                    }
                    if line == out.cursor {
                        ui.painter().rect_filled(rect, 0.0, cursor_fill);
                    }
                    ui.painter().galley(rect.min, galley, visuals.text_color());
                    let target = out.target_at(line);
                    let link = matches!(target, Some(ResultTarget::Link(_)));
                    let url = out.url_at(line).is_some();
                    let response = if target.is_some() {
                        response.on_hover_cursor(CursorIcon::PointingHand)
                    } else {
                        response
                    };
                    if response.double_clicked() {
                        intents.push(AppEvent::OutputPanelClicked { line, open: true });
                    } else if response.clicked() {
                        intents.push(AppEvent::OutputPanelClicked { line, open: false });
                    }
                    if response.hovered() {
                        row_actions(ui, rect, line, link, url, intents);
                    }
                }
            });
    });
}

fn row_actions(ui: &mut Ui, rect: Rect, line: usize, link: bool, url: bool, intents: &mut Vec<AppEvent>) {
    let visible = ui.clip_rect().intersect(rect);
    let mut right = visible.right();
    let mut place = |ui: &mut Ui, icon: MaterialIcon, label: &str, hint: &str| {
        let text = icon_label(ui, icon, RichText::new(label).small());
        let area = Rect::from_min_max(
            egui::pos2(right - ROW_BUTTON_WIDTH, rect.top()),
            egui::pos2(right, rect.bottom()),
        );
        right -= ROW_BUTTON_WIDTH + 4.0;
        ui.put(area, Button::new(text)).on_hover_text(hint).clicked()
    };
    if place(ui, ICON_CONTENT_COPY, "Copy", "Copy this line (y)") {
        intents.push(AppEvent::OutputPanelClicked { line, open: false });
        intents.push(AppEvent::Action(Action::CopyLine));
    }
    if link && place(ui, ICON_OPEN_IN_NEW, "Open", "Open this file or folder (Enter)") {
        intents.push(AppEvent::OutputPanelClicked { line, open: true });
    }
    if url
        && place(
            ui,
            ICON_OPEN_IN_BROWSER,
            "Browser",
            "Open the web address in the browser (o)",
        )
    {
        intents.push(AppEvent::OutputPanelClicked { line, open: false });
        intents.push(AppEvent::Action(Action::OpenInBrowser));
    }
}

fn icon_label(ui: &Ui, icon: MaterialIcon, label: RichText) -> WidgetText {
    let mut job = LayoutJob::default();
    let style = ui.style();
    icon.rich_text()
        .append_to(&mut job, style, FontSelection::Default, Align::Center);
    RichText::new(" ").append_to(&mut job, style, FontSelection::Default, Align::Center);
    label.append_to(&mut job, style, FontSelection::Default, Align::Center);
    WidgetText::from(job)
}
