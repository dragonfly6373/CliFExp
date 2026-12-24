# [T116] Peer auth: one-time passcode, trusted keys, pairing and share strings

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 13: Peer Share & Sync)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/russh (`server::Handler::auth_keyboard_interactive`, `auth_publickey`, partial success), docs.rs/subtle (constant-time compare), docs.rs/getrandom
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/command-language.md, project-info/specs/configuration.md; project-info/adr/0024-peer-share-and-sync-over-ssh.md, project-info/adr/0016-remote-extension-scope-and-runtime.md
- **Depends on:** T115
- **Status:** Backlog (provisional: adr/0024 accepted 2026-12-24; re-assess scope before activation)
- **Touches:** `crates/clifexp-remote/**`, `crates/clifexp-core/src/state/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement adr/0024 §2–§3 on both sides:
- **Auth modes:** `code` (one-time passcode over keyboard-interactive), `key` (client Ed25519 key in `trusted_peers`) and `code+key` (partial success).
- **Share string:** `clifexp://host:port?fp=…&code=…`, parsed by the client, which pins the fingerprint before sending any credential.
- **Manual connections:** the client shows the fingerprint as a short word list for the user to confirm.
- **Pairing:** "Trust this device" exchanges keys after a code-authenticated session.

## Acceptance Criteria
- [ ] Passcodes come from the OS CSPRNG, are valid for one session only and are compared in constant time. 3 failures end the session (test).
- [ ] With a share string, a host-key mismatch is refused before any credential is sent (test with a second host key).
- [ ] A manual `host:port` connection waits for the user to confirm the fingerprint words, and declining aborts.
- [ ] Each mode accepts the right credentials and refuses the wrong ones (6 tests): `code`, `key`, and `code+key` (requires both).
- [ ] Pairing adds the peer's key to `trusted_peers` (name, key, date) on both sides. Revoking a peer removes it, and its next `key` login fails.
- [ ] Secrets audit: passcodes and private keys never reach disk (except the private key store), history, the journal, logs or `:messages` (test greps captured output).
- [ ] Round-trip test of the share-string parser and formatter, plus malformed inputs (missing fp, bad base64, unknown params).

## Implementation Steps
- [ ] Passcode generator and verifier; attempt counter wired into the T115 lifecycle
- [ ] Trusted-peer store (`<config_dir>/peer/trusted_peers`) with add, list and revoke
- [ ] Client connect path: share-string parsing, fingerprint pinning, masked passcode prompt in the CLI bar, word-list confirmation
- [ ] Pairing exchange
- [ ] Tests and secrets audit

## Session Notes & Progress Ledger
_No sessions yet._
