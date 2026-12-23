# [T041] Tab completion (common prefix) for commands, flags, paths

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0005-in-process-command-engine.md, .project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** .project-info/ui-design/png/3_command_autocomplete.png, .project-info/ui-design/PencilDesign.epgz
- **Depends on:** T032, T014
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement `Tab` completion in the CLI: complete the command name at word 0, flags of the current builtin when the word starts with `-`, and otherwise paths
relative to the cwd (quoting spaces, adding a trailing separator for dirs). In the Desktop GUI (`.project-info/ui-design/png/3_command_autocomplete.png`), render inline ghost-text completion (weak text after the cursor, part of the command panel's wrapped monospace galley in `ui/cli.rs`) in the terminal-style command panel plus a floating Autocomplete Popup anchored to the panel's top edge, left-aligned with the prompt text and never covering the sidebar (ui-layout-and-state.md §1), with `DIRECTORIES` (item counts, bold match highlight) and `HISTORY` (relative timestamps) sections and footer hints (`Tab complete · ↑↓ select · Enter run · Ctrl+R search history`). In `clifexp-tui`, complete the common prefix and show up to 8 candidates in the status line.

## Acceptance Criteria
- [x] Tests: `c<Tab>` → candidates cd/cp; `cp -<Tab>` lists flags; a path with spaces is completed with quoting; hidden files only when the prefix starts with `.`
- [x] Completion is computed synchronously within 5 ms for a 10k dir (uses the cached listing when the path is the cwd)

## Implementation Steps
- [x] Implement the completion provider in the engine (pure function plus an fs listing provider)
- [x] Wire it to the CLI key handling
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` green (441 tests);
  `scripts/check-dep-direction.sh` ok.
  - Engine `complete` tests (8): `c` → cd/cp, `cp -` flags, `find -na` → `-name`, quoting of spaces and `'`, `~/pro`,
    hidden only with `.`, dir-only `cd`, cursor in mid-line, the 200 cap with total.
  - Core `state::completion` tests (16):
    - Live view, Tab accepting the highlight, list-first Tab, and common-prefix extension.
    - `'my file.txt'` quoting, hidden entries through an off-thread listing (including a stale answer and a pending
      Tab), other directories listed off-thread, home dirs with item counts, and the ghost text.
    - History matches with `2 h ago`, ↑/↓/Enter, two-step Esc, clicking a row, and `relative_age`.
    - 10k cwd entries completed synchronously: 0.8 ms in release (`cargo test --release`). The debug build gets a 10×
      allowance because unoptimized iterators take about 8 ms.
  - Desktop popup windowing, pluralisation and glyph tests. TUI status line with 8 candidates and `(+N more)`, plus
    the ghost-text render test.
  - I checked the Desktop popup by eye on a scratch folder: `cp notes.md pro` shows DIRECTORIES with counts and the ghost
    `jects/`, Down moves the highlight and the ghost, and Tab accepts.
- **KB Consulted:** EvolusKB none applicable; ui-design/png/3_command_autocomplete.png; ui-layout-and-state §1; command-language §1/§4.
- **Changes:**
  - `clifexp_engine::complete` (new), and `clifexp_core::state::completion` (new).
  - `CliState::{completion, push_history_at, history_time}`, with `CompletionView`/`CompletionItem`/`HistoryMatch`/
    `relative_age` and a re-exported `CandidateKind`.
  - `Effect::ListCompletions` / `AppEvent::{CompletionsListed, AcceptCompletion}` and `ListCompletionsHandler`
    (registered in `EffectRuntime` with its own cancel slot).
  - Desktop: `ui/completion.rs`, plus ghost text and hints in `ui/cli.rs` and `CliView::Active::ghost`.
  - TUI: candidates in `ui/status.rs` and ghost text in `ui/cli.rs`.
- **Deviations:**
  - Following the design, Tab accepts the highlighted row once the common prefix can't grow. The first Tab without a
    visible popup only lists, which is what v1.0 common-prefix completion does.
  - While the popup is open, ↑/↓ select in it, and Esc closes it before leaving the CLI. Two existing tests were updated
    to press Esc first.
  - `Ctrl+R search history` is left out of the footer because history search is not implemented.
  - Directory counts appear only for children of the cwd, which the Explorer already counted.
- **Decisions:** specs/command-language.md §5 "Completion (T041)".
- **Next:** Phase 4: T045 TUI graphics protocol detection.
