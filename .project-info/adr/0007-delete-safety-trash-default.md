# ADR 0007: `rm` routes to the OS trash by default; permanent delete needs an explicit opt-in

- **Status:** Accepted (pending product confirmation of A6 / Q4)
- **Date:** 2026-12-18

## Context
The BRD lists `rm` with "optional safe OS Trash/Recycle Bin routing". Accidental recursive deletion in a fast keyboard UI is
the highest-impact failure mode. Undo (v1.5) can only reverse trash, not unlink.

## Decision
- Config `delete_mode = "trash"` is the default. `rm` moves targets to the trash via the `trash` crate.
- `rm --permanent` (or `delete_mode = "permanent"`) unlinks. A **recursive permanent delete always asks for confirmation**,
  even with `-f`. `-f` only suppresses "file not found" and per-file prompts.
- If the trash is unavailable, the user is prompted to fall back to a permanent delete. There is never a silent fallback.
- Refuse `rm` on `/`, the home directory, a drive root, or the cwd's ancestors without `--no-preserve-root`, like GNU.

## Consequences
- This deviates from strict Linux semantics, so `rm --help` and the docs must state it.
- Trashing large trees on some platforms is slower than unlinking. That is acceptable.
