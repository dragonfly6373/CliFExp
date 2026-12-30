use std::collections::HashMap;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{
    Action, AppState, DocHost, DocWindow, DocWindowId, MessageLevel, Overlay, ViewMode, ViewModes, view_modes,
};
use clifexp_platform::print::PrintBackendKind;
use clifexp_render::doc::{DocKind, StyledDoc};
use egui::{
    Align, Button, CentralPanel, Context, CornerRadius, Frame, Key, Label, Layout, Margin, Panel, Popup,
    Rect, RichText, Sense, TextEdit, TextStyle, Ui, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2,
};
use egui_material_icons::icons::{
    ICON_CLOSE, ICON_KEYBOARD_ARROW_DOWN, ICON_KEYBOARD_ARROW_UP, ICON_MORE_VERT, ICON_SEARCH,
};

use super::doc_viewer;
use super::header::{flat_icon, icon};
use super::pdf_page_view::{self, PDF_FOOTER_HINTS, PdfWindowUi};
use crate::input::KeyTranslator;
use crate::theme::{self, ICON_SIZE};

pub const WINDOW_SIZE: [f32; 2] = [960.0, 720.0];
pub const WINDOW_MIN_SIZE: [f32; 2] = [360.0, 240.0];
pub const TOC_MIN_WIDTH: f32 = 720.0;
pub const TOC_WIDTH: f32 = 240.0;
pub const BODY_MARGIN: f32 = 16.0;
const MENU_WIDTH: f32 = 220.0;
const SWITCH_WIDTH: f32 = 150.0;
pub const FOOTER_HINTS: &str =
    "j / k scroll · / find · n / N match · ] / [ page · t contents · r reload · q close";

#[derive(Debug, Default)]
pub struct WindowUi {
    keys: KeyTranslator,
    find: String,
    focus_seq: u64,
    focused: bool,
    reported: Option<(usize, usize)>,
    find_was_open: bool,
    wheel: f32,
    pdf: PdfWindowUi,
}

#[derive(Debug, Default)]
pub struct DocWindowsUi {
    windows: HashMap<DocWindowId, WindowUi>,
}

#[must_use]
pub fn viewport_id(id: DocWindowId) -> ViewportId {
    ViewportId::from_hash_of(("doc-window", id.raw()))
}

#[must_use]
pub fn window_title(window: &DocWindow) -> String {
    format!("{} — clifexp", window.title)
}

pub fn show_all(ctx: &Context, state: &AppState, ui_state: &mut DocWindowsUi, intents: &mut Vec<AppEvent>) {
    ui_state.windows.retain(|id, _| state.windows.get(*id).is_some());
    let prompt = match &state.overlay {
        Overlay::Confirm(confirm) => Some(confirm.prompt.as_str()),
        _ => None,
    };
    for window in &state.windows.list {
        let window_ui = ui_state.windows.entry(window.id).or_insert_with(|| WindowUi {
            focus_seq: window.focus_seq,
            ..WindowUi::default()
        });
        let id = viewport_id(window.id);
        if window_ui.focus_seq != window.focus_seq {
            window_ui.focus_seq = window.focus_seq;
            ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
        }
        let builder = ViewportBuilder::default()
            .with_title(window_title(window))
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(WINDOW_MIN_SIZE);
        ctx.show_viewport_immediate(id, builder, |ui, _| {
            window_contents(
                ui,
                window,
                window_ui,
                prompt,
                state.print_availability.as_ref(),
                intents,
            );
        });
    }
}

