# [T115] Peer share server: one-shot SSH/SFTP session with host key and contained root

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 13: Peer Share & Sync)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/russh (server, `examples/sftp_server.rs`), docs.rs/russh-sftp (`server::Handler`, `server::run`), docs.rs/blake3
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/architecture.md, project-info/specs/product-scope.md, project-info/specs/configuration.md; project-info/adr/0024-peer-share-and-sync-over-ssh.md, project-info/adr/0016-remote-extension-scope-and-runtime.md, project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T112 (russh stack and runtime bridge)
- **Status:** Backlog (provisional: adr/0024 accepted 2026-12-24; re-assess scope before activation)
- **Touches:** `crates/clifexp-remote/**`, `crates/clifexp-core/src/state/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add the server side of a peer share to `clifexp-remote` (adr/0024 §1, §2, §4, §5). It covers:
- the per-install Ed25519 host key;
- a russh server bound to LAN addresses with the `russh-sftp` handler over a virtual root of the shared paths;
- the one-shot lifecycle `Listening → Authenticated → Transferring → Closed`.

Core state models the session, and effects start and stop it. Authentication is a pluggable hook here; T116 supplies the passcode and key checks.

## Acceptance Criteria
- [ ] Specs amended per adr/0024: product-scope FR-6.6, filesystem-platform §10, configuration `[peer]`, architecture.
- [ ] The host key is created once with user-only permissions (0600 on Unix, owner-only ACL on Windows) and reused afterwards. Its SHA256 fingerprint is shown.
- [ ] By default the listener binds only to private-network addresses. `--bind` and `--port` override this. A test checks that a public address is not bound unless requested.
- [ ] After the first successful login the listener closes, and a second client is refused.
- [ ] The session closes on each trigger: job complete, cancel, expiry before login (default 5 min), 60 s idle after login, 3 auth failures. There is one test per trigger (fake clock).
- [ ] A connection dropped mid-transfer closes the session at once and deletes the receiver's partial temporary files (adr/0024 §4.5, test).
- [ ] Containment tests:
  - `..`, absolute paths, symlinks leaving the root and Windows device names are refused;
  - a `send` share refuses every write;
  - writes in `receive` mode go to a temporary name, are checked with BLAKE3 and then renamed into place.
- [ ] The SFTP request handler has a fuzz target (cargo-fuzz) that runs 10 minutes without a crash.
- [ ] The binary-size delta of the server side is recorded. The adr/0011 static build passes with `--features remote`.

## Implementation Steps
- [ ] Amend the specs; add `[peer]` config (port, code_length, expiry, idle timeout, bind policy)
- [ ] Host key store and fingerprint formatting (SHA256 and short word list)
- [ ] Listener and session state machine on the contained runtime; core `PeerShare` state, effects and events
- [ ] Virtual-root SFTP handler (read-only and receive modes) with containment checks
- [ ] Tests, fuzz target, size measurement

## Session Notes & Progress Ledger
_No sessions yet._
