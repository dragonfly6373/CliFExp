use std::path::{Path, PathBuf};
use std::sync::Arc;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, AppState};
use clifexp_platform::config::SortBy;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::text::CCursor;
use egui::{
    Align, Button, Color32, CornerRadius, CursorIcon, Galley, Id, Layout, Popup, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, ViewportCommand, WidgetText, pos2, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ARROW_BACK, ICON_ARROW_DROP_DOWN, ICON_ARROW_FORWARD, ICON_CLOSE, ICON_CROP_SQUARE,
    ICON_FILTER_NONE, ICON_GRID_VIEW, ICON_HOME, ICON_LEFT_PANEL_OPEN, ICON_MINIMIZE, ICON_MORE_VERT,
    ICON_SEARCH, ICON_VIEW_LIST,
};

use super::{DesktopRequest, DrawCtx, ViewMode};
use crate::shell::{self, FolderAction, PillSegment};
use crate::theme::{self, ICON_SIZE, PILL_HEIGHT, RADIUS_BUTTON, RADIUS_ROW};

const MENU_BUTTON_WIDTH: f32 = 30.0;
const SEGMENT_PAD: f32 = 6.0;
const SEGMENT_HEIGHT: f32 = 26.0;
const FADE_WIDTH: f32 = 28.0;
const RESIZE_MARGIN: f32 = 5.0;

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>, sidebar_visible: bool, decorations: bool) -> Rect {
    if decorations {
        drag_area(ui, Id::unique("header-drag"));
    }
    let mut pill = Rect::NOTHING;
    ui.horizontal_centered(|ui| {
        if !sidebar_visible && flat_icon(ui, ICON_LEFT_PANEL_OPEN, true, "Show sidebar (F9)").clicked() {
            let width = ui.ctx().content_rect().width();
            ctx.ui_state.sidebar.toggle(width);
        }
        let history = &ctx.state.explorer.history;
        if flat_icon(ui, ICON_ARROW_BACK, history.can_go_back(), "Back (Alt+Left)").clicked() {
            ctx.intents.push(AppEvent::Action(Action::HistoryBack));
        }
        if flat_icon(
            ui,
            ICON_ARROW_FORWARD,
            history.can_go_forward(),
            "Forward (Alt+Right)",
        )
        .clicked()
        {
            ctx.intents.push(AppEvent::Action(Action::HistoryForward));
        }
        ui.add_space(4.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if decorations {
                window_controls(ui);
                ui.add_space(6.0);
            }
            view_split(ui, ctx);
            if flat_icon(ui, ICON_SEARCH, true, "Search current folder (/)").clicked() {
                ctx.intents.push(AppEvent::Action(Action::FocusCliFilter));
            }
            ui.add_space(4.0);
            let rest = ui.available_rect_before_wrap();
            pill = Rect::from_center_size(rest.center(), vec2(rest.width(), PILL_HEIGHT));
            let _ = ui.scope_builder(UiBuilder::new().max_rect(pill), |ui| location(ui, ctx, pill));
        });
    });
    pill
}

fn location(ui: &mut Ui, ctx: &mut DrawCtx<'_>, pill: Rect) {
    let palette = theme::palette(ui.visuals());
    let editing = shell::location_editing(ctx.state, ctx.ui_state.location_editing);
    let background = ui.interact(pill, Id::unique("location-pill"), Sense::click());
    let stroke = if editing {
        Stroke::new(2.0, palette.focus)
    } else {
        Stroke::NONE
    };
    ui.painter().rect(
        pill,
        CornerRadius::same(RADIUS_ROW),
        palette.pill,
        stroke,
        StrokeKind::Inside,
    );
    let content = Rect::from_min_max(
        pill.min + vec2(8.0, 0.0),
        pos2(pill.right() - MENU_BUTTON_WIDTH - 6.0, pill.bottom()),
    );
    if editing {
        entry(ui, ctx.state, ctx.ui_state.location_fresh, content);
    } else {
        segments(ui, ctx, content);
        if background.clicked() {
            ctx.start_location_edit();
        }
        let _ = background.on_hover_text("Click to type a location (Ctrl+L)");
    }
    let menu_rect = Rect::from_min_size(
        pos2(pill.right() - MENU_BUTTON_WIDTH - 2.0, pill.top() + 3.0),
        vec2(MENU_BUTTON_WIDTH, pill.height() - 6.0),
    );
    let menu = ui
        .put(
            menu_rect,
            Button::new(icon(ICON_MORE_VERT).size(ICON_SIZE)).frame_when_inactive(false),
        )
        .on_hover_text("Folder menu");
    let cwd = ctx.state.explorer.cwd.path.clone();
    let _ = Popup::menu(&menu).show(|ui| folder_menu(ui, ctx, &cwd, true));
}

