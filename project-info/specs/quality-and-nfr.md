# Spec: Quality, Performance, Testing & Distribution

- **Status:** Living
- **ADRs:** 0011 (static binaries), 0013 (testing strategy), 0019 (static-link spike results)

## 1. Performance Budgets (NFR-2)

| Metric | Budget | How it is measured |
|---|---|---|
| Directory listing → first frame, 10,000 entries | < 50 ms (warm cache), release build | `criterion` bench `bench_list_10k` (read_dir+metadata+sort) plus `bench_render_explorer` (TestBackend 200×60 frame). Sum of p95 values < 50 ms on CI Linux. Measured manually on Windows/macOS before release. |
| Input latency (key → frame flushed) | < 16 ms p99 | Debug-overlay feature `--features perf-hud` logs `key_ts → draw_end` deltas. Scripted 1,000-keystroke replay against a 10k dir. |
| Frame render cost | < 4 ms for 200×60 | criterion |
| Memory with a 10k dir | < 50 MB RSS | Manual check per release |
| Startup to first frame | < 150 ms (excluding graphics protocol query timeout) | `hyperfine`-style manual measurement |

Rules that make the budgets reachable:
- No I/O on the main thread.
- Virtualized lists.
- Debounced previews.
- Cached formatted rows (invalidated on width/sort/filter change).
- Graphics query timeout capped at 200 ms.

## 2. Terminal & OS Compatibility Matrix (NFR-1)

| OS | Terminals that must pass the manual smoke checklist (T062) | Image protocol expected |
|---|---|---|
| Linux | Alacritty, Kitty, GNOME Terminal (VTE), tmux inside Kitty | halfblocks, kitty, sixel(VTE ≥ 0.76 if enabled)/halfblocks, halfblocks |
| macOS | iTerm2, Terminal.app, Kitty, WezTerm | iterm2, halfblocks, kitty, kitty/iterm2 |
| Windows 10/11 | Windows Terminal (PowerShell), Command Prompt / conhost (**required**, adr/0014) | sixel (WT ≥ 1.22), halfblocks (UTF-8 CP) / ascii (legacy CP) |

Smoke checklist: launch, navigate 10k dir, filter, `cp/mv/rm` round-trip, open md/pdf/code tabs, the image modal with n/p,
resize the terminal, kill via panic test flag (`CLIFEXP_TEST_PANIC=1` → panics after the first frame; the terminal must be restored. Debug builds only, T010), quit.

## 3. Test Strategy (adr/0013)

| Layer | Tooling | Scope |
|---|---|---|
| Unit | `cargo test` | Lexer/parser (table-driven, incl. Windows path cases behind `cfg` plus pure functions with an explicit platform enum), path normalization, metadata formatting, badge aggregation, `update()` transitions |
| Property | `proptest` | Lexer round-trip (quote(word) → lex → word), path normalization idempotence |
| FS integration | `tempfile` + `assert_fs` | Every builtin against a temp tree: success, conflict, permission error, cancel |
| UI snapshot | `ratatui::backend::TestBackend` + `insta` | Explorer, tabs, status line, modal frame (halfblocks), doc views at fixed sizes |
| Renderer golden | `insta` | md/html/pdf/code fixtures → StyledDoc debug text |
| Bench | `criterion` | See §1 |
| CI | GitHub Actions matrix ubuntu/macos/windows (latest), stable toolchain: `fmt --check`, `clippy -D warnings`, `test`, `cargo deny check` | Every push/PR |

Coverage target: engine and platform crates ≥ 80% line coverage (`cargo llvm-cov`). The UI is covered by snapshots, not percentages.

## 4. Distribution (NFR-4)

- `[profile.release]`: `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "unwind"` (keeps the panic hook restore reliable), `opt-level = 3`.
- Build matrix of six targets (filesystem-platform.md §1). Linux musl via `cargo zigbuild` (zig provides the musl C compiler for vendored libgit2/zlib). Windows MSVC with `+crt-static` on both arches, from windows-latest runners or `cargo xwin`. All six were proven in the T005 spike except macOS (adr/0019).
- Release automation (adr/0018, Q5):
  - GitHub Releases (primary) via GitHub Actions + `cargo-dist`: static archives and SHA256 checksums for the 6 targets.
  - `crates.io` publish of all workspace crates on tagged releases (`cargo install clifexp`).
  - Post-v1.0: Homebrew tap, Scoop, Winget (T095).
- License: `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`). `cargo deny` enforces a compatible dependency allowlist.
- Binary size target: < 15 MB stripped (syntect's bundled dumps are the largest contributor). The T005 spike with every risky dependency measured 6.0–7.0 MiB.
- Verification: on Linux, `ldd clifexp` → "not a dynamic executable". On Windows, `dumpbin /dependents` shows only system DLLs. On macOS, `otool -L` shows only `/usr/lib` and `/System`.
  `check-static.sh` (T005, promoted to `scripts/` in T063) automates all three from any host: ELF without `PT_INTERP`/`NEEDED`, PE imports limited to OS DLLs with no CRT DLL (`llvm-readobj --coff-imports`), Mach-O dylibs under `/usr/lib` and `/System`.
- Dependency feature pins that keep the binary static are listed in adr/0019 §1. Default features of `ratatui-image` (`chafa-dyn`) and a `libz-sys` without `static` both break NFR-4.
