# [T049] ASCII image renderer for legacy consoles

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T049-ascii-image-fallback
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/windows-sys (GetConsoleOutputCP)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md, project-info/specs/quality-and-nfr.md; project-info/adr/0014-ascii-image-fallback.md, project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T046, T047
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the `ascii` protocol from adr/0014: a luminance-ramp `StatefulWidget` fed by the T046 resized image, with color quantized to truecolor/256/16/mono. Implement the
auto-selection rule (Windows non-UTF-8 output code page or legacy conhost; Unix `TERM=dumb` or a non-UTF-8 locale) and the matching ASCII UI glyph set (borders, list and wrap markers) for the whole app.

## Acceptance Criteria
- [ ] Snapshot of the modal in ascii mode (16-color and mono) and of the explorer and doc views with the ASCII glyph set
- [ ] Pure-function tests for the selection rule across env/code-page combinations, including the precedence order from adr/0014
- [ ] Manual check in Windows Command Prompt with code page 437/1252 (ascii) and with `chcp 65001` (halfblocks), recorded in notes
- [ ] Rendering a 200×60 ASCII frame takes < 4 ms (bench)

## Implementation Steps
- [ ] Implement the ascii widget and palette quantization
- [ ] Implement the charset detection (Windows code page via windows-sys; Unix locale env)
- [ ] Add the glyph-set abstraction to the UI symbols
- [ ] Tests and manual check

## Session Notes & Progress Ledger
_No sessions yet._
