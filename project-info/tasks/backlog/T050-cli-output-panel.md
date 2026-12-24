# [T050] Expandable CLI output panel with smart result actions

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui `Resize`/`TopBottomPanel::resizable`, `egui::Context::copy_text`, `open::that` (URLs)
- **Local Specs & ADRs:** project-info/specs/command-language.md §10, project-info/specs/ui-layout-and-state.md §1; project-info/adr/0006-command-output-routing.md, project-info/adr/0021-expandable-cli-output-panel.md
- **Depends on:** T033, T037 (`OutputLink`), T041 (CLI bar layout and popup)
- **Status:** Backlog (added at the user's request, 2026-12-23)
- **Builder:** auto
- **Reviewer:** auto

## Objective
The command input stays a single line by default. A command with ≥ 2 lines of output opens a resizable multi-line output panel
above the input line, instead of switching to the Output tab. Result lines are interactive: copy, open link or path (file:line opens
a tab at the line, a directory is revealed in the Explorer, a URL opens in the browser), and stop or re-run the command.

## Acceptance Criteria
- [ ] Default CLI bar height is one line. Multi-line results open the panel; `Esc` or collapse returns to one line, and the Explorer stays visible
- [ ] Panel height is resizable (drag on desktop, keys in both frontends) and remembered for the session
- [ ] update() tests: routing of 0/1/≥ 2 lines and `--help` to status line or panel; "open in tab" moves the result to the Output tab
- [ ] Line actions: copy line or selection, open `OutputLink` (file:line → tab at the line, directory → Explorer), open URLs
- [ ] A running command shows stop (Ctrl+C semantics), and a finished one shows re-run
- [ ] Confirm with the product owner whether "start/stop service" includes OS services. If yes, write a new ADR and a follow-up task (no shell spawning)
- [ ] Desktop + TUI snapshots of the collapsed and expanded states

## Implementation Steps
- [ ] Accept adr/0021 and update command-language.md §10 and ui-layout-and-state.md
- [ ] Core: `CliState.output` (last result, scroll, height, expanded) and routing changes in `command_flow`
- [ ] Typed result items (path, file:line, URL) next to `CommandOutcome.links`
- [ ] Desktop panel (resizable, hover actions) and TUI panel (fixed rows, key-driven actions)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
