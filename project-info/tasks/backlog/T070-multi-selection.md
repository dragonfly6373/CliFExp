# [T070] Multi-selection model: Space, `:mark`/`:unmark`, visual markers

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T070-multi-selection
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 7: Selection, Variables & Chaining)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/globset
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md, project-info/specs/configuration.md; project-info/adr/0004-state-machine-update-effects.md, project-info/adr/0022-desktop-headerbar-visual-refresh.md
- **Depends on:** T065
- **Status:** Backlog
- **Touches:** `crates/clifexp-core/**`, `crates/clifexp-tui/**`, `crates/clifexp/**`, `docs/configuration.md`, `project-info/specs/command-language.md`, `project-info/specs/ui-layout-and-state.md`, `project-info/specs/configuration.md`, `Cargo.lock`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add a selection set of absolute paths to ExplorerState: `Space` toggles and moves down, `:mark <glob>`/`:unmark [glob]` act on the cwd, selected rows get a marker
and style, the status segment shows `sel n`, and the selection clears on `cd` unless `keep_selection_on_cd` is set (FR-2.3).

## Acceptance Criteria
- [ ] update() tests for toggle, mark/unmark globs, clear on cd, persistence across filter changes (selected-but-filtered items stay selected)
- [ ] Snapshot with selected rows
- [ ] Selection survives a reload, and entries deleted externally drop out of it
- [ ] The TUI and the desktop (list and grid) both draw the marker and show `sel n`; the marker is readable without color
- [ ] `Space` still pages in documents and the output panel, and `:mark`/`:unmark` no longer answer "available in v1.5"
- [ ] Desktop folder menu "Select All" is enabled and marks every visible entry

## Scope (re-assessed 2026-12-26 against the v1.0 code)
- The set lives in `ExplorerState` (clifexp-core), so both frontends share it. The cursor stays separate from the set.
- `Space` is free in the Explorer keymap; it is a new Explorer-only binding, listed in help and shortcuts.
- `:mark` needs a glob and adds matches among the entries listed in the cwd; hidden entries match only while shown. A live filter does not limit it.
- `:unmark` clears everything; `:unmark <glob>` removes matches in the cwd.
- "Clear on cd" means a successful load of a different directory (also back/forward and parent). A failed load or a reload of the same directory keeps the set.
- `selection.keep_selection_on_cd` is already parsed in clifexp-platform; this task only wires it. On reload only paths directly in the reloaded directory can drop out.
- Desktop "Select All" (disabled for T070 by adr/0022) marks the visible entries, so an active filter limits it.
- Out of scope: `$SEL` and `sel_fallback_to_cursor` (T071), file actions on the set and the clipboard (T093, T125), `Ctrl`/`Shift`+click selection.

## Implementation Steps
- [ ] Extend the state and widget
- [ ] Implement the commands
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
