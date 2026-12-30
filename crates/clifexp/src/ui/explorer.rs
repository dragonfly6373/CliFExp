use std::ops::Range;
use std::path::PathBuf;
use std::time::SystemTime;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{
    Action, AppState, ExplorerState, Focus, Overlay, match_indices_with, new_matcher, parse_pattern,
};
use clifexp_platform::git::GitBadge;
use clifexp_platform::listing::is_dir_like;
use clifexp_platform::meta::{Entry, EntryKind};
use clifexp_render::classify::{OpenTarget, classify_by_extension};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use egui_material_icons::icons::{ICON_ARROW_DOWNWARD, ICON_ARROW_UPWARD};
use time::UtcOffset;

use super::{DesktopRequest, DrawCtx, ViewMode};
use crate::explorer::{self, Column, FileKinds, HIDDEN_ALPHA, Metrics};
use crate::os::wallpaper::is_supported_wallpaper;
use crate::theme::{self, LIST_HEADER_HEIGHT, RADIUS_ROW};

const CELL_PAD: f32 = 10.0;
const BADGE_SIZE: f32 = 16.0;
const TEXT_SIZE: f32 = 14.0;
const ROW_INSET: f32 = 8.0;
const ROW_GAP: f32 = 1.0;
const ICON_X: f32 = 18.0;

#[derive(Debug, Clone, PartialEq, Eq)]
struct RevealKey {
    cwd: PathBuf,
    cursor: usize,
    filter_gen: u64,
    entries_gen: u64,
    view: ViewMode,
    per_row: usize,
}

#[derive(Debug, Default)]
pub struct ListScroll {
    offset: f32,
    viewport: f32,
    seen: Option<RevealKey>,
}

impl ListScroll {
    fn take_reveal(&mut self, key: RevealKey, row: usize, row_height: f32) -> Option<f32> {
        let center = self.seen.as_ref().is_none_or(|seen| seen.cwd != key.cwd);
        if self.seen.as_ref() == Some(&key) {
            return None;
        }
        self.seen = Some(key);
        if self.viewport <= 0.0 {
            return None;
        }
        explorer::reveal_offset(row, self.offset, self.viewport, row_height, center)
    }
}

pub fn show(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    if ctx.state.explorer.visible_len() == 0 {
        if ctx.ui_state.view_mode == ViewMode::List {
            let width = ui.available_width();
            let metrics = explorer::metrics(ctx.state.config.file.ui.density);
            let _ = header(ui, ctx, &explorer::columns_for_width(width), width, &metrics);
        }
        let text = if ctx.state.explorer.is_filtered() {
            "No matches"
        } else {
            "Empty folder"
        };
        super::central::placeholder(ui, text, "");
        ctx.ui_state.list.seen = None;
        return;
    }
    match ctx.ui_state.view_mode {
        ViewMode::List => list(ui, ctx),
        ViewMode::Grid => grid(ui, ctx),
    }
}

fn reveal_key(explorer: &ExplorerState, view: ViewMode, per_row: usize) -> RevealKey {
    RevealKey {
        cwd: explorer.cwd.path.clone(),
        cursor: explorer.cursor,
        filter_gen: explorer.filter_gen,
        entries_gen: explorer.entries_gen,
        view,
        per_row,
    }
}

