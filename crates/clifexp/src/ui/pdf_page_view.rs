use std::collections::HashMap;
use std::sync::Arc;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{
    Action, DocHost, DocWindow, PDF_CANVAS_PAD, PDF_ZOOM_STEPS, PdfContentsMode, PdfViewState, PdfZoom,
    ViewMode,
};
use clifexp_render::pdf::{PageRenderResult, PageRotation, RenderedPage};
use egui::{
    Align, Align2, Button, Color32, ColorImage, Context, CornerRadius, FontId, Frame, Key, Label, Layout,
    Margin, Popup, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextureHandle,
    TextureOptions, Ui, Visuals, pos2, vec2,
};
use egui_material_icons::icons::{ICON_ADD, ICON_ARROW_DROP_DOWN, ICON_REMOVE, ICON_ROTATE_RIGHT};

use super::header::{flat_icon, icon};
use crate::theme::{self, ACCENT};

pub const PDF_FOOTER_HINTS: &str =
    "j / k scroll · [ / ] page · +/- zoom · 0 fit · R rotate · t contents · v view · q close";

const THUMB_MAX_W: f32 = 148.0;
const THUMB_MAX_H: f32 = 132.0;
const THUMB_ROW_HEIGHT: f32 = 166.0;
const ZOOM_MENU_WIDTH: f32 = 136.0;

#[derive(Default)]
pub struct PreviewPdfTexture {
    entry: Option<(usize, TextureHandle)>,
}

impl std::fmt::Debug for PreviewPdfTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewPdfTexture")
            .field("key", &self.entry.as_ref().map(|(key, _)| key))
            .finish()
    }
}

impl PreviewPdfTexture {
    pub fn get_or_upload(&mut self, ctx: &Context, page: &Arc<RenderedPage>) -> &TextureHandle {
        let key = Arc::as_ptr(page) as usize;
        if self.entry.as_ref().is_none_or(|(k, _)| *k != key) {
            let tex = upload_rendered(ctx, "preview-pdf-p0".to_owned(), page);
            self.entry = Some((key, tex));
        }
        &self.entry.as_ref().expect("texture just inserted").1
    }
}

#[derive(Default)]
pub struct PdfWindowTextures {
    pages: HashMap<usize, (usize, TextureHandle)>,
    thumbs: HashMap<usize, (usize, TextureHandle)>,
}

impl std::fmt::Debug for PdfWindowTextures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfWindowTextures")
            .field("pages", &self.pages.len())
            .field("thumbs", &self.thumbs.len())
            .finish()
    }
}

impl PdfWindowTextures {
    pub fn prune(&mut self, pdf: &PdfViewState) {
        self.pages.retain(|page, _| pdf.rendered_pages.contains_key(page));
        self.thumbs.retain(|page, _| pdf.thumbnails.contains_key(page));
    }

    pub fn page_texture(
        &mut self,
        ctx: &Context,
        window_raw: u64,
        page: usize,
        result: &Arc<PageRenderResult>,
    ) -> Option<&TextureHandle> {
        let PageRenderResult::Rendered(rendered) = result.as_ref() else {
            return None;
        };
        let key = Arc::as_ptr(result) as usize;
        let needs_upload = self.pages.get(&page).is_none_or(|(k, _)| *k != key);
        if needs_upload {
            let handle = upload_rendered(ctx, format!("pdf-w{window_raw}-p{page}"), rendered);
            let _ = self.pages.insert(page, (key, handle));
        }
        self.pages.get(&page).map(|(_, handle)| handle)
    }

    pub fn thumb_texture(
        &mut self,
        ctx: &Context,
        window_raw: u64,
        page: usize,
        result: &Arc<PageRenderResult>,
    ) -> Option<&TextureHandle> {
        let PageRenderResult::Rendered(rendered) = result.as_ref() else {
            return None;
        };
        let key = Arc::as_ptr(result) as usize;
        let needs_upload = self.thumbs.get(&page).is_none_or(|(k, _)| *k != key);
        if needs_upload {
            let handle = upload_rendered(ctx, format!("pdf-w{window_raw}-t{page}"), rendered);
            let _ = self.thumbs.insert(page, (key, handle));
        }
        self.thumbs.get(&page).map(|(_, handle)| handle)
    }
}

