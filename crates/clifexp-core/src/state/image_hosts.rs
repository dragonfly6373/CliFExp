use std::path::{Path, PathBuf};
use std::sync::Arc;

use clifexp_platform::config::ImageOpenIn;
use clifexp_platform::vfs::VPath;

use crate::event::Effect;
use crate::image::{DecodedImage, THUMBNAIL_SIZE, zoom_in_step, zoom_out_step};
use crate::input::KeyInput;
use crate::state::image_windows::{ImageHost, ImageWindowId, WINDOWS_DESKTOP_ONLY};
use crate::state::keymap::{Action, KeyContext, lookup_key};
use crate::state::req::ReqId;
use crate::state::types::{AppState, ExplorerState, ImageModalState, Overlay};

pub(super) fn wants_window(state: &AppState) -> bool {
    state.windows_supported && state.config.file.image.open_in == ImageOpenIn::Window
}

fn viewer_mut(state: &mut AppState, host: ImageHost) -> Option<(&mut ImageModalState, (u32, u32), bool)> {
    match host {
        ImageHost::Modal => {
            let target = state.image_target;
            let thumbnails = state.image_thumbnails;
            match &mut state.overlay {
                Overlay::Image(modal) => Some((modal, target, thumbnails)),
                _ => None,
            }
        }
        ImageHost::Window(id) => state.image_windows.get_mut(id).map(|window| {
            let target = window.target;
            (&mut window.viewer, target, true)
        }),
    }
}

pub(super) fn image_decoded(
    state: &mut AppState,
    host: ImageHost,
    req: ReqId,
    result: Result<Arc<DecodedImage>, String>,
) {
    let Some((viewer, _, _)) = viewer_mut(state, host) else {
        return;
    };
    if !viewer.decode_req.is_current(req) {
        return;
    }
    match result {
        Ok(image) => {
            viewer.decoded_size = Some((image.source_width, image.source_height));
            viewer.decoded = Some(image);
            viewer.error = None;
        }
        Err(err) => {
            viewer.decoded = None;
            viewer.error = Some(err);
        }
    }
    state.dirty = true;
}

pub(super) fn thumbnail_decoded(
    state: &mut AppState,
    host: ImageHost,
    path: PathBuf,
    result: Result<Arc<DecodedImage>, String>,
) {
    let Some((viewer, _, _)) = viewer_mut(state, host) else {
        return;
    };
    if viewer.gallery[viewer.filmstrip_range()].contains(&path) {
        let _ = viewer.thumbnails.insert(path, result.ok());
        state.dirty = true;
    }
}

pub(super) fn prefetch_neighbors(viewer: &ImageModalState, view_box: (u32, u32)) -> Vec<Effect> {
    let paths = viewer.neighbor_paths();
    if paths.is_empty() {
        return Vec::new();
    }
    vec![Effect::PrefetchImages {
        paths,
        target: view_box,
    }]
}

pub(super) fn request_image(
    host: ImageHost,
    viewer: &mut ImageModalState,
    view_box: (u32, u32),
    clear: bool,
) -> Vec<Effect> {
    let Some(path) = viewer.current_path().map(ToOwned::to_owned) else {
        return Vec::new();
    };
    if clear {
        viewer.decoded_size = None;
        viewer.decoded = None;
        viewer.error = None;
        viewer.zoom = None;
        viewer.quarter_turns = 0;
    }
    let req = viewer.decode_req.next();
    let target = viewer.decode_target(view_box);
    let mut effects = vec![Effect::DecodeImage {
        host,
        req,
        path,
        target,
    }];
    if clear {
        effects.extend(prefetch_neighbors(viewer, view_box));
    }
    effects
}

pub(super) fn request_thumbnails(
    host: ImageHost,
    viewer: &mut ImageModalState,
    enabled: bool,
) -> Vec<Effect> {
    if !enabled {
        return Vec::new();
    }
    let range = viewer.filmstrip_range();
    let window = &viewer.gallery[range];
    viewer.thumbnails.retain(|path, _| window.contains(path));
    let paths: Vec<PathBuf> = window
        .iter()
        .filter(|path| !viewer.thumbnails.contains_key(*path))
        .cloned()
        .collect();
    if paths.is_empty() {
        return Vec::new();
    }
    vec![Effect::DecodeThumbnails {
        host,
        paths,
        size: THUMBNAIL_SIZE,
    }]
}

