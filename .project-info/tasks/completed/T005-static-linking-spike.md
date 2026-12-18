# [T005] Static-linking spike for risky dependencies on musl and Windows

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T005-static-linking-spike
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/git2, docs.rs/syntect, docs.rs/trash, docs.rs/arboard, docs.rs/ratatui-image, docs.rs/pdf-extract
- **Local Specs & ADRs:** .project-info/specs/quality-and-nfr.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0011-static-binary-dependency-policy.md, .project-info/adr/0019-static-link-spike-results.md (written by this task)
- **Depends on:** T002
- **Status:** Completed (approved by user 2026-12-18)

## Objective
De-risk NFR-4 early. Build a throwaway binary (`spikes/linkcheck`, not part of the workspace default members) that links
git2 (vendored, no default features), syntect (default-fancy), trash, arboard, image, ratatui-image and pdf-extract. Build it for
`x86_64-unknown-linux-musl`, plus Windows MSVC `+crt-static` when available, and verify that no dynamic library outside the OS is required.

## Acceptance Criteria
- [x] musl build succeeds; `ldd` reports "not a dynamic executable" (or `file` shows statically linked)
- [x] No `dbus`/`libX11`/`libssl` runtime link is present (`trash` and `arboard` verified as pure Rust on Linux)
- [x] Windows `+crt-static` build verified via CI or a Windows machine; `dumpbin /dependents` lists only system DLLs (verified by cross-building with cargo-xwin and reading imports with `llvm-readobj --coff-imports`, per the user's choice; not run on a Windows machine)
- [x] Binary size of the spike is recorded
- [x] If any crate fails the policy, a superseding ADR is written with the replacement (for example `gix` instead of `git2`)

## Implementation Steps
- [x] Create spikes/linkcheck that calls one API from each crate
- [x] Build musl via `cargo zigbuild` or `cross`; inspect it
- [x] Run a Windows build in CI (temporary job) or ask the user for a Windows box (user chose local cargo-xwin cross-builds)
- [x] Write the findings in Session Notes; update adr/0011 via a new ADR if needed

## Session Notes & Progress Ledger
### 2026-12-18 (Session 1)
- **Setup:** user approved T004 (retired in `3a96213` on the T004 branch) and chose zig + cargo-zigbuild for musl and local cargo-xwin for Windows.
  Tools: cargo-zigbuild 0.25.0 and cargo-xwin 0.25.0 (`cargo install --locked`), zig 0.15.2 from the `ziglang` wheel installed in
  `target/toolchains/ziglang` (381 MB), xwin cache in `target/toolchains/xwin` (1.2 GB, `XWIN_ACCEPT_LICENSE=1`). Both live under the gitignored
  `target/` because `/home` is 99% full. rustup std added for `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc` (not added to `rust-toolchain.toml`).
- **Verified** (spike = `spikes/linkcheck`, release profile identical to the product's: fat LTO, cgu 1, strip, unwind):
  - `cargo zigbuild --release --target {x86_64,aarch64}-unknown-linux-musl`: `file` → "statically linked", `ldd` → "not a dynamic executable",
    `readelf -d` → "There is no dynamic section", no `PT_INTERP`. The x86_64 binary runs natively, aarch64 under `qemu-aarch64-static`. Every check `ok`:
    git2 (libgit2 1.9.8, https=false ssh=false, repo status read), syntect (75 syntaxes, fancy-regex), image (png/jpg/gif/webp/bmp fixtures),
    ratatui-image (halfblocks/sixel/kitty/iTerm2 encoded and rendered into a Buffer), pdf-extract (3 pages of `sample.pdf`),
    arboard (clipboard opened and read on this Wayland/X11 desktop: pure Rust x11rb/wayland-client, no libX11/libwayland),
    trash (`--trash` moved a probe file to `/tmp/.Trash-1000/` via freedesktop, no D-Bus; the probe was deleted afterwards).
  - `cargo xwin build --release --target {x86_64,aarch64}-pc-windows-msvc` with `-C target-feature=+crt-static`: `llvm-readobj --coff-imports` lists only
    advapi32, api-ms-win-core-synch-l1-2-0, bcrypt, bcryptprimitives, combase, kernel32, ntdll, ole32, oleaut32, secur32, shell32, user32, ws2_32.
    No vcruntime/ucrtbase/msvcp/api-ms-win-crt. Not executed (no Windows machine or wine).
  - `spikes/linkcheck/check-static.sh` on all 4 artifacts → ok. Negative control: the glibc debug build → FAIL (libgcc_s, libm, libc).
  - Sizes (bytes): x86_64-musl 7,339,264 (7.0 MiB); aarch64-musl 6,599,480 (6.3 MiB); x86_64-windows 7,165,952 (6.8 MiB); aarch64-windows 6,331,904 (6.0 MiB).
  - `cargo deny check` on the spike graph (root `deny.toml`, after the changes below): advisories, bans and sources ok. Before the change, licenses
    failed only on BSL-1.0 (clipboard-win, error-code). `cargo clippy --all-targets -- -D warnings` and `cargo fmt` clean on the spike.
  - Main workspace after the `exclude`/`deny.toml` changes: `cargo deny check` ok (2 duplicate warnings, down from 3), `cargo fmt --all --check`,
    `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --all-features --locked` (12 passed),
    `scripts/check-dep-direction.sh` all pass. `cargo metadata` lists only the 4 product crates.
- **Findings (recorded in adr/0019):**
  - `ratatui-image` default features include `chafa-dyn` (dynamic libchafa via pkg-config) and `image/default` (rayon) → must be `default-features = false, features = ["crossterm"]`.
  - `libz-sys` (through libgit2-sys) linked the system `libz.so` in the native glibc build. Musl cross builds were static only because pkg-config refuses
    cross-compiling. Fix: a direct `libz-sys` dependency with `features = ["static"]`. Verified: the glibc build no longer needs libz.so.
  - `trash` 5.4.2 is declared unmaintained (README: final planned release, no security fixes). Kept behind T036's `TrashBackend`, pinned, with a fallback plan.
  - The libgit2-sys exception in `deny.toml` could never match (the crate declares `MIT OR Apache-2.0`); removed, and the libgit2 notice moves to T064.
  - Only `Clipboard::new()` let LTO drop user32 on Windows; the spike now reads text and image so the real clipboard calls are linked. Lesson for T063:
    a link check must call the APIs the product calls.
  - git2 0.21: `Reference::shorthand()` returns `Result`. Cargo 1.100 build-script output is at `target/<triple>/release/build/<pkg>/<hash>/run/stdout`.
  - xwin builds print `LNK4099` warnings (missing CRT .pdb) through the `linker_messages` lint. Harmless, but they would fail a `-D warnings` release job.
- **KB Consulted:** none (no EvolusKB Rust coverage). crates.io index and `cargo info` for versions/features; crate sources in `~/.cargo/registry`
  (arboard, ratatui-image, trash, libz-sys, libgit2-sys Cargo.toml and README/COPYING).
- **Changes:** `spikes/linkcheck/` (Cargo.toml, Cargo.lock, src/main.rs, check-static.sh, README.md); root `Cargo.toml` (`exclude = ["spikes"]`);
  `.gitignore` (`/spikes/*/target/`); `deny.toml` (BSL-1.0 allowed, libgit2-sys exception removed); adr/0019; specs/quality-and-nfr.md §4;
  backlog T027, T036, T045, T046, T063, T064, T077, T093 (adr/0019 reference + one acceptance criterion each).
- **Not done:** macOS (no host). The first remote CI run is still deferred (T003 decision), so nothing here ran in CI.
- **Next:** user reviews T005. After approval: retire it, tick T005 in plans/v1.0-mvp.md, and Phase 0's gate is met locally (CI part deferred). Then T010.
