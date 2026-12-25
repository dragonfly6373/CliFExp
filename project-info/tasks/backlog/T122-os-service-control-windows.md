# [T122] OS service control: Windows Service Control Manager backend

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 10: Developer & Cross-Platform Utilities; release proposed in adr/0025, PO to confirm)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: Microsoft Learn "Service Control Manager" (OpenSCManagerW, EnumServicesStatusExW, StartServiceW, ControlService, QueryServiceStatusEx), docs.rs/windows-sys, docs.rs/windows-service
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/command-language.md; project-info/adr/0025-os-service-control.md, project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T121 (trait, builtin, panel actions)
- **Status:** Backlog (provisional: adr/0025 proposed 2026-12-25; the PO decides the elevation policy first)
- **Touches:** `crates/clifexp-platform/src/services/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `ServiceManager` for Windows on the SCM API, so `service list|status|start|stop|restart` and the output panel's
service actions work on Windows without a shell or child process (adr/0025 §2).

## Acceptance Criteria
- [ ] SCM backend through `windows-sys` or `windows-service` (choice recorded after a `cargo deny` check); no `sc.exe`, no PowerShell.
- [ ] List and status map SCM states (stopped, start pending, running, stop pending, paused…) to the shared state names.
- [ ] Start/stop wait for a steady state with a timeout and report `timed out waiting for <name>`.
- [ ] A non-elevated process reports `service: <name>: access denied; run CliFExp as administrator` (or the policy the PO picks in adr/0025 §Open questions 3).
- [ ] Unit tests for the state mapping and error mapping; the Windows CI target builds and runs them.
- [ ] Real check on a Windows machine with a harmless service, carried to T062 if no machine is available.

## Implementation Steps
- [ ] SCM wrapper and state/error mapping
- [ ] Wire into the platform `services` module behind `cfg(windows)`
- [ ] Tests, Windows build, manual check or T062 entry

## Session Notes & Progress Ledger
_No sessions yet._
