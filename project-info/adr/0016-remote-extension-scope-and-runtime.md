# ADR 0016: Remote Extension (v2.5): SFTP + S3 only, `VirtualFs` naming, contained async runtime, remote safety rules

- **Status:** Accepted
- **Date:** 2026-12-18
- **Amends:** adr/0015 (release target, protocol set, trait name). It narrows adr/0003 for remote backends only.
- **Source:** PO decisions Q6/Q7 of 2026-12-18, BRD v2.1 §4.6

## Context
adr/0015 placed remote filesystems in v2.0 with SFTP/FTP/SMB candidates and named the trait `Vfs`. The product owner has since decided
(BRD v2.1 §4.6):

- remote support is a separate **v2.5 Remote Extension**;
- protocols are **SFTP** (priority 1, `russh`/`russh-sftp`) and **S3-compatible storage** (priority 2), with FTP/FTPS/SMB/WebDAV excluded;
- auth is SSH agent/keys/`~/.ssh/config` aliases, with a masked password/passphrase prompt in the CLI bar;
- core operations are read-write, and previews are read-only through a temp cache;
- remote `rm` always confirms, and `:undo` is blocked for remote mutations.

`russh` is built on tokio, which conflicts with the tokio-free stance of adr/0003.

## Decision
1. **Naming:** the trait is `VirtualFs`, matching BRD v2.1 FR-6.5. The supporting types keep their names (`VPath`, `VfsCaps`, `VfsRegistry`).
2. **Release:** remote backends ship in v2.5 (plans/v2.5-remote-extension.md, Phase 12). v1.0 keeps only the boundary (T029). No
   remote crate may be a dependency of the default build before v2.5.
3. **Crate isolation:** remote backends live in a new crate `clifexp-remote`, enabled by the cargo feature `remote`. The local crates never depend on it.
4. **Runtime:** `clifexp-remote` owns one **contained multi-thread tokio runtime**, created lazily on the first `:connect`. The sync `VirtualFs`
   methods called from the std worker pool bridge into it with `Handle::block_on` (never from the main/UI thread). The local engine
   and the UI loop stay tokio-free (adr/0003 still holds for them).
5. **SFTP:** `russh` + `russh-sftp`, with host-key verification against `known_hosts` (prompt on unknown, refuse on mismatch). Auth order:
   agent → identities from `~/.ssh/config`/defaults → masked CLI-bar prompt. `:connect <alias>` resolves `HostName/User/Port/IdentityFile`
   from `~/.ssh/config` (the `ssh2-config` crate or an equivalent parser, chosen in T110).
6. **S3:** prefix-as-directory semantics. `mkdir` creates a zero-byte `prefix/` marker. `mv` is copy then delete (not atomic; this is documented).
   `set_times` is unsupported (capability-gated). The client crate is chosen in T110 between `aws-sdk-s3`, `rust-s3` and `object_store`,
   with criteria: rustls only (no OpenSSL, adr/0011), static musl build, binary-size delta, and support for custom endpoints for R2/MinIO.
7. **Safety:** every remote `rm` goes through a confirmation prompt regardless of `-f`. Remote mutations are journaled with
   `undoable = false`, and `:undo` reports `cannot undo remote operation`. Secrets are never written to disk, history, the journal or logs.
8. **Previews:** remote files are streamed into a size-bounded temp cache (`<cache_dir>/remote/`, LRU, 1 GB default, purged on exit),
   then handed to the local-only renderers and decoders.

## Consequences
- Binary size grows only for builds with `remote`. Release artifacts from v2.5 on are built with it (the measured delta is recorded in T110).
- adr/0011's verification must pass for the russh crypto backend (ring or aws-lc-rs) on musl and Windows ARM64. If it fails, a superseding ADR is needed.
- The v2.0 plan no longer contains remote work.