fn window_contents(
    ui: &mut Ui,
    window: &DocWindow,
    window_ui: &mut WindowUi,
    prompt: Option<&str>,
    print_availability: Option<&Result<PrintBackendKind, String>>,
    intents: &mut Vec<AppEvent>,
) {
    let id = window.id;
    let ctx = ui.ctx().clone();
    let (events, close, focused) = ctx.input(|i| {
        (
            i.events.clone(),
            i.viewport().close_requested(),
            i.viewport().focused.unwrap_or(false),
        )
    });
    if close {
        intents.push(AppEvent::DocWindowClosed(id));
        return;
    }
    if focused && !window_ui.focused {
        intents.push(AppEvent::DocWindowFocused(id));
    }
    window_ui.focused = focused;
    let typing = ctx.memory(|m| m.focused().is_some()) || Popup::is_any_open(&ctx);
    if !typing {
        let mut keys = Vec::new();
        for event in &events {
            let _ = window_ui.keys.translate(event, &mut keys);
        }
        window_ui.keys.shell.clear();
        intents.extend(keys.into_iter().filter_map(|event| match event {
            AppEvent::Key(key) => Some(AppEvent::DocWindowKey { id, key }),
            _ => None,
        }));
    }
    if !window.find_open {
        window_ui.find.clear();
    }
    let palette = theme::palette(ui.visuals());
    let _ = Panel::top(("doc-window-header", id.raw()))
        .frame(
            Frame::new()
                .fill(palette.header)
                .inner_margin(Margin::symmetric(12, 6)),
        )
        .show(ui, |ui| header(ui, window, print_availability, intents));
    if window.find_open {
        let _ = Panel::top(("doc-window-find", id.raw()))
            .frame(
                Frame::new()
                    .fill(palette.header)
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| find_bar(ui, window, window_ui, intents));
    }
    window_ui.find_was_open = window.find_open;
    if let Some(banner) = &window.view.banner
        && window.view.mode != ViewMode::Page
    {
        let _ = Panel::top(("doc-window-banner", id.raw()))
            .frame(
                Frame::new()
                    .fill(palette.header)
                    .inner_margin(Margin::symmetric(16, 6)),
            )
            .show(ui, |ui| {
                let _ = ui.label(
                    RichText::new(banner)
                        .color(theme::message_color(MessageLevel::Warn))
                        .small(),
                );
            });
    }
    let _ = Panel::bottom(("doc-window-footer", id.raw()))
        .frame(
            Frame::new()
                .fill(palette.header)
                .inner_margin(Margin::symmetric(12, 6)),
        )
        .show(ui, |ui| footer(ui, window, window_ui, prompt, intents));
    let is_pdf_page = window.view.mode == ViewMode::Page && window.view.pdf.is_some();
    let pdf_toc = window.view.toc_visible
        && ui.available_width() >= TOC_MIN_WIDTH
        && window.view.pdf.as_ref().is_some_and(|pdf| pdf.page_count() > 0);
    if pdf_toc && let Some(pdf) = &window.view.pdf {
        let _ = Panel::right(("doc-window-toc", id.raw()))
            .exact_size(TOC_WIDTH)
            .frame(Frame::new().fill(palette.window).inner_margin(Margin::same(12)))
            .show(ui, |ui| {
                pdf_page_view::show_contents_panel(ui, window, pdf, &mut window_ui.pdf, intents);
            });
    } else {
        let toc = window.view.toc_visible
            && ui.available_width() >= TOC_MIN_WIDTH
            && window
                .view
                .doc
                .as_ref()
                .is_some_and(|doc| !doc.outline.is_empty());
        if toc && let Some(doc) = &window.view.doc {
            let _ = Panel::right(("doc-window-toc", id.raw()))
                .exact_size(TOC_WIDTH)
                .frame(Frame::new().fill(palette.window).inner_margin(Margin::same(12)))
                .show(ui, |ui| contents(ui, window, doc, intents));
        }
    }
    if is_pdf_page && let Some(pdf) = &window.view.pdf {
        let bg = pdf_page_view::canvas_background(ui.visuals());
        let _ = CentralPanel::default()
            .frame(Frame::new().fill(bg))
            .show(ui, |ui| {
                pdf_page_view::show_canvas(ui, window, pdf, &mut window_ui.pdf, intents);
            });
    } else {
        let _ = CentralPanel::default()
            .frame(Frame::new().fill(palette.view))
            .show(ui, |ui| body(ui, window, window_ui, intents));
    }
}

