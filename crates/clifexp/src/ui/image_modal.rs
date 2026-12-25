use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clifexp_core::event::AppEvent;
use clifexp_core::image::DecodedImage;
use clifexp_core::state::{Action, ImageHost, ImageModalState, Overlay};
use egui::{
    Align2, Button, Color32, ColorImage, CornerRadius, FontId, Id, Order, Rect, RichText, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_BROKEN_IMAGE, ICON_CHEVRON_LEFT, ICON_CHEVRON_RIGHT, ICON_FIT_SCREEN, ICON_FULLSCREEN,
    ICON_FULLSCREEN_EXIT, ICON_IMAGE, ICON_OPEN_IN_NEW, ICON_ROTATE_RIGHT, ICON_ZOOM_IN, ICON_ZOOM_OUT,
};

use super::DrawCtx;
use crate::theme::{ACCENT, viewer};

const BACKDROP: Color32 = viewer::BACKDROP;
const CHROME: Color32 = viewer::CHROME;
const DOCK_FILL: Color32 = viewer::DOCK;
const CANVAS_MARGIN: f32 = 24.0;
const THUMB: Vec2 = vec2(96.0, 72.0);
const THUMB_GAP: f32 = 10.0;
const DOCK_HEIGHT: f32 = 128.0;
const HINTS_HEIGHT: f32 = 30.0;
const ARROW: Vec2 = vec2(44.0, 44.0);
const PILL_HEIGHT: f32 = 40.0;
const MODAL_HINTS: &str = "h / Left previous  ·  l / Right next  ·  + zoom in  ·  0 fit  ·  r rotate  ·  f fullscreen  ·  w new window  ·  Esc close preview";
pub const WINDOW_HINTS: &str = "h / Left previous  ·  l / Right next  ·  + zoom in  ·  0 fit  ·  r rotate  ·  f fullscreen  ·  Esc close window";

#[derive(Default)]
pub struct ImageTextures {
    current: Option<(usize, TextureHandle)>,
    thumbs: HashMap<PathBuf, (usize, TextureHandle)>,
}

impl std::fmt::Debug for ImageTextures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageTextures")
            .field("current", &self.current.as_ref().map(|(key, _)| key))
            .field("thumbs", &self.thumbs.len())
            .finish()
    }
}

impl ImageTextures {
    pub fn clear(&mut self) {
        self.current = None;
        self.thumbs.clear();
    }
}

#[must_use]
pub fn view_box(canvas: Rect, pixels_per_point: f32) -> (u32, u32) {
    (
        to_px(canvas.width(), pixels_per_point),
        to_px(canvas.height(), pixels_per_point),
    )
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_px(points: f32, pixels_per_point: f32) -> u32 {
    (points * pixels_per_point).round().clamp(1.0, 65_535.0) as u32
}

#[must_use]
pub fn canvas_rect(area: Rect, fullscreen: bool) -> Rect {
    let dock = if fullscreen { 0.0 } else { DOCK_HEIGHT };
    Rect::from_min_max(area.min, pos2(area.max.x, (area.max.y - dock).max(area.min.y))).shrink(CANVAS_MARGIN)
}

#[allow(clippy::cast_precision_loss)]
#[must_use]
pub fn display_size(modal: &ImageModalState, view_box: (u32, u32), pixels_per_point: f32) -> Option<Vec2> {
    let (w, h) = modal.decoded_size?;
    let percent = f32::from(modal.display_percent(view_box)?) / 100.0;
    let ppp = pixels_per_point.max(0.1);
    Some(vec2(w as f32 * percent / ppp, h as f32 * percent / ppp))
}

pub fn show(ui: &Ui, ctx: &mut DrawCtx<'_>, central: Rect) {
    let state = ctx.state;
    let Overlay::Image(modal) = &state.overlay else {
        ctx.ui_state.textures.clear();
        return;
    };
    let area = if modal.fullscreen {
        ui.ctx().content_rect()
    } else {
        central
    };
    let _ = egui::Area::new(Id::unique("image-modal"))
        .order(Order::Foreground)
        .fixed_pos(area.min)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            let _ = ui.allocate_rect(area, Sense::click());
            let viewer = Viewer {
                state: modal,
                host: ImageHost::Modal,
                target: state.image_target,
                pop_out: state.windows_supported,
                hints: MODAL_HINTS,
            };
            viewer.show(ui, area, &mut ctx.ui_state.textures, ctx.intents);
        });
}

