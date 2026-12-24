use std::sync::Arc;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, AppState};
use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{Align2, Color32, FontId, Galley, Margin, Rect, Sense, Stroke, TextStyle, Ui, pos2, vec2};

use super::completion;
use crate::theme;
use crate::view::{self, CliView};

const PLACEHOLDER: &str = "Type a command — ls, cd, cp, mv, rm, grep, open …";
const MARGIN: Margin = Margin::symmetric(12, 8);
const HINT_GAP: f32 = 16.0;
const MAX_FRACTION: f32 = 0.4;
const IDLE_HINTS: [(&str, &str); 2] = [(":", "focus"), ("?", "help")];
const ACTIVE_HINTS: [(&str, &str); 2] = [("Tab", "accept"), ("Esc", "cancel")];

pub struct CliLayout {
    active: bool,
    text: Arc<Galley>,
    hints: Option<Arc<Galley>>,
    cursor: Option<CCursor>,
    height: f32,
}

pub fn layout(ui: &Ui, state: &AppState, width: f32, max_height: f32, idle: bool) -> CliLayout {
    let font = mono(ui);
    let text_width = (width - MARGIN.sum().x).max(40.0);
    let cli_view = if idle {
        CliView::Idle
    } else {
        view::cli_view(state)
    };
    let (active, text, hints, cursor) = match cli_view {
        CliView::Idle => {
            let hints = hints_galley(ui, &IDLE_HINTS);
            let wrap = (text_width - hints.size().x - HINT_GAP).max(40.0);
            let mut job = prompt_job(':', ui.visuals().weak_text_color(), &font);
            job.append(
                PLACEHOLDER,
                0.0,
                TextFormat::simple(font, ui.visuals().weak_text_color()),
            );
            job.wrap.max_width = wrap;
            job.wrap.max_rows = 1;
            (false, ui.fonts_mut(|f| f.layout_job(job)), Some(hints), None)
        }
        CliView::Error {
            before,
            marked,
            after,
        } => {
            let color = ui.visuals().text_color();
            let error = ui.visuals().error_fg_color;
            let mut job = prompt_job(':', error, &font);
            job.append(&before, 0.0, TextFormat::simple(font.clone(), color));
            let mut mark = TextFormat::simple(font.clone(), error);
            mark.underline = Stroke::new(2.0, error);
            mark.background = error.gamma_multiply(0.18);
            job.append(if marked.is_empty() { " " } else { &marked }, 0.0, mark);
            job.append(&after, 0.0, TextFormat::simple(font, color));
            job.wrap.max_width = text_width;
            (false, ui.fonts_mut(|f| f.layout_job(job)), None, None)
        }
        CliView::Active {
            prompt,
            before,
            ghost,
            after,
        } => {
            let color = ui.visuals().text_color();
            let hints = completion::visible(state).map(|_| hints_galley(ui, &ACTIVE_HINTS));
            let wrap = hints.as_ref().map_or(text_width, |hints| {
                (text_width - hints.size().x - HINT_GAP).max(40.0)
            });
            let mut job = prompt_job(prompt, theme::ACCENT, &font);
            job.append(&before, 0.0, TextFormat::simple(font.clone(), color));
            if !ghost.is_empty() {
                job.append(
                    &ghost,
                    0.0,
                    TextFormat::simple(font.clone(), ui.visuals().weak_text_color()),
                );
            }
            job.append(&after, 0.0, TextFormat::simple(font, color));
            job.wrap.max_width = wrap;
            let cursor = CCursor::new(2 + before.chars().count());
            (true, ui.fonts_mut(|f| f.layout_job(job)), hints, Some(cursor))
        }
    };
    let cap = (max_height * MAX_FRACTION).max(theme::CLI_HEIGHT);
    let height = (text.size().y + MARGIN.sum().y).clamp(theme::CLI_HEIGHT, cap);
    CliLayout {
        active,
        text,
        hints,
        cursor,
        height,
    }
}

impl CliLayout {
    pub const fn height(&self) -> f32 {
        self.height
    }
}

pub const fn margin() -> Margin {
    MARGIN
}

pub fn show(ui: &mut Ui, layout: &CliLayout, intents: &mut Vec<AppEvent>) {
    let inner = ui.max_rect();
    let panel = inner + MARGIN;
    let response = ui.interact(panel, ui.make_persistent_id("cli-panel"), Sense::click());
    if response.clicked() && !layout.active {
        intents.push(AppEvent::Action(Action::FocusCliCommand));
    }
    let painter = ui.painter().with_clip_rect(panel);
    if layout.active {
        painter.hline(
            panel.x_range(),
            panel.top() + 0.75,
            Stroke::new(1.5, theme::ACCENT),
        );
    }
    let size = layout.text.size();
    let top = if size.y < inner.height() {
        inner.center().y - size.y / 2.0
    } else {
        inner.top()
    };
    let origin = pos2(inner.left(), top);
    let text_color = ui.visuals().text_color();
    painter.galley(origin, Arc::clone(&layout.text), text_color);
    if let Some(cursor) = layout.cursor {
        let caret = layout.text.pos_from_cursor(cursor).translate(origin.to_vec2());
        painter.rect_filled(
            Rect::from_min_size(caret.min, vec2(2.0, caret.height())),
            0.0,
            text_color,
        );
    }
    if let Some(hints) = &layout.hints {
        let row = layout.text.rows.first().map_or(size.y, |r| r.height());
        let anchor = pos2(inner.right(), top + row / 2.0);
        let rect = Align2::RIGHT_CENTER.anchor_size(anchor, hints.size());
        painter.galley(rect.min, Arc::clone(hints), text_color);
    }
}

fn mono(ui: &Ui) -> FontId {
    let base = TextStyle::Monospace.resolve(ui.style());
    FontId::monospace(base.size + 1.0)
}

fn prompt_job(prompt: char, color: Color32, font: &FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        &format!("{prompt} "),
        0.0,
        TextFormat::simple(font.clone(), color),
    );
    job
}

fn hints_galley(ui: &Ui, pairs: &[(&str, &str)]) -> Arc<Galley> {
    let font = TextStyle::Body.resolve(ui.style());
    let strong = ui.visuals().strong_text_color();
    let weak = ui.visuals().weak_text_color();
    let mut job = LayoutJob::default();
    for (idx, (key, desc)) in pairs.iter().enumerate() {
        if idx > 0 {
            job.append(" · ", 0.0, TextFormat::simple(font.clone(), weak));
        }
        job.append(key, 0.0, TextFormat::simple(font.clone(), strong));
        job.append(&format!(" {desc}"), 0.0, TextFormat::simple(font.clone(), weak));
    }
    ui.fonts_mut(|f| f.layout_job(job))
}