fn header(
    ui: &mut Ui,
    window: &DocWindow,
    print_availability: Option<&Result<PrintBackendKind, String>>,
    intents: &mut Vec<AppEvent>,
) {
    let id = window.id;
    let modes = view_modes(&window.source.path);
    if modes == ViewModes::PageAndText {
        pdf_header(ui, window, print_availability, intents);
        return;
    }
    let both = modes == ViewModes::Both;
    ui.horizontal(|ui| {
        let right = 2.0 * 36.0 + if both { SWITCH_WIDTH } else { 0.0 };
        ui.allocate_ui_with_layout(
            vec2((ui.available_width() - right).max(60.0), 38.0),
            Layout::top_down(Align::Center),
            |ui| {
                let _ = ui.add(Label::new(RichText::new(&window.title).strong()).truncate());
                if let Some(parent) = window.source.path.parent() {
                    let _ =
                        ui.add(Label::new(RichText::new(parent.to_string_lossy()).weak().small()).truncate());
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let menu = ui
                .add(Button::new(icon(ICON_MORE_VERT).size(ICON_SIZE)).frame_when_inactive(false))
                .on_hover_text("Document menu");
            let _ = Popup::menu(&menu).show(|ui| document_menu(ui, window, print_availability, intents));
            if flat_icon(ui, ICON_SEARCH, true, "Find (/)").clicked() {
                intents.push(AppEvent::DocWindowAction {
                    id,
                    action: Action::OpenFind,
                });
            }
            if both {
                ui.add_space(8.0);
                if let Some(mode) = doc_viewer::view_switch(ui, window.view.mode) {
                    intents.push(AppEvent::SetDocView {
                        host: Some(DocHost::Window(id)),
                        mode,
                    });
                }
            }
        });
    });
}

fn pdf_header(
    ui: &mut Ui,
    window: &DocWindow,
    print_availability: Option<&Result<PrintBackendKind, String>>,
    intents: &mut Vec<AppEvent>,
) {
    let id = window.id;
    ui.horizontal(|ui| {
        if let Some(mode) = doc_viewer::pdf_view_switch(ui, window.view.mode) {
            intents.push(AppEvent::SetDocView {
                host: Some(DocHost::Window(id)),
                mode,
            });
        }
        if window.view.mode == ViewMode::Page
            && let Some(pdf) = &window.view.pdf
        {
            ui.add_space(6.0);
            pdf_page_view::header_zoom_controls(ui, window, pdf, intents);
        }
        let right = 2.0 * 36.0;
        let center_w = (ui.available_width() - right).max(60.0);
        ui.allocate_ui_with_layout(vec2(center_w, 38.0), Layout::top_down(Align::Center), |ui| {
            let _ = ui.add(Label::new(RichText::new(&window.title).strong()).truncate());
            let subtitle = match (
                window.source.path.parent(),
                window.view.page_position().map(|(_, total)| total),
            ) {
                (Some(parent), Some(total)) => {
                    let pages = if total == 1 {
                        "1 page".to_owned()
                    } else {
                        format!("{total} pages")
                    };
                    format!("{} · {pages}", parent.to_string_lossy())
                }
                (Some(parent), None) => parent.to_string_lossy().into_owned(),
                (None, Some(total)) => format!("{total} pages"),
                (None, None) => String::new(),
            };
            if !subtitle.is_empty() {
                let _ = ui.add(Label::new(RichText::new(subtitle).weak().small()).truncate());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let menu = ui
                .add(Button::new(icon(ICON_MORE_VERT).size(ICON_SIZE)).frame_when_inactive(false))
                .on_hover_text("Document menu");
            let _ = Popup::menu(&menu).show(|ui| document_menu(ui, window, print_availability, intents));
            if flat_icon(ui, ICON_SEARCH, true, "Find (/)").clicked() {
                intents.push(AppEvent::DocWindowAction {
                    id,
                    action: Action::OpenFind,
                });
            }
        });
    });
}

fn document_menu(
    ui: &mut Ui,
    window: &DocWindow,
    print_availability: Option<&Result<PrintBackendKind, String>>,
    intents: &mut Vec<AppEvent>,
) {
    ui.set_width(MENU_WIDTH);
    let id = window.id;
    let item = |ui: &mut Ui, label: &str, hint: &str, enabled: bool| {
        ui.add_enabled(
            enabled,
            Button::new(label)
                .shortcut_text(RichText::new(hint).weak())
                .frame_when_inactive(false)
                .min_size(vec2(MENU_WIDTH, 28.0)),
        )
    };
    if item(ui, "Reload", "r", true).clicked() {
        intents.push(AppEvent::DocWindowAction {
            id,
            action: Action::ReloadDoc,
        });
        ui.close();
    }
    let pdf = view_modes(&window.source.path) == ViewModes::PageAndText
        || window
            .view
            .doc
            .as_ref()
            .is_some_and(|doc| doc.meta.kind == DocKind::Pdf);
    let (print_enabled, print_reason) = if !pdf {
        (false, "Available for PDF documents")
    } else if let Some(Err(reason)) = print_availability {
        (false, reason.as_str())
    } else {
        (true, "")
    };
    let mut print_resp = item(ui, "Print…", "Ctrl+P", print_enabled);
    if !print_enabled {
        print_resp = print_resp.on_disabled_hover_text(print_reason);
    }
    if print_resp.clicked() {
        intents.push(AppEvent::DocWindowAction {
            id,
            action: Action::PrintDocument,
        });
        ui.close();
    }
    if item(ui, "Export as Text…", "", pdf)
        .on_disabled_hover_text("Available for PDF documents")
        .clicked()
    {
        intents.push(AppEvent::DocWindowExport(id));
        ui.close();
    }
    if item(ui, "Copy Path", "", true).clicked() {
        ui.ctx()
            .copy_text(window.source.path.to_string_lossy().into_owned());
        ui.close();
    }
    if item(ui, "Show in Explorer", "", true).clicked() {
        intents.push(AppEvent::DocWindowReveal(id));
        ui.close();
    }
    ui.separator();
    if item(ui, "Close", "q", true).clicked() {
        intents.push(AppEvent::DocWindowAction {
            id,
            action: Action::CloseWindow,
        });
        ui.close();
    }
}

fn find_bar(ui: &mut Ui, window: &DocWindow, window_ui: &mut WindowUi, intents: &mut Vec<AppEvent>) {
    let id = window.id;
    let action = |action| AppEvent::DocWindowAction { id, action };
    ui.horizontal(|ui| {
        let _ = ui.label(icon(ICON_SEARCH).size(ICON_SIZE).weak());
        let edit = ui.add(
            TextEdit::singleline(&mut window_ui.find)
                .hint_text("Find in document")
                .desired_width((ui.available_width() - 210.0).max(120.0)),
        );
        if !window_ui.find_was_open {
            edit.request_focus();
        }
        if edit.changed() {
            intents.push(AppEvent::DocWindowFind {
                id,
                query: window_ui.find.clone(),
            });
        }
        let (escape, enter, shift) = ui.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                i.modifiers.shift,
            )
        });
        if edit.lost_focus() && escape {
            intents.push(action(Action::ClearSearch));
        } else if edit.lost_focus() && enter {
            intents.push(action(if shift {
                Action::SearchPrev
            } else {
                Action::SearchNext
            }));
            edit.request_focus();
        }
        let match_page = if window.view.mode == ViewMode::Page {
            window.view.search.current_match().and_then(|found| {
                let doc = window.view.doc.as_ref().filter(|d| !d.pages.is_empty())?;
                Some(doc.pages.partition_point(|&start| start <= found.line).max(1))
            })
        } else {
            None
        };
        let count = match window.view.search.status() {
            Some(status) if window.view.search.matches.is_empty() => {
                RichText::new(status).color(ui.visuals().error_fg_color)
            }
            Some(status) => match match_page {
                Some(page) => RichText::new(format!("{status} · Page {page}")).weak(),
                None => RichText::new(status).weak(),
            },
            None => RichText::new(""),
        };
        let count_w = if match_page.is_some() { 145.0 } else { 90.0 };
        let _ = ui.add_sized(vec2(count_w, 20.0), Label::new(count.small()));
        let stepping = !window.view.search.matches.is_empty();
        if flat_icon(ui, ICON_KEYBOARD_ARROW_UP, stepping, "Previous match (N)").clicked() {
            intents.push(action(Action::SearchPrev));
        }
        if flat_icon(ui, ICON_KEYBOARD_ARROW_DOWN, stepping, "Next match (n)").clicked() {
            intents.push(action(Action::SearchNext));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if flat_icon(ui, ICON_CLOSE, true, "Close find (Esc)").clicked() {
                intents.push(action(Action::ClearSearch));
            }
        });
    });
}

