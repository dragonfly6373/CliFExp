# [T111] Remote connection UX: `:connect` with SSH config aliases, URIs, `:remotes`, masked CLI-bar prompt

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T111-remote-connect-ux
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 12: Remote Extension)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/url, docs.rs/ssh2-config, docs.rs/zeroize
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/architecture.md, project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md, project-info/specs/configuration.md; project-info/adr/0015-vfs-abstraction-for-remote-fs.md, project-info/adr/0016-remote-extension-scope-and-runtime.md
- **Depends on:** T110
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the backend-neutral parts of FR-6.2:
- `:connect <ssh-alias|sftp://…|s3://…|named-endpoint>` with `~/.ssh/config` alias resolution (HostName, User, Port, IdentityFile);
- `:disconnect`, `:remotes`;
- URI operands in the expansion pass, and `VfsRegistry` lifecycle (named connections, offline marking, reconnect with backoff);
- the **masked password/passphrase prompt in the bottom CLI bar** (a CliMode::Secret with zeroized buffer);
- remote markers in the tab bar, status line and explorer header (`[sftp:prod-web]`).

## Acceptance Criteria
- [ ] update() tests: connect → cd → disconnect, offline marking and reconnect
- [ ] `:connect prod-web` resolves a fixture `ssh_config` correctly (alias, port, user, identity)
- [ ] Secret-mode input renders as `•` and isn't added to history. The buffer is zeroized (test), and secrets never appear in the journal or `:messages`
- [ ] Cross-backend `cp local → remote` uses the generic stream copy with progress (MemFs↔MemFs test)

## Implementation Steps
- [ ] URI parsing and registry
- [ ] Secret CLI mode
- [ ] Commands and markers
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
