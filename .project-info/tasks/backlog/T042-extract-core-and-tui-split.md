# [T042] Split TUI into `clifexp-tui` and extract shared `clifexp-core`

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Antigravity Agent
- **Branch:** dev/phase2.5-desktop
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2.5: Desktop GUI Shell)
- **Canonical KB Docs:** EvolusKB: none applicable
- **Local Specs & ADRs:** .project-info/specs/architecture.md; .project-info/adr/0020-desktop-gui-egui-eframe.md, .project-info/adr/0002-cargo-workspace-crate-boundaries.md
- **Depends on:** T028, T029
- **Status:** Backlog

## Objective
Extract UI-agnostic state, pure `update()`, `WorkerPool`, `Effect` handlers, and preview loader from `crates/clifexp` into `crates/clifexp-core` (replacing `crossterm::event::KeyEvent` with a UI-agnostic `KeyInput` or abstract event type), and move the existing `ratatui`/`crossterm` terminal frontend into `crates/clifexp-tui` as a companion binary.

## Acceptance Criteria
- [ ] `crates/clifexp-core` has zero dependency on `ratatui`, `crossterm`, `egui`, or `eframe`
- [ ] `crates/clifexp-tui` builds the `clifexp-tui` binary and all existing TUI & snapshot tests pass
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes cleanly

## Implementation Steps
- [ ] Create `crates/clifexp-core` with UI-agnostic `KeyInput`, `AppState`, `update()`, `event`, and `preview`
- [ ] Move `terminal.rs`, `ui/`, and TUI `main.rs` into `crates/clifexp-tui` with a thin `crossterm::event::KeyEvent -> KeyInput` adapter
- [ ] Update workspace `Cargo.toml` and verify all existing tests pass

## Session Notes & Progress Ledger
_No sessions yet._

