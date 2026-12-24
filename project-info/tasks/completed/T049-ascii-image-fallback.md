# [T049] ASCII image renderer for legacy consoles

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/windows-sys (GetConsoleOutputCP)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md, project-info/specs/quality-and-nfr.md; project-info/adr/0014-ascii-image-fallback.md, project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T046, T047
- **Status:** Done
- **Touches:** `crates/clifexp-platform/**`, `crates/clifexp-tui/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the `ascii` protocol from adr/0014: a luminance-ramp `StatefulWidget` fed by the T046 resized image, with color quantized to truecolor/256/16/mono. Implement the
auto-selection rule (Windows non-UTF-8 output code page or legacy conhost; Unix `TERM=dumb` or a non-UTF-8 locale) and the matching ASCII UI glyph set (borders, list and wrap markers) for the whole app.

## Acceptance Criteria
- [x] Snapshot of the modal in ascii mode (16-color and mono) and of the explorer and doc views with the ASCII glyph set
- [x] Pure-function tests for the selection rule across env/code-page combinations, including the precedence order from adr/0014
- [ ] Manual check in Windows Command Prompt with code page 437/1252 (ascii) and with `chcp 65001` (halfblocks), recorded in notes. Not done: no Windows machine here, carried to T062
- [x] Rendering a 200×60 ASCII frame takes < 4 ms (bench)

## Implementation Steps
- [x] Implement the ascii widget and palette quantization
- [x] Implement the charset detection (Windows code page and console font through the platform Win32 shim instead of windows-sys; Unix locale env)
- [x] Add the glyph-set abstraction to the UI symbols
- [ ] Tests and manual check (tests and a Linux pty run done; the Windows check is carried to T062)

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`
    (TUI 89 unit tests), `scripts/check-dep-direction.sh`, the `startCheck` restore script (ALL PASS) and `cargo deny check licenses bans sources` pass.
  - The Win32 shim (`clifexp-platform/src/windows.rs` + `console.rs`) type-checks for `x86_64-pc-windows-msvc` with `rustc --emit=metadata -D warnings`
    (a full Windows build isn't possible here: the vendored C libraries need MSVC).
  - Tests: `term_caps` (locale parsing, Unix and Windows rules, color depth, precedence with `resolve`), `ascii` (ramp, 1×2 cells, alpha,
    quantization per depth, clipping), `ui::tests` snapshots `image_modal_ascii_16_colors_60x20`, `image_modal_ascii_mono_60x20`,
    `explorer_ascii_glyphs_80x12`, `doc_tab_ascii_glyphs_80x12`, plus `ascii_loading_and_error_bodies_use_ascii_glyphs`,
    `shortened_paths_use_ascii_in_ascii_mode` and `ascii_modal_view_box_uses_one_by_two_pixel_cells`.
  - Bench `cargo bench -p clifexp-tui --bench ascii`: 200×60 frame from a 200×120 image 0.23 ms (truecolor), 0.40 ms (256), 0.63 ms (16);
    full 200×60 frame with the fullscreen modal 1.0 ms (budget 4 ms).
  - Linux pty, `TERM=xterm LANG=C`, 100×30: `:messages` shows `image protocol: ascii (ascii auto rule)` and `terminal: ascii glyphs, 16 colors`;
    the modal shows the ramp image with `+-|` borders and no non-ASCII character; exit 0.
- **Changes:**
  - `clifexp_platform::console` (`ConsoleInfo`, `console_info()`), Win32 calls in the existing `windows` shim (no new dependency).
  - `clifexp_tui::term_caps` (`TermEnv`, `ascii_rule`, `color_depth`, `is_utf8_locale`); `main.rs` sets `Config.ascii`, passes the rule to
    `Overrides::from_env` and the color depth to `ImageView`.
  - `clifexp_tui::ascii::AsciiArt` and `Proto::Ascii` in `ImageView` (cached per image/zoom/rotation/area); the modal placeholder is gone.
  - `ui::ASCII_BORDER`, `ui::ascii_text` (status messages, status segments, tab labels); `Loading` uses the theme ellipsis.
  - Specs: previews-and-renderers.md §2.1/§2.2, ui-layout-and-state.md (ASCII mode).
- **Deviations / edge cases:**
  - windows-sys is not added: adr/0002 keeps all `unsafe` in the platform shim, which declares the three kernel32 functions like the existing ones.
  - An unset Unix locale counts as non-UTF-8 (C locale), so a bare SSH session without `LANG` gets ASCII; `CLIFEXP_IMAGE_PROTOCOL` overrides the images
    but the glyph set follows the rule only.
  - The TUI has no document body yet (T051), so the doc-view snapshot covers the tab bar and status line.
- **Next:** Phase 4 is complete; the Windows Command Prompt check joins the T062 matrix.
