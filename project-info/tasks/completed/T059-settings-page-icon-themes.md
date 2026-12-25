# [T059] Settings page with icon theme switching (monospace Unicode symbols, system color Emoji)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Antigravity Agent
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage). Upstream: docs.rs/ratatui
- **Local Specs & ADRs:** project-info/specs/configuration.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T016, T017, T024
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add an interactive Settings tab/page (opened via `:settings` or shortcut) that lets users view and toggle UI settings live, including switching the Explorer icon theme between plain (none), monospace Unicode symbols (1-cell width), and system color Emoji (2-cell width), with ASCII-mode fallback and persistence to `config.toml`.

## Acceptance Criteria
- [x] Config schema (`[ui]` in `config.toml`) supports `icon_theme = "none" | "unicode" | "emoji"` (with backwards compatibility for `icons = false|true`)
- [x] Explorer row rendering and `RowCacheKey` reflect the active `icon_theme` and fall back safely in ASCII mode (`config.ascii = true`)
- [x] Interactive Settings tab lets the user navigate options, switch icon themes with live preview in the Explorer, and save changes back to `config.toml`
- [x] Snapshots for Settings tab and Explorer rendered with `unicode` and `emoji` icon themes (plus `NO_COLOR` and ASCII fallback)
- [x] Desktop: the GUI zoom level (`egui` `zoom_factor`, `Ctrl`+`+`/`-`/`0`, ☰ menu) is a setting saved as `[ui] zoom` and restored at launch. The window size can be remembered too (added after the T044 review)
- [x] `update()` unit tests cover opening/deduping the Settings tab, cycling/selecting icon themes, and persisting settings

## Implementation Steps
- [x] Extend `UiConfig` in `clifexp-platform/src/config.rs` with `IconTheme` enum (`None`, `Unicode`, `Emoji`) and config persistence helper
- [x] Add icon glyph tables (monospace Unicode symbols, system color Emoji, ASCII fallback) and wire them into `ui::explorer` and `RowCacheKey`
- [x] Add `TabKind::Settings` (or Settings view state) and `update()` key/command handling (`:settings`, navigation, toggle/cycle, save)
- [x] Render the Settings page widget with live theme preview
- [x] Add unit tests and `insta` snapshots

## Session Notes & Progress Ledger
### 2026-12-25 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate passed: fmt, clippy `-D warnings`, 762 tests, dep direction, terminal restore, cargo deny.
  - Platform: legacy `icons = true|false` maps to unicode|none unless `icon_theme` is set; zoom clamps to 50–300; `write_settings` keeps comments and value decor, drops the legacy key, creates a missing file from the default config and leaves a broken file untouched.
  - Core `update()` tests: `:settings`, `g s` and the action open one Settings tab, `q` closes it; `j`/`k`/`G`/`gg` choose rows; `l`/`Enter`/`→`/`h` cycle the icon theme with one `SaveSettings` per change; `:settings prev`; hidden files reload the Explorer and preview/doc view apply live; desktop rows (zoom clamps, density, tab bar), terminal-only rows refused on the desktop; no config path warns and stays live; save results reported. The save handler writes the file (tempdir).
  - TUI snapshots: Explorer with unicode and emoji icons, emoji under NO_COLOR (no colors asserted), ASCII fallback, Settings tab with the icon preview, Settings tab in ASCII; glyph width test (unicode 1 cell, emoji 2, ASCII fallback 1).
  - Real apps (Linux X11, scratch `--config`): TUI legacy `icons = true` showed unicode icons, `g s` → `l` switched to emoji (file kept its comment, legacy key dropped), hidden files on reloaded the Explorer and saved. Desktop: `Ctrl+,` opened Settings, zoom 110% and remember window size saved; quitting saved `window_size`; relaunch restored 110% and the window size.
- **Changes:**
  - Platform: `IconTheme`, `UiConfig::{icon_theme, zoom, remember_window_size, window_size}`, `SettingEdit` / `SettingValue` / `write_settings` (toml_edit 0.22, already in the graph through toml).
  - Core: `state/settings.rs` (`SettingId`, `settings_for`, `choices`, `current`, `set`, `zoom_changed`), `TabKind::Settings(SettingsState)`, `KeyContext::Settings` with `SETTINGS_BINDINGS`, actions `OpenSettings` (`g s`), `SettingNext`, `SettingPrev`, `:settings [next|prev]`, events `SetSetting`, `ZoomChanged`, `SettingsSaved`, effect `SaveSettings` with `settings_store::SaveSettingsHandler`; catalogue Settings section with setting-specific labels; `RowCacheKey.icon_theme`, `CachedRow.icon`.
  - TUI: `ui/icons.rs` glyph tables, icons in Explorer rows, `ui/settings.rs` page, status and hint lines.
  - Desktop: `ui/settings_page.rs`, Preferences menu item and `Ctrl+,`, Settings tab icon and status, zoom kept in step with `[ui] zoom` both ways, window size saved on exit and used at launch.
  - Specs: configuration (new keys, Settings page), ui-layout-and-state (menu, Settings keys), command-language (`:settings`). Help page lists the Settings keys (snapshot updated).
- **Deviations:**
  - Every change is saved at once; there is no separate save step.
  - Icon themes apply to the TUI Explorer list only (not the preview pane listing; the desktop keeps its Material icons, so the row is TUI-only).
  - Some unicode glyphs (▸ ▣ ▤ ¶ · → ≡) are East Asian Ambiguous width and can take two cells in CJK-locale terminals; emoji assume a terminal that draws them two cells wide.
  - The ☰ item keeps the design's name "Preferences"; the tab is titled Settings.
  - The window size is saved only on a normal exit and in unscaled logical points; zoom outside 50–300% (egui allows 20–500%) is clamped.
- **Next:** T050.

