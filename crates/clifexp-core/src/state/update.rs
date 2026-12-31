use std::path::{Path, PathBuf};

use crate::input::{KeyCode, KeyInput, KeyKind, KeyModifiers};
use clifexp_platform::config::SortBy;
use clifexp_platform::listing::is_dir_like;
use clifexp_platform::meta::{Entry, EntryKind, format_size};
use clifexp_platform::path::normalize_user_path;
use clifexp_platform::print::{
    NO_PRINT_SERVICE, PrintBackendKind, PrintError, PrintJobOptions, PrintOutcome, PrinterList,
};
use clifexp_platform::vfs::VPath;
use clifexp_render::classify::{OpenTarget, check_image_size_guard, classify_by_extension};
use clifexp_render::pdf::MAX_RASTER_DIM;

use crate::event::{AppEvent, Effect, OpenAs};
use crate::preview::PreviewContent;
use clifexp_engine::exec::Choice;
use clifexp_engine::syntax::quote;

use crate::state::command_flow;
use crate::state::completion;
use crate::state::doc_hosts::{self, page_step, scroll_active_doc};
use crate::state::doc_view::DocView;
use crate::state::doc_windows::DocHost;
use crate::state::history::NavMove;
use crate::state::image_hosts::{
    self, cycle_image, explorer_images, listing_generation, prefetch_neighbors, request_image,
    request_thumbnails, rotate_image, select_image, set_image_zoom, step_image_zoom,
};
use crate::state::image_windows::{ImageHost, WINDOWS_DESKTOP_ONLY};
use crate::state::keymap::{
    Action, KeyContext, PENDING_KEY_TIMEOUT, PendingKey, is_chord_prefix, lookup_chord, lookup_key,
};
use crate::state::output_links;
use crate::state::output_panel;
use crate::state::settings;
use crate::state::types::{
    AppState, CliMode, ConfirmAction, ConfirmState, ExplorerState, FileClipboard, FileClipboardOp, Focus,
    ImageModalState, MessageLevel, Overlay, PREVIEW_DEBOUNCE, PreviewPin, PrintDialogState, RunningCommand,
    SEARCH_HOME_MAX_RESULTS, TabId, TabKind,
};
use crate::state::ui_commands;

/// Pure state transition function: consumes an `AppEvent`, mutates `AppState`, and returns `Effect`s.
pub fn update(state: &mut AppState, event: AppEvent) -> Vec<Effect> {
    let held_before = doc_hosts::held_pdf_bitmaps(state);
    let mut effects = update_event(state, event);
    effects.extend(sync_image_gallery(state));
    if !held_before.is_empty()
        && !effects
            .iter()
            .any(|effect| matches!(effect, Effect::TrimPdfCache))
    {
        let held_after = doc_hosts::held_pdf_bitmaps(state);
        if held_before
            .iter()
            .any(|ptr| held_after.binary_search(ptr).is_err())
        {
            effects.push(Effect::TrimPdfCache);
        }
    }
    effects
}

