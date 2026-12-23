# ADR 0015: Route filesystem access through a `Vfs` trait so v2.0 remote backends are additive

- **Status:** Accepted
- **Date:** 2026-12-18
- **Relates to:** adr/0003 (concurrency), adr/0005 (engine), adr/0011 (static dependencies). Revisit 0003/0011 when remote backends are chosen (T110).

## Context
The updated BRD draft (input/BRD.md, §7) reserves "Remote filesystem mounting (SSH/SFTP/FTP/SMB)" for **v2.0**. This was adopted on
top of BRD v2.0, and it reverses the earlier non-goal in specs/product-scope.md §4. If v1.0 builtins, the directory loader and the
previews call `std::fs` directly, adding remote backends later means rewriting every builtin.

## Decision
- `clifexp-platform` defines `trait Vfs: Send + Sync`, with the operations the app needs: `read_dir`, `metadata`,
  `symlink_metadata`, `open_read` (returning `Box<dyn Read + Seek + Send>`), `create_write`, `rename`, `copy_file`,
  `remove_file`, `remove_dir`, `create_dir`, `set_times`, `canonicalize`, plus a `capabilities()` flags set (`TRASH`,
  `HIDDEN_ATTR`, `SYMLINKS`, `PERMS`, `GIT`, `SEEK`).
- Paths become `VPath { backend: BackendId, path: PathBuf }`. v1.0 has a single `LocalFs` backend and `BackendId::Local`. URI forms such as
  `sftp://host/path` are parsed only in v2.0.
- In v1.0, the engine builtins, the directory loader, previews and document loading use **only** `ExecContext.vfs`.
  Capability-gated features fall back gracefully: no `TRASH` → the permanent-delete prompt, no `GIT` → no badges.
- Exceptions that stay local-only (they are documented, and remote files are downloaded to a temp file first in v2.0): image decoding,
  `pdf-extract`, `git2`, archive extraction.
- Cross-backend `cp`/`mv` is implemented generically as stream copy plus delete. Same-backend operations use the backend's native rename/copy.

## Alternatives
- Keep `std::fs` and refactor in v2.0: cheaper now, but it touches every builtin later and risks regressions in undo/journal semantics.
- Adopt `opendal`: broad backend support (including SFTP/FTP), but it is async-first (tokio) and heavy for the local hot path (NFR-2). We'll re-evaluate it as a
  v2.0 *remote* backend behind our trait (T110).

## Consequences
- The local hot path must not regress. `bench_list_10k` (T023/T060) guards it: a `LocalFs` method call is a thin static-dispatch-friendly wrapper.
- New v1.0 task T029. v2.0 gains Phase 12 (T110–T114). Remote backends will likely need a network/async decision that may supersede adr/0003 and adr/0011.
