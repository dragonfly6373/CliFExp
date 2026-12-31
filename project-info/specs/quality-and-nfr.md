# Spec: Quality, Performance, Testing & Distribution

- **Status:** Living
- **ADRs:** 0011 (static binaries), 0013 (testing strategy), 0019 (static-link spike results)

## 1. Performance Budgets (NFR-2)

| Metric | Budget | How it is measured |
|---|---|---|
| Directory listing → first frame, 10,000 entries | < 50 ms (warm cache), release build | `criterion` bench `bench_list_10k` (read_dir+metadata+sort) plus `bench_render_explorer` (TestBackend 200×60 frame). Sum of p95 values < 50 ms on CI Linux. Measured manually on Windows/macOS before release. |
| Input latency (key → frame flushed) | < 16 ms p99 | `clifexp-tui` feature `perf-hud` (T061): the input thread stamps each key, the loop measures it at the next flushed frame (or when it is handled, if it changes nothing on screen), a top-right HUD shows keys/p50/p99/max (green, red from 16 ms) and a CSV (`seq,key,latency_us`) is written on exit to `$CLIFEXP_PERF_CSV` or the temp dir. `--replay FILE [--replay-interval-ms 20]` sends a key script through the same path; `scripts/perf-replay.py` replays `tests/fixtures/perf/replay-10k.keys` (1,000 keys) against a 10k dir and fails at p99 ≥ 16 ms. The feature is off by default and compiled out. |
| Frame render cost | < 4 ms for 200×60 | criterion |
| Memory with a 10k dir | < 50 MB RSS | Manual check per release |
| Startup to first frame | < 150 ms (excluding graphics protocol query timeout) | `hyperfine`-style manual measurement |

Rules that make the budgets reachable:
- No I/O on the main thread.
- Virtualized lists.
- Debounced previews.
- Cached formatted rows (invalidated on width/sort/filter change).
- Graphics query timeout capped at 200 ms.

**Checking the budgets (T060).** `scripts/check-bench-budgets.py` reads `target/criterion/**/new/sample.json`, takes each
bench's p95 per iteration and fails when `bench_list_10k` + `bench_render_explorer` reaches 50 ms, when a 200×60 frame bench
(`bench_render_explorer`, `ascii_*200x60*`) reaches 4 ms, or with `--baseline FILE` when a bench is more than 20% over the
stored p95. `.github/workflows/bench.yml` runs `cargo bench --workspace --all-features` and the script on pull requests
labeled `perf` and nightly on the default branch; the nightly run saves its p95 values as the baseline in the Actions cache.

**Measured on Linux (T060, 2026-12-25; 12-core x86_64, release build, a desktop session running beside it):**

| Metric | Result | Budget |
|---|---|---|
| `bench_list_10k` + `bench_render_explorer` | p95 26.8 + 0.7 = 27.5 ms (means 16.4 + 0.5 ms) | < 50 ms |
| Frame render 200×60 | explorer p95 0.7 ms; ASCII image frames 0.3–0.8 ms; full-screen modal 1.7 ms | < 4 ms |
| `bench_filter_10k_entries` | p95 1.5 ms | — |
| TUI startup to first frame, 10k dir (pty 200×60, protocol forced) | median 18 ms, p95 23 ms; the image protocol query adds up to its 200 ms timeout when the terminal does not answer | < 150 ms |
| TUI RSS, 10k dir | 14 MB (peak 15 MB) | < 50 MB |
| Desktop RSS, 10k dir | 86 MB; 78 MB with an empty dir, so the listing adds 7 MB over the GPU context and fonts | see below |
| Desktop window mapped | 226 ms | — |
| TUI input latency, 1,000-key replay, 10k dir (release, 20 ms apart; T061) | p50 0.7–1.3 ms, p99 2.2–5.1 ms, max 2.9–8.4 ms over 5 runs; 5 ms apart: p99 2.0 ms | < 16 ms p99 |