pub fn upload_rendered(ctx: &Context, name: String, rendered: &RenderedPage) -> TextureHandle {
    let size = [
        usize::try_from(rendered.width).unwrap_or(1),
        usize::try_from(rendered.height).unwrap_or(1),
    ];
    let image = ColorImage::from_rgba_unmultiplied(size, &rendered.rgba);
    ctx.load_texture(name, image, TextureOptions::LINEAR)
}

#[derive(Debug, Default)]
pub struct PdfWindowUi {
    pub textures: PdfWindowTextures,
    pub viewport: Option<(u32, u32, u32)>,
    pub applied_scroll_rev: u64,
    pub reported_thumbs: Option<(usize, usize)>,
    pub page_input: String,
    pub page_input_focused: bool,
}

#[must_use]
pub const fn canvas_background(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(0x16, 0x16, 0x19)
    } else {
        Color32::from_rgb(0xe8, 0xe8, 0xeb)
    }
}

#[must_use]
pub const fn placeholder_fill(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(0x34, 0x34, 0x3a)
    } else {
        Color32::from_rgb(0xd8, 0xd8, 0xdc)
    }
}

pub fn header_zoom_controls(
    ui: &mut Ui,
    window: &DocWindow,
    pdf: &PdfViewState,
    intents: &mut Vec<AppEvent>,
) {
    let id = window.id;
    let enabled = !pdf.page_sizes.is_empty();
    if flat_icon(ui, ICON_REMOVE, enabled, "Zoom out (-)").clicked() {
        intents.push(AppEvent::DocWindowAction {
            id,
            action: Action::DocZoomOut,
        });
    }
    let zoom_label = pdf.zoom.short_label();
    let zoom_btn = ui
        .add_enabled(
            enabled,
            Button::new(RichText::new(zoom_label).small().strong())
                .shortcut_text(icon(ICON_ARROW_DROP_DOWN).size(16.0))
                .min_size(vec2(84.0, 26.0)),
        )
        .on_hover_text(format!(
            "{} (0 cycles Fit Width / Fit Page)",
            pdf.display_zoom_label()
        ));
    let _ = Popup::menu(&zoom_btn).show(|ui| {
        ui.set_width(ZOOM_MENU_WIDTH);
        let pick = |ui: &mut Ui, label: &str, active: bool| {
            ui.add(Button::selectable(active, label).min_size(vec2(ZOOM_MENU_WIDTH, 24.0)))
        };
        if pick(ui, "Fit Width", pdf.zoom == PdfZoom::FitWidth).clicked() {
            intents.push(AppEvent::DocWindowPdfZoom {
                id,
                zoom: PdfZoom::FitWidth,
            });
            ui.close();
        }
        if pick(ui, "Fit Page", pdf.zoom == PdfZoom::FitPage).clicked() {
            intents.push(AppEvent::DocWindowPdfZoom {
                id,
                zoom: PdfZoom::FitPage,
            });
            ui.close();
        }
        ui.separator();
        for &pct in PDF_ZOOM_STEPS {
            if pick(ui, &format!("{pct}%"), pdf.zoom == PdfZoom::Percent(pct)).clicked() {
                intents.push(AppEvent::DocWindowPdfZoom {
                    id,
                    zoom: PdfZoom::Percent(pct),
                });
                ui.close();
            }
        }
    });
    if flat_icon(ui, ICON_ADD, enabled, "Zoom in (+)").clicked() {
        intents.push(AppEvent::DocWindowAction {
            id,
            action: Action::DocZoomIn,
        });
    }
    let rotate_hint = match pdf.rotation {
        PageRotation::Deg0 => "Rotate 90° clockwise (R)".to_owned(),
        rot => format!("Rotate 90° clockwise (R) — currently {}°", rot.degrees()),
    };
    if flat_icon(ui, ICON_ROTATE_RIGHT, enabled, &rotate_hint).clicked() {
        intents.push(AppEvent::DocWindowAction {
            id,
            action: Action::DocRotate,
        });
    }
}

