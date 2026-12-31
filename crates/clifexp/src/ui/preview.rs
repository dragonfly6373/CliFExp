use std::sync::Arc;

use clifexp_core::event::AppEvent;
use clifexp_core::preview::PreviewContent;
use clifexp_core::state::{Action, AppState, MessageLevel, ViewModes, view_modes};
use clifexp_platform::meta::EntryKind;
use clifexp_render::classify::classify_by_extension;
use clifexp_render::doc::StyledDoc;
use clifexp_render::pdf::RenderedPage;
use egui::{
    Align, Color32, CornerRadius, Grid, Layout, Rect, RichText, ScrollArea, Sense, Spinner, Stroke,
    StrokeKind, TextureHandle, Ui, pos2, vec2,
};
use egui_material_icons::icons::ICON_OPEN_IN_NEW;

use super::header::{flat_icon, icon};
use super::{UiState, doc_viewer, pdf_page_view};
use crate::explorer::{self, FileIcon};
use crate::theme;
use crate::view;

const LARGE_ICON: f32 = 64.0;

#[must_use]
pub fn is_document(path: &std::path::Path) -> bool {
    classify_by_extension(path).is_some_and(|target| target.is_doc_tab())
}

#[must_use]
pub fn is_image(path: &std::path::Path) -> bool {
    classify_by_extension(path).is_some_and(|target| target.is_image())
}

fn title(ui: &mut Ui, name: &str, kind: &str, detail: &str) {
    ui.vertical(|ui| {
        ui.add(egui::Label::new(RichText::new(name).strong().size(15.0)).truncate());
        ui.label(RichText::new(format!("{kind} · {detail}")).weak());
    });
}

pub fn show(ui: &mut Ui, state: &AppState, ui_state: &mut UiState, intents: &mut Vec<AppEvent>) {
    let explorer = &state.explorer;
    let preview = &explorer.preview;
    let (target, kind, detail) = if let Some(pin) = &preview.pinned {
        let kind = ui_state.kinds.of("", EntryKind::Dir);
        let loaded = preview.path.as_ref().is_some_and(|p| p.path == pin.path);
        let detail = match preview.content.as_ref().filter(|_| loaded) {
            Some(PreviewContent::Directory { total, .. }) => explorer::items_label(*total),
            _ => "Properties".to_owned(),
        };
        (pin.path.as_path(), kind, detail)
    } else {
        let Some(entry) = explorer.selected_entry() else {
            empty(ui, "Nothing selected");
            return;
        };
        let kind = ui_state.kinds.of_entry(entry);
        let detail = explorer::size_cell(entry, &explorer.child_counts);
        (entry.path.as_path(), kind, detail)
    };
    let name = view::folder_title(target);
    let weak = ui.visuals().weak_text_color();
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            icon(theme::file_glyph(kind.icon))
                .size(28.0)
                .color(theme::file_color(kind.icon, weak)),
        );
        let document = preview.pinned.is_none() && is_document(target);
        let image = preview.pinned.is_none() && is_image(target);
        if image {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if flat_icon(ui, ICON_OPEN_IN_NEW, true, "Open in new window").clicked() {
                    intents.push(AppEvent::Action(Action::OpenInWindow));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    title(ui, &name, &kind.label, &detail);
                });
            });
        } else if document {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if flat_icon(ui, ICON_OPEN_IN_NEW, true, "Open in new window (Enter)").clicked() {
                    intents.push(AppEvent::Action(Action::OpenSelected));
                }
                if view_modes(target) == ViewModes::Both
                    && let Some(mode) = doc_viewer::view_switch(ui, preview.doc.mode)
                {
                    intents.push(AppEvent::SetDocView { host: None, mode });
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    title(ui, &name, &kind.label, &detail);
                });
            });
        } else {
            title(ui, &name, &kind.label, &detail);
        }
    });
    if preview.pinned.is_some() {
        ui.label(RichText::new(target.to_string_lossy()).weak().small());
    }
    ui.separator();

    let avail_w =
        (ui.available_width() - ui.spacing().scroll.bar_width - ui.spacing().scroll.bar_outer_margin)
            .max(1.0);
    let cols = doc_viewer::columns(avail_w, doc_viewer::char_width(ui));
    if ui_state.preview_cols != Some(cols) {
        ui_state.preview_cols = Some(cols);
        intents.push(AppEvent::PreviewResized { cols });
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let width_px = ((avail_w * ui.ctx().pixels_per_point())
        .round()
        .clamp(160.0, 2048.0) as u32)
        .div_ceil(32)
        * 32;
    if ui_state.preview_pixel_width != Some(width_px) {
        ui_state.preview_pixel_width = Some(width_px);
        intents.push(AppEvent::PreviewPixelWidth(width_px));
    }
    let texture_side = pdf_page_view::max_texture_side(ui.ctx());
    if ui_state.preview_texture_side != Some(texture_side) {
        ui_state.preview_texture_side = Some(texture_side);
        intents.push(AppEvent::PreviewTextureLimit(texture_side));
    }
    let current = preview.path.as_ref().is_some_and(|p| p.path == target);
    match preview.content.as_ref().filter(|_| current) {
        Some(PreviewContent::Document { doc, truncated }) => document_peek(ui, doc, *truncated, intents),
        Some(PreviewContent::PdfPage { page, total_pages }) => {
            pdf_page_peek(ui, page, *total_pages, ui_state, intents);
        }
        Some(content) => {
            ui_state.preview_pdf_texture.clear();
            body(ui, content, ui_state, kind.icon);
        }
        None => {
            ui_state.preview_pdf_texture.clear();
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.add(Spinner::new());
                ui.label(RichText::new("Loading preview").weak());
            });
        }
    }
}

