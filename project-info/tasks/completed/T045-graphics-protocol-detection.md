# [T045] Graphics protocol detection and overrides

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui-image (Picker)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/architecture.md; project-info/adr/0008-image-rendering-ratatui-image.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T010, T016
- **Status:** Done
- **Touches:** `crates/clifexp-tui/**`, `Cargo.toml`, `Cargo.lock`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Run `Picker::from_query_stdio()` once after entering the alt screen and before the input thread starts, with a 200 ms cap. Apply the overrides
(config `image.protocol`, env `CLIFEXP_IMAGE_PROTOCOL`, tmux → halfblocks), keep the picker and font size in state, and show the chosen protocol in the modal status segment and `:messages`.

## Acceptance Criteria
- [x] Detection never delays startup by more than 200 ms (timed in a manual run under a terminal that doesn't answer the query)
- [x] Override precedence test: env > config > tmux rule > ASCII auto rule (T049) > picker detection
- [ ] A manual check on Kitty, iTerm2, WezTerm, Windows Terminal and a plain xterm reports the expected protocol (recorded in notes; full matrix in T062). Not recorded: carried to T062 at sign-off
- [x] `ratatui-image = 12` with `default-features = false, features = ["crossterm"]` (no `chafa-dyn`, no `image/default`) per adr/0019 §1

## Implementation Steps
- [x] Integrate the picker in startup, ordered relative to T011's input thread
- [x] Implement the override resolution as a pure function with tests
- [ ] Manual verification (pty harness done. The five-terminal check is left to the user, see notes)

## Choices

- 2026-12-23 23:29 · Touches set by the orchestrator from the code: crates/clifexp-tui/** (startup in main.rs/terminal.rs, image.rs, ui status), Cargo.toml and Cargo.lock (ratatui-image 12 per adr/0019); config image.protocol is already parsed in clifexp-platform
- 2026-12-23 23:42 · auto-accept: prepare

## Design approved (2026-12-23)

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked -p clifexp-tui`
    (63 unit + 9 integration tests, including 17 new `image::tests` and `ui::tests::image_modal_status_shows_the_chosen_protocol`) and
    `scripts/check-dep-direction.sh` all pass. The `startCheck` pty restore script reports ALL PASS. `cargo deny check licenses bans sources` passes.
  - Timing on a scripted 120×30 pty (`TERM=xterm-256color`, no tmux). The harness answers crossterm's keyboard probe, opens `:messages` and reads the line:
    - silent terminal → `image protocol: halfblocks (detected, cell 10x20 px, query 199 ms, no capabilities reported)`
    - Kitty-style answer → `image protocol: kitty (detected, cell 10x20 px, query 0 ms)`
    - `CLIFEXP_IMAGE_PROTOCOL=sixel` → `sixel (env CLIFEXP_IMAGE_PROTOCOL, …, query 0 ms)`; `=ascii` and `=halfblocks` skip the query; `=bogus` warns and falls back to detection.
  - Not done: the manual check on Kitty, iTerm2, WezTerm, Windows Terminal and a plain xterm. This machine has only GNOME Terminal, so it needs the user (full matrix in T062).
- **KB Consulted:** none applicable (EvolusKB has no Rust/TUI coverage). Upstream: ratatui-image 12.0.0 source (`picker.rs`, `cap_parser.rs`).
- **Changes:**
  - Workspace `ratatui-image = { version = "12", default-features = false, features = ["crossterm"] }` (adr/0019 §1). It adds 25 lock entries, and `image` is pulled with `png` only.
  - `crates/clifexp-tui/src/image.rs`: `Protocol`, `Source`, `Overrides` (env/config/tmux/ascii_auto), the pure `resolve`, `detect`/`detect_with` and `ImageSupport` (picker, font size, `:messages` lines). The module moved from the binary to the lib.
  - `main.rs`: detection runs after the first frame and before the input thread. Its messages go to `AppState.messages`, and the protocol name is passed to `ui::draw`.
  - `ui::draw`/`status::render` take `image_protocol`. The image-modal status line shows it after `W×H`.
  - Specs: previews-and-renderers.md §2.2 (verified behavior) and architecture.md §4 step 5.
- **Deviations / edge cases:**
  - The picker lives as a local `ImageSupport` in `run_ui`, because `AppState` is in the UI-agnostic `clifexp-core`. T046/T047 take it from there.
  - The ASCII auto rule input is wired but passed as `false` until T049.
  - Under tmux, `Picker::halfblocks()` runs `tmux set -p allow-passthrough on` (ratatui-image behavior).
  - A reply that arrives after the 200 ms cap stays in stdin and is read as keys. This is recorded in the spec as a known limit for T062.
- **Next:** the user runs the terminal check and signs off. Then the task moves to `completed/`, T045 is checked in the plan, and the work goes on to T046.
- **2026-12-24 sign-off:** the user approved completion. No results from the five-terminal check were recorded, so the check is carried to the T062 smoke matrix.