fn refit_image(host: ImageHost, viewer: &mut ImageModalState, view_box: (u32, u32)) -> Vec<Effect> {
    let needs = match &viewer.decoded {
        Some(image) => viewer.decode_target(view_box) != (image.width, image.height),
        None => viewer.error.is_none(),
    };
    if needs {
        request_image(host, viewer, view_box, false)
    } else {
        Vec::new()
    }
}

fn show_current(
    host: ImageHost,
    viewer: &mut ImageModalState,
    view_box: (u32, u32),
    thumbnails: bool,
) -> Vec<Effect> {
    let mut effects = request_image(host, viewer, view_box, true);
    effects.extend(request_thumbnails(host, viewer, thumbnails));
    effects
}

pub(super) fn cycle_image(state: &mut AppState, host: ImageHost, forward: bool) -> Vec<Effect> {
    let Some((viewer, view_box, thumbnails)) = viewer_mut(state, host) else {
        return Vec::new();
    };
    let moved = if forward {
        viewer.next_image()
    } else {
        viewer.prev_image()
    };
    if !moved {
        return Vec::new();
    }
    let effects = show_current(host, viewer, view_box, thumbnails);
    state.dirty = true;
    effects
}

pub(super) fn select_image(state: &mut AppState, host: ImageHost, index: usize) -> Vec<Effect> {
    let Some((viewer, view_box, thumbnails)) = viewer_mut(state, host) else {
        return Vec::new();
    };
    if index >= viewer.gallery.len() || index == viewer.index {
        return Vec::new();
    }
    viewer.index = index;
    let effects = show_current(host, viewer, view_box, thumbnails);
    state.dirty = true;
    effects
}

pub(super) fn set_image_zoom(state: &mut AppState, host: ImageHost, zoom: Option<u16>) -> Vec<Effect> {
    let Some((viewer, view_box, _)) = viewer_mut(state, host) else {
        return Vec::new();
    };
    if viewer.zoom == zoom {
        return Vec::new();
    }
    viewer.zoom = zoom;
    let effects = refit_image(host, viewer, view_box);
    state.dirty = true;
    effects
}

pub(super) fn step_image_zoom(state: &mut AppState, host: ImageHost, zoom_in: bool) -> Vec<Effect> {
    let Some((viewer, view_box, _)) = viewer_mut(state, host) else {
        return Vec::new();
    };
    let Some(current) = viewer.display_percent(view_box) else {
        return Vec::new();
    };
    let next = if zoom_in {
        zoom_in_step(current)
    } else {
        zoom_out_step(current)
    };
    set_image_zoom(state, host, Some(next))
}

pub(super) fn rotate_image(state: &mut AppState, host: ImageHost) -> Vec<Effect> {
    let Some((viewer, view_box, _)) = viewer_mut(state, host) else {
        return Vec::new();
    };
    viewer.quarter_turns = (viewer.quarter_turns + 1) % 4;
    let effects = refit_image(host, viewer, view_box);
    state.dirty = true;
    effects
}

pub(super) fn toggle_fullscreen(state: &mut AppState, host: ImageHost) {
    if let Some((viewer, _, _)) = viewer_mut(state, host) {
        viewer.fullscreen = !viewer.fullscreen;
        state.dirty = true;
    }
}

pub(super) fn set_image_viewport(state: &mut AppState, width: u32, height: u32) -> Vec<Effect> {
    let target = (width.max(1), height.max(1));
    if state.image_target == target {
        return Vec::new();
    }
    state.image_target = target;
    match &mut state.overlay {
        Overlay::Image(modal) => refit_image(ImageHost::Modal, modal, target),
        _ => Vec::new(),
    }
}

pub(super) fn window_viewport(
    state: &mut AppState,
    id: ImageWindowId,
    width: u32,
    height: u32,
) -> Vec<Effect> {
    let target = (width.max(1), height.max(1));
    state.image_windows.target_hint = target;
    let Some(window) = state.image_windows.get_mut(id) else {
        return Vec::new();
    };
    if window.target == target {
        return Vec::new();
    }
    window.target = target;
    state.dirty = true;
    refit_image(ImageHost::Window(id), &mut window.viewer, target)
}

pub(super) fn build_image_gallery(explorer: &ExplorerState, current: &Path) -> (Vec<PathBuf>, usize) {
    if current.parent() != Some(explorer.cwd.path.as_path()) {
        return (vec![current.to_path_buf()], 0);
    }
    let gallery = explorer_images(explorer, current);
    match gallery.iter().position(|p| p == current) {
        Some(index) => (gallery, index),
        None => (vec![current.to_path_buf()], 0),
    }
}

