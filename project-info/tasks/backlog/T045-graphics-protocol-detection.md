# [T045] Graphics protocol detection and overrides

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T045-graphics-protocol-detection
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui-image (Picker)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/architecture.md; project-info/adr/0008-image-rendering-ratatui-image.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T010, T016
- **Status:** Backlog
- **Touches:** `crates/clifexp-tui/**`, `Cargo.toml`, `Cargo.lock`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Run `Picker::from_query_stdio()` once after entering the alt screen and before the input thread starts, with a 200 ms cap. Apply the overrides
(config `image.protocol`, env `CLIFEXP_IMAGE_PROTOCOL`, tmux → halfblocks), keep the picker and font size in state, and show the chosen protocol in the modal status segment and `:messages`.

## Acceptance Criteria
- [ ] Detection never delays startup by more than 200 ms (timed in a manual run under a terminal that doesn't answer the query)
- [ ] Override precedence test: env > config > tmux rule > ASCII auto rule (T049) > picker detection
- [ ] A manual check on Kitty, iTerm2, WezTerm, Windows Terminal and a plain xterm reports the expected protocol (recorded in notes; full matrix in T062)
- [ ] `ratatui-image = 12` with `default-features = false, features = ["crossterm"]` (no `chafa-dyn`, no `image/default`) per adr/0019 §1

## Implementation Steps
- [ ] Integrate the picker in startup, ordered relative to T011's input thread
- [ ] Implement the override resolution as a pure function with tests
- [ ] Manual verification

## Choices

- 2026-12-23 23:29 · Touches set by the orchestrator from the code: crates/clifexp-tui/** (startup in main.rs/terminal.rs, image.rs, ui status), Cargo.toml and Cargo.lock (ratatui-image 12 per adr/0019); config image.protocol is already parsed in clifexp-platform
- 2026-12-23 23:42 · auto-accept: prepare

## ## Design approved (2026-12-23)

## Session Notes & Progress Ledger
_No sessions yet._
