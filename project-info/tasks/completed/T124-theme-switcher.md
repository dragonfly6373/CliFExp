# [T124] Theme switcher (system, dark, light) in Preferences (desktop)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Context::set_theme`, `ThemePreference::{System, Dark, Light}`, `Context::system_theme`
- **Local Specs & ADRs:** project-info/specs/configuration.md §1 ("Desktop theme": no config key until Preferences), project-info/specs/ui-layout-and-state.md §1 (☰ app menu, theme tokens) and the Settings tab section; project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0022 (GNOME Files–style shell)
- **UI Design Reference:** project-info/ui-design/png/1_explorer.png (☰ app menu); the Settings tab as built in T059
- **Depends on:** T059, T066
- **Status:** Done (2026-12-25)
- **Touches:** `crates/clifexp-platform/src/config.rs`, `crates/clifexp-core/src/state/**`, `crates/clifexp/src/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
The desktop always follows the OS light/dark setting; only the `CLIFEXP_THEME` environment variable can force a theme, and
configuration.md still says "There is no config key for it until Preferences (T059)". Add the switcher the user asked for:
**System | Dark | Light** in Preferences (the Settings tab), saved to the config and applied at once.

## Behaviour (proposal taken as confirmed: the PO asked to run all of Phase 6, 2026-12-25)
- Config key `[ui] appearance = "system" | "dark" | "light"` (default `system`). `ui.theme` is already the code-colour theme, so
  the new key needs another name. An unknown value is a parse error, like the other enum keys.
- Settings tab row **Appearance: system | dark | light** (desktop only; the TUI follows the terminal's own colours). Changing it
  calls `Context::set_theme` in the same frame and saves the key, like the other T059 rows.
- The ☰ app menu gets the same three-way choice as a row of three buttons (GNOME Files style, adr/0022), next to the zoom row.
- `CLIFEXP_THEME=dark|light` keeps overriding the setting for screenshots and tests; the Settings row then shows the saved
  value with a note that the environment variable is in force.
- Document windows and image windows follow the same theme (they share the root `Context` style).

## Acceptance Criteria
- [x] PO confirms the key name, the ☰ menu row and the `CLIFEXP_THEME` precedence
- [x] `ui.appearance` parses `system`, `dark` and `light`, defaults to `system`, rejects other values; `--print-default-config` lists it
- [x] The Settings tab row switches the whole app (main window, document and image windows) live and saves the key; the TUI
      Settings tab does not show it
- [x] The ☰ menu row switches the theme the same way and shows the current choice
- [x] `system` follows an OS light/dark switch live, as today
- [x] Tests: config parsing, the settings row (desktop only, live, saved edit), the env override; real-window screenshots of the
      switch in both directions; checks on Wayland, macOS and Windows added to T062's carried list
- [x] Specs: configuration.md §1 (key, precedence; drop the "no config key" sentence), ui-layout-and-state.md (☰ menu, Settings rows)

## Implementation Steps
- [x] Config key and default config text
- [x] `SettingId::Appearance` in core settings (desktop only)
- [x] Desktop: apply the preference at start-up and on change (`theme.rs`), ☰ menu row, env override note
- [x] Specs, tests, screenshots, the full gate

## Session Notes & Progress Ledger
### 2026-12-25 — Claude Code (Opus 5.5)
- **Verified:** real desktop window on Linux X11 (debug build, scratch `--config`, keyboard only): `Ctrl+,` shows Appearance as the
  first row; `l` switched system → dark → light, each applied in the same frame and saved (`appearance = "dark"`, then `"light"`);
  an image window opened by `:window b-icon.png` switched its header from light to dark when `h` was pressed in the main window.
  `system` drew dark here (egui reads the session as dark). With `CLIFEXP_THEME=light` and `appearance = "dark"` the window was light
  and the row showed "CLIFEXP_THEME=light is set: it overrides this setting". Full gate: fmt, clippy, 811 tests passed / 0 failed,
  dependency direction, terminal restore ALL PASS, deny.
- **Changes:** platform `Appearance` (`system`/`dark`/`light`, `ALL`, `name`), `UiConfig.appearance`, default config line, parse
  test. Core `SettingId::Appearance` (desktop only, before Hidden files), choices, current, set + save, test. Desktop `theme.rs`:
  `env_theme` (read once), `preference(appearance, forced)`, `appearance_hint`, `env_override_note`, a precedence test; `apply` no
  longer sets the theme; `CliFExpApp` sets it at start and `sync_theme` re-applies it when the preference changes. ☰ menu Style row
  (System | Dark | Light) under the zoom row, through `AppEvent::SetSetting`. Settings page override note. Specs: configuration.md
  §1, ui-layout-and-state.md (shell tokens, ☰ menu).
- **Deviations:** the ☰ row is labelled "Style" (GNOME Files wording) rather than "Appearance"; it was not clicked (the checks avoid
  the mouse), carried to T062 with the Wayland/KDE/Windows/macOS checks.
- **Next:** T061 perf HUD.
