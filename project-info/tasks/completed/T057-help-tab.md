# [T057] Help tab generated from keymap and builtin registry

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md, project-info/specs/command-language.md; —
- **Depends on:** T051, T040, T015, T068 (shared shortcut catalogue)
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `?` and `:help [cmd]`: generate a StyledDoc help page from the keymap tables and the builtin/UI command registries (summary, flags from clap), so the help never drifts
from the code. `:help cp` jumps to that command's section.

## Acceptance Criteria
- [x] Golden snapshot of the help doc
- [x] A test asserts every registered command and keymap entry appears in the help
- [x] `:help unknown` gives an error message

## Implementation Steps
- [x] Implement the help generator. The keymap section renders `clifexp_core::state::shortcuts::shortcut_catalogue()` (T068), so the Help tab, the desktop Shortcuts dialog and the TUI list the same keys
- [x] Wire the commands and key
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-25 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate passed: fmt, clippy `-D warnings`, 736 tests, dep direction, terminal restore, cargo deny.
  - Golden snapshot of the TUI help Markdown (`state/snapshots/…help_terminal_markdown.snap`).
  - Tests: every listed key, action label and command of the catalogue, every UI command usage, summary and alias, and every builtin summary and flag (short, long, help) appear in the rendered page for both the TUI and desktop surfaces; every UI command and builtin has an outline heading; the TUI page has no desktop chords or window rows, the desktop page no tab rows, and every catalogue row is on at least one page; topic resolution; Markdown escaping.
  - `:help`, `:help cp`, `:help :n`, `:help tabnew` scroll the single Help tab to the heading; `:help nope` gives `no help for 'nope'`.
  - Real apps (Linux X11): TUI `?`, `:help cp`, `:help :page`, the TOC panel (the page re-wraps beside it), the `Help` status label and the error; desktop `?` and `:help grep` in the dark theme.
- **Changes:**
  - New `state/help.rs`: Markdown generator (keyboard shortcut tables per section, `:` command sections, shell command sections from `Builtin::{summary, usage, arg_spec}`), rendered with the Markdown renderer.
  - The Help tab starts empty and is rendered in core at the tab width; resizes and TOC toggles re-render it (`render_host` handles the Help tab without a worker); `HELP_PLACEHOLDER` replaced by `HELP_PATH` and `DocTabState::is_help`.
  - `:help <cmd>` opens the Help tab at the command's section instead of running `<cmd> --help` or showing a status line.
  - TUI status bar labels the tab `Help`. `:page` usage reads `<n|+k|-k>`; the `:export` summary mentions the Output tab.
  - `insta` added as a core dev-dependency.
  - The T056 PDF peek test was flaky under a parallel debug run (3 pages of `large.pdf` take about 1.4 s, the budget is 2 s); `peek_pdf` / `pdf_peek` now take the budget, and the test passes one minute.
  - Specs: command-language `:help`, ui-layout-and-state "Help as built (T057)".
- **Deviations:**
  - `:help <builtin>` no longer prints clap's full help; the section lists the usage and flags, and `<cmd> --help` still prints the full text in the Output tab.
  - The page is one long document with a TOC rather than separate pages per command.
- **Next:** T058.
