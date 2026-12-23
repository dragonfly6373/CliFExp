# ADR 0018: Product identity, licensing, distribution channels and config/data paths

- **Status:** Accepted
- **Date:** 2026-12-18
- **Amends:** adr/0012 (directory resolution). It complements adr/0011 (static binaries).
- **Source:** PO decisions Q1, Q3, Q5 (2026-12-18)

## Decision
1. **Name (Q1):** `clifexp` is the binary, the crate prefix and the repository slug. The workspace crates are `clifexp` (bin), `clifexp-platform`,
   `clifexp-engine`, `clifexp-render`, and `clifexp-remote` (v2.5). T001 checks that these names are free on crates.io.
2. **License (Q3):** `MIT OR Apache-2.0`. The files `LICENSE-MIT` and `LICENSE-APACHE` go at the repo root, and every crate sets `license = "MIT OR Apache-2.0"` (T002).
   `cargo deny` keeps the dependency allowlist compatible. libgit2's "GPL-2.0 WITH GCC-exception-2.0" (linking exception) gets an
   explicit exception entry for `libgit2-sys` only.
3. **Config/data/cache paths (Q1):** the PO's exact paths are used:
   - Linux: `~/.config/clifexp/config.toml`
   - macOS: `~/Library/Application Support/clifexp/config.toml`
   - Windows: `%APPDATA%\clifexp\config.toml`

   `directories::ProjectDirs::from("", "", "clifexp")` would give `%APPDATA%\clifexp\config\config.toml` on Windows, which doesn't match.
   So paths are built as `BaseDirs::config_dir().join("clifexp")`. That is identical to ProjectDirs on Linux and macOS and matches the PO's path on Windows.
   Data goes to `BaseDirs::data_dir()/clifexp` and cache to `BaseDirs::cache_dir()/clifexp` (`%LOCALAPPDATA%\clifexp` on Windows). `$CLIFEXP_CONFIG` still overrides the config path.
4. **Distribution (Q5):**
   - **Primary:** GitHub Releases, automated by GitHub Actions with `cargo-dist`, or a custom matrix workflow if cargo-dist can't meet the
     static-link verification. Static archives plus SHA256 checksums for the 6 targets (`x86_64`/`aarch64` × linux-musl, apple-darwin, pc-windows-msvc).
   - **crates.io:** publish automatically on tagged releases, all workspace crates in dependency order (`cargo publish --workspace`), so that `cargo install clifexp` works.
   - **Post-v1.0:** a Homebrew tap, a Scoop bucket and Winget manifests (task T095).
   - Pushing a tag or publishing remains an explicit user-approved action each time.

## Consequences
- Library crates published only as implementation details get a README note: "internal crate, no semver guarantees until 1.0 of the API".
- T001, T002, T003, T016, T063 and T064 are updated. T095 is added to v1.5.
