# ADR 0005: In-process command engine (hand-written lexer/parser, clap per builtin, journaled FsOps)

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
FR-2.1 requires Linux command syntax executed via native Rust APIs, never via a shell subprocess, identically on Windows.
FR-2.3 to FR-2.5 add variables, chaining, undo and background jobs later, so the v1.0 design must not block them.

## Decision
1. **Lexer + recursive-descent parser written by hand** (about 400 LOC), producing `Script { lists: Vec<AndOr>, background: bool }`
   with byte spans. Chaining and `&` are parsed from day one, and the v1.0 executor rejects them with a release message.
2. **Expansion** (vars → tilde → glob → path normalization) is a separate pass over the AST, unit-testable without the filesystem
   by injecting a `GlobProvider`.
3. **Per-builtin argument parsing with `clap` derive** (`try_parse_from`), so we get combined short flags, `--help` text and
   consistent errors.
4. **Builtins are plain functions** `fn(&Args, &ExecContext, &mut Output) -> Result<Option<Transaction>, CmdError>` registered in a
   static table that also feeds completion (v1.0 prefix, v1.5 fuzzy palette).
5. **Every mutation is expressed as `FsOp` records** (specs/architecture.md §6), even in v1.0. This makes `:undo` (v1.5) additive.
6. Windows backslash handling is platform-aware in the lexer (specs/command-language.md §2).

## Alternatives
- `nom` / `pest` grammar: overkill for this grammar size, and error spans are harder to make friendly.
- `shell-words` / `shlex` crates: no span information and no chaining operators.
- Embedding a shell (`brush`, nushell engine): large, different semantics, and a heavy dependency surface.
- Spawning `sh -c`: violates FR-2.1 and NFR-1.

## Consequences
- We own correctness for quoting edge cases, so we need table-driven and property tests (T030).
- Pipes and redirections stay unsupported until a new ADR addresses them.
