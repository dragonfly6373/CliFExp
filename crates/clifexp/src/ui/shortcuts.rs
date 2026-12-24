use std::sync::Arc;

use clifexp_core::state::{KeyToken, ShortcutRow, key_tokens};
use egui::{
    Align, Align2, Button, Color32, CornerRadius, Event, FontId, Frame, Galley, Id, Key, Layout, Margin,
    Modal, Modifiers, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui,
    UiBuilder, WidgetText, pos2, vec2,
};
use egui_material_icons::icons::{
    ICON_CLOSE, ICON_KEYBOARD_ARROW_DOWN, ICON_KEYBOARD_ARROW_LEFT, ICON_KEYBOARD_ARROW_RIGHT,
    ICON_KEYBOARD_ARROW_UP, ICON_KEYBOARD_RETURN, ICON_SEARCH, ICON_SEARCH_OFF,
};

use super::header::icon;
use super::{DrawCtx, UiState};
use crate::shortcuts::{self as model, SectionRows};
use crate::theme::{self, ACCENT, ON_ACCENT, Palette, RADIUS_BUTTON, RADIUS_POPOVER};

const CARD_WIDTH: f32 = 1000.0;
const CARD_HEIGHT: f32 = 660.0;
const CARD_FRACTION: f32 = 0.9;
const HEADER_HEIGHT: f32 = 52.0;
const FOOTER_HEIGHT: f32 = 52.0;
const PADDING: f32 = 24.0;
const COLUMN_GAP: f32 = 32.0;
const TITLE_HEIGHT: f32 = 30.0;
const ROW_HEIGHT: f32 = 32.0;
const SECTION_GAP: f32 = 18.0;
const CHIP_HEIGHT: f32 = 22.0;
const CHIP_PAD: f32 = 7.0;
const CHIP_TEXT: f32 = 12.0;
const KEYCAP_FRACTION: f32 = 0.45;
const PAGE_BUTTON: f32 = 28.0;
const LINE_STEP: f32 = 26.0;
const RESULTS_WIDTH: f32 = 640.0;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcutsDialog {
    pub page: usize,
    pub query: Option<String>,
    pub focus: Option<usize>,
    pub focus_search: bool,
}

struct Keys {
    escape: bool,
    prev_page: bool,
    next_page: bool,
    prev_row: bool,
    next_row: bool,
    typed: String,
}

