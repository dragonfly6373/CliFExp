# [T038] Disk builtins: du, dd

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/rayon
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/product-scope.md; —
- **Depends on:** T033
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement `du` (-s -h -a -d N; apparent size; hard links counted once on Unix) and the `dd` subset (`if= of= bs= count= skip= seek= status=`) for
regular files only (product-scope A11), with cancellation.

## Acceptance Criteria
- [x] du tests: nested tree sizes, `-d 1`, `-s`, a hard-linked file counted once (Unix CI)
- [x] dd tests: full copy, `skip`/`seek`/`count` byte-exact against expected slices, `bs=1M` suffix parsing, refusal for device paths
- [x] Both respect Ctrl+C cancellation

## Implementation Steps
- [x] Implement du with a rayon-parallel walk
- [x] Implement dd with a hand-parsed `key=value` arg style (not clap)
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` green (369 tests);
  `scripts/check-dep-direction.sh` ok; `cargo deny check bans licenses sources` ok. New `crates/clifexp-engine/tests/disk.rs` (13 tests):
  du post-order sizes and links, `-d 1`, `-s` with several operands, `-a`, `-h`, `-s -d` usage error, missing operand, hard link counted
  once and not reprinted (Unix), symlinks not followed (Unix), cancel during the scan (a `CancelFs` that trips the flag in `read_dir`);
  dd full copy + journal + no part file, `skip`/`count` slices, partial last block, `bs=1M`, skip past EOF, `seek` prefix/zero padding/
  truncation byte-exact, size suffixes and every usage error, refusal of directories, missing input, `\\.\PhysicalDrive0`, `/dev/zero`
  and `/dev/null` (Unix), cancel mid-copy (new and existing output).
- **Environment:** `/data` ran out of space mid-run (target/debug had 34 GB of stale workspace-crate artifacts); freed 27.9 GiB with
  `cargo clean -p` for the six workspace crates only, then re-ran everything.
- **KB Consulted:** EvolusKB none applicable; GNU coreutils `du`/`dd` semantics.
- **Changes:** `builtins::{du, dd}`; platform `VMetadata.hard_link` + `FileId`.
- **Deviations:** directories' own entry sizes are not counted (portable totals); size column is space-aligned instead of tab-separated;
  `status=progress` prints the summary only.
- **Decisions:** specs/command-language.md §4 "Disk builtins (T038)".
- **Next:** T039 tar, zip, unzip.
