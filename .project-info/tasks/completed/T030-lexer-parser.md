# [T030] Lexer and parser with spans, chaining parsed but gated

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md; .project-info/adr/0005-in-process-command-engine.md, .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002, T004
- **Status:** Completed (user-approved 2026-12-23)

## Objective
Implement the platform-aware lexer and recursive-descent parser for the grammar in command-language.md §2. It produces an AST with byte
spans and recognizes `&&`, `;`, a trailing `&` and the unsupported `| < >` with precise errors. In v1.0 the executor gate rejects chaining and background (these are parse results, not lexer failures).

## Acceptance Criteria
- [x] ≥ 60 table-driven tests: quoting, escapes (Unix vs Windows backslash rules), empty quotes, unterminated quotes (error span), `~`, `$VAR` inside quotes, operators with and without spaces
- [x] proptest: for any word w, `lex(quote(w))` yields exactly `[w]`
- [x] Errors carry a span, and a helper renders the caret line
- [x] A fuzz harness (`cargo fuzz` target) runs for 60 s without panics (optional on CI, required locally once)

## Implementation Steps
- [x] Define the Token/Span/AST types in `clifexp-engine::syntax`
- [x] Implement the lexer with a `Platform` parameter
- [x] Implement the parser
- [x] Tests, proptest and fuzz target

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` all green.
  clifexp-engine: `tests/lexer.rs` (97 lexer table rows, 10 lex-error rows with exact spans), `tests/parser.rs` (22 parse-error rows,
  8 gate rows, structure and caret tests), `tests/properties.rs` (5 proptests: `lex(quote(w)) == [w]` on Unix/macOS/Windows for any
  `String` and for shell-like strings, multi-word round trip, and no panics plus valid error spans and renders for arbitrary input).
  `cargo check --manifest-path crates/clifexp-engine/fuzz/Cargo.toml` OK on stable.
- **KB Consulted:** none (EvolusKB has no Rust coverage). Followed specs/command-language.md §2, adr/0005, adr/0013.
- **Changes:** stub modules `ast`, `lexer` and `parser` replaced by `clifexp_engine::syntax` (`span`, `error`, `ast`, `lexer`, `parser`;
  re-exports `Platform`). New dependency: `unicode-width` (caret columns); dev-dependency `proptest`. Fuzz crate at
  `crates/clifexp-engine/fuzz` (own `[workspace]`, excluded from the published package), target `parse`. Commit 2acb022 on dev/init_app.
- **Decisions and deviations:** recorded in specs/command-language.md §2 under "Lexer and parser details (T030)". `Script` carries
  `background: Option<Span>` and `separators: Vec<Span>` instead of adr/0005's `background: bool`, so gate errors point at the token.
  The gate is `Script::single_command()`; it also rejects a lone trailing `;`, because spec §2 lists `;` as v1.5 syntax.
  A trailing `\` is an error on Unix/macOS and a literal on Windows. Unquoted `$VAR` keeps `quoted: false`; T031 decides
  whether variable values are globbed (recommended: no).
- **Blocker:** the 60 s `cargo fuzz` run needs a nightly toolchain and `cargo-fuzz`, neither installed on this machine. Command once
  installed: `cd crates/clifexp-engine && cargo +nightly fuzz run parse -- -max_total_time=60`.
- **Next:** run the fuzz target once locally, then ask for user review to retire T030; next task is T031 (expansion over `WordPart`).
- **Fuzz run (same day, user-approved install):** installed `nightly` (rustc 1.103.0-nightly 2026-12-22) and `cargo-fuzz 0.13.2`.
  `cargo +nightly fuzz run parse -- -max_total_time=60` → `Done 340708 runs in 61 second(s)`, cov 739, ft 3627, corpus 903,
  no crashes or panics. The fuzz blocker above is resolved.
- **Next:** user review to retire T030; then T031 (expansion over `WordPart`).