pub fn show(ui: &Ui, ctx: &mut DrawCtx<'_>) {
    let UiState {
        shortcuts,
        shortcut_rows,
        ..
    } = &mut *ctx.ui_state;
    let Some(dialog) = shortcuts.as_mut() else {
        return;
    };
    let rows: &[ShortcutRow] = shortcut_rows;
    let palette = theme::palette(ui.visuals());
    let screen = ui.ctx().content_rect();
    let card = vec2(
        CARD_WIDTH.min(screen.width() * CARD_FRACTION),
        CARD_HEIGHT.min(screen.height() * CARD_FRACTION),
    );
    let columns = model::columns_for(card.x);
    let body_height = card.y - HEADER_HEIGHT - FOOTER_HEIGHT;
    let inner_width = card.x - PADDING * 2.0;
    let column_width = (inner_width - COLUMN_GAP * (columns as f32 - 1.0)) / columns as f32;
    let page_chips = measure(ui, rows, column_width * KEYCAP_FRACTION, palette);
    let all = model::sections(rows, None);
    let heights: Vec<f32> = all.iter().map(|s| section_height(s, &page_chips)).collect();
    let pages = model::paginate(&heights, columns, body_height - PADDING);
    dialog.page = dialog.page.min(pages.len().saturating_sub(1));

    let keys = read_keys(ui, dialog.query.is_some());
    let mut close = false;
    if keys.escape {
        if dialog.query.is_some() {
            dialog.query = None;
            dialog.focus = None;
        } else {
            close = true;
        }
    }
    if dialog.query.is_none() && !keys.typed.is_empty() {
        dialog.query = Some(keys.typed.clone());
        dialog.focus_search = true;
        dialog.focus = None;
    }
    if dialog.query.is_none() && (keys.prev_page || keys.next_page) {
        dialog.page = model::step_page(dialog.page, pages.len(), keys.next_page);
        dialog.focus = None;
    }
    let shown = match &dialog.query {
        Some(query) => model::sections(rows, Some(query)),
        None => all.clone(),
    };
    let focusable = match &dialog.query {
        Some(_) => shown.iter().flat_map(|s| s.rows.iter().copied()).collect(),
        None => pages
            .get(dialog.page)
            .map_or_else(Vec::new, |page| model::page_rows(page, &all)),
    };
    if keys.prev_row || keys.next_row {
        dialog.focus = model::move_focus(dialog.focus, focusable.len(), keys.next_row);
    }
    let focused = dialog.focus.and_then(|idx| focusable.get(idx).copied());

    let modal = Modal::new(Id::unique("shortcuts"))
        .backdrop_color(Color32::from_black_alpha(110))
        .frame(
            Frame::popup(ui.style())
                .fill(palette.popover)
                .corner_radius(CornerRadius::same(RADIUS_POPOVER + 2))
                .inner_margin(Margin::ZERO),
        )
        .show(ui.ctx(), |ui| {
            ui.set_min_size(card);
            ui.set_max_size(card);
            let origin = ui.max_rect().min;
            let header = Rect::from_min_size(origin, vec2(card.x, HEADER_HEIGHT));
            let body = Rect::from_min_size(header.left_bottom(), vec2(card.x, body_height));
            let footer = Rect::from_min_size(body.left_bottom(), vec2(card.x, FOOTER_HEIGHT));
            if header_bar(ui, palette, header, dialog) {
                close = true;
            }
            let inner = body.shrink2(vec2(PADDING, 0.0));
            if dialog.query.is_some() {
                let width = inner.width().min(RESULTS_WIDTH);
                let chips = measure(ui, rows, width * KEYCAP_FRACTION, palette);
                let view = Listing {
                    rows,
                    chips: &chips,
                    keycap: width * KEYCAP_FRACTION,
                    focused,
                };
                results(ui, palette, inner, width, &view, &shown);
            } else if let Some(page) = pages.get(dialog.page) {
                let view = Listing {
                    rows,
                    chips: &page_chips,
                    keycap: column_width * KEYCAP_FRACTION,
                    focused,
                };
                page_body(ui, palette, inner, column_width, &view, &all, page);
            }
            if dialog.query.is_none() && pages.len() > 1 {
                page_buttons(ui, palette, footer, pages.len(), &mut dialog.page);
            }
            let _ = ui.allocate_rect(Rect::from_min_size(origin, card), Sense::hover());
        });
    if close || modal.backdrop_response.clicked() {
        *shortcuts = None;
    }
}

fn read_keys(ui: &Ui, searching: bool) -> Keys {
    ui.input_mut(|i| {
        let mut consume = |key| i.consume_key(Modifiers::NONE, key);
        let escape = consume(Key::Escape);
        let prev_row = consume(Key::ArrowUp);
        let next_row = consume(Key::ArrowDown) || consume(Key::Tab);
        let prev_row = prev_row || i.consume_key(Modifiers::SHIFT, Key::Tab);
        let (prev_page, next_page) = if searching {
            (false, false)
        } else {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowLeft) || i.consume_key(Modifiers::NONE, Key::PageUp),
                i.consume_key(Modifiers::NONE, Key::ArrowRight)
                    || i.consume_key(Modifiers::NONE, Key::PageDown),
            )
        };
        let typed = if searching {
            String::new()
        } else {
            let text: String = i
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Text(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect();
            i.events.retain(|e| !matches!(e, Event::Text(_)));
            text
        };
        Keys {
            escape,
            prev_page,
            next_page,
            prev_row,
            next_row,
            typed,
        }
    })
}

