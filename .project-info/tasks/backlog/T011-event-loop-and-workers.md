# [T011] Event loop: input thread, tick, worker pool, channels

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T011-event-loop-and-workers
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/crossbeam-channel, docs.rs/crossterm/event
- **Local Specs & ADRs:** .project-info/specs/architecture.md; .project-info/adr/0003-concurrency-std-threads-channels.md
- **Depends on:** T010, T012
- **Status:** Backlog

## Objective
Build the runtime topology in architecture.md §2: the input thread, a 250 ms tick, a worker pool that executes `Effect`s, and the
main loop (`recv` → `update` → spawn effects → draw if dirty). Cancellation tokens are plumbed but unused for now.

## Acceptance Criteria
- [ ] The main loop renders only when `dirty`. With no input, CPU use stays under 1% (checked with `top` for 30 s)
- [ ] The worker pool size is `available_parallelism().clamp(2, 8)`. A panicking worker job is caught and turned into an error event (the pool survives)
- [ ] A test sends a fake `Effect` through the pool and receives the `AppEvent` back
- [ ] Shutdown joins or detaches threads within 200 ms on quit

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
- [ ] Define the `Effect` executor trait so the effect handlers can be registered per feature
- [ ] Implement the input thread with `event::read` and forward Key/Resize/Paste
- [ ] Implement the pool with `crossbeam-channel` and `catch_unwind`
- [ ] Wire `main.rs`: guard → picker placeholder → spawn threads → loop
- [ ] Tests and notes

## Session Notes & Progress Ledger
_No sessions yet._
