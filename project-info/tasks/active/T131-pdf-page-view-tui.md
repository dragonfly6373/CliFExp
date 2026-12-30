# [T131] PDF page view in TUI document tabs

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/ratatui-image, docs.rs/hayro
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md §2.2 and §3, project-info/specs/ui-layout-and-state.md
  (TUI document tab); project-info/adr/0027 §3, project-info/adr/0008, project-info/adr/0011
- **Depends on:** T128, T129 (shared core page state and render worker)
- **Status:** Active — awaiting user test execution & review (adr/0027 accepted 2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Let the TUI show PDF pages as images (adr/0027 §3), through the same protocol choice as the image modal, with Text
staying the TUI default.

## Acceptance Criteria
- [x] `v` / `:view page|text` in a TUI PDF tab; Text is the default
- [x] One page fitted to the tab through kitty, iTerm2, sixel, half blocks or ASCII per the existing detection; tmux uses half blocks
- [x] `]`/`[`, `:page N`; `+`/`-`/`0` zoom; `j`/`k` scroll a zoomed page; `R` rotates; resize re-fits without residue
- [x] Status line shows `Page n/N` and the zoom
- [x] Rendering on the worker with the 64 MB cache; the UI stays responsive (T061 replay over a PDF tab, p99 < 16 ms: measured p50 1.4–1.5 ms, p99 1.7–2.8 ms across 3 runs)
- [x] Tests: insta snapshots of a page in half blocks and ASCII at 100x30; update() tests shared with T129;
      `smoke-tui.py` gains a PDF Page-view step (all workspace tests pass; 32/32 smoke steps pass)
- [ ] Static musl build still passes `check-static.sh` under 15 MiB (zero new deps; native release `clifexp-tui` 14.95 MiB including 1.35 MiB PIE `.rela.dyn`, ~13.6 MiB without PIE relocations; awaiting musl `zigbuild` + `check-static.sh` on a machine with `zig` on `PATH`)
- [x] Specs and generated docs updated

## Implementation Steps
- [x] Core: TUI host for page requests
- [x] TUI drawing through the image protocol path
- [x] Tests, smoke step, specs, gate

## Session Notes & Progress Ledger
### 2026-12-30 (Session 1)
- **Verified (user authorized `./run.sh test`):**
  - `./run.sh lint`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `scripts/check-dep-direction.sh`, and `scripts/check-links.py` all passed (0 warnings).
  - `./run.sh test`: full workspace test suite passed (0 failed across all 6 crates), including `pdf_page_view_halfblocks_100x30`, `pdf_page_view_ascii_100x30`, `pdf_page_view_handles_placeholder_none_protocol_and_graphics_cleanup_on_resize`, `tui_pdf_tab_defaults_to_text_and_supports_page_view_navigation_zoom_scroll_rotate_and_search`, `single_page_mode_fits_zooms_scrolls_and_prefetches_neighbors`, and updated `encrypted_and_broken_files_are_errors` (reflecting T130 `hayro_syntax` fallback xref recovery for `broken-xref.pdf` while verifying `encrypted.pdf` and invalid bytes still error).
  - `python3 -I scripts/smoke-tui.py target/release/clifexp-tui`: `32/32 passed (TERM=xterm-256color )`, including `sample.pdf page view`, `sample.pdf page next`, `sample.pdf page zoom in`, `sample.pdf page rotate`, `sample.pdf page fit`, and `sample.pdf back to text`.
  - `cargo build --release --locked -p clifexp-tui --features perf-hud && python3 -I scripts/perf-replay.py target/release/clifexp-tui --keys tests/fixtures/perf/replay-pdf.keys`: passed (`p50 1.4–1.5 ms`, `p99 1.7–2.8 ms`, `max 2.8 ms`; budget `< 16 ms`).
  - `cargo deny check bans licenses sources`: `bans ok, licenses ok, sources ok` (zero new dependencies).
  - `cargo build --release --locked -p clifexp-tui`: `15,675,272` B glibc PIE including `1,420,224` B `.rela.dyn` (~`13.6 MiB` without PIE relocations); `zig`/`musl-gcc` not on `PATH` here for `check-static.sh`.
- **KB Consulted:** `project-info/adr/0027-pdf-page-view-and-printing.md`, `project-info/adr/0008-image-rendering-ratatui-image.md`, `project-info/adr/0011-static-binary-dependency-policy.md`, `project-info/specs/previews-and-renderers.md`, `project-info/specs/ui-layout-and-state.md`, `project-info/specs/command-language.md`.
- **Changes:**
  - `crates/clifexp-core/src/{event.rs, state/{pdf_view.rs, doc_view.rs, doc_hosts.rs, keymap.rs, ui_commands.rs, update.rs}}`: added `AppEvent::DocTabPdfViewport`, single-page `PdfViewState::new_single_page()` (`FitPage` default, zero desktop canvas padding, single-page vertical scroll/zoom/rotate/resize anchor, `current_page ± 1` prefetch), TUI `DocumentTab` `+`/`=`/`-`/`0`/`R` bindings, `:zoom`/`:rotate`/`:view`/`:page` and `/` search-to-page + TOC `/Outlines` routing for TUI PDF tabs, plus unit and `update()` tests.
  - `crates/clifexp-tui/src/{main.rs, image.rs, ui/{mod.rs, doc.rs, status.rs, cli.rs, tabbar.rs, tests.rs}}`: wired `EffectRuntime::with_handlers(..., TUI_PDF_CACHE_BYTES)` (64 MB cache), reported `DocTabPdfViewport` from the draw loop, added `ImageView::render_pdf_page` reusing the Kitty/iTerm2/Sixel/halfblocks/ASCII pipeline and graphics overlay cleanup (`KITTY_DELETE_ALL` + `term.clear()`), rendered loading/error/placeholder/`protocol = none` states and PDF `/Outlines` TOC in `ui/doc.rs`, updated status bar (`Page n/N`, zoom label, rotation, protocol), CLI hint, and tabbar loading indicator, and added `pdf_page_view_halfblocks_100x30`, `pdf_page_view_ascii_100x30` `insta` snapshot tests plus graphics cleanup/placeholder/none tests.
  - `scripts/smoke-tui.py`, `scripts/perf-replay.py`, `tests/fixtures/perf/replay-pdf.keys`: added PDF Page-view smoke step (`v`, `]`, `+`, `j`, `R`, `0`, `v`) and T061 PDF tab latency replay fixture.
  - `docs/reference-terminal.md`, `crates/clifexp-core/src/state/snapshots/clifexp_core__state__help__tests__help_terminal_markdown.snap`, `project-info/specs/{previews-and-renderers.md, ui-layout-and-state.md, command-language.md}`: updated specs, generated terminal reference, and help snapshot.
- **Next:** Await user approval (and optional static musl `check-static.sh --max-mb 15` verification with `zig` on `PATH`) to retire T131 to `project-info/tasks/completed/` and close Phase 6.6 in `project-info/plans/v1.1-desktop-shell.md`.