pub fn footer_controls(
    ui: &mut Ui,
    window: &DocWindow,
    pdf: &PdfViewState,
    pdf_ui: &mut PdfWindowUi,
    intents: &mut Vec<AppEvent>,
) {
    let id = window.id;
    let total = pdf.page_count();
    let zoom_text = if pdf.rotation == PageRotation::Deg0 {
        pdf.display_zoom_label()
    } else {
        format!("{} · {}°", pdf.display_zoom_label(), pdf.rotation.degrees())
    };
    let _ = ui.label(RichText::new(zoom_text).weak().small());
    if total > 0 {
        let _ = ui.label(RichText::new("·").weak().small());
        let _ = ui.label(RichText::new(format!("/ {total}")).weak().small());
        if !pdf_ui.page_input_focused {
            pdf_ui.page_input = (pdf.current_page + 1).to_string();
        }
        let palette = theme::palette(ui.visuals());
        let stroke_color = if pdf_ui.page_input_focused {
            ACCENT
        } else {
            palette.border
        };
        let edit = ui.add(
            TextEdit::singleline(&mut pdf_ui.page_input)
                .frame(
                    Frame::new()
                        .fill(palette.view)
                        .stroke(Stroke::new(1.0, stroke_color))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(5, 2)),
                )
                .desired_width(26.0)
                .font(egui::TextStyle::Small),
        );
        pdf_ui.page_input_focused = edit.has_focus();
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if edit.lost_focus() && enter {
            if let Ok(parsed) = pdf_ui.page_input.trim().parse::<usize>()
                && parsed > 0
            {
                intents.push(AppEvent::DocWindowPdfGoPage {
                    id,
                    page: parsed.clamp(1, total),
                });
            }
            pdf_ui.page_input = (pdf.current_page + 1).to_string();
            pdf_ui.page_input_focused = false;
        } else if edit.lost_focus() && escape {
            pdf_ui.page_input = (pdf.current_page + 1).to_string();
            pdf_ui.page_input_focused = false;
        }
        let _ = ui.label(RichText::new("Page").weak().small());
    }
    if let Some(status) = window.view.search.status() {
        let _ = ui.label(RichText::new(format!("{status} ·")).weak().small());
    }
}

