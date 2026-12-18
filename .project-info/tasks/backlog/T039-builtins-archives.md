# [T039] Archive builtins: tar, zip, unzip with slip guards

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T039-builtins-archives
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/tar, docs.rs/flate2, docs.rs/zip
- **Local Specs & ADRs:** .project-info/specs/command-language.md; .project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T035
- **Status:** Backlog

## Objective
Implement `tar -c/-x/-t [-z] -f [-C] [-v]` (gzip inferred from the extension), `zip [-r] [-q] archive paths…` and `unzip [-d] [-l] [-o] [-n] archive`.
Extraction refuses entries escaping the destination (absolute paths, `..`, symlinks pointing outside). Extractions are journaled as Create ops.

## Acceptance Criteria
- [ ] Round-trip tests: tar.gz and zip create → list → extract → tree equality (content and mtime within 2 s)
- [ ] Malicious fixtures (zip-slip `../evil`, absolute path, symlink escape) are rejected with clear errors and nothing is written outside
- [ ] `unzip -l` prints a listing to Output. `-n` and `-o` conflict behaviors are tested

## Implementation Steps
- [ ] Implement the archive module with a shared `safe_join(dest, entry_path)`
- [ ] Generate the malicious fixtures in tests
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