The 50 MB budget holds for the TUI; for the desktop it is read as the listing's own cost over the empty-dir baseline
(PO-accepted 2026-12-25).
Parallel listing threshold (`list_threshold` bench, local temp dirs, warm cache): with 8 workers parallel lost below 500 entries, tied at 500 and won
10% at 1,000 and 36% at 2,000; with 2 cores it won 13% at 500 and 21% at 1,000. The threshold is 1,000 with one worker per 500
entries, which gave 1.77 ms instead of 2.08 ms sequential at 1,000 entries on 12 cores. The desktop input latency is not measured (egui frames follow the compositor). macOS and Windows runs are manual (T062).

## 2. Terminal & OS Compatibility Matrix (NFR-1)

| OS | Terminals that must pass the manual smoke checklist (T062) | Image protocol expected |
|---|---|---|
| Linux | Alacritty, Kitty, GNOME Terminal (VTE), tmux inside Kitty | halfblocks, kitty, sixel(VTE ≥ 0.76 if enabled)/halfblocks, halfblocks |
| macOS | iTerm2, Terminal.app, Kitty, WezTerm | iterm2, halfblocks, kitty, kitty/iterm2 |
| Windows 10/11 | Windows Terminal (PowerShell), Command Prompt / conhost (**required**, adr/0014) | sixel (WT ≥ 1.22), halfblocks (UTF-8 CP) / ascii (legacy CP) |

**v1.0.0 is released for Linux only (PO, 2026-12-25).** For v1.0 the scripted Linux matrix (`smoke-tui.py`, T062) is the
evidence; the rest of the Linux row, the macOS and Windows rows and every item carried in T062 were skipped by the PO and
move to T127 (v1.1 plan). CI keeps building and testing on all three OSes.
**v1.1.0 is released for Linux only too (user, 2026-12-31).** T127 (macOS, Windows, the native Wayland file clipboard) stays open, after v1.1.

Smoke checklist: launch, navigate 10k dir, filter, `cp/mv/rm` round-trip, open md/pdf/code tabs, the image modal with n/p,
resize the terminal, kill via panic test flag (`CLIFEXP_TEST_PANIC=1` → panics after the first frame; the terminal must be restored. Debug builds only, T010), quit.
`scripts/smoke-tui.py BINARY [--term T] [--env K=V] [--size WxH] [--clean-env]` runs the TUI part of the checklist in a private tmux
server (Linux, macOS) and checks the screen and the files; the panic step is `scripts/check-terminal-restore.py`. Terminals
without tmux (Windows, the desktop app) are checked by hand.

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

- `[profile.release]`: `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "unwind"` (keeps the panic hook restore reliable), `opt-level = 3`. In T128, `[profile.release.package."*"]` was set to `opt-level = "z"` (with hot decoders/searchers `memchr`, `nucleo-matcher`, `zune-jpeg`, `image`, `syntect`, `grep-searcher`, `grep-regex` and all workspace crates kept at `opt-level = 3`) so the static TUI with `hayro` stays under 15 MiB.
- Build matrix of six targets (filesystem-platform.md §1). Linux musl via `cargo zigbuild` (zig provides the musl C compiler for vendored libgit2/zlib). Windows MSVC with `+crt-static` on both arches, from windows-latest runners or `cargo xwin`. All six were proven in the T005 spike except macOS (adr/0019).
- Release automation (adr/0018, Q5):
  - GitHub Releases (primary) via `.github/workflows/release.yml` (T063), a hand-written matrix rather than `cargo-dist`, so that
    zigbuild, `+crt-static` and the linkage check stay explicit. Every target builds on a native runner (musl with `cargo zigbuild`
    on Linux; Apple and Windows targets on macos-latest and windows-latest). Archives (`scripts/package-release.py`) hold the
    binaries, README, both licenses and THIRD-PARTY-NOTICES.md, as `.tar.gz` (`.zip` on Windows) with a `.sha256` each:
    `clifexp-tui-<v>-{x86_64,aarch64}-unknown-linux-musl` (static TUI), `clifexp-<v>-{x86_64,aarch64}-unknown-linux-gnu`
    (desktop, built on Ubuntu 22.04 for its glibc floor). **v1.0 and v1.1 ship these four Linux targets only** (PO, 2026-12-25; user, 2026-12-31);
    T127 restores `clifexp-<v>-<target>` with both binaries for `{x86_64,aarch64}-apple-darwin` and
    `{x86_64,aarch64}-pc-windows-msvc` (built by T063, removed from the matrix for v1.0). `workflow_dispatch` is a dry run. A pushed `v*`
    tag (an explicit user action) must match the workspace version; it creates a **draft** release with `SHA256SUMS` that a person
    publishes.
  - `crates.io` publish of all workspace crates on tagged releases (`cargo publish --workspace`, after the draft release, in the
    `release` environment, only when the `CARGO_REGISTRY_TOKEN` secret exists); every run does `cargo publish --workspace --dry-run`.
  - Post-v1.0: Homebrew tap, Scoop, Winget (T095).
