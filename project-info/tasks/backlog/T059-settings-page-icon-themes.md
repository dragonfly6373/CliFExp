# [T059] Settings page with icon theme switching (monospace Unicode symbols, system color Emoji)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Antigravity Agent
- **Branch:** task/T059-settings-page-icon-themes
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage). Upstream: docs.rs/ratatui
- **Local Specs & ADRs:** project-info/specs/configuration.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T016, T017, T024
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add an interactive Settings tab/page (opened via `:settings` or shortcut) that lets users view and toggle UI settings live, including switching the Explorer icon theme between plain (none), monospace Unicode symbols (1-cell width), and system color Emoji (2-cell width), with ASCII-mode fallback and persistence to `config.toml`.

## Acceptance Criteria
- [ ] Config schema (`[ui]` in `config.toml`) supports `icon_theme = "none" | "unicode" | "emoji"` (with backwards compatibility for `icons = false|true`)
- [ ] Explorer row rendering and `RowCacheKey` reflect the active `icon_theme` and fall back safely in ASCII mode (`config.ascii = true`)
- [ ] Interactive Settings tab lets the user navigate options, switch icon themes with live preview in the Explorer, and save changes back to `config.toml`
- [ ] Snapshots for Settings tab and Explorer rendered with `unicode` and `emoji` icon themes (plus `NO_COLOR` and ASCII fallback)
- [ ] Desktop: the GUI zoom level (`egui` `zoom_factor`, `Ctrl`+`+`/`-`/`0`, ☰ menu) is a setting saved as `[ui] zoom` and restored at launch. The window size can be remembered too (added after the T044 review)
- [ ] `update()` unit tests cover opening/deduping the Settings tab, cycling/selecting icon themes, and persisting settings

## Implementation Steps
- [ ] Extend `UiConfig` in `clifexp-platform/src/config.rs` with `IconTheme` enum (`None`, `Unicode`, `Emoji`) and config persistence helper
- [ ] Add icon glyph tables (monospace Unicode symbols, system color Emoji, ASCII fallback) and wire them into `ui::explorer` and `RowCacheKey`
- [ ] Add `TabKind::Settings` (or Settings view state) and `update()` key/command handling (`:settings`, navigation, toggle/cycle, save)
- [ ] Render the Settings page widget with live theme preview
- [ ] Add unit tests and `insta` snapshots

## Session Notes & Progress Ledger
_No sessions yet._

