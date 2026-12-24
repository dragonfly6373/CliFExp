# [T120] Browser share over HTTPS: file list with click-to-save and live Markdown review

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 13: Peer Share & Sync)
- **Canonical KB Docs:** EvolusKB: `ui-designer` skill for the page and share-card variant. Upstream: docs.rs/axum or docs.rs/hyper, docs.rs/rustls, docs.rs/rcgen, docs.rs/pulldown-cmark (`html` feature), MDN Server-Sent Events and Content-Security-Policy
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/configuration.md, project-info/specs/filesystem-platform.md; project-info/adr/0024-peer-share-and-sync-over-ssh.md (§8), project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T116 (passcode, session lifecycle), T117 (share card and `:share`)
- **Status:** Backlog (provisional: adr/0024 accepted 2026-12-24; re-assess scope before activation)
- **Touches:** `crates/clifexp-remote/**`, `crates/clifexp-core/src/**`, `crates/clifexp/src/ui/**`, `crates/clifexp-tui/src/ui/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `:share --browser [paths…]` (adr/0024 §8): a read-only HTTPS share for any browser.
- **Server:** a per-install self-signed certificate (`rcgen`, `rustls`); login with the 6-digit code, then a session cookie for one browser.
- **Page:** plain HTML listing the shared folders and files, where a click saves the file.
- **Live Markdown view:** rendered server-side with raw HTML escaped, updated through server-sent events when the file changes.
- **Lifecycle:** the browser-share rules of §8.

## Acceptance Criteria
- [ ] The certificate is created once and stored next to the host key. The share card shows the URL, the code and the certificate's SHA-256 fingerprint and words.
- [ ] Without the session cookie, every request gets the login page and no file content. A second browser cannot log in once one has. 3 wrong codes end the share (tests).
- [ ] Every response carries `Content-Security-Policy: default-src 'self'`, and no page uses inline script. The cookie is `HttpOnly; Secure; SameSite=Strict` (tests on headers).
- [ ] Downloads use `Content-Disposition: attachment` with a correctly encoded file name (non-ASCII test). Path containment matches T115: no traversal, no symlink escape.
- [ ] Markdown view:
  - `<script>` and other raw HTML in the source are escaped;
  - relative images inside the share load, and remote images don't;
  - editing the file on the sharer's side updates the open page within 2 s, keeping its scroll position.
- [ ] Lifecycle tests (fake clock) for each close trigger: cancel, expiry before login, 10 min idle with no live view, 3 wrong codes, and end of download for a one-file share.
- [ ] Manual check in Firefox, Chrome and Safari (or Edge on Windows): accept the certificate warning, log in, save a file, open a live Markdown view.
- [ ] A fuzz target for request routing runs 10 minutes without a crash. Binary-size delta recorded.

## Implementation Steps
- [ ] Certificate store; HTTPS listener on the contained runtime with the T115 bind rules
- [ ] Login page, cookie session, routing (list, download, view, events, static script)
- [ ] Markdown to HTML (escaped raw HTML), SSE change stream (mtime and size polled every second)
- [ ] Share-card variant in both frontends; `:share --browser` parsing
- [ ] Tests, fuzz target, browser checks

## Session Notes & Progress Ledger
_No sessions yet._
