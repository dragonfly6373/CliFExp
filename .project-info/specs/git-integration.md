# Spec: Git Integration

- **Status:** Living
- **ADRs:** 0011 (git2 vendored, no network features)

## 1. v1.0 — Badges & Branch (FR-1.1, A2)

- On every `LoadDir`, the worker runs `Repository::discover(cwd)` (cached per repo root, invalidated on `:reload`
  or after a mutating command).
- `repo.statuses()` with `include_untracked(true)`, `recurse_untracked_dirs(false)`, `exclude_submodules(true)` builds a
  `GitStatusMap: HashMap<PathBuf(relative to root), Badge>`.
- Badge mapping:

| git2 flags | Badge | Style |
|---|---|---|
| `INDEX_NEW/MODIFIED/DELETED/RENAMED/TYPECHANGE` | `S` | green |
| `WT_MODIFIED/WT_DELETED/WT_TYPECHANGE/WT_RENAMED` | `M` | yellow |
| `WT_NEW` | `U` | red/dim |
| `CONFLICTED` | `!` | red bold |
| `IGNORED` | (none; optionally dim the name when `show_ignored_dim = true`) | — |

  When a file is both staged and modified, it shows `M` (the worktree takes precedence). Directories aggregate by priority `! > M > S > U`.
- Branch label: `repo.head()` shorthand. Detached HEAD shows `@<short-sha>`. Status-bar segment ` <branch>`, plus `*` when dirty.
- Budget: the status runs on a worker with a soft timeout of 2 s. Huge repos (more than 200k index entries) skip badges with the status-line note `git: skipped (large repo)`. The explorer never waits on git.

## 2. v1.5 — Diff & Log Tabs (FR-5.1)

- `:git diff [path]`: the worktree-vs-index diff (`--staged` gives index vs HEAD) rendered into a `StyledDoc`. File headers are bold, hunks cyan,
  `+` lines green, `-` lines red, with line numbers in the gutter. `Enter` on a hunk opens the file at that line.
- `:git log [path]`: commits newest first (at most 500, `:git log -n N`), shown as `sha · date · author · subject`. `Enter` shows the commit diff in a new tab.
- The tab title is `git diff` / `git log <path>`. Both are read-only. No write operations (commit, stage) are in scope.
