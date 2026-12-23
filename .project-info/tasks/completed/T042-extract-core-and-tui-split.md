# [T042] Split TUI into `clifexp-tui` and extract shared `clifexp-core`

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2.5-desktop
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2.5: Desktop GUI Shell)
- **Canonical KB Docs:** EvolusKB: none applicable
- **Local Specs & ADRs:** .project-info/specs/architecture.md; .project-info/adr/0020-desktop-gui-egui-eframe.md, .project-info/adr/0002-cargo-workspace-crate-boundaries.md
- **Depends on:** T028, T029
- **Status:** Completed (approved 2026-12-23)

## Objective
Extract UI-agnostic state, pure `update()`, `WorkerPool`, `Effect` handlers, and preview loader from `crates/clifexp` into `crates/clifexp-core` (replacing `crossterm::event::KeyEvent` with a UI-agnostic `KeyInput` or abstract event type), and move the existing `ratatui`/`crossterm` terminal frontend into `crates/clifexp-tui` as a companion binary.

## Acceptance Criteria
- [x] `crates/clifexp-core` has zero dependency on `ratatui`, `crossterm`, `egui`, or `eframe`
- [x] `crates/clifexp-tui` builds the `clifexp-tui` binary and all existing TUI & snapshot tests pass
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

## Implementation Steps
- [x] Create `crates/clifexp-core` with UI-agnostic `KeyInput`, `AppState`, `update()`, `event`, and `preview`
- [x] Move `terminal.rs`, `ui/`, and TUI `main.rs` into `crates/clifexp-tui` with a thin `crossterm::event::KeyEvent -> KeyInput` adapter
- [x] Update workspace `Cargo.toml` and verify all existing tests pass

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:**
  - `cargo test --workspace`: 158 passed, 0 failed (baseline 154 + 4 new: 2 `clifexp_core::input`, 2 `clifexp_tui::input` adapter tests). Per crate: core 59, platform 42, render 5, tui lib 43, tui bin 6, tui `tests/cli.rs` 3.
  - All 25 TUI insta snapshots pass from `clifexp-tui`. They were renamed `clifexp__ui__tests__*` -> `clifexp_tui__ui__tests__*` (insta prefixes the crate name). Each matches its `HEAD` original byte for byte except the `source:` header line (checked with `diff` against `git show HEAD:...`).
  - `cargo clippy --workspace --all-targets -- -D warnings`: clean (bench included).
  - `scripts/check-dep-direction.sh`: ok. It now also checks `clifexp-core` and forbids `egui`/`eframe`/`epaint`/`winit`, not only `ratatui`/`crossterm`. Negative test: with `crossterm` temporarily added to `clifexp-core`, the script failed with exit 1, as intended; the change was then reverted.
  - `python3 -I scripts/check-terminal-restore.py target/debug/clifexp-tui`: ALL PASS, all 11 pty scenarios (q, panic, SIGTERM in kitty and no-kitty modes, SIGHUP, SIGINT, Ctrl+C key, resize, real hang-up). This exercises the crossterm -> `KeyInput` adapter end to end.
  - `cargo fmt --all -- --check`: `clifexp-core` and `clifexp-tui` are clean (all moved files were formatted). The 6 `clifexp-platform` files that already failed at baseline `a35d5e0` are unchanged; that crate is outside T042's scope.
- **KB Consulted:** none (EvolusKB: none applicable). Local: specs/architecture.md, adr/0020, adr/0002.
- **Changes:**
  - New `crates/clifexp-core` (lib `clifexp_core`): `event` (AppEvent, Effect, WorkerPool, EffectRegistry, handlers, TickThread, `run_event_loop`), `preview`, `state`, plus the new `input` module (`KeyInput`, `KeyCode`, `KeyModifiers`, `KeyKind`). Dependencies: platform, render, crossbeam-channel, nucleo-matcher, unicode-*. No UI crates.
  - The worker panic flag (`IN_WORKER_JOB`) moved from `terminal.rs` into `clifexp_core::event`, which exposes `in_worker_job()`. The TUI panic hook reads it, so `WorkerPool` no longer depends on `terminal`.
  - New `crates/clifexp-tui` (lib `clifexp_tui` + bin `clifexp-tui`): `terminal`, `ui`, `input` (`key_input()` adapter and the detached `spawn_input_thread`, moved out of core's `event.rs`), `main.rs`, `cli.rs`, `image.rs`, `benches/explorer.rs`, `tests/cli.rs`.
  - `crates/clifexp` removed entirely, which leaves it free for T043's eframe app. License symlinks were kept in both new crates.
  - Expected renames: the clap name/bin_name is now `clifexp-tui`, so `--version`, `--help` and the stderr prefix (from `CARGO_PKG_NAME`) say `clifexp-tui`. Updated `cli.rs` unit tests, `tests/cli.rs`, and the accepted `cli__help_output.snap`.
  - Docs: README build/run commands use `-p clifexp-tui`; usage line in `check-terminal-restore.py`; specs/architecture.md §2/§3/§4 (KeyInput contract, adapter rules, worker panic flag, moved `terminal.rs` path).
- **Decisions / edge cases:**
  - Native keys with no `KeyCode` equivalent (CapsLock, Media, ...) map to `KeyCode::Unidentified` rather than being dropped, so `update()` sees the same event stream as before (no behavior change for pending chords, etc.). Hyper/Meta modifiers are dropped.
  - `clifexp-engine` stays a dependency of `clifexp-tui` only, as in the old `clifexp` crate; core does not use it yet (T033 will add it).
- **Next:** User review of T042. After approval: tick T042 in plans/v1.0-mvp.md, move the task to `tasks/completed/`, then activate T043 (scaffold the `clifexp` eframe/egui desktop crate, whose T043 adapter is `egui::Event::Key -> KeyInput`).

