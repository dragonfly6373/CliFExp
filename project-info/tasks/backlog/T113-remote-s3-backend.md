# [T113] S3-compatible backend (AWS S3, R2, MinIO, B2)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T113-remote-s3-backend
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 12: Remote Extension)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/architecture.md, project-info/specs/command-language.md, project-info/specs/configuration.md; project-info/adr/0015-vfs-abstraction-for-remote-fs.md, project-info/adr/0016-remote-extension-scope-and-runtime.md
- **Depends on:** T111, T110
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `VirtualFs` for S3-compatible storage (FR-6.1 priority 2) with the client chosen in T110:
- prefix-as-directory listing (delimiter `/`, paginated);
- `mkdir` as a `prefix/` marker;
- `mv` as copy+delete with partial-failure reporting;
- ranged GET for SEEK, and multipart upload for large `cp`;
- capability flags without PERMS/SYMLINKS/set_times;
- named remotes from `[remotes.<name>]` with `type = "s3"`, `bucket`, `endpoint`, `region`, `credential_profile` (`:connect r2-assets`) without touching the global AWS env (Q8).

## Acceptance Criteria
- [ ] Passes the conformance suite (with capability skips) against MinIO in CI
- [ ] A 5 GB upload uses multipart and can be cancelled (no orphaned multipart upload: abort is called)
- [ ] Config tests: `[remotes.<name>]` parsing/validation, unknown `type` error, and a `credential_profile` that overrides the default profile for that connection only
- [ ] A manual check against AWS S3 (incl. an SSO profile), Cloudflare R2 and Backblaze B2 is recorded in notes

## Implementation Steps
- [ ] Backend implementation
- [ ] MinIO CI container
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
