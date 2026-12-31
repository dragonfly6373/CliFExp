use std::io::{self, Write as _};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use clifexp_core::event::AppEvent;
use clifexp_core::runtime::EffectRuntime;
use clifexp_core::state::{self, Action, AppState, Effect, FileClipboardOp};
use clifexp_platform::bookmarks::{BookmarkError, BookmarkStore, OsKind};
use clifexp_platform::config::{LoadOutcome, SettingEdit, SettingValue, write_settings};
use clifexp_platform::dirs::default_bookmarks_path;
use clifexp_platform::vfs::VfsRegistry;
use crossbeam_channel::Receiver;
use egui::{Context, ThemePreference, ViewportCommand};
use time::UtcOffset;

use crate::bridge::RepaintBridge;
use crate::input::{self, KeyTranslator};
use crate::os::OsServices;
use crate::places::{self, KnownDirs};
use crate::shell::{self, FreshEdit};
use crate::timers;
use crate::ui::{self, BookmarkPrompt, DesktopRequest, DrawCtx, UiState};
use crate::view;

type PortalProbe = (Result<(), &'static str>, Result<(), &'static str>);

pub struct CliFExpApp {
    state: AppState,
    rx: Receiver<AppEvent>,
    runtime: Option<EffectRuntime>,
    bridge: Option<RepaintBridge<AppEvent>>,
    os: OsServices,
    probe_rx: Option<Receiver<PortalProbe>>,
    keys: KeyTranslator,
    key_events: Vec<AppEvent>,
    ui_state: UiState,
    last_tick: Instant,
    title: String,
    close_sent: bool,
    zoom: u16,
    theme: ThemePreference,
    window_size: Option<[u32; 2]>,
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

        let zoom = state.config.file.ui.zoom;
        ctx.set_zoom_factor(zoom_factor(zoom));
        let theme = crate::theme::preference(state.config.file.ui.appearance, crate::theme::env_theme());
        ctx.set_theme(theme);

        let (app_tx, rx) = crossbeam_channel::unbounded();
        let waker = ctx.clone();
        let bridge = RepaintBridge::spawn(app_tx, move || waker.request_repaint())?;

        let clear_tx = bridge.sender().clone();
        let os = OsServices::system_with_clipboard_clear(Some(Arc::new(move || {
            let _ = clear_tx.send(AppEvent::FileClipboardCleared);
        })));
        let mut runtime = EffectRuntime::with_print_service(
            &Arc::new(VfsRegistry::with_local()),
            bridge.sender(),
            Arc::clone(&os.print),
        )?;

        let bookmarks_path = default_bookmarks_path();
        let bookmarks_store = match bookmarks_path.as_deref().map(BookmarkStore::load) {
            Some(Ok(store)) => store,
            Some(Err(error)) => {
                state.report_bookmarks_error(error.to_string());
                BookmarkStore::default()
            }
            None => BookmarkStore::default(),
        };
        state.bookmarks =
            bookmarks_store.resolved_entries(OsKind::current(), state.config.home_dir.as_deref());
        state.bookmarks_path = bookmarks_path;

        let (probe_tx, probe_rx) = crossbeam_channel::bounded(1);
        let probe_open = Arc::clone(&os.open_with);
        let probe_wall = Arc::clone(&os.wallpaper);
        let probe_ctx = ctx.clone();
        let _ = thread::Builder::new()
            .name("os-portal-probe".to_owned())
            .spawn(move || {
                let result = (probe_open.availability(), probe_wall.availability());
                let _ = probe_tx.send(result);
                probe_ctx.request_repaint();
            });

