# ADR 0025: OS service control (systemd units, Windows services) from the CLI and the output panel, without a shell

- **Status:** Proposed (PO answer 2026-12-25; becomes Accepted when the PO decides the open points in §Open questions)
- **Date:** 2026-12-25
- **Follows:** adr/0021 §Decision ("start/stop service"). It amends, on acceptance, `product-scope.md` (new FR-5.4),
  `command-language.md` (new builtin `service`, §10 result items), `filesystem-platform.md` (new platform module),
  `ui-layout-and-state.md` §6 (output panel keys) and `plans/v1.5-power-cli.md`.

## Context
adr/0021 left one question for the product owner: does "start/stop service" in the output panel mean only stopping and re-running
CliFExp's own commands, or also OS services? T050 built the first. On 2026-12-25 the PO answered: it also means **starting and
stopping OS services such as systemd units**.

Constraints that shape the design:

- The charter forbids spawning `sh`, `cmd.exe` or PowerShell (INSTRUCTIONS §1, product-scope §4). Calling `systemctl` through a
  shell is therefore out, and a CliFExp builtin must not become a way to run arbitrary programs.
- Service control is system-wide and usually needs privileges. CliFExp never asks for or stores passwords and never runs `sudo`.
- The TUI ships as a static binary (adr/0011); new dependencies must be pure Rust and pass `cargo deny`.

Options that were considered:

| Option | Why it was not chosen |
|---|---|
| Run `systemctl` / `sc.exe` / `launchctl` as child processes | A process launcher per OS, output parsing that changes between versions, and a precedent for running external programs |
| `sudo` or a CliFExp password prompt | Handling the user's password is out of scope; polkit and UAC already own authorization |
| Native service-manager APIs (chosen) | systemd's D-Bus API and the Windows Service Control Manager are stable, documented, and need no child process |

## Decision

### 1. Scope
- Operations: **list**, **status**, **start**, **stop**, **restart** of OS services on the **local machine**. No enable/disable,
  no editing unit files, no logs (journal) in this ADR. Remote hosts (v2.5) are excluded.
- Supported service managers: **systemd** on Linux and the **Windows Service Control Manager (SCM)**. Linux without systemd
  (OpenRC, runit, s6, many containers, WSL without systemd) reports `service control needs systemd` and changes nothing.
  macOS is open (§Open questions 1).

### 2. Mechanism, per OS (no shell, no child process)
- **Linux:** the systemd Manager D-Bus API (`org.freedesktop.systemd1`) through `zbus` (pure Rust; already in the dependency
  graph through `accesskit`). `ListUnitsByPatterns` for list, the unit's `ActiveState`/`SubState`/`Description` properties for
  status, `StartUnit`/`StopUnit`/`RestartUnit` with mode `replace`, and the `JobRemoved` signal to wait for the result.
  System units use the system bus; `--user` uses the session bus (no privileges needed).
- **Windows:** the SCM API (`OpenSCManagerW`, `EnumServicesStatusExW`, `OpenServiceW`, `QueryServiceStatusEx`, `StartServiceW`,
  `ControlService(SERVICE_CONTROL_STOP)`), through `windows-sys` (already in the graph) or the thin `windows-service` crate
  (chosen in the task after a `cargo deny` check). Status is polled until the service reaches a steady state or a timeout.
- The code lives in a new `clifexp-platform::services` module behind `cfg(target_os)`, with a small trait so core and engine
  tests use a fake service manager. It runs on the command worker, never on the UI thread.

### 3. Authorization and safety
- **No elevation by CliFExp.** On Linux the D-Bus calls set the "allow interactive authorization" flag, so a running polkit agent
  (normal on desktop sessions) asks the user; without an agent (plain TTY, SSH) the call fails with
  `service: <name>: not authorized (polkit)`. On Windows a non-elevated process gets
  `service: <name>: access denied; run CliFExp as administrator`. Elevation policy is open (§Open questions 3).
- **Every start, stop and restart asks for confirmation** through the existing confirm dialog, naming the service, its scope
  (system or user) and its current state, for example `Stop system service nginx.service (active, running)? (y/n)`. List and status
  never ask. There is no `--yes` flag in the first version.
- Mutating operations take **one exact service name**. Patterns (`*`, `?`) are accepted by `list` only. Names are validated
  against the manager's rules before any call (systemd unit-name syntax; Windows service names without control characters).
- Service actions are recorded in `:messages` and the session journal (`:log`) as **non-undoable** entries; undo (v1.5) skips them.
- `Ctrl+C` stops CliFExp waiting for a job; it does not cancel the OS job. The status line says so
  (`stopped waiting; nginx.service may still be stopping`).

### 4. Command and output panel
- New engine builtin `service` (it changes no files):
  - `service list [PATTERN] [--user] [--all]`: one line per service, `NAME  ACTIVE/SUB  DESCRIPTION` (inactive services only with
    `--all`).
  - `service status NAME [--user]`: one line (status line) or details in the panel.
  - `service start|stop|restart NAME [--user]`.
- `service list` lines carry a new typed result item, `ServiceItem { line, name, scope, state }`, next to `OutputLink` and URLs
  (adr/0021). In the output panel a service line offers **Start**, **Stop** and **Restart** (desktop hover buttons; TUI keys
  chosen in the task so they don't collide with `r` re-run and `s`/`S`), each going through the same confirmation. After an
  action the line's state is refreshed in place.
- The panel's existing **Stop**/**Re-run** title controls keep their meaning (the CliFExp command), so the two kinds of "stop"
  are never the same control.

## Consequences
- CliFExp gains a privileged-operation surface for the first time. The confirmation, exact-name rule and no-elevation rule keep
  it from becoming a launcher or a privilege escalation path.
- `zbus` becomes a direct dependency of `clifexp-platform` on Linux (it is in the graph today only through the desktop's
  accesskit). The static TUI build must be re-checked (adr/0011).
- Tests use a fake service manager; real start/stop is checked by hand on a test service (a user unit on Linux, a harmless
  demo service on Windows) and goes to T062's carried checks.

## Open questions (for the product owner)
1. **macOS.** launchd has no public API to start or stop arbitrary jobs (`SMAppService` manages only the app's own helpers).
   Either leave macOS unsupported, or allow running `/bin/launchctl` by absolute path with an argument list (a child process,
   not a shell), which needs a narrow exception to the no-spawning rule.
2. **Release.** Proposed: v1.5, Phase 10 (Developer & Cross-Platform Utilities), after the v1.0 release gate. The alternative is
   adding it to v1.0, which widens the MVP after Phase 5.
3. **Elevation.** Proposed: never elevate (rely on polkit agents; on Windows the user starts CliFExp as administrator). The
   alternative is a Windows "restart as administrator" prompt for service actions.