fn header_bar(ui: &mut Ui, palette: &Palette, rect: Rect, dialog: &mut ShortcutsDialog) -> bool {
    let mut close = false;
    let _ = ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(10.0, 8.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            let searching = dialog.query.is_some();
            if ui
                .add(
                    Button::selectable(searching, icon(ICON_SEARCH).size(theme::ICON_SIZE))
                        .min_size(vec2(34.0, 34.0)),
                )
                .on_hover_text("Search shortcuts")
                .clicked()
            {
                if searching {
                    dialog.query = None;
                } else {
                    dialog.query = Some(String::new());
                    dialog.focus_search = true;
                }
                dialog.focus = None;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close_button = Button::new(icon(ICON_CLOSE).size(theme::ICON_SIZE))
                    .corner_radius(CornerRadius::same(17))
                    .fill(palette.hover)
                    .min_size(vec2(34.0, 34.0));
                if ui.add(close_button).on_hover_text("Close (Esc)").clicked() {
                    close = true;
                }
                ui.add_space(40.0);
                if let Some(query) = dialog.query.as_mut() {
                    let edit = ui.add(
                        TextEdit::singleline(query)
                            .hint_text("Search shortcuts")
                            .desired_width(ui.available_width() - 40.0),
                    );
                    if dialog.focus_search {
                        edit.request_focus();
                        if let Some(mut state) = TextEdit::load_state(ui.ctx(), edit.id) {
                            let end = egui::text::CCursor::new(query.chars().count());
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(end)));
                            state.store(ui.ctx(), edit.id);
                        }
                        dialog.focus_search = false;
                    }
                    if edit.changed() {
                        dialog.focus = None;
                    }
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new("Shortcuts").strong().size(16.0))
                                .selectable(false),
                        );
                    });
                }
            });
        },
    );
    ui.painter()
        .hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, palette.border));
    close
}

struct Listing<'a> {
    rows: &'a [ShortcutRow],
    chips: &'a [Vec<Vec<Chip>>],
    keycap: f32,
    focused: Option<usize>,
}

fn row_height(lines: usize) -> f32 {
    ROW_HEIGHT + LINE_STEP * lines.saturating_sub(1) as f32
}

fn section_height(section: &SectionRows, chips: &[Vec<Vec<Chip>>]) -> f32 {
    let rows: f32 = section
        .rows
        .iter()
        .map(|idx| row_height(chips.get(*idx).map_or(1, Vec::len)))
        .sum();
    TITLE_HEIGHT + rows + SECTION_GAP
}

fn page_body(
    ui: &mut Ui,
    palette: &Palette,
    rect: Rect,
    width: f32,
    view: &Listing<'_>,
    sections: &[SectionRows],
    page: &model::Page,
) {
    let tallest = page
        .iter()
        .map(|column| {
            column
                .iter()
                .filter_map(|i| sections.get(*i))
                .map(|s| section_height(s, view.chips))
                .sum::<f32>()
        })
        .fold(0.0, f32::max);
    let _ = ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ScrollArea::vertical()
            .id_salt("shortcut-page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(vec2(rect.width(), tallest + PADDING), Sense::hover());
                for (col, indices) in page.iter().enumerate() {
                    let left = area.left() + (width + COLUMN_GAP) * col as f32;
                    let column =
                        Rect::from_min_size(pos2(left, area.top() + PADDING / 2.0), vec2(width, tallest));
                    let mut y = column.top();
                    for section in indices.iter().filter_map(|i| sections.get(*i)) {
                        y = section_block(ui, palette, column, y, view, section);
                    }
                }
            });
    });
}

fn results(
    ui: &mut Ui,
    palette: &Palette,
    rect: Rect,
    width: f32,
    view: &Listing<'_>,
    sections: &[SectionRows],
) {
    if sections.is_empty() {
        let _ = ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(rect.height() / 3.0);
                ui.label(icon(ICON_SEARCH_OFF).size(48.0).color(palette.weak));
                ui.label(RichText::new("No Results Found").strong().size(16.0));
                ui.label(RichText::new("Try a different search").color(palette.weak));
            });
        });
        return;
    }
    let column = Rect::from_min_size(
        pos2(rect.center().x - width / 2.0, rect.top()),
        vec2(width, rect.height()),
    );
    let total: f32 = sections
        .iter()
        .map(|s| section_height(s, view.chips))
        .sum::<f32>()
        + PADDING;
    let _ = ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
        ScrollArea::vertical()
            .id_salt("shortcut-results")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
                let mut y = area.top() + PADDING / 2.0;
                for section in sections {
                    y = section_block(ui, palette, area, y, view, section);
                }
            });
    });
}

