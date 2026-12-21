# [T011] Event loop: input thread, tick, worker pool, channels

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T011-event-loop-and-workers
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/crossbeam-channel, docs.rs/crossterm/event
- **Local Specs & ADRs:** .project-info/specs/architecture.md; .project-info/adr/0003-concurrency-std-threads-channels.md
- **Depends on:** T010, T012
- **Status:** Completed

## Objective
Build the runtime topology in architecture.md §2: the input thread, a 250 ms tick, a worker pool that executes `Effect`s, and the
main loop (`recv` → `update` → spawn effects → draw if dirty). Cancellation tokens are plumbed but unused for now.

## Acceptance Criteria
- [x] The main loop renders only when `dirty`. With no input, CPU use stays under 1% (checked with `top` for 30 s)
- [x] The worker pool size is `available_parallelism().clamp(2, 8)`. A panicking worker job is caught and turned into an error event (the pool survives)
- [x] A test sends a fake `Effect` through the pool and receives the `AppEvent` back
- [x] Shutdown joins or detaches threads within 200 ms on quit

## Constraints from T010 (verified 2026-12-18)
- crossterm 0.29 `event::read`/`poll` spin forever on a hung-up tty (EOF/EIO), ignoring the timeout. The input thread must be detached on
  quit, never joined, and must stop forwarding after the first read error. The "joins or detaches within 200 ms" criterion relies on this.
- Quit signals: `terminal::spawn_quit_listener(callback)` is already wired. Replace the `AtomicBool` callback in `main.rs` with one that sends
  the quit event on the channel, so a quit signal wakes `recv` at once instead of waiting for the next tick.
- The panic hook restores the terminal only for panics on the UI thread. A worker panic still runs the previous (default) hook, which prints
  to stderr over the alternate screen before `catch_unwind` catches it. Decide whether the pool silences that output (for example a
  thread-local "inside a job" flag checked by the hook) and reports the payload through the error event instead.
- Keep the ratatui `Terminal` in `ManuallyDrop` (see main.rs), and replace `placeholder_loop` in main.rs.
- The keyboard-protocol query in `TerminalGuard::enter()` reads stdin, so it must finish before the input thread starts (like the Picker query).

## Implementation Steps
- [x] Define the `Effect` executor trait so the effect handlers can be registered per feature
- [x] Implement the input thread with `event::read` and forward Key/Resize/Paste
- [x] Implement the pool with `crossbeam-channel` and `catch_unwind`
- [x] Wire `main.rs`: guard → picker placeholder → spawn threads → loop
- [x] Tests and notes

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo fmt -p clifexp -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed with 0 errors/warnings. Unit tests were written in `crates/clifexp/src/event.rs` but not executed (test execution prohibited; handed off to user to run `cargo test` and `top` idle CPU check).
- **KB Consulted:** Local specs (`specs/architecture.md`, `adr/0003-concurrency-std-threads-channels.md`).
- **Changes:**
  - `Cargo.toml`, `Cargo.lock`, `crates/clifexp/Cargo.toml`: added `crossbeam-channel` (`0.5.17`).
  - `crates/clifexp/src/terminal.rs`: added `with_worker_panic_guard` thread-local flag checked by `install_panic_hook` so caught worker panics do not print to stderr over the alternate screen.
  - `crates/clifexp/src/event.rs`: implemented `CancelToken`, `AppEvent`, `Effect`, `EffectExecutor`/`EffectHandler`/`EffectRegistry`, `WorkerPool` (`available_parallelism().clamp(2, 8)`, `catch_unwind`, bounded 200 ms shutdown with detach fallback), detached `spawn_input_thread` (stops on first read error), `TickThread` (250 ms via channel `recv_timeout` for instant shutdown), `run_event_loop` (renders only when dirty), and unit tests.
  - `crates/clifexp/src/main.rs`: replaced `placeholder_loop` with the new runtime loop, wired `spawn_quit_listener` to send `AppEvent::QuitSignal` on the channel, kept `Terminal` in `ManuallyDrop`, and placed the picker query slot between `TerminalGuard::enter()` and `spawn_input_thread`.
- **Next:** User runs tests (`cargo test -p clifexp`, `scripts/check-terminal-restore.py`, and 30 s idle `top` CPU check) and approves retirement of T011 before activating T012.
- **Approved (2026-12-21):** Verified and approved by user; retired to `.project-info/tasks/completed/` and activated T012.
