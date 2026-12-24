# [T118] Peer folder sync: manifest, one-way mirror, two-way sync with baseline and conflicts

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 13: Peer Share & Sync)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/russh-sftp (extended requests), docs.rs/blake3, docs.rs/unicode-normalization
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/command-language.md; project-info/adr/0024-peer-share-and-sync-over-ssh.md
- **Depends on:** T117
- **Status:** Backlog (provisional: adr/0024 accepted 2026-12-24; re-assess scope before activation)
- **Touches:** `crates/clifexp-remote/**`, `crates/clifexp-engine/**`, `crates/clifexp-core/src/**`, frontends' sync views
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement adr/0024 §6.
- **Server side:** answers the `manifest@clifexp` SFTP extended request with `(path, size, mtime, BLAKE3)`, rehashing only changed entries.
- **Client side:** plans and applies `server-to-client`, `client-to-server` (optional `--delete`) and `both`. `both` uses a per-peer baseline under `<data_dir>/peer/sync/`, keeps both copies on conflicts, and lets a changed copy win over a deletion.
- **Every run:** shows a dry-run plan (copy, delete, conflict counts) before applying, and checks cross-OS name problems before any write.

## Acceptance Criteria
- [ ] Planner unit tests cover every row of the adr/0024 §6 table, plus a first run without a baseline (union, with differing files as conflicts).
- [ ] With `--delete` the target is mirrored only after the user confirms the plan. Without it, extra files are kept (test).
- [ ] Cross-OS tests:
  - names that differ only by case are flagged for case-insensitive targets;
  - Windows reserved names and characters are refused or renamed;
  - names in different Unicode forms (NFC vs. NFD) that would collide are flagged;
  - mtime compares with a 2 s tolerance.
- [ ] The baseline is written only after a run fully succeeds. An interrupted run leaves it unchanged, and the next run is still correct (test).
- [ ] Every write goes to a temporary name, is checked with BLAKE3 and is renamed into place. A failed check leaves the target untouched.
- [ ] Bench: manifest of 100k files, unchanged since the last run, in < 2 s. Planning 100k entries in < 500 ms.
- [ ] End-to-end two-way sync between two local instances with edits on both sides, a deletion and a conflict; the result matches the expected tree.

## Implementation Steps
- [ ] Manifest builder with a hash cache (size and mtime check), and the SFTP extended request on both sides
- [ ] Sync planner (pure function), baseline store, dry-run plan view
- [ ] Applier: temporary file, hash check, rename; conflict naming; deletion confirmation
- [ ] Cross-OS name checks
- [ ] Tests, bench, end-to-end check

## Session Notes & Progress Ledger
_No sessions yet._
