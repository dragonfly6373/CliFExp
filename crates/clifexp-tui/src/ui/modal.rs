use std::path::Path;

use clifexp_core::state::{AppState, ImageModalState, Overlay};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

use crate::image::{ImageView, Protocol};
use crate::ui::Theme;

pub const MIN_WIDTH: u16 = 20;
pub const MIN_HEIGHT: u16 = 8;

const SPINNER_UTF8: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_ASCII: [&str; 4] = ["|", "/", "-", "\\"];

#[must_use]
pub fn outer_area(state: &AppState, modal: &ImageModalState, frame_area: Rect, viewport: Rect) -> Rect {
    if modal.fullscreen {
        return frame_area;
    }
    let percent = u16::from(state.config.file.image.modal_percent.clamp(10, 100));
    let width = (viewport.width * percent / 100)
        .max(MIN_WIDTH)
        .min(viewport.width);
    let height = (viewport.height * percent / 100)
        .max(MIN_HEIGHT)
        .min(viewport.height);
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(viewport);
    let [area] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(row);
    area
}

#[must_use]
pub fn inner_area(outer: Rect) -> Rect {
    Block::bordered().inner(outer)
}

pub fn render(
    state: &AppState,
    frame: &mut Frame<'_>,
    frame_area: Rect,
    viewport: Rect,
    theme: &Theme,
    images: &mut ImageView,
) {
    let Overlay::Image(modal) = &state.overlay else {
        return;
    };
    let outer = outer_area(state, modal, frame_area, viewport);
    if outer.width < 3 || outer.height < 3 {
        return;
    }
    let block = Block::bordered()
        .border_type(if theme.ascii {
            BorderType::Plain
        } else {
            BorderType::Rounded
        })
        .border_style(theme.modal_border)
        .title(Line::from(format!(" {} ", file_name(modal))).style(theme.modal_title))
        .title_bottom(Line::from(footer(modal)).alignment(Alignment::Center));
    let inner = block.inner(outer);
    frame.render_widget(Clear, outer);
    frame.render_widget(block, outer);

    if images.support.protocol == Protocol::None {
        message(
            frame,
            inner,
            "image preview is off (image.protocol = none)",
            theme.modal_hint,
        );
    } else if let Some(err) = &modal.error {
        message(frame, inner, err, theme.msg_error);
    } else if let Some(image) = &modal.decoded {
        if images.support.picker.is_some() {
            images.render(modal, image, inner, frame.buffer_mut());
        } else {
            message(
                frame,
                inner,
                "ascii image rendering is not available yet",
                theme.modal_hint,
            );
        }
    } else {
        let spinner = if theme.ascii {
            SPINNER_ASCII[usize::from(state.status.spinner_tick) % SPINNER_ASCII.len()]
        } else {
            SPINNER_UTF8[usize::from(state.status.spinner_tick) % SPINNER_UTF8.len()]
        };
        message(frame, inner, &format!("{spinner} Loading…"), theme.modal_hint);
    }
}

fn message(frame: &mut Frame<'_>, inner: Rect, text: &str, style: ratatui::style::Style) {
    let [row] = Layout::vertical([Constraint::Length(1)])
        .flex(Flex::Center)
        .areas(inner);
    frame.render_widget(
        Paragraph::new(Line::styled(text.to_owned(), style))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        row,
    );
}

fn file_name(modal: &ImageModalState) -> String {
    modal
        .current_path()
        .and_then(Path::file_name)
        .map_or_else(|| "image".to_owned(), |n| n.to_string_lossy().into_owned())
}

fn footer(modal: &ImageModalState) -> String {
    format!(
        " < Prev (h/p)   {}/{}   Next (l/n) > ",
        modal.index + 1,
        modal.gallery.len()
    )
}
