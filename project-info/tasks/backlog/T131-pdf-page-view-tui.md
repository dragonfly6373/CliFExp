# [T131] PDF page view in TUI document tabs

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/ratatui-image, docs.rs/hayro
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md §2.2 and §3, project-info/specs/ui-layout-and-state.md
  (TUI document tab); project-info/adr/0027 §3, project-info/adr/0008, project-info/adr/0011
- **Depends on:** T128, T129 (shared core page state and render worker)
- **Status:** Backlog (adr/0027 accepted 2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Let the TUI show PDF pages as images (adr/0027 §3), through the same protocol choice as the image modal, with Text
staying the TUI default.

## Acceptance Criteria
- [ ] `v` / `:view page|text` in a TUI PDF tab; Text is the default
- [ ] One page fitted to the tab through kitty, iTerm2, sixel, half blocks or ASCII per the existing detection; tmux uses half blocks
- [ ] `]`/`[`, `:page N`; `+`/`-`/`0` zoom; `j`/`k` scroll a zoomed page; `R` rotates; resize re-fits without residue
- [ ] Status line shows `Page n/N` and the zoom
- [ ] Rendering on the worker with the 64 MB cache; the UI stays responsive (T061 replay over a PDF tab, p99 < 16 ms)
- [ ] Tests: insta snapshots of a page in half blocks and ASCII at 100x30; update() tests shared with T129;
      `smoke-tui.py` gains a PDF Page-view step
- [ ] Static musl build still passes `check-static.sh` under 15 MiB
- [ ] Specs and generated docs updated

## Implementation Steps
- [ ] Core: TUI host for page requests
- [ ] TUI drawing through the image protocol path
- [ ] Tests, smoke step, specs, gate

## Session Notes & Progress Ledger
_No sessions yet._
