# [T123] Image windows (desktop): open an image in its own window, like a document window

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Context::show_viewport_immediate`, `ViewportBuilder`, `ViewportCommand::{Focus, Fullscreen, Title}`, `ViewportInfo::close_requested`, `TextureHandle` (textures are shared by every viewport of one `Context`)
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §2, §3, §4, §6 (Image modal keys); project-info/specs/command-language.md §5; project-info/specs/previews-and-renderers.md; project-info/specs/product-scope.md (FR rows for images); project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md (Decision 5: images go to the modal)
- **UI Design Reference:** project-info/ui-design/png/2_image_preview.png (image canvas, `<`/`>` arrows, zoom/fit/rotate/fullscreen pill, filmstrip), 6_document_window.png (window chrome and `⋮` menu)
- **Depends on:** T047, T048, T074
- **Status:** Backlog (user request 2026-12-25; PO decisions 2026-12-25)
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
- **Gallery:** a window browses the images of its directory with `n`/`p`, like the modal. The gallery is fixed when the window opens; **Reload Gallery** in the `⋮` menu reloads it (`r` stays rotate).
- **One window per image:** opening an image that a window already shows focuses that window. Image and document windows share the limit of 8 windows; the 9th reports `too many windows`.
- **Filmstrip:** shown by default (PO), as in the modal; OS fullscreen (`f`) hides it, as the modal's fullscreen does.
- **Title:** `<file> (<i>/<n>) — clifexp`, updated as the user moves through the gallery.
- **Keys** (key context `ImageWindow`): the image modal keys (`n`/`p`/`h`/`l`/arrows, `+`/`-`/`0`, `r` rotate); `f` toggles OS fullscreen; `Esc`, `q`, `Ctrl+W` and the OS close button close the window.
- **`⋮` menu:** Reload Gallery, Copy Path, Show in Explorer, Close.
- **Lifetime:** closing the main window closes every image window. Idle CPU stays at 0 with image windows open.

## Acceptance Criteria
- [x] PO decisions recorded: `image.open_in` setting (default `"modal"`), filmstrip shown by default (adr/0023 §Amendment 2026-12-25)
- [ ] Spike notes in this file: a GPU image texture drawn in a second immediate viewport (shared `TextureHandle`, no second upload), focus, close request, OS fullscreen and repaint on X11; idle CPU 0 with two image windows and one document window open
- [ ] An image window opens from right-click → Open in New Window, the modal's pop-out button, the pane button and `:window <image>`; `Enter`, a double-click and `:open <image>` open the modal with `image.open_in = "modal"` and a window with `"window"`, switched live from the Settings tab
- [ ] Gallery navigation, zoom, fit, rotate, OS fullscreen and the filmstrip (shown by default, hidden in fullscreen) work in the window, with the title tracking `<file> (<i>/<n>)`
- [ ] Dedup, the shared 8-window limit, last-focused tracking and close-all with the main window behave as for document windows
- [ ] The TUI is unchanged: `:window <image>` reports `image windows need the desktop app`
- [ ] Tests: `update()` tests for the window registry with image windows (open, dedup, shared limit, focus, close, close all), the modal-to-window hand-off (gallery position kept), `:window` with and without `windows_supported`, `Enter`/`:open <image>` under both `image.open_in` values, config parsing of `image.open_in` (unknown value → warning, `"modal"`), and the shortcut catalogue coverage test with the new key context
- [ ] Real-window screenshots of an image window beside the main window in dark and light themes; checks on Wayland, macOS and Windows are added to T062's carried list
- [ ] Pencil design: an image window page, exported to `ui-design/png/` after PO review

## Implementation Steps
- [x] PO decisions and adr/0023 amendment (2026-12-25)
- [ ] Spike and notes
- [ ] Core: generalise the T074 registry to hold document and image windows (`WindowKind::{Document, Image}`), image-window gallery state reusing `ImageModalState`, intents for open, focus, close and modal hand-off, the `ImageWindow` keymap
- [ ] Desktop: extract the modal's canvas, pill and filmstrip into a widget shared by the modal and `ui/image_window.rs`; viewport rendering, per-viewport key translation, `⋮` menu, entry context menu item, pane button
- [ ] Config: `image.open_in` in `clifexp-platform` config and the Settings tab
- [ ] Specs: configuration.md §1 (`image.open_in`), ui-layout-and-state.md (§2 surfaces, §3 transitions, §4 status, §6 keys), command-language.md §5 (`:window`), product-scope.md FR rows
- [ ] Tests, clippy, fmt, screenshots, the full gate

## Session Notes & Progress Ledger
_No sessions yet._