fn update_event(state: &mut AppState, event: AppEvent) -> Vec<Effect> {
    match event {
        AppEvent::Key(key) => handle_key(state, key),
        AppEvent::Resize(width, height) => {
            state.viewport_size = (width, height);
            doc_hosts::request_tab_resizes(state);
            let rows = ExplorerState::visible_rows(state.view_size());
            state.explorer.ensure_cursor_visible(rows);
            schedule_preview(state, false);
            doc_hosts::refresh_peek_width(state);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::Paste(text) => {
            if let Focus::Cli(mode) = state.focus {
                state.cli.paste(&text);
                state.dirty = true;
                if mode == CliMode::Filter {
                    return apply_cli_filter(state);
                }
                return completion::refresh(state, false);
            } else if explorer_file_list_focused(state) {
                state.pending_paste_request = true;
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::Tick => handle_tick(state),
        AppEvent::QuitSignal => {
            state.should_quit = true;
            vec![Effect::Quit]
        }
        AppEvent::InputError(msg) => {
            state.fatal_error = Some(msg);
            state.should_quit = true;
            Vec::new()
        }
        AppEvent::WorkerError { message } => {
            state.status.set_error(message);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::DirLoaded { req, path, result } => {
            let visible_rows = ExplorerState::visible_rows(state.view_size());
            let dir_req = state.explorer.dir_req;
            let mut effects = Vec::new();
            let applied = dir_req.accept(req, result, |res| match res {
                Ok(entries) => {
                    let same_dir = state.explorer.cwd == path;
                    let target_name = state.explorer.pending_select.take();
                    let force_git = std::mem::take(&mut state.explorer.pending_git_refresh);
                    let prev_cursor = state.explorer.cursor;
                    if same_dir {
                        state.explorer.history.cancel_pending();
                    } else {
                        let left = state.explorer.cwd.clone();
                        state.explorer.history.commit(req, left);
                    }
                    state.explorer.cwd = path.clone();
                    state.explorer.entries = entries;
                    state.explorer.entries_gen = state.explorer.entries_gen.wrapping_add(1);
                    if same_dir {
                        state.explorer.recompute_filter();
                    } else {
                        state.explorer.clear_filter();
                        state.explorer.scroll = 0;
                        let same_repo = state.explorer.git.as_ref().is_some_and(|g| {
                            path.path.starts_with(&g.root)
                                || g.alias_root
                                    .as_ref()
                                    .is_some_and(|alias| path.path.starts_with(alias))
                        });
                        if !same_repo && state.explorer.git.take().is_some() {
                            state.explorer.git_gen = state.explorer.git_gen.wrapping_add(1);
                        }
                    }
                    let visible_len = state.explorer.visible_len();
                    if let Some(name) = target_name
                        && let Some(idx) = state.explorer.visible_position_by_name(&name)
                    {
                        state.explorer.cursor = idx;
                    } else if same_dir && visible_len > 0 {
                        state.explorer.cursor = prev_cursor.min(visible_len - 1);
                    } else {
                        state.explorer.cursor = 0;
                    }
                    if !same_dir {
                        state.explorer.child_counts.clear();
                    }
                    effects.push(state.explorer.request_git_load(path, force_git));
                    effects.extend(state.explorer.request_child_counts());
                }
                Err(err) => {
                    state.explorer.pending_select = None;
                    state.explorer.pending_git_refresh = false;
                    state.explorer.history.cancel_pending();
                    state.status.set_error(err);
                }
            });
            if applied {
                state.explorer.ensure_cursor_visible(visible_rows);
                schedule_preview(state, true);
                state.dirty = true;
            }
            effects
        }
        AppEvent::GitStatusLoaded { req, path, result } => {
            let git_req = state.explorer.git_req;
            let applied = git_req.accept(req, result, |res| {
                if state.explorer.cwd != path {
                    return;
                }
                match res {
                    Ok(status) => {
                        if state.explorer.git != status {
                            state.explorer.git = status;
                            state.explorer.git_gen = state.explorer.git_gen.wrapping_add(1);
                        }
                    }
                    Err(_) => {
                        if state.explorer.git.take().is_some() {
                            state.explorer.git_gen = state.explorer.git_gen.wrapping_add(1);
                        }
                    }
                }
            });
            if applied {
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::PreviewLoaded { req, path, result } => {
            let preview_req = state.explorer.preview.req;
            let applied = preview_req.accept(req, result, |res| {
                state.explorer.preview.loading = false;
                state.explorer.preview.path = Some(path);
                state.explorer.preview.content = Some(match res {
                    Ok(content) => content,
                    Err(err) => PreviewContent::Error(err),
                });
            });
            if applied {
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::OpenClassified {
            req,
            path,
            target,
            size,
            image_dimensions,
            how,
        } => {
            let open_req = state.explorer.open_req;
            let mut effects = Vec::new();
            let _ = open_req.accept(req, target, |resolved| {
                effects = dispatch_open_target(state, &path, resolved, size, image_dimensions, how);
            });
            effects
        }
        AppEvent::CompletionsListed { req, dir, result } => completion::listed(state, req, dir, result),
        AppEvent::AcceptCompletion(row) => completion::accept_row(state, row),
        AppEvent::OpenResolved {
            req,
            path,
            display,
            mode,
            resolved,
        } => {
            if !state.explorer.open_req.is_current(req) {
                return Vec::new();
            }
            ui_commands::open_resolved(state, &path, &display, mode, resolved)
        }
        AppEvent::ImageDecoded { host, req, result } => {
            image_hosts::image_decoded(state, host, req, result);
            Vec::new()
        }
        AppEvent::ImageViewport { width, height } => image_hosts::set_image_viewport(state, width, height),
        AppEvent::ThumbnailDecoded { host, path, result } => {
            image_hosts::thumbnail_decoded(state, host, path, result);
            Vec::new()
        }
        AppEvent::SelectImage(index) => select_image(state, ImageHost::Modal, index),
        AppEvent::ImageWindowFocused(id) => {
            image_hosts::window_focused(state, id);
            Vec::new()
        }
        AppEvent::ImageWindowClosed(id) => {
            image_hosts::window_closed(state, id);
            Vec::new()
        }
        AppEvent::ImageWindowKey { key, .. } if matches!(state.overlay, Overlay::Confirm(_)) => {
            handle_confirm_key(state, key)
        }
        AppEvent::ImageWindowKey { id, key } => image_hosts::window_key(state, id, key),
        AppEvent::ImageWindowAction { id, action } => image_hosts::window_action(state, id, action),
        AppEvent::ImageWindowViewport { id, width, height } => {
            image_hosts::window_viewport(state, id, width, height)
        }
        AppEvent::ImageWindowSelect { id, index } => select_image(state, ImageHost::Window(id), index),
        AppEvent::ImageWindowReveal(id) => image_hosts::window_reveal(state, id),
        AppEvent::Redraw => {
            state.dirty = true;
            Vec::new()
        }
        AppEvent::OpenTab { path, canonical } => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
            }
            let home = state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""));
            let canonical_path = canonical.unwrap_or_else(|| {
                normalize_user_path(&path.to_string_lossy(), &state.explorer.cwd.path, home)
            });
            doc_hosts::open_doc_tab(state, VPath::local(path), &canonical_path).1
        }
        AppEvent::DocRendered { host, req, result } => doc_hosts::doc_rendered(state, host, req, result),
        AppEvent::DocHighlighted { host, req, patch } => doc_hosts::doc_highlighted(state, host, req, &patch),
        AppEvent::PdfOpened { host, req, result } => doc_hosts::pdf_opened(state, host, req, result),
        AppEvent::PdfPageRendered {
            host,
            req,
            page,
            scale_milli,
            rotation,
            thumbnail,
            result,
        } => doc_hosts::pdf_page_rendered(
            state,
            host,
            req,
            doc_hosts::PdfPageDelivery {
                page,
                scale_milli,
                rotation,
                thumbnail,
                result,
            },
        ),
        AppEvent::DocWindowFocused(id) => {
            doc_hosts::window_focused(state, id);
            Vec::new()
        }
        AppEvent::DocWindowClosed(id) => {
            doc_hosts::window_closed(state, id);
            Vec::new()
        }
        AppEvent::DocWindowKey { key, .. } if matches!(state.overlay, Overlay::Confirm(_)) => {
            handle_confirm_key(state, key)
        }
        AppEvent::DocWindowKey { id, key } => doc_hosts::window_key(state, id, key),
        AppEvent::DocWindowResized { id, cols, rows } => {
            doc_hosts::window_resized(state, id, cols, rows);
            Vec::new()
        }
        AppEvent::PreviewResized { cols } => {
            if state.explorer.preview.cols != cols {
                state.explorer.preview.cols = cols;
                doc_hosts::refresh_peek_width(state);
            }
            Vec::new()
        }
        AppEvent::PreviewPixelWidth(width_px) => {
            let bucket = width_px.clamp(160, 2048).div_ceil(32) * 32;
            if state.explorer.preview.pixel_width != bucket {
                state.explorer.preview.pixel_width = bucket;
                if matches!(
                    state.explorer.preview.content,
                    Some(PreviewContent::PdfPage { .. })
                ) {
                    schedule_preview(state, true);
                }
            }
            Vec::new()
        }
        AppEvent::PreviewTextureLimit(side) => {
            let side = side.clamp(256, MAX_RASTER_DIM);
            if state.explorer.preview.max_texture_side != side {
                state.explorer.preview.max_texture_side = side;
                if matches!(
                    state.explorer.preview.content,
                    Some(PreviewContent::PdfPage { .. })
                ) {
                    schedule_preview(state, true);
                }
            }
            Vec::new()
        }
        AppEvent::SetDocView { host, mode } => {
            doc_hosts::set_view(state, host, doc_hosts::ViewRequest::Set(mode))
        }
        AppEvent::DocWindowScroll { id, lines } => {
            doc_hosts::window_scroll(state, id, lines);
            Vec::new()
        }
        AppEvent::DocWindowFind { id, query } => doc_hosts::window_find(state, id, &query),
        AppEvent::DocWindowAction { id, action } => doc_hosts::window_action(state, id, action),
        AppEvent::DocWindowReveal(id) => doc_hosts::window_reveal(state, id),
        AppEvent::DocWindowExport(id) => doc_hosts::export_text(state, Some(DocHost::Window(id)), None),
        AppEvent::DocWindowPdfViewport {
            id,
            width_centipt,
            height_centipt,
            pixels_per_point_milli,
            max_texture_side,
        } => doc_hosts::window_pdf_viewport(
            state,
            id,
            (width_centipt, height_centipt, pixels_per_point_milli),
            max_texture_side,
        ),
        AppEvent::DocTabPdfViewport {
            id,
            width_centipt,
            height_centipt,
            pixels_per_point_milli,
        } => doc_hosts::tab_pdf_viewport(state, id, width_centipt, height_centipt, pixels_per_point_milli),
        AppEvent::DocWindowPdfScroll { id, scroll_y_centipt } => {
            doc_hosts::window_pdf_scroll(state, id, scroll_y_centipt)
        }
        AppEvent::DocWindowPdfZoom { id, zoom } => doc_hosts::window_pdf_zoom(state, id, zoom),
        AppEvent::DocWindowPdfGoPage { id, page } => doc_hosts::window_pdf_go_page(state, id, page),
        AppEvent::DocWindowPdfContentsMode { id, mode } => {
            doc_hosts::window_pdf_contents_mode(state, id, mode)
        }
        AppEvent::DocWindowPdfThumbsVisible { id, start, end } => {
            doc_hosts::window_pdf_thumbs_visible(state, id, start, end)
        }
        AppEvent::OutputLineClicked { line, open } => output_links::click(state, line, open),
        AppEvent::OutputPanelClicked { line, open } => output_panel::click(state, line, open),
        AppEvent::OutputPanelResized(rows) => output_panel::set_height(state, rows),
        AppEvent::OutputPanelFocus(focused) => output_panel::set_focus(state, focused),
        AppEvent::OutputPanelClose => output_panel::close_now(state),
        AppEvent::UrlOpened { url, result } => {
            if let Err(err) = result {
                let message = format!("cannot open {url}: {err}");
                state.messages.push((MessageLevel::Error, message.clone()));
                state.status.set_error(message);
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::SetSetting { id, index } => settings::set(state, id, index),
        AppEvent::ZoomChanged(percent) => settings::zoom_changed(state, percent),
        AppEvent::SettingsSaved { path, result } => {
            settings::saved(state, &path, result);
            Vec::new()
        }
        AppEvent::Exported { path, result } => {
            match result {
                Ok(()) => state.set_info(format!("exported text to {}", path.path.display())),
                Err(message) => state.status.set_error(message),
            }
            state.dirty = true;
            Vec::new()
        }
        AppEvent::ExportExists { path, text } => {
            state.overlay = Overlay::Confirm(ConfirmState {
                prompt: format!("{} exists. Overwrite? (y/n)", path.path.display()),
                action: ConfirmAction::Export { path, text },
            });
            state.dirty = true;
            Vec::new()
        }
        AppEvent::CloseTab { id } => {
            if state.tabs.close_by_id(id) {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::ChildCountsLoaded { req, path, counts } => {
            let child_req = state.explorer.child_req;
            let applied = child_req.accept(req, counts, |counts| {
                if state.explorer.cwd == path {
                    state.explorer.child_counts = counts;
                }
            });
            if applied {
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::SelectRow(row) => {
            if select_row(state, row) {
                schedule_preview(state, false);
            }
            Vec::new()
        }
        AppEvent::OpenRow(row) => {
            if !state.tabs.is_explorer_active() || row >= state.explorer.visible_len() {
                return Vec::new();
            }
            let _ = select_row(state, row);
            dispatch_action(state, Action::OpenSelected)
        }
        AppEvent::SetSort { sort, reverse } => {
            if state.explorer.sort == sort && state.explorer.sort_reverse == reverse {
                return Vec::new();
            }
            state.explorer.sort = sort;
            state.explorer.sort_reverse = reverse;
            let selected = state.explorer.selected_name().map(ToOwned::to_owned);
            let path = state.explorer.cwd.clone();
            state.dirty = true;
            vec![state.explorer.request_load(path, selected)]
        }
        AppEvent::SetPreviewEnabled(enabled) => {
            if state.config.file.preview.enabled != enabled {
                state.config.file.preview.enabled = enabled;
                schedule_preview(state, true);
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::NewFolder { parent, name } => new_folder(state, &parent, &name),
        AppEvent::ShowProperties(path) => show_properties(state, path),
        AppEvent::Action(action) => dispatch_action(state, action),
        AppEvent::Navigate(path) => navigate_to(state, &path),
        AppEvent::SelectTab(id) => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            if state.tabs.select_by_id(id) {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::CommandDone { req, line, outcome } => command_flow::command_done(state, req, line, outcome),
        AppEvent::ConfirmRequest { req, request, reply } => {
            command_flow::confirm_request(state, req, request, reply);
            Vec::new()
        }
        AppEvent::ShowOutput { command, lines } => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
            }
            let _ = state.tabs.open_or_replace_output(command, lines);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::PasteFiles { op, paths } => paste_files(state, op, &paths),
        AppEvent::SearchHome { query } => start_search_home(state, &query),
        AppEvent::SearchHomeProgress {
            req,
            query,
            lines,
            links,
            done,
            capped,
            cancelled,
        } => search_home_progress(state, req, &query, lines, links, done, capped, cancelled),
        AppEvent::FileClipboardCleared => {
            if state.file_clipboard.take().is_some() {
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::RevealPath(path) => reveal_path(state, &path),
        AppEvent::BookmarksLoaded(bookmarks) => {
            state.bookmarks = bookmarks;
            state.dirty = true;
            Vec::new()
        }
        AppEvent::StatusInfo(message) => {
            state.set_info(message);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::StatusError(message) => {
            state.messages.push((MessageLevel::Error, message.clone()));
            state.status.set_error(message);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::ConfirmWallpaper(path) => {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            state.overlay = Overlay::Confirm(ConfirmState {
                prompt: format!("Set {name} as the desktop background? (y/n)"),
                action: ConfirmAction::Wallpaper { path },
            });
            state.dirty = true;
            Vec::new()
        }
        AppEvent::PrintAvailability(result) => {
            state.print_availability = Some(result);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::PrintFile(path) => start_print_path(state, path),
        AppEvent::PrintersListed { path, title, result } => printers_listed(state, path, title, result),
        AppEvent::SubmitCupsPrint { path, title, options } => {
            state.print_dialog = None;
            state.dirty = true;
            vec![Effect::PrintViaCups { path, title, options }]
        }
        AppEvent::ClosePrintDialog => {
            if state.print_dialog.take().is_some() {
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::PrintFinished {
            path,
            title,
            via_portal,
            result,
        } => print_finished(state, path, title, via_portal, result),
    }
}

fn handle_tick(state: &mut AppState) -> Vec<Effect> {
    let mut effects = doc_hosts::render_due_resizes(state);
    if state.status.active_jobs > 0 {
        state.status.spinner_tick = state.status.spinner_tick.wrapping_add(1);
        state.dirty = true;
    }
    if let Some(msg) = &state.status.message
        && let Some(expires_at) = msg.expires_at
        && state.clock.now() >= expires_at
    {
        state.status.message = None;
        state.dirty = true;
    }
    if let Some(pending) = state.pending_key
        && state.clock.now() >= pending.expires_at
    {
        state.pending_key = None;
    }
    if let Some(deadline) = state.explorer.preview.deadline
        && state.clock.now() >= deadline
    {
        state.explorer.preview.deadline = None;
        if let Some(path) = state.explorer.preview.pending_path.take()
            && state.is_preview_visible()
        {
            let req = state.explorer.preview.req.next();
            state.explorer.preview.loading = true;
            state.dirty = true;
            effects.push(Effect::LoadPreview {
                req,
                path,
                opts: state.explorer.list_options(),
                theme: state.config.file.ui.theme.clone(),
                width: state.preview_text_cols(),
                mode: state.explorer.preview.doc.mode,
                pdf_preview_px: state
                    .windows_supported
                    .then(|| state.explorer.preview.pixel_width.max(320)),
                pdf_max_side: state.explorer.preview.max_texture_side,
            });
        }
    }
    effects
}

/// Error shown when a New Folder name is empty, `.`/`..`, or contains a path separator.
pub const INVALID_FOLDER_NAME: &str = "invalid folder name";

/// Checks a New Folder name: not empty, not `.`/`..`, and without `/` or `\\`.
///
/// # Errors
/// Returns [`INVALID_FOLDER_NAME`] for a name that can't be created as one folder.
pub fn validate_folder_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(INVALID_FOLDER_NAME);
    }
    Ok(name)
}

fn new_folder(state: &mut AppState, parent: &Path, name: &str) -> Vec<Effect> {
    let name = match validate_folder_name(name) {
        Ok(name) => name,
        Err(message) => {
            state.status.set_error(message);
            state.dirty = true;
            return Vec::new();
        }
    };
    let target = if parent == state.explorer.cwd.path {
        PathBuf::from(name)
    } else {
        parent.join(name)
    };
    let line = format!("mkdir {}", quote(&target.to_string_lossy()));
    command_flow::start_command(state, line)
}

fn show_properties(state: &mut AppState, path: PathBuf) -> Vec<Effect> {
    state.config.file.preview.enabled = true;
    state.dirty = true;
    if !state.is_preview_visible() {
        state.set_warn("the window is too narrow for the preview pane");
        return Vec::new();
    }
    let anchor = state.explorer.selected_entry().map(|e| e.path.clone());
    let _ = state.explorer.preview.req.next();
    state.explorer.preview.loading = false;
    state.explorer.preview.pinned = Some(PreviewPin {
        path: path.clone(),
        anchor,
    });
    state.explorer.preview.pending_path = Some(VPath {
        backend: state.explorer.cwd.backend.clone(),
        path,
    });
    state.explorer.preview.deadline = Some(state.clock.now());
    Vec::new()
}

fn explorer_file_list_focused(state: &AppState) -> bool {
    state.windows_supported
        && state.focus == Focus::Viewport
        && state.tabs.is_explorer_active()
        && matches!(state.overlay, Overlay::None)
        && !output_panel::has_focus(state)
}

fn stage_clipboard(state: &mut AppState, op: FileClipboardOp) -> Vec<Effect> {
    let Some(entry) = state.explorer.selected_entry() else {
        state.set_info("nothing selected");
        state.dirty = true;
        return Vec::new();
    };
    let clip = FileClipboard {
        op,
        paths: vec![entry.path.clone()],
    };
    let count = clip.paths.len();
    let noun = if count == 1 { "item" } else { "items" };
    let verb = match op {
        FileClipboardOp::Copy => "copied",
        FileClipboardOp::Cut => "cut",
    };
    state.file_clipboard = Some(clip.clone());
    state.pending_file_clipboard = Some(Some(clip));
    state.set_info(format!("{count} {noun} {verb}"));
    state.dirty = true;
    Vec::new()
}

fn request_paste(state: &mut AppState) -> Vec<Effect> {
    if state.windows_supported {
        state.pending_paste_request = true;
        state.dirty = true;
        return Vec::new();
    }
    let Some(clip) = state.file_clipboard.clone() else {
        state.set_info("clipboard is empty");
        state.dirty = true;
        return Vec::new();
    };
    paste_files(state, clip.op, &clip.paths)
}

fn paste_files(state: &mut AppState, op: FileClipboardOp, paths: &[PathBuf]) -> Vec<Effect> {
    if paths.is_empty() {
        state.set_info("clipboard has no files");
        state.dirty = true;
        return Vec::new();
    }
    let cmd = match op {
        FileClipboardOp::Copy => "cp -r --",
        FileClipboardOp::Cut => "mv --",
    };
    let sources: Vec<String> = paths.iter().map(|p| quote(&p.to_string_lossy())).collect();
    let dest = quote(&state.explorer.cwd.path.to_string_lossy());
    let line = format!("{cmd} {} {dest}", sources.join(" "));
    if op == FileClipboardOp::Cut {
        state.file_clipboard = None;
        state.pending_file_clipboard = Some(None);
    }
    command_flow::start_command(state, line)
}

fn trash_selected(state: &mut AppState) -> Vec<Effect> {
    let Some(entry) = state.explorer.selected_entry() else {
        state.set_info("nothing selected");
        state.dirty = true;
        return Vec::new();
    };
    let path = quote(&entry.path.to_string_lossy());
    let line = if matches!(entry.kind, EntryKind::Dir) {
        format!("rm --trash -r -- {path}")
    } else {
        format!("rm --trash -- {path}")
    };
    command_flow::start_command(state, line)
}

fn is_pdf_path(path: &Path) -> bool {
    classify_by_extension(path) == Some(OpenTarget::Pdf)
}

fn print_error(state: &mut AppState, message: String) -> Vec<Effect> {
    state.messages.push((MessageLevel::Error, message.clone()));
    state.status.set_error(message);
    state.dirty = true;
    Vec::new()
}

pub(super) fn start_print_path(state: &mut AppState, path: PathBuf) -> Vec<Effect> {
    if !is_pdf_path(&path) {
        return print_error(state, "printing is available for PDF files".to_owned());
    }
    let title = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    if state.windows_supported {
        match &state.print_availability {
            Some(Err(reason)) => print_error(state, reason.clone()),
            Some(Ok(PrintBackendKind::Cups)) => vec![Effect::ListPrinters { path, title }],
            Some(Ok(PrintBackendKind::Portal)) | None => vec![Effect::PrintViaPortal { path, title }],
        }
    } else {
        match &state.print_availability {
            Some(Err(reason)) => print_error(state, reason.clone()),
            _ => vec![Effect::ListPrinters { path, title }],
        }
    }
}

fn print_current_target(state: &mut AppState) -> Vec<Effect> {
    if state.windows_supported {
        if state.tabs.is_explorer_active()
            && let Some(entry) = state.explorer.selected_entry()
            && !is_dir_like(entry.kind)
            && is_pdf_path(&entry.path)
        {
            return start_print_path(state, entry.path.clone());
        }
        if let Some(id) = state.windows.last_focused()
            && let Some(window) = state.windows.get(id)
            && is_pdf_path(&window.source.path)
        {
            return start_print_path(state, window.source.path.clone());
        }
        return print_error(state, "printing is available for PDF files".to_owned());
    }
    match &state.tabs.active_tab().kind {
        TabKind::Document(doc) => {
            if let Some(source) = &doc.source
                && is_pdf_path(&source.path)
            {
                return start_print_path(state, source.path.clone());
            }
            print_error(state, "printing is available for PDF files".to_owned())
        }
        TabKind::Explorer => {
            if let Some(entry) = state.explorer.selected_entry()
                && !is_dir_like(entry.kind)
                && is_pdf_path(&entry.path)
            {
                return start_print_path(state, entry.path.clone());
            }
            print_error(state, "printing is available for PDF files".to_owned())
        }
        TabKind::Output(_) | TabKind::Settings(_) => {
            print_error(state, "printing is available for PDF files".to_owned())
        }
    }
}

fn printers_listed(
    state: &mut AppState,
    path: PathBuf,
    title: String,
    result: Result<PrinterList, PrintError>,
) -> Vec<Effect> {
    let list = match result {
        Ok(list) => list,
        Err(PrintError::Unavailable(msg)) => {
            state.print_availability = Some(Err(msg.clone()));
            return print_error(state, msg);
        }
        Err(err) => return print_error(state, format!("print: {}", err.message())),
    };
    if list.printers.is_empty() {
        return print_error(state, "print: no printers configured".to_owned());
    }
    if state.windows_supported {
        state.print_dialog = Some(PrintDialogState {
            path,
            title,
            printers: list.printers,
            host: list.host,
            endpoint: list.endpoint,
            selected_printer: 0,
            copies: 1,
            page_range: String::new(),
            error: None,
        });
        state.dirty = true;
        return Vec::new();
    }
    let printer = list.printers[0].name.clone();
    let host = list.host;
    let endpoint = list.endpoint;
    state.overlay = Overlay::Confirm(ConfirmState {
        prompt: format!("Print {title} on {printer} ({host})? (y/n)"),
        action: ConfirmAction::Print {
            path,
            title,
            options: PrintJobOptions {
                endpoint,
                ..PrintJobOptions::single_copy(printer)
            },
            host,
        },
    });
    state.dirty = true;
    Vec::new()
}

fn print_finished(
    state: &mut AppState,
    path: PathBuf,
    title: String,
    via_portal: bool,
    result: Result<PrintOutcome, PrintError>,
) -> Vec<Effect> {
    match result {
        Ok(PrintOutcome::Cancelled) => Vec::new(),
        Ok(PrintOutcome::Submitted {
            printer,
            job_id,
            host,
        }) => {
            let msg = match (printer, job_id) {
                (Some(printer), Some(id)) => format!("Printed {title} on {printer} (job #{id})"),
                (Some(printer), None) => {
                    if let Some(host) = host
                        && !state.windows_supported
                    {
                        format!("Printed {title} on {printer} ({host})")
                    } else {
                        format!("Printed {title} on {printer}")
                    }
                }
                (None, _) => format!("Sent {title} to printer"),
            };
            state.set_info(msg);
            state.dirty = true;
            Vec::new()
        }
        Err(PrintError::PortalUnavailable(_)) if via_portal => {
            state.print_availability = Some(Ok(PrintBackendKind::Cups));
            state.dirty = true;
            vec![Effect::ListPrinters { path, title }]
        }
        Err(PrintError::Unavailable(msg)) => {
            let msg = if msg.is_empty() {
                NO_PRINT_SERVICE.to_owned()
            } else {
                msg
            };
            state.print_availability = Some(Err(msg.clone()));
            print_error(state, msg)
        }
        Err(err @ PrintError::Uncertain { .. }) => print_error(state, err.message().to_owned()),
        Err(err) => print_error(state, format!("print: {}", err.message())),
    }
}

fn start_search_home(state: &mut AppState, query: &str) -> Vec<Effect> {
    let query = query.trim();
    if query.is_empty() {
        state.set_info("enter a name to search in ~");
        state.dirty = true;
        return Vec::new();
    }
    let Some(home) = state.config.home_dir.clone() else {
        state.status.set_error("home directory is not available");
        state.dirty = true;
        return Vec::new();
    };
    let req = state.search_home_req.next();
    let command = format!(":search-home {query}");
    state
        .commands
        .running
        .retain(|run| !run.line.starts_with(":search-home "));
    state.commands.running.push(RunningCommand {
        req,
        line: command.clone(),
    });
    state.status.active_jobs = state.commands.running.len();
    output_panel::show_search_results(
        state,
        command,
        vec![format!("Searching ~ for \"{query}\"…")],
        Vec::new(),
        true,
    );
    state.dirty = true;
    vec![Effect::SearchHome {
        req,
        root: VPath::local(home),
        query: query.to_owned(),
        show_hidden: state.explorer.show_hidden,
        max_results: SEARCH_HOME_MAX_RESULTS,
    }]
}

#[allow(clippy::too_many_arguments)]
fn search_home_progress(
    state: &mut AppState,
    req: crate::state::req::ReqId,
    query: &str,
    mut lines: Vec<String>,
    links: Vec<clifexp_engine::exec::OutputLink>,
    done: bool,
    capped: bool,
    cancelled: bool,
) -> Vec<Effect> {
    if !state.search_home_req.is_current(req) {
        return Vec::new();
    }
    let command = format!(":search-home {query}");
    if done {
        state.commands.running.retain(|run| run.req != req);
        state.status.active_jobs = state.commands.running.len();
        if cancelled {
            if lines.is_empty() {
                lines.push("Search cancelled".to_owned());
            } else {
                lines.push("… search cancelled".to_owned());
            }
        } else if lines.is_empty() {
            lines.push(format!("No matches for \"{query}\" in ~"));
        } else if capped {
            lines.push(format!("… more results (capped at {SEARCH_HOME_MAX_RESULTS})"));
        }
    }
    output_panel::update_search_results(state, command, lines, links, !done);
    state.dirty = true;
    Vec::new()
}

pub(super) fn reveal_path(state: &mut AppState, path: &Path) -> Vec<Effect> {
    let parent = path.parent().unwrap_or(path);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let _ = state.tabs.select_number(1);
    if matches!(state.overlay, Overlay::Image(_)) {
        state.overlay = Overlay::None;
    }
    let target = VPath {
        backend: state.explorer.cwd.backend.clone(),
        path: parent.to_path_buf(),
    };
    state.explorer.clear_filter();
    state.dirty = true;
    if state.explorer.cwd == target
        && let Some(ref item) = name
        && let Some(row) = state.explorer.visible_position_by_name(item)
    {
        let _ = select_row(state, row);
        schedule_preview(state, false);
        return Vec::new();
    }
    vec![state.explorer.request_load(target, name)]
}

pub(super) fn schedule_preview(state: &mut AppState, force: bool) {
    if !state.is_preview_visible() {
        state.explorer.preview.pending_path = None;
        state.explorer.preview.deadline = None;
        return;
    }
    if let Some(pin) = &state.explorer.preview.pinned {
        let selected = state.explorer.selected_entry().map(|e| &e.path);
        if selected == pin.anchor.as_ref() {
            if force {
                let path = pin.path.clone();
                let _ = state.explorer.preview.req.next();
                state.explorer.preview.loading = false;
                state.explorer.preview.pending_path = Some(VPath {
                    backend: state.explorer.cwd.backend.clone(),
                    path,
                });
                state.explorer.preview.deadline = Some(state.clock.now() + PREVIEW_DEBOUNCE);
            }
            return;
        }
        state.explorer.preview.pinned = None;
    }
    let target = state.explorer.selected_entry().map(|e| VPath {
        backend: state.explorer.cwd.backend.clone(),
        path: e.path.clone(),
    });
    let Some(target) = target else {
        state.explorer.preview.clear();
        return;
    };
    if !force
        && state.explorer.preview.path.as_ref() == Some(&target)
        && state.explorer.preview.pending_path.as_ref() != Some(&target)
        && !state.explorer.preview.loading
    {
        state.explorer.preview.pending_path = None;
        state.explorer.preview.deadline = None;
        return;
    }
    if force || state.explorer.preview.path.as_ref() != Some(&target) {
        let _ = state.explorer.preview.req.next();
        state.explorer.preview.loading = false;
    }
    state.explorer.preview.pending_path = Some(target);
    state.explorer.preview.deadline = Some(state.clock.now() + PREVIEW_DEBOUNCE);
}

fn handle_key(state: &mut AppState, key: KeyInput) -> Vec<Effect> {
    if key.kind != KeyKind::Press {
        return Vec::new();
    }

    if let Some(pending) = state.pending_key
        && state.clock.now() >= pending.expires_at
    {
        state.pending_key = None;
    }

    if state
        .status
        .message
        .as_ref()
        .is_some_and(|m| m.level == MessageLevel::Error)
    {
        state.status.message = None;
        state.dirty = true;
    }

    if state.cli.error_caret.take().is_some() {
        state.dirty = true;
    }

    if matches!(state.overlay, Overlay::Confirm(_)) {
        state.pending_key = None;
        return handle_confirm_key(state, key);
    }

    if let Focus::Cli(mode) = state.focus {
        state.pending_key = None;
        return handle_cli_key(state, mode, key);
    }

    handle_viewport_key(state, key)
}

fn handle_confirm_key(state: &mut AppState, key: KeyInput) -> Vec<Effect> {
    let Overlay::Confirm(confirm) = &state.overlay else {
        return Vec::new();
    };
    let allow_all = matches!(confirm.action, ConfirmAction::Command { allow_all: true, .. });
    let choice = match key.code {
        KeyCode::Char('y' | 'Y') if no_ctrl_alt(key.modifiers) => Choice::Yes,
        KeyCode::Char('n' | 'N') if no_ctrl_alt(key.modifiers) => Choice::No,
        KeyCode::Char('a' | 'A') if allow_all && no_ctrl_alt(key.modifiers) => Choice::All,
        KeyCode::Char('c' | 'C') if allow_all && no_ctrl_alt(key.modifiers) => Choice::Cancel,
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Choice::Cancel,
        KeyCode::Esc if allow_all => Choice::Cancel,
        KeyCode::Esc => Choice::No,
        _ => return Vec::new(),
    };
    let Overlay::Confirm(confirm) = std::mem::take(&mut state.overlay) else {
        return Vec::new();
    };
    state.dirty = true;
    match confirm.action {
        ConfirmAction::Quit if choice == Choice::Yes => {
            state.should_quit = true;
            vec![Effect::CancelCommands, Effect::Quit]
        }
        ConfirmAction::Quit => Vec::new(),
        ConfirmAction::Export { path, text } if choice == Choice::Yes => vec![Effect::ExportText {
            path,
            text,
            overwrite: true,
        }],
        ConfirmAction::Export { .. } => {
            state.set_info("export cancelled");
            Vec::new()
        }
        ConfirmAction::Wallpaper { path } if choice == Choice::Yes => vec![Effect::SetWallpaper(path)],
        ConfirmAction::Wallpaper { .. } => Vec::new(),
        ConfirmAction::Print {
            path, title, options, ..
        } if choice == Choice::Yes => vec![Effect::PrintViaCups { path, title, options }],
        ConfirmAction::Print { .. } => {
            state.set_info("print cancelled");
            Vec::new()
        }
        action @ ConfirmAction::Command { .. } => command_flow::answer_confirm(action, choice),
    }
}

fn handle_cli_key(state: &mut AppState, mode: CliMode, key: KeyInput) -> Vec<Effect> {
    if mode != CliMode::Command {
        return edit_cli(state, mode, key);
    }
    if let Some(effects) = completion::handle_key(state, key) {
        return effects;
    }
    let before = (state.cli.buffer.clone(), state.cli.cursor);
    let mut effects = edit_cli(state, mode, key);
    if matches!(key.code, KeyCode::Up | KeyCode::Down) || state.focus != Focus::Cli(CliMode::Command) {
        state.cli.completion = None;
    } else if state.cli.buffer != before.0 || state.cli.cursor != before.1 {
        effects.extend(completion::refresh(state, false));
    }
    effects
}

fn edit_cli(state: &mut AppState, mode: CliMode, key: KeyInput) -> Vec<Effect> {
    let ctrl_only =
        key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);

    if ctrl_only {
        let mut edited = false;
        let moved = match key.code {
            KeyCode::Char('a' | 'A') => state.cli.move_home(),
            KeyCode::Char('e' | 'E') => state.cli.move_end(),
            KeyCode::Char('w' | 'W') => {
                edited = state.cli.kill_word_back();
                edited
            }
            KeyCode::Char('u' | 'U') => {
                edited = state.cli.kill_to_start();
                edited
            }
            KeyCode::Char('k' | 'K') => {
                edited = state.cli.kill_to_end();
                edited
            }
            _ => false,
        };
        if edited && mode == CliMode::Filter {
            let effects = apply_cli_filter(state);
            state.dirty = true;
            return effects;
        }
        if moved {
            state.dirty = true;
        }
        return Vec::new();
    }

    match key.code {
        KeyCode::Esc => {
            state.focus = Focus::Viewport;
            state.cli.clear();
            if mode == CliMode::Filter && doc_hosts::active_tab_search(state).is_some() {
                let _ = doc_hosts::clear_active_tab_search(state);
            } else if mode == CliMode::Filter {
                state.explorer.clear_filter();
                let rows = ExplorerState::visible_rows(state.view_size());
                state.explorer.ensure_cursor_visible(rows);
                schedule_preview(state, false);
            }
            state.dirty = true;
            Vec::new()
        }
        KeyCode::Enter => {
            state.focus = Focus::Viewport;
            state.dirty = true;
            match mode {
                CliMode::Filter => {
                    state.cli.clear();
                    doc_hosts::report_search(state);
                    Vec::new()
                }
                CliMode::Command => {
                    let raw = state.cli.buffer.clone();
                    let trimmed = raw.trim().to_owned();
                    state.cli.clear();
                    if trimmed.is_empty() {
                        return Vec::new();
                    }
                    let now = state.clock.now();
                    state.cli.push_history_at(trimmed.clone(), now);
                    ui_commands::dispatch(state, &trimmed)
                        .unwrap_or_else(|| command_flow::start_command(state, raw))
                }
            }
        }
        KeyCode::Left => {
            if state.cli.move_left() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Right => {
            if state.cli.move_right() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Home => {
            if state.cli.move_home() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::End => {
            if state.cli.move_end() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Up if mode == CliMode::Command => {
            if state.cli.history_prev() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Down if mode == CliMode::Command => {
            if state.cli.history_next() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Backspace => {
            if state.cli.backspace() {
                state.dirty = true;
                if mode == CliMode::Filter {
                    return apply_cli_filter(state);
                }
            }
            Vec::new()
        }
        KeyCode::Delete => {
            if state.cli.delete() {
                state.dirty = true;
                if mode == CliMode::Filter {
                    return apply_cli_filter(state);
                }
            }
            Vec::new()
        }
        KeyCode::Char(ch) if no_ctrl_alt(key.modifiers) => {
            state.cli.push_char(ch);
            state.dirty = true;
            if mode == CliMode::Filter {
                return apply_cli_filter(state);
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

pub(super) fn active_key_context(state: &AppState) -> KeyContext {
    if matches!(state.overlay, Overlay::Image(_)) {
        KeyContext::ImageModal
    } else if output_panel::has_focus(state) {
        KeyContext::OutputPanel
    } else {
        match state.tabs.active_tab().kind {
            TabKind::Explorer => KeyContext::Explorer,
            TabKind::Document(_) | TabKind::Output(_) => KeyContext::DocumentTab,
            TabKind::Settings(_) => KeyContext::Settings,
        }
    }
}

fn handle_viewport_key(state: &mut AppState, key: KeyInput) -> Vec<Effect> {
    let ctx = active_key_context(state);
    if ctx == KeyContext::DocumentTab
        && let Some(effects) = doc_hosts::toc_key(state, key)
    {
        return effects;
    }

    if let Some(pending) = state.pending_key.take() {
        if let KeyCode::Char(ch) = key.code
            && no_ctrl_alt(key.modifiers)
            && let Some(action) = lookup_chord(ctx, pending.prefix, ch)
        {
            return dispatch_action(state, action);
        }
        return Vec::new();
    }

    if let KeyCode::Char(ch) = key.code
        && no_ctrl_alt(key.modifiers)
        && is_chord_prefix(ctx, ch)
    {
        state.pending_key = Some(PendingKey {
            prefix: ch,
            expires_at: state.clock.now() + PENDING_KEY_TIMEOUT,
        });
        return Vec::new();
    }

    if explorer_file_list_focused(state) {
        if key.code == KeyCode::Delete && key.modifiers == KeyModifiers::NONE {
            return dispatch_action(state, Action::TrashSelected);
        }
        if key.code == KeyCode::Char('x')
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            return dispatch_action(state, Action::ClipboardCut);
        }
        if key.code == KeyCode::Char('v')
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            return dispatch_action(state, Action::ClipboardPaste);
        }
        if key.code == KeyCode::Char('p')
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            return dispatch_action(state, Action::PrintDocument);
        }
    }

    let Some(action) = lookup_key(ctx, key) else {
        return Vec::new();
    };
    dispatch_action(state, action)
}

pub(super) fn dispatch_action(state: &mut AppState, action: Action) -> Vec<Effect> {
    if let Some(effects) = output_panel::action(state, action) {
        return effects;
    }
    if let Some(effects) = output_links::cursor_action(state, action) {
        return effects;
    }
    if let Some(effects) = settings::cursor_action(state, action) {
        return effects;
    }
    match action {
        Action::OpenLink
        | Action::SettingNext
        | Action::SettingPrev
        | Action::TogglePanel
        | Action::ClosePanel
        | Action::CopyLine
        | Action::CopyOutput
        | Action::SelectLines
        | Action::OutputToTab
        | Action::RerunCommand
        | Action::PanelGrow
        | Action::PanelShrink
        | Action::OpenInBrowser => Vec::new(),
        Action::OpenSettings => settings::open(state),
        Action::FocusCliCommand => {
            enter_cli(state, CliMode::Command);
            Vec::new()
        }
        Action::FocusCliFilter => {
            enter_cli(state, CliMode::Filter);
            Vec::new()
        }
        Action::NextTab => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            if state.tabs.next() {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::PrevTab => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            if state.tabs.prev() {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::GoToTab(num) => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            if state.tabs.select_shortcut(num) {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CancelOrClearMessage => {
            if let Some(effects) = command_flow::cancel_commands(state) {
                return effects;
            }
            if explorer_file_list_focused(state) {
                return stage_clipboard(state, FileClipboardOp::Copy);
            }
            if state.status.message.take().is_some() {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::ClipboardCut => stage_clipboard(state, FileClipboardOp::Cut),
        Action::ClipboardCopy => stage_clipboard(state, FileClipboardOp::Copy),
        Action::ClipboardPaste => request_paste(state),
        Action::TrashSelected => trash_selected(state),
        Action::PrintDocument => print_current_target(state),
        Action::OpenHelp => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
            }
            doc_hosts::open_help(state, None);
            Vec::new()
        }
        Action::ImageNext => cycle_image(state, ImageHost::Modal, true),
        Action::ImagePrev => cycle_image(state, ImageHost::Modal, false),
        Action::ImageZoomIn => step_image_zoom(state, ImageHost::Modal, true),
        Action::ImageZoomOut => step_image_zoom(state, ImageHost::Modal, false),
        Action::ImageZoomFit => set_image_zoom(state, ImageHost::Modal, None),
        Action::ImageRotate => rotate_image(state, ImageHost::Modal),
        Action::ImageFullscreen => {
            image_hosts::toggle_fullscreen(state, ImageHost::Modal);
            Vec::new()
        }
        Action::ImagePopOut => image_hosts::pop_out(state),
        Action::OpenInWindow => open_selected_in_window(state),
        Action::CloseOverlay => {
            let viewed = match &state.overlay {
                Overlay::Image(modal) => modal.current_path().map(ToOwned::to_owned),
                _ => None,
            };
            state.overlay = Overlay::None;
            state.dirty = true;
            if let Some(path) = viewed
                && let Some(row) = visible_row_of(&state.explorer, &path)
                && select_row(state, row)
            {
                schedule_preview(state, false);
            }
            Vec::new()
        }
        Action::Quit => request_quit(state),
        Action::CloseTab => {
            if state.tabs.close_active() {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CursorDown => {
            let rows = ExplorerState::visible_rows(state.view_size());
            if state.explorer.move_cursor_down(1, rows) {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CursorUp => {
            let rows = ExplorerState::visible_rows(state.view_size());
            if state.explorer.move_cursor_up(1, rows) {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CursorFirst => {
            if state.explorer.move_cursor_first() {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CursorLast => {
            let rows = ExplorerState::visible_rows(state.view_size());
            if state.explorer.move_cursor_last(rows) {
                schedule_preview(state, false);
                state.dirty = true;
            }
            Vec::new()
        }
        Action::HalfPageDown => {
            if state.tabs.is_explorer_active() {
                let rows = ExplorerState::visible_rows(state.view_size());
                let step = (rows / 2).max(1);
                if state.explorer.move_cursor_down(step, rows) {
                    schedule_preview(state, false);
                    state.dirty = true;
                } else {
                    let _ =
                        scroll_active_doc(state, |view, rows| view.scroll_by(page_step(rows, true), rows));
                }
            } else if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::HalfPageDown);
            } else {
                let _ = scroll_active_doc(state, |view, rows| view.scroll_by(page_step(rows, true), rows));
            }
            Vec::new()
        }
        Action::HalfPageUp => {
            if state.tabs.is_explorer_active() {
                let rows = ExplorerState::visible_rows(state.view_size());
                let step = (rows / 2).max(1);
                if state.explorer.move_cursor_up(step, rows) {
                    schedule_preview(state, false);
                    state.dirty = true;
                } else {
                    let _ =
                        scroll_active_doc(state, |view, rows| view.scroll_by(-page_step(rows, true), rows));
                }
            } else if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::HalfPageUp);
            } else {
                let _ = scroll_active_doc(state, |view, rows| view.scroll_by(-page_step(rows, true), rows));
            }
            Vec::new()
        }
        Action::PageDown => {
            if state.tabs.is_explorer_active() {
                let rows = ExplorerState::visible_rows(state.view_size());
                if state.explorer.move_cursor_down(rows, rows) {
                    schedule_preview(state, false);
                    state.dirty = true;
                } else {
                    let _ =
                        scroll_active_doc(state, |view, rows| view.scroll_by(page_step(rows, false), rows));
                }
            } else if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::PageDown);
            } else {
                let _ = scroll_active_doc(state, |view, rows| view.scroll_by(page_step(rows, false), rows));
            }
            Vec::new()
        }
        Action::PageUp => {
            if state.tabs.is_explorer_active() {
                let rows = ExplorerState::visible_rows(state.view_size());
                if state.explorer.move_cursor_up(rows, rows) {
                    schedule_preview(state, false);
                    state.dirty = true;
                } else {
                    let _ =
                        scroll_active_doc(state, |view, rows| view.scroll_by(-page_step(rows, false), rows));
                }
            } else if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::PageUp);
            } else {
                let _ = scroll_active_doc(state, |view, rows| view.scroll_by(-page_step(rows, false), rows));
            }
            Vec::new()
        }
        Action::ScrollDown => {
            if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::ScrollDown);
            }
            if scroll_active_doc(state, |view, rows| view.scroll_by(1, rows)) {
                return Vec::new();
            }
            match &mut state.tabs.active_tab_mut().kind {
                TabKind::Output(out) => {
                    let max_scroll = out.total_lines().saturating_sub(1);
                    if out.scroll < max_scroll {
                        out.scroll += 1;
                        state.dirty = true;
                    }
                }
                TabKind::Explorer | TabKind::Document(_) | TabKind::Settings(_) => {}
            }
            Vec::new()
        }
        Action::ScrollUp => {
            if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::ScrollUp);
            }
            if scroll_active_doc(state, |view, rows| view.scroll_by(-1, rows)) {
                return Vec::new();
            }
            match &mut state.tabs.active_tab_mut().kind {
                TabKind::Output(out) if out.scroll > 0 => {
                    out.scroll -= 1;
                    state.dirty = true;
                }
                _ => {}
            }
            Vec::new()
        }
        Action::ScrollTop => {
            if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::ScrollTop);
            }
            if scroll_active_doc(state, |view, rows| view.scroll_to(0, rows)) {
                return Vec::new();
            }
            match &mut state.tabs.active_tab_mut().kind {
                TabKind::Output(out) if out.scroll != 0 => {
                    out.scroll = 0;
                    state.dirty = true;
                }
                _ => {}
            }
            Vec::new()
        }
        Action::ToggleHidden => {
            state.explorer.show_hidden = !state.explorer.show_hidden;
            let selected = state.explorer.selected_name().map(ToOwned::to_owned);
            let path = state.explorer.cwd.clone();
            state.dirty = true;
            vec![state.explorer.request_load(path, selected)]
        }
        Action::ToggleToc if state.windows_supported => doc_hosts::focused_window_action(state, action),
        Action::OpenFind | Action::ReloadDoc | Action::CloseWindow => {
            doc_hosts::focused_window_action(state, action)
        }
        Action::DocZoomIn | Action::DocZoomOut | Action::DocZoomFit | Action::DocRotate
            if state.windows_supported =>
        {
            doc_hosts::focused_window_action(state, action)
        }
        Action::DocZoomIn | Action::DocZoomOut | Action::DocZoomFit | Action::DocRotate => {
            doc_hosts::active_tab_pdf_action(state, action)
        }
        Action::ClearSearch | Action::SearchNext | Action::SearchPrev if state.windows_supported => {
            doc_hosts::focused_window_action(state, action)
        }
        Action::ClearSearch => {
            let _ = doc_hosts::clear_active_tab_search(state);
            Vec::new()
        }
        Action::SearchNext | Action::SearchPrev => {
            doc_hosts::step_active_tab_search(state, action == Action::SearchNext)
        }
        Action::ToggleToc => doc_hosts::toggle_tab_toc(state),
        Action::ToggleView if state.windows_supported => doc_hosts::focused_window_action(state, action),
        Action::ToggleView => {
            let host = match state.tabs.active_tab().kind {
                TabKind::Document(_) => Some(DocHost::Tab(state.tabs.active_id())),
                _ => return Vec::new(),
            };
            doc_hosts::set_view(state, host, doc_hosts::ViewRequest::Toggle)
        }
        Action::FocusToc => {
            if let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind
                && doc.view.swap_toc_focus()
            {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::OpenSelected => {
            let Some(entry) = state.explorer.selected_entry().cloned() else {
                return Vec::new();
            };
            open_entry(state, &entry, OpenAs::Default)
        }
        Action::ParentDir => {
            let Some(parent) = state.explorer.cwd.path.parent() else {
                return Vec::new();
            };
            if parent == state.explorer.cwd.path {
                return Vec::new();
            }
            let child_name = state
                .explorer
                .cwd
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned());
            let target = VPath {
                backend: state.explorer.cwd.backend.clone(),
                path: parent.to_path_buf(),
            };
            vec![state.explorer.request_load(target, child_name)]
        }
        Action::Reload => {
            let selected = state.explorer.selected_name().map(ToOwned::to_owned);
            let path = state.explorer.cwd.clone();
            state.explorer.pending_git_refresh = true;
            vec![state.explorer.request_load(path, selected)]
        }
        Action::GoHome => {
            let Some(home) = state.config.home_dir.clone() else {
                return Vec::new();
            };
            vec![state.explorer.request_load(VPath::local(home), None)]
        }
        Action::HistoryBack => history_move(state, NavMove::Back),
        Action::HistoryForward => history_move(state, NavMove::Forward),
        Action::ClearFilter => {
            if state.explorer.is_filtered() {
                state.explorer.clear_filter();
                let rows = ExplorerState::visible_rows(state.view_size());
                state.explorer.ensure_cursor_visible(rows);
                schedule_preview(state, false);
                state.dirty = true;
            } else if state.status.message.take().is_some() {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::ScrollBottom => {
            if doc_hosts::active_tab_is_pdf_page(state) {
                return doc_hosts::active_tab_pdf_action(state, Action::ScrollBottom);
            }
            let _ = scroll_active_doc(state, |view, rows| view.scroll_to(usize::MAX, rows));
            Vec::new()
        }
        Action::NextPage => doc_hosts::move_page(state, doc_hosts::PageMove::Step(1)),
        Action::PrevPage => doc_hosts::move_page(state, doc_hosts::PageMove::Step(-1)),
    }
}

const ARCHIVE_V1_MESSAGE: &str = "archive peek available in v1.5; use `unzip -l` / `tar -tf`";
const BINARY_TAB_ERROR: &str = "cannot open binary in a tab";

fn open_entry(state: &mut AppState, entry: &Entry, how: OpenAs) -> Vec<Effect> {
    if let Some(err) = &entry.error {
        state.status.set_error(format!("{}: {err}", entry.name));
        state.dirty = true;
        return Vec::new();
    }
    if matches!(entry.kind, EntryKind::Link { broken: true, .. }) {
        state.status.set_error(format!("broken symlink: {}", entry.name));
        state.dirty = true;
        return Vec::new();
    }
    if is_dir_like(entry.kind) {
        let target = VPath {
            backend: state.explorer.cwd.backend.clone(),
            path: entry.path.clone(),
        };
        return vec![state.explorer.request_load(target, None)];
    }
    let is_regular = matches!(
        entry.kind,
        EntryKind::File
            | EntryKind::Link {
                target_is_dir: false,
                broken: false
            }
    );
    if !is_regular {
        state.set_info(format!("cannot open special file: {}", entry.name));
        state.dirty = true;
        return Vec::new();
    }

    let vpath = VPath {
        backend: state.explorer.cwd.backend.clone(),
        path: entry.path.clone(),
    };
    match classify_by_extension(&entry.path) {
        Some(OpenTarget::Image) => {
            if state.explorer.preview.path.as_ref() == Some(&vpath)
                && let Some(PreviewContent::Image { width, height, .. }) = &state.explorer.preview.content
            {
                let dims = (*width, *height);
                return dispatch_open_target(state, &vpath, OpenTarget::Image, entry.size, Some(dims), how);
            }
            let req = state.explorer.open_req.next();
            vec![Effect::ClassifyOpen {
                req,
                path: vpath,
                size: entry.size,
                how,
            }]
        }
        Some(target) => dispatch_open_target(state, &vpath, target, entry.size, None, how),
        None => {
            let req = state.explorer.open_req.next();
            vec![Effect::ClassifyOpen {
                req,
                path: vpath,
                size: entry.size,
                how,
            }]
        }
    }
}

fn open_selected_in_window(state: &mut AppState) -> Vec<Effect> {
    if !state.windows_supported {
        state.status.set_error(WINDOWS_DESKTOP_ONLY);
        state.dirty = true;
        return Vec::new();
    }
    let Some(entry) = state.explorer.selected_entry().cloned() else {
        return Vec::new();
    };
    open_entry(state, &entry, OpenAs::Window)
}

pub(super) fn open_document(state: &mut AppState, vpath: &VPath, line: Option<usize>) -> Vec<Effect> {
    if matches!(state.overlay, Overlay::Image(_)) {
        state.overlay = Overlay::None;
    }
    let home = state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""));
    let canonical_path = normalize_user_path(&vpath.path.to_string_lossy(), &state.explorer.cwd.path, home);
    doc_hosts::open_doc_at(state, vpath.clone(), canonical_path, line)
}

pub(super) fn dispatch_open_target(
    state: &mut AppState,
    vpath: &VPath,
    target: OpenTarget,
    size: Option<u64>,
    image_dimensions: Option<(u32, u32)>,
    how: OpenAs,
) -> Vec<Effect> {
    match target {
        OpenTarget::Image => {
            if let Some((w, h)) = image_dimensions
                && let Err(too_large) = check_image_size_guard(w, h)
            {
                state.status.set_error(too_large.message());
                state.dirty = true;
                return Vec::new();
            }
            if how == OpenAs::Window || image_hosts::wants_window(state) {
                if matches!(state.overlay, Overlay::Image(_)) {
                    state.overlay = Overlay::None;
                }
                return image_hosts::open_window(state, &vpath.path);
            }
            image_hosts::open_modal(state, vpath)
        }
        OpenTarget::Markdown
        | OpenTarget::Html
        | OpenTarget::Pdf
        | OpenTarget::Code { .. }
        | OpenTarget::Data(_) => open_document(state, vpath, None),
        OpenTarget::Archive(_) => {
            state.set_info(ARCHIVE_V1_MESSAGE);
            state.dirty = true;
            Vec::new()
        }
        OpenTarget::Binary { mime } => {
            if how == OpenAs::Tab {
                state
                    .status
                    .set_error(format!("{BINARY_TAB_ERROR}: {}", vpath.path.display()));
            } else {
                let kind_label = mime.as_deref().unwrap_or("binary");
                let size_label = format_size(size);
                state.set_info(format!("binary file ({kind_label}, {size_label})"));
            }
            state.dirty = true;
            Vec::new()
        }
    }
}

fn visible_row_of(explorer: &ExplorerState, path: &Path) -> Option<usize> {
    (0..explorer.visible_len()).find(|&row| {
        explorer
            .visible_entry(row)
            .is_some_and(|entry| entry.path == path)
    })
}

fn sync_image_gallery(state: &mut AppState) -> Vec<Effect> {
    let Overlay::Image(modal) = &mut state.overlay else {
        return Vec::new();
    };
    let listing = listing_generation(&state.explorer);
    if modal.listing == listing {
        return Vec::new();
    }
    modal.listing = listing;
    let Some(current) = modal.current_path().map(ToOwned::to_owned) else {
        return Vec::new();
    };
    if current.parent() != Some(state.explorer.cwd.path.as_path()) {
        return Vec::new();
    }
    let images = explorer_images(&state.explorer, &current);
    let (gallery, index) = match images.iter().position(|p| *p == current) {
        Some(index) => (images, index),
        None if images.is_empty() => (vec![current.clone()], 0),
        None => {
            let index = modal.index.min(images.len() - 1);
            (images, index)
        }
    };
    if gallery == modal.gallery && index == modal.index {
        return Vec::new();
    }
    modal.gallery = gallery;
    modal.index = index;
    state.dirty = true;
    let moved = modal.current_path() != Some(current.as_path());
    let mut effects = if moved {
        request_image(ImageHost::Modal, modal, state.image_target, true)
    } else {
        prefetch_neighbors(modal, state.image_target)
    };
    effects.extend(request_thumbnails(
        ImageHost::Modal,
        modal,
        state.image_thumbnails,
    ));
    effects
}

fn select_row(state: &mut AppState, row: usize) -> bool {
    if !state.tabs.is_explorer_active() || row >= state.explorer.visible_len() {
        return false;
    }
    if let Focus::Cli(_) = state.focus {
        state.focus = Focus::Viewport;
        state.cli.clear();
        state.dirty = true;
    }
    if state.explorer.cursor == row {
        return false;
    }
    state.explorer.cursor = row;
    let rows = ExplorerState::visible_rows(state.view_size());
    state.explorer.ensure_cursor_visible(rows);
    state.dirty = true;
    true
}

fn focus_explorer(state: &mut AppState) {
    if matches!(state.overlay, Overlay::Image(_)) {
        state.overlay = Overlay::None;
        state.dirty = true;
    }
    if !state.tabs.is_explorer_active() && state.tabs.select(0) {
        state.dirty = true;
    }
}

pub(super) fn navigate_to(state: &mut AppState, path: &Path) -> Vec<Effect> {
    focus_explorer(state);
    let home = state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""));
    let target = normalize_user_path(&path.to_string_lossy(), &state.explorer.cwd.path, home);
    let target = VPath {
        backend: state.explorer.cwd.backend.clone(),
        path: target,
    };
    vec![state.explorer.request_load(target, None)]
}

fn history_move(state: &mut AppState, direction: NavMove) -> Vec<Effect> {
    let Some(target) = state.explorer.history.peek(direction).cloned() else {
        return Vec::new();
    };
    focus_explorer(state);
    let came_from = state
        .explorer
        .cwd
        .path
        .strip_prefix(&target.path)
        .ok()
        .and_then(|rest| rest.components().next())
        .map(|child| child.as_os_str().to_string_lossy().into_owned());
    let effect = state.explorer.request_load(target, came_from);
    let req = state.explorer.dir_req.latest();
    state.explorer.history.begin_move(req, direction);
    vec![effect]
}

fn apply_cli_filter(state: &mut AppState) -> Vec<Effect> {
    if doc_hosts::active_tab_search(state).is_some() {
        let query = state.cli.buffer.clone();
        return doc_hosts::search_active_tab(state, &query);
    }
    state.explorer.set_filter(&state.cli.buffer);
    let rows = ExplorerState::visible_rows(state.view_size());
    state.explorer.ensure_cursor_visible(rows);
    schedule_preview(state, false);
    Vec::new()
}

fn enter_cli(state: &mut AppState, mode: CliMode) {
    state.focus = Focus::Cli(mode);
    state.cli.clear();
    if mode == CliMode::Filter {
        let prefill = doc_hosts::active_tab_search(state)
            .map_or_else(|| state.explorer.filter.clone(), |search| search.query.clone());
        state.cli.push_str(&prefill);
    }
    state.dirty = true;
}

pub(super) fn reload_explorer(state: &mut AppState) -> Vec<Effect> {
    let selected = state.explorer.selected_name().map(ToOwned::to_owned);
    let path = state.explorer.cwd.clone();
    state.explorer.pending_git_refresh = true;
    vec![state.explorer.request_load(path, selected)]
}

pub(super) fn request_quit(state: &mut AppState) -> Vec<Effect> {
    if state.status.active_jobs > 0 {
        state.overlay = Overlay::Confirm(ConfirmState {
            prompt: "Jobs are running. Quit anyway? (y/n)".to_owned(),
            action: ConfirmAction::Quit,
        });
        state.dirty = true;
        Vec::new()
    } else {
        state.should_quit = true;
        vec![Effect::Quit]
    }
}

fn no_ctrl_alt(modifiers: KeyModifiers) -> bool {
    !modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use crate::event::{OpenMode, ResolvedOpen};
    use crate::input::{KeyCode, KeyInput, KeyKind, KeyModifiers};
    use clifexp_engine::exec::OutputLink;
    use clifexp_platform::meta::{Entry, EntryKind};
    use clifexp_render::text;

    use super::*;
    use crate::doc::RenderedDoc;
    use crate::image::DecodedImage;
    use crate::state::clock::{Clock, FakeClock};
    use crate::state::doc_view::ViewMode;
    use crate::state::doc_windows::{
        DEFAULT_DOC_WINDOW_SIZE, DocHost, DocWindowId, MAX_WINDOWS, NO_DOC_WINDOW, TOO_MANY_WINDOWS,
    };
    use crate::state::req::{ReqId, ReqSlot};
    use crate::state::types::ImageModalState;

    fn key(code: KeyCode) -> AppEvent {
        AppEvent::Key(KeyInput::new(code, KeyModifiers::NONE))
    }

    fn key_mod(code: KeyCode, modifiers: KeyModifiers) -> AppEvent {
        AppEvent::Key(KeyInput::new(code, modifiers))
    }

    fn type_text(state: &mut AppState, text: &str) {
        for ch in text.chars() {
            let _ = update(state, key(KeyCode::Char(ch)));
        }
    }

    fn command_lines(effects: &[Effect]) -> Vec<&str> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::RunCommand(request) => Some(request.line.as_str()),
                _ => None,
            })
            .collect()
    }

    fn new_state() -> AppState {
        AppState::new(PathBuf::from("/tmp"))
    }

    fn dummy_entry(name: &str) -> Entry {
        Entry {
            name: name.to_owned(),
            path: PathBuf::from("/tmp").join(name),
            kind: EntryKind::File,
            size: Some(42),
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: None,
        }
    }

    #[test]
    fn focus_transitions_table() {
        struct Case {
            name: &'static str,
            setup: fn(&mut AppState),
            events: Vec<AppEvent>,
            expected_focus: Focus,
            expected_filter: &'static str,
            expected_overlay_is_none: bool,
            expected_active_tab: usize,
        }

        let cases = vec![
            Case {
                name: "explorer -> ':' -> CliCommand",
                setup: |_| {},
                events: vec![key(KeyCode::Char(':'))],
                expected_focus: Focus::Cli(CliMode::Command),
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliCommand -> Esc (closes completion) -> Esc -> ExplorerNormal",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('l')),
                    key(KeyCode::Esc),
                    key(KeyCode::Esc),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliCommand -> Enter -> ExplorerNormal",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('p')),
                    key(KeyCode::Char('w')),
                    key(KeyCode::Char('d')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "explorer -> '/' -> CliFilter updates live filter",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char('/')),
                    key(KeyCode::Char('r')),
                    key(KeyCode::Char('s')),
                ],
                expected_focus: Focus::Cli(CliMode::Filter),
                expected_filter: "rs",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliFilter -> Esc clears filter and returns",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char('/')),
                    key(KeyCode::Char('r')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Esc),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliFilter -> Enter keeps filter and returns",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char('/')),
                    key(KeyCode::Char('r')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "rs",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "ImageModal -> Esc -> ExplorerNormal",
                setup: |s| {
                    s.overlay = Overlay::Image(ImageModalState::new(
                        vec![PathBuf::from("a.png"), PathBuf::from("b.png")],
                        0,
                    ));
                },
                events: vec![key(KeyCode::Esc)],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "ImageModal -> :close -> ExplorerNormal",
                setup: |s| {
                    s.overlay = Overlay::Image(ImageModalState::new(vec![PathBuf::from("a.png")], 0));
                },
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('c')),
                    key(KeyCode::Char('l')),
                    key(KeyCode::Char('o')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Char('e')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "ImageModal -> ':' -> Esc preserves ImageModal",
                setup: |s| {
                    s.overlay = Overlay::Image(ImageModalState::new(vec![PathBuf::from("a.png")], 0));
                },
                events: vec![key(KeyCode::Char(':')), key(KeyCode::Esc)],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: false,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> Alt+1 -> ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![key_mod(KeyCode::Char('1'), KeyModifiers::ALT)],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> :tab 1 -> ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('t')),
                    key(KeyCode::Char('a')),
                    key(KeyCode::Char('b')),
                    key(KeyCode::Char(' ')),
                    key(KeyCode::Char('1')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> :tabclose -> ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('t')),
                    key(KeyCode::Char('a')),
                    key(KeyCode::Char('b')),
                    key(KeyCode::Char('c')),
                    key(KeyCode::Char('l')),
                    key(KeyCode::Char('o')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Char('e')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> q closes tab and returns to ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![key(KeyCode::Char('q'))],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
        ];

        for case in cases {
            let mut state = new_state();
            (case.setup)(&mut state);
            for ev in case.events {
                let _ = update(&mut state, ev);
            }
            assert_eq!(state.focus, case.expected_focus, "case: {}", case.name);
            assert_eq!(state.explorer.filter, case.expected_filter, "case: {}", case.name);
            assert_eq!(
                matches!(state.overlay, Overlay::None),
                case.expected_overlay_is_none,
                "case: {}",
                case.name
            );
            assert_eq!(state.tabs.active, case.expected_active_tab, "case: {}", case.name);
        }
    }

    #[test]
    fn image_modal_cycles_next_and_prev_with_wrap() {
        let mut state = new_state();
        state.overlay = Overlay::Image(ImageModalState::new(
            vec![
                PathBuf::from("a.png"),
                PathBuf::from("b.png"),
                PathBuf::from("c.png"),
            ],
            0,
        ));

        let eff = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(eff.len(), 2);
        assert!(matches!(
            &state.overlay,
            Overlay::Image(m) if m.index == 1
        ));

        let _ = update(&mut state, key(KeyCode::Char('p')));
        let _ = update(&mut state, key(KeyCode::Char('p')));
        assert!(matches!(
            &state.overlay,
            Overlay::Image(m) if m.index == 2
        ));
    }

    #[test]
    fn quit_without_jobs_exits_immediately() {
        let mut state = new_state();
        let effects = update(&mut state, key(KeyCode::Char('q')));
        assert!(state.should_quit);
        assert_eq!(effects, vec![Effect::Quit]);
    }

    #[test]
    fn quit_confirm_y_n_esc() {
        let responses = [
            (
                KeyCode::Char('y'),
                true,
                vec![Effect::CancelCommands, Effect::Quit],
            ),
            (KeyCode::Char('n'), false, Vec::new()),
            (KeyCode::Esc, false, Vec::new()),
        ];

        for (answer, expect_quit, expect_effects) in responses {
            let mut state = new_state();
            state.status.active_jobs = 1;

            let effects = update(&mut state, key(KeyCode::Char('q')));
            assert!(effects.is_empty());
            assert!(!state.should_quit);
            assert!(matches!(state.overlay, Overlay::Confirm(_)));

            let effects = update(&mut state, key(answer));
            assert_eq!(state.should_quit, expect_quit);
            assert_eq!(effects, expect_effects);
            assert_eq!(state.overlay, Overlay::None);
        }
    }

    #[test]
    fn resize_and_tick_behavior() {
        let clock = Arc::new(FakeClock::new(Instant::now()));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), Arc::clone(&clock) as Arc<dyn Clock>);

        let _ = update(&mut state, AppEvent::Tick);
        assert!(!state.dirty);

        let _ = update(&mut state, AppEvent::Resize(120, 40));
        assert_eq!(state.viewport_size, (120, 40));
        assert!(state.dirty);

        state.dirty = false;
        state.status.active_jobs = 1;
        let _ = update(&mut state, AppEvent::Tick);
        assert_eq!(state.status.spinner_tick, 1);
        assert!(state.dirty);

        state.status.active_jobs = 0;
        state.set_info("copied");
        state.dirty = false;

        clock.advance(Duration::from_millis(3999));
        let _ = update(&mut state, AppEvent::Tick);
        assert!(state.status.message.is_some());
        assert!(!state.dirty);

        clock.advance(Duration::from_millis(1));
        let _ = update(&mut state, AppEvent::Tick);
        assert!(state.status.message.is_none());
        assert!(state.dirty);
    }

    #[test]
    fn req_slot_drops_stale_and_applies_latest() {
        let mut slot = ReqSlot::new();
        assert!(!slot.is_current(slot.latest()));

        let first = slot.next();
        let second = slot.next();
        assert!(first < second);
        assert!(!slot.is_current(first));
        assert!(slot.is_current(second));

        let mut applied = None;
        assert!(!slot.accept(first, "stale", |v| applied = Some(v)));
        assert_eq!(applied, None);
        assert!(slot.accept(second, "latest", |v| applied = Some(v)));
        assert_eq!(applied, Some("latest"));
    }

    #[test]
    fn dir_loaded_drops_stale_request_and_applies_latest() {
        let mut state = new_state();
        let stale_req = state.explorer.dir_req.next();
        let latest_req = state.explorer.dir_req.next();

        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req: stale_req,
                path: VPath::local("/stale"),
                result: Ok(vec![dummy_entry("old.txt")]),
            },
        );
        assert!(!state.dirty);
        assert!(state.explorer.entries.is_empty());

        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req: latest_req,
                path: VPath::local("/fresh"),
                result: Ok(vec![dummy_entry("new.txt")]),
            },
        );
        assert!(state.dirty);
        assert_eq!(state.explorer.cwd.path, PathBuf::from("/fresh"));
        assert_eq!(state.explorer.entries.len(), 1);
        assert_eq!(state.explorer.entries[0].name, "new.txt");
    }

    fn decoded(width: u32, height: u32, source: (u32, u32)) -> Arc<DecodedImage> {
        Arc::new(DecodedImage {
            width,
            height,
            source_width: source.0,
            source_height: source.1,
            rgba: vec![0; (width * height * 4) as usize],
        })
    }

    fn image_modal(state: &AppState) -> &ImageModalState {
        match &state.overlay {
            Overlay::Image(modal) => modal,
            other => panic!("expected image modal, got {other:?}"),
        }
    }

    fn gallery_state(names: &[&str], index: usize) -> AppState {
        let mut state = new_state();
        let gallery = names.iter().map(|n| PathBuf::from("/pics").join(n)).collect();
        state.overlay = Overlay::Image(ImageModalState::new(gallery, index));
        state
    }

    #[test]
    fn image_decoded_drops_stale_request_and_applies_latest() {
        let mut state = new_state();
        let mut modal = ImageModalState::new(vec![PathBuf::from("a.png")], 0);
        let stale_req = modal.decode_req.next();
        let latest_req = modal.decode_req.next();
        state.overlay = Overlay::Image(modal);

        let _ = update(
            &mut state,
            AppEvent::ImageDecoded {
                host: ImageHost::Modal,
                req: stale_req,
                result: Ok(decoded(10, 10, (100, 100))),
            },
        );
        assert!(!state.dirty);
        assert!(image_modal(&state).decoded_size.is_none());
        assert!(image_modal(&state).is_loading());

        let image = decoded(400, 300, (800, 600));
        let _ = update(
            &mut state,
            AppEvent::ImageDecoded {
                host: ImageHost::Modal,
                req: latest_req,
                result: Ok(Arc::clone(&image)),
            },
        );
        assert!(state.dirty);
        let modal = image_modal(&state);
        assert_eq!(modal.decoded_size, Some((800, 600)));
        assert_eq!(modal.decoded.as_ref(), Some(&image));
        assert!(!modal.is_loading());
    }

    #[test]
    fn image_decode_error_becomes_the_modal_body() {
        let mut state = new_state();
        let mut modal = ImageModalState::new(vec![PathBuf::from("bad.png")], 0);
        let req = modal.decode_req.next();
        state.overlay = Overlay::Image(modal);
        let _ = update(
            &mut state,
            AppEvent::ImageDecoded {
                host: ImageHost::Modal,
                req,
                result: Err("cannot decode image: corrupt".to_owned()),
            },
        );
        let modal = image_modal(&state);
        assert_eq!(modal.error.as_deref(), Some("cannot decode image: corrupt"));
        assert!(modal.decoded.is_none());
        assert!(!modal.is_loading());
        assert!(state.status.message.is_none());
    }

    #[test]
    fn request_image_decodes_current_and_prefetches_neighbors() {
        let mut state = gallery_state(&["a.png", "b.png", "c.png"], 0);
        state.image_target = (640, 480);
        let Overlay::Image(modal) = &mut state.overlay else {
            unreachable!()
        };
        let effects = request_image(ImageHost::Modal, modal, (640, 480), true);
        assert_eq!(
            effects,
            vec![
                Effect::DecodeImage {
                    host: ImageHost::Modal,
                    req: modal.decode_req.latest(),
                    path: PathBuf::from("/pics/a.png"),
                    target: (640, 480),
                },
                Effect::PrefetchImages {
                    paths: vec![PathBuf::from("/pics/b.png"), PathBuf::from("/pics/c.png")],
                    target: (640, 480),
                },
            ]
        );
    }

    #[test]
    fn neighbors_skip_duplicates_and_single_images() {
        let two = ImageModalState::new(vec![PathBuf::from("a"), PathBuf::from("b")], 0);
        assert_eq!(two.neighbor_paths(), vec![PathBuf::from("b")]);
        let one = ImageModalState::new(vec![PathBuf::from("a")], 0);
        assert!(one.neighbor_paths().is_empty());
        let mut modal = one;
        assert_eq!(
            request_image(ImageHost::Modal, &mut modal, (10, 10), true).len(),
            1
        );
    }

    #[test]
    fn cycling_clears_the_previous_image_and_requests_the_next() {
        let mut state = gallery_state(&["a.png", "b.png"], 0);
        if let Overlay::Image(modal) = &mut state.overlay {
            modal.decoded = Some(decoded(1, 1, (1, 1)));
            modal.decoded_size = Some((1, 1));
        }
        let effects = cycle_image(&mut state, ImageHost::Modal, true);
        let modal = image_modal(&state);
        assert_eq!(modal.index, 1);
        assert!(modal.is_loading());
        assert!(modal.decoded_size.is_none());
        assert!(matches!(
            effects.as_slice(),
            [Effect::DecodeImage { path, .. }, Effect::PrefetchImages { paths, .. }]
                if path == Path::new("/pics/b.png") && paths == &vec![PathBuf::from("/pics/a.png")]
        ));
    }

    #[test]
    fn viewport_change_refits_only_when_the_fitted_size_changes() {
        let mut state = gallery_state(&["a.png"], 0);
        if let Overlay::Image(modal) = &mut state.overlay {
            modal.decoded = Some(decoded(1350, 900, (6000, 4000)));
            modal.decoded_size = Some((6000, 4000));
        }
        let effects = update(
            &mut state,
            AppEvent::ImageViewport {
                width: 1600,
                height: 900,
            },
        );
        assert!(effects.is_empty());

        let effects = update(
            &mut state,
            AppEvent::ImageViewport {
                width: 800,
                height: 600,
            },
        );
        assert_eq!(state.image_target, (800, 600));
        assert!(matches!(
            effects.as_slice(),
            [Effect::DecodeImage {
                target: (800, 533),
                ..
            }]
        ));
        assert!(image_modal(&state).decoded.is_some());

        if let Overlay::Image(modal) = &mut state.overlay {
            modal.decoded = Some(decoded(100, 50, (100, 50)));
            modal.decoded_size = Some((100, 50));
        }
        let effects = update(
            &mut state,
            AppEvent::ImageViewport {
                width: 2000,
                height: 1500,
            },
        );
        assert!(effects.is_empty());
    }

    fn decoded_state(names: &[&str], source: (u32, u32)) -> AppState {
        let mut state = gallery_state(names, 0);
        state.image_target = (1600, 900);
        if let Overlay::Image(modal) = &mut state.overlay {
            let fit = crate::image::fit_within(source, (1600, 900));
            modal.decoded = Some(decoded(fit.0, fit.1, source));
            modal.decoded_size = Some(source);
        }
        state
    }

    #[test]
    fn zoom_steps_from_the_fit_percentage_and_redecodes() {
        let mut state = decoded_state(&["a.png"], (6000, 4000));
        assert_eq!(image_modal(&state).display_percent((1600, 900)), Some(23));
        let effects = dispatch_action(&mut state, Action::ImageZoomIn);
        assert_eq!(image_modal(&state).zoom, Some(25));
        assert!(matches!(
            effects.as_slice(),
            [Effect::DecodeImage {
                target: (1500, 1000),
                ..
            }]
        ));
        let _ = dispatch_action(&mut state, Action::ImageZoomOut);
        assert_eq!(image_modal(&state).zoom, Some(10));
        if let Overlay::Image(modal) = &mut state.overlay {
            modal.decoded = Some(decoded(600, 400, (6000, 4000)));
        }
        let effects = dispatch_action(&mut state, Action::ImageZoomFit);
        assert_eq!(image_modal(&state).zoom, None);
        assert!(matches!(
            effects.as_slice(),
            [Effect::DecodeImage {
                target: (1350, 900),
                ..
            }]
        ));
        assert!(dispatch_action(&mut state, Action::ImageZoomFit).is_empty());
    }

    #[test]
    fn zoom_never_decodes_beyond_the_source() {
        let mut state = decoded_state(&["a.png"], (400, 300));
        let _ = dispatch_action(&mut state, Action::ImageZoomIn);
        assert_eq!(image_modal(&state).zoom, Some(125));
        assert_eq!(image_modal(&state).decode_target((1600, 900)), (400, 300));
    }

    #[test]
    fn rotation_swaps_the_box_and_cycling_resets_view() {
        let mut state = decoded_state(&["a.png", "b.png"], (6000, 4000));
        let effects = dispatch_action(&mut state, Action::ImageRotate);
        assert_eq!(image_modal(&state).quarter_turns, 1);
        assert!(matches!(
            effects.as_slice(),
            [Effect::DecodeImage {
                target: (900, 600),
                ..
            }]
        ));
        for _ in 0..3 {
            let _ = dispatch_action(&mut state, Action::ImageRotate);
        }
        assert_eq!(image_modal(&state).quarter_turns, 0);
        let _ = dispatch_action(&mut state, Action::ImageRotate);
        let _ = dispatch_action(&mut state, Action::ImageZoomIn);
        let _ = dispatch_action(&mut state, Action::ImageFullscreen);
        let _ = dispatch_action(&mut state, Action::ImageNext);
        let modal = image_modal(&state);
        assert_eq!(
            (modal.zoom, modal.quarter_turns, modal.fullscreen),
            (None, 0, true)
        );
    }

    #[test]
    fn zoomed_decodes_stay_within_the_texture_limit() {
        let mut state = decoded_state(&["a.png"], (10_000, 5_000));
        let _ = set_image_zoom(&mut state, ImageHost::Modal, Some(100));
        assert_eq!(image_modal(&state).decode_target((1600, 900)), (8192, 4096));
    }

    #[test]
    fn fullscreen_toggles_without_effects() {
        let mut state = gallery_state(&["a.png"], 0);
        assert!(dispatch_action(&mut state, Action::ImageFullscreen).is_empty());
        assert!(image_modal(&state).fullscreen);
        let _ = dispatch_action(&mut state, Action::ImageFullscreen);
        assert!(!image_modal(&state).fullscreen);
    }

    #[test]
    fn opening_an_image_from_a_doc_tab_switches_to_the_explorer_first() {
        let mut state = new_state();
        state.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
        assert!(!state.tabs.is_explorer_active());
        let effects = dispatch_open_target(
            &mut state,
            &VPath::local("/tmp/a.png"),
            OpenTarget::Image,
            Some(10),
            Some((10, 10)),
            OpenAs::Default,
        );
        assert!(state.tabs.is_explorer_active());
        assert!(matches!(state.overlay, Overlay::Image(_)));
        assert!(matches!(effects.first(), Some(Effect::DecodeImage { .. })));
    }

    fn explorer_gallery(names: &[&str], open: &str) -> AppState {
        let mut state = new_state();
        let effect = state.explorer.request_load(VPath::local("/tmp"), None);
        let Effect::LoadDir { req, .. } = effect else {
            panic!("expected LoadDir, got {effect:?}");
        };
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/tmp"),
                result: Ok(names.iter().map(|name| dummy_entry(name)).collect()),
            },
        );
        let _ = dispatch_open_target(
            &mut state,
            &VPath::local(Path::new("/tmp").join(open)),
            OpenTarget::Image,
            None,
            None,
            OpenAs::Default,
        );
        state
    }

    fn gallery_names(state: &AppState) -> Vec<String> {
        image_modal(state)
            .gallery
            .iter()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    fn type_filter(state: &mut AppState, text: &str) -> Vec<Effect> {
        let mut effects = update(state, key(KeyCode::Char('/')));
        for ch in text.chars() {
            effects.extend(update(state, key(KeyCode::Char(ch))));
        }
        effects
    }

    #[test]
    fn gallery_is_the_visible_images_in_explorer_order_and_wraps() {
        let mut state = explorer_gallery(&["a.png", "b.txt", "c.png", "d.jpg"], "c.png");
        assert_eq!(gallery_names(&state), ["a.png", "c.png", "d.jpg"]);
        assert_eq!(image_modal(&state).index, 1);
        let _ = update(&mut state, key(KeyCode::Char('n')));
        let effects = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(image_modal(&state).current_path(), Some(Path::new("/tmp/a.png")));
        assert!(
            matches!(effects.first(), Some(Effect::DecodeImage { path, .. }) if path == Path::new("/tmp/a.png"))
        );
        let _ = update(&mut state, key(KeyCode::Char('p')));
        assert_eq!(image_modal(&state).current_path(), Some(Path::new("/tmp/d.jpg")));
    }

    #[test]
    fn a_single_image_gallery_ignores_next_and_prev() {
        let mut state = explorer_gallery(&["only.png", "notes.md"], "only.png");
        assert_eq!(gallery_names(&state), ["only.png"]);
        for code in [
            KeyCode::Char('n'),
            KeyCode::Char('p'),
            KeyCode::Right,
            KeyCode::Left,
        ] {
            assert!(update(&mut state, key(code)).is_empty(), "{code:?}");
        }
        assert_eq!(image_modal(&state).index, 0);
    }

    #[test]
    fn filter_in_the_modal_narrows_the_gallery_and_esc_syncs_the_cursor() {
        let mut state = explorer_gallery(&["cat.png", "dog.png", "cow.jpg", "notes.md"], "dog.png");
        assert_eq!(gallery_names(&state), ["cat.png", "dog.png", "cow.jpg"]);

        let effects = type_filter(&mut state, "c");
        assert_eq!(gallery_names(&state), ["cat.png", "cow.jpg"]);
        assert_eq!(
            image_modal(&state).current_path(),
            Some(Path::new("/tmp/cow.jpg"))
        );
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::DecodeImage { path, .. } if path == Path::new("/tmp/cow.jpg")))
        );

        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.focus, Focus::Viewport);
        let _ = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(
            image_modal(&state).current_path(),
            Some(Path::new("/tmp/cat.png"))
        );

        let effects = type_filter(&mut state, "zzz");
        assert_eq!(gallery_names(&state), ["cat.png"]);
        assert!(effects.iter().all(|e| !matches!(e, Effect::DecodeImage { .. })));
        let _ = update(&mut state, key(KeyCode::Esc));
        assert_eq!(gallery_names(&state), ["cat.png", "dog.png", "cow.jpg"]);
        assert_eq!(
            image_modal(&state).current_path(),
            Some(Path::new("/tmp/cat.png"))
        );

        let _ = update(&mut state, key(KeyCode::Char('n')));
        let _ = update(&mut state, key(KeyCode::Char('n')));
        let _ = update(&mut state, key(KeyCode::Esc));
        assert_eq!(state.overlay, Overlay::None);
        assert_eq!(state.explorer.selected_name(), Some("cow.jpg"));
    }

    #[test]
    fn close_command_also_syncs_the_cursor_to_the_last_viewed_image() {
        let mut state = explorer_gallery(&["a.png", "b.png", "c.png"], "a.png");
        let _ = update(&mut state, key(KeyCode::Char('p')));
        let _ = ui_commands::dispatch(&mut state, ":close");
        assert_eq!(state.overlay, Overlay::None);
        assert_eq!(state.explorer.selected_name(), Some("c.png"));
    }

    #[test]
    fn a_reload_keeps_the_current_image_and_drops_deleted_ones() {
        let mut state = explorer_gallery(&["a.png", "b.png", "c.png"], "b.png");
        let reload = |state: &mut AppState, names: &[&str]| {
            let effects = reload_explorer(state);
            let Some(Effect::LoadDir { req, .. }) = effects.first() else {
                panic!("expected LoadDir, got {effects:?}");
            };
            update(
                state,
                AppEvent::DirLoaded {
                    req: *req,
                    path: VPath::local("/tmp"),
                    result: Ok(names.iter().map(|name| dummy_entry(name)).collect()),
                },
            )
        };

        let effects = reload(&mut state, &["a.png", "b.png", "c.png", "d.png"]);
        assert_eq!(gallery_names(&state), ["a.png", "b.png", "c.png", "d.png"]);
        assert_eq!(image_modal(&state).index, 1);
        assert!(effects.iter().all(|e| !matches!(e, Effect::DecodeImage { .. })));

        let effects = reload(&mut state, &["a.png", "c.png", "d.png"]);
        assert_eq!(gallery_names(&state), ["a.png", "c.png", "d.png"]);
        assert_eq!(image_modal(&state).current_path(), Some(Path::new("/tmp/c.png")));
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::DecodeImage { path, .. } if path == Path::new("/tmp/c.png")))
        );
    }

    fn run_lines(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::RunCommand(request) => Some(request.line.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn new_folder_runs_mkdir_through_the_engine() {
        let mut state = new_state();
        let effects = update(
            &mut state,
            AppEvent::NewFolder {
                parent: PathBuf::from("/tmp"),
                name: "  photos ".to_owned(),
            },
        );
        assert_eq!(run_lines(&effects), ["mkdir photos"]);
        assert_eq!(state.status.active_jobs, 1);

        let effects = update(
            &mut state,
            AppEvent::NewFolder {
                parent: PathBuf::from("/srv/data"),
                name: "my folder".to_owned(),
            },
        );
        assert_eq!(run_lines(&effects), ["mkdir '/srv/data/my folder'"]);
    }

    #[test]
    fn new_folder_rejects_names_that_are_not_one_folder() {
        for name in ["", "   ", ".", "..", "a/b", "a\\b"] {
            let mut state = new_state();
            let effects = update(
                &mut state,
                AppEvent::NewFolder {
                    parent: PathBuf::from("/tmp"),
                    name: name.to_owned(),
                },
            );
            assert!(effects.is_empty(), "{name:?}");
            assert_eq!(
                state.status.message.as_ref().map(|m| m.text.as_str()),
                Some(INVALID_FOLDER_NAME),
                "{name:?}"
            );
        }
    }

    #[test]
    fn show_properties_previews_the_folder_now() {
        let mut state = new_state();
        state.viewport_size = (200, 40);
        state.config.file.preview.enabled = false;
        let _ = update(&mut state, AppEvent::ShowProperties(PathBuf::from("/tmp")));
        assert!(state.config.file.preview.enabled);
        assert_eq!(
            state
                .explorer
                .preview
                .pending_path
                .as_ref()
                .map(|p| p.path.clone()),
            Some(PathBuf::from("/tmp"))
        );
        let effects = update(&mut state, AppEvent::Tick);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::LoadPreview { path, .. } if path.path == Path::new("/tmp")))
        );

        let req = effects
            .iter()
            .find_map(|e| match e {
                Effect::LoadPreview { req, .. } => Some(*req),
                _ => None,
            })
            .expect("load preview");
        let _ = update(
            &mut state,
            AppEvent::PreviewLoaded {
                req,
                path: VPath::local("/tmp"),
                result: Ok(PreviewContent::Directory {
                    entries: Vec::new(),
                    total: 0,
                    truncated: false,
                }),
            },
        );
        assert_eq!(
            state.explorer.preview.path.as_ref().map(|p| p.path.clone()),
            Some(PathBuf::from("/tmp"))
        );
        let _ = update(&mut state, AppEvent::Action(Action::Reload));
        assert!(state.explorer.preview.pinned.is_some());

        let mut narrow = new_state();
        narrow.viewport_size = (40, 20);
        let _ = update(&mut narrow, AppEvent::ShowProperties(PathBuf::from("/tmp")));
        assert!(narrow.explorer.preview.pending_path.is_none());
        assert!(narrow.status.message.is_some());
    }

    #[test]
    fn thumbnails_follow_the_filmstrip_window_when_enabled() {
        let names: Vec<String> = (0..20).map(|i| format!("{i:02}.png")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut state = gallery_state(&refs, 0);
        assert!(
            dispatch_action(&mut state, Action::ImageNext)
                .iter()
                .all(|e| !matches!(e, Effect::DecodeThumbnails { .. }))
        );

        state.image_thumbnails = true;
        let effects = select_image(&mut state, ImageHost::Modal, 10);
        let Some(Effect::DecodeThumbnails { host, paths, size }) = effects.last() else {
            panic!("expected thumbnails, got {effects:?}");
        };
        assert_eq!(*size, crate::image::THUMBNAIL_SIZE);
        assert_eq!(*host, ImageHost::Modal);
        assert_eq!(paths.len(), 9);
        assert_eq!(paths[0], PathBuf::from("/pics/06.png"));

        let _ = update(
            &mut state,
            AppEvent::ThumbnailDecoded {
                host: ImageHost::Modal,
                path: PathBuf::from("/pics/07.png"),
                result: Ok(decoded(4, 3, (4, 3))),
            },
        );
        let _ = update(
            &mut state,
            AppEvent::ThumbnailDecoded {
                host: ImageHost::Modal,
                path: PathBuf::from("/pics/08.png"),
                result: Err("bad".to_owned()),
            },
        );
        let _ = update(
            &mut state,
            AppEvent::ThumbnailDecoded {
                host: ImageHost::Modal,
                path: PathBuf::from("/pics/00.png"),
                result: Ok(decoded(4, 3, (4, 3))),
            },
        );
        let modal = image_modal(&state);
        assert!(modal.thumbnails[Path::new("/pics/07.png")].is_some());
        assert!(modal.thumbnails[Path::new("/pics/08.png")].is_none());
        assert!(!modal.thumbnails.contains_key(Path::new("/pics/00.png")));

        let effects = select_image(&mut state, ImageHost::Modal, 11);
        let Some(Effect::DecodeThumbnails { paths, .. }) = effects.last() else {
            panic!("expected thumbnails");
        };
        assert!(!paths.contains(&PathBuf::from("/pics/07.png")));
        assert!(!paths.contains(&PathBuf::from("/pics/08.png")));
        assert_eq!(paths.len(), 7);
    }

    #[test]
    fn select_image_ignores_out_of_range_and_current() {
        let mut state = gallery_state(&["a.png", "b.png"], 0);
        assert!(update(&mut state, AppEvent::SelectImage(5)).is_empty());
        assert!(update(&mut state, AppEvent::SelectImage(0)).is_empty());
        let effects = update(&mut state, AppEvent::SelectImage(1));
        assert_eq!(image_modal(&state).index, 1);
        assert!(matches!(effects.first(), Some(Effect::DecodeImage { .. })));
    }

    #[test]
    fn filmstrip_range_clamps_to_the_gallery() {
        let gallery: Vec<PathBuf> = (0..20).map(|i| PathBuf::from(format!("{i}"))).collect();
        let at = |index| ImageModalState::new(gallery.clone(), index).filmstrip_range();
        assert_eq!(at(0), 0..9);
        assert_eq!(at(10), 6..15);
        assert_eq!(at(19), 11..20);
        let small = ImageModalState::new(gallery[..3].to_vec(), 1);
        assert_eq!(small.filmstrip_range(), 0..3);
    }

    #[test]
    fn redraw_marks_the_state_dirty() {
        let mut state = new_state();
        state.dirty = false;
        assert!(update(&mut state, AppEvent::Redraw).is_empty());
        assert!(state.dirty);
    }

    #[test]
    fn viewport_change_without_modal_only_stores_the_target() {
        let mut state = new_state();
        let effects = update(
            &mut state,
            AppEvent::ImageViewport {
                width: 0,
                height: 300,
            },
        );
        assert!(effects.is_empty());
        assert_eq!(state.image_target, (1, 300));
    }

    #[test]
    fn key_release_and_repeat_events_are_ignored() {
        for kind in [KeyKind::Release, KeyKind::Repeat] {
            let mut state = new_state();
            let mut ev = KeyInput::new(KeyCode::Char('q'), KeyModifiers::NONE);
            ev.kind = kind;
            let effects = update(&mut state, AppEvent::Key(ev));
            assert!(effects.is_empty());
            assert!(!state.should_quit);
        }
    }

    #[test]
    fn keymap_global_bindings_and_fallbacks() {
        let ctrl_shift = KeyModifiers::CONTROL | KeyModifiers::SHIFT;
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyInput::new(KeyCode::Tab, KeyModifiers::CONTROL)
            ),
            Some(Action::NextTab)
        );
        assert_eq!(
            lookup_key(KeyContext::Explorer, KeyInput::new(KeyCode::Tab, ctrl_shift)),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(KeyContext::Explorer, KeyInput::new(KeyCode::BackTab, ctrl_shift)),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyInput::new(KeyCode::BackTab, KeyModifiers::CONTROL)
            ),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyInput::new(KeyCode::Char('.'), KeyModifiers::ALT)
            ),
            Some(Action::NextTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyInput::new(KeyCode::Char(','), KeyModifiers::ALT)
            ),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::DocumentTab,
                KeyInput::new(KeyCode::Char('1'), KeyModifiers::CONTROL)
            ),
            Some(Action::GoToTab(1))
        );
        for digit in 1u8..=9 {
            let ch = char::from(b'0' + digit);
            assert_eq!(
                lookup_key(
                    KeyContext::Explorer,
                    KeyInput::new(KeyCode::Char(ch), KeyModifiers::ALT)
                ),
                Some(Action::GoToTab(digit))
            );
        }
        assert_eq!(
            lookup_chord(KeyContext::Explorer, 'g', 't'),
            Some(Action::NextTab)
        );
        assert_eq!(
            lookup_chord(KeyContext::Explorer, 'g', 'T'),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_chord(KeyContext::Explorer, 'g', 'g'),
            Some(Action::CursorFirst)
        );
        assert_eq!(
            lookup_chord(KeyContext::DocumentTab, 'g', 'g'),
            Some(Action::ScrollTop)
        );
    }

    #[test]
    fn tab_switching_chords_and_fallbacks_in_update() {
        let mut state = new_state();
        state.tabs.open_doc(PathBuf::from("/tmp/a.md"));
        state.tabs.open_doc(PathBuf::from("/tmp/b.md"));
        state.tabs.select(0);

        let _ = update(&mut state, key_mod(KeyCode::Tab, KeyModifiers::CONTROL));
        assert_eq!(state.tabs.active, 1);

        let _ = update(&mut state, key_mod(KeyCode::Char('.'), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 2);

        let _ = update(&mut state, key(KeyCode::Char('g')));
        let _ = update(&mut state, key(KeyCode::Char('t')));
        assert_eq!(state.tabs.active, 0);

        let _ = update(
            &mut state,
            key_mod(KeyCode::BackTab, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        );
        assert_eq!(state.tabs.active, 2);

        let _ = update(&mut state, key_mod(KeyCode::Char(','), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 1);

        let _ = update(&mut state, key(KeyCode::Char('g')));
        let _ = update(&mut state, key_mod(KeyCode::Char('T'), KeyModifiers::SHIFT));
        assert_eq!(state.tabs.active, 0);

        let _ = update(&mut state, key_mod(KeyCode::Char('9'), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 2);

        let _ = update(&mut state, key_mod(KeyCode::Char('1'), KeyModifiers::CONTROL));
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn pending_prefix_gg_and_one_second_timeout() {
        let clock = Arc::new(FakeClock::new(Instant::now()));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), Arc::clone(&clock) as Arc<dyn Clock>);
        state.explorer.entries = vec![dummy_entry("a"), dummy_entry("b"), dummy_entry("c")];
        state.explorer.cursor = 2;

        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_some());
        clock.advance(Duration::from_millis(999));
        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_none());
        assert_eq!(state.explorer.cursor, 0);

        state.explorer.cursor = 2;
        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_some());
        clock.advance(Duration::from_secs(1));
        let _ = update(&mut state, AppEvent::Tick);
        assert!(state.pending_key.is_none());

        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_some());
        assert_eq!(state.explorer.cursor, 2);
    }

    #[test]
    fn question_mark_opens_help_placeholder_and_dedups() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char('?')));
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(state.tabs.active, 1);
        assert_eq!(state.tabs.active_tab().title, "Help");

        let _ = update(&mut state, key_mod(KeyCode::Char('1'), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 0);

        let _ = update(&mut state, key_mod(KeyCode::Char('?'), KeyModifiers::SHIFT));
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(state.tabs.active, 1);
    }

    #[test]
    fn cli_command_records_history() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "ls -a");
        let effects = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.cli.history, vec!["ls -a"]);
        assert!(state.cli.buffer.is_empty());
        assert_eq!(command_lines(&effects), vec!["ls -a"]);
    }

    #[test]
    fn cli_editing_keys_ascii_and_unicode_graphemes() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "a日🚀");
        state.cli.push_str("e\u{0301}");
        state.cli.push_str("👨‍👩‍👧‍👦");

        assert_eq!(state.cli.cursor, state.cli.buffer.len());
        let end_w = state.cli.cursor_display_width();
        assert!(end_w >= 7);

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日🚀e\u{0301}");

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日🚀");
        assert_eq!(state.cli.cursor_display_width(), 5);

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日");
        assert_eq!(state.cli.cursor_display_width(), 3);

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a");
        assert_eq!(state.cli.cursor_display_width(), 1);

        let _ = update(&mut state, key(KeyCode::Right));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日");

        let _ = update(&mut state, key(KeyCode::Home));
        assert_eq!(state.cli.cursor, 0);
        assert_eq!(state.cli.cursor_display_width(), 0);

        let _ = update(&mut state, key(KeyCode::End));
        assert_eq!(state.cli.cursor, state.cli.buffer.len());

        let _ = update(&mut state, key_mod(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.cursor, 0);

        let _ = update(&mut state, key_mod(KeyCode::Char('e'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.cursor, state.cli.buffer.len());

        let _ = update(&mut state, key(KeyCode::Backspace));
        assert_eq!(state.cli.buffer, "a日🚀e\u{0301}");

        let _ = update(&mut state, key(KeyCode::Backspace));
        assert_eq!(state.cli.buffer, "a日🚀");

        let _ = update(&mut state, key(KeyCode::Home));
        let _ = update(&mut state, key(KeyCode::Delete));
        assert_eq!(state.cli.buffer, "日🚀");
        let _ = update(&mut state, key(KeyCode::Delete));
        assert_eq!(state.cli.buffer, "🚀");
    }

    #[test]
    fn cli_kill_keys_w_u_k() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "cp foo 日本語   ");

        let _ = update(&mut state, key_mod(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, "cp foo ");

        let _ = update(&mut state, key_mod(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, "cp ");

        type_text(&mut state, "alpha beta");
        for _ in 0..4 {
            let _ = update(&mut state, key(KeyCode::Left));
        }
        let _ = update(&mut state, key_mod(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, "cp alpha ");

        let _ = update(&mut state, key(KeyCode::Left));
        let _ = update(&mut state, key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, " ");
        assert_eq!(state.cli.cursor, 0);
    }

    #[test]
    fn cli_paste_replaces_newlines_with_spaces() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "cp  dst");
        for _ in 0..4 {
            let _ = update(&mut state, key(KeyCode::Left));
        }
        let _ = update(&mut state, AppEvent::Paste("a\nb\r\nc\rd".to_owned()));
        assert_eq!(state.cli.buffer, "cp a b c d dst");
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "cp a b c d");
    }

    #[test]
    fn cli_history_dedup_prefix_and_no_mutation() {
        let mut state = new_state();
        for cmd in ["ls -a", "cp a b", "cp a b", "pwd", "cp c d"] {
            let _ = update(&mut state, key(KeyCode::Char(':')));
            type_text(&mut state, cmd);
            let _ = update(&mut state, key(KeyCode::Enter));
        }
        assert_eq!(state.cli.history, vec!["ls -a", "cp a b", "pwd", "cp c d"]);

        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "cp");
        assert!(state.cli.completion.is_some());
        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(state.cli.completion.is_none());

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp c d");

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp a b");

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp a b");

        let _ = update(&mut state, key(KeyCode::Down));
        assert_eq!(state.cli.buffer, "cp c d");

        let _ = update(&mut state, key(KeyCode::Down));
        assert_eq!(state.cli.buffer, "cp");
        assert_eq!(state.cli.history_idx, None);

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp c d");
        let _ = update(&mut state, key(KeyCode::Backspace));
        type_text(&mut state, "z");
        assert_eq!(state.cli.buffer, "cp c z");
        assert_eq!(state.cli.history, vec!["ls -a", "cp a b", "pwd", "cp c d"]);
    }

    #[test]
    fn cli_enter_emits_run_command_raw_line_and_filter_keeps_query() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "  :cp a b  ");
        let effects = update(&mut state, key(KeyCode::Enter));
        assert_eq!(command_lines(&effects), vec!["  :cp a b  "]);
        assert_eq!(state.focus, Focus::Viewport);

        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "   ");
        let empty_effects = update(&mut state, key(KeyCode::Enter));
        assert!(empty_effects.is_empty());

        let _ = update(&mut state, key(KeyCode::Char('/')));
        let _ = update(&mut state, AppEvent::Paste("foo\nbar".to_owned()));
        let filter_effects = update(&mut state, key(KeyCode::Enter));
        assert!(filter_effects.is_empty());
        assert_eq!(state.focus, Focus::Viewport);
        assert_eq!(state.explorer.filter, "foo bar");
    }

    #[test]
    fn commands_typed_over_the_image_modal_run_as_effects_and_keep_the_modal() {
        let mut state = new_state();
        state.overlay = Overlay::Image(ImageModalState::new(
            vec![PathBuf::from("a.png"), PathBuf::from("b.png")],
            1,
        ));
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "mkdir new");
        let effects = update(&mut state, key(KeyCode::Enter));
        assert_eq!(command_lines(&effects), vec!["mkdir new"]);
        assert!(matches!(&state.overlay, Overlay::Image(m) if m.index == 1));
    }

    #[test]
    fn tab_open_dedup_by_canonical_path_and_preserves_state() {
        let mut state = new_state();
        let path = PathBuf::from("/tmp/docs/readme.md");
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: path.clone(),
                canonical: None,
            },
        );
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tabs.active, 1);
        let tab_id = state.tabs.active_id();
        let [Effect::RenderDoc { req, .. }] = effects.as_slice() else {
            panic!("expected one render: {effects:?}");
        };
        let req = *req;
        assert_eq!(
            effects,
            vec![Effect::RenderDoc {
                host: DocHost::Tab(tab_id),
                req,
                path: VPath::local(&path),
                width: state.doc_width(),
                mode: ViewMode::Formatted,
                snapshot: None,
                theme: "terminal".to_owned(),
                hint: crate::state::DocHint::default(),
            }]
        );
        assert!(matches!(
            &state.tabs.active_tab().kind,
            TabKind::Document(doc) if doc.view.loading
        ));

        let body = (0..100).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
        let loaded_effects = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(text::render(&body, 80))),
            },
        );
        assert!(loaded_effects.is_empty());
        if let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind {
            assert!(!doc.view.loading);
            doc.view.scroll = 15;
            doc.view.search.query = "rust".to_owned();
            doc.view.toc_visible = true;
        }

        let _ = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/other.md"),
                canonical: None,
            },
        );
        assert_eq!(state.tabs.len(), 3);
        assert_eq!(state.tabs.active, 2);

        let dedup_effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/docs/../docs/readme.md"),
                canonical: None,
            },
        );
        assert!(dedup_effects.is_empty());
        assert_eq!(state.tabs.len(), 3);
        assert_eq!(state.tabs.active, 1);
        assert_eq!(state.tabs.active_id(), tab_id);
        match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => {
                assert_eq!(doc.view.scroll, 15);
                assert_eq!(doc.view.search.query, "rust");
                assert!(doc.view.toc_visible);
                assert!(!doc.view.loading);
            }
            _ => panic!("expected document tab"),
        }

        let symlink_effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/link.md"),
                canonical: Some(PathBuf::from("/tmp/docs/readme.md")),
            },
        );
        assert!(symlink_effects.is_empty());
        assert_eq!(state.tabs.len(), 3);
        assert_eq!(state.tabs.active_id(), tab_id);
    }

    #[test]
    fn tab_close_active_non_active_last_and_explorer() {
        let mut state = new_state();
        let id_a = state.tabs.open_doc(PathBuf::from("/tmp/a.md"));
        let id_b = state.tabs.open_doc(PathBuf::from("/tmp/b.md"));
        let id_c = state.tabs.open_doc(PathBuf::from("/tmp/c.md"));
        assert_eq!(state.tabs.len(), 4);
        assert_eq!(state.tabs.active_id(), id_c);

        let eff = update(&mut state, AppEvent::CloseTab { id: id_a });
        assert!(eff.is_empty());
        assert_eq!(state.tabs.len(), 3);
        assert_eq!(state.tabs.active_id(), id_c);
        assert_eq!(state.tabs.active, 2);

        assert!(state.tabs.select_by_id(id_b));
        let eff = update(&mut state, AppEvent::CloseTab { id: id_c });
        assert!(eff.is_empty());
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tabs.active_id(), id_b);
        assert_eq!(state.tabs.active, 1);

        let id_d = state.tabs.open_doc(PathBuf::from("/tmp/d.md"));
        assert_eq!(state.tabs.active_id(), id_d);
        let eff = update(&mut state, key(KeyCode::Char('q')));
        assert!(eff.is_empty());
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tabs.active_id(), id_b);

        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "q");
        let _ = update(&mut state, key(KeyCode::Enter));
        assert!(!state.should_quit);
        assert_eq!(state.tabs.len(), 1);
        assert!(state.tabs.is_explorer_active());

        let explorer_id = state.tabs.active_id();
        let eff = update(&mut state, AppEvent::CloseTab { id: explorer_id });
        assert!(eff.is_empty());
        assert_eq!(state.tabs.len(), 1);
        assert!(state.tabs.is_explorer_active());
    }

    #[test]
    fn tab_wraparound_alt_9_and_tab_number() {
        let mut state = new_state();
        for i in 1..=10 {
            state.tabs.open_doc(PathBuf::from(format!("/tmp/doc{i}.md")));
        }
        assert_eq!(state.tabs.len(), 11);
        state.tabs.select(0);

        let eff = update(
            &mut state,
            key_mod(KeyCode::BackTab, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        );
        assert!(eff.is_empty());
        assert_eq!(state.tabs.active, 10);

        let eff = update(&mut state, key_mod(KeyCode::Tab, KeyModifiers::CONTROL));
        assert!(eff.is_empty());
        assert_eq!(state.tabs.active, 0);

        let eff = update(&mut state, key_mod(KeyCode::Char('9'), KeyModifiers::ALT));
        assert!(eff.is_empty());
        assert_eq!(state.tabs.active, 10);

        let eff = update(&mut state, key_mod(KeyCode::Char('5'), KeyModifiers::ALT));
        assert!(eff.is_empty());
        assert_eq!(state.tabs.active, 4);

        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "tab 11");
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.tabs.active, 10);

        let mut small = new_state();
        small.tabs.open_doc(PathBuf::from("/tmp/x.md"));
        small.tabs.open_doc(PathBuf::from("/tmp/y.md"));
        small.tabs.select(0);
        let eff = update(&mut small, key_mod(KeyCode::Char('9'), KeyModifiers::ALT));
        assert!(eff.is_empty());
        assert_eq!(small.tabs.active, 2);

        let eff = update(&mut small, key_mod(KeyCode::Char('5'), KeyModifiers::ALT));
        assert!(eff.is_empty());
        assert_eq!(small.tabs.active, 2);
    }

    #[test]
    fn tab_switching_never_emits_render_effect() {
        let mut state = new_state();
        let id1 = state.tabs.open_doc(PathBuf::from("/tmp/one.md"));
        let id2 = state.tabs.open_doc(PathBuf::from("/tmp/two.md"));
        let _ = state.tabs.set_loading(id1, false);
        let _ = state.tabs.set_loading(id2, false);

        if let Some(tab) = state.tabs.get_mut(id1)
            && let TabKind::Document(doc) = &mut tab.kind
        {
            doc.view.scroll = 7;
        }
        if let Some(tab) = state.tabs.get_mut(id2)
            && let TabKind::Document(doc) = &mut tab.kind
        {
            doc.view.scroll = 21;
        }

        let switch_events = [
            key_mod(KeyCode::Tab, KeyModifiers::CONTROL),
            key_mod(KeyCode::BackTab, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
            key_mod(KeyCode::Char('.'), KeyModifiers::ALT),
            key_mod(KeyCode::Char(','), KeyModifiers::ALT),
            key_mod(KeyCode::Char('1'), KeyModifiers::ALT),
            key_mod(KeyCode::Char('2'), KeyModifiers::ALT),
            key_mod(KeyCode::Char('3'), KeyModifiers::ALT),
            key_mod(KeyCode::Char('9'), KeyModifiers::ALT),
            key_mod(KeyCode::Char('1'), KeyModifiers::CONTROL),
        ];
        for ev in switch_events {
            let effects = update(&mut state, ev);
            assert!(effects.is_empty(), "tab switch must not emit effects");
        }

        let eff_g = update(&mut state, key(KeyCode::Char('g')));
        let eff_t = update(&mut state, key(KeyCode::Char('t')));
        assert!(eff_g.is_empty());
        assert!(eff_t.is_empty());

        assert!(matches!(
            &state.tabs.get(id1).expect("tab1").kind,
            TabKind::Document(doc) if doc.view.scroll == 7 && !doc.view.loading
        ));
        assert!(matches!(
            &state.tabs.get(id2).expect("tab2").kind,
            TabKind::Document(doc) if doc.view.scroll == 21 && !doc.view.loading
        ));
    }

    #[test]
    fn output_tab_is_reusable_and_resets_scroll_on_replace() {
        let mut state = new_state();
        let eff = update(
            &mut state,
            AppEvent::ShowOutput {
                command: "ls -la".to_owned(),
                lines: vec!["line 1".to_owned(), "line 2".to_owned()],
            },
        );
        assert!(eff.is_empty());
        assert_eq!(state.tabs.len(), 2);
        let out_id = state.tabs.output_tab_id().expect("output tab");
        assert_eq!(state.tabs.active_id(), out_id);

        let _ = update(&mut state, key(KeyCode::Char('j')));
        assert!(matches!(
            &state.tabs.active_tab().kind,
            TabKind::Output(out) if out.scroll == 1
        ));

        let _ = update(&mut state, key_mod(KeyCode::Char('1'), KeyModifiers::ALT));
        assert!(state.tabs.is_explorer_active());

        let eff = update(
            &mut state,
            AppEvent::ShowOutput {
                command: "grep foo".to_owned(),
                lines: vec!["match 1".to_owned(), "match 2".to_owned(), "match 3".to_owned()],
            },
        );
        assert!(eff.is_empty());
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tabs.output_tab_id(), Some(out_id));
        assert_eq!(state.tabs.active_id(), out_id);
        match &state.tabs.active_tab().kind {
            TabKind::Output(out) => {
                assert_eq!(out.command, "grep foo");
                assert_eq!(out.lines.len(), 3);
                assert_eq!(out.scroll, 0);
            }
            _ => panic!("expected output tab"),
        }

        let _ = update(&mut state, key(KeyCode::Char('q')));
        assert_eq!(state.tabs.output_tab_id(), None);
        assert_eq!(state.tabs.len(), 1);
    }

    fn dummy_dir_entry(name: &str, path: &str) -> Entry {
        Entry {
            name: name.to_owned(),
            path: PathBuf::from(path),
            kind: EntryKind::Dir,
            size: Some(0),
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: None,
        }
    }

    fn load_req(effects: &[Effect]) -> (ReqId, PathBuf) {
        match effects {
            [Effect::LoadDir { req, path, .. }] => (*req, path.path.clone()),
            other => panic!("expected one LoadDir, got {other:?}"),
        }
    }

    fn finish_load(state: &mut AppState, req: ReqId, path: &str) -> Vec<Effect> {
        update(
            state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local(path),
                result: Ok(Vec::new()),
            },
        )
    }

    #[test]
    fn navigate_event_loads_absolute_relative_and_tilde_paths() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/root");
        state.config.home_dir = Some(PathBuf::from("/home/me"));

        let (_, path) = load_req(&update(
            &mut state,
            AppEvent::Navigate(PathBuf::from("/usr/share")),
        ));
        assert_eq!(path, PathBuf::from("/usr/share"));
        let (_, path) = load_req(&update(&mut state, AppEvent::Navigate(PathBuf::from("sub"))));
        assert_eq!(path, PathBuf::from("/root/sub"));
        let (_, path) = load_req(&update(&mut state, AppEvent::Navigate(PathBuf::from("~/docs"))));
        assert_eq!(path, PathBuf::from("/home/me/docs"));
    }

    #[test]
    fn navigate_event_switches_to_explorer_tab_and_closes_image_modal() {
        let mut state = new_state();
        let _ = state.tabs.open_doc(PathBuf::from("/tmp/a.md"));
        assert!(!state.tabs.is_explorer_active());
        let effects = update(&mut state, AppEvent::Navigate(PathBuf::from("/var")));
        assert_eq!(load_req(&effects).1, PathBuf::from("/var"));
        assert!(state.tabs.is_explorer_active());

        state.overlay = Overlay::Image(ImageModalState::new(vec![PathBuf::from("/tmp/a.png")], 0));
        let _ = update(&mut state, AppEvent::Navigate(PathBuf::from("/opt")));
        assert_eq!(state.overlay, Overlay::None);
    }

    #[test]
    fn history_back_and_forward_follow_successful_loads_only() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/a");
        assert!(update(&mut state, AppEvent::Action(Action::HistoryBack)).is_empty());

        let (req, _) = load_req(&update(&mut state, AppEvent::Navigate(PathBuf::from("/b"))));
        let _ = finish_load(&mut state, req, "/b");
        let (req, _) = load_req(&update(&mut state, AppEvent::Navigate(PathBuf::from("/c"))));
        let _ = finish_load(&mut state, req, "/c");
        assert!(state.explorer.history.can_go_back());
        assert!(!state.explorer.history.can_go_forward());

        let (req, path) = load_req(&update(&mut state, key_mod(KeyCode::Left, KeyModifiers::ALT)));
        assert_eq!(path, PathBuf::from("/b"));
        let _ = finish_load(&mut state, req, "/b");
        assert_eq!(state.explorer.cwd, VPath::local("/b"));
        assert_eq!(
            state.explorer.history.peek(NavMove::Back),
            Some(&VPath::local("/a"))
        );
        assert_eq!(
            state.explorer.history.peek(NavMove::Forward),
            Some(&VPath::local("/c"))
        );

        let (req, path) = load_req(&update(&mut state, AppEvent::Action(Action::HistoryBack)));
        assert_eq!(path, PathBuf::from("/a"));
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/a"),
                result: Err("permission denied".to_owned()),
            },
        );
        assert_eq!(state.explorer.cwd, VPath::local("/b"));
        assert_eq!(
            state.explorer.history.peek(NavMove::Back),
            Some(&VPath::local("/a"))
        );

        let (req, path) = load_req(&update(&mut state, key_mod(KeyCode::Right, KeyModifiers::ALT)));
        assert_eq!(path, PathBuf::from("/c"));
        let _ = finish_load(&mut state, req, "/c");
        assert!(!state.explorer.history.can_go_forward());
        assert_eq!(
            state.explorer.history.peek(NavMove::Back),
            Some(&VPath::local("/b"))
        );

        let (req, _) = load_req(&update(&mut state, AppEvent::Action(Action::Reload)));
        let _ = finish_load(&mut state, req, "/c");
        assert_eq!(
            state.explorer.history.peek(NavMove::Back),
            Some(&VPath::local("/b"))
        );
    }

    #[test]
    fn history_back_to_an_ancestor_selects_the_folder_just_left() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/a");
        let (req, _) = load_req(&update(&mut state, AppEvent::Navigate(PathBuf::from("/a/b/c"))));
        let _ = finish_load(&mut state, req, "/a/b/c");
        let (req, _) = load_req(&update(&mut state, AppEvent::Action(Action::HistoryBack)));
        assert_eq!(state.explorer.pending_select.as_deref(), Some("b"));
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/a"),
                result: Ok(vec![dummy_dir_entry("x", "/a/x"), dummy_dir_entry("b", "/a/b")]),
            },
        );
        assert_eq!(state.explorer.selected_name(), Some("b"));
        let _ = update(&mut state, AppEvent::Action(Action::HistoryForward));
        assert_eq!(state.explorer.pending_select, None);
    }

    #[test]
    fn stale_history_load_does_not_move_history() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/a");
        let (req, _) = load_req(&update(&mut state, AppEvent::Navigate(PathBuf::from("/b"))));
        let _ = finish_load(&mut state, req, "/b");

        let (stale, _) = load_req(&update(&mut state, AppEvent::Action(Action::HistoryBack)));
        let (req, _) = load_req(&update(&mut state, AppEvent::Navigate(PathBuf::from("/c"))));
        assert!(finish_load(&mut state, stale, "/a").is_empty());
        let _ = finish_load(&mut state, req, "/c");
        assert_eq!(
            state.explorer.history.peek(NavMove::Back),
            Some(&VPath::local("/b"))
        );
        assert!(!state.explorer.history.can_go_forward());
    }

    #[test]
    fn select_tab_event_switches_by_id_and_closes_image_modal() {
        let mut state = new_state();
        let doc = state.tabs.open_doc(PathBuf::from("/tmp/a.md"));
        let explorer = state.tabs.tabs[0].id;
        state.dirty = false;
        let _ = update(&mut state, AppEvent::SelectTab(explorer));
        assert!(state.tabs.is_explorer_active());
        assert!(state.dirty);

        state.overlay = Overlay::Image(ImageModalState::new(vec![PathBuf::from("/tmp/a.png")], 0));
        let _ = update(&mut state, AppEvent::SelectTab(doc));
        assert_eq!(state.tabs.active_id(), doc);
        assert_eq!(state.overlay, Overlay::None);
    }

    #[test]
    fn action_event_dispatches_like_its_key_binding() {
        let mut state = new_state();
        let _ = update(&mut state, AppEvent::Action(Action::FocusCliFilter));
        assert_eq!(state.focus, Focus::Cli(CliMode::Filter));
        let _ = update(&mut state, key(KeyCode::Esc));
        let effects = update(&mut state, AppEvent::Action(Action::ToggleHidden));
        assert!(state.explorer.show_hidden);
        assert!(matches!(effects.as_slice(), [Effect::LoadDir { .. }]));
    }

    #[test]
    fn rapid_cd_drops_stale_result_and_applies_second() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/root");
        state.explorer.entries = vec![
            dummy_dir_entry("first", "/root/first"),
            dummy_dir_entry("second", "/root/second"),
        ];

        state.explorer.cursor = 0;
        let eff1 = update(&mut state, key(KeyCode::Enter));
        let req1 = match eff1.as_slice() {
            [Effect::LoadDir { req, path, .. }] => {
                assert_eq!(path.path, PathBuf::from("/root/first"));
                *req
            }
            other => panic!("expected LoadDir, got {other:?}"),
        };

        state.explorer.cursor = 1;
        let eff2 = update(&mut state, key(KeyCode::Enter));
        let req2 = match eff2.as_slice() {
            [Effect::LoadDir { req, path, .. }] => {
                assert_eq!(path.path, PathBuf::from("/root/second"));
                *req
            }
            other => panic!("expected LoadDir, got {other:?}"),
        };

        state.dirty = false;
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req: req1,
                path: VPath::local("/root/first"),
                result: Ok(vec![dummy_entry("from_first.txt")]),
            },
        );
        assert!(!state.dirty);
        assert_eq!(state.explorer.cwd.path, PathBuf::from("/root"));

        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req: req2,
                path: VPath::local("/root/second"),
                result: Ok(vec![dummy_entry("from_second.txt")]),
            },
        );
        assert!(state.dirty);
        assert_eq!(state.explorer.cwd.path, PathBuf::from("/root/second"));
        assert_eq!(state.explorer.entries.len(), 1);
        assert_eq!(state.explorer.entries[0].name, "from_second.txt");
    }

    #[test]
    fn reload_restores_cursor_to_previous_name() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/work");
        state.explorer.entries = vec![dummy_entry("a.txt"), dummy_entry("b.txt"), dummy_entry("c.txt")];
        state.explorer.cursor = 1;

        let effects = update(&mut state, key(KeyCode::Char('r')));
        let req = match effects.as_slice() {
            [Effect::LoadDir { req, path, .. }] => {
                assert_eq!(path.path, PathBuf::from("/work"));
                *req
            }
            other => panic!("expected LoadDir, got {other:?}"),
        };

        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/work"),
                result: Ok(vec![
                    dummy_entry("0.txt"),
                    dummy_entry("a.txt"),
                    dummy_entry("b.txt"),
                    dummy_entry("c.txt"),
                ]),
            },
        );
        assert_eq!(state.explorer.cursor, 2);
        assert_eq!(state.explorer.selected_name(), Some("b.txt"));
    }

    #[test]
    fn parent_dir_restores_cursor_to_child_dir_just_left() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/work/sub");
        state.explorer.entries = vec![dummy_entry("inside.txt")];

        let effects = update(&mut state, key(KeyCode::Backspace));
        let req = match effects.as_slice() {
            [Effect::LoadDir { req, path, .. }] => {
                assert_eq!(path.path, PathBuf::from("/work"));
                *req
            }
            other => panic!("expected LoadDir, got {other:?}"),
        };

        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/work"),
                result: Ok(vec![
                    dummy_dir_entry("alpha", "/work/alpha"),
                    dummy_dir_entry("sub", "/work/sub"),
                    dummy_dir_entry("zeta", "/work/zeta"),
                ]),
            },
        );
        assert_eq!(state.explorer.cwd.path, PathBuf::from("/work"));
        assert_eq!(state.explorer.cursor, 1);
        assert_eq!(state.explorer.selected_name(), Some("sub"));
    }

    #[test]
    fn permission_denied_keeps_old_cwd_and_listing_with_error() {
        let mut state = new_state();
        state.explorer.cwd = VPath::local("/work");
        state.explorer.entries = vec![
            dummy_dir_entry("secret", "/work/secret"),
            dummy_entry("readme.md"),
        ];
        state.explorer.cursor = 0;

        let effects = update(&mut state, key(KeyCode::Enter));
        let req = match effects.as_slice() {
            [Effect::LoadDir { req, path, .. }] => {
                assert_eq!(path.path, PathBuf::from("/work/secret"));
                *req
            }
            other => panic!("expected LoadDir, got {other:?}"),
        };

        state.dirty = false;
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/work/secret"),
                result: Err("/work/secret: Permission denied".to_owned()),
            },
        );
        assert!(state.dirty);
        assert_eq!(state.explorer.cwd.path, PathBuf::from("/work"));
        assert_eq!(state.explorer.entries.len(), 2);
        assert_eq!(state.explorer.entries[0].name, "secret");
        let msg = state.status.message.as_ref().expect("error status");
        assert_eq!(msg.level, MessageLevel::Error);
        assert!(msg.text.contains("Permission denied"));
    }

    #[test]
    fn explorer_navigation_keys_clamping_and_scroll_follow() {
        let mut state = new_state();
        state.viewport_size = (100, 14); // visible rows = 14 - 4 = 10
        state.explorer.entries = (0..30)
            .map(|i| dummy_entry(&format!("file_{i:02}.txt")))
            .collect();

        // j / Down move down and scroll follows after row 9
        for _ in 0..12 {
            let _ = update(&mut state, key(KeyCode::Char('j')));
        }
        assert_eq!(state.explorer.cursor, 12);
        assert_eq!(state.explorer.scroll, 3);

        let _ = update(&mut state, key(KeyCode::Down));
        assert_eq!(state.explorer.cursor, 13);
        assert_eq!(state.explorer.scroll, 4);

        // k / Up move up and scroll follows when cursor passes scroll top
        for _ in 0..10 {
            let _ = update(&mut state, key(KeyCode::Char('k')));
        }
        assert_eq!(state.explorer.cursor, 3);
        assert_eq!(state.explorer.scroll, 3);

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.explorer.cursor, 2);
        assert_eq!(state.explorer.scroll, 2);

        // Clamp at top
        for _ in 0..5 {
            let _ = update(&mut state, key(KeyCode::Char('k')));
        }
        assert_eq!(state.explorer.cursor, 0);
        assert_eq!(state.explorer.scroll, 0);
        state.dirty = false;
        let _ = update(&mut state, key(KeyCode::Char('k')));
        assert!(!state.dirty);

        // Ctrl+D / Ctrl+U half-page (step = 5)
        let _ = update(&mut state, key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL));
        assert_eq!(state.explorer.cursor, 5);
        assert_eq!(state.explorer.scroll, 0);
        let _ = update(&mut state, key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL));
        assert_eq!(state.explorer.cursor, 10);
        assert_eq!(state.explorer.scroll, 1);
        let _ = update(&mut state, key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(state.explorer.cursor, 5);
        assert_eq!(state.explorer.scroll, 1);

        // PgDn / PgUp full-page (step = 10)
        let _ = update(&mut state, key(KeyCode::PageDown));
        assert_eq!(state.explorer.cursor, 15);
        assert_eq!(state.explorer.scroll, 6);
        let _ = update(&mut state, key(KeyCode::PageDown));
        assert_eq!(state.explorer.cursor, 25);
        assert_eq!(state.explorer.scroll, 16);
        let _ = update(&mut state, key(KeyCode::PageDown));
        assert_eq!(state.explorer.cursor, 29);
        assert_eq!(state.explorer.scroll, 20);
        let _ = update(&mut state, key(KeyCode::PageUp));
        assert_eq!(state.explorer.cursor, 19);
        assert_eq!(state.explorer.scroll, 19);

        // gg / Home -> first, G / End -> last with scroll-follow
        let _ = update(&mut state, key(KeyCode::Char('g')));
        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert_eq!(state.explorer.cursor, 0);
        assert_eq!(state.explorer.scroll, 0);

        let _ = update(&mut state, key(KeyCode::Char('G')));
        assert_eq!(state.explorer.cursor, 29);
        assert_eq!(state.explorer.scroll, 20);

        let _ = update(&mut state, key(KeyCode::Home));
        assert_eq!(state.explorer.cursor, 0);
        assert_eq!(state.explorer.scroll, 0);

        let _ = update(&mut state, key(KeyCode::End));
        assert_eq!(state.explorer.cursor, 29);
        assert_eq!(state.explorer.scroll, 20);
    }

    #[test]
    fn explorer_navigation_on_empty_dir_is_safe_noop() {
        let mut state = new_state();
        state.viewport_size = (80, 20);
        state.dirty = false;
        for ev in [
            key(KeyCode::Char('j')),
            key(KeyCode::Char('k')),
            key(KeyCode::Char('G')),
            key(KeyCode::Home),
            key(KeyCode::End),
            key(KeyCode::PageDown),
            key(KeyCode::PageUp),
            key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL),
            key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL),
            key(KeyCode::Enter),
        ] {
            let effects = update(&mut state, ev);
            assert!(effects.is_empty());
        }
        assert_eq!(state.explorer.cursor, 0);
        assert_eq!(state.explorer.scroll, 0);
        assert!(!state.dirty);
    }

    #[test]
    fn explorer_open_file_handles_text_broken_link_and_errors() {
        let mut state = new_state();
        let mut broken = dummy_entry("bad_link");
        broken.kind = EntryKind::Link {
            target_is_dir: false,
            broken: true,
        };
        let mut err_entry = dummy_entry("unreadable");
        err_entry.error = Some("Permission denied".to_owned());

        state.explorer.entries = vec![dummy_entry("notes.txt"), broken, err_entry];

        state.dirty = false;
        let effects = update(&mut state, key(KeyCode::Enter));
        assert!(state.dirty);
        assert_eq!(state.tabs.len(), 2);
        assert!(matches!(
            effects.as_slice(),
            [Effect::RenderDoc { path, .. }] if path.path == Path::new("/tmp/notes.txt")
        ));

        let _ = update(&mut state, key(KeyCode::Char('q')));
        state.explorer.cursor = 1;
        let effects = update(&mut state, key(KeyCode::Char('l')));
        assert!(effects.is_empty());
        let msg = state.status.message.as_ref().expect("broken link error");
        assert_eq!(msg.level, MessageLevel::Error);
        assert!(msg.text.contains("bad_link"));

        state.explorer.cursor = 2;
        let effects = update(&mut state, key(KeyCode::Right));
        assert!(effects.is_empty());
        let msg = state.status.message.as_ref().expect("entry error");
        assert_eq!(msg.level, MessageLevel::Error);
        assert!(msg.text.contains("Permission denied"));
    }

    fn numbered_doc(count: usize, width: usize) -> clifexp_render::doc::StyledDoc {
        let body = (0..count)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        text::render(&body, width)
    }

    fn render_effect(effects: &[Effect]) -> (TabId, ReqId, usize) {
        let [
            Effect::RenderDoc {
                host: DocHost::Tab(tab_id),
                req,
                width,
                ..
            },
        ] = effects
        else {
            panic!("expected one RenderDoc: {effects:?}");
        };
        (*tab_id, *req, *width)
    }

    fn rendered(doc: clifexp_render::doc::StyledDoc) -> RenderedDoc {
        let source: Arc<[u8]> = Arc::from(doc.plain_text().into_bytes());
        RenderedDoc {
            doc,
            source,
            ..RenderedDoc::default()
        }
    }

    fn error_text(state: &AppState) -> Option<&str> {
        state
            .status
            .message
            .as_ref()
            .filter(|m| m.level == MessageLevel::Error)
            .map(|m| m.text.as_str())
    }

    fn grep_output(state: &mut AppState) {
        let lines = vec![
            "$ grep -rn needle".to_owned(),
            "/w/a.md:42:needle".to_owned(),
            "/w/sub".to_owned(),
            "grep: /w/locked: permission denied".to_owned(),
        ];
        let _ = state.tabs.open_or_replace_output("grep -rn needle", lines);
        if let TabKind::Output(out) = &mut state.tabs.active_tab_mut().kind {
            out.links = vec![
                OutputLink {
                    line: 1,
                    path: PathBuf::from("/w/a.md"),
                    line_number: Some(42),
                },
                OutputLink {
                    line: 2,
                    path: PathBuf::from("/w/sub"),
                    line_number: None,
                },
            ];
            out.cursor = 1;
        }
    }

    fn output_cursor(state: &AppState) -> usize {
        match &state.tabs.active_tab().kind {
            TabKind::Output(out) => out.cursor,
            _ => panic!("expected the Output tab"),
        }
    }

    fn resolve_link(
        state: &mut AppState,
        effects: &[Effect],
        resolved: ResolvedOpen,
    ) -> (OpenMode, Vec<Effect>) {
        let [
            Effect::ResolveOpen {
                req,
                path,
                display,
                mode,
            },
        ] = effects
        else {
            panic!("expected ResolveOpen: {effects:?}");
        };
        let effects = update(
            state,
            AppEvent::OpenResolved {
                req: *req,
                path: path.clone(),
                display: display.clone(),
                mode: *mode,
                resolved: Ok(resolved),
            },
        );
        (*mode, effects)
    }

    const MARKDOWN_FILE: ResolvedOpen = ResolvedOpen::File {
        target: OpenTarget::Markdown,
        size: 100,
        image_dimensions: None,
    };

    #[test]
    fn enter_on_a_grep_line_opens_a_source_tab_centered_on_that_line() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        grep_output(&mut state);
        let effects = update(&mut state, key(KeyCode::Enter));
        let (mode, effects) = resolve_link(&mut state, &effects, MARKDOWN_FILE);
        assert_eq!(mode, OpenMode::Link(Some(41)));
        assert_eq!(rendered_mode(&effects), Some(ViewMode::Source));
        let (tab_id, req, _) = render_effect(&effects);
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(numbered_doc(200, 100))),
            },
        );
        let rows = state.doc_rows();
        let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind else {
            panic!("expected the document tab");
        };
        assert_eq!(doc.view.scroll, 41 - rows / 2);
        assert_eq!(doc.view.target, None);
        let _ = doc.view.scroll_to(0, rows);

        let _ = state.tabs.prev();
        let effects = update(&mut state, key(KeyCode::Enter));
        let (_, effects) = resolve_link(&mut state, &effects, MARKDOWN_FILE);
        assert!(effects.is_empty());
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected the document tab again");
        };
        assert_eq!(doc.view.scroll, 41 - rows / 2);
    }

    #[test]
    fn enter_on_a_find_directory_changes_the_cwd_and_focuses_the_explorer() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        grep_output(&mut state);
        let _ = update(&mut state, key(KeyCode::Char('j')));
        assert_eq!(output_cursor(&state), 2);
        let effects = update(&mut state, key(KeyCode::Enter));
        let (mode, effects) = resolve_link(&mut state, &effects, ResolvedOpen::Directory);
        assert_eq!(mode, OpenMode::Link(None));
        assert!(state.tabs.is_explorer_active());
        assert!(effects.iter().any(
            |effect| matches!(effect, Effect::LoadDir { path, .. } if path.path == Path::new("/w/sub"))
        ));
    }

    #[test]
    fn the_output_cursor_moves_clamps_follows_search_and_clicks() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        grep_output(&mut state);
        let _ = update(&mut state, key(KeyCode::Char('G')));
        assert_eq!(output_cursor(&state), 3);
        let effects = update(&mut state, key(KeyCode::Enter));
        assert!(effects.is_empty());
        assert_eq!(status_text(&state).as_deref(), Some(output_links::NO_LINK));
        let _ = update(&mut state, key(KeyCode::Char('j')));
        assert_eq!(output_cursor(&state), 3);
        let _ = update(&mut state, key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(output_cursor(&state), 0);
        let _ = update(&mut state, key(KeyCode::Char('k')));
        assert_eq!(output_cursor(&state), 0);
        type_text(&mut state, "/sub");
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(output_cursor(&state), 2);
        let _ = update(&mut state, AppEvent::OutputLineClicked { line: 1, open: false });
        assert_eq!(output_cursor(&state), 1);
        let effects = update(&mut state, AppEvent::OutputLineClicked { line: 1, open: true });
        assert!(matches!(
            effects.as_slice(),
            [Effect::ResolveOpen {
                mode: OpenMode::Link(Some(41)),
                ..
            }]
        ));
        let effects = command(&mut state, ":open");
        assert!(matches!(
            effects.as_slice(),
            [Effect::ResolveOpen {
                mode: OpenMode::Link(Some(41)),
                ..
            }]
        ));
    }

    #[test]
    fn output_without_links_keeps_plain_scrolling_and_enter_does_nothing() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        let lines = (0..60).map(|n| format!("row {n}")).collect();
        let _ = state.tabs.open_or_replace_output("ls -l", lines);
        let _ = update(&mut state, key(KeyCode::Char('j')));
        let TabKind::Output(out) = &state.tabs.active_tab().kind else {
            panic!("expected the Output tab");
        };
        assert_eq!((out.scroll, out.cursor, out.link_cursor()), (1, 0, None));
        assert!(update(&mut state, key(KeyCode::Enter)).is_empty());
    }

    #[test]
    fn a_desktop_link_opens_a_window_centered_on_the_line() {
        let mut state = desktop_state();
        grep_output(&mut state);
        let effects = update(&mut state, key(KeyCode::Enter));
        let (_, effects) = resolve_link(&mut state, &effects, MARKDOWN_FILE);
        assert_eq!(rendered_mode(&effects), Some(ViewMode::Source));
        let (id, req, _) = window_effect(&effects);
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Window(id),
                req,
                result: Ok(rendered(numbered_doc(200, 100))),
            },
        );
        let window = state.windows.get(id).expect("window is open");
        assert_eq!(window.view.scroll, 41 - window.rows / 2);
    }

    fn window_effect(effects: &[Effect]) -> (DocWindowId, ReqId, usize) {
        let [
            Effect::RenderDoc {
                host: DocHost::Window(id),
                req,
                width,
                ..
            },
        ] = effects
        else {
            panic!("expected one window RenderDoc: {effects:?}");
        };
        (*id, *req, *width)
    }

    fn desktop_state() -> AppState {
        let mut state = new_state();
        state.windows_supported = true;
        state.explorer.entries = (0..10).map(|n| dummy_entry(&format!("doc{n}.md"))).collect();
        state
    }

    fn open_window_at(state: &mut AppState, cursor: usize) -> Vec<Effect> {
        state.explorer.cursor = cursor;
        update(state, key(KeyCode::Enter))
    }

    fn status_text(state: &AppState) -> Option<String> {
        state.status.message.as_ref().map(|message| message.text.clone())
    }

    fn command(state: &mut AppState, line: &str) -> Vec<Effect> {
        ui_commands::dispatch(state, line).unwrap_or_else(|| panic!("`{line}` is not a UI command"))
    }

    fn rendered_mode(effects: &[Effect]) -> Option<ViewMode> {
        match effects {
            [Effect::RenderDoc { mode, .. }] => Some(*mode),
            _ => None,
        }
    }

    #[test]
    fn v_and_view_switch_a_tui_document_tab_and_keep_its_width() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.md"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(numbered_doc(100, 100))),
            },
        );
        let effects = update(&mut state, key(KeyCode::Char('v')));
        assert_eq!(rendered_mode(&effects), Some(ViewMode::Source));
        assert_eq!(render_effect(&effects).2, 100);
        let effects = command(&mut state, ":view toggle");
        assert_eq!(rendered_mode(&effects), Some(ViewMode::Formatted));
        assert!(command(&mut state, ":view formatted").is_empty());
        let effects = command(&mut state, ":view source");
        assert_eq!(rendered_mode(&effects), Some(ViewMode::Source));
        assert!(command(&mut state, ":view sideways").is_empty());
        assert_eq!(status_text(&state).as_deref(), Some(ui_commands::VIEW_USAGE));

        let _ = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/main.rs"),
                canonical: None,
            },
        );
        assert!(update(&mut state, key(KeyCode::Char('v'))).is_empty());
        assert_eq!(
            status_text(&state).as_deref(),
            Some("only source view is available")
        );
    }

    #[test]
    fn v_switches_document_window_modes_for_markdown_and_pdf() {
        let mut state = desktop_state();
        state.explorer.entries.push(dummy_entry("report.pdf"));
        let (id, _, _) = window_effect(&open_window_at(&mut state, 0));
        let press = |state: &mut AppState, id| {
            update(
                state,
                AppEvent::DocWindowKey {
                    id,
                    key: KeyInput::new(KeyCode::Char('v'), KeyModifiers::NONE),
                },
            )
        };
        let effects = press(&mut state, id);
        assert!(matches!(
            effects.as_slice(),
            [Effect::RenderDoc { host: DocHost::Window(w), mode: ViewMode::Source, .. }] if *w == id
        ));
        assert_eq!(state.windows.get(id).map(|w| w.view.mode), Some(ViewMode::Source));
        let effects = update(
            &mut state,
            AppEvent::SetDocView {
                host: Some(DocHost::Window(id)),
                mode: ViewMode::Formatted,
            },
        );
        assert_eq!(rendered_mode(&effects), Some(ViewMode::Formatted));

        let pdf_effects = open_window_at(&mut state, 10);
        let pdf = pdf_effects
            .iter()
            .find_map(|eff| match eff {
                Effect::OpenPdfRaster {
                    host: DocHost::Window(w),
                    ..
                } => Some(*w),
                _ => None,
            })
            .expect("pdf raster open effect");
        assert_eq!(state.windows.get(pdf).map(|w| w.view.mode), Some(ViewMode::Page));
        let _ = press(&mut state, pdf);
        assert_eq!(state.windows.get(pdf).map(|w| w.view.mode), Some(ViewMode::Text));
        let _ = press(&mut state, pdf);
        assert_eq!(state.windows.get(pdf).map(|w| w.view.mode), Some(ViewMode::Page));
    }

    #[test]
    fn view_on_the_desktop_switches_the_pane_and_reloads_its_document_peek() {
        let mut state = desktop_state();
        state.viewport_size = (120, 30);
        state.explorer.preview.path = Some(VPath::local("/tmp/doc0.md"));
        state.explorer.preview.content = Some(PreviewContent::Text {
            lines: Vec::new(),
            truncated: false,
        });
        let _ = command(&mut state, ":view source");
        assert_eq!(state.explorer.preview.doc.mode, ViewMode::Source);
        assert!(state.explorer.preview.pending_path.is_some());
        let _ = update(
            &mut state,
            AppEvent::SetDocView {
                host: None,
                mode: ViewMode::Formatted,
            },
        );
        assert_eq!(state.explorer.preview.doc.mode, ViewMode::Formatted);

        state.explorer.preview.path = Some(VPath::local("/tmp/main.rs"));
        let _ = command(&mut state, ":view source");
        assert_eq!(state.explorer.preview.doc.mode, ViewMode::Formatted);
        assert_eq!(
            status_text(&state).as_deref(),
            Some("only source view is available")
        );
    }

    #[test]
    fn the_preview_effect_carries_the_pane_width_and_mode_and_a_width_change_reloads_a_peek() {
        let start = Instant::now();
        let clock = Arc::new(FakeClock::new(start));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.viewport_size = (120, 30);
        state.explorer.entries = vec![dummy_entry("doc.md")];
        schedule_preview(&mut state, true);
        clock.advance(PREVIEW_DEBOUNCE);
        let effects = update(&mut state, AppEvent::Tick);
        let load = effects.iter().find_map(|effect| match effect {
            Effect::LoadPreview { width, mode, .. } => Some((*width, *mode)),
            _ => None,
        });
        let pane = usize::from(crate::state::preview_pane_columns(120) - crate::state::PREVIEW_PANE_CHROME);
        assert_eq!(load, Some((pane, ViewMode::Formatted)));

        let mut doc = numbered_doc(3, pane);
        doc.meta.wrap_width = pane;
        state.explorer.preview.path = Some(VPath::local("/tmp/doc.md"));
        state.explorer.preview.content = Some(PreviewContent::Document {
            doc: Arc::new(doc),
            truncated: false,
        });
        state.explorer.preview.pending_path = None;
        let _ = update(&mut state, AppEvent::PreviewResized { cols: pane });
        assert!(state.explorer.preview.pending_path.is_none());
        let _ = update(&mut state, AppEvent::PreviewResized { cols: pane + 10 });
        assert!(state.explorer.preview.pending_path.is_some());
        assert_eq!(state.preview_text_cols(), pane + 10);
        schedule_preview(&mut state, false);
        assert!(state.explorer.preview.pending_path.is_some());
    }

    fn tab_search(state: &AppState) -> crate::state::DocSearch {
        match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => doc.view.search.clone(),
            TabKind::Output(out) => out.search.clone(),
            TabKind::Explorer | TabKind::Settings(_) => panic!("no document tab"),
        }
    }

    fn type_keys(state: &mut AppState, text: &str) {
        for ch in text.chars() {
            let _ = update(state, key(KeyCode::Char(ch)));
        }
    }

    fn open_numbered_tab(state: &mut AppState) -> TabId {
        state.viewport_size = (100, 30);
        let effects = update(
            state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.txt"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let _ = update(
            state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(numbered_doc(100, 100))),
            },
        );
        tab_id
    }

    fn tab_scroll(state: &AppState) -> usize {
        match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => doc.view.scroll,
            TabKind::Output(out) => out.scroll,
            TabKind::Explorer | TabKind::Settings(_) => 0,
        }
    }

    #[test]
    fn slash_in_a_tui_document_tab_searches_live_and_n_wraps_around() {
        let mut state = new_state();
        let _ = open_numbered_tab(&mut state);
        let rows = state.doc_rows();
        type_keys(&mut state, "/line 5");
        assert_eq!(state.focus, Focus::Cli(CliMode::Filter));
        let search = tab_search(&state);
        assert_eq!(search.matches.len(), 11);
        assert_eq!(search.status().as_deref(), Some("match 1/11"));
        assert_eq!(
            search.current_match().map(|m| (m.line, m.start, m.end)),
            Some((5, 0, 6))
        );
        assert!(state.explorer.filter.is_empty());
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.focus, Focus::Viewport);
        assert_eq!(status_text(&state), None);

        let _ = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(tab_search(&state).status().as_deref(), Some("match 2/11"));
        assert_eq!(tab_scroll(&state), 50 - crate::state::match_margin(rows));
        let _ = update(&mut state, key(KeyCode::Char('N')));
        let _ = update(&mut state, key(KeyCode::Char('N')));
        assert_eq!(tab_search(&state).status().as_deref(), Some("match 11/11"));
        assert_eq!(status_text(&state).as_deref(), Some(doc_hosts::WRAPPED_TO_BOTTOM));
        let _ = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(tab_search(&state).status().as_deref(), Some("match 1/11"));
        assert_eq!(status_text(&state).as_deref(), Some(doc_hosts::WRAPPED_TO_TOP));
        let _ = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(status_text(&state), None);

        type_keys(&mut state, "/");
        assert_eq!(state.cli.buffer, "line 5");
        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(!tab_search(&state).is_active());

        type_keys(&mut state, "/Line");
        assert_eq!(
            tab_search(&state).status().as_deref(),
            Some(crate::state::NO_MATCHES)
        );
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(status_text(&state).as_deref(), Some("no matches for Line"));
        let _ = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(status_text(&state).as_deref(), Some("no matches for Line"));
        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(!tab_search(&state).is_active());
    }

    #[test]
    fn a_re_render_runs_the_active_search_on_the_new_lines() {
        let mut state = new_state();
        let tab_id = open_numbered_tab(&mut state);
        type_keys(&mut state, "/line 9");
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(tab_search(&state).matches.len(), 11);
        let _ = update(&mut state, AppEvent::Resize(60, 30));
        let mut state_req = None;
        if let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind {
            state_req = Some(doc.view.begin_render(60));
        }
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req: state_req.expect("render"),
                result: Ok(rendered(numbered_doc(20, 60))),
            },
        );
        let search = tab_search(&state);
        assert_eq!(search.matches.len(), 1);
        assert_eq!(search.current_match().map(|m| m.line), Some(9));
    }

    #[test]
    fn the_output_tab_is_searchable_too() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        let lines = (0..60).map(|n| format!("src/file{n}.rs")).collect();
        let _ = state.tabs.open_or_replace_output("ls", lines);
        type_keys(&mut state, "/file4");
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(tab_search(&state).matches.len(), 11);
        let _ = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(tab_search(&state).current_match().map(|m| m.line), Some(40));
        assert!(tab_scroll(&state) <= 40 && 40 < tab_scroll(&state) + state.doc_rows());
        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(!tab_search(&state).is_active());
    }

    #[test]
    fn the_window_find_bar_searches_and_steps_and_esc_clears() {
        let mut state = desktop_state();
        let (id, req, _) = window_effect(&open_window_at(&mut state, 0));
        let _ = update(
            &mut state,
            AppEvent::DocWindowResized {
                id,
                cols: 100,
                rows: 30,
            },
        );
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Window(id),
                req,
                result: Ok(rendered(numbered_doc(100, 100))),
            },
        );
        let _ = update(
            &mut state,
            AppEvent::DocWindowFind {
                id,
                query: "line 7".to_owned(),
            },
        );
        let search = |state: &AppState| state.windows.get(id).map(|w| w.view.search.clone()).unwrap();
        assert_eq!(search(&state).status().as_deref(), Some("match 1/11"));
        let press = |state: &mut AppState, code| {
            update(
                state,
                AppEvent::DocWindowKey {
                    id,
                    key: KeyInput::new(code, KeyModifiers::NONE),
                },
            )
        };
        let _ = press(&mut state, KeyCode::Char('n'));
        assert_eq!(search(&state).current_match().map(|m| m.line), Some(70));
        assert_eq!(state.windows.get(id).map(|w| w.view.scroll), Some(60));
        let _ = press(&mut state, KeyCode::Char('N'));
        let _ = press(&mut state, KeyCode::Char('N'));
        assert_eq!(status_text(&state).as_deref(), Some(doc_hosts::WRAPPED_TO_BOTTOM));
        let _ = press(&mut state, KeyCode::Esc);
        assert!(!search(&state).is_active());
    }

    fn open_pdf_tab(state: &mut AppState, pages: usize) -> TabId {
        state.viewport_size = (100, 30);
        let effects = update(
            state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/r.pdf"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let texts: Vec<clifexp_render::pdf::PageText> = (1..=pages)
            .map(|n| {
                let body: String = (0..30)
                    .map(|row| format!("Page {n} paragraph {row}.\n\n"))
                    .collect();
                clifexp_render::pdf::PageText::Text(body)
            })
            .collect();
        let _ = update(
            state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(clifexp_render::pdf::layout(&texts, 100))),
            },
        );
        tab_id
    }

    fn tab_pages(state: &AppState) -> Option<(usize, usize)> {
        match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => doc.view.page_position(),
            _ => None,
        }
    }

    #[test]
    fn brackets_and_page_move_between_pdf_pages_in_a_tui_tab() {
        let mut state = new_state();
        let _ = open_pdf_tab(&mut state, 5);
        assert_eq!(tab_pages(&state), Some((1, 5)));
        let _ = update(&mut state, key(KeyCode::Char(']')));
        assert_eq!(tab_pages(&state), Some((2, 5)));
        let _ = command(&mut state, ":page 4");
        assert_eq!(tab_pages(&state), Some((4, 5)));
        let _ = update(&mut state, key(KeyCode::Char('[')));
        assert_eq!(tab_pages(&state), Some((3, 5)));
        let _ = command(&mut state, ":page +2");
        assert_eq!(tab_pages(&state), Some((5, 5)));
        let _ = command(&mut state, ":page 1");
        let _ = command(&mut state, ":page 99");
        assert_eq!(tab_pages(&state), Some((5, 5)));
        let _ = command(&mut state, ":page zero");
        assert_eq!(status_text(&state).as_deref(), Some("Usage: :page <n|+k|-k>"));

        let _ = open_numbered_tab(&mut state);
        let _ = update(&mut state, key(KeyCode::Char(']')));
        assert_eq!(status_text(&state).as_deref(), Some(doc_hosts::NO_PAGES));
    }

    #[test]
    fn export_txt_writes_the_pdf_text_and_asks_before_overwriting() {
        let mut state = new_state();
        let _ = open_pdf_tab(&mut state, 2);
        let plain = match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => doc.view.doc.as_ref().map(|doc| doc.plain_text()),
            _ => None,
        }
        .expect("pdf text");
        let effects = command(&mut state, ":export txt");
        let [
            Effect::ExportText {
                path,
                text,
                overwrite: false,
            },
        ] = effects.as_slice()
        else {
            panic!("expected one ExportText: {effects:?}");
        };
        assert_eq!(path.path, PathBuf::from("/tmp/r.txt"));
        assert_eq!(&**text, plain.as_str());
        let effects = command(&mut state, ":export txt my notes/r.txt");
        assert!(matches!(
            effects.as_slice(),
            [Effect::ExportText { path, .. }] if path.path == Path::new("/tmp/my notes/r.txt")
        ));

        let _ = update(
            &mut state,
            AppEvent::ExportExists {
                path: VPath::local("/tmp/r.txt"),
                text: Arc::from(plain.as_str()),
            },
        );
        assert!(matches!(state.overlay, Overlay::Confirm(_)));
        let effects = update(&mut state, key(KeyCode::Char('y')));
        assert!(matches!(
            effects.as_slice(),
            [Effect::ExportText { overwrite: true, .. }]
        ));
        let _ = update(
            &mut state,
            AppEvent::Exported {
                path: VPath::local("/tmp/r.txt"),
                result: Ok(()),
            },
        );
        assert_eq!(
            status_text(&state).as_deref(),
            Some("exported text to /tmp/r.txt")
        );

        let lines = vec!["$ ls".to_owned(), "a.txt".to_owned()];
        let _ = state.tabs.open_or_replace_output("ls", lines);
        let effects = command(&mut state, ":export txt");
        assert!(matches!(
            effects.as_slice(),
            [Effect::ExportText { path, text, .. }] if path.path == Path::new("/tmp/output.txt") && &**text == "$ ls\na.txt"
        ));
        assert!(command(&mut state, ":export pdf").is_empty());
        assert_eq!(status_text(&state).as_deref(), Some(doc_hosts::EXPORT_USAGE));
        let _ = open_numbered_tab(&mut state);
        assert!(command(&mut state, ":export txt").is_empty());
        assert_eq!(status_text(&state).as_deref(), Some(doc_hosts::EXPORT_PDF_ONLY));
    }

    #[test]
    fn a_partial_pdf_render_shows_its_notice_and_keeps_the_old_source() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/r.pdf"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let pages = vec![clifexp_render::pdf::PageText::Text("First.".to_owned())];
        let partial = RenderedDoc {
            doc: clifexp_render::pdf::layout(&pages, 100),
            notice: Some(crate::doc::extracting_notice(1, 9)),
            partial: true,
            ..RenderedDoc::default()
        };
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(partial),
            },
        );
        let view = |state: &AppState| match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => (doc.view.banner.clone(), doc.view.source.is_some()),
            _ => (None, false),
        };
        assert_eq!(
            view(&state),
            (Some("Extracting text: page 1 of 9…".to_owned()), false)
        );
        let done = RenderedDoc {
            doc: clifexp_render::pdf::layout(&pages, 100),
            source: Arc::from(b"clifexp-pdf-text\n".to_vec()),
            notice: Some(crate::doc::timeout_notice(1, 9)),
            ..RenderedDoc::default()
        };
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(done),
            },
        );
        assert_eq!(view(&state), (Some(crate::doc::timeout_notice(1, 9)), true));
        assert_eq!(status_text(&state), Some(crate::doc::timeout_notice(1, 9)));
    }

    #[test]
    fn enter_on_a_document_opens_a_window_from_the_pane_view_mode_when_supported() {
        let mut state = desktop_state();
        state.explorer.preview.doc.mode = ViewMode::Source;
        let effects = open_window_at(&mut state, 0);
        let (id, _, width) = window_effect(&effects);
        assert_eq!(width, DEFAULT_DOC_WINDOW_SIZE.0);
        assert_eq!(state.tabs.len(), 1);
        assert!(state.tabs.is_explorer_active());
        let window = state.windows.get(id).expect("window");
        assert_eq!(window.title, "doc0.md");
        assert_eq!(window.view.mode, ViewMode::Source);
        assert!(window.view.loading);
        assert!(matches!(
            &effects[0],
            Effect::RenderDoc {
                mode: ViewMode::Source,
                snapshot: None,
                ..
            }
        ));
    }

    #[test]
    fn window_registry_dedups_limits_tracks_focus_and_closes() {
        let mut state = desktop_state();
        let (first, _, _) = window_effect(&open_window_at(&mut state, 0));
        let (second, _, _) = window_effect(&open_window_at(&mut state, 1));
        assert_eq!(state.windows.last_focused(), Some(second));

        assert!(open_window_at(&mut state, 0).is_empty());
        assert_eq!(state.windows.list.len(), 2);
        assert_eq!(state.windows.last_focused(), Some(first));
        assert_eq!(state.windows.get(first).map(|w| w.focus_seq), Some(1));

        let _ = update(&mut state, AppEvent::DocWindowFocused(second));
        assert_eq!(state.windows.last_focused(), Some(second));

        for n in 2..MAX_WINDOWS {
            let _ = window_effect(&open_window_at(&mut state, n));
        }
        assert!(open_window_at(&mut state, MAX_WINDOWS).is_empty());
        assert_eq!(state.windows.list.len(), MAX_WINDOWS);
        assert_eq!(error_text(&state), Some(TOO_MANY_WINDOWS));

        let _ = update(&mut state, AppEvent::DocWindowClosed(second));
        assert!(state.windows.get(second).is_none());
        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id: first,
                key: KeyInput::new(KeyCode::Char('w'), KeyModifiers::CONTROL),
            },
        );
        assert!(state.windows.get(first).is_none());
        let last = state.windows.last_focused().expect("still open");
        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id: last,
                key: KeyInput::new(KeyCode::Char('q'), KeyModifiers::NONE),
            },
        );
        assert!(state.windows.get(last).is_none());
    }

    #[test]
    fn window_keys_scroll_find_toc_and_reload_from_disk() {
        let start = Instant::now();
        let clock = Arc::new(FakeClock::new(start));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.windows_supported = true;
        state.explorer.entries = vec![dummy_entry("guide.md")];
        let (id, req, _) = window_effect(&open_window_at(&mut state, 0));
        let _ = update(
            &mut state,
            AppEvent::DocWindowResized {
                id,
                cols: 100,
                rows: 30,
            },
        );
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Window(id),
                req,
                result: Ok(rendered(numbered_doc(100, 100))),
            },
        );
        let press = |state: &mut AppState, code: KeyCode, modifiers: KeyModifiers| {
            update(
                state,
                AppEvent::DocWindowKey {
                    id,
                    key: KeyInput::new(code, modifiers),
                },
            )
        };
        let scroll = |state: &AppState| state.windows.get(id).map(|w| w.view.scroll);
        let _ = press(&mut state, KeyCode::Char('j'), KeyModifiers::NONE);
        assert_eq!(scroll(&state), Some(1));
        let _ = press(&mut state, KeyCode::Char('d'), KeyModifiers::CONTROL);
        assert_eq!(scroll(&state), Some(16));
        let _ = press(&mut state, KeyCode::Char('G'), KeyModifiers::NONE);
        assert_eq!(scroll(&state), Some(70));
        let _ = press(&mut state, KeyCode::Char('g'), KeyModifiers::NONE);
        let _ = press(&mut state, KeyCode::Char('g'), KeyModifiers::NONE);
        assert_eq!(scroll(&state), Some(0));
        let _ = update(&mut state, AppEvent::DocWindowScroll { id, lines: 5 });
        assert_eq!(scroll(&state), Some(5));

        let _ = press(&mut state, KeyCode::Char('/'), KeyModifiers::NONE);
        assert!(state.windows.get(id).is_some_and(|w| w.find_open));
        let _ = update(
            &mut state,
            AppEvent::DocWindowFind {
                id,
                query: "line 4".to_owned(),
            },
        );
        assert_eq!(
            state.windows.get(id).map(|w| w.view.search.query.as_str()),
            Some("line 4")
        );
        let _ = press(&mut state, KeyCode::Esc, KeyModifiers::NONE);
        assert!(
            state
                .windows
                .get(id)
                .is_some_and(|w| !w.find_open && !w.view.search.is_active())
        );

        let _ = press(&mut state, KeyCode::Char('t'), KeyModifiers::NONE);
        assert!(state.windows.get(id).is_some_and(|w| w.view.toc_visible));

        let effects = press(&mut state, KeyCode::Char('r'), KeyModifiers::NONE);
        assert!(
            matches!(
                effects.as_slice(),
                [Effect::RenderDoc {
                    snapshot: None,
                    width: 100,
                    ..
                }]
            ),
            "{effects:?}"
        );
        assert!(state.windows.get(id).is_some_and(|w| w.view.source.is_none()));
    }

    #[test]
    fn window_resize_re_renders_from_the_snapshot_after_the_debounce() {
        let start = Instant::now();
        let clock = Arc::new(FakeClock::new(start));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.windows_supported = true;
        state.explorer.entries = vec![dummy_entry("guide.md")];
        let (id, req, _) = window_effect(&open_window_at(&mut state, 0));
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Window(id),
                req,
                result: Ok(rendered(numbered_doc(10, 100))),
            },
        );
        let _ = update(
            &mut state,
            AppEvent::DocWindowResized {
                id,
                cols: 60,
                rows: 20,
            },
        );
        assert_eq!(state.windows.size_hint, (60, 20));
        assert!(state.needs_short_tick());
        clock.advance(Duration::from_millis(100));
        let effects = update(&mut state, AppEvent::Tick);
        let (_, _, width) = window_effect(&effects);
        assert_eq!(width, 60);
        assert!(matches!(
            &effects[0],
            Effect::RenderDoc {
                snapshot: Some(_),
                ..
            }
        ));
    }

    #[test]
    fn main_window_document_commands_act_on_the_last_focused_window() {
        let mut state = desktop_state();
        let _ = dispatch_action(&mut state, Action::ToggleToc);
        assert_eq!(error_text(&state), Some(NO_DOC_WINDOW));
        let (a, _, _) = window_effect(&open_window_at(&mut state, 0));
        let (b, _, _) = window_effect(&open_window_at(&mut state, 1));
        let _ = update(&mut state, AppEvent::DocWindowFocused(a));
        let _ = dispatch_action(&mut state, Action::ToggleToc);
        assert!(state.windows.get(a).is_some_and(|w| w.view.toc_visible));
        assert!(state.windows.get(b).is_some_and(|w| !w.view.toc_visible));
    }

    #[test]
    fn show_in_explorer_loads_the_parent_and_selects_the_file() {
        let mut state = desktop_state();
        state.windows_supported = true;
        let source = VPath::local("/srv/docs/guide.md");
        let _ = state.windows.open(
            source,
            PathBuf::from("/srv/docs/guide.md"),
            ViewMode::Formatted,
            0,
        );
        let id = state.windows.last_focused().expect("window");
        let effects = update(&mut state, AppEvent::DocWindowReveal(id));
        assert!(matches!(
            effects.as_slice(),
            [Effect::LoadDir { path, .. }] if path.path == Path::new("/srv/docs")
        ));
        assert_eq!(state.explorer.pending_select.as_deref(), Some("guide.md"));
    }

    #[test]
    fn document_tab_hosts_its_own_view_and_renders_at_the_viewport_width() {
        let mut state = new_state();
        state.viewport_size = (100, 30);
        state.explorer.preview.doc.mode = ViewMode::Source;
        state.explorer.entries = vec![dummy_entry("guide.md")];
        let effects = update(&mut state, key(KeyCode::Enter));
        let (tab_id, req, width) = render_effect(&effects);
        assert_eq!(width, 100);
        assert!(matches!(
            &effects[0],
            Effect::RenderDoc {
                mode: ViewMode::Source,
                ..
            }
        ));

        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(numbered_doc(5, 100))),
            },
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("document tab");
        };
        assert!(!doc.view.loading);
        assert_eq!(doc.view.total_lines(), 5);
        assert_eq!(state.explorer.preview.doc.mode, ViewMode::Source);
    }

    #[test]
    fn render_errors_and_stale_renders_are_handled() {
        let mut state = new_state();
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.txt"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let stale = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req: ReqSlot::new().next(),
                result: Ok(rendered(numbered_doc(3, 80))),
            },
        );
        assert!(stale.is_empty());
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Err("a.txt: denied".to_owned()),
            },
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("document tab");
        };
        assert_eq!(doc.view.error.as_deref(), Some("a.txt: denied"));
        assert!(!doc.view.loading);
        assert_eq!(
            state.status.message.as_ref().map(|m| m.level),
            Some(MessageLevel::Error)
        );
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(TabId::default()),
                req,
                result: Ok(rendered(numbered_doc(1, 80))),
            },
        );
    }

    #[test]
    fn resize_re_renders_after_the_debounce_and_keeps_the_anchor_line_first() {
        let start = Instant::now();
        let clock = Arc::new(FakeClock::new(start));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.viewport_size = (100, 30);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.txt"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let long = format!(
            "{}\nanchor\n{}",
            "x".repeat(250),
            numbered_doc(60, 0).plain_text()
        );
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(text::render(&long, 100))),
            },
        );
        for _ in 0..3 {
            let _ = update(&mut state, key(KeyCode::Char('j')));
        }
        let anchor_of = |state: &AppState| match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => doc.view.doc.as_ref().map(|d| d.lines[doc.view.scroll].text()),
            _ => None,
        };
        assert_eq!(anchor_of(&state).as_deref(), Some("anchor"));

        assert!(update(&mut state, AppEvent::Resize(40, 30)).is_empty());
        assert!(state.needs_short_tick());
        clock.advance(Duration::from_millis(60));
        assert!(update(&mut state, AppEvent::Resize(30, 30)).is_empty());
        clock.advance(Duration::from_millis(60));
        assert!(update(&mut state, AppEvent::Tick).is_empty());
        clock.advance(Duration::from_millis(40));
        let effects = update(&mut state, AppEvent::Tick);
        let (_, req, width) = render_effect(&effects);
        assert_eq!(width, 30);
        assert!(!state.needs_short_tick());
        assert!(update(&mut state, AppEvent::Tick).is_empty());

        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(text::render(&long, 30))),
            },
        );
        assert_eq!(anchor_of(&state).as_deref(), Some("anchor"));
        assert!(update(&mut state, AppEvent::Resize(30, 20)).is_empty());
        assert!(!state.needs_short_tick());
    }

    #[test]
    fn highlight_patches_apply_to_the_current_render_and_scrolling_publishes_the_hint() {
        use clifexp_render::code::{CodeRender, CodeStyle};

        let mut state = new_state();
        state.viewport_size = (100, 33);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/x.rs"),
                canonical: None,
            },
        );
        let [Effect::RenderDoc { hint, .. }] = effects.as_slice() else {
            panic!("expected one RenderDoc: {effects:?}");
        };
        let hint = hint.clone();
        let (tab_id, req, _) = render_effect(&effects);
        let text: String = (0..300).map(|n| format!("let v{n} = {n};\n")).collect();
        let mut code = CodeRender::new(Path::new("x.rs"), text, 0, CodeStyle::terminal());
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(code.plain_doc())),
            },
        );
        let colored = |state: &AppState| match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => doc
                .view
                .doc
                .as_ref()
                .is_some_and(|doc| doc.lines[0].spans.iter().any(|span| span.style.fg.is_some())),
            _ => false,
        };
        let patch = code.advance(10).expect("patch");
        let mut other = ReqSlot::new();
        let stale = [other.next(), other.next()]
            .into_iter()
            .find(|id| *id != req)
            .expect("a stale id");
        let _ = update(
            &mut state,
            AppEvent::DocHighlighted {
                host: DocHost::Tab(tab_id),
                req: stale,
                patch: patch.clone(),
            },
        );
        assert!(!colored(&state));
        state.dirty = false;
        let _ = update(
            &mut state,
            AppEvent::DocHighlighted {
                host: DocHost::Tab(tab_id),
                req,
                patch,
            },
        );
        assert!(colored(&state));
        assert!(state.dirty);
        assert_eq!(hint.get(), 0);
        let _ = update(&mut state, key(KeyCode::Char('G')));
        assert_eq!(hint.get(), 300 - state.doc_rows());
    }

    #[test]
    fn a_size_banner_takes_one_row_from_document_tabs() {
        let mut state = new_state();
        state.viewport_size = (100, 33);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.log"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let mut huge = rendered(numbered_doc(100, 100));
        huge.truncated = true;
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(huge),
            },
        );
        let _ = update(&mut state, key(KeyCode::Char('G')));
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected a document tab");
        };
        assert_eq!(doc.view.scroll, 100 - (state.doc_rows() - 1));
        assert!(doc.view.banner.is_some());
    }

    #[test]
    fn the_toc_takes_focus_moves_with_j_and_k_and_enter_jumps_back_to_the_document() {
        let mut state = new_state();
        state.viewport_size = (100, 33);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.md"),
                canonical: None,
            },
        );
        let (tab_id, req, width) = render_effect(&effects);
        assert_eq!(width, 100);
        let mut doc = numbered_doc(100, 100);
        doc.outline = [0, 40, 80]
            .into_iter()
            .map(|line| clifexp_render::doc::OutlineItem {
                level: 1,
                title: format!("at {line}"),
                line,
            })
            .collect();
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(doc)),
            },
        );
        let view = |state: &AppState| match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => (
                doc.view.toc_visible,
                doc.view.toc_focus,
                doc.view.toc_cursor,
                doc.view.scroll,
            ),
            _ => panic!("expected a document tab"),
        };

        let effects = update(&mut state, key(KeyCode::Char('t')));
        assert_eq!(render_effect(&effects).2, 70);
        assert_eq!(view(&state), (true, true, 0, 0));
        let steps: [(AppEvent, (bool, bool, usize, usize)); 10] = [
            (key(KeyCode::Char('j')), (true, true, 1, 40)),
            (key(KeyCode::Down), (true, true, 2, 70)),
            (key(KeyCode::Char('j')), (true, true, 2, 70)),
            (key(KeyCode::Char('k')), (true, true, 1, 40)),
            (key(KeyCode::Tab), (true, false, 1, 40)),
            (key(KeyCode::Char('j')), (true, false, 1, 41)),
            (key(KeyCode::Tab), (true, true, 1, 41)),
            (key(KeyCode::Char('g')), (true, true, 0, 0)),
            (key(KeyCode::Char('G')), (true, true, 2, 70)),
            (key(KeyCode::Enter), (true, false, 2, 70)),
        ];
        for (event, expected) in steps {
            let _ = update(&mut state, event);
            assert_eq!(view(&state), expected);
        }
        let _ = update(&mut state, key(KeyCode::Tab));
        let _ = update(&mut state, key(KeyCode::Esc));
        assert_eq!(view(&state), (true, false, 1, 70));

        let effects = update(&mut state, key(KeyCode::Char('t')));
        assert_eq!(render_effect(&effects).2, 100);
        assert!(!view(&state).0);
        let _ = update(&mut state, key(KeyCode::Tab));
        assert!(!view(&state).1);
    }

    #[test]
    fn resizing_keeps_the_toc_columns_out_of_the_document_width() {
        let mut state = new_state();
        state.viewport_size = (100, 33);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.md"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(numbered_doc(10, 100))),
            },
        );
        let _ = update(&mut state, key(KeyCode::Char('t')));
        let _ = update(&mut state, AppEvent::Resize(200, 33));
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected a document tab");
        };
        assert_eq!(
            doc.view.resize.map(|pending| pending.width),
            Some(200 - crate::state::TOC_MAX_COLUMNS)
        );
    }

    #[test]
    fn document_scroll_keys_clamp_to_the_last_full_page() {
        let mut state = new_state();
        state.viewport_size = (100, 33);
        let effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/tmp/a.txt"),
                canonical: None,
            },
        );
        let (tab_id, req, _) = render_effect(&effects);
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req,
                result: Ok(rendered(numbered_doc(100, 100))),
            },
        );
        let scroll = |state: &AppState| match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => doc.view.scroll,
            _ => usize::MAX,
        };
        let steps: [(AppEvent, usize); 8] = [
            (key(KeyCode::Char('k')), 0),
            (key(KeyCode::Char('j')), 1),
            (key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL), 16),
            (key(KeyCode::PageDown), 46),
            (key(KeyCode::Char('G')), 70),
            (key(KeyCode::Char(' ')), 70),
            (key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL), 55),
            (key(KeyCode::PageUp), 25),
        ];
        for (event, expected) in steps {
            let _ = update(&mut state, event.clone());
            assert_eq!(scroll(&state), expected, "{event:?}");
        }
        let _ = update(&mut state, key(KeyCode::Char('g')));
        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert_eq!(scroll(&state), 0);
    }

    #[test]
    fn open_dispatch_routes_docs_data_archive_images_binary_and_size_guards() {
        use clifexp_render::classify::{ArchiveKind, DataKind, MAX_TEXT_BYTES, OpenTarget};

        let mut state = new_state();
        let mut huge_txt = dummy_entry("huge.txt");
        huge_txt.size = Some(MAX_TEXT_BYTES + 1);
        state.explorer.entries = vec![
            dummy_entry("data.csv"),
            dummy_entry("bundle.tar.gz"),
            dummy_entry("a.png"),
            dummy_entry("b.jpg"),
            dummy_entry("unknown_file"),
            huge_txt,
        ];

        state.explorer.cursor = 0;
        let effects = update(&mut state, key(KeyCode::Enter));
        assert!(matches!(
            effects.as_slice(),
            [Effect::RenderDoc { path, .. }] if path.path == Path::new("/tmp/data.csv")
        ));
        let _ = update(&mut state, key(KeyCode::Char('q')));

        state.explorer.cursor = 1;
        let effects = update(&mut state, key(KeyCode::Enter));
        assert!(effects.is_empty());
        let msg = state.status.message.as_ref().expect("archive info");
        assert_eq!(msg.level, MessageLevel::Info);
        assert!(msg.text.contains("archive peek available in v1.5"));

        state.explorer.cursor = 2;
        let effects = update(&mut state, key(KeyCode::Enter));
        let req = match effects.as_slice() {
            [Effect::ClassifyOpen { req, path, .. }] => {
                assert_eq!(path.path, Path::new("/tmp/a.png"));
                *req
            }
            other => panic!("expected ClassifyOpen, got {other:?}"),
        };
        let img_effects = update(
            &mut state,
            AppEvent::OpenClassified {
                req,
                path: VPath::local("/tmp/a.png"),
                target: OpenTarget::Image,
                size: Some(42),
                image_dimensions: Some((800, 600)),
                how: OpenAs::Default,
            },
        );
        assert!(matches!(
            img_effects.as_slice(),
            [Effect::DecodeImage { path, .. }, ..] if path == Path::new("/tmp/a.png")
        ));
        match &state.overlay {
            Overlay::Image(modal) => {
                assert_eq!(
                    modal.gallery,
                    vec![PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b.jpg")]
                );
                assert_eq!(modal.index, 0);
            }
            other => panic!("expected Image overlay, got {other:?}"),
        }
        let _ = update(&mut state, key(KeyCode::Esc));

        state.explorer.cursor = 2;
        let effects = update(&mut state, key(KeyCode::Enter));
        let req_big = match effects.as_slice() {
            [Effect::ClassifyOpen { req, .. }] => *req,
            other => panic!("expected ClassifyOpen, got {other:?}"),
        };
        let refused = update(
            &mut state,
            AppEvent::OpenClassified {
                req: req_big,
                path: VPath::local("/tmp/a.png"),
                target: OpenTarget::Image,
                size: Some(42),
                image_dimensions: Some((10_000, 6_000)),
                how: OpenAs::Default,
            },
        );
        assert!(refused.is_empty());
        assert!(matches!(state.overlay, Overlay::None));
        let msg = state.status.message.as_ref().expect("image too large error");
        assert_eq!(msg.level, MessageLevel::Error);
        assert!(msg.text.contains("50 MP"));

        state.explorer.cursor = 4;
        let effects = update(&mut state, key(KeyCode::Enter));
        let req_bin = match effects.as_slice() {
            [Effect::ClassifyOpen { req, .. }] => *req,
            other => panic!("expected ClassifyOpen, got {other:?}"),
        };
        let bin_effects = update(
            &mut state,
            AppEvent::OpenClassified {
                req: req_bin,
                path: VPath::local("/tmp/unknown_file"),
                target: OpenTarget::Binary {
                    mime: Some("application/x-executable".to_owned()),
                },
                size: Some(2048),
                image_dimensions: None,
                how: OpenAs::Default,
            },
        );
        assert!(bin_effects.is_empty());
        let msg = state.status.message.as_ref().expect("binary info");
        assert_eq!(msg.level, MessageLevel::Info);
        assert!(msg.text.contains("application/x-executable"));

        let req_tab_bin = state.explorer.open_req.next();
        let tab_bin_effects = update(
            &mut state,
            AppEvent::OpenClassified {
                req: req_tab_bin,
                path: VPath::local("/tmp/unknown_file"),
                target: OpenTarget::Binary { mime: None },
                size: Some(2048),
                image_dimensions: None,
                how: OpenAs::Tab,
            },
        );
        assert!(tab_bin_effects.is_empty());
        let msg = state.status.message.as_ref().expect("binary tab error");
        assert_eq!(msg.level, MessageLevel::Error);
        assert_eq!(msg.text, "cannot open binary in a tab: /tmp/unknown_file");

        state.explorer.cursor = 5;
        let effects = update(&mut state, key(KeyCode::Enter));
        let [Effect::RenderDoc { host, req, path, .. }] = effects.as_slice() else {
            panic!("expected one RenderDoc: {effects:?}");
        };
        assert_eq!(path.path, Path::new("/tmp/huge.txt"));
        let mut huge = rendered(text::render("head", 80));
        huge.truncated = true;
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: *host,
                req: *req,
                result: Ok(huge),
            },
        );
        match &state.tabs.active_tab().kind {
            TabKind::Document(doc) => {
                assert!(doc.view.banner.as_deref().is_some_and(|b| b.contains("20 MB")));
            }
            other => panic!("expected Document tab, got {other:?}"),
        }
        assert!(
            state
                .status
                .message
                .as_ref()
                .is_some_and(|m| m.text.contains("20 MB"))
        );

        let _ = (DataKind::Csv, ArchiveKind::Zip);
    }

    #[test]
    fn explorer_navigation_shortcuts_home_hidden_reload_and_parent_scroll() {
        let mut state = new_state();
        state.viewport_size = (100, 14); // visible rows = 10
        state.config.home_dir = Some(PathBuf::from("/home/alice"));
        state.explorer.cwd = VPath::local("/work/sub_25");

        // ~ goes home
        let effects = update(&mut state, key(KeyCode::Char('~')));
        assert!(matches!(
            effects.as_slice(),
            [Effect::LoadDir { path, .. }] if path.path == Path::new("/home/alice")
        ));

        // . toggles hidden and reloads
        assert!(!state.explorer.show_hidden);
        let effects = update(&mut state, key(KeyCode::Char('.')));
        assert!(state.explorer.show_hidden);
        assert!(matches!(
            effects.as_slice(),
            [Effect::LoadDir { opts, .. }] if opts.show_hidden
        ));

        // F5 reloads
        let effects = update(&mut state, key(KeyCode::F(5)));
        assert!(matches!(effects.as_slice(), [Effect::LoadDir { .. }]));

        // h navigates to parent and scrolls to restored child when off-screen
        let effects = update(&mut state, key(KeyCode::Char('h')));
        let req = match effects.as_slice() {
            [Effect::LoadDir { req, path, .. }] => {
                assert_eq!(path.path, PathBuf::from("/work"));
                *req
            }
            other => panic!("expected LoadDir, got {other:?}"),
        };
        let parent_entries: Vec<Entry> = (0..30)
            .map(|i| dummy_dir_entry(&format!("sub_{i:02}"), &format!("/work/sub_{i:02}")))
            .collect();
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/work"),
                result: Ok(parent_entries),
            },
        );
        assert_eq!(state.explorer.cursor, 25);
        assert_eq!(state.explorer.scroll, 16);
    }

    #[test]
    fn explorer_live_filter_smart_case_enter_keeps_and_esc_clears() {
        let mut state = new_state();
        state.viewport_size = (100, 20);
        state.explorer.entries = vec![
            dummy_entry("Cargo.toml"),
            dummy_entry("crates"),
            dummy_entry("README.md"),
            dummy_entry("src"),
        ];

        let _ = update(&mut state, key(KeyCode::Char('/')));
        assert_eq!(state.focus, Focus::Cli(CliMode::Filter));
        type_text(&mut state, "cr");
        assert_eq!(state.explorer.filter, "cr");
        assert_eq!(state.explorer.visible_len(), 2);

        let _ = update(&mut state, key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        type_text(&mut state, "CR");
        assert_eq!(state.explorer.visible_len(), 0);

        let _ = update(&mut state, key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        type_text(&mut state, "Cargo");
        assert_eq!(state.explorer.visible_len(), 1);
        assert_eq!(state.explorer.selected_name(), Some("Cargo.toml"));

        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.focus, Focus::Viewport);
        assert_eq!(state.explorer.filter, "Cargo");
        assert_eq!(state.explorer.visible_len(), 1);

        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(state.explorer.filter.is_empty());
        assert!(state.explorer.filtered.is_none());
        assert_eq!(state.explorer.visible_len(), 4);
        assert_eq!(state.explorer.selected_name(), Some("Cargo.toml"));
    }

    #[test]
    fn explorer_live_filter_cursor_stays_if_still_matches_else_first() {
        let mut state = new_state();
        state.viewport_size = (100, 20);
        state.explorer.entries = vec![
            dummy_entry("alpha.rs"),
            dummy_entry("beta.rs"),
            dummy_entry("gamma.rs"),
            dummy_entry("delta.txt"),
        ];
        state.explorer.cursor = 1;

        let _ = update(&mut state, key(KeyCode::Char('/')));
        type_text(&mut state, "rs");
        assert_eq!(state.explorer.visible_len(), 3);
        assert_eq!(state.explorer.selected_name(), Some("beta.rs"));

        let _ = update(&mut state, key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        type_text(&mut state, "del");
        assert_eq!(state.explorer.visible_len(), 1);
        assert_eq!(state.explorer.cursor, 0);
        assert_eq!(state.explorer.selected_name(), Some("delta.txt"));

        let _ = update(&mut state, key(KeyCode::Esc));
        assert_eq!(state.focus, Focus::Viewport);
        assert!(state.explorer.filter.is_empty());
        assert_eq!(state.explorer.selected_name(), Some("delta.txt"));
        assert_eq!(state.explorer.cursor, 3);
    }

    #[test]
    fn explorer_live_filter_clears_on_cd_and_recomputes_on_reload() {
        let mut state = new_state();
        state.viewport_size = (100, 20);
        state.explorer.entries = vec![dummy_dir_entry("sub", "/tmp/sub"), dummy_entry("notes.txt")];

        let _ = update(&mut state, key(KeyCode::Char('/')));
        type_text(&mut state, "sub");
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.explorer.filter, "sub");

        let effects = update(&mut state, key(KeyCode::Enter));
        let req = match effects.as_slice() {
            [Effect::LoadDir { req, path, .. }] => {
                assert_eq!(path.path, PathBuf::from("/tmp/sub"));
                *req
            }
            other => panic!("expected LoadDir, got {other:?}"),
        };
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/tmp/sub"),
                result: Ok(vec![dummy_entry("alpha.rs"), dummy_entry("beta.rs")]),
            },
        );
        assert!(state.explorer.filter.is_empty());
        assert!(state.explorer.filtered.is_none());
        assert_eq!(state.explorer.visible_len(), 2);

        let _ = update(&mut state, key(KeyCode::Char('/')));
        type_text(&mut state, "bet");
        let _ = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.explorer.visible_len(), 1);

        let effects = update(&mut state, key(KeyCode::Char('r')));
        let req = match effects.as_slice() {
            [Effect::LoadDir { req, .. }] => *req,
            other => panic!("expected LoadDir, got {other:?}"),
        };
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/tmp/sub"),
                result: Ok(vec![
                    dummy_entry("alpha.rs"),
                    dummy_entry("beta.rs"),
                    dummy_entry("betting.rs"),
                ]),
            },
        );
        assert_eq!(state.explorer.filter, "bet");
        assert_eq!(state.explorer.visible_len(), 2);
        assert_eq!(state.explorer.selected_name(), Some("beta.rs"));
    }

    #[test]
    fn preview_debounce_holding_j_over_1000_files_at_most_one_load_per_80ms() {
        let start = Instant::now();
        let clock = Arc::new(FakeClock::new(start));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.viewport_size = (160, 40);
        state.explorer.entries = (0..1_000)
            .map(|i| dummy_entry(&format!("file_{i:04}.txt")))
            .collect();

        let mut load_times: Vec<Instant> = Vec::new();
        for _ in 0..999 {
            let effs = update(&mut state, key(KeyCode::Char('j')));
            assert!(
                effs.is_empty(),
                "cursor movement must not synchronously trigger LoadPreview"
            );
            assert!(state.needs_short_tick());
            clock.advance(Duration::from_millis(10));
            for eff in update(&mut state, AppEvent::Tick) {
                if matches!(eff, Effect::LoadPreview { .. }) {
                    load_times.push(clock.now());
                }
            }
        }
        assert!(
            load_times.is_empty(),
            "continuous 10ms key repeats must not fire before an 80ms pause"
        );

        clock.advance(Duration::from_millis(70));
        let effs = update(&mut state, AppEvent::Tick);
        assert_eq!(effs.len(), 1);
        match &effs[0] {
            Effect::LoadPreview { path, .. } => {
                assert_eq!(path.path, PathBuf::from("/tmp/file_0999.txt"));
            }
            other => panic!("expected LoadPreview, got {other:?}"),
        }
        load_times.push(clock.now());
        assert!(!state.needs_short_tick());

        state.explorer.cursor = 0;
        let mut slow_times: Vec<Instant> = Vec::new();
        for _ in 0..20 {
            let _ = update(&mut state, key(KeyCode::Char('j')));
            for _ in 0..5 {
                clock.advance(Duration::from_millis(20));
                for eff in update(&mut state, AppEvent::Tick) {
                    if matches!(eff, Effect::LoadPreview { .. }) {
                        slow_times.push(clock.now());
                    }
                }
            }
        }
        assert!(!slow_times.is_empty());
        for pair in slow_times.windows(2) {
            assert!(
                pair[1].duration_since(pair[0]) >= PREVIEW_DEBOUNCE,
                "two loads fired within 80ms: {:?} -> {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn preview_hidden_at_99_columns_or_when_disabled() {
        let start = Instant::now();
        let clock = Arc::new(FakeClock::new(start));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.viewport_size = (99, 40);
        state.explorer.entries = vec![dummy_entry("a.txt"), dummy_entry("b.txt")];

        let _ = update(&mut state, key(KeyCode::Char('j')));
        assert!(!state.needs_short_tick());
        clock.advance(Duration::from_millis(100));
        assert!(update(&mut state, AppEvent::Tick).is_empty());

        let _ = update(&mut state, AppEvent::Resize(100, 40));
        assert!(state.needs_short_tick());
        clock.advance(PREVIEW_DEBOUNCE);
        let effs = update(&mut state, AppEvent::Tick);
        assert_eq!(effs.len(), 1);
        assert!(matches!(effs[0], Effect::LoadPreview { .. }));

        state.config.file.preview.enabled = false;
        let _ = update(&mut state, key(KeyCode::Char('k')));
        assert!(!state.needs_short_tick());
        clock.advance(Duration::from_millis(100));
        assert!(update(&mut state, AppEvent::Tick).is_empty());
    }

    #[test]
    fn select_row_moves_cursor_releases_cli_and_schedules_preview() {
        let clock = Arc::new(FakeClock::new(Instant::now()));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.viewport_size = (160, 40);
        state.explorer.entries = vec![dummy_entry("a.txt"), dummy_entry("b.txt"), dummy_entry("c.txt")];

        assert!(update(&mut state, AppEvent::SelectRow(2)).is_empty());
        assert_eq!(state.explorer.cursor, 2);
        assert!(state.needs_short_tick());
        clock.advance(PREVIEW_DEBOUNCE);
        assert!(matches!(
            update(&mut state, AppEvent::Tick).as_slice(),
            [Effect::LoadPreview { path, .. }] if path.path == Path::new("/tmp/c.txt")
        ));

        let _ = update(&mut state, AppEvent::SelectRow(9));
        assert_eq!(state.explorer.cursor, 2);

        let _ = update(&mut state, key(KeyCode::Char('/')));
        type_text(&mut state, "a");
        assert_eq!(state.explorer.visible_len(), 1);
        let _ = update(&mut state, AppEvent::SelectRow(0));
        assert_eq!(state.focus, Focus::Viewport);
        assert_eq!(state.explorer.filter, "a");
        assert_eq!(state.explorer.selected_name(), Some("a.txt"));

        let _ = state.tabs.open_doc(PathBuf::from("/tmp/a.md"));
        state.explorer.clear_filter();
        let _ = update(&mut state, AppEvent::SelectRow(1));
        assert_eq!(state.explorer.selected_name(), Some("a.txt"));
    }

    #[test]
    fn open_row_selects_then_opens_directory_or_ignores_out_of_range() {
        let mut state = new_state();
        state.explorer.entries = vec![dummy_dir_entry("src", "/tmp/src"), dummy_entry("a.txt")];
        assert!(update(&mut state, AppEvent::OpenRow(5)).is_empty());
        let effects = update(&mut state, AppEvent::OpenRow(0));
        let (_, path) = load_req(&effects);
        assert_eq!(path, PathBuf::from("/tmp/src"));
        assert_eq!(state.explorer.cursor, 0);
    }

    #[test]
    fn set_sort_reloads_with_new_options_and_keeps_selection() {
        let mut state = new_state();
        state.explorer.entries = vec![dummy_entry("a.txt"), dummy_entry("b.txt")];
        state.explorer.cursor = 1;
        assert!(
            update(
                &mut state,
                AppEvent::SetSort {
                    sort: SortBy::Name,
                    reverse: false
                }
            )
            .is_empty()
        );
        let effects = update(
            &mut state,
            AppEvent::SetSort {
                sort: SortBy::Size,
                reverse: true,
            },
        );
        match effects.as_slice() {
            [Effect::LoadDir { opts, .. }] => {
                assert_eq!(opts.sort, SortBy::Size);
                assert!(opts.sort_reverse);
            }
            other => panic!("expected LoadDir, got {other:?}"),
        }
        assert_eq!(state.explorer.pending_select.as_deref(), Some("b.txt"));
        assert_eq!(state.explorer.sort, SortBy::Size);
    }

    #[test]
    fn set_preview_enabled_toggles_scheduling() {
        let clock = Arc::new(FakeClock::new(Instant::now()));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.viewport_size = (160, 40);
        state.explorer.entries = vec![dummy_entry("a.txt")];
        let _ = update(&mut state, AppEvent::SetPreviewEnabled(false));
        assert!(!state.config.file.preview.enabled);
        assert!(!state.needs_short_tick());
        let _ = update(&mut state, AppEvent::SetPreviewEnabled(true));
        assert!(state.is_preview_visible());
        assert!(state.needs_short_tick());
    }

    #[test]
    fn child_counts_requested_after_load_only_when_enabled_and_stale_dropped() {
        let mut state = new_state();
        let effects = update(&mut state, AppEvent::Navigate(PathBuf::from("/srv")));
        let (req, _) = load_req(&effects);
        let entries = vec![
            dummy_dir_entry("a", "/srv/a"),
            dummy_entry("f.txt"),
            dummy_dir_entry("b", "/srv/b"),
        ];
        let effects = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/srv"),
                result: Ok(entries.clone()),
            },
        );
        assert!(matches!(effects.as_slice(), [Effect::LoadGitStatus { .. }]));

        state.explorer.child_counts_enabled = true;
        let effects = update(&mut state, AppEvent::Action(Action::Reload));
        let (req, _) = load_req(&effects);
        let effects = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/srv"),
                result: Ok(entries),
            },
        );
        let count_req = match effects.as_slice() {
            [
                Effect::LoadGitStatus { .. },
                Effect::CountChildren {
                    req,
                    dirs,
                    path,
                    show_hidden,
                },
            ] => {
                assert_eq!(dirs, &["a".to_owned(), "b".to_owned()]);
                assert_eq!(path.path, PathBuf::from("/srv"));
                assert!(!show_hidden);
                *req
            }
            other => panic!("expected git + count effects, got {other:?}"),
        };
        let counts: std::collections::BTreeMap<String, usize> =
            [("a".to_owned(), 3), ("b".to_owned(), 0)].into_iter().collect();
        let Some(Effect::CountChildren { req: fresh_req, .. }) = state.explorer.request_child_counts() else {
            panic!("expected a second CountChildren");
        };
        let _ = update(
            &mut state,
            AppEvent::ChildCountsLoaded {
                req: count_req,
                path: VPath::local("/srv"),
                counts: counts.clone(),
            },
        );
        assert!(state.explorer.child_counts.is_empty());
        let _ = update(
            &mut state,
            AppEvent::ChildCountsLoaded {
                req: fresh_req,
                path: VPath::local("/srv"),
                counts,
            },
        );
        assert_eq!(state.explorer.child_counts.get("a"), Some(&3));

        let effects = update(&mut state, AppEvent::Navigate(PathBuf::from("/srv/a")));
        let (req, _) = load_req(&effects);
        let _ = finish_load(&mut state, req, "/srv/a");
        assert!(state.explorer.child_counts.is_empty());
    }

    #[test]
    fn preview_drops_stale_responses() {
        let start = Instant::now();
        let clock = Arc::new(FakeClock::new(start));
        let mut state = AppState::with_clock(PathBuf::from("/tmp"), clock.clone());
        state.viewport_size = (160, 40);
        state.explorer.entries = vec![dummy_entry("a.txt"), dummy_entry("b.txt")];

        let _ = update(&mut state, key(KeyCode::Char('j')));
        clock.advance(PREVIEW_DEBOUNCE);
        let effs = update(&mut state, AppEvent::Tick);
        let req1 = match effs.as_slice() {
            [Effect::LoadPreview { req, .. }] => *req,
            other => panic!("expected LoadPreview, got {other:?}"),
        };

        let _ = update(&mut state, key(KeyCode::Char('k')));
        clock.advance(PREVIEW_DEBOUNCE);
        let effs2 = update(&mut state, AppEvent::Tick);
        let req2 = match effs2.as_slice() {
            [Effect::LoadPreview { req, .. }] => *req,
            other => panic!("expected LoadPreview, got {other:?}"),
        };

        let _ = update(
            &mut state,
            AppEvent::PreviewLoaded {
                req: req1,
                path: VPath::local("/tmp/b.txt"),
                result: Ok(PreviewContent::Text {
                    lines: vec![clifexp_render::doc::SLine::plain("stale", 0)],
                    truncated: false,
                }),
            },
        );
        assert!(state.explorer.preview.content.is_none());

        let _ = update(
            &mut state,
            AppEvent::PreviewLoaded {
                req: req2,
                path: VPath::local("/tmp/a.txt"),
                result: Ok(PreviewContent::Text {
                    lines: vec![clifexp_render::doc::SLine::plain("fresh", 0)],
                    truncated: false,
                }),
            },
        );
        assert_eq!(
            state.explorer.preview.content,
            Some(PreviewContent::Text {
                lines: vec![clifexp_render::doc::SLine::plain("fresh", 0)],
                truncated: false,
            })
        );
    }

    #[test]
    fn dir_loaded_emits_git_status_request_and_reload_forces_refresh() {
        use clifexp_platform::git::{GitBadge, GitRepoStatus};
        use std::collections::HashMap;

        let mut state = AppState::new(PathBuf::from("/repo"));
        let dir_req = match state.explorer.request_load(VPath::local("/repo"), None) {
            Effect::LoadDir { req, .. } => req,
            other => panic!("expected LoadDir, got {other:?}"),
        };

        let effects = update(
            &mut state,
            AppEvent::DirLoaded {
                req: dir_req,
                path: VPath::local("/repo"),
                result: Ok(vec![dummy_entry("a.rs")]),
            },
        );
        assert_eq!(state.explorer.entries.len(), 1);
        assert!(state.explorer.git.is_none());
        let git_req1 = match effects.as_slice() {
            [
                Effect::LoadGitStatus {
                    req,
                    path,
                    force_refresh,
                },
            ] => {
                assert_eq!(path, &VPath::local("/repo"));
                assert!(!force_refresh);
                *req
            }
            other => panic!("expected LoadGitStatus, got {other:?}"),
        };

        let mut badges = HashMap::new();
        badges.insert(PathBuf::from("a.rs"), GitBadge::Modified);
        let status = GitRepoStatus {
            root: PathBuf::from("/repo"),
            alias_root: None,
            branch: Some("main".to_owned()),
            dirty: true,
            badges,
            skipped: None,
        };
        let prev_gen = state.explorer.git_gen;
        state.dirty = false;
        let _ = update(
            &mut state,
            AppEvent::GitStatusLoaded {
                req: git_req1,
                path: VPath::local("/repo"),
                result: Ok(Some(status.clone())),
            },
        );
        assert_eq!(state.explorer.git, Some(status));
        assert_ne!(state.explorer.git_gen, prev_gen);
        assert!(state.dirty);

        let reload_effs = update(&mut state, key(KeyCode::Char('r')));
        let reload_dir_req = match reload_effs.as_slice() {
            [Effect::LoadDir { req, .. }] => *req,
            other => panic!("expected LoadDir on reload, got {other:?}"),
        };
        let reload_git_effs = update(
            &mut state,
            AppEvent::DirLoaded {
                req: reload_dir_req,
                path: VPath::local("/repo"),
                result: Ok(vec![dummy_entry("a.rs")]),
            },
        );
        let git_req2 = match reload_git_effs.as_slice() {
            [
                Effect::LoadGitStatus {
                    req, force_refresh, ..
                },
            ] => {
                assert!(*force_refresh);
                *req
            }
            other => panic!("expected LoadGitStatus with force_refresh, got {other:?}"),
        };

        let _ = update(
            &mut state,
            AppEvent::GitStatusLoaded {
                req: git_req1,
                path: VPath::local("/repo"),
                result: Ok(None),
            },
        );
        assert!(state.explorer.git.is_some());

        let _ = update(
            &mut state,
            AppEvent::GitStatusLoaded {
                req: git_req2,
                path: VPath::local("/repo"),
                result: Ok(None),
            },
        );
        assert!(state.explorer.git.is_none());
    }

    #[test]
    fn t125_ctrl_c_copies_idle_explorer_entry_cancels_running_job_and_esc_clears_message() {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        state.windows_supported = true;
        state.explorer.entries = vec![dummy_entry("notes.md")];

        let effects = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        );
        assert!(effects.is_empty());
        assert_eq!(
            state.file_clipboard,
            Some(FileClipboard {
                op: FileClipboardOp::Copy,
                paths: vec![PathBuf::from("/tmp/notes.md")],
            })
        );
        assert!(
            state
                .status
                .message
                .as_ref()
                .is_some_and(|m| m.text == "1 item copied")
        );

        let _ = update(&mut state, key(KeyCode::Esc));
        assert!(state.status.message.is_none());

        state.commands.running.push(RunningCommand {
            req: state.commands.req.next(),
            line: "find ~ -iname \"*a*\"".to_owned(),
        });
        let cancel_effects = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        );
        assert_eq!(cancel_effects, vec![Effect::CancelCommands]);
    }

    #[test]
    fn t125_cut_paste_clears_clipboard_and_delete_trashes_via_rm() {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        state.windows_supported = true;
        let mut folder = dummy_entry("photos");
        folder.kind = EntryKind::Dir;
        state.explorer.entries = vec![dummy_entry("report.pdf"), folder];

        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('x'), KeyModifiers::CONTROL)),
        );
        let clip = state.file_clipboard.clone().expect("cut staged");
        assert_eq!(clip.op, FileClipboardOp::Cut);
        assert!(clip.is_cut(Path::new("/tmp/report.pdf")));

        let _ = update(&mut state, AppEvent::FileClipboardCleared);
        assert!(state.file_clipboard.is_none());
        assert!(state.pending_file_clipboard.is_some());
        state.pending_file_clipboard = None;

        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('x'), KeyModifiers::CONTROL)),
        );
        let paste_effects = update(
            &mut state,
            AppEvent::PasteFiles {
                op: FileClipboardOp::Cut,
                paths: vec![PathBuf::from("/tmp/report.pdf")],
            },
        );
        assert!(state.file_clipboard.is_none());
        assert_eq!(state.pending_file_clipboard, Some(None));
        assert!(matches!(
            paste_effects.first(),
            Some(Effect::RunCommand(req)) if req.line.starts_with("mv -- ")
        ));

        let copy_effects = update(
            &mut state,
            AppEvent::PasteFiles {
                op: FileClipboardOp::Copy,
                paths: vec![PathBuf::from("/tmp/report.pdf")],
            },
        );
        assert!(matches!(
            copy_effects.first(),
            Some(Effect::RunCommand(req)) if req.line.starts_with("cp -r -- ")
        ));

        let trash_file_effects = update(&mut state, key(KeyCode::Delete));
        assert!(matches!(
            trash_file_effects.first(),
            Some(Effect::RunCommand(req)) if req.line == "rm --trash -- /tmp/report.pdf"
        ));

        state.explorer.cursor = 1;
        let trash_dir_effects = update(&mut state, key(KeyCode::Delete));
        assert!(matches!(
            trash_dir_effects.first(),
            Some(Effect::RunCommand(req)) if req.line == "rm --trash -r -- /tmp/photos"
        ));
    }

    #[test]
    fn t125_search_home_streams_capped_links_preserves_cursor_reruns_and_reveals() {
        let mut state = AppState::new(PathBuf::from("/work"));
        state.windows_supported = true;
        state.config.home_dir = Some(PathBuf::from("/home/alice"));

        let effects = update(
            &mut state,
            AppEvent::SearchHome {
                query: "arch".to_owned(),
            },
        );
        let req = match effects.first() {
            Some(Effect::SearchHome { req, max_results, .. }) => {
                assert_eq!(*max_results, SEARCH_HOME_MAX_RESULTS);
                *req
            }
            other => panic!("expected SearchHome effect, got {other:?}"),
        };

        let first = PathBuf::from("/home/alice/docs/arch1.pdf");
        let second = PathBuf::from("/home/alice/docs/architecture.pdf");
        let _ = update(
            &mut state,
            AppEvent::SearchHomeProgress {
                req,
                query: "arch".to_owned(),
                lines: vec![
                    "~/docs/arch1.pdf".to_owned(),
                    "~/docs/architecture.pdf".to_owned(),
                ],
                links: vec![
                    OutputLink {
                        line: 0,
                        path: first.clone(),
                        line_number: None,
                    },
                    OutputLink {
                        line: 1,
                        path: second.clone(),
                        line_number: None,
                    },
                ],
                done: false,
                capped: false,
                cancelled: false,
            },
        );
        state.output_panel.result.as_mut().expect("panel").cursor = 1;
        state.output_panel.focused = false;

        let _ = update(
            &mut state,
            AppEvent::SearchHomeProgress {
                req,
                query: "arch".to_owned(),
                lines: vec![
                    "~/docs/arch1.pdf".to_owned(),
                    "~/docs/architecture.pdf".to_owned(),
                ],
                links: vec![
                    OutputLink {
                        line: 0,
                        path: first,
                        line_number: None,
                    },
                    OutputLink {
                        line: 1,
                        path: second,
                        line_number: None,
                    },
                ],
                done: true,
                capped: true,
                cancelled: false,
            },
        );
        let shown = state.output_panel.shown().expect("panel shown");
        assert!(shown.reveal_on_open);
        assert_eq!(shown.cursor, 1);
        assert!(!state.output_panel.focused);
        assert_eq!(shown.lines.len(), 3);
        assert!(shown.lines[2].contains("capped at 1000"));

        let rerun_effects = update(&mut state, AppEvent::Action(Action::RerunCommand));
        assert!(matches!(
            rerun_effects.first(),
            Some(Effect::SearchHome { query, .. }) if query == "arch"
        ));
        let rerun_req = match rerun_effects.first() {
            Some(Effect::SearchHome { req, .. }) => *req,
            _ => unreachable!(),
        };
        let _ = update(
            &mut state,
            AppEvent::SearchHomeProgress {
                req: rerun_req,
                query: "arch".to_owned(),
                lines: Vec::new(),
                links: Vec::new(),
                done: true,
                capped: false,
                cancelled: true,
            },
        );
        assert_eq!(
            state.output_panel.shown().expect("panel").lines,
            vec!["Search cancelled"]
        );

        let _ = update(
            &mut state,
            AppEvent::SearchHomeProgress {
                req: rerun_req,
                query: "arch".to_owned(),
                lines: vec!["~/docs/architecture.pdf".to_owned()],
                links: vec![OutputLink {
                    line: 0,
                    path: PathBuf::from("/home/alice/docs/architecture.pdf"),
                    line_number: None,
                }],
                done: true,
                capped: false,
                cancelled: false,
            },
        );
        let reveal_effects = update(&mut state, AppEvent::OutputPanelClicked { line: 0, open: true });
        assert!(matches!(
            reveal_effects.first(),
            Some(Effect::LoadDir { path, .. }) if path.path == Path::new("/home/alice/docs")
        ));
        assert_eq!(state.explorer.pending_select.as_deref(), Some("architecture.pdf"));
    }

    #[test]
    fn leaving_the_thumbnails_list_and_closing_a_pdf_tab_ask_the_worker_to_trim_the_cache() {
        use crate::pdf_raster::PageSizePt;
        use crate::state::{PdfContentsMode, PdfViewState};
        use clifexp_render::pdf::{PageRenderResult, PdfOutlineItem, RenderedPage};

        let bitmap = || {
            Arc::new(PageRenderResult::Rendered(RenderedPage {
                width: 2,
                height: 2,
                rgba: vec![0; 16],
            }))
        };
        let mut state = new_state();
        state.windows_supported = true;
        let path = PathBuf::from("/tmp/a.pdf");
        let (id, _) = state
            .windows
            .open(VPath::local(&path), path.clone(), ViewMode::Page, 0)
            .expect("window");
        let mut pdf = PdfViewState::new();
        pdf.page_sizes = vec![PageSizePt::from_pt(100.0, 100.0); 3];
        pdf.loading = false;
        pdf.outline = vec![PdfOutlineItem {
            title: "One".to_owned(),
            page: 0,
            level: 1,
        }];
        pdf.contents_mode = PdfContentsMode::Thumbnails;
        let _ = pdf.thumbnails.insert(0, bitmap());
        state.windows.get_mut(id).expect("window").view.pdf = Some(Box::new(pdf));

        let effects = update(
            &mut state,
            AppEvent::DocWindowPdfContentsMode {
                id,
                mode: PdfContentsMode::Outline,
            },
        );
        assert!(effects.contains(&Effect::TrimPdfCache), "{effects:?}");
        assert!(
            update(&mut state, AppEvent::Tick)
                .iter()
                .all(|e| *e != Effect::TrimPdfCache)
        );
    }

    #[test]
    fn preview_texture_limit_is_kept_within_sane_bounds() {
        let mut state = new_state();
        assert_eq!(
            state.explorer.preview.max_texture_side,
            crate::pdf_raster::PDF_DEFAULT_TEXTURE_SIDE
        );
        for (reported, kept) in [(100, 256), (4096, 4096), (99_999, 8192)] {
            let _ = update(&mut state, AppEvent::PreviewTextureLimit(reported));
            assert_eq!(state.explorer.preview.max_texture_side, kept);
        }
    }

    #[test]
    fn desktop_window_viewport_event_carries_the_texture_limit_into_the_raster_scale() {
        use crate::pdf_raster::{PageSizePt, PdfDocumentInfo};
        use crate::state::PdfZoom;

        let mut state = desktop_state();
        state.explorer.entries.push(dummy_entry("big.pdf"));
        let open_effects = open_window_at(&mut state, 10);
        let (id, req) = open_effects
            .iter()
            .find_map(|eff| match eff {
                Effect::OpenPdfRaster {
                    host: DocHost::Window(id),
                    req,
                    ..
                } => Some((*id, *req)),
                _ => None,
            })
            .expect("OpenPdfRaster emitted");
        let _ = update(
            &mut state,
            AppEvent::PdfOpened {
                host: DocHost::Window(id),
                req,
                result: Ok(PdfDocumentInfo {
                    page_sizes: vec![PageSizePt::from_pt(1000.0, 1000.0)],
                    outline: Vec::new(),
                }),
            },
        );
        let _ = update(
            &mut state,
            AppEvent::DocWindowPdfZoom {
                id,
                zoom: PdfZoom::Percent(400),
            },
        );
        let mut scale_for = |side: u32| {
            let effects = update(
                &mut state,
                AppEvent::DocWindowPdfViewport {
                    id,
                    width_centipt: 120_000,
                    height_centipt: 90_000,
                    pixels_per_point_milli: 2000,
                    max_texture_side: side,
                },
            );
            effects.iter().find_map(|eff| match eff {
                Effect::RenderPdfPages { requests, .. } => requests.first().map(|r| r.scale_milli),
                _ => None,
            })
        };
        let small = scale_for(2048).expect("a render request for the first limit");
        let large = scale_for(4096).expect("a render request after the limit grows");
        assert!(small <= 2048, "{small}");
        assert!(large > small && large <= 4096, "{small} {large}");
        assert_eq!(scale_for(4096), None);
    }

    #[test]
    fn desktop_pdf_page_view_handles_zoom_rotate_navigation_search_and_contents() {
        use crate::pdf_raster::{PageSizePt, PdfDocumentInfo};
        use crate::state::{PdfContentsMode, PdfZoom};
        use clifexp_render::pdf::{PageRotation, PageText, PdfOutlineItem};

        let mut state = desktop_state();
        state.explorer.entries.push(dummy_entry("spec.pdf"));
        let open_effects = open_window_at(&mut state, 10);
        let (id, open_req) = open_effects
            .iter()
            .find_map(|eff| match eff {
                Effect::OpenPdfRaster {
                    host: DocHost::Window(id),
                    req,
                    ..
                } => Some((*id, *req)),
                _ => None,
            })
            .expect("OpenPdfRaster emitted");
        let text_req = open_effects
            .iter()
            .find_map(|eff| match eff {
                Effect::RenderDoc {
                    host: DocHost::Window(w),
                    req,
                    ..
                } if *w == id => Some(*req),
                _ => None,
            })
            .expect("RenderDoc emitted for text layer");
        assert_eq!(state.windows.get(id).map(|w| w.view.mode), Some(ViewMode::Page));

        let page_effects = update(
            &mut state,
            AppEvent::PdfOpened {
                host: DocHost::Window(id),
                req: open_req,
                result: Ok(PdfDocumentInfo {
                    page_sizes: vec![PageSizePt::from_pt(612.0, 792.0); 5],
                    outline: vec![
                        PdfOutlineItem {
                            level: 1,
                            title: "Overview".to_owned(),
                            page: 0,
                        },
                        PdfOutlineItem {
                            level: 1,
                            title: "Details".to_owned(),
                            page: 3,
                        },
                    ],
                }),
            },
        );
        assert!(
            page_effects.iter().any(
                |eff| matches!(eff, Effect::RenderPdfPages { host: DocHost::Window(w), .. } if *w == id)
            )
        );

        let texts: Vec<PageText> = (1..=5)
            .map(|n| PageText::Text(format!("Page {n} body with keyword-{n}.")))
            .collect();
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Window(id),
                req: text_req,
                result: Ok(rendered(clifexp_render::pdf::layout(&texts, 80))),
            },
        );

        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::Char(']'), KeyModifiers::NONE),
            },
        );
        assert_eq!(
            state.windows.get(id).and_then(|w| w.view.page_position()),
            Some((2, 5))
        );

        let _ = command(&mut state, ":page 4");
        assert_eq!(
            state.windows.get(id).and_then(|w| w.view.page_position()),
            Some((4, 5))
        );

        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::Home, KeyModifiers::NONE),
            },
        );
        assert_eq!(
            state.windows.get(id).and_then(|w| w.view.page_position()),
            Some((1, 5))
        );

        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::End, KeyModifiers::NONE),
            },
        );
        assert_eq!(
            state.windows.get(id).and_then(|w| w.view.page_position()),
            Some((5, 5))
        );

        let zoom_effects = command(&mut state, ":zoom 150%");
        assert!(matches!(zoom_effects.as_slice(), [Effect::RenderPdfPages { .. }]));
        assert_eq!(
            state
                .windows
                .get(id)
                .and_then(|w| w.view.pdf.as_ref())
                .map(|p| p.zoom),
            Some(PdfZoom::Percent(150))
        );

        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::Char('0'), KeyModifiers::NONE),
            },
        );
        assert_eq!(
            state
                .windows
                .get(id)
                .and_then(|w| w.view.pdf.as_ref())
                .map(|p| p.zoom),
            Some(PdfZoom::FitWidth)
        );
        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::Char('0'), KeyModifiers::NONE),
            },
        );
        assert_eq!(
            state
                .windows
                .get(id)
                .and_then(|w| w.view.pdf.as_ref())
                .map(|p| p.zoom),
            Some(PdfZoom::FitPage)
        );

        let rot_effects = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::Char('R'), KeyModifiers::SHIFT),
            },
        );
        assert!(
            rot_effects
                .iter()
                .any(|eff| matches!(eff, Effect::RenderPdfPages { .. }))
        );
        assert_eq!(
            state
                .windows
                .get(id)
                .and_then(|w| w.view.pdf.as_ref())
                .map(|p| p.rotation),
            Some(PageRotation::Deg90)
        );

        let reload_effects = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::Char('r'), KeyModifiers::NONE),
            },
        );
        assert!(
            reload_effects
                .iter()
                .any(|eff| matches!(eff, Effect::OpenPdfRaster { reload: true, .. }))
        );

        let _ = update(
            &mut state,
            AppEvent::DocWindowFind {
                id,
                query: "keyword-3".to_owned(),
            },
        );
        assert_eq!(
            state.windows.get(id).and_then(|w| w.view.page_position()),
            Some((3, 5))
        );

        let _ = update(
            &mut state,
            AppEvent::DocWindowKey {
                id,
                key: KeyInput::new(KeyCode::Char('t'), KeyModifiers::NONE),
            },
        );
        assert!(state.windows.get(id).is_some_and(|w| w.view.toc_visible));
        assert_eq!(
            state
                .windows
                .get(id)
                .and_then(|w| w.view.pdf.as_deref())
                .map(crate::state::PdfViewState::effective_contents_mode),
            Some(PdfContentsMode::Outline)
        );

        let thumb_effects = update(
            &mut state,
            AppEvent::DocWindowPdfContentsMode {
                id,
                mode: PdfContentsMode::Thumbnails,
            },
        );
        assert!(
            thumb_effects
                .iter()
                .any(|eff| matches!(eff, Effect::RenderPdfThumbnails { .. }))
        );
    }

    #[test]
    fn tui_pdf_tab_defaults_to_text_and_supports_page_view_navigation_zoom_scroll_rotate_and_search() {
        use crate::pdf_raster::{PageSizePt, PdfDocumentInfo};
        use crate::state::PdfZoom;
        use clifexp_render::pdf::{PageRotation, PageText, PdfOutlineItem};

        let mut state = AppState::new(PathBuf::from("/docs"));
        state.windows_supported = false;
        state.viewport_size = (100, 30);
        let open_effects = update(
            &mut state,
            AppEvent::OpenTab {
                path: PathBuf::from("/docs/manual.pdf"),
                canonical: None,
            },
        );
        let tab_id = state.tabs.active_id();
        assert!(
            open_effects
                .iter()
                .all(|e| !matches!(e, Effect::OpenPdfRaster { .. }))
        );
        let text_req = open_effects
            .iter()
            .find_map(|eff| match eff {
                Effect::RenderDoc {
                    host: DocHost::Tab(id),
                    req,
                    ..
                } if *id == tab_id => Some(*req),
                _ => None,
            })
            .expect("RenderDoc emitted for TUI PDF");
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.mode, ViewMode::Text);

        let texts: Vec<PageText> = (1..=4)
            .map(|n| {
                let mut body = (1..=15)
                    .map(|p| format!("Page {n} paragraph {p}."))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                body.push_str(&format!("\n\nPage {n} body with needle-{n}."));
                PageText::Text(body)
            })
            .collect();
        let _ = update(
            &mut state,
            AppEvent::DocRendered {
                host: DocHost::Tab(tab_id),
                req: text_req,
                result: Ok(rendered(clifexp_render::pdf::layout(&texts, 100))),
            },
        );

        let _ = command(&mut state, ":page 2");
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.page_position(), Some((2, 4)));

        let to_page = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('v'), KeyModifiers::NONE)),
        );
        let open_req = to_page
            .iter()
            .find_map(|eff| match eff {
                Effect::OpenPdfRaster {
                    host: DocHost::Tab(id),
                    req,
                    ..
                } if *id == tab_id => Some(*req),
                _ => None,
            })
            .expect("OpenPdfRaster emitted on switching TUI PDF tab to Page view");

        let vp_effects = update(
            &mut state,
            AppEvent::DocTabPdfViewport {
                id: tab_id,
                width_centipt: 100_000,
                height_centipt: 54_000,
                pixels_per_point_milli: 1000,
            },
        );
        assert!(vp_effects.is_empty());

        let opened_effects = update(
            &mut state,
            AppEvent::PdfOpened {
                host: DocHost::Tab(tab_id),
                req: open_req,
                result: Ok(PdfDocumentInfo {
                    page_sizes: vec![PageSizePt::from_pt(612.0, 792.0); 4],
                    outline: vec![
                        PdfOutlineItem {
                            level: 1,
                            title: "Start".to_owned(),
                            page: 0,
                        },
                        PdfOutlineItem {
                            level: 1,
                            title: "Chapter 4".to_owned(),
                            page: 3,
                        },
                    ],
                }),
            },
        );
        assert!(opened_effects.iter().any(|eff| matches!(
            eff,
            Effect::RenderPdfPages { host: DocHost::Tab(id), requests, .. }
            if *id == tab_id && requests.first().map(|r| r.page) == Some(1)
        )));
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.mode, ViewMode::Page);
        assert_eq!(doc.view.page_position(), Some((2, 4)));
        assert_eq!(
            doc.view.pdf.as_ref().map(|p| (p.single_page, p.zoom)),
            Some((true, PdfZoom::FitPage))
        );

        let next_effects = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char(']'), KeyModifiers::NONE)),
        );
        assert!(
            next_effects
                .iter()
                .any(|e| matches!(e, Effect::RenderPdfPages { .. }))
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.page_position(), Some((3, 4)));

        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('['), KeyModifiers::NONE)),
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.page_position(), Some((2, 4)));

        let zoom_effects = command(&mut state, ":zoom 150%");
        assert!(
            zoom_effects
                .iter()
                .any(|e| matches!(e, Effect::RenderPdfPages { .. }))
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.pdf.as_ref().map(|p| p.zoom), Some(PdfZoom::Percent(150)));
        let initial_y = doc.view.pdf.as_ref().map_or(0, |p| p.scroll_y_centipt);
        assert!(initial_y > 0);

        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('j'), KeyModifiers::NONE)),
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        let scrolled_y = doc.view.pdf.as_ref().map_or(0, |p| p.scroll_y_centipt);
        assert!(scrolled_y > initial_y);
        assert_eq!(doc.view.page_position(), Some((2, 4)));

        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('k'), KeyModifiers::NONE)),
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.pdf.as_ref().map(|p| p.scroll_y_centipt), Some(initial_y));

        let fit_effects = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('0'), KeyModifiers::NONE)),
        );
        assert!(
            fit_effects
                .iter()
                .any(|e| matches!(e, Effect::RenderPdfPages { .. }))
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.pdf.as_ref().map(|p| p.zoom), Some(PdfZoom::FitPage));

        let rot_effects = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char('R'), KeyModifiers::SHIFT)),
        );
        assert!(
            rot_effects
                .iter()
                .any(|e| matches!(e, Effect::RenderPdfPages { .. }))
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(
            doc.view.pdf.as_ref().map(|p| p.rotation),
            Some(PageRotation::Deg90)
        );

        let resize_effects = update(
            &mut state,
            AppEvent::DocTabPdfViewport {
                id: tab_id,
                width_centipt: 80_000,
                height_centipt: 40_000,
                pixels_per_point_milli: 1000,
            },
        );
        assert!(
            resize_effects
                .iter()
                .any(|e| matches!(e, Effect::RenderPdfPages { .. }))
        );

        for ch in "/needle-4".chars() {
            let _ = update(
                &mut state,
                AppEvent::Key(KeyInput::new(KeyCode::Char(ch), KeyModifiers::NONE)),
            );
        }
        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Enter, KeyModifiers::NONE)),
        );
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.page_position(), Some((4, 4)));

        let _ = command(&mut state, ":view text");
        let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
            panic!("expected document tab");
        };
        assert_eq!(doc.view.mode, ViewMode::Text);
        assert_eq!(doc.view.page_position(), Some((4, 4)));
    }

    #[test]
    fn print_command_portal_cancel_and_cups_fallback_and_tui_confirm() {
        use clifexp_platform::print::{PrinterInfo, PrinterState};

        let mut desktop = AppState::new(PathBuf::from("/docs"));
        desktop.windows_supported = true;
        desktop.print_availability = Some(Ok(PrintBackendKind::Portal));
        let pdf = PathBuf::from("/docs/report.pdf");
        let (win_id, _) = desktop
            .windows
            .open(VPath::local(&pdf), pdf.clone(), ViewMode::Page, 0)
            .expect("open pdf window");

        let effects = update(
            &mut desktop,
            AppEvent::DocWindowKey {
                id: win_id,
                key: KeyInput::new(KeyCode::Char('p'), KeyModifiers::CONTROL),
            },
        );
        assert_eq!(
            effects,
            vec![Effect::PrintViaPortal {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
            }]
        );

        let _ = update(
            &mut desktop,
            AppEvent::PrintFinished {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
                via_portal: true,
                result: Ok(PrintOutcome::Cancelled),
            },
        );
        assert!(desktop.status.message.is_none());

        let fallback = update(
            &mut desktop,
            AppEvent::PrintFinished {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
                via_portal: true,
                result: Err(PrintError::PortalUnavailable("no portal".to_owned())),
            },
        );
        assert_eq!(
            fallback,
            vec![Effect::ListPrinters {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
            }]
        );

        let printers = vec![PrinterInfo {
            name: "Office_Laser".to_owned(),
            info: "2nd floor".to_owned(),
            is_default: true,
            accepting_jobs: true,
            state: PrinterState::Idle,
        }];
        let _ = update(
            &mut desktop,
            AppEvent::PrintersListed {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
                result: Ok(PrinterList {
                    printers: printers.clone(),
                    host: "workstation".to_owned(),
                    endpoint: None,
                }),
            },
        );
        let dialog = desktop.print_dialog.as_ref().expect("cups print dialog");
        assert_eq!(dialog.printers[0].name, "Office_Laser");

        let submit = update(
            &mut desktop,
            AppEvent::SubmitCupsPrint {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
                options: PrintJobOptions::single_copy("Office_Laser"),
            },
        );
        assert!(desktop.print_dialog.is_none());
        assert!(matches!(submit.as_slice(), [Effect::PrintViaCups { .. }]));

        let _ = update(
            &mut desktop,
            AppEvent::PrintFinished {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
                via_portal: false,
                result: Ok(PrintOutcome::Submitted {
                    printer: Some("Office_Laser".to_owned()),
                    job_id: Some(12),
                    host: Some("workstation".to_owned()),
                }),
            },
        );
        assert_eq!(
            desktop.status.message.as_ref().map(|m| m.text.as_str()),
            Some("Printed report.pdf on Office_Laser (job #12)")
        );

        let mut tui = AppState::new(PathBuf::from("/docs"));
        tui.windows_supported = false;
        let _ = update(
            &mut tui,
            AppEvent::PrintersListed {
                path: pdf.clone(),
                title: "report.pdf".to_owned(),
                result: Ok(PrinterList {
                    printers,
                    host: "prod-box".to_owned(),
                    endpoint: None,
                }),
            },
        );
        let Overlay::Confirm(confirm) = &tui.overlay else {
            panic!("expected TUI print confirm overlay");
        };
        assert_eq!(
            confirm.prompt,
            "Print report.pdf on Office_Laser (prod-box)? (y/n)"
        );

        let confirmed = update(
            &mut tui,
            AppEvent::Key(KeyInput::new(KeyCode::Char('y'), KeyModifiers::NONE)),
        );
        assert!(matches!(confirmed.as_slice(), [Effect::PrintViaCups { .. }]));

        let mut unavail = AppState::new(PathBuf::from("/docs"));
        unavail.windows_supported = true;
        unavail.print_availability = Some(Err(NO_PRINT_SERVICE.to_owned()));
        let _ = update(&mut unavail, AppEvent::PrintFile(pdf));
        assert_eq!(
            unavail.status.message.as_ref().map(|m| m.text.as_str()),
            Some(NO_PRINT_SERVICE)
        );
    }

    #[test]
    fn uncertain_and_failed_prints_keep_print_available_and_show_the_message() {
        let pdf = PathBuf::from("/docs/report.pdf");
        for (error, expected) in [
            (
                PrintError::uncertain(42),
                "Job 42 may have printed. Check the queue before retrying",
            ),
            (
                PrintError::Failed("Not printed: CUPS answered HTTP 403 Forbidden".to_owned()),
                "print: Not printed: CUPS answered HTTP 403 Forbidden",
            ),
        ] {
            let mut state = AppState::new(PathBuf::from("/docs"));
            state.windows_supported = true;
            state.print_availability = Some(Ok(PrintBackendKind::Cups));
            let effects = update(
                &mut state,
                AppEvent::PrintFinished {
                    path: pdf.clone(),
                    title: "report.pdf".to_owned(),
                    via_portal: false,
                    result: Err(error),
                },
            );
            assert!(effects.is_empty());
            assert_eq!(state.print_availability, Some(Ok(PrintBackendKind::Cups)));
            assert_eq!(
                state.status.message.as_ref().map(|m| m.text.as_str()),
                Some(expected)
            );
        }

        let mut state = AppState::new(PathBuf::from("/docs"));
        state.windows_supported = true;
        state.print_availability = Some(Ok(PrintBackendKind::Cups));
        let _ = update(
            &mut state,
            AppEvent::PrintersListed {
                path: pdf,
                title: "report.pdf".to_owned(),
                result: Err(PrintError::Failed("CUPS answered HTTP 403 Forbidden".to_owned())),
            },
        );
        assert_eq!(state.print_availability, Some(Ok(PrintBackendKind::Cups)));
        assert_eq!(
            state.status.message.as_ref().map(|m| m.text.as_str()),
            Some("print: CUPS answered HTTP 403 Forbidden")
        );
    }

    #[test]
    fn refused_cups_configuration_reaches_the_user_instead_of_no_print_service() {
        use clifexp_platform::print::ENCRYPTION_UNSUPPORTED;

        let pdf = PathBuf::from("/docs/report.pdf");
        let mut state = AppState::new(PathBuf::from("/docs"));
        state.windows_supported = true;
        let _ = update(
            &mut state,
            AppEvent::PrintAvailability(Err(ENCRYPTION_UNSUPPORTED.to_owned())),
        );
        let _ = update(&mut state, AppEvent::PrintFile(pdf.clone()));
        assert_eq!(
            state.status.message.as_ref().map(|m| m.text.as_str()),
            Some(ENCRYPTION_UNSUPPORTED)
        );

        let mut state = AppState::new(PathBuf::from("/docs"));
        state.windows_supported = true;
        state.print_availability = Some(Ok(PrintBackendKind::Cups));
        let _ = update(
            &mut state,
            AppEvent::PrintersListed {
                path: pdf,
                title: "report.pdf".to_owned(),
                result: Err(PrintError::Unavailable(ENCRYPTION_UNSUPPORTED.to_owned())),
            },
        );
        assert_eq!(
            state.status.message.as_ref().map(|m| m.text.as_str()),
            Some(ENCRYPTION_UNSUPPORTED)
        );
        assert_eq!(
            state.print_availability,
            Some(Err(ENCRYPTION_UNSUPPORTED.to_owned()))
        );
    }

    #[test]
    fn tui_confirmation_and_desktop_dialog_say_not_encrypted_and_carry_the_endpoint() {
        use clifexp_platform::print::{CupsEndpoint, PrinterInfo, PrinterState};

        let endpoint = CupsEndpoint::Tcp {
            host: "print.example".to_owned(),
            port: 631,
        };
        let listed = || AppEvent::PrintersListed {
            path: PathBuf::from("/docs/report.pdf"),
            title: "report.pdf".to_owned(),
            result: Ok(PrinterList {
                printers: vec![PrinterInfo {
                    name: "Office_Laser".to_owned(),
                    info: String::new(),
                    is_default: true,
                    accepting_jobs: true,
                    state: PrinterState::Idle,
                }],
                host: "print.example, not encrypted".to_owned(),
                endpoint: Some(CupsEndpoint::Tcp {
                    host: "print.example".to_owned(),
                    port: 631,
                }),
            }),
        };

        let mut tui = AppState::new(PathBuf::from("/docs"));
        tui.windows_supported = false;
        let _ = update(&mut tui, listed());
        let Overlay::Confirm(confirm) = &tui.overlay else {
            panic!("expected TUI print confirm overlay");
        };
        assert_eq!(
            confirm.prompt,
            "Print report.pdf on Office_Laser (print.example, not encrypted)? (y/n)"
        );
        let confirmed = update(
            &mut tui,
            AppEvent::Key(KeyInput::new(KeyCode::Char('y'), KeyModifiers::NONE)),
        );
        let [Effect::PrintViaCups { options, .. }] = confirmed.as_slice() else {
            panic!("expected one PrintViaCups effect");
        };
        assert_eq!(options.endpoint, Some(endpoint.clone()));

        let mut desktop = AppState::new(PathBuf::from("/docs"));
        desktop.windows_supported = true;
        let _ = update(&mut desktop, listed());
        let dialog = desktop.print_dialog.as_ref().expect("dialog");
        assert_eq!(dialog.host, "print.example, not encrypted");
        assert_eq!(dialog.endpoint, Some(endpoint));
    }

    #[test]
    fn state_module_has_no_fs_or_process_usage() {
        let sources = [
            ("cli.rs", include_str!("cli.rs")),
            ("completion.rs", include_str!("completion.rs")),
            ("filter.rs", include_str!("filter.rs")),
            ("keymap.rs", include_str!("keymap.rs")),
            ("mod.rs", include_str!("mod.rs")),
            ("pdf_view.rs", include_str!("pdf_view.rs")),
            ("req.rs", include_str!("req.rs")),
            ("types.rs", include_str!("types.rs")),
            ("ui_commands.rs", include_str!("ui_commands.rs")),
            ("update.rs", include_str!("update.rs")),
        ];
        let forbidden = ["std::fs", "std::process", "std::net"];
        for (name, src) in sources {
            let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
            for pat in forbidden {
                assert!(
                    !prod.contains(pat),
                    "forbidden I/O usage `{pat}` found in state/{name}"
                );
            }
        }
    }
}