pub fn show_canvas(
    ui: &mut Ui,
    window: &DocWindow,
    pdf: &PdfViewState,
    pdf_ui: &mut PdfWindowUi,
    intents: &mut Vec<AppEvent>,
) {
    let id = window.id;
    let rect = ui.available_rect_before_wrap();
    let ppp = ui.ctx().pixels_per_point();
    let vp = quantize_viewport(rect.width(), rect.height(), ppp);
    if pdf_ui.viewport != Some(vp) {
        pdf_ui.viewport = Some(vp);
        intents.push(AppEvent::DocWindowPdfViewport {
            id,
            width_centipt: vp.0,
            height_centipt: vp.1,
            pixels_per_point_milli: vp.2,
        });
    }
    pdf_ui.textures.prune(pdf);
    if let Some(error) = &pdf.error {
        centered_message(ui, error, ui.visuals().error_fg_color);
        return;
    }
    if pdf.loading && pdf.page_sizes.is_empty() {
        centered_message(ui, "Rendering…", ui.visuals().weak_text_color());
        return;
    }
    if pdf.page_sizes.is_empty() {
        centered_message(ui, "the PDF has no pages", ui.visuals().weak_text_color());
        return;
    }
    let pointer_in = ui.ctx().pointer_hover_pos().is_some_and(|pos| rect.contains(pos));
    if pointer_in {
        let zoom_delta = ui.input(egui::InputState::zoom_delta);
        if zoom_delta > 1.02 {
            intents.push(AppEvent::DocWindowAction {
                id,
                action: Action::DocZoomIn,
            });
        } else if zoom_delta < 0.98 {
            intents.push(AppEvent::DocWindowAction {
                id,
                action: Action::DocZoomOut,
            });
        }
    }
    let (layouts, total_height, content_width) = pdf.layout();
    let mut area = ScrollArea::both()
        .id_salt(("pdf-canvas", id.raw()))
        .auto_shrink([false, false]);
    let synced_from_core = pdf_ui.applied_scroll_rev != pdf.scroll_revision;
    if synced_from_core {
        area = area.vertical_scroll_offset(pdf.scroll_y());
        pdf_ui.applied_scroll_rev = pdf.scroll_revision;
    }
    let palette = theme::palette(ui.visuals());
    let visuals = ui.visuals().clone();
    let ctx = ui.ctx().clone();
    let output = area.show_viewport(ui, |ui, viewport| {
        let alloc_w = content_width.max(viewport.width());
        let alloc_h = total_height.max(viewport.height());
        let (canvas_rect, _) = ui.allocate_exact_size(vec2(alloc_w, alloc_h), Sense::hover());
        let origin = canvas_rect.min;
        let vis_top = viewport.min.y;
        let vis_bottom = viewport.max.y;
        let first = layouts
            .partition_point(|layout| layout.top + layout.height < vis_top)
            .min(layouts.len());
        for layout in &layouts[first..] {
            if layout.top > vis_bottom {
                break;
            }
            let x = origin.x + ((canvas_rect.width() - layout.width) * 0.5).max(PDF_CANVAS_PAD);
            let page_rect =
                Rect::from_min_size(pos2(x, origin.y + layout.top), vec2(layout.width, layout.height));
            let shadow_rect = page_rect.translate(vec2(0.0, 2.0));
            let shadow = if visuals.dark_mode {
                Color32::from_black_alpha(70)
            } else {
                Color32::from_black_alpha(22)
            };
            ui.painter()
                .rect_filled(shadow_rect, CornerRadius::same(2), shadow);
            match pdf.rendered_pages.get(&layout.page) {
                Some(cached) => match cached.result.as_ref() {
                    PageRenderResult::Rendered(_) => {
                        ui.painter()
                            .rect_filled(page_rect, CornerRadius::ZERO, Color32::WHITE);
                        if let Some(tex) =
                            pdf_ui
                                .textures
                                .page_texture(&ctx, id.raw(), layout.page, &cached.result)
                        {
                            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                            ui.painter().image(tex.id(), page_rect, uv, Color32::WHITE);
                        }
                        ui.painter().rect_stroke(
                            page_rect,
                            CornerRadius::ZERO,
                            Stroke::new(1.0, palette.border),
                            StrokeKind::Outside,
                        );
                    }
                    PageRenderResult::Placeholder(placeholder) => {
                        ui.painter().rect_filled(
                            page_rect,
                            CornerRadius::same(2),
                            placeholder_fill(&visuals),
                        );
                        ui.painter().rect_stroke(
                            page_rect,
                            CornerRadius::same(2),
                            Stroke::new(1.0, palette.border),
                            StrokeKind::Inside,
                        );
                        let center = page_rect.center();
                        let _ = ui.painter().text(
                            pos2(center.x, center.y - 22.0),
                            Align2::CENTER_CENTER,
                            &placeholder.message,
                            FontId::proportional(14.0),
                            visuals.text_color(),
                        );
                        let _ = ui.painter().text(
                            pos2(center.x, center.y),
                            Align2::CENTER_CENTER,
                            placeholder.hint,
                            FontId::proportional(12.0),
                            visuals.weak_text_color(),
                        );
                        let btn_rect =
                            Rect::from_center_size(pos2(center.x, center.y + 30.0), vec2(170.0, 28.0));
                        if ui
                            .put(btn_rect, Button::new("Switch to Text view (v)").small())
                            .clicked()
                        {
                            intents.push(AppEvent::SetDocView {
                                host: Some(DocHost::Window(id)),
                                mode: ViewMode::Text,
                            });
                        }
                    }
                },
                None => {
                    ui.painter()
                        .rect_filled(page_rect, CornerRadius::ZERO, Color32::WHITE);
                    ui.painter().rect_stroke(
                        page_rect,
                        CornerRadius::ZERO,
                        Stroke::new(1.0, palette.border),
                        StrokeKind::Outside,
                    );
                    let _ = ui.painter().text(
                        page_rect.center(),
                        Align2::CENTER_CENTER,
                        format!("Loading page {}…", layout.page + 1),
                        FontId::proportional(13.0),
                        Color32::from_gray(120),
                    );
                }
            }
        }
    });
    if !synced_from_core {
        let actual_y = output.state.clamped_offset().y.max(0.0);
        if (actual_y - pdf.scroll_y()).abs() >= 1.0 {
            intents.push(AppEvent::DocWindowPdfScroll {
                id,
                scroll_y_centipt: points_to_centipt(actual_y),
            });
        }
    }
}

