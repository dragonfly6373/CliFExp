use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use clifexp_core::event::AppEvent;
use clifexp_core::runtime::EffectRuntime;
use clifexp_core::state::{self, Action, AppState, Effect};
use clifexp_platform::config::LoadOutcome;
use clifexp_platform::vfs::VfsRegistry;
use crossbeam_channel::Receiver;
use egui::{Context, ViewportCommand};
use time::UtcOffset;

use crate::bridge::RepaintBridge;
use crate::input::{self, KeyTranslator};
use crate::places::{self, KnownDirs};
use crate::shell::{self, FreshEdit};
use crate::timers;
use crate::ui::{self, DrawCtx, UiState};
use crate::view;

pub const WINDOWS_PENDING: &str = "document windows are not available yet";

pub struct CliFExpApp {
    state: AppState,
    rx: Receiver<AppEvent>,
    runtime: Option<EffectRuntime>,
    bridge: Option<RepaintBridge<AppEvent>>,
    keys: KeyTranslator,
    key_events: Vec<AppEvent>,
    ui_state: UiState,
    last_tick: Instant,
    title: String,
    close_sent: bool,
}

impl CliFExpApp {
    pub fn new(
        ctx: &Context,
        start_dir: PathBuf,
        loaded_config: LoadOutcome,
        home_dir: Option<PathBuf>,
        utc_offset: UtcOffset,
    ) -> io::Result<Self> {
        crate::theme::apply(ctx);
        let mut state = AppState::new(start_dir);
        state.apply_loaded_config(loaded_config);
        state.config.home_dir = home_dir;
        state.config.utc_offset_secs = i64::from(utc_offset.whole_seconds());
        state.explorer.child_counts_enabled = true;
        state.image_thumbnails = true;
        state.windows_supported = true;

        let (app_tx, rx) = crossbeam_channel::unbounded();
        let waker = ctx.clone();
        let bridge = RepaintBridge::spawn(app_tx, move || waker.request_repaint())?;
        let mut runtime = EffectRuntime::new(&Arc::new(VfsRegistry::with_local()), bridge.sender())?;

        let initial_cwd = state.explorer.cwd.clone();
        state.explorer.pending_git_refresh = true;
        runtime.dispatch(state.explorer.request_load(initial_cwd, None));

        let ui_state = UiState {
            places: places::build(&KnownDirs::detect(state.config.home_dir.as_deref())),
            utc_offset,
            ..UiState::default()
        };
        Ok(Self {
            state,
            rx,
            runtime: Some(runtime),
            bridge: Some(bridge),
            keys: KeyTranslator::default(),
            key_events: Vec::new(),
            ui_state,
            last_tick: Instant::now(),
            title: String::new(),
            close_sent: false,
        })
    }

    fn apply(&mut self, event: AppEvent) {
        let effects = state::update(&mut self.state, event);
        self.dispatch(effects);
    }

    fn apply_key(&mut self, event: AppEvent) {
        if !self.ui_state.location_fresh {
            self.apply(event);
            return;
        }
        match shell::fresh_edit(&event) {
            FreshEdit::Replace => {
                self.ui_state.location_fresh = false;
                for event in shell::replace_location(event) {
                    self.apply(event);
                }
            }
            FreshEdit::Keep => {
                self.ui_state.location_fresh = false;
                self.apply(event);
            }
            FreshEdit::Ignore => self.apply(event),
        }
        self.ui_state.sync_location(&self.state);
    }

    fn dispatch(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            if let Effect::OpenDocWindow { path, .. } = &effect {
                self.state
                    .set_info(format!("{}: {WINDOWS_PENDING}", path.path.display()));
                self.state.dirty = true;
            } else if let Some(runtime) = self.runtime.as_mut() {
                runtime.dispatch(effect);
            }
        }
    }

    fn drain(&mut self) {
        for event in std::mem::take(&mut self.key_events) {
            self.apply_key(event);
        }
        while let Ok(event) = self.rx.try_recv() {
            self.apply(event);
        }
    }

    fn run_timers(&mut self, ctx: &Context) {
        let now = Instant::now();
        if timers::next_wake(&self.state, self.last_tick).is_some_and(|due| due <= now) {
            self.last_tick = now;
            self.apply(AppEvent::Tick);
        }
        if let Some(due) = timers::next_wake(&self.state, self.last_tick) {
            ctx.request_repaint_after(timers::wait_for(due, Instant::now()));
        }
    }

    fn sync_window(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.state.should_quit {
            self.apply(AppEvent::Action(Action::Quit));
            if !self.state.should_quit {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        if self.state.should_quit && !self.close_sent {
            self.close_sent = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let title = format!("{} — clifexp", view::folder_title(&self.state.explorer.cwd.path));
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn shutdown(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown();
        }
        drop(self.bridge.take());
    }
}

impl eframe::App for CliFExpApp {
    fn raw_input_hook(&mut self, ctx: &Context, raw_input: &mut egui::RawInput) {
        let keys = &mut self.keys;
        keys.passthrough = self.ui_state.egui_owns_keys() || egui::Popup::is_any_open(ctx);
        let out = &mut self.key_events;
        raw_input.events.retain(|event| !keys.translate(event, out));
        if raw_input.events.iter().any(input::is_zoom_event) {
            ctx.request_repaint();
        }
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.drain();
        self.run_timers(ctx);
        self.sync_window(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let mut intents = Vec::new();
        let mut cells = None;
        self.ui_state.sync_location(&self.state);
        let width = ui.ctx().content_rect().width();
        let mut draw = DrawCtx {
            state: &self.state,
            ui_state: &mut self.ui_state,
            intents: &mut intents,
        };
        for shortcut in std::mem::take(&mut self.keys.shell) {
            ui::shell_shortcut(shortcut, &mut draw, width);
        }
        ui::draw(ui, &mut draw, &mut cells);
        if let Some(size) = cells
            && size != self.state.viewport_size
        {
            intents.insert(0, AppEvent::Resize(size.0, size.1));
        }
        if !intents.is_empty() {
            for event in intents {
                self.apply(event);
            }
            self.sync_window(ui.ctx());
            ui.ctx().request_repaint();
        }
        self.state.dirty = false;
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}

impl Drop for CliFExpApp {
    fn drop(&mut self) {
        self.shutdown();
    }
}