fn segments(ui: &mut Ui, ctx: &mut DrawCtx<'_>, content: Rect) {
    let state = ctx.state;
    let palette = theme::palette(ui.visuals());
    let segments = shell::pill_segments(&state.explorer.cwd.path, state.config.home_dir.as_deref());
    let separator = galley(ui, RichText::new("/").color(palette.weak));
    let labels: Vec<(Option<Arc<Galley>>, Arc<Galley>)> = segments
        .iter()
        .map(|segment| {
            let mut text = RichText::new(&segment.label).color(palette.text);
            if segment.current {
                text = text.strong();
            }
            let glyph = segment
                .home
                .then(|| galley(ui, icon(ICON_HOME).size(16.0).color(palette.text)));
            (glyph, galley(ui, text))
        })
        .collect();
    let widths: Vec<f32> = labels
        .iter()
        .enumerate()
        .map(|(idx, (glyph, text))| {
            let sep = if shell::separator_before(&segments, idx) {
                separator.size().x + 4.0
            } else {
                0.0
            };
            segment_width(glyph.as_ref(), text) + sep
        })
        .collect();
    let first = shell::first_visible(&widths, content.width());
    let painter = ui.painter().with_clip_rect(content);
    let mut x = content.left();
    for idx in first..segments.len() {
        let segment = &segments[idx];
        let (glyph, text) = &labels[idx];
        if idx > first && shell::separator_before(&segments, idx) {
            let pos = pos2(x + 2.0, content.center().y - separator.size().y / 2.0);
            painter.galley(pos, Arc::clone(&separator), palette.weak);
            x += separator.size().x + 4.0;
        }
        let width = segment_width(glyph.as_ref(), text);
        let rect = Rect::from_min_size(
            pos2(x, content.center().y - SEGMENT_HEIGHT / 2.0),
            vec2(width, SEGMENT_HEIGHT),
        )
        .intersect(content);
        let response = ui
            .interact(rect, Id::unique(("location-segment", idx)), Sense::click())
            .on_hover_text(segment.path.to_string_lossy());
        if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), palette.hover);
        }
        let mut cursor = x + SEGMENT_PAD;
        if let Some(glyph) = glyph {
            let pos = pos2(cursor, content.center().y - glyph.size().y / 2.0);
            painter.galley(pos, Arc::clone(glyph), palette.text);
            cursor += glyph.size().x + 4.0;
        }
        painter.galley(
            pos2(cursor, content.center().y - text.size().y / 2.0),
            Arc::clone(text),
            palette.text,
        );
        segment_clicks(ctx, &response, segment);
        x += width;
    }
    if first > 0 {
        fade(ui, content, palette.pill);
    }
}

fn segment_clicks(ctx: &mut DrawCtx<'_>, response: &Response, segment: &PillSegment) {
    if response.clicked() && !segment.current {
        ctx.intents.push(AppEvent::Navigate(segment.path.clone()));
    }
    let path = segment.path.clone();
    let current = segment.current;
    let _ = response.context_menu(|ui| folder_menu(ui, ctx, &path, current));
}

fn segment_width(glyph: Option<&Arc<Galley>>, text: &Arc<Galley>) -> f32 {
    glyph.map_or(0.0, |g| g.size().x + 4.0) + text.size().x + SEGMENT_PAD * 2.0
}

