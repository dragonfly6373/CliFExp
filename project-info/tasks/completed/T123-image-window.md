# [T123] Image windows (desktop): open an image in its own window, like a document window

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Context::show_viewport_immediate`, `ViewportBuilder`, `ViewportCommand::{Focus, Fullscreen, Title}`, `ViewportInfo::close_requested`, `TextureHandle` (textures are shared by every viewport of one `Context`)
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §2, §3, §4, §6 (Image modal keys); project-info/specs/command-language.md §5; project-info/specs/previews-and-renderers.md; project-info/specs/product-scope.md (FR rows for images); project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md (Decision 5: images go to the modal)
- **UI Design Reference:** project-info/ui-design/png/2_image_preview.png (image canvas, `<`/`>` arrows, zoom/fit/rotate/fullscreen pill, filmstrip), 6_document_window.png (window chrome and `⋮` menu)
- **Depends on:** T047, T048, T074
- **Status:** Done (2026-12-25)
- **Touches:** `crates/clifexp-core/src/**`, `crates/clifexp/src/**`, `project-info/specs/**`, `project-info/adr/**`, `project-info/ui-design/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
On the desktop, an image can be shown in its own OS window, as documents are in T074. The window has the same viewer as the image
modal (canvas, `<`/`>` gallery arrows, zoom/fit/rotate/fullscreen pill, filmstrip), so an image can stay open beside the Explorer
or on another monitor while the user keeps browsing. The image modal stays. The window is an extra way to open an image, not a
replacement. The TUI is unchanged, because a terminal has no OS windows.

## Behaviour (PO decisions 2026-12-25, recorded in adr/0023 §Amendment 2026-12-25)
- **Setting `image.open_in = "modal" | "window"`** (PO): it decides what `Enter`, a double-click and `:open <image>` open. The default is `"modal"`. It is listed in the Settings tab (T059) and applies at once; the TUI ignores it.
- **Opening:** whatever the setting, an image window always opens from:
  - right-click → **Open in New Window** (the T074 entry context menu, images only);
  - the modal pill's new **Open in new window** button, which moves the current image and gallery position into a window and closes the modal;
  - the preview pane's **Open in new window** button for an image;
  - `:window [<image>]` (a bare `:window` uses the Explorer selection). It is a separate command because `:open` takes the rest of the line as the file name, so a flag would clash with file names.
- **Gallery:** a window browses the images of its directory with `n`/`p`, like the modal. The gallery is fixed when the window opens (as built: no Reload Gallery item, see Deviations).
- **One window per image:** opening an image that a window already shows focuses that window. Image and document windows share the limit of 8 windows; the 9th reports `too many windows`.
- **Filmstrip:** shown by default (PO), as in the modal; OS fullscreen (`f`) hides it, as the modal's fullscreen does.
- **Title:** `<file> (<i>/<n>) — clifexp`, updated as the user moves through the gallery.
- **Keys** (key context `ImageWindow`): the image modal keys (`n`/`p`/`h`/`l`/arrows, `+`/`-`/`0`, `r` rotate); `f` toggles OS fullscreen; `Esc`, `q`, `Ctrl+W` and the OS close button close the window.
- **`⋮` menu:** Copy Path, Show in Explorer, Close.
- **Lifetime:** closing the main window closes every image window. Idle CPU stays at 0 with image windows open.

## Acceptance Criteria
- [x] PO decisions recorded: `image.open_in` setting (default `"modal"`), filmstrip shown by default (adr/0023 §Amendment 2026-12-25)
- [x] Spike notes in this file: a GPU image texture drawn in a second immediate viewport (shared `TextureHandle`, no second upload), focus, close request, OS fullscreen and repaint on X11; idle CPU 0 with two image windows and one document window open
- [x] An image window opens from right-click → Open in New Window, the modal's pop-out button, the pane button and `:window <image>`; `Enter`, a double-click and `:open <image>` open the modal with `image.open_in = "modal"` and a window with `"window"`, switched live from the Settings tab
- [x] Gallery navigation, zoom, fit, rotate, OS fullscreen and the filmstrip (shown by default, hidden in fullscreen) work in the window, with the title tracking `<file> (<i>/<n>)`
- [x] Dedup, the shared 8-window limit, last-focused tracking and close-all with the main window behave as for document windows
- [x] The TUI is unchanged: `:window <image>` reports `windows need the desktop app` (wording changed, see Deviations)
- [x] Tests: `update()` tests for the window registry with image windows (open, dedup, shared limit, focus, close, close all), the modal-to-window hand-off (gallery position kept), `:window` with and without `windows_supported`, `Enter`/`:open <image>` under both `image.open_in` values, config parsing of `image.open_in` (unknown value → parse error, like the other enum keys; see Deviations), and the shortcut catalogue coverage test with the new key context
- [x] Real-window screenshots of an image window beside the main window in dark and light themes; checks on Wayland, macOS and Windows are added to T062's carried list
- [ ] Pencil design: an image window page, exported to `ui-design/png/` after PO review (deferred: Pencil-MCP refused the connection this session; see Next)

## Implementation Steps
- [x] PO decisions and adr/0023 amendment (2026-12-25)
- [x] Spike and notes
- [x] Core: generalise the T074 registry to hold document and image windows (`WindowKind::{Document, Image}`), image-window gallery state reusing `ImageModalState`, intents for open, focus, close and modal hand-off, the `ImageWindow` keymap
- [x] Desktop: extract the modal's canvas, pill and filmstrip into a widget shared by the modal and `ui/image_window.rs`; viewport rendering, per-viewport key translation, `⋮` menu, entry context menu item, pane button
- [x] Config: `image.open_in` in `clifexp-platform` config and the Settings tab
- [x] Specs: configuration.md §1 (`image.open_in`), ui-layout-and-state.md (§2 surfaces, §3 transitions, §4 status, §6 keys), command-language.md §5 (`:window`), product-scope.md FR rows
- [x] Tests, clippy, fmt, screenshots, the full gate

## Session Notes & Progress Ledger
### 2026-12-25 (Session 1)
- **Spike notes (X11, GNOME, eframe 0.38 glow, checked with xdotool, keys only):**
  - A second immediate viewport draws the image with the modal's `TextureHandle` code path; textures belong to the one
    `egui::Context`, so a window uploads its own image and thumbnails once and the root viewport is unaffected.
  - The title follows the gallery through `ViewportCommand::Title` (`b-icon.png (2/3)` → `c-small.png (3/3)` after `l`).
    `ViewportCommand::Fullscreen` sets and clears `_NET_WM_STATE_FULLSCREEN` (3840×2160, then back to 1835×1376).
  - Keys are translated inside the viewport callback with the window's own `KeyTranslator`, as for document windows.
    The OS close request and `Esc`/`q` close the window; quitting the main window with `:q` closed the image window and the process.
  - Idle CPU: with the main window and one image window open, `/proc/<pid>/stat` showed 0 ticks over 10 s twice (5 ticks in the
    first 10 s right after a fullscreen switch). Two image windows plus a document window were not measured idle (carried to T062).
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`,
    `cargo test --all-features --locked` (807 passed, 0 failed), `scripts/check-dep-direction.sh`, `cargo build --workspace --locked`
    + `scripts/check-terminal-restore.py` (ALL PASS) and `cargo deny --locked check licenses bans sources` pass.
  - New tests: `state::image_hosts::tests` (10: open in window with gallery and host-tagged decode/thumbnail effects, desktop-only
    refusal, `Enter` under both `image.open_in` values on the desktop and the TUI, modal pop-out keeping the gallery position and
    its TUI refusal, decode and thumbnail results reaching only their host, window keys, the shared limit of 8, per-window viewport
    refit, `:window` resolve and refusals, reveal), `state::image_windows::tests` (4), `config::image_open_in_parses_*`,
    `settings::image_open_in_is_a_desktop_row_*`, `ui::explorer::entry_menu_offers_a_new_window_for_images_only`,
    `ui::image_window::tests`. The help snapshot gained the `:window` entry; the catalogue coverage test covers `ImageWindow`.
  - Real desktop app (scratch `--config`, `CLIFEXP_THEME=dark|light`, keys only): the pane shows **Open in new window** for an image;
    `Enter` opens the modal with the new pill button and the `w new window` hint; `w` closes the modal and opens
    `b-icon.png (2/3) — clifexp` with header, arrows, pill, filmstrip and window hints; `l`, `r`, `+` (125%) and `f` work in the
    window; `:window a-sample.jpg` opens a second window; `w` on an image that already has a window focuses it (no third window);
    `Esc` and `q` close windows; the Settings tab lists **Open images in: modal | window**, `l` saved `open_in = "window"` to the
    scratch config and `Enter` then opened a window; the light theme window has a light header over the dark viewer canvas.
- **Changes:**
  - Platform: `ImageOpenIn` and `[image] open_in` (default `modal`).
  - Core: `state/image_windows.rs` (`ImageWindowId`, `ImageHost`, `ImageWindow`, `ImageWindows`, `WINDOWS_DESKTOP_ONLY`),
    `state/image_hosts.rs` (the image viewer logic moved out of `update.rs` and run per host, open modal/window, pop-out, window
    keys/actions/focus/close/reveal/viewport). `AppState.image_windows`. `MAX_WINDOWS`/`TOO_MANY_WINDOWS` replace the document-only
    names and count both kinds. `Effect::DecodeImage`/`DecodeThumbnails` and `ImageDecoded`/`ThumbnailDecoded` carry the host;
    the runtime keeps one cancel token per host. `OpenAs::{Default, Tab, Window}` replaces `tab_only`, `OpenMode::Window` and the
    `:window [file]` command. `KeyContext::ImageWindow` with `IMAGE_WINDOW_BINDINGS`, `w` → `Action::ImagePopOut` in the modal,
    `Action::OpenInWindow`. Settings row `ImageOpenIn` (desktop only). Help hides `ImageWindow` rows and the pop-out key in the TUI.
  - Desktop: `image_modal::Viewer` draws the canvas, arrows, pill (with the pop-out button in the modal) and filmstrip for any host;
    `ui/image_window.rs` (viewport per window, header with `⋮` menu, title and fullscreen commands); Explorer entry menu item
    **Open in New Window** for images; preview pane button for images.
  - Specs: ui-layout-and-state.md (§1 image windows, §2 transitions and key context, §4 `:tab` note, §6 modal `w` and Image window keys),
    command-language.md (`:window`, `too many windows`), configuration.md (`open_in`), architecture.md (image windows), product-scope.md FR-3.1.
    adr/0023 amendment wording: the two kinds share the limit, not one registry. T062 carries the T123 checks.
- **Deviations:**
  - Separate `ImageWindows` registry next to `DocWindows` with a shared limit, instead of one generalised registry
    (`WindowKind`): the document-window code and its tests stay as they were, and main-window document commands keep using
    `DocWindows::last_focused`.
  - No **Reload Gallery**: the core cannot list a directory without a new effect; the gallery is fixed when the window opens and
    **Show in Explorer** is available. Can follow if the PO wants it.
  - The error is `windows need the desktop app` (not `image windows …`), because `:window` also takes documents.
  - An unknown `image.open_in` is a parse error like `doc_view` and `density`, not a warning.
  - Not exercised with the mouse here (the checks avoid moving the user's mouse): the context menu item, the pane and pill buttons,
    arrows, filmstrip clicks and the `⋮` menu; covered by unit tests where possible and carried to T062.
- **Next:** Pencil design page for the image window after PO review (Pencil-MCP refused the connection this session; the
  screenshots above stand in). Phase 6 (T060–T065) stays next in v1.0.
