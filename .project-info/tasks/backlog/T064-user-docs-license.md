# [T064] User documentation and license

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T064-user-docs-license
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/product-scope.md, .project-info/specs/command-language.md, .project-info/specs/ui-layout-and-state.md, .project-info/specs/configuration.md; —
- **Depends on:** T057
- **Status:** Backlog

## Objective
Write the README (install, quick start, screenshots/asciicast), the command reference (generated from the registry where possible, the same source as the help tab), the keymap,
config reference (from `--print-default-config`), known limitations (PDF, terminals, tmux images), and the delete rules: trash first, `trash_fallback`, and **`rm -f` is permanent and not undoable** (adr/0017).
Install instructions cover GitHub Releases and `cargo install clifexp`. Add the license section (`MIT OR Apache-2.0`, files added in T002).

## Acceptance Criteria
- [ ] Docs cover every v1.0 command and key; a link check passes
- [ ] The rm rules (trash first, fallback prompt, `-f` permanent and not undoable) and the unsupported pipes/redirections are stated prominently
- [ ] The README license section matches `LICENSE-MIT`, `LICENSE-APACHE` and the `Cargo.toml` `license` fields

## Implementation Steps
- [ ] Generate the command/keymap reference via a small `xtask`
- [ ] Write the README and limitations
- [ ] Review with the user

## Session Notes & Progress Ledger
_No sessions yet._
