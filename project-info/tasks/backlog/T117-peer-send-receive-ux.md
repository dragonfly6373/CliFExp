# [T117] Peer send/receive UX: `:share` and `:peer` in desktop and TUI

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 13: Peer Share & Sync)
- **Canonical KB Docs:** EvolusKB: `ui-designer` skill for the share card (Pencil page). Upstream: docs.rs/qrcode (desktop QR code)
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0024-peer-share-and-sync-over-ssh.md
- **Depends on:** T116
- **Status:** Backlog (provisional: adr/0024 accepted 2026-12-24; re-assess scope before activation)
- **Touches:** `crates/clifexp-core/src/**`, `crates/clifexp/src/ui/**`, `crates/clifexp-tui/src/ui/**`, `project-info/ui-design/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Fix the command names and build the user flow for adr/0024 §7.
- **Commands:** `:share [paths…] [--receive <dir>] [--auth …] [--expires …] [--port N] [--bind ADDR]` on the sharing side, and `:peer <share-string|host:port> [--to <dir>]` on the other.
- **Desktop:**
  - The sharer sees a share card: share string with a copy button, QR code, fingerprint words, countdown, progress and Cancel.
  - The Explorer context menu gets "Share…".
- **TUI:** a modal with the same information, without the QR code.
- **Peer side:** progress, a clear `connection lost; ask for a new share` message when the connection drops (no resume, adr/0024 §4.5), and the receiver's collision policy (ask / keep both / overwrite).
- **TUI hosting:** a TUI instance hosts every mode, including `receive` (adr/0024 PO decision 3).

## Acceptance Criteria
- [ ] Pencil design page for the share card and the peer progress view is reviewed by the PO before UI work.
- [ ] command-language §5 and ui-layout specs are updated. Help and the shortcut catalogue list the new commands.
- [ ] `update()` tests: share start → share string shown; cancel stops the server; completion closes the card; an expired share reports `share expired`.
- [ ] Peer download of a 1 GB file between two local instances verifies its BLAKE3 hash. Killing the connection at 50 % closes both sides, removes the partial file and shows the message.
- [ ] Collision policy tests (ask, keep both, overwrite). Received files are journaled as `Create` and `:undo` removes them.
- [ ] Input latency p99 < 16 ms during a 1 GB transfer (latency HUD).
- [ ] Desktop and TUI snapshots of the share card or modal and of peer progress. Manual check: Linux ↔ Windows and Linux ↔ macOS, recorded in T062 or the T119 gate.

## Implementation Steps
- [ ] Design page (Pencil) and PO review
- [ ] Command parsing and core flow
- [ ] Desktop share card (QR) and context-menu entry; TUI modal
- [ ] Peer download/upload with progress, drop handling and collision policy
- [ ] Tests, snapshots, cross-OS manual checks

## Session Notes & Progress Ledger
_No sessions yet._
