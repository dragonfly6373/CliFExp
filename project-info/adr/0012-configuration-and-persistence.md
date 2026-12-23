# ADR 0012: TOML config in OS-native dirs; atomic writes for persisted data

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
Bookmarks (FR-5.2) need cross-platform persistence. Several behaviors (delete mode, image protocol, hidden files) need user configuration.

## Decision
- `directories::ProjectDirs` decides the locations. `config.toml` (user-edited, read-only to the app) is kept apart from `data_dir` files
  (`history`, `bookmarks.toml`) that the app writes.
- serde + `toml`, `#[serde(default)]` on all structs. Unknown keys produce a warning, not a failure.
- Writes are atomic via temp file + rename (`tempfile::NamedTempFile::persist`).
- There is no live file watching. `:config reload` is explicit.

## Consequences
- The app never rewrites the user's commented config file.
- Concurrent instances follow last-writer-wins for bookmarks. That is acceptable.
