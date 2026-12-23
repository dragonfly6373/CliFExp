mod central;
mod cli;
mod header;
mod sidebar;
mod status;
mod tabbar;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{AppState, Overlay};
use egui::{Frame, Id, Margin, Modal, Panel, Ui};

use crate::places::Places;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
}

#[derive(Debug, Default)]
pub struct UiState {
    pub view_mode: ViewMode,
    pub places: Places,
}

pub struct DrawCtx<'a> {
    pub state: &'a AppState,
    pub ui_state: &'a mut UiState,
    pub intents: &'a mut Vec<AppEvent>,
}

pub fn draw(ui: &mut Ui, ctx: &mut DrawCtx<'_>, viewport_cells: &mut Option<(u16, u16)>) {
    let bar = Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 4));
    Panel::top("header")
        .exact_size(theme::HEADER_HEIGHT)
        .frame(bar)
        .show(ui, |ui| header::show(ui, ctx));
    Panel::top("tabs")
        .exact_size(theme::TAB_BAR_HEIGHT)
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 0)))
        .show(ui, |ui| tabbar::show(ui, ctx.state, ctx.intents));
    Panel::bottom("cli")
        .exact_size(theme::CLI_HEIGHT)
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 4)))
        .show(ui, |ui| cli::show(ui, ctx.state, ctx.intents));
    Panel::bottom("status")
        .exact_size(theme::STATUS_HEIGHT)
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 2)))
        .show(ui, |ui| status::show(ui, ctx.state));
    Panel::left("places")
        .resizable(true)
        .default_size(theme::SIDEBAR_WIDTH)
        .min_size(140.0)
        .max_size(360.0)
        .show(ui, |ui| {
            sidebar::show(ui, ctx.state, &ctx.ui_state.places, ctx.intents);
        });
    egui::CentralPanel::default().show(ui, |ui| {
        *viewport_cells = Some(central::show(ui, ctx.state, ctx.ui_state.view_mode));
    });
    confirm(ui, ctx.state, ctx.intents);
}

fn confirm(ui: &Ui, state: &AppState, intents: &mut Vec<AppEvent>) {
    let Overlay::Confirm(confirm) = &state.overlay else {
        return;
    };
    let _ = Modal::new(Id::unique("confirm")).show(ui.ctx(), |ui| {
        ui.set_min_width(280.0);
        ui.label(&confirm.prompt);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Yes (y)").clicked() {
                intents.push(char_key('y'));
            }
            if ui.button("No (n)").clicked() {
                intents.push(char_key('n'));
            }
        });
    });
}

fn char_key(ch: char) -> AppEvent {
    use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
    AppEvent::Key(KeyInput::new(KeyCode::Char(ch), KeyModifiers::NONE))
}