pub fn show_contents_panel(
    ui: &mut Ui,
    window: &DocWindow,
    pdf: &PdfViewState,
    pdf_ui: &mut PdfWindowUi,
    intents: &mut Vec<AppEvent>,
) {
    let id = window.id;
    let has_outline = !pdf.outline.is_empty();
    let mode = pdf.effective_contents_mode();
    ui.horizontal(|ui| {
        let _ = ui.label(RichText::new("CONTENTS").weak().small());
        if has_outline {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if ui
                    .add(Button::selectable(mode == PdfContentsMode::Thumbnails, "Pages").small())
                    .clicked()
                    && mode != PdfContentsMode::Thumbnails
                {
                    intents.push(AppEvent::DocWindowPdfContentsMode {
                        id,
                        mode: PdfContentsMode::Thumbnails,
                    });
                }
                if ui
                    .add(Button::selectable(mode == PdfContentsMode::Outline, "Outline").small())
                    .clicked()
                    && mode != PdfContentsMode::Outline
                {
                    intents.push(AppEvent::DocWindowPdfContentsMode {
                        id,
                        mode: PdfContentsMode::Outline,
                    });
                }
            });
        }
    });
    ui.add_space(6.0);
    if mode == PdfContentsMode::Outline && has_outline {
        show_outline_list(ui, id, pdf, intents);
    } else {
        show_thumbnails_list(ui, id, pdf, pdf_ui, intents);
    }
}

