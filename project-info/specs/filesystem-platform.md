# Spec: Filesystem & Platform Abstraction

- **Status:** Living
- **Crate:** `clifexp-platform`
- **ADRs:** 0007 (delete safety), 0011 (dependency policy), 0015 + 0016 (VirtualFs, remote)

## 1. Supported Platforms

| OS | Targets | Notes |
|---|---|---|
| Linux | `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` | Static musl binaries |
| macOS | `x86_64-apple-darwin`, `aarch64-apple-darwin` | Only system frameworks are linked (dynamic by nature, but nothing to install) |
| Windows 10/11 | `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | `+crt-static` |

## 2. Path Normalization (FR-2.2)

`normalize_user_path(input: &str, cwd: &Path, home: &Path) -> PathBuf`:

1. Expand a leading `~`.
2. On Windows, accept `/` and `\` interchangeably and emit `\`. On Unix, `\` is **not** a separator: it was already handled
   as an escape by the lexer.
3. Windows drive forms: `C:\x`, `C:/x`, `c:x` (drive-relative → resolved against that drive's cwd, which is the drive
   root in v1.0), `\\server\share\…` (UNC), and `\\?\` verbatim prefixes. Display uses the friendly form (via the `dunce`
   crate), never `\\?\`.
4. Unix-style absolute paths on Windows: `/c/Users` and `/mnt/c/Users` map to `C:\Users`. A bare `/` means the current drive root.
5. Lexical cleanup of `.` and `..` without resolving symlinks (`cd ..` from a symlinked dir goes to the logical parent, as in bash `cd -L`).
6. Relative paths are joined to `cwd`.

Display (`display_path`) replaces the home prefix with `~`, uses the native separator and shortens the middle with `…`
when the path is longer than the width (keeping the first and last two components).

## 3. Hidden Files (FR-2.2)

`is_hidden(entry)`:
- Unix: the name starts with `.`.
- macOS: the above **or** the `UF_HIDDEN` flag (via `st_flags`).
- Windows: the name starts with `.` **or** `FILE_ATTRIBUTE_HIDDEN` is set (read through `std::os::windows::fs::MetadataExt::file_attributes`).

On create (`touch`, `mkdir`, and the `cp`/`mv` destination) on Windows: if the final name starts with `.`, set
`FILE_ATTRIBUTE_HIDDEN` via `SetFileAttributesW` (`windows-sys`). Explicit flag `--no-hide` (hidden option) skips this.

## 4. Metadata Display (FR-1.1)

| Field | Unix | Windows |
|---|---|---|
| Permissions | `drwxr-xr-x` from mode bits, plus `l` for symlinks | Synthesized: `d`/`-`, then `r` always, `w` unless READONLY, `x` if the extension is in `PATHEXT`. Attributes `H S A R` shown in the preview pane |
| Size | Bytes. Human form `1.2K 34M 5.0G` (1024 base, one decimal under 10) | same |
| Modified | Local time `YYYY-MM-DD HH:MM`; `-` if unavailable | same |
| Symlink | `lstat` for the entry, `stat` for the target type | Junctions and symlinks are both shown as links |

Listing: `std::fs::read_dir` + `DirEntry::metadata` (avoids a second stat on Windows). On Unix, `file_type()` comes from
`d_type`, and full metadata is fetched in parallel on scoped threads only when the directory has more than 1,000 entries
(`PARALLEL_THRESHOLD`; one worker per 500 entries, at most the core count and 8; measured in T060, quality-and-nfr.md §1).
Entries that can't be read (permission errors) are still listed, with `?` fields.

## 5. Trash (adr/0007)

- The `trash` crate does `delete` / `delete_all` on all three OSes.
- `os_limited::list` / `restore_all` (Linux freedesktop, Windows) are used by `:undo` in v1.5.
- On macOS, restore is implemented by moving back from the path that `trash` returns, or is marked not-undoable if unknown.
- If trashing fails (no trash dir on a headless Linux or in a minimal container, a read-only mount boundary, a network drive on Windows), apply `general.trash_fallback` (adr/0017): `prompt` (default: `Trash unavailable on this filesystem. Permanently delete <file>? [y/N]`), `permanent`, or `error`.
- `rm -f` never tries the trash. It deletes permanently with no prompt (adr/0017).
- The trash is reached only through `clifexp_platform::trash::TrashBackend` (`SystemTrash` = `trash` crate, `NoTrash`; tests use fakes),
  and only on backends with `VfsCaps::TRASH` (T036, command-language.md §4 "Remove builtin").

## 6. Clipboard (v1.5, FR-5.3)

- `arboard` for text and images (RGBA from the `image` crate). On Linux with Wayland, the `wayland-data-control` feature is used.
- Fallback when no display server exists (SSH): emit **OSC 52** for text (`ESC ] 52 ; c ; <base64> BEL`), wrapped in
  tmux passthrough when `$TMUX` is set. Payloads over 100 KB are refused with a message.

## 7. Config & Data Locations

Paths are fixed by the PO (Q1) and built as `directories::BaseDirs::{config_dir, data_dir, cache_dir}().join("clifexp")` (adr/0018; `ProjectDirs` would add an extra `config\` level on Windows):

| | Linux | macOS | Windows |
|---|---|---|---|
| config | `$XDG_CONFIG_HOME/clifexp/config.toml` (default `~/.config/clifexp/config.toml`) | `~/Library/Application Support/clifexp/config.toml` | `%APPDATA%\clifexp\config.toml` |
| data (history, bookmarks) | `~/.local/share/clifexp/` | `~/Library/Application Support/clifexp/` | `%APPDATA%\clifexp\` |
| cache (remote previews) | `~/.cache/clifexp/` | `~/Library/Caches/clifexp/` | `%LOCALAPPDATA%\clifexp\` |

`$CLIFEXP_CONFIG` overrides the config path.

## 8. Cross-Device & Special Files

- `mv` across devices (`ErrorKind::CrossesDevices` / EXDEV / `ERROR_NOT_SAME_DEVICE`) never changes the destination before the copy is verified (T133):
  1. The rules of a same-device rename apply first, with nothing touched on failure: a directory onto a non-empty directory fails with `directory not empty`; a directory onto a non-directory (a file or a symlink) fails with `not a directory`. The `-n`/`-i`/`-f` handling before this point is unchanged.
  2. The source is copied to a new, uniquely named temporary sibling (`.clifexp-tmp-<pid>-<n>`, short and independent of the source name so that names of up to 255 bytes still work) in the target's parent folder. The name is reserved with an exclusive create, so a path the command did not create is never reused, overwritten or deleted.
  3. After the copy is verified (no copy error, not cancelled, size match), the temporary copy is renamed over the target: a file replaces a file or a symlink itself (the link is never followed); a directory replaces an empty directory. Where a rename onto an existing directory is refused (Windows), the empty directory is removed first and recreated, with its permissions, if the rename then fails.
  4. The source is deleted only after that final rename succeeded.
  5. On any failure only the temporary copy is removed; source and destination stay as they were and the error is reported. If the temporary copy cannot be removed, the message names its path. The temporary path never appears in the journal (`FsOp::Move` records source and target), in `-v` output or in the normal messages.
- FIFOs, sockets and devices are listed but never read for preview, and `cp` skips them with a warning.
- Case-only rename on case-insensitive filesystems (`mv a.txt A.txt`) is done via a temporary intermediate name.

## 9. VirtualFs Boundary (adr/0015, adr/0016)

Everything in §2–§8 is implemented by, or alongside, the `LocalFs` backend. Path normalization (§2) applies to local paths only. Remote URIs (v2.5)
are parsed by the backend registry before normalization, and remote paths are always `/`-separated. Hidden detection for remote entries uses the
dot rule only. Remote trash doesn't exist, so a remote `rm` always prompts (FR-6.4).

## 10. Remote Extension (v2.5, FR-6.1–6.4, adr/0016)

| Topic | SFTP (priority 1) | S3-compatible (priority 2) |
|---|---|---|
| Crates | `russh` + `russh-sftp` | Chosen in T110 (`aws-sdk-s3` / `rust-s3` / `object_store`), rustls only |
| Addressing | `:connect prod-web` (an `~/.ssh/config` Host alias), `:connect sftp://user@host[:port]/path` | `:connect s3://bucket/prefix`, or a named remote from `[remotes.<name>]` with `type = "s3"` (`:connect r2-assets`, `:connect local-minio`) for R2, MinIO and Backblaze B2 |
| Auth | ssh-agent → `IdentityFile`/default keys (`id_ed25519`, `id_rsa`) → masked password/passphrase prompt in the **CLI bar** | AWS standard chain (Q8): `AWS_ACCESS_KEY_ID`/`AWS_SECRET_ACCESS_KEY`/`AWS_SESSION_TOKEN`/`AWS_REGION`, `~/.aws/credentials`, `~/.aws/config` incl. SSO and assumed roles. A named remote may set `credential_profile`. Keys are never stored by the app |
| Trust | `known_hosts` check: prompt with the fingerprint for unknown hosts, refuse on mismatch | TLS via rustls with webpki roots |
| Directories | Real | Prefix-as-directory. `mkdir` writes a `prefix/` marker |
| `mv` | Native rename | Copy then delete (not atomic, warns on partial failure) |
| Capabilities | SYMLINKS, PERMS, SEEK | SEEK (ranged GET). No PERMS, SYMLINKS or set_times |