fn virtual_rows<R>(
    ui: &mut Ui,
    scroll: &mut ListScroll,
    id: &str,
    reveal: Option<f32>,
    row_height: f32,
    rows: usize,
    paint: impl FnOnce(&mut Ui, Range<usize>, Pos2) -> R,
) -> R {
    let mut area = ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
    if let Some(offset) = reveal {
        area = area.vertical_scroll_offset(offset);
    }
    let output = area.show_viewport(ui, |ui, viewport| {
        #[allow(clippy::cast_precision_loss)]
        ui.set_height(row_height * rows as f32);
        let range = visible_range(viewport.min.y, viewport.max.y, row_height, rows);
        let origin = ui.max_rect().min;
        paint(ui, range, origin)
    });
    scroll.offset = output.state.clamped_offset().y;
    scroll.viewport = output.inner_rect.height();
    output.inner
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn visible_range(top: f32, bottom: f32, row_height: f32, rows: usize) -> Range<usize> {
    let first = (top.max(0.0) / row_height).floor() as usize;
    let last = (bottom.max(0.0) / row_height).ceil() as usize;
    first.min(rows)..last.min(rows)
}

fn layout_columns(columns: &[Column], left: f32, width: f32) -> Vec<(Column, f32, f32)> {
    let fixed: f32 = columns
        .iter()
        .filter(|c| **c != Column::Name)
        .map(|c| c.width())
        .sum();
    let name_width = (width - fixed).max(Column::Name.width().min(width));
    let mut x = left;
    columns
        .iter()
        .map(|&column| {
            let w = if column == Column::Name {
                name_width
            } else {
                column.width()
            };
            let cell = (column, x, w);
            x += w;
            cell
        })
        .collect()
}

fn header(
    ui: &mut Ui,
    ctx: &mut DrawCtx<'_>,
    columns: &[Column],
    width: f32,
    metrics: &Metrics,
) -> Vec<(Column, f32, f32)> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, LIST_HEADER_HEIGHT), Sense::hover());
    let cells = layout_columns(columns, rect.left(), rect.width());
    let explorer = &ctx.state.explorer;
    let palette = theme::palette(ui.visuals());
    let painter = ui.painter_at(rect);
    for &(column, x, w) in &cells {
        let cell = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
        let response = ui
            .interact(
                cell,
                ui.make_persistent_id(("explorer-header", column.title())),
                Sense::click(),
            )
            .on_hover_text(format!("Sort by {}", column.title().to_lowercase()));
        let sorted = explorer.sort == column.sort();
        if response.hovered() {
            painter.rect_filled(
                cell.shrink2(vec2(2.0, 2.0)),
                CornerRadius::same(theme::RADIUS_BUTTON),
                palette.hover,
            );
        }
        let text_x = if column == Column::Name {
            cell.left() + metrics.name_x
        } else {
            cell.left() + CELL_PAD
        };
        let color = if response.hovered() {
            palette.text
        } else {
            palette.weak
        };
        let title = painter.text(
            pos2(text_x, cell.center().y),
            Align2::LEFT_CENTER,
            column.title(),
            FontId::proportional(13.0),
            color,
        );
        if sorted {
            let glyph = if explorer.sort_reverse {
                ICON_ARROW_DOWNWARD
            } else {
                ICON_ARROW_UPWARD
            };
            let _ = painter.text(
                pos2(title.right() + 4.0, cell.center().y),
                Align2::LEFT_CENTER,
                glyph.codepoint,
                icon_font(14.0),
                color,
            );
        }
        if response.clicked() {
            let (sort, reverse) =
                explorer::sort_after_click(explorer.sort, explorer.sort_reverse, column.sort());
            ctx.intents.push(AppEvent::SetSort { sort, reverse });
        }
    }
    cells
}

struct RowStyle {
    text: Color32,
    weak: Color32,
    dim: f32,
}

