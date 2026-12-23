# ADR 0019: Static-linking spike results: feature pins, build toolchain and license policy

- **Status:** Accepted
- **Date:** 2026-12-18
- **Amends:** adr/0011 (dependency feature sets), adr/0018 §2 (the libgit2-sys `deny.toml` exception)
- **Source:** T005 spike (`spikes/linkcheck`), evidence in the T005 task notes

## Context
adr/0011 set the static-binary policy before any C-risky dependency was linked. T005 built a throwaway binary that calls a real
API from git2, syntect, image, ratatui-image, pdf-extract, arboard, trash and crossterm, built it for the release targets with the
product's release profile, and checked every artifact for dynamic links. All of these crates pass the policy, but only with the
feature pins below. The defaults of two crates would break it.

## Decision
1. **Feature pins.** These are required when each crate enters the workspace (they are the product's dependency settings, not suggestions):
   - `git2 = { version = "0.21", default-features = false, features = ["vendored-libgit2"] }`, as in adr/0011.
   - `libz-sys = { version = "1.1", default-features = false, features = ["libc", "stock-zlib", "static"] }` as a direct dependency
     of the crate that uses git2, even though nothing calls it. **New.** Without `static`, libz-sys links the system `libz.so` whenever
     pkg-config finds one: native glibc builds did, and a native musl host (Alpine) or `PKG_CONFIG_ALLOW_CROSS=1` would. Cross
     builds were static only because pkg-config refuses to cross-compile.
   - `ratatui-image = { version = "12", default-features = false, features = ["crossterm"] }`. **New.** Its defaults enable
     `chafa-dyn` (libchafa via pkg-config, a dynamic C library) and `image/default` (rayon and every codec).
   - `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "gif", "webp", "bmp"] }`, as in adr/0011.
   - `syntect = { version = "5.3", default-features = false, features = ["default-fancy"] }`, as in adr/0011.
   - `arboard = { version = "3.7", default-features = false, features = ["image-data", "wayland-data-control"] }`. `image-data` adds
     only pure Rust codecs (png/bmp on Windows, tiff on macOS) and OS frameworks (GDI, CoreGraphics).
   - `trash = "5.4.2"` with default features (freedesktop, no D-Bus; the `portal` feature would add zbus and stays off).
2. **Build toolchain** for the release pipeline (T063):
   - Linux musl (x86_64 and aarch64): `cargo zigbuild` (cargo-zigbuild 0.25, zig 0.15.2). zig provides the musl C cross-compiler
     that vendored libgit2 and zlib need.
   - Windows MSVC (x86_64 and aarch64): `-C target-feature=+crt-static`, set in `.cargo/config.toml` per MSVC target so that every
     build path gets it. Native windows-latest runners or `cargo xwin` from Linux both work. With xwin, lld-link prints
     `LNK4099` (missing CRT `.pdb` files) through rustc's `linker_messages` lint: harmless, but the release job must not run with
     `-D warnings` on that lint.
   - Verification: `spikes/linkcheck/check-static.sh` (promoted to `scripts/` by T063) checks ELF (no `PT_INTERP`, no `NEEDED`),
     PE (OS DLLs only, no `vcruntime`/`ucrtbase`/`msvcp`/`api-ms-win-crt`) and Mach-O (`/usr/lib` and `/System` only).
3. **License policy (amends adr/0018 §2).**
   - `BSL-1.0` is added to the `deny.toml` allowlist. arboard pulls `clipboard-win` and `error-code` on Windows. Boost is
     permissive, OSI and FSF approved, and needs no attribution in binary distributions.
   - The `libgit2-sys` license exception is removed. The crate declares `MIT OR Apache-2.0`, so cargo-deny can never match it.
     The vendored libgit2 C code is still "GPL-2.0 WITH GCC-exception-2.0": its linking exception allows distributing the
     combined static binary without restriction. T064 ships libgit2's `COPYING` (and zlib's notice) in the third-party licenses.
4. **`trash` is unmaintained.** Its README says 5.4.2 is "the final planned release" with no further bug or security fixes. It
   passes the static policy and works from the static musl binary (freedesktop layout, no D-Bus), so v1.0 keeps it, **behind the
   `TrashBackend` trait T036 already plans**, pinned to `=5.4.2`. No RUSTSEC advisory exists yet (cargo-deny advisories pass). If one
   is published, `unmaintained = "workspace"` fails CI because `trash` is a direct dependency. That failure, or a bug we can't work
   around, triggers the fallback: fork it, or replace it with our own backends (freedesktop spec on Unix, `IFileOperation` on
   Windows, `NSFileManager trashItemAtURL` on macOS). T036 and T077 record which.

## Consequences
- Measured stripped sizes with fat LTO: x86_64-musl 7.0 MiB, aarch64-musl 6.3 MiB, x86_64-windows 6.8 MiB, aarch64-windows 6.0 MiB.
  That leaves room under the 15 MB target (quality-and-nfr §4) for the engine and the renderers.
- Four of the six release targets were built and verified from one Linux host (both musl targets with zig, both MSVC targets with xwin).
  macOS was not built (no macOS host, and remote CI is deferred). By design it links only system frameworks; T063 runs
  `check-static.sh` on the macOS artifacts.
- A permanent `libz-sys` dependency entry exists only to set a feature. It carries a comment so nobody removes it as unused.
- git2 0.21 changed `Reference::shorthand()` to return a `Result`. T027 uses the 0.21 API.