fn footer(
    ui: &mut Ui,
    window: &DocWindow,
    window_ui: &mut WindowUi,
    prompt: Option<&str>,
    intents: &mut Vec<AppEvent>,
) {
    let is_pdf_page = window.view.mode == ViewMode::Page && window.view.pdf.is_some();
    ui.horizontal(|ui| {
        if let Some(prompt) = prompt {
            let _ = ui.label(
                RichText::new(prompt)
                    .color(theme::message_color(MessageLevel::Warn))
                    .small(),
            );
        } else {
            let hints = if is_pdf_page {
                PDF_FOOTER_HINTS
            } else {
                FOOTER_HINTS
            };
            let _ = ui.label(RichText::new(hints).weak().small());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if is_pdf_page && let Some(pdf) = &window.view.pdf {
                pdf_page_view::footer_controls(ui, window, pdf, &mut window_ui.pdf, intents);
                return;
            }
            let _ = ui.label(
                RichText::new(position_label(window.view.position(window.rows)))
                    .weak()
                    .small(),
            );
            if let Some((page, pages)) = window.view.page_position() {
                let _ = ui.label(RichText::new(format!("Page {page} / {pages} ·")).weak().small());
            }
            if let Some(status) = window.view.search.status() {
                let _ = ui.label(RichText::new(format!("{status} ·")).weak().small());
            }
        });
    });
}

