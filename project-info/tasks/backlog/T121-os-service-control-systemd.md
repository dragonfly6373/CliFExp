# [T121] OS service control: `service` builtin, systemd backend and output panel actions

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 10: Developer & Cross-Platform Utilities)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: systemd `org.freedesktop.systemd1(5)` D-Bus API, polkit `org.freedesktop.systemd1.manage-units`, docs.rs/zbus
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/filesystem-platform.md, project-info/specs/ui-layout-and-state.md, project-info/specs/product-scope.md; project-info/adr/0025-os-service-control.md, project-info/adr/0021-expandable-cli-output-panel.md, project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T050 (output panel and typed result items)
- **Status:** Backlog (adr/0025 accepted 2026-12-25: macOS unsupported, v1.5, never elevate; re-assess at the v1.0 release gate)
- **Touches:** `crates/clifexp-platform/src/services/**`, `crates/clifexp-engine/src/builtins/**`, `crates/clifexp-core/src/state/**`, both frontends' output panels, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Let the user list, inspect, start, stop and restart systemd units from the CLI and from the output panel (adr/0025), with no
shell and no child process: the systemd Manager D-Bus API through `zbus`. Build the OS-neutral parts once (platform trait,
`service` builtin, `ServiceItem` result items, confirmation, panel actions) so T122 only adds the Windows backend.

## Acceptance Criteria
- [ ] Specs amended per adr/0025: product-scope FR-5.4, command-language (`service` builtin, result items), filesystem-platform
      (`services` module), ui-layout-and-state §6 (panel keys and buttons).
- [ ] `clifexp-platform::services` defines a `ServiceManager` trait (list, status, start, stop, restart, system/user scope) with a
      systemd implementation over `zbus` and a fake for tests; no `std::process::Command` anywhere in the module (test or lint).
- [ ] `service list [PATTERN] [--user] [--all]`, `service status NAME [--user]`, `service start|stop|restart NAME [--user]`
      with clap help; patterns only for `list`; unit names validated before any call; Linux without systemd reports
      `service control needs systemd`, macOS reports `service control is not available on macOS` (no `launchctl`).
- [ ] Every start/stop/restart asks for confirmation naming the unit, scope and current state; `n`/`Esc` changes nothing (update() tests).
- [ ] Authorization: interactive polkit authorization is allowed; a refusal reports `service: <name>: not authorized (polkit)`;
      no password prompt, no `sudo` (test with the fake manager returning the polkit error).
- [ ] `service list` lines carry `ServiceItem`s; the output panel offers Start / Stop / Restart on them (desktop hover buttons,
      TUI keys that don't clash with `r`, `s`, `S`), and the line's state refreshes after the job ends.
- [ ] `Ctrl+C` stops waiting only and says the OS job may still be running; actions are recorded in `:messages` and `:log` as non-undoable.
- [ ] Static TUI build (adr/0011) and `cargo deny` pass with `zbus` as a direct platform dependency on Linux; binary-size delta recorded.
- [ ] Real check on Linux with a throwaway **user** unit (`--user`, no privileges); system-unit checks with a polkit agent go to T062's carried list.

## Implementation Steps
- [ ] Amend specs; platform `services` trait, error type and systemd backend (system and session bus, `JobRemoved` wait with timeout)
- [ ] Engine builtin `service` and `ServiceItem` in `CommandOutcome`
- [ ] Core confirmation flow, panel actions, journal entries; TUI and desktop panel controls
- [ ] Tests (fake manager), real user-unit check, gate

## Session Notes & Progress Ledger
_No sessions yet._