pub(super) fn explorer_images(explorer: &ExplorerState, current: &Path) -> Vec<PathBuf> {
    (0..explorer.visible_len())
        .filter_map(|row| explorer.visible_entry(row))
        .filter(|entry| {
            entry.path == current
                || clifexp_render::classify::classify_by_extension(&entry.path).is_some_and(|t| t.is_image())
        })
        .map(|entry| entry.path.clone())
        .collect()
}

pub(super) const fn listing_generation(explorer: &ExplorerState) -> (u64, u64) {
    (explorer.filter_gen, explorer.entries_gen)
}

pub(super) fn open_modal(state: &mut AppState, vpath: &VPath) -> Vec<Effect> {
    if !state.tabs.is_explorer_active() {
        let _ = state.tabs.select(0);
    }
    let (gallery, index) = build_image_gallery(&state.explorer, &vpath.path);
    let mut modal = ImageModalState::new(gallery, index);
    modal.listing = listing_generation(&state.explorer);
    let effects = show_current(
        ImageHost::Modal,
        &mut modal,
        state.image_target,
        state.image_thumbnails,
    );
    state.overlay = Overlay::Image(modal);
    state.dirty = true;
    effects
}

pub(super) fn open_window(state: &mut AppState, path: &Path) -> Vec<Effect> {
    if !state.windows_supported {
        state.status.set_error(WINDOWS_DESKTOP_ONLY);
        state.dirty = true;
        return Vec::new();
    }
    let (gallery, index) = build_image_gallery(&state.explorer, path);
    open_viewer(state, ImageModalState::new(gallery, index))
}

fn open_viewer(state: &mut AppState, viewer: ImageModalState) -> Vec<Effect> {
    state.dirty = true;
    let others = state.windows.list.len();
    match state.image_windows.open(viewer, others) {
        Err(message) => {
            state.status.set_error(message);
            Vec::new()
        }
        Ok((_, false)) => Vec::new(),
        Ok((id, true)) => {
            let Some(window) = state.image_windows.get_mut(id) else {
                return Vec::new();
            };
            let target = window.target;
            show_current(ImageHost::Window(id), &mut window.viewer, target, true)
        }
    }
}

pub(super) fn pop_out(state: &mut AppState) -> Vec<Effect> {
    if !state.windows_supported {
        state.status.set_error(WINDOWS_DESKTOP_ONLY);
        state.dirty = true;
        return Vec::new();
    }
    let Overlay::Image(modal) = &state.overlay else {
        return Vec::new();
    };
    let current = modal.current_path().map(Path::to_path_buf);
    let viewer = ImageModalState::new(modal.gallery.clone(), modal.index);
    let effects = open_viewer(state, viewer);
    if current.is_some_and(|path| state.image_windows.find(&path).is_some()) {
        state.overlay = Overlay::None;
    }
    effects
}

pub(super) fn window_key(state: &mut AppState, id: ImageWindowId, key: KeyInput) -> Vec<Effect> {
    lookup_key(KeyContext::ImageWindow, key).map_or_else(Vec::new, |action| window_action(state, id, action))
}

pub(super) fn window_action(state: &mut AppState, id: ImageWindowId, action: Action) -> Vec<Effect> {
    let host = ImageHost::Window(id);
    match action {
        Action::ImageNext => cycle_image(state, host, true),
        Action::ImagePrev => cycle_image(state, host, false),
        Action::ImageZoomIn => step_image_zoom(state, host, true),
        Action::ImageZoomOut => step_image_zoom(state, host, false),
        Action::ImageZoomFit => set_image_zoom(state, host, None),
        Action::ImageRotate => rotate_image(state, host),
        Action::ImageFullscreen => {
            toggle_fullscreen(state, host);
            Vec::new()
        }
        Action::CloseWindow | Action::CloseOverlay => {
            window_closed(state, id);
            Vec::new()
        }
        _ => Vec::new(),
    }
}

pub(super) fn window_focused(state: &mut AppState, id: ImageWindowId) {
    let _ = state.image_windows.touch(id);
}

pub(super) fn window_closed(state: &mut AppState, id: ImageWindowId) {
    if state.image_windows.close(id) {
        state.dirty = true;
    }
}

