# [T061] Input-latency HUD and keystroke replay

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md; —
- **Depends on:** T011, T024
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add the `perf-hud` cargo feature: timestamp each key event at the input thread, measure until the draw flush, show p50/p99 in a corner overlay, and dump a CSV on exit.
Add a replay mode (`--replay keys.txt`) that injects a scripted 1,000-keystroke session against the 10k fixture.

## Acceptance Criteria
- [x] Replay on Linux release shows p99 < 16 ms (results in notes, plus Windows/macOS when available; carried to T062)
- [x] The feature is compiled out by default (zero cost; verify the symbol is absent)

## Implementation Steps
- [x] Implement the timing plumbing behind the feature flag
- [x] Implement the replay input source
- [x] Measure and record

## Session Notes & Progress Ledger
_No sessions yet._
### 2026-12-25 — Claude Code (Opus 5.5)
- **Verified:** release `perf-hud` build, 200×60 pty, 10k dir, protocol forced to halfblocks, the 1,000-key fixture 20 ms apart:
  p50 0.7–1.3 ms, p99 2.2–5.1 ms, max 2.9–8.4 ms over 5 runs (1,002 samples each: the final `Enter` quits before a frame); 5 ms
  apart: p99 2.0 ms. `scripts/perf-replay.py` passes. The HUD shows "keys 4 · p50 … · p99 … · max …" top-right in a private tmux
  server, and the CSV is written on exit. Without the feature the release binary has none of the feature's strings
  (`CLIFEXP_PERF_CSV`, `perf-hud:`), is 57 KB smaller and rejects `--replay`. Full gate: fmt, clippy (with and without
  features), 817 tests passed / 0 failed, dependency direction, terminal restore ALL PASS, deny.
- **Changes:** `clifexp-tui` feature `perf-hud`; `src/perf.rs` (`Recorder`: key read → handled → frame flushed, FIFO;
  percentiles; key script parser; replay thread; HUD; CSV) with 6 tests; `input::spawn_input_thread` takes an `on_key` hook (an
  empty closure by default); `main.rs` wiring behind `cfg`; hidden `--replay` / `--replay-interval-ms`. Fixture
  `tests/fixtures/perf/replay-10k.keys`; `scripts/perf-replay.py`; a replay step in `.github/workflows/bench.yml`. Spec:
  quality-and-nfr.md §1.
- **Findings:** the first runs showed p99 142 ms. These were keys that change nothing on screen (`g` before a second `g`, `k`
  on the first row, a second `Esc`), which waited for the next unrelated frame. Such keys are now measured when handled.
- **Deviations:** the replay flags are hidden from `--help` so the help text is the same in every build. The desktop input
  latency is not measured (egui frames follow the compositor). macOS/Windows runs are carried to T062.
- **Next:** T062 compatibility smoke matrix.