Rules shared by both backends:

- **Operations:** read-write for `ls`, `cd`, `cp` (download, upload, remote↔remote via stream), `mv`, `rm`, `mkdir`. Builtins not listed (`touch`, `dd`, `du`, `find`, `grep`, archives) work if the capabilities allow it, otherwise they error with `<cmd>: not supported on <backend>`. T114 finalizes the list.
- **Safety:** remote `rm` always asks for confirmation (even with `-f`). Remote ops are journaled with `undoable = false`, and `:undo` gives `cannot undo remote operation`.
- **Previews:** read-only. The remote file is streamed into the temp cache (`<cache_dir>/remote/`, LRU, `cache.remote_max_bytes` default 1 GB, purged on exit), then opened by the normal renderers or image modal. The tab title shows `[sftp:prod-web] path`.
- **Secrets:** never written to disk, history, the journal, logs or `:messages`. The prompt input is masked and zeroized after use.
- **Connections:** named, listed by `:remotes`, closed by `:disconnect [name]`. A dropped connection marks its views `[offline]` and reconnects on the next access with backoff.
- **Performance:** no NFR-2 listing guarantee for remote dirs (listings stream in pages with a spinner), but the input latency budget (< 16 ms) still applies.
- **Excluded:** FTP/FTPS, SMB, WebDAV.
