# ADR 0002: Cargo workspace with four crates and strict dependency direction

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
The command engine (FR-2.x) and the document renderers (FR-4.x) carry most of the logic and the risk. They must be
testable without a terminal and must stay isolated from UI churn.

## Decision
Split the code into these crates (details in specs/architecture.md §1):

| Crate | Responsibility | May depend on |
|---|---|---|
| `clifexp-platform` | Paths, hidden attrs, metadata formatting, trash, clipboard, config dirs | std, OS shims |
| `clifexp-engine` | Lexer, parser, expansion, builtins, FsOp journal | platform |
| `clifexp-render` | Format → `StyledDoc` | platform (sniffing) |
| `clifexp` (bin) | Terminal, state, update loop, widgets, images | all of the above, ratatui, crossterm |

`clifexp-engine` and `clifexp-render` must not depend on `ratatui` or `crossterm`. Shared lints live in `[workspace.lints]`
(`clippy::pedantic` warn for selected lints, `unsafe_code = "deny"` except in `clifexp-platform`'s Windows shim module).

## Alternatives
- A single crate with modules: faster to start, but boundary erosion is likely and incremental compile times are worse.
- More crates (one per renderer): premature. Feature flags inside `clifexp-render` are enough.

## Consequences
- A little more boilerplate at bootstrap (T002).
- The engine could later be reused, for example a non-interactive `clifexp -c "cp a b"` mode, as a free by-product.
