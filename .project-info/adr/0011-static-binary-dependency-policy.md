# ADR 0011: Dependency policy for single static binaries

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
NFR-4 requires one zero-dependency binary per OS × {x86_64, ARM64}. Some recommended crates pull C libraries
(libgit2, oniguruma, openssl, X11/Wayland).

## Decision
- **git2**: `default-features = false` (no `https`/`ssh`, so no OpenSSL or libssh2), with `vendored-libgit2` statically linked. Read-only use only.
- **syntect**: `default-features = false, features = ["default-fancy"]` (pure-Rust regex, no oniguruma).
- **arboard**: pure-Rust X11 (`x11rb`) plus the `wayland-data-control` feature, so nothing is required at runtime. If no display is present, use the OSC 52 fallback.
- **trash**: uses D-Bus-free freedesktop file operations on Linux (the crate's default implementation). Verify there's no `dbus` C link (T005).
- **image**: only the needed decoders. No `rayon` feature duplication.
- Linux builds target **musl**. Windows uses `-C target-feature=+crt-static`.
- `cargo deny` enforces a license allowlist, bans `openssl-sys`/`onig_sys`, and runs advisories in CI.
- Any new dependency with a `-sys` crate needs a note in its task's Session Notes explaining static linkage.

## Consequences
- Slightly larger binaries (vendored libgit2 adds ~1.5 MB).
- `fancy-regex` is slower than oniguruma for some grammars. We mitigate this with windowed highlighting (specs/previews-and-renderers.md §3).