pub struct Viewer<'a> {
    pub state: &'a ImageModalState,
    pub host: ImageHost,
    pub target: (u32, u32),
    pub pop_out: bool,
    pub hints: &'a str,
}

impl Viewer<'_> {
    pub fn show(&self, ui: &mut Ui, area: Rect, textures: &mut ImageTextures, intents: &mut Vec<AppEvent>) {
        let canvas = canvas_rect(area, self.state.fullscreen);
        let ppp = ui.ctx().pixels_per_point();
        let wanted = view_box(canvas, ppp);
        if wanted != self.target {
            intents.push(viewport_event(self.host, wanted));
        }
        ui.painter().rect_filled(area, 0.0, BACKDROP);
        self.body(ui, canvas, ppp, textures);
        if self.state.gallery.len() > 1 {
            arrows(ui, canvas, self.host, intents);
        }
        if self.state.decoded.is_some() {
            self.toolbar(ui, canvas, intents);
        }
        if self.state.fullscreen {
            textures.thumbs.clear();
        } else {
            self.dock(ui, area, textures, intents);
        }
    }

    fn body(&self, ui: &mut Ui, canvas: Rect, ppp: f32, textures: &mut ImageTextures) {
        let image_state = self.state;
        if let Some(err) = &image_state.error {
            textures.current = None;
            centered_message(ui, canvas, ICON_BROKEN_IMAGE, err, viewer::ERROR);
            return;
        }
        let Some(image) = &image_state.decoded else {
            let _ = ui.put(
                Rect::from_center_size(canvas.center(), Vec2::splat(32.0)),
                egui::Spinner::new().size(32.0).color(viewer::TEXT),
            );
            return;
        };
        let texture = texture_for(ui, &mut textures.current, image, "image-viewer");
        let Some(size) = display_size(image_state, self.target, ppp) else {
            return;
        };
        let rect = Rect::from_center_size(canvas.center(), size);
        let mut clipped = ui.new_child(UiBuilder::new().max_rect(canvas));
        clipped.set_clip_rect(canvas.intersect(ui.clip_rect()));
        egui::Image::from_texture((texture.id(), size))
            .rotate(f32::from(image_state.quarter_turns) * FRAC_PI_2, Vec2::splat(0.5))
            .paint_at(&clipped, rect);
    }
}

fn texture_for<'a>(
    ui: &Ui,
    slot: &'a mut Option<(usize, TextureHandle)>,
    image: &Arc<DecodedImage>,
    name: &str,
) -> &'a TextureHandle {
    let key = Arc::as_ptr(image) as usize;
    if slot.as_ref().is_none_or(|(k, _)| *k != key) {
        *slot = Some((key, upload(ui, image, name)));
    }
    &slot.as_ref().expect("texture just stored").1
}

fn upload(ui: &Ui, image: &DecodedImage, name: &str) -> TextureHandle {
    let size = [image.width as usize, image.height as usize];
    let color = ColorImage::from_rgba_unmultiplied(size, &image.rgba);
    ui.ctx().load_texture(name, color, TextureOptions::LINEAR)
}

fn centered_message(ui: &Ui, canvas: Rect, glyph: MaterialIcon, text: &str, color: Color32) {
    let painter = ui.painter_at(canvas);
    let center = canvas.center();
    let _ = painter.text(
        center - vec2(0.0, 22.0),
        Align2::CENTER_CENTER,
        glyph.rich_text().text(),
        FontId::proportional(40.0),
        color,
    );
    let _ = painter.text(
        center + vec2(0.0, 18.0),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(16.0),
        color,
    );
}

fn chrome_button(ui: &mut Ui, rect: Rect, glyph: MaterialIcon, hint: &str) -> bool {
    ui.put(
        rect,
        Button::new(glyph.rich_text().size(24.0).color(viewer::TEXT))
            .fill(CHROME)
            .corner_radius(CornerRadius::same(6)),
    )
    .on_hover_text(hint)
    .clicked()
}

fn action_event(host: ImageHost, action: Action) -> AppEvent {
    match host {
        ImageHost::Modal => AppEvent::Action(action),
        ImageHost::Window(id) => AppEvent::ImageWindowAction { id, action },
    }
}

fn viewport_event(host: ImageHost, (width, height): (u32, u32)) -> AppEvent {
    match host {
        ImageHost::Modal => AppEvent::ImageViewport { width, height },
        ImageHost::Window(id) => AppEvent::ImageWindowViewport { id, width, height },
    }
}