fn list(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let width = ui.available_width();
    let columns = explorer::columns_for_width(width);
    let metrics = explorer::metrics(ctx.state.config.file.ui.density);
    let row_height = metrics.row_height;
    let cells = header(ui, ctx, &columns, width, &metrics);
    let state = ctx.state;
    let explorer = &state.explorer;
    let focused = list_focused(state);
    let key = reveal_key(explorer, ViewMode::List, 1);
    let reveal = ctx.ui_state.list.take_reveal(key, explorer.cursor, row_height);
    let ui_state = &mut *ctx.ui_state;
    let intents = &mut *ctx.intents;
    let desktop_requests = &mut *ctx.desktop_requests;
    let kinds = &mut ui_state.kinds;
    let open_with_available = ui_state.open_with_available;
    let wallpaper_available = ui_state.wallpaper_available;
    let print_available = match &state.print_availability {
        Some(Err(reason)) => Err(reason.as_str()),
        _ => Ok(()),
    };
    let offset = ui_state.utc_offset;
    let now = SystemTime::now();
    let pattern = explorer.is_filtered().then(|| parse_pattern(&explorer.filter));
    let mut matcher_slot = explorer.matcher.borrow_mut();
    let mut char_buf = Vec::new();
    let left = cells.first().map_or(0.0, |c| c.1);
    virtual_rows(
        ui,
        &mut ui_state.list,
        "explorer-list",
        reveal,
        row_height,
        explorer.visible_len(),
        |ui, range, origin| {
            for row in range {
                let Some(entry) = explorer.visible_entry(row) else {
                    continue;
                };
                #[allow(clippy::cast_precision_loss)]
                let top = origin.y + row as f32 * row_height;
                let row_rect = Rect::from_min_size(pos2(origin.x, top), vec2(width, row_height));
                let response = ui.interact(
                    row_rect,
                    ui.make_persistent_id(("explorer-row", row)),
                    Sense::click(),
                );
                let selected = row == explorer.cursor;
                paint_row_background(ui, row_rect, selected, selected && focused, response.hovered());
                let is_cut = state
                    .file_clipboard
                    .as_ref()
                    .is_some_and(|clip| clip.is_cut(&entry.path));
                let style = row_style(ui, entry.is_hidden || is_cut);
                let matches = pattern.as_ref().map_or_else(Vec::new, |pattern| {
                    let matcher = matcher_slot.get_or_insert_with(new_matcher);
                    match_indices_with(&entry.name, pattern, matcher, &mut char_buf)
                });
                let badge = explorer.git.as_ref().and_then(|g| g.badge_for(&entry.path));
                for &(column, x, w) in &cells {
                    let cell = Rect::from_min_size(pos2(x - left + origin.x, top), vec2(w, row_height));
                    match column {
                        Column::Name => name_cell(ui, cell, entry, &matches, badge, kinds, &style, &metrics),
                        Column::Size => text_cell(
                            ui,
                            cell,
                            explorer::size_cell(entry, &explorer.child_counts),
                            style.weak,
                        ),
                        Column::Type => text_cell(ui, cell, kinds.of_entry(entry).label, style.weak),
                        Column::Modified => text_cell(
                            ui,
                            cell,
                            explorer::modified_cell(entry.mtime, now, offset),
                            style.weak,
                        ),
                    }
                }
                if response.double_clicked() {
                    intents.push(AppEvent::OpenRow(row));
                } else if response.clicked() || response.secondary_clicked() {
                    intents.push(AppEvent::SelectRow(row));
                }
                entry_menu(
                    &response,
                    row,
                    entry,
                    open_with_available,
                    wallpaper_available,
                    print_available,
                    intents,
                    desktop_requests,
                );
                row_hover(response, entry, offset);
            }
        },
    );
}

fn row_hover(response: Response, entry: &Entry, offset: UtcOffset) {
    let detail = entry.error.as_ref().map_or_else(
        || {
            entry
                .link_target
                .as_ref()
                .map(|t| format!("{} -> {}", entry.name, t.display()))
        },
        |err| Some(format!("{}: {err}", entry.name)),
    );
    if let Some(detail) = detail {
        let _ = response.on_hover_text(detail);
    } else if entry.mtime.is_some() {
        let _ = response.on_hover_text(format!(
            "{}\nModified {}",
            entry.name,
            explorer::full_timestamp(entry.mtime, offset)
        ));
    }
}

fn list_focused(state: &AppState) -> bool {
    state.focus == Focus::Viewport && matches!(state.overlay, Overlay::None)
}

fn paint_row_background(ui: &Ui, rect: Rect, selected: bool, ring: bool, hovered: bool) {
    let palette = theme::palette(ui.visuals());
    let fill_rect = rect.shrink2(vec2(ROW_INSET, ROW_GAP));
    paint_selection(ui, fill_rect, selected, ring, hovered, palette);
}

fn paint_selection(ui: &Ui, rect: Rect, selected: bool, ring: bool, hovered: bool, palette: &theme::Palette) {
    let painter = ui.painter();
    let radius = CornerRadius::same(RADIUS_ROW);
    if selected {
        painter.rect_filled(rect, radius, palette.selected);
    } else if hovered {
        painter.rect_filled(rect, radius, palette.hover);
    }
    if ring {
        painter.rect_stroke(rect, radius, Stroke::new(2.0, palette.focus), StrokeKind::Inside);
    }
}

fn row_style(ui: &Ui, hidden: bool) -> RowStyle {
    let dim = if hidden { HIDDEN_ALPHA } else { 1.0 };
    RowStyle {
        text: ui.visuals().text_color().gamma_multiply(dim),
        weak: ui.visuals().weak_text_color().gamma_multiply(dim),
        dim,
    }
}

fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(egui_material_icons::FONT_FAMILY.into()))
}