fn show_outline_list(
    ui: &mut Ui,
    id: clifexp_core::state::DocWindowId,
    pdf: &PdfViewState,
    intents: &mut Vec<AppEvent>,
) {
    let current = pdf.active_outline_index();
    ScrollArea::vertical()
        .id_salt(("pdf-outline", id.raw()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            for (index, item) in pdf.outline.iter().enumerate() {
                let selected = current == Some(index);
                ui.horizontal(|ui| {
                    ui.add_space(f32::from(item.level.saturating_sub(1)) * 12.0);
                    let page_text = (item.page + 1).to_string();
                    let label = if selected {
                        RichText::new(&item.title).strong()
                    } else {
                        RichText::new(&item.title)
                    };
                    let btn = ui.add(
                        Button::new(label)
                            .shortcut_text(RichText::new(page_text).weak().small())
                            .truncate()
                            .frame_when_inactive(false)
                            .selected(selected)
                            .min_size(vec2(ui.available_width(), 24.0)),
                    );
                    let activated =
                        btn.clicked() || (btn.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                    if activated {
                        intents.push(AppEvent::DocWindowPdfGoPage {
                            id,
                            page: item.page + 1,
                        });
                    }
                });
            }
        });
}

fn show_thumbnails_list(
    ui: &mut Ui,
    id: clifexp_core::state::DocWindowId,
    pdf: &PdfViewState,
    pdf_ui: &mut PdfWindowUi,
    intents: &mut Vec<AppEvent>,
) {
    let total = pdf.page_count();
    if total == 0 {
        let _ = ui.label(RichText::new("No pages").weak().small());
        return;
    }
    let palette = theme::palette(ui.visuals());
    let ctx = ui.ctx().clone();
    ScrollArea::vertical()
        .id_salt(("pdf-thumbs", id.raw()))
        .auto_shrink([false, false])
        .show_rows(ui, THUMB_ROW_HEIGHT, total, |ui, range| {
            let visible = (range.start.saturating_sub(2), (range.end + 2).min(total));
            if pdf_ui.reported_thumbs != Some(visible) {
                pdf_ui.reported_thumbs = Some(visible);
                intents.push(AppEvent::DocWindowPdfThumbsVisible {
                    id,
                    start: visible.0,
                    end: visible.1,
                });
            }
            for page_idx in range {
                let active = page_idx == pdf.current_page;
                let size = pdf
                    .page_sizes
                    .get(page_idx)
                    .copied()
                    .map(|s| s.rotated(pdf.rotation));
                let (box_w, box_h) = match size {
                    Some(s) => {
                        let scale =
                            (THUMB_MAX_W / s.width_pt().max(1.0)).min(THUMB_MAX_H / s.height_pt().max(1.0));
                        (
                            (s.width_pt() * scale).max(32.0),
                            (s.height_pt() * scale).max(32.0),
                        )
                    }
                    None => (96.0, 124.0),
                };
                let (row_rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), THUMB_ROW_HEIGHT), Sense::click());
                let thumb_rect = Rect::from_center_size(
                    pos2(row_rect.center().x, row_rect.top() + THUMB_MAX_H * 0.5 + 6.0),
                    vec2(box_w, box_h),
                );
                ui.painter()
                    .rect_filled(thumb_rect, CornerRadius::same(2), Color32::WHITE);
                if let Some(result) = pdf.thumbnails.get(&page_idx)
                    && let Some(tex) = pdf_ui.textures.thumb_texture(&ctx, id.raw(), page_idx, result)
                {
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(tex.id(), thumb_rect, uv, Color32::WHITE);
                }
                let border = if active {
                    Stroke::new(2.0, ACCENT)
                } else if response.hovered() {
                    Stroke::new(1.5, ACCENT.gamma_multiply(0.6))
                } else {
                    Stroke::new(1.0, palette.border)
                };
                ui.painter()
                    .rect_stroke(thumb_rect, CornerRadius::same(2), border, StrokeKind::Outside);
                let num_color = if active {
                    ACCENT
                } else {
                    ui.visuals().weak_text_color()
                };
                let _ = ui.painter().text(
                    pos2(row_rect.center().x, row_rect.bottom() - 12.0),
                    Align2::CENTER_CENTER,
                    (page_idx + 1).to_string(),
                    FontId::proportional(11.5),
                    num_color,
                );
                let activated =
                    response.clicked() || (response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                if activated {
                    intents.push(AppEvent::DocWindowPdfGoPage {
                        id,
                        page: page_idx + 1,
                    });
                }
            }
        });
}

fn centered_message(ui: &mut Ui, text: &str, color: Color32) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space((ui.available_height() * 0.4).max(24.0));
        let _ = ui.add(Label::new(RichText::new(text).color(color)).wrap());
    });
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn points_to_centipt(points: f32) -> u32 {
    if points.is_finite() && points > 0.0 {
        (points * 100.0).round().clamp(0.0, 2_000_000_000.0) as u32
    } else {
        0
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn quantize_viewport(width: f32, height: f32, ppp: f32) -> (u32, u32, u32) {
    let w = (width.max(64.0).round() * 100.0).clamp(6_400.0, 2_000_000_000.0) as u32;
    let h = (height.max(64.0).round() * 100.0).clamp(6_400.0, 2_000_000_000.0) as u32;
    let p = (ppp * 1000.0).round().clamp(500.0, 8_000.0) as u32;
    (w, h, p)
}