fn select_event(host: ImageHost, index: usize) -> AppEvent {
    match host {
        ImageHost::Modal => AppEvent::SelectImage(index),
        ImageHost::Window(id) => AppEvent::ImageWindowSelect { id, index },
    }
}

fn arrows(ui: &mut Ui, canvas: Rect, host: ImageHost, intents: &mut Vec<AppEvent>) {
    let y = canvas.center().y;
    let left = Rect::from_center_size(pos2(canvas.left() + ARROW.x / 2.0 + 8.0, y), ARROW);
    let right = Rect::from_center_size(pos2(canvas.right() - ARROW.x / 2.0 - 8.0, y), ARROW);
    if chrome_button(ui, left, ICON_CHEVRON_LEFT, "Previous image (h, ←)") {
        intents.push(action_event(host, Action::ImagePrev));
    }
    if chrome_button(ui, right, ICON_CHEVRON_RIGHT, "Next image (l, →)") {
        intents.push(action_event(host, Action::ImageNext));
    }
}

impl Viewer<'_> {
    fn toolbar(&self, ui: &mut Ui, canvas: Rect, intents: &mut Vec<AppEvent>) {
        let image_state = self.state;
        let percent = image_state
            .display_percent(self.target)
            .map_or_else(|| "—".to_owned(), |p| format!("{p}%"));
        let mut items: Vec<(MaterialIcon, &str, Action)> = vec![
            (ICON_ZOOM_OUT, "Zoom out (-)", Action::ImageZoomOut),
            (ICON_ZOOM_IN, "Zoom in (+)", Action::ImageZoomIn),
            (ICON_FIT_SCREEN, "Fit (0)", Action::ImageZoomFit),
            (ICON_ROTATE_RIGHT, "Rotate (r)", Action::ImageRotate),
            (
                if image_state.fullscreen {
                    ICON_FULLSCREEN_EXIT
                } else {
                    ICON_FULLSCREEN
                },
                "Full screen (f)",
                Action::ImageFullscreen,
            ),
        ];
        if self.pop_out {
            items.push((ICON_OPEN_IN_NEW, "Open in new window (w)", Action::ImagePopOut));
        }
        let button = PILL_HEIGHT;
        let label_width = 64.0;
        #[allow(clippy::cast_precision_loss)]
        let width = button * items.len() as f32 + label_width + 24.0;
        let pill = Rect::from_center_size(
            pos2(canvas.center().x, canvas.bottom() - PILL_HEIGHT / 2.0 - 8.0),
            vec2(width, PILL_HEIGHT),
        );
        ui.painter().rect_filled(pill, CornerRadius::same(8), CHROME);
        let mut x = pill.left() + 8.0;
        for (index, (glyph, hint, action)) in items.into_iter().enumerate() {
            if index == 1 {
                let label = Rect::from_min_size(pos2(x, pill.top()), vec2(label_width, PILL_HEIGHT));
                let _ = ui.painter().text(
                    label.center(),
                    Align2::CENTER_CENTER,
                    &percent,
                    FontId::proportional(15.0),
                    viewer::TEXT,
                );
                x += label_width;
            }
            if index == 2 {
                let sep_x = x + 4.0;
                ui.painter().line_segment(
                    [pos2(sep_x, pill.top() + 10.0), pos2(sep_x, pill.bottom() - 10.0)],
                    Stroke::new(1.0, viewer::DIVIDER),
                );
                x += 8.0;
            }
            let rect = Rect::from_min_size(pos2(x, pill.top()), vec2(button, PILL_HEIGHT)).shrink(3.0);
            let clicked = ui
                .put(
                    rect,
                    Button::new(glyph.rich_text().size(22.0).color(viewer::TEXT)).frame(false),
                )
                .on_hover_text(hint)
                .clicked();
            if clicked {
                intents.push(action_event(self.host, action));
            }
            x += button;
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn dock(&self, ui: &mut Ui, area: Rect, textures: &mut ImageTextures, intents: &mut Vec<AppEvent>) {
        let image_state = self.state;
        let dock = Rect::from_min_max(pos2(area.left(), area.bottom() - DOCK_HEIGHT), area.max);
        ui.painter().rect_filled(dock, 0.0, DOCK_FILL);
        let range = image_state.filmstrip_range();
        let count = range.len() as f32;
        let strip_width = count * THUMB.x + (count - 1.0).max(0.0) * THUMB_GAP;
        let strip_top = dock.top() + (DOCK_HEIGHT - HINTS_HEIGHT - THUMB.y) / 2.0;
        let mut x = dock.center().x - strip_width / 2.0;
        textures
            .thumbs
            .retain(|path, _| image_state.thumbnails.contains_key(path));
        for index in range {
            let path = &image_state.gallery[index];
            let rect = Rect::from_min_size(pos2(x, strip_top), THUMB);
            thumbnail(ui, rect, path, image_state.thumbnails.get(path), textures);
            if index == image_state.index {
                ui.painter().rect_stroke(
                    rect.expand(2.0),
                    CornerRadius::same(4),
                    Stroke::new(3.0, ACCENT),
                    egui::StrokeKind::Outside,
                );
            }
            let response = ui.interact(rect, ui.scope_id().with(("filmstrip", index)), Sense::click());
            if response.clicked() {
                intents.push(select_event(self.host, index));
            }
            let _ = response.on_hover_text(file_name(path));
            x += THUMB.x + THUMB_GAP;
        }
        let hints = Rect::from_min_max(
            pos2(dock.left() + 16.0, dock.bottom() - HINTS_HEIGHT),
            pos2(dock.right() - 16.0, dock.bottom()),
        );
        let weak = viewer::WEAK;
        let _ = ui.painter().text(
            hints.left_center(),
            Align2::LEFT_CENTER,
            self.hints,
            FontId::proportional(13.0),
            weak,
        );
        let _ = ui.painter().text(
            hints.right_center(),
            Align2::RIGHT_CENTER,
            format!("{} of {}", image_state.index + 1, image_state.gallery.len()),
            FontId::proportional(13.0),
            weak,
        );
    }
}

fn thumbnail(
    ui: &Ui,
    rect: Rect,
    path: &Path,
    thumb: Option<&Option<Arc<DecodedImage>>>,
    textures: &mut ImageTextures,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(3), viewer::PLACEHOLDER);
    let Some(Some(image)) = thumb else {
        let glyph = if matches!(thumb, Some(None)) {
            ICON_BROKEN_IMAGE
        } else {
            ICON_IMAGE
        };
        let _ = painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph.rich_text().text(),
            FontId::proportional(28.0),
            viewer::FAINT,
        );
        return;
    };
    let key = Arc::as_ptr(image) as usize;
    let entry = textures.thumbs.entry(path.to_path_buf());
    let handle = match entry {
        std::collections::hash_map::Entry::Occupied(mut slot) => {
            if slot.get().0 != key {
                *slot.get_mut() = (key, upload(ui, image, "image-thumb"));
            }
            slot.into_mut()
        }
        std::collections::hash_map::Entry::Vacant(slot) => {
            slot.insert((key, upload(ui, image, "image-thumb")))
        }
    };
    #[allow(clippy::cast_precision_loss)]
    let scale = (rect.width() / image.width as f32).min(rect.height() / image.height as f32);
    #[allow(clippy::cast_precision_loss)]
    let size = vec2(image.width as f32 * scale, image.height as f32 * scale);
    egui::Image::from_texture((handle.1.id(), size))
        .paint_at(ui, Rect::from_center_size(rect.center(), size));
}