fn pdf_page_peek(
    ui: &mut Ui,
    page: &Arc<RenderedPage>,
    total_pages: usize,
    ui_state: &mut UiState,
    intents: &mut Vec<AppEvent>,
) {
    let tex_id = ui_state
        .preview_pdf_texture
        .get_or_upload(ui.ctx(), page)
        .map(TextureHandle::id);
    let palette = theme::palette(ui.visuals());
    ScrollArea::vertical()
        .id_salt("preview-pdf-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(6.0);
            #[allow(clippy::cast_precision_loss)]
            let aspect = page.height.max(1) as f32 / page.width.max(1) as f32;
            let width = (ui.available_width() - 8.0).max(64.0);
            let height = (width * aspect).max(64.0);
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::WHITE);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            if let Some(tex_id) = tex_id {
                ui.painter().image(tex_id, rect, uv, Color32::WHITE);
            }
            ui.painter().rect_stroke(
                rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, palette.border),
                StrokeKind::Outside,
            );
            ui.add_space(8.0);
            let page_info = if total_pages <= 1 {
                "Page 1 of 1".to_owned()
            } else {
                format!("Page 1 of {total_pages}")
            };
            ui.horizontal(|ui| {
                let _ = ui.label(RichText::new(page_info).weak().small());
                if total_pages > 1 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Open to read the rest").weak())
                                    .frame_when_inactive(false),
                            )
                            .on_hover_text("Open in new window (Enter)")
                            .clicked()
                        {
                            intents.push(AppEvent::Action(Action::OpenSelected));
                        }
                    });
                }
            });
            ui.add_space(8.0);
        });
}

fn document_peek(ui: &mut Ui, doc: &StyledDoc, truncated: bool, intents: &mut Vec<AppEvent>) {
    if doc.lines.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("Empty file").weak());
        return;
    }
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    let visuals = ui.visuals().clone();
    ScrollArea::both()
        .id_salt("preview-doc")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for line in &doc.lines {
                if line.spans.is_empty() {
                    ui.add_space(row_height);
                } else {
                    ui.add(egui::Label::new(doc_viewer::layout_line(line, &font, &visuals)).extend());
                }
            }
            if truncated {
                ui.add_space(8.0);
                if ui
                    .add(
                        egui::Button::new(RichText::new("Open to read the rest").weak())
                            .frame_when_inactive(false),
                    )
                    .on_hover_text("Open in new window (Enter)")
                    .clicked()
                {
                    intents.push(AppEvent::Action(Action::OpenSelected));
                }
            }
        });
}

fn body(ui: &mut Ui, content: &PreviewContent, ui_state: &mut UiState, file_icon: FileIcon) {
    let weak = ui.visuals().weak_text_color();
    match content {
        PreviewContent::Directory {
            entries,
            total,
            truncated,
        } => {
            ui.label(RichText::new(explorer::items_label(*total)).weak());
            ScrollArea::vertical()
                .id_salt("preview-dir")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for child in entries {
                        let kind = ui_state.kinds.of(&child.name, child.kind);
                        ui.horizontal(|ui| {
                            ui.label(
                                icon(theme::file_glyph(kind.icon))
                                    .size(theme::ICON_SIZE)
                                    .color(theme::file_color(kind.icon, weak)),
                            );
                            let text = RichText::new(&child.name);
                            ui.add(
                                egui::Label::new(if child.is_hidden { text.weak() } else { text }).truncate(),
                            );
                        });
                    }
                    if *truncated {
                        let more = total.saturating_sub(entries.len());
                        ui.label(RichText::new(format!("… and {more} more")).weak());
                    }
                });
        }
        PreviewContent::Text { lines, .. } if lines.is_empty() => {
            ui.add_space(12.0);
            ui.label(RichText::new("Empty file").weak());
        }
        PreviewContent::Text { lines, truncated } => {
            let gutter = lines.len().to_string().len();
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let visuals = ui.visuals().clone();
            ScrollArea::both()
                .id_salt("preview-text")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.spacing_mut().interact_size.y = 0.0;
                    for (idx, line) in lines.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{:>gutter$}", idx + 1))
                                    .monospace()
                                    .color(weak),
                            );
                            ui.add_space(6.0);
                            ui.label(doc_viewer::layout_line(line, &font, &visuals));
                        });
                    }
                    if *truncated {
                        ui.add_space(6.0);
                        ui.label(RichText::new("Preview truncated").weak().italics());
                    }
                });
        }
        PreviewContent::Image { .. } | PreviewContent::Metadata(_) => {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    icon(theme::file_glyph(file_icon))
                        .size(LARGE_ICON)
                        .color(theme::file_color(file_icon, weak)),
                );
            });
            ui.add_space(12.0);
            Grid::new("preview-meta")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for (label, value) in explorer::meta_rows(content, ui_state.utc_offset) {
                        ui.label(RichText::new(label).weak());
                        let value = if label == "Permissions" {
                            RichText::new(value).monospace()
                        } else {
                            RichText::new(value)
                        };
                        ui.add(egui::Label::new(value).wrap());
                        ui.end_row();
                    }
                });
        }
        PreviewContent::Document { .. } | PreviewContent::PdfPage { .. } => {}
        PreviewContent::Error(message) => {
            ui.add_space(12.0);
            ui.label(RichText::new(message).color(theme::message_color(MessageLevel::Error)));
        }
    }
}

fn empty(ui: &mut Ui, text: &str) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.label(RichText::new(text).weak());
    });
}
