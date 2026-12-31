# [T133] Data-loss fixes: cross-device mv, Move to Trash, unreadable bookmarks.toml

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Sonnet 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6)
- **Canonical KB Docs:** EvolusKB: none applicable
- **Local Specs & ADRs:** project-info/INSTRUCTIONS.md, project-info/adr/0007, project-info/adr/0017,
  project-info/specs/filesystem-platform.md §8, project-info/specs/command-language.md,
  project-info/specs/configuration.md §3, project-info/specs/ui-layout-and-state.md
- **Depends on:** T132
- **Status:** Completed (2026-12-31, user approved)
- **Touches:** `crates/clifexp-engine/src/builtins/fileops.rs`, `crates/clifexp-engine/tests/fileops.rs`,
  `crates/clifexp-core/src/state/{update.rs,types.rs}`, `crates/clifexp-core/tests/trash_command.rs`,
  `crates/clifexp-platform/src/bookmarks.rs`, `crates/clifexp/src/app.rs`, `project-info/{specs,plans,tasks}/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
No data is lost by a failed cross-device `mv`, by Delete / Move to Trash / `:trash` under `delete_mode = "permanent"`, or by
saving over an unreadable `bookmarks.toml`.

## Acceptance Criteria
- [x] Cross-device `mv`: same-device rules first (non-empty directory, non-directory), then copy to a unique temporary sibling,
      verify, rename into place, delete the source last; every failure removes only the temporary copy; no temporary path in the
      journal, `-v` output or messages
- [x] Move to Trash, Delete key and `:trash` run `rm --trash` (with `-r` for a folder); typed `rm` unchanged; `trash_fallback` still applies
- [x] An unreadable or unparseable `bookmarks.toml` (including an unknown top-level key) is never overwritten; the error is shown on
      add / rename / remove and once at startup without hiding a config error; a repaired file works without a restart; a missing file is an empty list
- [x] The load-modify-save decision is a tested function in `clifexp-platform` (`BookmarkStore::update_file`)
- [x] Specs updated; plan line added (unticked); task not moved to completed

## Implementation Steps
- [x] Tests written first and run against the old code (see ledger for which failed)
- [x] `cross_device()` rewritten (`reserve_temp`, `put_in_place`, `discard_temp`, `directory_replaceable`)
- [x] `trash_selected()` generates `rm --trash [-r] -- <path>`
- [x] `BookmarkStore` rejects unknown keys, gains `update_file`; `app.rs` uses it; `AppState::report_bookmarks_error`
- [x] Specs, plan, gates

## Session Notes & Progress Ledger
### 2026-12-31 (Session 2, review correction)
- **Regression found by the orchestrator (measured, not by me):** `mv` between two real filesystems (tmpfs `/dev/shm` ->
  `/workspace/target`): file over file, a folder with a link and modes, a non-empty folder refused, an empty folder, a file over a
  symlink, moving a symlink and an unreadable source all behaved correctly and left no temporary entry. A source name of 235 or 255
  bytes failed with "file name too long", for files and folders, because `reserve_temp()` put the full name into the temporary name
  (and `copy_file` adds `.clifexp-part`). A long folder name moved fine before T133.
- **Fix:** the temporary name is now `.clifexp-tmp-<pid>-<n>`, independent of the source name (exclusive reservation and the
  `part_path` check kept). Test first: `cross_device_moves_files_and_folders_with_255_byte_names` (255-byte ASCII file and folder
  names, no temporary entry left) failed on the Session 1 code and passes now. The similar-name test uses the new pattern.
  `filesystem-platform.md` §8 updated.
- **Verification:** `cargo fmt --all --check` clean (after `cargo fmt` reformatted the new test); clippy `-D warnings` clean; `cargo test --workspace --all-features --locked` exit 0, 925 passed, 0 failed, 1 ignored; `check-dep-direction.sh` ok; `check-links.py` ok (12 links, 5 files).

### 2026-12-31 (Session 1)
- **Tests first, run on the unchanged code:**
  - Fix 1: of 14 `cross_device_*` / `mv_*` tests in `clifexp-engine/tests/fileops.rs`, 8 failed before the fix: cancel midway,
    copy failure midway (empty destination folder was removed), directory onto a file, directory onto a non-empty directory,
    failed rename restoring an empty folder, file copy failure, failing final rename, size mismatch. The other tests (success over
    a file, a symlink, an empty folder, a Windows-like refusal of rename onto a directory, pre-existing similar temporary names,
    the old `mv_falls_back_to_copy_and_delete_across_devices`) passed before and after; they guard the new behavior.
  - Fix 2: both end-to-end tests in `clifexp-core/tests/trash_command.rs` failed before the fix (with `delete_mode = "permanent"`
    the file was deleted and the trash backend was not called; with an unavailable trash no prompt was shown). The two asserted
    command lines in `state/update.rs` were edited together with the fix, so their failure on the old code was not run separately;
    the end-to-end tests are the proof.
  - Fix 3: `a_misspelled_top_level_table_is_a_parse_error` failed before `deny_unknown_fields`. The remaining bookmark tests call
    `BookmarkStore::update_file`, which did not exist, so they could not run on the old code (the old decision lived inside the egui
    app and was not testable).
- **Verification commands and results:** `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`: clean (first run flagged `std::fs` use in the engine tests per adr/0015; the tests now use `LocalFs`). `cargo test --workspace --all-features --locked`: exit 0, 924 passed, 0 failed, 1 ignored. `scripts/check-dep-direction.sh`: `dependency direction ok (adr/0002, adr/0020)`. `python3 -I scripts/check-links.py`: `12 links in 5 files, 2 external (not fetched): ok`.
- **Callers of "Move to Trash":** the Delete key (`update.rs`, focused list), the file-list context menu and Folder/entry menus
  (`ui/explorer.rs`, `EntryCommand::MoveToTrash`) and `:trash` (`ui_commands.rs`) all dispatch `Action::TrashSelected`, which is
  only handled by `trash_selected()`. None bypasses it. No other code builds an `rm` command line.
- **Changes:** `clifexp-engine/src/builtins/fileops.rs`; `clifexp-core/src/state/{update.rs,types.rs}`;
  `clifexp-platform/src/bookmarks.rs`; `clifexp/src/app.rs` (field `bookmarks_store` removed: it only served as the fallback);
  tests in `clifexp-engine/tests/fileops.rs`, `clifexp-core/tests/trash_command.rs`, `clifexp-platform/src/bookmarks.rs`,
  `clifexp-core/src/state/types.rs`; specs `filesystem-platform.md` §8, `command-language.md`, `configuration.md`,
  `ui-layout-and-state.md`; plan line. Generated docs (`docs/reference-*.md`, help snapshot) do not describe these rules; none changed.
- **Not covered / assumed:**
  - Windows behavior (remove the empty folder, then rename) is exercised only through a fake that refuses rename onto a directory;
    nothing ran on Windows or macOS. The fallback also triggers on Unix when the first rename fails with PermissionDenied/AlreadyExists
    onto an empty directory.
  - No real second device: EXDEV is simulated by the test filesystem.
  - Temporary names are reserved atomically, but the `.clifexp-part` file `copy_file` uses next to the temporary file is only
    checked for existence beforehand (not exclusive).
  - Copy errors shown to the user have the temporary path replaced by the target path; messages from a failed cleanup name the
    temporary path on purpose.
  - If deleting the source fails after the final rename, the destination is complete and the source remains; the error is
    reported and the move is journaled (unchanged behavior).
  - The app wiring in `app.rs` (egui) is not unit tested; the decision lives in `BookmarkStore::update_file`, and the startup
    message in `AppState::report_bookmarks_error`, both tested.
  - A sidebar list loaded empty at startup because of an unreadable file stays empty until a change succeeds.
  - A dangling symlink at the bookmarks path still counts as missing (out of scope, as are locking and symlinked files).
- **Closed (2026-12-31):** the user approved T133; moved to `project-info/tasks/completed/` and ticked in
  `project-info/plans/v1.1-desktop-shell.md`.
