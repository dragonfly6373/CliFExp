# ADR 0004: Single-owner AppState with an Elm-style update → effects loop

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
The wireframe defines an explicit mode/focus state machine (ExplorerNormal, CommandInput, ImageModal, DocumentTab).
The context matrix makes command behavior depend on the mode. Async results (directory loads, renders) can arrive out of order.

## Decision
- `AppState` is owned by the main thread only. `fn update(&mut AppState, AppEvent) -> Vec<Effect>` contains all
  transition logic and does **no I/O**. `fn draw(&AppState, &mut Frame)` is a pure render.
- Focus and overlay are modeled as separate enums (`Focus::{Viewport, Cli(mode)}`, `Overlay::{None, Image, Confirm, …}`)
  plus `tabs.active`, instead of one flat enum. This combination expresses "CLI typed while the image modal is open"
  exactly as the wireframe requires.
- Each async request carries a monotonically increasing `ReqId`. Sub-states store the latest id, and stale responses are dropped.
- Key handling order: overlay → focus (CLI) → active tab view → global bindings.

## Alternatives
- Shared `Arc<Mutex<AppState>>` mutated by workers: race-prone, hard to test.
- A component-per-widget event bubbling framework: more indirection than ~5 views need.

## Consequences
- `update()` is exhaustively unit-testable (T012). Each new feature adds `AppEvent`/`Effect` variants.
- Workers must never touch the UI state. They only send messages.