#[must_use]
pub fn position_label((line, total, pct): (usize, usize, usize)) -> String {
    if total == 0 {
        "Line 0 / 0".to_owned()
    } else {
        format!("Line {line} / {total} · {pct}%")
    }
}

fn contents(ui: &mut Ui, window: &DocWindow, doc: &StyledDoc, intents: &mut Vec<AppEvent>) {
    let _ = ui.label(RichText::new("CONTENTS").weak().small());
    ui.add_space(6.0);
    let current = doc
        .outline
        .iter()
        .rposition(|item| item.line <= window.view.scroll)
        .unwrap_or(0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            for (index, item) in doc.outline.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(f32::from(item.level.saturating_sub(1)) * 14.0);
                    let text = RichText::new(&item.title);
                    let text = if index == current { text.strong() } else { text };
                    if ui
                        .add(
                            Button::new(text)
                                .truncate()
                                .frame_when_inactive(false)
                                .selected(index == current),
                        )
                        .clicked()
                    {
                        intents.push(AppEvent::DocWindowScroll {
                            id: window.id,
                            lines: scroll_delta(window.view.scroll, item.line),
                        });
                    }
                });
            }
        });
}

#[must_use]
pub fn scroll_delta(from: usize, to: usize) -> isize {
    let to = isize::try_from(to).unwrap_or(isize::MAX);
    let from = isize::try_from(from).unwrap_or(isize::MAX);
    to - from
}

