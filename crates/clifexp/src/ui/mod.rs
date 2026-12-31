mod central;
mod cli;
mod completion;
mod dialogs;
mod doc_viewer;
pub mod doc_window;
mod explorer;
mod header;
mod image_modal;
pub mod image_window;
mod output_panel;
pub mod pdf_page_view;
mod preview;
mod search;
mod settings_page;
mod shortcuts;
mod sidebar;
mod status;
mod tabbar;

use std::path::PathBuf;

use clifexp_core::event::AppEvent;
use clifexp_core::state::{
    Action, AppState, ConfirmAction, KeyContext, Overlay, PrintDialogState, ShortcutRow, ShortcutScope,
    shortcut_catalogue,
};
use egui::{Align2, Frame, Id, Margin, Modal, Panel, PointerButton, Ui};
use time::UtcOffset;

use crate::explorer::FileKinds;
use crate::input::ShellShortcut;
use crate::places::Places;
use crate::shell::{self, Sidebar};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopRequest {
    OpenWith(PathBuf),
    SetWallpaper(PathBuf),
    AddBookmark { path: PathBuf, name: Option<String> },
    RenameBookmark { old_name: String, new_name: String },
    RemoveBookmark(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarkPromptMode {
    Add { path: PathBuf },
    Rename { old_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkPrompt {
    pub mode: BookmarkPromptMode,
    pub name: String,
    pub error: Option<String>,
    pub focused: bool,
}

impl BookmarkPrompt {
    #[must_use]
    pub fn add_clash(path: PathBuf, clash_name: &str) -> Self {
        Self {
            mode: BookmarkPromptMode::Add { path },
            name: clash_name.to_owned(),
            error: Some(format!(
                "bookmark '{clash_name}' already exists — choose another name"
            )),
            focused: false,
        }
    }

    #[must_use]
    pub fn rename(old_name: String) -> Self {
        Self {
            name: old_name.clone(),
            mode: BookmarkPromptMode::Rename { old_name },
            error: None,
            focused: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFolderPrompt {
    pub parent: PathBuf,
    pub name: String,
    pub error: Option<&'static str>,
    pub focused: bool,
}

impl NewFolderPrompt {
    pub const fn new(parent: PathBuf) -> Self {
        Self {
            parent,
            name: String::new(),
            error: None,
            focused: false,
        }
    }
}

#[derive(Debug)]
pub struct UiState {
    pub view_mode: ViewMode,
    pub places: Places,
    pub kinds: FileKinds,
    pub list: explorer::ListScroll,
    pub utc_offset: UtcOffset,
    pub textures: image_modal::ImageTextures,
    pub sidebar: Sidebar,
    pub location_editing: bool,
    pub location_fresh: bool,
    pub new_folder: Option<NewFolderPrompt>,
    pub bookmark_dialog: Option<BookmarkPrompt>,
    pub print_dialog: Option<PrintDialogState>,
    pub search_home_open: bool,
    pub search_home_query: String,
    pub search_home_request_focus: bool,
    pub search_home_has_focus: bool,
    pub open_with_available: Result<(), &'static str>,
    pub wallpaper_available: Result<(), &'static str>,
    pub about_open: bool,
    pub shortcuts: Option<shortcuts::ShortcutsDialog>,
    pub shortcut_rows: Vec<ShortcutRow>,
    pub doc_windows: doc_window::DocWindowsUi,
    pub image_windows: image_window::ImageWindowsUi,
    pub preview_cols: Option<usize>,
    pub preview_pixel_width: Option<u32>,
    pub preview_texture_side: Option<u32>,
    pub preview_pdf_texture: pdf_page_view::PreviewPdfTexture,
    pub panel_rows: Option<usize>,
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
            sidebar: Sidebar::default(),
            location_editing: false,
            location_fresh: false,
            new_folder: None,
            bookmark_dialog: None,
            print_dialog: None,
            search_home_open: false,
            search_home_query: String::new(),
            search_home_request_focus: false,
            search_home_has_focus: false,
            open_with_available: Ok(()),
            wallpaper_available: Ok(()),
            about_open: false,
            shortcuts: None,
            shortcut_rows: desktop_shortcuts(),
            doc_windows: doc_window::DocWindowsUi::default(),
            image_windows: image_window::ImageWindowsUi::default(),
            preview_cols: None,
            preview_pixel_width: None,
            preview_texture_side: None,
            preview_pdf_texture: pdf_page_view::PreviewPdfTexture::default(),
            panel_rows: None,
        }
    }
}

#[must_use]
pub fn desktop_shortcuts() -> Vec<ShortcutRow> {
    shortcut_catalogue()
        .into_iter()
        .filter(|row| row.scope != ShortcutScope::Keymap(KeyContext::DocumentTab))
        .collect()
}

impl UiState {
    pub const fn egui_owns_keys(&self) -> bool {
        self.new_folder.is_some()
            || self.bookmark_dialog.is_some()
            || self.print_dialog.is_some()
            || self.search_home_has_focus
            || self.about_open
            || self.shortcuts.is_some()
    }

    pub fn open_search_home(&mut self, width: f32) {
        if !self.sidebar.visible(width) {
            self.sidebar.toggle(width);
        }
        self.search_home_open = true;
        self.search_home_request_focus = true;
        self.search_home_has_focus = true;
    }

    pub fn close_search_home(&mut self) {
        self.search_home_open = false;
        self.search_home_request_focus = false;
        self.search_home_has_focus = false;
        self.search_home_query.clear();
    }

    pub fn sync_location(&mut self, state: &AppState) {
        if !shell::location_editing(state, self.location_editing) {
            self.location_editing = false;
            self.location_fresh = false;
        }
    }
}

pub struct DrawCtx<'a> {
    pub state: &'a AppState,
    pub ui_state: &'a mut UiState,
    pub intents: &'a mut Vec<AppEvent>,
    pub desktop_requests: &'a mut Vec<DesktopRequest>,
}

impl DrawCtx<'_> {
    pub fn start_location_edit(&mut self) {
        if !self.state.tabs.is_explorer_active() || !matches!(self.state.overlay, Overlay::None) {
            return;
        }
        self.intents.push(AppEvent::Action(Action::FocusCliCommand));
        self.intents.push(AppEvent::Paste(shell::location_prefill(
            &self.state.explorer.cwd.path,
        )));
        self.ui_state.location_editing = true;
        self.ui_state.location_fresh = true;
    }

    pub fn open_shortcuts(&mut self) {
        self.ui_state.shortcuts = Some(shortcuts::ShortcutsDialog::default());
    }

    pub fn open_new_folder(&mut self, parent: PathBuf) {
        self.ui_state.new_folder = Some(NewFolderPrompt::new(parent));
    }
}

pub fn shell_shortcut(shortcut: ShellShortcut, ctx: &mut DrawCtx<'_>, width: f32) {
    if !matches!(ctx.state.overlay, Overlay::None) {
        return;
    }
    let cwd = ctx.state.explorer.cwd.path.clone();
    match shortcut {
        ShellShortcut::EditLocation => ctx.start_location_edit(),
        ShellShortcut::ToggleSidebar => ctx.ui_state.sidebar.toggle(width),
        ShellShortcut::NewFolder => {
            if ctx.state.tabs.is_explorer_active() {
                ctx.open_new_folder(cwd);
            }
        }
        ShellShortcut::Shortcuts => ctx.open_shortcuts(),
        ShellShortcut::Settings => ctx.intents.push(AppEvent::Action(Action::OpenSettings)),
        ShellShortcut::SearchHome => ctx.ui_state.open_search_home(width),
        ShellShortcut::Properties => {
            if ctx.state.tabs.is_explorer_active() {
                ctx.intents.push(AppEvent::ShowProperties(cwd));
            }
        }
    }
}

pub fn draw(ui: &mut Ui, ctx: &mut DrawCtx<'_>, viewport_cells: &mut Option<(u16, u16)>) {
    let palette = theme::palette(ui.visuals());
    let width = ui.ctx().content_rect().width();
    let sidebar_visible = ctx.ui_state.sidebar.visible(width);
    let decorations = ctx.state.config.file.ui.client_decorations;
    Panel::bottom("status")
        .exact_size(theme::STATUS_HEIGHT)
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 2)))
        .show(ui, |ui| status::show(ui, ctx.state));
    if sidebar_visible {
        Panel::left("places")
            .resizable(true)
            .default_size(theme::SIDEBAR_WIDTH)
            .min_size(160.0)
            .max_size(360.0)
            .frame(
                Frame::side_top_panel(ui.style())
                    .fill(palette.sidebar)
                    .inner_margin(Margin {
                        left: 8,
                        right: 8,
                        top: 0,
                        bottom: 4,
                    }),
            )
            .show(ui, |ui| sidebar::show(ui, ctx, decorations));
    }
    let bar = Frame::side_top_panel(ui.style())
        .fill(palette.header)
        .inner_margin(Margin::symmetric(8, 4));
    let pill = Panel::top("header")
        .exact_size(theme::HEADER_HEIGHT)
        .frame(bar)
        .show(ui, |ui| header::show(ui, ctx, sidebar_visible, decorations))
        .inner;
    if shell::search_visible(ctx.state) {
        Panel::top("search")
            .exact_size(theme::SEARCH_BAR_HEIGHT)
            .frame(Frame::side_top_panel(ui.style()).fill(palette.window))
            .show(ui, |ui| search::show(ui, ctx));
    }
    if shell::tab_bar_visible(ctx.state.config.file.ui.tab_bar, ctx.state.tabs.len()) {
        Panel::top("tabs")
            .exact_size(theme::TAB_BAR_HEIGHT)
            .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 0)))
            .show(ui, |ui| tabbar::show(ui, ctx.state, ctx.intents));
    }
    let free = ui.available_rect_before_wrap();
    let idle = shell::cli_bar_hidden(ctx.state, ctx.ui_state.location_editing);
    let cli_layout = cli::layout(ui, ctx.state, free.width(), free.height(), idle);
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
    if shell::location_editing(ctx.state, ctx.ui_state.location_editing) {
        completion::show(
            ui,
            ctx.state,
            egui::pos2(pill.left(), pill.bottom() + 4.0),
            Align2::LEFT_TOP,
            pill.width(),
            ctx.intents,
        );
    } else {
        let left = f32::from(cli::margin().left);
        completion::show(
            ui,
            ctx.state,
            egui::pos2(cli_rect.left() + left, cli_rect.top() - 4.0),
            Align2::LEFT_BOTTOM,
            cli_rect.width() - left * 2.0,
            ctx.intents,
        );
    }
    let panel = output_panel::show(ui, ctx);
    let central = egui::CentralPanel::default()
        .frame(Frame::central_panel(ui.style()).fill(palette.view))
        .show(ui, |ui| {
            *viewport_cells = Some(central::show(ui, ctx));
        })
        .response
        .rect;
    output_panel::unfocus_on_outside_click(ui, ctx.state, panel, ctx.intents);
    image_modal::show(ui, ctx, central);
    pointer_history(ui, ctx);
    confirm(ui, ctx.state, ctx.intents);
    dialogs::new_folder(ui, ctx);
    dialogs::bookmark(ui, ctx);
    dialogs::print(ui, ctx);
    dialogs::about(ui, ctx);
    shortcuts::show(ui, ctx);
    if decorations {
        header::resize_edges(ui);
    }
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
