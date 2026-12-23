# [T037] Search builtins: find, grep

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/walkdir, docs.rs/ignore, docs.rs/grep-searcher, docs.rs/grep-regex
- **Local Specs & ADRs:** .project-info/specs/command-language.md; .project-info/adr/0006-command-output-routing.md
- **Depends on:** T033
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement `find` with `-name -iname -type -maxdepth -mindepth -size -newer` (plus `--gitignore`), and `grep` with `-r -i -n -l -c -v -w -F -E --include --exclude -m`,
using grep-searcher and skipping binary files. Both honor cancellation and stream results. Output lines carry `Link { path, line }` metadata for T058.

## Acceptance Criteria
- [x] Tempdir tests for each predicate/flag, including unicode content, CRLF files, binary skip and a no-match exit status
- [x] `grep -r` over 10k files (generated) completes and can be cancelled within 100 ms of Ctrl+C
- [x] Output format `path:line:text` with paths relative to the cwd

## Implementation Steps
- [x] Implement the find predicate tree (a simple AND list; `-o` is out of scope)
- [x] Implement grep with a `Sink` that pushes to Output with links
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` green (356 tests);
  `scripts/check-dep-direction.sh` ok; `cargo deny check bans licenses sources` ok. New `crates/clifexp-engine/tests/search.rs` (20 tests
  on tempdirs through `LocalFs`): find default listing and links, `-name`/`--name`/`-iname` (Unicode), repeated `-name`, `-type` d/f/l,
  `-maxdepth`/`-mindepth`, links never followed, `-size` units and rounding, `-newer`, `--gitignore` (nested, negation, info/exclude, .git),
  missing operands, cancellation; grep single file, `-n` links, several files, `-r` relative names with and without `.`, `-v -w -F -E -c -m`,
  `--include/--exclude`, binary skip, CRLF and Unicode content, no-match status 1, directory/missing/invalid-pattern errors, links not
  followed below operands, 10k generated files (completes; cancel after 5 ms returns status 130 within 100 ms, 5 reruns stable),
  `--help`. Core `output_links_follow_the_header_line`.
- **KB Consulted:** EvolusKB none applicable; grep-searcher 0.1.18 / grep-regex 0.1.15 / ignore 0.4.35 sources (Sink, SearcherBuilder,
  BinaryDetection::quit, GitignoreBuilder::add_line).
- **Changes:** `builtins::{find, grep}`; `BuiltinArgs::SINGLE_DASH_LONGS` + `Builtin.single_dash_longs`; `OutputLink`,
  `Output::link_line`, `CommandOutcome.links`; core `OutputTabState.links`.
- **Deviations:** no `walkdir` and no `ignore` walker: both would bypass `VirtualFs` (adr/0015), so the walk is our own and only the
  gitignore matcher is used. "Stream results" is met as incremental collection with partial output kept on cancel; live streaming to the
  UI waits for the v2.0 job progress channel. Output is capped at 100,000 result lines (warning). `-size` also accepts `c` and the GNU
  512-byte default. grep prints `grep: no match` (GNU prints nothing) so the status line explains status 1.
- **Decisions:** specs/command-language.md §4 "Search builtins (T037)".
- **Next:** T038 du and dd.