fn text_cell(ui: &Ui, cell: Rect, text: String, color: Color32) {
    let painter = ui.painter_at(cell);
    let galley = painter.layout(text, FontId::proportional(TEXT_SIZE), color, f32::INFINITY);
    let pos = pos2(cell.left() + CELL_PAD, cell.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
}

#[allow(clippy::too_many_arguments)]
fn name_cell(
    ui: &Ui,
    cell: Rect,
    entry: &Entry,
    matches: &[u32],
    badge: Option<GitBadge>,
    kinds: &mut FileKinds,
    style: &RowStyle,
    metrics: &Metrics,
) {
    let painter = ui.painter_at(cell);
    let kind = kinds.of_entry(entry);
    let icon_color = theme::file_color(kind.icon, ui.visuals().weak_text_color()).gamma_multiply(style.dim);
    let mid = cell.center().y;
    let _ = painter.text(
        pos2(cell.left() + ICON_X, mid),
        Align2::LEFT_CENTER,
        theme::file_glyph(kind.icon).codepoint,
        icon_font(metrics.icon_size),
        icon_color,
    );
    let badge_room = if badge.is_some() { BADGE_SIZE + 8.0 } else { 0.0 };
    let max_width = (cell.width() - metrics.name_x - CELL_PAD - badge_room).max(20.0);
    let job = name_job(entry, matches, style, max_width);
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let text_pos = pos2(cell.left() + metrics.name_x, mid - galley.size().y / 2.0);
    let text_right = text_pos.x + galley.size().x;
    painter.galley(text_pos, galley, style.text);
    if let Some(badge) = badge {
        badge_pill(&painter, pos2(text_right + 8.0, mid), badge, style.dim);
    }
}

fn name_job(entry: &Entry, matches: &[u32], style: &RowStyle, max_width: f32) -> LayoutJob {
    let font = FontId::proportional(TEXT_SIZE);
    let broken = matches!(entry.kind, EntryKind::Link { broken: true, .. }) || entry.error.is_some();
    let base = if broken {
        theme::message_color(clifexp_core::state::MessageLevel::Error).gamma_multiply(style.dim)
    } else {
        style.text
    };
    let mut job = LayoutJob::default();
    for (text, hit) in explorer::highlight_segments(&entry.name, matches) {
        let mut format = TextFormat::simple(font.clone(), base);
        if hit {
            format.color = theme::ACCENT;
            format.underline = Stroke::new(1.5, theme::ACCENT);
        }
        job.append(&text, 0.0, format);
    }
    if let Some(target) = &entry.link_target {
        job.append(
            &format!("  -> {}", target.display()),
            0.0,
            TextFormat::simple(font, style.weak),
        );
    }
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job
}

fn badge_pill(painter: &egui::Painter, left_center: Pos2, badge: GitBadge, dim: f32) {
    let rect = Rect::from_min_size(
        pos2(left_center.x, left_center.y - BADGE_SIZE / 2.0),
        vec2(BADGE_SIZE, BADGE_SIZE),
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(4),
        theme::badge_color(badge).gamma_multiply(dim),
    );
    let _ = painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        badge.symbol(),
        FontId::monospace(11.0),
        theme::ON_ACCENT,
    );
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn tiles_per_row(width: f32, tile: f32) -> usize {
    ((width / tile).floor() as usize).max(1)
}

fn grid(ui: &mut Ui, ctx: &mut DrawCtx<'_>) {
    let state = ctx.state;
    let explorer = &state.explorer;
    let width = ui.available_width();
    let metrics = explorer::metrics(state.config.file.ui.density);
    let focused = list_focused(state);
    let per_row = tiles_per_row(width, metrics.tile);
    let tile_height = metrics.tile * 0.9;
    let total = explorer.visible_len();
    let rows = total.div_ceil(per_row);
    let key = reveal_key(explorer, ViewMode::Grid, per_row);
    let reveal = ctx
        .ui_state
        .list
        .take_reveal(key, explorer.cursor / per_row, tile_height);
    let ui_state = &mut *ctx.ui_state;
    let intents = &mut *ctx.intents;
    let desktop_requests = &mut *ctx.desktop_requests;
    let kinds = &mut ui_state.kinds;
    let open_with_available = ui_state.open_with_available;
    let wallpaper_available = ui_state.wallpaper_available;
    let print_available = match &state.print_availability {
        Some(Err(reason)) => Err(reason.as_str()),
        _ => Ok(()),
    };
    virtual_rows(
        ui,
        &mut ui_state.list,
        "explorer-grid",
        reveal,
        tile_height,
        rows,
        |ui, range, origin| {
            for grid_row in range {
                for col in 0..per_row {
                    let idx = grid_row * per_row + col;
                    let Some(entry) = explorer.visible_entry(idx) else {
                        break;
                    };
                    #[allow(clippy::cast_precision_loss)]
                    let rect = Rect::from_min_size(
                        pos2(
                            origin.x + col as f32 * metrics.tile,
                            origin.y + grid_row as f32 * tile_height,
                        ),
                        vec2(metrics.tile, tile_height),
                    )
                    .shrink(4.0);
                    let response = ui.interact(
                        rect,
                        ui.make_persistent_id(("explorer-tile", idx)),
                        Sense::click(),
                    );
                    let selected = idx == explorer.cursor;
                    let badge = explorer.git.as_ref().and_then(|g| g.badge_for(&entry.path));
                    let is_cut = state
                        .file_clipboard
                        .as_ref()
                        .is_some_and(|clip| clip.is_cut(&entry.path));
                    let look = TileLook {
                        selected,
                        ring: selected && focused,
                        hovered: response.hovered(),
                        dimmed: entry.is_hidden || is_cut,
                    };
                    tile(ui, rect, entry, badge, kinds, look, &metrics);
                    if response.double_clicked() {
                        intents.push(AppEvent::OpenRow(idx));
                    } else if response.clicked() || response.secondary_clicked() {
                        intents.push(AppEvent::SelectRow(idx));
                    }
                    entry_menu(
                        &response,
                        idx,
                        entry,
                        open_with_available,
                        wallpaper_available,
                        print_available,
                        intents,
                        desktop_requests,
                    );
                    let _ = response.on_hover_text(&entry.name);
                }
            }
        },
    );
}

#[derive(Debug, Clone, Copy)]
struct TileLook {
    selected: bool,
    ring: bool,
    hovered: bool,
    dimmed: bool,
}

fn tile(
    ui: &Ui,
    rect: Rect,
    entry: &Entry,
    badge: Option<GitBadge>,
    kinds: &mut FileKinds,
    look: TileLook,
    metrics: &Metrics,
) {
    let palette = theme::palette(ui.visuals());
    paint_selection(ui, rect, look.selected, look.ring, look.hovered, palette);
    let painter = ui.painter_at(rect);
    let style = row_style(ui, look.dimmed);
    let kind = kinds.of_entry(entry);
    let icon = metrics.tile_icon;
    let icon_center = pos2(rect.center().x, rect.top() + 8.0 + icon / 2.0);
    let _ = painter.text(
        icon_center,
        Align2::CENTER_CENTER,
        theme::file_glyph(kind.icon).codepoint,
        icon_font(icon),
        theme::file_color(kind.icon, ui.visuals().weak_text_color()).gamma_multiply(style.dim),
    );
    if let Some(badge) = badge {
        badge_pill(
            &painter,
            pos2(icon_center.x + icon / 2.0 - 4.0, icon_center.y + icon / 2.0 - 8.0),
            badge,
            style.dim,
        );
    }
    let mut job = name_job(entry, &[], &style, rect.width() - 8.0);
    job.halign = egui::Align::Center;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let pos = pos2(rect.center().x, rect.top() + icon + 20.0);
    painter.galley(pos, galley, style.text);
}

pub const ENTRY_MENU_WIDTH: f32 = 240.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryCommand {
    Open,
    OpenInWindow,
    OpenWith,
    AddBookmark,
    Cut,
    Copy,
    MoveToTrash,
    SetAsBackground,
    Print,
    Properties,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryMenuItem<'a> {
    pub label: &'static str,
    pub hint: &'static str,
    pub command: EntryCommand,
    pub section: u8,
    pub enabled: bool,
    pub disabled_hint: Option<&'a str>,
}

#[must_use]
pub fn entry_menu_items<'a>(
    path: &std::path::Path,
    is_dir: bool,
    open_with_available: Result<(), &'a str>,
    wallpaper_available: Result<(), &'a str>,
    print_available: Result<(), &'a str>,
) -> Vec<EntryMenuItem<'a>> {
    let item = |label, hint, command, section, enabled, disabled_hint| EntryMenuItem {
        label,
        hint,
        command,
        section,
        enabled,
        disabled_hint,
    };
    let target = if is_dir { None } else { classify_by_extension(path) };
    let is_image = target.as_ref().is_some_and(OpenTarget::is_image);
    let is_pdf = target == Some(OpenTarget::Pdf);
    let mut items = vec![item("Open", "Enter", EntryCommand::Open, 0, true, None)];
    if is_image {
        items.push(item(
            "Open in New Window",
            "",
            EntryCommand::OpenInWindow,
            0,
            true,
            None,
        ));
    }
    if !is_dir {
        items.push(item(
            "Open With…",
            "",
            EntryCommand::OpenWith,
            0,
            open_with_available.is_ok(),
            open_with_available.err(),
        ));
    }
    items.push(item("Cut", "Ctrl+X", EntryCommand::Cut, 1, true, None));
    items.push(item("Copy", "Ctrl+C", EntryCommand::Copy, 1, true, None));
    items.push(item(
        "Move to Trash",
        "Delete",
        EntryCommand::MoveToTrash,
        2,
        true,
        None,
    ));
    if is_image && is_supported_wallpaper(path) {
        items.push(item(
            "Set as Background",
            "",
            EntryCommand::SetAsBackground,
            3,
            wallpaper_available.is_ok(),
            wallpaper_available.err(),
        ));
    }
    if is_pdf {
        items.push(item(
            "Print…",
            "Ctrl+P",
            EntryCommand::Print,
            3,
            print_available.is_ok(),
            print_available.err(),
        ));
    }
    if is_dir {
        items.push(item(
            "Add to Bookmarks",
            "",
            EntryCommand::AddBookmark,
            3,
            true,
            None,
        ));
    }
    items.push(item(
        "Properties",
        "Alt+Enter",
        EntryCommand::Properties,
        4,
        true,
        None,
    ));
    items
}

