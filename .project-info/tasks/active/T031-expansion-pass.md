# [T031] Expansion pass: variables, tilde, glob, path normalization

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/globset, docs.rs/glob
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T030, T020
- **Status:** Active (activated 2026-12-23)

## Objective
Implement expansion in this order: variables (env, `$HOME`, `$PWD`; array-valued variables supported structurally for v1.5 `$SEL`), tilde,
glob (case sensitivity by platform, failglob semantics, `**`), and path normalization for path-typed operands. Globbing goes through an injectable `GlobProvider`.

## Acceptance Criteria
- [ ] Unit tests with a fake GlobProvider cover ordering, quoted globs not expanding, and `$VAR` inside single quotes not expanding
- [ ] Integration tests against a tempdir: `*.txt`, `**/*.rs`, `[ab]*`, no match → `no match: <pattern>`
- [ ] Case-insensitive matching on Windows/macOS is verified in CI on those OSes
- [ ] Array variable expansion yields multiple words without re-splitting (test with a stub `$SEL` containing spaces)

## Implementation Steps
- [ ] Implement the `Expander` with a context (env, cwd, home, platform, vars)
- [ ] Implement the real GlobProvider (walk relative to cwd, sorted output)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
