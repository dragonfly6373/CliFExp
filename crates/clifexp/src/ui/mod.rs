mod central;
mod cli;
mod completion;
mod explorer;
mod header;
mod image_modal;
mod preview;
mod sidebar;
mod status;
mod tabbar;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{Action, AppState, ConfirmAction, Overlay};
use egui::{Frame, Id, Margin, Modal, Panel, PointerButton, Ui};
use time::UtcOffset;

use crate::explorer::FileKinds;
use crate::places::Places;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
}

#[derive(Debug)]
pub struct UiState {
    pub view_mode: ViewMode,
    pub places: Places,
    pub kinds: FileKinds,
    pub list: explorer::ListScroll,
    pub utc_offset: UtcOffset,
    pub textures: image_modal::ImageTextures,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            view_mode: ViewMode::default(),
            places: Places::default(),
            kinds: FileKinds::default(),
            list: explorer::ListScroll::default(),
            utc_offset: UtcOffset::UTC,
            textures: image_modal::ImageTextures::default(),
        }
    }
}

pub struct DrawCtx<'a> {
    pub state: &'a AppState,
    pub ui_state: &'a mut UiState,
    pub intents: &'a mut Vec<AppEvent>,
}

pub fn draw(ui: &mut Ui, ctx: &mut DrawCtx<'_>, viewport_cells: &mut Option<(u16, u16)>) {
    Panel::bottom("status")
        .exact_size(theme::STATUS_HEIGHT)
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 2)))
        .show(ui, |ui| status::show(ui, ctx.state));
    Panel::left("places")
        .resizable(true)
        .default_size(theme::SIDEBAR_WIDTH)
        .min_size(140.0)
        .max_size(360.0)
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin {
            left: 8,
            right: 8,
            top: 0,
            bottom: 4,
        }))
        .show(ui, |ui| sidebar::show(ui, ctx));
    let bar = Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 4));
    Panel::top("header")
        .exact_size(theme::HEADER_HEIGHT)
        .frame(bar)
        .show(ui, |ui| header::show(ui, ctx));
    Panel::top("tabs")
        .exact_size(theme::TAB_BAR_HEIGHT)
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 0)))
        .show(ui, |ui| tabbar::show(ui, ctx.state, ctx.intents));
    let free = ui.available_rect_before_wrap();
    let cli_layout = cli::layout(ui, ctx.state, free.width(), free.height());
    let cli_rect = Panel::bottom("cli")
        .exact_size(cli_layout.height())
        .frame(
            Frame::side_top_panel(ui.style())
                .fill(ui.visuals().extreme_bg_color)
                .inner_margin(cli::margin()),
        )
        .show(ui, |ui| cli::show(ui, &cli_layout, ctx.intents))
        .response
        .rect;
    let left = f32::from(cli::margin().left);
    completion::show(
        ui,
        ctx.state,
        egui::pos2(cli_rect.left() + left, cli_rect.top() - 4.0),
        cli_rect.width() - left * 2.0,
        ctx.intents,
    );
    let central = egui::CentralPanel::default()
        .show(ui, |ui| {
            *viewport_cells = Some(central::show(ui, ctx));
        })
        .response
        .rect;
    image_modal::show(ui, ctx, central);
    pointer_history(ui, ctx);
    confirm(ui, ctx.state, ctx.intents);
}

fn pointer_history(ui: &Ui, ctx: &mut DrawCtx<'_>) {
    if !matches!(ctx.state.overlay, Overlay::None) {
        return;
    }
    let (back, forward) = ui.input(|i| {
        (
            i.pointer.button_pressed(PointerButton::Extra1),
            i.pointer.button_pressed(PointerButton::Extra2),
        )
    });
    if back {
        ctx.intents.push(AppEvent::Action(Action::HistoryBack));
    }
    if forward {
        ctx.intents.push(AppEvent::Action(Action::HistoryForward));
    }
}

fn confirm(ui: &Ui, state: &AppState, intents: &mut Vec<AppEvent>) {
    let Overlay::Confirm(confirm) = &state.overlay else {
        return;
    };
    let _ = Modal::new(Id::unique("confirm")).show(ui.ctx(), |ui| {
        ui.set_min_width(280.0);
        ui.label(&confirm.prompt);
        ui.add_space(8.0);
        let allow_all = matches!(confirm.action, ConfirmAction::Command { allow_all: true, .. });
        ui.horizontal(|ui| {
            if ui.button("Yes (y)").clicked() {
                intents.push(char_key('y'));
            }
            if ui.button("No (n)").clicked() {
                intents.push(char_key('n'));
            }
            if allow_all {
                if ui.button("All (a)").clicked() {
                    intents.push(char_key('a'));
                }
                if ui.button("Cancel (Esc)").clicked() {
                    intents.push(char_key('c'));
                }
            }
        });
    });
}

fn char_key(ch: char) -> AppEvent {
    use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
    AppEvent::Key(KeyInput::new(KeyCode::Char(ch), KeyModifiers::NONE))
}
