# [T112] SFTP backend (russh + russh-sftp)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T112-remote-sftp-backend
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 12: Remote Extension)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/russh, docs.rs/russh-sftp, docs.rs/russh-keys
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/architecture.md, project-info/specs/command-language.md; project-info/adr/0015-vfs-abstraction-for-remote-fs.md, project-info/adr/0016-remote-extension-scope-and-runtime.md
- **Depends on:** T111
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `VirtualFs` for SFTP (FR-6.1 priority 1).
- Auth order: ssh-agent → identities from `~/.ssh/config` or the defaults (`id_ed25519`, `id_rsa`, with a passphrase prompt) → password prompt.
- Host-key verification against `known_hosts`: prompt with the fingerprint for unknown hosts and append on accept; refuse on mismatch.
- Read-write for ls/cd/cp/mv/rm/mkdir.

## Acceptance Criteria
- [ ] Passes the T029 `VirtualFs` conformance suite against a containerized OpenSSH server in CI (Linux), including key, agent and password auth paths
- [ ] A changed host key is refused. An unknown host prompts and is written to known_hosts only on `y`
- [ ] Works against Windows OpenSSH Server (manual check recorded)
- [ ] Listing 10k remote entries streams without blocking input (latency HUD p99 < 16 ms)

## Implementation Steps
- [ ] Backend implementation
- [ ] CI service container
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
