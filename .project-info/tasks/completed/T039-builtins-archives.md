# [T039] Archive builtins: tar, zip, unzip with slip guards

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/tar, docs.rs/flate2, docs.rs/zip
- **Local Specs & ADRs:** .project-info/specs/command-language.md; .project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T035
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement `tar -c/-x/-t [-z] -f [-C] [-v]` (gzip inferred from the extension), `zip [-r] [-q] archive paths…` and `unzip [-d] [-l] [-o] [-n] archive`.
Extraction refuses entries escaping the destination (absolute paths, `..`, symlinks pointing outside). Extractions are journaled as Create ops.

## Acceptance Criteria
- [x] Round-trip tests: tar.gz and zip create → list → extract → tree equality (content and mtime within 2 s)
- [x] Malicious fixtures (zip-slip `../evil`, absolute path, symlink escape) are rejected with clear errors and nothing is written outside
- [x] `unzip -l` prints a listing to Output. `-n` and `-o` conflict behaviors are tested

## Implementation Steps
- [x] Implement the archive module with a shared `safe_join(dest, entry_path)`
- [x] Generate the malicious fixtures in tests
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` green (379 tests);
  `scripts/check-dep-direction.sh` ok; `cargo deny check bans licenses sources` ok. New `crates/clifexp-engine/tests/archive.rs` (10 tests):
  tar.gz and zip round trips (create → list → extract, content equality and mtimes within 2 s, Unicode names, empty dir), plain tar with
  `-C`, gzip by name, `-v`, usage errors, keep-on-No for an existing archive, archiving the cwd skips itself, zip without `-r`, unzip
  `-n`/default No/Cancel/All/`-o` and `-o -n` usage error, hand-built malicious tar (`../evil`, absolute, `ok/../../`, links to `../..`
  and `/etc`, `here -> .` then `here/inner` and `here/x.txt`) and zip (`../`, `/abs`, `a/../../`, `C:/`, `..\\`, escaping link, file
  through a link): nothing written outside, good entries extracted; corrupt archive, missing archive, missing `-C`; cancellation.
- **KB Consulted:** EvolusKB none applicable; tar 0.4.47 / zip 9.10.1 / flate2 sources (Builder, Header, ZipWriter::new_stream,
  ZipFile accessors, DateTime).
- **Changes:** `builtins::{archive, tar_cmd, zip_cmd}` (modules named so they do not shadow the `tar`/`zip` crates).
- **Deviations:** extraction asks before overwriting (GNU tar overwrites silently), per the shared conflict convention; unzip prints a
  summary line instead of one line per entry; zip stores links as links.
- **Decisions:** specs/command-language.md §4 "Archive builtins (T039)".
- **Next:** T040 UI commands and context matrix.
