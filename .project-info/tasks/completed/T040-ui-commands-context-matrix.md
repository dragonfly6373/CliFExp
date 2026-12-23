# [T040] UI commands and context matrix

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T033, T028, T017
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement the UI command set and its context-dependent behavior from command-language.md §5: `:next :n :prev :p :open :close :q :quit :qa :tab <n|file> :tabnew <file>
:tabclose :sort :hidden :reload :help :messages :log`, plus `:vsplit`/`:diffimg` stubs returning the release message. UI commands execute in update() (no worker).

## Acceptance Criteria
- [x] One update() test per cell of the context matrix (Explorer × ImageModal × DocumentTab) as specified
- [x] Keymap ↔ command parity test (from T015) passes against the real registry
- [x] FR-1.2b: `:tabnew <file>` == `:tab <file>`. A bare `:tabnew` shows exactly `Usage: :tabnew <file> (multiple Explorer tabs are not supported)`. An image goes to the floating modal. Directories, archives and binaries give `cannot open <kind> in a tab: <file>`. A doc/data file opens a tab (tests for each case in all three contexts)
- [x] The Explorer tab can't be closed or duplicated (FR-1.2a)
- [x] `:tab 99` with 3 tabs gives the error `no tab 99`. `:tabclose` in the Explorer gives the error `cannot close Explorer`

## Implementation Steps
- [x] Route `:`-prefixed or UI-named commands to an in-process UI command table
- [x] Implement each command
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` green (412 tests);
  `scripts/check-dep-direction.sh` ok. New `state::ui_commands` tests (35):
  - One update() test per matrix cell (Explorer × ImageModal × DocumentTab) for `:next`, `:prev`, `:open`, `:close`/`:q`,
    `:quit`/`:qa`, `:tab <n>`, `:tab <file>`/`:tabnew <file>`, `:tabclose`, and FS builtins (cwd = Explorer cwd).
  - FR-1.2b table test for both verbs in all three contexts: doc, image, directory, archive, binary, and the bare
    usage line.
  - `no tab 99`, `cannot close Explorer`, the Explorer tab can't be closed or duplicated, and stale open answers are
    dropped.
  - `:sort`, `:hidden`, `:reload`, `:help`, `:messages`, `:log`, future-release stubs, and routing (`:cp` stays a
    builtin, quoting).
  - Keymap ↔ command parity against the real registry, plus a per-context behavioural comparison of every bound key
    with its command.
- **KB Consulted:** EvolusKB none applicable; specs command-language §1/§5, ui-layout-and-state §4, product-scope FR-1.2a/b and A1.
- **Changes:**
  - `state/ui_commands.rs` (new).
  - `Effect::ResolveOpen` / `AppEvent::OpenResolved` with `OpenMode` and `ResolvedOpen`, served by `ClassifyOpenHandler`
    (stat, then classify) and cancelled like ClassifyOpen.
  - `dispatch_cli_command` was replaced.
  - The gallery falls back to just the image when it is not listed in the cwd. Previously it opened the first cwd image
    instead.
  - The tab-only binary error now names the file.
  - The fake-registry test in update.rs was replaced by the real one.
- **Deviations:**
  - `:open` from a document tab treats the request as "in a tab", so directories are refused there instead of cd'ing.
  - `:tabclose` in the image modal does nothing (the matrix cell reads "—").
  - `:tab <n>` is strict, while `Alt+9` keeps its "last tab" meaning.
  - `:page <n>` other than ±1 is accepted but does nothing until the PDF viewer has pages.
  - `:export` is left to the text-export task.
  - The `/<query>` row belongs to the filter/search tasks.
- **Decisions:** specs/command-language.md §5 "UI command table (T040)".
- **Next:** T041 tab completion and the Desktop autocomplete popup.