fn file_name(path: &Path) -> RichText {
    RichText::new(
        path.file_name()
            .map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_box_scales_points_to_pixels() {
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 450.0));
        assert_eq!(view_box(canvas, 2.0), (1600, 900));
        assert_eq!(view_box(Rect::NOTHING, 1.0), (1, 1));
    }

    #[test]
    fn canvas_leaves_room_for_the_dock_unless_fullscreen() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
        let normal = canvas_rect(area, false);
        assert_eq!(normal.bottom(), 800.0 - DOCK_HEIGHT - CANVAS_MARGIN);
        let full = canvas_rect(area, true);
        assert_eq!(full.bottom(), 800.0 - CANVAS_MARGIN);
    }

    #[test]
    fn display_size_follows_zoom_and_pixel_density() {
        let mut modal = ImageModalState::new(vec![PathBuf::from("a.png")], 0);
        assert_eq!(display_size(&modal, (1600, 900), 1.0), None);
        modal.decoded_size = Some((6000, 4000));
        assert_eq!(display_size(&modal, (1600, 900), 1.0), Some(vec2(1380.0, 920.0)));
        modal.zoom = Some(50);
        assert_eq!(display_size(&modal, (1600, 900), 2.0), Some(vec2(1500.0, 1000.0)));
    }
}
