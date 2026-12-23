# [T031] Expansion pass: variables, tilde, glob, path normalization

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/globset, docs.rs/glob
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T030, T020
- **Status:** Completed (user-approved 2026-12-23)

## Objective
Implement expansion in this order: variables (env, `$HOME`, `$PWD`; array-valued variables supported structurally for v1.5 `$SEL`), tilde,
glob (case sensitivity by platform, failglob semantics, `**`), and path normalization for path-typed operands. Globbing goes through an injectable `GlobProvider`.

## Acceptance Criteria
- [x] Unit tests with a fake GlobProvider cover ordering, quoted globs not expanding, and `$VAR` inside single quotes not expanding
- [x] Integration tests against a tempdir: `*.txt`, `**/*.rs`, `[ab]*`, no match → `no match: <pattern>`
- [ ] Case-insensitive matching on Windows/macOS is verified in CI on those OSes (tests written; deferred until the branch reaches CI, work is local-only)
- [x] Array variable expansion yields multiple words without re-splitting (test with a stub `$SEL` containing spaces)

## Implementation Steps
- [x] Implement the `Expander` with a context (env, cwd, home, platform, vars)
- [x] Implement the real GlobProvider (walk relative to cwd, sorted output)
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace`
  all green. clifexp-engine: `tests/expand.rs` (fake `GlobProvider`: 34-row table checking args and the exact patterns passed
  to the provider, which covers ordering vars → tilde → glob, quoted/escaped globs and `'$VAR'` not expanding, `$SEL` array
  semantics with spaces and `*` in elements; plus unbound variable, no match, invalid pattern, Windows env case, `path()`),
  `tests/glob_fs.rs` (tempdir via `LocalFs`: `*.txt`, `.*.txt`, `[ab]*`, `?.md`, `**/*.rs`, `src/**/*.rs`, `*/`, `**`,
  absolute and quoted prefixes, failglob errors, invalid range, `Platform::MacOs` case-insensitive matching on Linux).
  `#[cfg(any(windows, target_os = "macos"))]` and `#[cfg(windows)]` tests exist but only run in the CI matrix.
- **KB Consulted:** none (no Rust coverage). Upstream: docs.rs/globset 0.4.22 (escaping, `literal_separator`,
  `backslash_escape(false)` and `case_insensitive` behavior checked with a scratch probe crate).
- **Changes:** `src/expand.rs` stub → `src/expand/` (`mod`, `vars`, `field`, `glob`, `error`). The caret helper moved to
  `Span::caret_line` and is shared by `ParseError` and `ExpandError`. New workspace dependency `globset` (already in the lockfile
  through other crates); dev-dependency `assert_fs`. Commit 008f273 on dev/init_app.
- **Decisions:** recorded in specs/command-language.md §3 "Expansion details (T031)". Main choices: an unknown variable is an error
  (not empty); variable values are never globbed; no brace expansion; dotfiles need a leading `.` in the pattern; `**` does not
  follow symlinked dirs.
- **Found (pre-existing, unrelated):** `cargo deny check advisories` fails on git2 0.21.0 (unsound `DiffBinaryFile::data()`
  advisory). It also fails without this change.
- **Next:** user review to retire T031; then T032 (builtin registry, clap, `ExecContext`, journal), which calls `Expander::path`
  for path-typed operands.