#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn body_cells(width: f32, height: f32, char_width: f32, row_height: f32) -> (usize, usize) {
    let cols = ((width - 2.0 * BODY_MARGIN) / char_width.max(1.0))
        .floor()
        .max(1.0) as usize;
    let rows = ((height - 2.0 * BODY_MARGIN) / row_height.max(1.0))
        .floor()
        .max(1.0) as usize;
    (cols, rows)
}

fn body(ui: &mut Ui, window: &DocWindow, window_ui: &mut WindowUi, intents: &mut Vec<AppEvent>) {
    let id = window.id;
    let rect = ui.max_rect();
    let font = TextStyle::Monospace.resolve(ui.style());
    let row_height = ui.text_style_height(&TextStyle::Monospace);
    let char_width = doc_viewer::char_width(ui);
    let (cols, rows) = body_cells(rect.width(), rect.height(), char_width, row_height);
    if window_ui.reported != Some((cols, rows)) {
        window_ui.reported = Some((cols, rows));
        intents.push(AppEvent::DocWindowResized { id, cols, rows });
    }
    let response = ui.allocate_rect(rect, Sense::hover());
    if response.hovered() {
        let delta = ui.input(|i| i.smooth_scroll_delta.y);
        window_ui.wheel -= delta / row_height;
        let whole = window_ui.wheel.trunc();
        if whole != 0.0 {
            window_ui.wheel -= whole;
            #[allow(clippy::cast_possible_truncation)]
            intents.push(AppEvent::DocWindowScroll {
                id,
                lines: whole as isize,
            });
        }
    }
    let origin = rect.min + vec2(BODY_MARGIN, BODY_MARGIN);
    let painter = ui.painter_at(rect);
    let Some(doc) = &window.view.doc else {
        let (text, color) = match &window.view.error {
            Some(error) => (error.as_str(), ui.visuals().error_fg_color),
            None => ("Rendering…", ui.visuals().weak_text_color()),
        };
        let _ = painter.text(
            origin,
            egui::Align2::LEFT_TOP,
            text,
            egui::FontId::proportional(14.0),
            color,
        );
        return;
    };
    let visuals = ui.visuals().clone();
    let first = window.view.scroll;
    for (offset, line) in doc.lines.iter().skip(first).take(rows).enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = origin.y + offset as f32 * row_height;
        let job = doc_viewer::searched_job(line, &window.view.search, first + offset, &font, &visuals);
        let galley = painter.layout_job(job);
        painter.galley(pos2(origin.x, y), galley, visuals.text_color());
    }
    scrollbar(ui, rect, window, doc.len(), rows);
}

#[allow(clippy::cast_precision_loss)]
fn scrollbar(ui: &Ui, rect: Rect, window: &DocWindow, total: usize, rows: usize) {
    if total <= rows {
        return;
    }
    let track = Rect::from_min_max(
        pos2(rect.right() - 6.0, rect.top() + 4.0),
        pos2(rect.right() - 2.0, rect.bottom() - 4.0),
    );
    let height = (track.height() * rows as f32 / total as f32).max(24.0);
    let top = track.top() + (track.height() - height) * window.view.scroll as f32 / (total - rows) as f32;
    let thumb = Rect::from_min_size(pos2(track.left(), top), vec2(track.width(), height));
    ui.painter().rect_filled(
        thumb,
        CornerRadius::same(2),
        ui.visuals().widgets.inactive.bg_fill.gamma_multiply(1.5),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_cells_subtract_margins_and_never_reach_zero() {
        assert_eq!(body_cells(832.0, 432.0, 8.0, 16.0), (100, 25));
        assert_eq!(body_cells(10.0, 10.0, 8.0, 16.0), (1, 1));
    }

    #[test]
    fn position_label_matches_the_design() {
        assert_eq!(position_label((1, 30, 100)), "Line 1 / 30 · 100%");
        assert_eq!(position_label((0, 0, 100)), "Line 0 / 0");
    }

    #[test]
    fn scroll_delta_is_signed() {
        assert_eq!(scroll_delta(10, 4), -6);
        assert_eq!(scroll_delta(4, 10), 6);
    }
}
