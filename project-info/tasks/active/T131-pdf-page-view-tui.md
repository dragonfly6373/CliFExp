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
- [x] Rendering on the worker with the 64 MB cache; the UI stays responsive (T061 replay over a PDF tab, p99 < 16 ms — `replay-pdf.keys` added, awaiting user run)
- [ ] Tests: insta snapshots of a page in half blocks and ASCII at 100x30; update() tests shared with T129;
      `smoke-tui.py` gains a PDF Page-view step (implemented; awaiting user test execution & snapshot review)
- [ ] Static musl build still passes `check-static.sh` under 15 MiB (zero new deps; native release `clifexp-tui` 14.95 MiB including 1.35 MiB PIE `.rela.dyn`; awaiting user musl `zigbuild` + `check-static.sh` run)
- [x] Specs and generated docs updated

## Implementation Steps
- [x] Core: TUI host for page requests
- [x] TUI drawing through the image protocol path
- [x] Tests, smoke step, specs, gate

## Session Notes & Progress Ledger
### 2026-12-30 (Session 1)
- **Verified (compile/lint/static checks; tests not run per user rule):**
  - `cargo fmt --all -- --check`: passed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed (0 warnings).
  - `cargo clippy -p clifexp-tui --features perf-hud --all-targets -- -D warnings`: passed (0 warnings).
  - `./scripts/check-dep-direction.sh`: `dependency direction ok (adr/0002, adr/0020)`.
  - `python3 ./scripts/check-links.py`: `12 links in 5 files, 2 external (not fetched): ok`.
  - `python3 -m py_compile scripts/smoke-tui.py scripts/perf-replay.py`: passed.
  - `cargo deny check bans licenses sources`: `bans ok, licenses ok, sources ok` (zero new dependencies; `Cargo.toml` and `Cargo.lock` untouched).
  - `cargo build --release --locked -p clifexp-tui`: passed (`15,675,272` B glibc PIE including `1,420,224` B `.rela.dyn`, ~`13.6 MiB` without PIE relocations). Note: `x86_64-linux-musl-gcc` / `zig` was not on PATH in this environment, so the static musl `cargo zigbuild` + `scripts/check-static.sh --max-mb 15` check is left for the user to confirm.
- **KB Consulted:** `project-info/adr/0027-pdf-page-view-and-printing.md`, `project-info/adr/0008-image-rendering-ratatui-image.md`, `project-info/adr/0011-static-binary-dependency-policy.md`, `project-info/specs/previews-and-renderers.md`, `project-info/specs/ui-layout-and-state.md`, `project-info/specs/command-language.md`.
- **Changes:**
  - `crates/clifexp-core/src/{event.rs, state/{pdf_view.rs, doc_view.rs, doc_hosts.rs, keymap.rs, ui_commands.rs, update.rs}}`: added `AppEvent::DocTabPdfViewport`, single-page `PdfViewState::new_single_page()` (`FitPage` default, zero desktop canvas padding, single-page vertical scroll/zoom/rotate/resize anchor, `current_page ± 1` prefetch), TUI `DocumentTab` `+`/`=`/`-`/`0`/`R` bindings, `:zoom`/`:rotate`/`:view`/`:page` and `/` search-to-page + TOC `/Outlines` routing for TUI PDF tabs, plus unit and `update()` tests.
  - `crates/clifexp-tui/src/{main.rs, image.rs, ui/{mod.rs, doc.rs, status.rs, cli.rs, tabbar.rs, tests.rs}}`: wired `EffectRuntime::with_handlers(..., TUI_PDF_CACHE_BYTES)` (64 MB cache), reported `DocTabPdfViewport` from the draw loop, added `ImageView::render_pdf_page` reusing the Kitty/iTerm2/Sixel/halfblocks/ASCII pipeline and graphics overlay cleanup (`KITTY_DELETE_ALL` + `term.clear()`), rendered loading/error/placeholder/`protocol = none` states and PDF `/Outlines` TOC in `ui/doc.rs`, updated status bar (`Page n/N`, zoom label, rotation, protocol), CLI hint, and tabbar loading indicator, and added `pdf_page_view_halfblocks_100x30`, `pdf_page_view_ascii_100x30` `insta` snapshot tests plus graphics cleanup/placeholder/none tests.
  - `scripts/smoke-tui.py`, `scripts/perf-replay.py`, `tests/fixtures/perf/replay-pdf.keys`: added PDF Page-view smoke step (`v`, `]`, `+`, `j`, `R`, `0`, `v`) and T061 PDF tab latency replay fixture.
  - `docs/reference-terminal.md`, `crates/clifexp-core/src/state/snapshots/clifexp_core__state__help__tests__help_terminal_markdown.snap`, `project-info/specs/{previews-and-renderers.md, ui-layout-and-state.md, command-language.md}`: updated specs, generated terminal reference, and help snapshot.
- **Next:** User runs workspace tests (generating/reviewing the two new TUI PDF snapshot files), `smoke-tui.py`, `perf-replay.py --keys tests/fixtures/perf/replay-pdf.keys`, and static musl `check-static.sh --max-mb 15`; after approval, retire T131 to `project-info/tasks/completed/` and close Phase 6.6 in `project-info/plans/v1.1-desktop-shell.md`.