fn section_block(
    ui: &Ui,
    palette: &Palette,
    column: Rect,
    top: f32,
    view: &Listing<'_>,
    section: &SectionRows,
) -> f32 {
    let title = galley(
        ui,
        RichText::new(section.section.title())
            .strong()
            .size(15.0)
            .color(palette.text),
    );
    ui.painter()
        .galley(pos2(column.left(), top + 4.0), title, palette.text);
    let mut y = top + TITLE_HEIGHT;
    for idx in &section.rows {
        let (Some(row), Some(lines)) = (view.rows.get(*idx), view.chips.get(*idx)) else {
            continue;
        };
        let height = row_height(lines.len());
        let rect = Rect::from_min_size(pos2(column.left(), y), vec2(column.width(), height));
        row_line(
            ui,
            palette,
            rect,
            row,
            lines,
            view.keycap,
            view.focused == Some(*idx),
        );
        y += height;
    }
    y + SECTION_GAP
}

fn row_line(
    ui: &Ui,
    palette: &Palette,
    rect: Rect,
    row: &ShortcutRow,
    lines: &[Vec<Chip>],
    keycap: f32,
    focused: bool,
) {
    let painter = ui.painter().with_clip_rect(rect.expand(2.0));
    if focused {
        painter.rect_stroke(
            rect.expand2(vec2(4.0, 0.0)),
            CornerRadius::same(RADIUS_BUTTON),
            Stroke::new(2.0, palette.focus),
            StrokeKind::Inside,
        );
    }
    let first = rect.top() + ROW_HEIGHT / 2.0;
    let clip = painter.with_clip_rect(Rect::from_min_max(
        rect.min,
        pos2(rect.left() + keycap, rect.bottom()),
    ));
    for (line, chips) in lines.iter().enumerate() {
        let mut x = rect.left();
        let y = first + LINE_STEP * line as f32;
        for chip in chips {
            chip.paint(&clip, pos2(x, y), palette);
            x += chip.width();
        }
    }
    let center = first;
    let cli = row.cli.map(|cli| {
        galley(
            ui,
            RichText::new(cli)
                .font(FontId::monospace(11.0))
                .color(palette.weak),
        )
    });
    let cli_width = cli.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    if let Some(cli) = cli {
        let pos = pos2(rect.right() - cli.size().x, center - cli.size().y / 2.0);
        painter.galley(pos, cli, palette.weak);
    }
    let label_left = rect.left() + keycap + 12.0;
    let label_rect = Rect::from_min_max(
        pos2(label_left, rect.top()),
        pos2(rect.right() - cli_width, rect.bottom()),
    );
    let label_painter = painter.with_clip_rect(label_rect);
    let label = galley(ui, RichText::new(row.label).color(palette.text));
    let label_width = label.size().x;
    label_painter.galley(
        pos2(label_left, center - label.size().y / 2.0),
        label,
        palette.text,
    );
    if row.coming_soon {
        let tag = galley(ui, RichText::new("coming soon").small().color(palette.weak));
        let pos = pos2(label_left + label_width + 8.0, center - tag.size().y / 2.0);
        label_painter.galley(pos, tag, palette.weak);
    }
}

fn measure(ui: &Ui, rows: &[ShortcutRow], keycap: f32, palette: &Palette) -> Vec<Vec<Vec<Chip>>> {
    rows.iter()
        .map(|row| wrap_chips(ui, &key_tokens(&row.keys), keycap, palette))
        .collect()
}

fn wrap_chips(ui: &Ui, tokens: &[KeyToken], max: f32, palette: &Palette) -> Vec<Vec<Chip>> {
    let mut lines: Vec<Vec<Chip>> = vec![Vec::new()];
    let mut used = 0.0;
    for group in tokens.split(|t| *t == KeyToken::Or) {
        let group = chips(ui, group, palette);
        let width: f32 = group.iter().map(Chip::width).sum();
        let line_empty = lines.last().is_none_or(Vec::is_empty);
        let separator = separator(ui, "/", palette);
        let with_separator = if line_empty {
            width
        } else {
            width + separator.width()
        };
        if !line_empty && used + with_separator > max {
            lines.push(Vec::new());
            used = 0.0;
        }
        let Some(line) = lines.last_mut() else {
            continue;
        };
        if !line.is_empty() {
            used += separator.width();
            line.push(separator);
        }
        used += width;
        line.extend(group);
    }
    lines
}

