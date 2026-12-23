# [T041] Tab completion (common prefix) for commands, flags, paths

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T041-cli-tab-completion
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0005-in-process-command-engine.md, .project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** .project-info/ui-design/png/3_command_autocomplete.png, .project-info/ui-design/PencilDesign.epgz
- **Depends on:** T032, T014
- **Status:** Backlog

## Objective
Implement `Tab` completion in the CLI: complete the command name at word 0, flags of the current builtin when the word starts with `-`, and otherwise paths
relative to the cwd (quoting spaces, adding a trailing separator for dirs). In the Desktop GUI (`.project-info/ui-design/png/3_command_autocomplete.png`), render inline ghost-text completion (weak text after the cursor, part of the command panel's wrapped monospace galley in `ui/cli.rs`) in the terminal-style command panel plus a floating Autocomplete Popup anchored to the panel's top edge, left-aligned with the prompt text and never covering the sidebar (ui-layout-and-state.md §1), with `DIRECTORIES` (item counts, bold match highlight) and `HISTORY` (relative timestamps) sections and footer hints (`Tab complete · ↑↓ select · Enter run · Ctrl+R search history`). In `clifexp-tui`, complete the common prefix and show up to 8 candidates in the status line.

## Acceptance Criteria
- [ ] Tests: `c<Tab>` → candidates cd/cp; `cp -<Tab>` lists flags; a path with spaces is completed with quoting; hidden files only when the prefix starts with `.`
- [ ] Completion is computed synchronously within 5 ms for a 10k dir (uses the cached listing when the path is the cwd)

## Implementation Steps
- [ ] Implement the completion provider in the engine (pure function plus an fs listing provider)
- [ ] Wire it to the CLI key handling
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
