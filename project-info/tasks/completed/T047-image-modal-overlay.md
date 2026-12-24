# [T047] Desktop image modal overlay (`egui` GPU texture + thumbnail filmstrip)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** Upstream: docs.rs/egui (TextureHandle, Image)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** project-info/ui-design/png/2_image_preview.png, project-info/ui-design/PencilDesign.epgz
- **Depends on:** T046, T044, T028
- **Status:** Done
- **Touches:** `Cargo.lock`, `crates/clifexp-core/**`, `crates/clifexp/**`, `crates/clifexp-tui/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Render the floating Desktop image preview modal over a dimmed Explorer backdrop per `project-info/ui-design/png/2_image_preview.png`: centered GPU-textured image (`egui::TextureHandle`) with aspect-ratio fit, `<` and `>` side navigation arrows, floating bottom pill toolbar (zoom out, zoom %, zoom in, fit, rotate, fullscreen), bottom thumbnail filmstrip dock showing sibling images in the folder with key hints (`h / ← previous · l / → next · + zoom in · 0 fit · Esc close preview`) and `i of n` counter, plus loading/error states.

## Acceptance Criteria
- [x] Halfblocks snapshot of the modal frame (border, title, footer, spinner state, error state)
- [ ] Manual verification per protocol (Kitty, WezTerm/iTerm2, Windows Terminal sixel): open → close → no residue; open → resize → correct re-fit (recorded in notes with terminal versions). Not done: only GNOME Terminal is available here, carried to T062 (as for T045)
- [x] Opening an image from a doc tab switches to tab 1 first (update() test)

## Implementation Steps
- [x] Implement the modal widget
- [x] Investigate and implement the cleanup for each protocol (explicit Kitty delete; sixel area overwrite)
- [ ] Snapshots and manual checks (snapshots, a desktop screenshot check and a TUI pty run done; per-terminal checks carried to T062)

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`
    (core 177, TUI 70 unit tests, all binaries green), `scripts/check-dep-direction.sh` and `cargo deny --locked check licenses bans sources` pass.
  - Snapshots: `image_modal_loading_60x20`, `image_modal_error_60x20`, `image_modal_halfblocks_image_60x20`. Tests for protocol `none`, fullscreen,
    the graphics cleanup request and the pixel view box. `opening_an_image_from_a_doc_tab_switches_to_the_explorer_first` in update.rs.
  - Desktop (X11, debug build) with png/jpg/webp/bmp/gif and a corrupt png: backdrop, image fit, arrows, toolbar pill, filmstrip with the current
    thumbnail framed, hints and `i of n`; `r` rotates and re-fits (100 % → 71 %), `+` steps 71 % → 75 %; the corrupt file shows the error body without the toolbar.
  - TUI on a 120×30 pty with `CLIFEXP_IMAGE_PROTOCOL=halfblocks`: Enter → image in about 0.8 s (debug build); `l`, `r`, `+`, `f`, `h`, `Esc`, `q`
    redraw without a panic and exit 0; the corrupt png shows `unrecognized image format`.
- **Changes:**
  - Core: `ImageModalState` zoom/rotation/fullscreen/thumbnails, the zoom-aware decode target (capped at 8192 px), `Effect::DecodeThumbnails`
    and `AppEvent::ThumbnailDecoded`/`SelectImage`/`Redraw`, actions and keys `+ = - 0 r f`, commands `:zoom`, `:rotate`, `:fullscreen`.
  - Desktop: `crates/clifexp/src/ui/image_modal.rs` (Foreground `Area`, textures for the current image and the thumbnails, toolbar, arrows, dock).
  - TUI: `crates/clifexp-tui/src/ui/modal.rs` and `ImageView` in `image.rs` (encode thread for graphics protocols, rotate/crop before encoding,
    Kitty delete + clear on a stale graphic). The draw loop reports the pixel view box.
  - Specs: previews-and-renderers.md §2.1/§2.2, ui-layout-and-state.md (modal keys), command-language.md (`:zoom`, `:rotate`, `:fullscreen` move to v1.0).
- **Deviations / edge cases:**
  - Zoom, rotate and fullscreen were listed as v1.5 keys in the spec; the design's toolbar needs them, so they ship in v1.0. Panning stays v1.5 (zoom shows the center).
  - The `ascii` protocol shows a placeholder until T049.
  - A pty that doesn't answer crossterm's keyboard probe drops keys typed in the first ~2 s (harness artifact; real terminals answer).
- **Next:** T048 (gallery navigation, filter interplay, filmstrip sync).