pub(super) fn window_reveal(state: &mut AppState, id: ImageWindowId) -> Vec<Effect> {
    let Some(path) = state
        .image_windows
        .get(id)
        .and_then(|window| window.viewer.current_path().map(Path::to_path_buf))
    else {
        return Vec::new();
    };
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    let target = VPath {
        backend: state.explorer.cwd.backend.clone(),
        path: parent.to_path_buf(),
    };
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
    let _ = state.tabs.select(0);
    state.dirty = true;
    vec![state.explorer.request_load(target, name)]
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use clifexp_platform::config::ImageOpenIn;
    use clifexp_platform::meta::{Entry, EntryKind};
    use clifexp_platform::vfs::VPath;
    use clifexp_render::classify::OpenTarget;

    use super::*;
    use crate::event::{AppEvent, OpenMode, ResolvedOpen};
    use crate::image::DecodedImage;
    use crate::input::{KeyCode, KeyInput, KeyModifiers};
    use crate::state::doc_view::ViewMode;
    use crate::state::doc_windows::{MAX_WINDOWS, TOO_MANY_WINDOWS};
    use crate::state::ui_commands;
    use crate::state::update::update;

    fn entry(name: &str) -> Entry {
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

    fn loaded(desktop: bool, names: &[&str]) -> AppState {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        state.windows_supported = desktop;
        state.image_thumbnails = desktop;
        let effect = state.explorer.request_load(VPath::local("/tmp"), None);
        let Effect::LoadDir { req, .. } = effect else {
            panic!("expected LoadDir, got {effect:?}");
        };
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/tmp"),
                result: Ok(names.iter().map(|name| entry(name)).collect()),
            },
        );
        state
    }

    fn key(code: KeyCode) -> KeyInput {
        KeyInput::new(code, KeyModifiers::NONE)
    }

    fn select(state: &mut AppState, name: &str) {
        state.explorer.cursor = (0..state.explorer.visible_len())
            .find(|&row| state.explorer.visible_entry(row).is_some_and(|e| e.name == name))
            .expect("entry");
    }

    fn classified(state: &mut AppState, event: AppEvent) -> Vec<Effect> {
        let effects = update(state, event);
        let Some(Effect::ClassifyOpen { req, path, size, how }) = effects.first() else {
            panic!("expected ClassifyOpen, got {effects:?}");
        };
        update(
            state,
            AppEvent::OpenClassified {
                req: *req,
                path: path.clone(),
                target: OpenTarget::Image,
                size: *size,
                image_dimensions: Some((10, 10)),
                how: *how,
            },
        )
    }

    fn only_window(state: &AppState) -> &crate::state::image_windows::ImageWindow {
        assert_eq!(
            state.image_windows.list.len(),
            1,
            "{:?}",
            state.image_windows.list
        );
        &state.image_windows.list[0]
    }

    fn decoded(width: u32, height: u32) -> Arc<DecodedImage> {
        Arc::new(DecodedImage {
            width,
            height,
            source_width: width,
            source_height: height,
            rgba: vec![0; (width * height * 4) as usize],
        })
    }

    fn error_text(state: &AppState) -> Option<&str> {
        state.status.message.as_ref().map(|m| m.text.as_str())
    }

    #[test]
    fn open_in_window_opens_the_selected_image_with_its_gallery_on_the_desktop() {
        let mut state = loaded(true, &["a.png", "b.png", "notes.md"]);
        select(&mut state, "b.png");
        let effects = classified(&mut state, AppEvent::Action(Action::OpenInWindow));
        let window = only_window(&state);
        let host = ImageHost::Window(window.id);
        assert_eq!(
            window.viewer.gallery,
            [PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b.png")]
        );
        assert_eq!(window.viewer.index, 1);
        assert_eq!(window.title(), "b.png (2/2)");
        assert!(matches!(state.overlay, Overlay::None));
        assert!(matches!(effects.first(), Some(Effect::DecodeImage { host: h, .. }) if *h == host));
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::DecodeThumbnails { host: h, .. } if *h == host))
        );
    }

    #[test]
    fn open_in_window_is_refused_outside_the_desktop() {
        let mut state = loaded(false, &["a.png"]);
        assert!(update(&mut state, AppEvent::Action(Action::OpenInWindow)).is_empty());
        assert!(state.image_windows.list.is_empty());
        assert_eq!(error_text(&state), Some(WINDOWS_DESKTOP_ONLY));
    }

    #[test]
    fn enter_on_an_image_follows_the_open_in_setting_on_the_desktop_only() {
        let mut state = loaded(true, &["a.png"]);
        let _ = classified(&mut state, AppEvent::Key(key(KeyCode::Enter)));
        assert!(matches!(state.overlay, Overlay::Image(_)));
        assert!(state.image_windows.list.is_empty());

        let mut state = loaded(true, &["a.png"]);
        state.config.file.image.open_in = ImageOpenIn::Window;
        let _ = classified(&mut state, AppEvent::Key(key(KeyCode::Enter)));
        assert!(matches!(state.overlay, Overlay::None));
        assert_eq!(
            only_window(&state).viewer.current_path(),
            Some(Path::new("/tmp/a.png"))
        );

        let mut state = loaded(false, &["a.png"]);
        state.config.file.image.open_in = ImageOpenIn::Window;
        let _ = classified(&mut state, AppEvent::Key(key(KeyCode::Enter)));
        assert!(matches!(state.overlay, Overlay::Image(_)));
        assert!(state.image_windows.list.is_empty());
    }

    #[test]
    fn the_modal_pops_out_into_a_window_keeping_the_gallery_position() {
        let mut state = loaded(true, &["a.png", "b.png", "c.png"]);
        let _ = open_modal(&mut state, &VPath::local("/tmp/b.png"));
        let _ = update(&mut state, AppEvent::Key(key(KeyCode::Right)));
        let effects = update(&mut state, AppEvent::Key(key(KeyCode::Char('w'))));
        assert!(matches!(state.overlay, Overlay::None));
        let window = only_window(&state);
        assert_eq!(window.viewer.index, 2);
        assert_eq!(window.viewer.gallery.len(), 3);
        assert!(matches!(
            effects.first(),
            Some(Effect::DecodeImage {
                host: ImageHost::Window(_),
                ..
            })
        ));

        let mut state = loaded(false, &["a.png"]);
        let _ = open_modal(&mut state, &VPath::local("/tmp/a.png"));
        assert!(update(&mut state, AppEvent::Key(key(KeyCode::Char('w')))).is_empty());
        assert!(matches!(state.overlay, Overlay::Image(_)));
        assert_eq!(error_text(&state), Some(WINDOWS_DESKTOP_ONLY));
    }

    #[test]
    fn decode_results_reach_only_their_own_host() {
        let mut state = loaded(true, &["a.png", "b.png"]);
        let _ = open_window(&mut state, Path::new("/tmp/a.png"));
        let _ = open_modal(&mut state, &VPath::local("/tmp/b.png"));
        let id = only_window(&state).id;
        let req = only_window(&state).viewer.decode_req.latest();
        let _ = update(
            &mut state,
            AppEvent::ImageDecoded {
                host: ImageHost::Window(id),
                req,
                result: Ok(decoded(4, 3)),
            },
        );
        assert_eq!(only_window(&state).viewer.decoded_size, Some((4, 3)));
        let Overlay::Image(modal) = &state.overlay else {
            panic!("modal");
        };
        assert!(modal.is_loading());
        let _ = update(
            &mut state,
            AppEvent::ThumbnailDecoded {
                host: ImageHost::Window(id),
                path: PathBuf::from("/tmp/b.png"),
                result: Ok(decoded(2, 2)),
            },
        );
        assert!(
            only_window(&state)
                .viewer
                .thumbnails
                .contains_key(Path::new("/tmp/b.png"))
        );
        let Overlay::Image(modal) = &state.overlay else {
            panic!("modal");
        };
        assert!(modal.thumbnails.is_empty());
    }

    #[test]
    fn window_keys_browse_zoom_rotate_go_fullscreen_and_close() {
        let mut state = loaded(true, &["a.png", "b.png"]);
        let _ = open_window(&mut state, Path::new("/tmp/a.png"));
        let id = only_window(&state).id;
        let press =
            |state: &mut AppState, code| update(state, AppEvent::ImageWindowKey { id, key: key(code) });
        let effects = press(&mut state, KeyCode::Char('n'));
        assert_eq!(only_window(&state).viewer.index, 1);
        assert!(
            matches!(effects.first(), Some(Effect::DecodeImage { host: ImageHost::Window(w), .. }) if *w == id)
        );
        let _ = press(&mut state, KeyCode::Char('r'));
        assert_eq!(only_window(&state).viewer.quarter_turns, 1);
        let _ = press(&mut state, KeyCode::Char('f'));
        assert!(only_window(&state).viewer.fullscreen);
        let _ = press(&mut state, KeyCode::Char('+'));
        let _ = press(&mut state, KeyCode::Char('j'));
        assert!(state.focus == crate::state::types::Focus::Viewport);
        let _ = press(&mut state, KeyCode::Esc);
        assert!(state.image_windows.list.is_empty());
    }

    #[test]
    fn image_and_document_windows_share_the_limit_of_eight() {
        let mut state = loaded(true, &["a.png", "b.png"]);
        for n in 0..MAX_WINDOWS - 1 {
            let path = PathBuf::from(format!("/docs/{n}.md"));
            let _ = state
                .windows
                .open(VPath::local(&path), path, ViewMode::Formatted, 0)
                .expect("doc window");
        }
        let _ = open_window(&mut state, Path::new("/tmp/a.png"));
        assert_eq!(state.image_windows.list.len(), 1);
        assert!(open_window(&mut state, Path::new("/tmp/b.png")).is_empty());
        assert_eq!(error_text(&state), Some(TOO_MANY_WINDOWS));
        let path = PathBuf::from("/docs/last.md");
        let others = state.image_windows.list.len();
        assert_eq!(
            state
                .windows
                .open(VPath::local(&path), path, ViewMode::Formatted, others),
            Err(TOO_MANY_WINDOWS)
        );
    }

    #[test]
    fn window_viewport_refits_only_that_window_and_seeds_new_windows() {
        let mut state = loaded(true, &["a.png", "b.png"]);
        let _ = open_window(&mut state, Path::new("/tmp/a.png"));
        let id = only_window(&state).id;
        let before = state.image_target;
        let effects = update(
            &mut state,
            AppEvent::ImageWindowViewport {
                id,
                width: 640,
                height: 480,
            },
        );
        assert_eq!(only_window(&state).target, (640, 480));
        assert_eq!(state.image_target, before);
        assert!(matches!(
            effects.as_slice(),
            [Effect::DecodeImage {
                target: (640, 480),
                ..
            }]
        ));
        assert_eq!(state.image_windows.target_hint, (640, 480));
    }

    #[test]
    fn window_command_resolves_files_into_windows_and_refuses_folders() {
        let mut state = loaded(false, &["a.png"]);
        let _ = ui_commands::dispatch(&mut state, "window a.png");
        assert_eq!(error_text(&state), Some(WINDOWS_DESKTOP_ONLY));

        let mut state = loaded(true, &["a.png", "sub"]);
        let effects = ui_commands::dispatch(&mut state, "window a.png").expect("ui command");
        let Some(Effect::ResolveOpen {
            req,
            path,
            display,
            mode: OpenMode::Window,
        }) = effects.first().cloned()
        else {
            panic!("expected ResolveOpen in a window, got {effects:?}");
        };
        let _ = update(
            &mut state,
            AppEvent::OpenResolved {
                req,
                path,
                display,
                mode: OpenMode::Window,
                resolved: Ok(ResolvedOpen::File {
                    target: OpenTarget::Image,
                    size: 42,
                    image_dimensions: Some((10, 10)),
                }),
            },
        );
        assert_eq!(
            only_window(&state).viewer.current_path(),
            Some(Path::new("/tmp/a.png"))
        );

        let effects = ui_commands::dispatch(&mut state, "window sub").expect("ui command");
        let Some(Effect::ResolveOpen {
            req, path, display, ..
        }) = effects.first().cloned()
        else {
            panic!("expected ResolveOpen, got {effects:?}");
        };
        let _ = update(
            &mut state,
            AppEvent::OpenResolved {
                req,
                path,
                display,
                mode: OpenMode::Window,
                resolved: Ok(ResolvedOpen::Directory),
            },
        );
        assert_eq!(error_text(&state), Some("cannot open directory in a window: sub"));
    }

    #[test]
    fn reveal_loads_the_image_folder_and_selects_the_image() {
        let mut state = loaded(true, &["a.png"]);
        let _ = open_window(&mut state, Path::new("/srv/pics/cat.png"));
        let id = only_window(&state).id;
        let effects = update(&mut state, AppEvent::ImageWindowReveal(id));
        assert!(matches!(
            effects.as_slice(),
            [Effect::LoadDir { path, .. }] if path.path == Path::new("/srv/pics")
        ));
        assert_eq!(state.explorer.pending_select.as_deref(), Some("cat.png"));
    }
}