fn fade(ui: &Ui, content: Rect, color: Color32) {
    let rect = Rect::from_min_size(content.min, vec2(FADE_WIDTH, content.height()));
    let clear = Color32::TRANSPARENT;
    let mut mesh = Mesh::default();
    for (pos, fill) in [
        (rect.left_top(), color),
        (rect.right_top(), clear),
        (rect.right_bottom(), clear),
        (rect.left_bottom(), color),
    ] {
        mesh.vertices.push(Vertex {
            pos,
            uv: WHITE_UV,
            color: fill,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);
}

fn entry(ui: &Ui, state: &AppState, fresh: bool, content: Rect) {
    let palette = theme::palette(ui.visuals());
    let location = shell::location_text(&state.cli.buffer, state.cli.cursor);
    let text = galley(ui, RichText::new(location.text).color(palette.text));
    let chars = location.text[..location.cursor].chars().count();
    let caret = text.pos_from_cursor(CCursor::new(chars));
    let shift = (content.width() - caret.max.x - 6.0).min(0.0);
    let origin = pos2(
        content.left() + 4.0 + shift,
        content.center().y - text.size().y / 2.0,
    );
    let painter = ui.painter().with_clip_rect(content);
    if fresh && !location.text.is_empty() {
        let selection = Rect::from_min_size(origin, text.size()).expand2(vec2(2.0, 1.0));
        painter.rect_filled(
            selection,
            CornerRadius::same(3),
            ui.visuals().selection.bg_fill.gamma_multiply(0.45),
        );
    }
    painter.galley(origin, Arc::clone(&text), palette.text);
    let caret = caret.translate(origin.to_vec2());
    painter.rect_filled(
        Rect::from_min_size(caret.min, vec2(2.0, caret.height())),
        0.0,
        palette.text,
    );
}

pub fn folder_menu(ui: &mut Ui, ctx: &mut DrawCtx<'_>, path: &Path, current: bool) {
    ui.set_min_width(240.0);
    let mut section = None;
    for item in shell::folder_menu(current) {
        if section.is_some_and(|s| s != item.section) {
            ui.separator();
        }
        section = Some(item.section);
        let hint = if item.hint == "v1.5" {
            RichText::new("v1.5").weak().small()
        } else {
            RichText::new(item.hint).weak()
        };
        let disabled_hint = if item.hint == "v1.5" {
            "Coming in v1.5"
        } else {
            "Current folder only"
        };
        let response = ui
            .add_enabled(
                item.enabled,
                Button::new(item.label)
                    .shortcut_text(hint)
                    .frame_when_inactive(false)
                    .min_size(vec2(ui.available_width(), 28.0)),
            )
            .on_disabled_hover_text(disabled_hint);
        if response.clicked() {
            folder_action(ui, ctx, item.action, path.to_path_buf(), current);
            ui.close();
        }
    }
}

fn folder_action(ui: &Ui, ctx: &mut DrawCtx<'_>, action: FolderAction, path: PathBuf, current: bool) {
    match action {
        FolderAction::NewFolder => ctx.open_new_folder(path),
        FolderAction::OpenInConsole => {
            if !current {
                ctx.intents.push(AppEvent::Navigate(path));
            }
            ctx.intents.push(AppEvent::Action(Action::FocusCliCommand));
        }
        FolderAction::Reload => ctx.intents.push(AppEvent::Action(Action::Reload)),
        FolderAction::AddBookmark => ctx
            .desktop_requests
            .push(DesktopRequest::AddBookmark { path, name: None }),
        FolderAction::CopyLocation => ui.ctx().copy_text(path.to_string_lossy().into_owned()),
        FolderAction::Paste => ctx.intents.push(AppEvent::Action(Action::ClipboardPaste)),
        FolderAction::Properties => ctx.intents.push(AppEvent::ShowProperties(path)),
        FolderAction::SelectAll => {}
    }
}

fn view_split(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let menu = ui
        .add(Button::new(icon(ICON_ARROW_DROP_DOWN).size(ICON_SIZE)).frame_when_inactive(false))
        .on_hover_text("View options");
    let _ = Popup::menu(&menu).show(|ui| view_menu(ui, ctx));
    let grid = ctx.ui_state.view_mode == ViewMode::Grid;
    let (glyph, hint) = if grid {
        (ICON_GRID_VIEW, "Grid view: click for the list")
    } else {
        (ICON_VIEW_LIST, "List view: click for the grid")
    };
    if ui
        .add(Button::new(icon(glyph).size(ICON_SIZE)).frame_when_inactive(false))
        .on_hover_text(hint)
        .clicked()
    {
        ctx.ui_state.view_mode = if grid { ViewMode::List } else { ViewMode::Grid };
    }
    ui.spacing_mut().item_spacing.x = 6.0;
    ui.add_space(6.0);
}

fn view_menu(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let state = ctx.state;
    ui.set_min_width(220.0);
    let _ = ui.radio_value(&mut ctx.ui_state.view_mode, ViewMode::List, "List");
    let _ = ui.radio_value(&mut ctx.ui_state.view_mode, ViewMode::Grid, "Grid");
    ui.separator();
    let mut hidden = state.explorer.show_hidden;
    if ui.checkbox(&mut hidden, "Show Hidden Files (.)").clicked() {
        ctx.intents.push(AppEvent::Action(Action::ToggleHidden));
    }
    ui.separator();
    ui.label(RichText::new("Sort by").weak());
    let reverse = state.explorer.sort_reverse;
    for (sort, label) in [
        (SortBy::Name, "Name"),
        (SortBy::Size, "Size"),
        (SortBy::Ext, "Type"),
        (SortBy::Mtime, "Modified"),
    ] {
        if ui.radio(state.explorer.sort == sort, label).clicked() {
            ctx.intents.push(AppEvent::SetSort { sort, reverse });
        }
    }
    let mut reversed = reverse;
    if ui.checkbox(&mut reversed, "Reversed").clicked() {
        ctx.intents.push(AppEvent::SetSort {
            sort: state.explorer.sort,
            reverse: reversed,
        });
    }
    ui.separator();
    let mut preview = state.config.file.preview.enabled;
    if ui.checkbox(&mut preview, preview_label(state)).clicked() {
        ctx.intents.push(AppEvent::SetPreviewEnabled(preview));
    }
}

fn preview_label(state: &AppState) -> String {
    let min = state.config.file.preview.min_width;
    if state.config.file.preview.enabled && !state.is_preview_visible() && state.tabs.is_explorer_active() {
        format!("Preview Pane (needs {min} columns)")
    } else {
        "Preview Pane".to_owned()
    }
}

fn window_controls(ui: &mut Ui) {
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    if flat_icon(ui, ICON_CLOSE, true, "Close").clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
    let (glyph, hint) = if maximized {
        (ICON_FILTER_NONE, "Restore")
    } else {
        (ICON_CROP_SQUARE, "Maximize")
    };
    if flat_icon(ui, glyph, true, hint).clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if flat_icon(ui, ICON_MINIMIZE, true, "Minimize").clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
}

pub fn drag_area(ui: &Ui, id: Id) {
    let response = ui.interact(ui.max_rect(), id, Sense::click_and_drag());
    if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if response.double_clicked() {
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
}

pub fn resize_edges(ui: &Ui) {
    let rect = ui.ctx().content_rect();
    let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let Some(direction) = shell::resize_direction(pos, rect, RESIZE_MARGIN) else {
        return;
    };
    ui.ctx().set_cursor_icon(resize_cursor(direction));
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

const fn resize_cursor(direction: egui::ResizeDirection) -> CursorIcon {
    use egui::ResizeDirection as D;
    match direction {
        D::North | D::South => CursorIcon::ResizeVertical,
        D::East | D::West => CursorIcon::ResizeHorizontal,
        D::NorthEast | D::SouthWest => CursorIcon::ResizeNeSw,
        D::NorthWest | D::SouthEast => CursorIcon::ResizeNwSe,
    }
}

fn galley(ui: &Ui, text: impl Into<WidgetText>) -> Arc<Galley> {
    text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Body,
    )
}

pub fn icon(icon: MaterialIcon) -> RichText {
    icon.rich_text()
}

pub fn flat_icon(ui: &mut Ui, glyph: MaterialIcon, enabled: bool, hint: &str) -> Response {
    ui.add_enabled(
        enabled,
        Button::new(icon(glyph).size(ICON_SIZE))
            .frame_when_inactive(false)
            .min_size(vec2(32.0, 30.0)),
    )
    .on_hover_text(hint)
    .on_disabled_hover_text(hint)
}