#[allow(clippy::too_many_arguments)]
fn entry_menu(
    response: &Response,
    row: usize,
    entry: &Entry,
    open_with_available: Result<(), &'static str>,
    wallpaper_available: Result<(), &'static str>,
    print_available: Result<(), &str>,
    intents: &mut Vec<AppEvent>,
    desktop_requests: &mut Vec<DesktopRequest>,
) {
    let path = entry.path.clone();
    let is_dir = is_dir_like(entry.kind);
    let _ = response.context_menu(|ui| {
        ui.set_width(ENTRY_MENU_WIDTH);
        let items = entry_menu_items(
            &path,
            is_dir,
            open_with_available,
            wallpaper_available,
            print_available,
        );
        let mut prev_section = None;
        for item in items {
            if prev_section.is_some_and(|s| s != item.section) {
                ui.separator();
            }
            prev_section = Some(item.section);
            let mut button_resp = ui.add_enabled(
                item.enabled,
                egui::Button::new(item.label)
                    .shortcut_text(egui::RichText::new(item.hint).weak())
                    .frame_when_inactive(false)
                    .min_size(vec2(ENTRY_MENU_WIDTH, 28.0)),
            );
            if let Some(reason) = item.disabled_hint {
                button_resp = button_resp.on_disabled_hover_text(reason);
            }
            if button_resp.clicked() {
                match item.command {
                    EntryCommand::Open => intents.push(AppEvent::OpenRow(row)),
                    EntryCommand::OpenInWindow => intents.push(AppEvent::Action(Action::OpenInWindow)),
                    EntryCommand::OpenWith => {
                        desktop_requests.push(DesktopRequest::OpenWith(path.clone()));
                    }
                    EntryCommand::AddBookmark => {
                        desktop_requests.push(DesktopRequest::AddBookmark {
                            path: path.clone(),
                            name: None,
                        });
                    }
                    EntryCommand::Cut => intents.push(AppEvent::Action(Action::ClipboardCut)),
                    EntryCommand::Copy => intents.push(AppEvent::Action(Action::ClipboardCopy)),
                    EntryCommand::MoveToTrash => intents.push(AppEvent::Action(Action::TrashSelected)),
                    EntryCommand::SetAsBackground => {
                        desktop_requests.push(DesktopRequest::SetWallpaper(path.clone()));
                    }
                    EntryCommand::Print => intents.push(AppEvent::PrintFile(path.clone())),
                    EntryCommand::Properties => intents.push(AppEvent::ShowProperties(path.clone())),
                }
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_menu_groups_and_visibility_match_file_kind() {
        let labels = |name: &str, is_dir: bool| -> Vec<&str> {
            entry_menu_items(std::path::Path::new(name), is_dir, Ok(()), Ok(()), Ok(()))
                .into_iter()
                .map(|item| item.label)
                .collect()
        };
        assert_eq!(
            labels("cat.png", false),
            [
                "Open",
                "Open in New Window",
                "Open With…",
                "Cut",
                "Copy",
                "Move to Trash",
                "Set as Background",
                "Properties",
            ]
        );
        assert_eq!(
            labels("anim.gif", false),
            [
                "Open",
                "Open in New Window",
                "Open With…",
                "Cut",
                "Copy",
                "Move to Trash",
                "Properties",
            ]
        );
        assert_eq!(
            labels("notes.md", false),
            ["Open", "Open With…", "Cut", "Copy", "Move to Trash", "Properties",]
        );
        assert_eq!(
            labels("report.pdf", false),
            [
                "Open",
                "Open With…",
                "Cut",
                "Copy",
                "Move to Trash",
                "Print…",
                "Properties",
            ]
        );
        assert_eq!(
            labels("projects", true),
            [
                "Open",
                "Cut",
                "Copy",
                "Move to Trash",
                "Add to Bookmarks",
                "Properties",
            ]
        );
    }

    #[test]
    fn entry_menu_disables_portal_items_with_reason_when_unavailable() {
        let items = entry_menu_items(
            std::path::Path::new("photo.png"),
            false,
            Err("needs xdg-desktop-portal"),
            Err("needs xdg-desktop-portal"),
            Ok(()),
        );
        let open_with = items
            .iter()
            .find(|i| i.command == EntryCommand::OpenWith)
            .expect("open with");
        assert!(!open_with.enabled);
        assert_eq!(open_with.disabled_hint, Some("needs xdg-desktop-portal"));
        let bg = items
            .iter()
            .find(|i| i.command == EntryCommand::SetAsBackground)
            .expect("wallpaper");
        assert!(!bg.enabled);
        assert_eq!(bg.disabled_hint, Some("needs xdg-desktop-portal"));

        let pdf_items = entry_menu_items(
            std::path::Path::new("report.pdf"),
            false,
            Ok(()),
            Ok(()),
            Err("no print service (portal or CUPS)"),
        );
        let print_item = pdf_items
            .iter()
            .find(|i| i.command == EntryCommand::Print)
            .expect("print");
        assert!(!print_item.enabled);
        assert_eq!(
            print_item.disabled_hint,
            Some("no print service (portal or CUPS)")
        );
    }

    #[test]
    fn visible_range_clamps_to_row_count() {
        assert_eq!(visible_range(0.0, 280.0, 28.0, 100), 0..10);
        assert_eq!(visible_range(30.0, 290.0, 28.0, 100), 1..11);
        assert_eq!(visible_range(0.0, 280.0, 28.0, 4), 0..4);
        assert_eq!(visible_range(-10.0, 0.0, 28.0, 4), 0..0);
    }

    #[test]
    fn layout_columns_gives_the_name_column_the_remaining_width() {
        let cells = layout_columns(&[Column::Name, Column::Size, Column::Modified], 100.0, 800.0);
        assert_eq!(cells[0], (Column::Name, 100.0, 800.0 - 96.0 - 150.0));
        assert_eq!(cells[1].1, 100.0 + 554.0);
        assert_eq!(cells[2], (Column::Modified, 100.0 + 554.0 + 96.0, 150.0));
    }

    #[test]
    fn reveal_runs_once_per_cursor_change_and_centers_on_new_folder() {
        let mut scroll = ListScroll {
            offset: 0.0,
            viewport: 280.0,
            seen: None,
        };
        let key = |cwd: &str, cursor: usize| RevealKey {
            cwd: PathBuf::from(cwd),
            cursor,
            filter_gen: 0,
            entries_gen: 0,
            view: ViewMode::List,
            per_row: 1,
        };
        assert_eq!(scroll.take_reveal(key("/a", 0), 0, 28.0), None);
        assert_eq!(
            scroll.take_reveal(key("/a", 20), 20, 28.0),
            Some(21.0 * 28.0 - 280.0)
        );
        assert_eq!(scroll.take_reveal(key("/a", 20), 20, 28.0), None);
        scroll.offset = 1000.0;
        assert_eq!(scroll.take_reveal(key("/b", 3), 3, 28.0), Some(0.0));
    }

    #[test]
    fn tiles_per_row_is_at_least_one() {
        assert_eq!(tiles_per_row(50.0, 112.0), 1);
        assert_eq!(tiles_per_row(560.0, 112.0), 5);
        assert_eq!(tiles_per_row(560.0, 128.0), 4);
    }
}
