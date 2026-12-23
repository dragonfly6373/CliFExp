# [T030] Lexer and parser with spans, chaining parsed but gated

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md; .project-info/adr/0005-in-process-command-engine.md, .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002, T004
- **Status:** Active (activated 2026-12-23)

## Objective
Implement the platform-aware lexer and recursive-descent parser for the grammar in command-language.md §2. It produces an AST with byte
spans and recognizes `&&`, `;`, a trailing `&` and the unsupported `| < >` with precise errors. In v1.0 the executor gate rejects chaining and background (these are parse results, not lexer failures).

## Acceptance Criteria
- [ ] ≥ 60 table-driven tests: quoting, escapes (Unix vs Windows backslash rules), empty quotes, unterminated quotes (error span), `~`, `$VAR` inside quotes, operators with and without spaces
- [ ] proptest: for any word w, `lex(quote(w))` yields exactly `[w]`
- [ ] Errors carry a span, and a helper renders the caret line
- [ ] A fuzz harness (`cargo fuzz` target) runs for 60 s without panics (optional on CI, required locally once)

## Implementation Steps
- [ ] Define the Token/Span/AST types in `clifexp-engine::syntax`
- [ ] Implement the lexer with a `Platform` parameter
- [ ] Implement the parser
- [ ] Tests, proptest and fuzz target

## Session Notes & Progress Ledger
_No sessions yet._
