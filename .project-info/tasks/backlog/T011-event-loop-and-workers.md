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

## Implementation Steps
- [ ] Define the `Effect` executor trait so the effect handlers can be registered per feature
- [ ] Implement the input thread with `event::read` and forward Key/Resize/Paste
- [ ] Implement the pool with `crossbeam-channel` and `catch_unwind`
- [ ] Wire `main.rs`: guard → picker placeholder → spawn threads → loop
- [ ] Tests and notes

## Session Notes & Progress Ledger
_No sessions yet._