        let initial_cwd = state.explorer.cwd.clone();
        state.explorer.pending_git_refresh = true;
        runtime.dispatch(state.explorer.request_load(initial_cwd, None));
        runtime.dispatch(Effect::ProbePrintService);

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
            os,
            probe_rx: Some(probe_rx),
            keys: KeyTranslator::default(),
            key_events: Vec::new(),
            ui_state,
            last_tick: Instant::now(),
            title: String::new(),
            close_sent: false,
            zoom,
            theme,
            window_size: None,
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
            if let Effect::SetWallpaper(path) = effect {
                self.spawn_set_wallpaper(path);
            } else if let Some(runtime) = self.runtime.as_mut() {
                runtime.dispatch(effect);
            }
        }
    }

    fn drain(&mut self) {
        if let Some(rx) = &self.probe_rx
            && let Ok((open_with, wallpaper)) = rx.try_recv()
        {
            self.ui_state.open_with_available = open_with;
            self.ui_state.wallpaper_available = wallpaper;
            self.probe_rx = None;
        }
        for event in std::mem::take(&mut self.key_events) {
            self.apply_key(event);
        }
        while let Ok(event) = self.rx.try_recv() {
            self.apply(event);
        }
        self.sync_print_dialog();
        self.sync_clipboard_requests();
    }

    fn sync_print_dialog(&mut self) {
        match (&self.state.print_dialog, &self.ui_state.print_dialog) {
            (Some(dialog), None) => {
                self.ui_state.print_dialog = Some(dialog.clone());
            }
            (Some(dialog), Some(current)) if current.path != dialog.path => {
                self.ui_state.print_dialog = Some(dialog.clone());
            }
            (None, Some(_)) => {
                self.ui_state.print_dialog = None;
            }
            _ => {}
        }
    }

    fn sync_clipboard_requests(&mut self) {
        if let Some(update) = self.state.pending_file_clipboard.take() {
            let backend = Arc::clone(&self.os.clipboard);
            let tx = self.bridge.as_ref().map(|b| b.sender().clone());
            let _ = thread::Builder::new()
                .name("os-clipboard-write".to_owned())
                .spawn(move || {
                    if let Err(err) = backend.write(update.as_ref())
                        && let Some(tx) = tx
                    {
                        let _ = tx.send(AppEvent::StatusError(format!("clipboard: {err}")));
                    }
                });
        }
        if self.state.pending_paste_request {
            self.state.pending_paste_request = false;
            let backend = Arc::clone(&self.os.clipboard);
            let fallback = self.state.file_clipboard.clone();
            let Some(tx) = self.bridge.as_ref().map(|b| b.sender().clone()) else {
                return;
            };
            let _ = thread::Builder::new()
                .name("os-clipboard-read".to_owned())
                .spawn(move || match backend.read() {
                    Ok(Some(clip)) => {
                        let _ = tx.send(AppEvent::PasteFiles {
                            op: clip.op,
                            paths: clip.paths,
                        });
                    }
                    Ok(None) => {
                        let _ = tx.send(AppEvent::PasteFiles {
                            op: FileClipboardOp::Copy,
                            paths: Vec::new(),
                        });
                    }
                    Err(err) => {
                        if let Some(clip) = fallback {
                            let _ = tx.send(AppEvent::PasteFiles {
                                op: clip.op,
                                paths: clip.paths,
                            });
                        } else {
                            let _ = tx.send(AppEvent::StatusError(format!("clipboard: {err}")));
                        }
                    }
                });
        }
    }

    fn handle_desktop_requests(&mut self, requests: Vec<DesktopRequest>) {
        for req in requests {
            match req {
                DesktopRequest::OpenWith(path) => self.spawn_open_with(path),
                DesktopRequest::SetWallpaper(path) => {
                    if self.os.wallpaper.needs_confirm() {
                        self.apply(AppEvent::ConfirmWallpaper(path));
                    } else {
                        self.spawn_set_wallpaper(path);
                    }
                }
                DesktopRequest::AddBookmark { path, name } => self.add_bookmark(path, name),
                DesktopRequest::RenameBookmark { old_name, new_name } => {
                    self.rename_bookmark(&old_name, &new_name);
                }
                DesktopRequest::RemoveBookmark(name) => self.remove_bookmark(&name),
            }
        }
    }

    fn spawn_open_with(&self, path: PathBuf) {
        let backend = Arc::clone(&self.os.open_with);
        let Some(tx) = self.bridge.as_ref().map(|b| b.sender().clone()) else {
            return;
        };
        let _ = thread::Builder::new()
            .name("os-open-with".to_owned())
            .spawn(move || {
                if let Err(err) = backend.open_with(&path) {
                    let _ = tx.send(AppEvent::StatusError(err));
                }
            });
    }

    fn spawn_set_wallpaper(&self, path: PathBuf) {
        let backend = Arc::clone(&self.os.wallpaper);
        let Some(tx) = self.bridge.as_ref().map(|b| b.sender().clone()) else {
            return;
        };
        let _ = thread::Builder::new()
            .name("os-set-wallpaper".to_owned())
            .spawn(move || {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                match backend.set_wallpaper(&path) {
                    Ok(()) => {
                        let _ = tx.send(AppEvent::StatusInfo(format!("Background set to {name}")));
                    }
                    Err(err) => {
                        let _ = tx.send(AppEvent::StatusError(err));
                    }
                }
            });
    }

    fn change_bookmarks<F>(&mut self, change: F, info: String) -> Result<(), BookmarkError>
    where
        F: FnOnce(&mut BookmarkStore) -> Result<(), BookmarkError>,
    {
        let Some(path) = self.state.bookmarks_path.clone() else {
            self.apply(AppEvent::StatusError(
                "bookmarks.toml path unavailable".to_owned(),
            ));
            return Ok(());
        };
        let store = BookmarkStore::update_file(&path, change)?;
        let resolved = store.resolved_entries(OsKind::current(), self.state.config.home_dir.as_deref());
        self.apply(AppEvent::BookmarksLoaded(resolved));
        self.apply(AppEvent::StatusInfo(info));
        Ok(())
    }

    fn add_bookmark(&mut self, path: PathBuf, name: Option<String>) {
        let candidate = name.unwrap_or_else(|| BookmarkStore::suggest_name(&path));
        let result = self.change_bookmarks(
            |store| store.add(&candidate, &path),
            format!("Bookmarked as '{candidate}'"),
        );
        match result {
            Ok(()) => {}
            Err(BookmarkError::AlreadyExists(_)) => {
                self.ui_state.bookmark_dialog = Some(BookmarkPrompt::add_clash(path, &candidate));
            }
            Err(err) => self.apply(AppEvent::StatusError(err.to_string())),
        }
    }

    fn rename_bookmark(&mut self, old_name: &str, new_name: &str) {
        let result = self.change_bookmarks(
            |store| store.rename(old_name, new_name),
            format!("Renamed bookmark to '{new_name}'"),
        );
        match result {
            Ok(()) => {}
            Err(BookmarkError::AlreadyExists(_)) => {
                let mut prompt = BookmarkPrompt::rename(old_name.to_owned());
                prompt.name = new_name.to_owned();
                prompt.error = Some(format!(
                    "bookmark '{new_name}' already exists — choose another name"
                ));
                self.ui_state.bookmark_dialog = Some(prompt);
            }
            Err(err) => self.apply(AppEvent::StatusError(err.to_string())),
        }
    }

    fn remove_bookmark(&mut self, name: &str) {
        let result = self.change_bookmarks(
            |store| {
                if store.remove(name) {
                    Ok(())
                } else {
                    Err(BookmarkError::NotFound(name.to_owned()))
                }
            },
            format!("Removed bookmark '{name}'"),
        );
        match result {
            Ok(()) | Err(BookmarkError::NotFound(_)) => {}
            Err(err) => self.apply(AppEvent::StatusError(err.to_string())),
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
        self.sync_zoom(ctx);
        self.sync_theme(ctx);
        if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
            let zoom = ctx.zoom_factor();
            self.window_size = Some([
                window_points(rect.width() * zoom),
                window_points(rect.height() * zoom),
            ]);
        }
        let title = format!("{} — clifexp", view::folder_title(&self.state.explorer.cwd.path));
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn sync_theme(&mut self, ctx: &Context) {
        let wanted =
            crate::theme::preference(self.state.config.file.ui.appearance, crate::theme::env_theme());
        if wanted != self.theme {
            self.theme = wanted;
            ctx.set_theme(wanted);
        }
    }

    fn sync_zoom(&mut self, ctx: &Context) {
        let shown = zoom_percent(ctx.zoom_factor());
        if shown != self.zoom {
            self.zoom = shown;
            self.apply(AppEvent::ZoomChanged(shown));
        }
        let wanted = self.state.config.file.ui.zoom;
        if wanted != self.zoom {
            self.zoom = wanted;
            ctx.set_zoom_factor(zoom_factor(wanted));
        }
    }

    fn save_window_size(&self) {
        let ui = &self.state.config.file.ui;
        let (true, Some([width, height]), Some(path)) = (
            ui.remember_window_size,
            self.window_size,
            self.state.config_path.as_deref(),
        ) else {
            return;
        };
        let edit = SettingEdit::new("ui", "window_size", SettingValue::Pair(width, height));
        if let Err(err) = write_settings(path, &[edit]) {
            let _ = writeln!(io::stderr(), "clifexp: cannot save the window size: {err}");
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
        keys.passthrough = self.ui_state.egui_owns_keys()
            || self.state.print_dialog.is_some()
            || egui::Popup::is_any_open(ctx);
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
        let mut desktop_requests = Vec::new();
        let mut cells = None;
        self.ui_state.sync_location(&self.state);
        let width = ui.ctx().content_rect().width();
        let mut draw = DrawCtx {
            state: &self.state,
            ui_state: &mut self.ui_state,
            intents: &mut intents,
            desktop_requests: &mut desktop_requests,
        };
        for shortcut in std::mem::take(&mut self.keys.shell) {
            ui::shell_shortcut(shortcut, &mut draw, width);
        }
        ui::draw(ui, &mut draw, &mut cells);
        ui::doc_window::show_all(
            ui.ctx(),
            &self.state,
            &mut self.ui_state.doc_windows,
            &mut intents,
        );
        ui::image_window::show_all(
            ui.ctx(),
            &self.state,
            &mut self.ui_state.image_windows,
            &mut intents,
        );
        if let Some(size) = cells
            && size != self.state.viewport_size
        {
            intents.insert(0, AppEvent::Resize(size.0, size.1));
        }
        let had_requests = !desktop_requests.is_empty();
        if !intents.is_empty() {
            for event in intents {
                self.apply(event);
            }
            self.sync_print_dialog();
            self.sync_window(ui.ctx());
            ui.ctx().request_repaint();
        }
        if had_requests {
            self.handle_desktop_requests(desktop_requests);
            ui.ctx().request_repaint();
        }
        self.sync_clipboard_requests();
        if let Some(text) = self.state.clipboard.take() {
            ui.ctx().copy_text(text);
        }
        self.state.dirty = false;
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_window_size();
        self.shutdown();
    }
}

impl Drop for CliFExpApp {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn zoom_factor(percent: u16) -> f32 {
    f32::from(percent) / 100.0
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn zoom_percent(factor: f32) -> u16 {
    (factor * 100.0).round().clamp(1.0, f32::from(u16::MAX)) as u16
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn window_points(side: f32) -> u32 {
    side.round().clamp(1.0, 16_384.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_percent_and_factor_round_trip() {
        for percent in [50, 90, 100, 110, 300] {
            assert_eq!(zoom_percent(zoom_factor(percent)), percent);
        }
        assert_eq!(zoom_percent(1.1000001), 110);
        assert_eq!(window_points(1279.6), 1280);
    }
}
