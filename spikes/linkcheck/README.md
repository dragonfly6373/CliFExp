# linkcheck: static-linking spike (T005)

A throwaway binary that calls one real API from every C-risky dependency (git2, syntect, image, ratatui-image,
pdf-extract, arboard, trash, crossterm) with the feature set of adr/0019. It's a standalone package (its own
`[workspace]` and `Cargo.lock`), excluded from the product workspace, so its dependencies never reach the product graph.

The results and decisions are in `.project-info/adr/0019-static-link-spike-results.md`. The release pipeline (T063)
reuses `check-static.sh` and this toolchain. Delete this directory when T063 has promoted the script.

## Reproduce

Needs the pinned toolchain (`rust-toolchain.toml`), `cargo-zigbuild` 0.25 + zig 0.15.2 for musl, and `cargo-xwin` 0.25
for Windows. The xwin cache (~1.2 GB) can live anywhere: `XWIN_CACHE_DIR`. Setting `XWIN_ACCEPT_LICENSE=1` accepts
Microsoft's CRT/SDK license.

```sh
cd spikes/linkcheck
cargo zigbuild --release --target x86_64-unknown-linux-musl
cargo zigbuild --release --target aarch64-unknown-linux-musl
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
  cargo xwin build --release --target x86_64-pc-windows-msvc
CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
  cargo xwin build --release --target aarch64-pc-windows-msvc
./check-static.sh target/*-linux-musl/release/linkcheck target/*-windows-msvc/release/linkcheck.exe
```

Run a binary to check that every API works: `linkcheck` prints one `ok`/`FAIL` line per crate.
`linkcheck --trash <file>` also moves `<file>` to the OS trash. The clipboard is only read, and only sizes are printed.
