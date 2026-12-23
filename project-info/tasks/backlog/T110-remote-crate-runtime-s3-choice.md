# [T110] Remote crate setup, runtime bridge and S3 client selection (spike + ADR)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T110-remote-crate-runtime-s3-choice
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 12: Remote Extension)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/russh, docs.rs/russh-sftp, docs.rs/aws-sdk-s3, docs.rs/rust-s3, docs.rs/object_store, docs.rs/ssh2-config
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/architecture.md, project-info/specs/command-language.md, project-info/specs/product-scope.md; project-info/adr/0015-vfs-abstraction-for-remote-fs.md, project-info/adr/0016-remote-extension-scope-and-runtime.md, project-info/adr/0003-concurrency-std-threads-channels.md, project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T109, T029
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Create the `clifexp-remote` crate behind the cargo feature `remote` with the contained tokio runtime and the `block_on` bridge (adr/0016).
Evaluate the S3 clients against the Q8 requirements: the full AWS standard chain incl. SSO and assumed roles from `~/.aws/config`, named `[remotes.<name>]` with a custom `endpoint` and `credential_profile` for R2/MinIO/B2, rustls-only, static musl/Windows ARM64, and binary size.
Also evaluate the russh crypto backend. Write a new ADR with the S3 client and crypto decisions.

## Acceptance Criteria
- [ ] A prototype lists an SFTP dir and an S3 prefix from a musl static build with `--features remote`. adr/0011 verification passes
- [ ] Measured binary-size delta for `remote` is recorded. The default build has no tokio in `cargo tree`
- [ ] The bridge never runs on the UI thread (debug assertion plus test)
- [ ] The chosen S3 client resolves credentials from env, `~/.aws/credentials`, an SSO profile and an assume-role profile (prototype evidence)
- [ ] The new ADR is written

## Implementation Steps
- [ ] Scaffold the crate, feature flag and runtime bridge
- [ ] Prototype the candidates
- [ ] Write the ADR and update the specs

## Session Notes & Progress Ledger
_No sessions yet._
