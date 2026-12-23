# ADR 0003: Concurrency with std threads + crossbeam channels (no tokio)

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
The BRD recommends `tokio` for background tasks (FR-2.5, v2.0). Our blocking work is filesystem I/O, git2 calls,
PDF extraction and image decoding. All of these are CPU-bound or blocking-syscall work with no network I/O.
`crossterm::event::read` is blocking too.

## Decision
- A dedicated input thread forwards `crossterm` events. A tick thread runs at 250 ms.
- A fixed-size worker pool (std threads, `crossbeam-channel` job queue) executes `Effect`s and sends `AppEvent`s back.
- Cancellation is cooperative via `Arc<AtomicBool>` checked in loops (walk, copy chunks of 1 MB, grep per file).
- v2.0 background jobs build on the same pool with a `JobRegistry` (ids, progress atomics). No async runtime.

## Alternatives
- `tokio` + `crossterm` `EventStream`: idiomatic, but blocking FS work would still go through `spawn_blocking`. It adds
  binary size and compile time, and a second concurrency model with no benefit for local I/O.
- `rayon` only: good for data parallelism (used inside large-dir metadata fetch and `du`). It is not a job system with
  message passing.

## Consequences
- The design is simpler to reason about, and stack traces stay deterministic.
- If network features ever appear (remote FS is a non-goal), revisit this in a superseding ADR.