fn separator(ui: &Ui, text: &str, palette: &Palette) -> Chip {
    Chip::Sep(galley(
        ui,
        RichText::new(text)
            .font(FontId::proportional(CHIP_TEXT))
            .color(palette.weak),
    ))
}

enum Chip {
    Key(Arc<Galley>),
    Sep(Arc<Galley>),
    Gap,
}

impl Chip {
    fn width(&self) -> f32 {
        match self {
            Self::Key(g) => (g.size().x + CHIP_PAD * 2.0).max(CHIP_HEIGHT) + 2.0,
            Self::Sep(g) => g.size().x + 6.0,
            Self::Gap => 6.0,
        }
    }

    fn paint(&self, painter: &egui::Painter, left_center: egui::Pos2, palette: &Palette) {
        match self {
            Self::Key(g) => {
                let width = self.width() - 2.0;
                let rect = Rect::from_min_size(
                    pos2(left_center.x, left_center.y - CHIP_HEIGHT / 2.0),
                    vec2(width, CHIP_HEIGHT),
                );
                painter.rect_filled(
                    rect.translate(vec2(0.0, 1.5)),
                    CornerRadius::same(RADIUS_BUTTON),
                    palette.border,
                );
                painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), palette.keycap);
                painter.galley(rect.center() - g.size() / 2.0, Arc::clone(g), palette.text);
            }
            Self::Sep(g) => {
                let pos = pos2(left_center.x + 3.0, left_center.y - g.size().y / 2.0);
                painter.galley(pos, Arc::clone(g), palette.weak);
            }
            Self::Gap => {}
        }
    }
}

fn chips(ui: &Ui, tokens: &[KeyToken], palette: &Palette) -> Vec<Chip> {
    let font = FontId::proportional(CHIP_TEXT);
    tokens
        .iter()
        .map(|token| match token {
            KeyToken::Key(text) => Chip::Key(galley(ui, keycap_text(text, &font, palette))),
            KeyToken::Plus => separator(ui, "+", palette),
            KeyToken::Or => separator(ui, "/", palette),
            KeyToken::Range => separator(ui, "…", palette),
            KeyToken::Then => Chip::Gap,
        })
        .collect()
}

fn keycap_text(text: &str, font: &FontId, palette: &Palette) -> RichText {
    let glyph = match text {
        "Left" => Some(ICON_KEYBOARD_ARROW_LEFT),
        "Right" => Some(ICON_KEYBOARD_ARROW_RIGHT),
        "Up" => Some(ICON_KEYBOARD_ARROW_UP),
        "Down" => Some(ICON_KEYBOARD_ARROW_DOWN),
        "Enter" => Some(ICON_KEYBOARD_RETURN),
        _ => None,
    };
    glyph.map_or_else(
        || RichText::new(text).font(font.clone()).color(palette.text),
        |g| icon(g).size(CHIP_TEXT + 3.0).color(palette.text),
    )
}

fn page_buttons(ui: &mut Ui, palette: &Palette, rect: Rect, pages: usize, page: &mut usize) {
    let total = PAGE_BUTTON * pages as f32 + 8.0 * (pages as f32 - 1.0);
    let mut x = rect.center().x - total / 2.0;
    for idx in 0..pages {
        let button = Rect::from_center_size(
            pos2(x + PAGE_BUTTON / 2.0, rect.center().y),
            vec2(PAGE_BUTTON, PAGE_BUTTON),
        );
        let response = ui
            .interact(button, Id::unique(("shortcut-page", idx)), Sense::click())
            .on_hover_text(format!("Page {}", idx + 1));
        let active = idx == *page;
        let fill = if active {
            ACCENT
        } else if response.hovered() {
            palette.hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .circle_filled(button.center(), PAGE_BUTTON / 2.0, fill);
        let text_color = if active { ON_ACCENT } else { palette.text };
        ui.painter().text(
            button.center(),
            Align2::CENTER_CENTER,
            (idx + 1).to_string(),
            FontId::proportional(13.0),
            text_color,
        );
        if response.clicked() {
            *page = idx;
        }
        x += PAGE_BUTTON + 8.0;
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
