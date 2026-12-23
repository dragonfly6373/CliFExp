# ADR 0001: Rust with ratatui + crossterm as the TUI stack

- **Status:** Accepted
- **Date:** 2026-12-18
- **Deciders:** nguyen.dang@evolus.vn, Claude Code (Opus 5.5)

## Context
The BRD mandates Rust and recommends `ratatui` + `crossterm`. NFR-1 requires native Windows support without WSL.
NFR-3 requires reliable terminal restoration.

## Decision
- The language is Rust (stable). The toolchain is pinned in `rust-toolchain.toml` (MSRV policy is open question Q2).
- Rendering uses `ratatui` (immediate-mode widgets, `TestBackend` for snapshot tests).
- The terminal backend is `crossterm` (the only mainstream backend with first-class Windows console support).
- We use the default `ratatui` + `crossterm` features. Keyboard enhancement flags (kitty protocol) are enabled when
  `supports_keyboard_enhancement()` returns true, so that `Ctrl+Tab` and `Ctrl+Shift+Tab` can be told apart.

## Alternatives considered
- `termion`: Unix only, so it fails NFR-1.
- `cursive`: retained-mode and less control over overlays. `ratatui-image` integrates with ratatui only.
- `tui-realm` (a framework on top of ratatui): adds an abstraction layer we don't need. Our state machine is small (adr/0004).

## Consequences
- Some key chords (`Ctrl+Tab`, `Ctrl+1`) are not reported by every terminal. Every action therefore needs a CLI
  equivalent and a fallback chord (ui-layout-and-state.md §6), which FR-1.4 requires anyway.