- License: `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`). `cargo deny` enforces a compatible dependency allowlist.
- User docs (T064): `README.md` (install, quick start, the command line is not a shell, deleting files, configuration, known
  limitations, license) and generated references `docs/reference-desktop.md`, `docs/reference-terminal.md` (from the in-app help,
  so from the keymap and the command and builtin registries) and `docs/configuration.md` (from `DEFAULT_CONFIG_TOML`); a core test
  fails when they are stale (`CLIFEXP_UPDATE_DOCS=1 cargo test -p clifexp-core reference_docs` rewrites them).
  `THIRD-PARTY-NOTICES.md` is generated by `scripts/third-party-notices.py` from `cargo metadata` (shipped crates only, every
  platform, distinct license texts once, plus libgit2's COPYING, zlib, the egui fonts and the Boost text) and ships in every
  release archive. CI checks that it is current and runs `scripts/check-links.py`.
- Binary size target: < 15 MB stripped for `clifexp-tui` (syntect's bundled dumps are the largest contributor); the release job fails
  at 15 MiB (`scripts/check-static.sh --max-mb 15` uses ceiling MiB, so `<= 14.00 MiB` is required to pass).
  - Measured in T063 (before `hayro`): `x86_64-musl` `10.44 MiB` (`10,950,768` bytes), `aarch64-musl` `9.32 MiB` (`9,771,888` bytes).
  - Measured in T128 (with `hayro` 0.10.0 `HayroRaster::open` + `render` live-linked so LTO cannot strip it):
    - at uniform `opt-level = 3`: `x86_64-musl` `15.81 MiB` (`16,577,640` bytes — exceeded 15 MiB), `aarch64-musl` `13.71 MiB` (`14,374,288` bytes);
    - with `[profile.release.package."*"] opt-level = "z"` (workspace crates + hot decoders/searchers at `opt-level = 3`): `x86_64-musl` **`13.50 MiB`** (`14,151,392` bytes, `+3.06 MiB`, static ELF), `aarch64-musl` **`11.75 MiB`** (`12,315,840` bytes, `+2.43 MiB`, static ELF) — both pass `scripts/check-static.sh --max-mb 15`.
  - **Exception:** the desktop `clifexp` is 23.8 MiB
    (x86_64 Linux glibc: egui/eframe with glow, winit, the embedded fonts and icon font, and the image codecs); it has no size
    limit in the release job.
- Verification: on Linux, `ldd clifexp` → "not a dynamic executable". On Windows, `dumpbin /dependents` shows only system DLLs. On macOS, `otool -L` shows only `/usr/lib` and `/System`.
  `scripts/check-static.sh` (T005, promoted in T063; `--gui` lets the Linux desktop binary link the glibc family only, since
  the GUI libraries are loaded at run time; `--max-mb N` adds the size limit) automates all three from any host: ELF without `PT_INTERP`/`NEEDED`, PE imports limited to OS DLLs with no CRT DLL (`llvm-readobj --coff-imports`), Mach-O dylibs under `/usr/lib` and `/System`.
- Dependency feature pins that keep the binary static are listed in adr/0019 §1. Default features of `ratatui-image` (`chafa-dyn`) and a `libz-sys` without `static` both break NFR-4.
