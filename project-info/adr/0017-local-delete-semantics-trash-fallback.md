# ADR 0017: Local `rm` semantics: trash first, configurable fallback, `-f` = immediate permanent delete

- **Status:** Accepted
- **Date:** 2026-12-18
- **Supersedes (in part):** adr/0007. It replaces 0007's rules for `-f` and for trash-unavailable handling. 0007's root guards and its default (trash) still hold.
- **Source:** PO decision Q4 (2026-12-18), BRD v2.1 FR-2.1

## Context
adr/0007 made trash the default and required confirmation for every recursive permanent delete, **even with `-f`**. The product owner
decided that `-f` should match standard Linux expectations, and specified the behavior for headless Linux, where the freedesktop trash
may be missing: SSH sessions without a desktop, read-only mount boundaries, minimal containers.

## Decision
| Invocation | Behavior |
|---|---|
| `rm <path>` (default `delete_mode = "trash"`) | Move to the OS trash. On error or unavailability, apply `trash_fallback`. |
| `trash_fallback = "prompt"` (**default**) | Ask in the bottom CLI: `Trash unavailable on this filesystem. Permanently delete <file>? [y/N]`. `N` or Esc keeps the file. |
| `trash_fallback = "permanent"` | Permanently delete without asking. A status warning says the trash was bypassed. |
| `trash_fallback = "error"` | Fail with `rm: <file>: trash unavailable` and delete nothing. |
| `rm -f <path>` / `rm -rf <dir>` | **Bypass the trash and permanently delete immediately, with no confirmation.** Not-found errors are suppressed. This is not undoable. |
| `rm --permanent` without `-f`, or `delete_mode = "permanent"` | Permanent delete. Recursive deletes ask for confirmation (unchanged from 0007). |
| `rm --trash` | Force trash even if `delete_mode = "permanent"`. Combined with `-f`, `--trash` wins (an explicit opt-in to safety). |

Not changed by `-f`:
- **Root guards:** refusing `/`, the home directory, a drive root or a cwd ancestor without `--no-preserve-root` still applies (GNU does the same with `-f`).
- **Remote `rm`** (v2.5) always confirms, per BRD v2.1 FR-6.4. `-f` doesn't bypass this.
- **Journaling:** `-f` deletes are recorded as `DeletePermanent`, and `:undo` reports them as not undoable.

## Consequences
- `rm -rf` is now unrecoverable by design. The README, `rm --help` and the help tab must say so (T064, T057).
- T036 acceptance criteria are updated. Config gains `general.trash_fallback`.
