# Spec: Configuration, Bookmarks & Clipboard

- **Status:** Living
- **ADRs:** 0012 (config & persistence)

## 1. Config File (`config.toml`, location in filesystem-platform.md §7)

A missing file means defaults. Unknown keys log a warning in `:messages`, not an error. A malformed file shows the
error in the status line and starts with defaults (it never refuses to start).

```toml
[general]
show_hidden = false
sort = "name"                 # name|size|mtime|ext
sort_reverse = false
dirs_first = true
delete_mode = "trash"         # trash|permanent   (adr/0007)
trash_fallback = "prompt"     # prompt|permanent|error — when the OS trash is unavailable (adr/0017)
confirm_quit_with_jobs = true

[preview]
enabled = true
min_width = 100               # hide preview pane below this terminal width
max_text_bytes = 20_971_520
doc_view = "formatted"        # formatted | source: first view of Markdown/HTML in the pane, windows and tabs (adr/0023)

[image]
protocol = "auto"             # auto|kitty|sixel|iterm2|halfblocks|ascii|none  (adr/0014)
modal_percent = 80
open_in = "modal"             # desktop (T123, adr/0023 amendment): Enter, double-click and :open show images in the modal | a window
                              # (an image window); listed in the Settings tab. The TUI ignores it. Unknown values are a parse error.

[ui]
icon_theme = "none"           # TUI Explorer icons (T059): none | unicode (1-cell symbols) | emoji (2-cell color emoji).
                              # The old `icons = true|false` still loads as unicode|none when icon_theme is absent.
theme = "terminal"            # code colors: terminal (16-color) | a bundled syntect theme: base16-ocean.dark, base16-eighties.dark,
                              # base16-mocha.dark, base16-ocean.light, InspiredGitHub, Solarized (dark), Solarized (light) (T053; unknown → warning, terminal)
date_format = "%Y-%m-%d %H:%M"
# Desktop only (adr/0022):
appearance = "system"         # window theme: system (follows the OS light/dark setting) | dark | light (T124); unknown → parse error
tab_bar = "auto"              # auto (hidden while only the Explorer tab is open) | always
client_decorations = false    # true: draw window controls in the header bar instead of OS decorations (read at startup)
density = "comfortable"       # comfortable (48 px rows, 30 px icons) | compact (28 px rows, 18 px icons)
zoom = 100                    # GUI zoom in percent, 50-300 (T059); Ctrl + + / - / 0 and the ☰ menu change it and save it
remember_window_size = false  # true: save the window size on exit and restore it at launch (T059)
# window_size = [1280, 800]   # written on exit while remember_window_size is on, in unscaled logical points

[cache]                       # v2.5
remote_max_bytes = 1_073_741_824

# Named remotes (v2.5, Q8). `:connect <name>` uses them. SFTP hosts come from ~/.ssh/config aliases instead.
# [remotes.r2-assets]
# type = "s3"
# bucket = "my-assets"
# endpoint = "https://<account_id>.r2.cloudflarestorage.com"
# region = "auto"
# credential_profile = "r2"   # optional: profile looked up in ~/.aws/credentials; secrets are never stored here
#
# [remotes.local-minio]
# type = "s3"
# bucket = "dev"
# endpoint = "http://localhost:9000"
# region = "us-east-1"

[selection]                   # v1.5
sel_fallback_to_cursor = false
keep_selection_on_cd = false
```

Loaded at startup into `Config` (serde + `toml`). `:config reload` re-reads the file (v1.5), and `:config path` prints its location.

Settings page (T059): `:settings`, `g s`, desktop `Ctrl+,` and the ☰ Preferences item open the Settings tab. Each change applies
at once and is written straight away by `clifexp_platform::config::write_settings`, which edits the file in place with `toml_edit`
(comments, order and other keys stay; the legacy `icons` key is dropped when `icon_theme` is written; a missing file starts from
`DEFAULT_CONFIG_TOML`; a file that does not parse is left alone and the error is shown). Rows: TUI: Explorer icons, Hidden files
(`[general] show_hidden`, also toggled now), Preview pane (`[preview] enabled`), Markdown and HTML view (`[preview] doc_view`, also
the pane's mode now); desktop: Appearance, the last three, Open images in, Tab bar, Row density, Zoom, Remember window size. Without a config location the
changes last for the session with a warning. In ASCII mode the unicode and emoji icon themes draw `+` (folder), `@` (link),
`!` (broken or unreadable) and `-` (file).

Desktop theme (T124): `[ui] appearance` picks the egui theme: `system` follows the OS light/dark setting live
(`ThemePreference::System`), `dark` and `light` force one. The Settings row Appearance and the ☰ menu row Style change it, apply it
to the main, document and image windows in the same frame (they share one `egui::Context`) and save the key. The environment
variable `CLIFEXP_THEME=dark|light` (screenshots, testing) overrides the key for the whole run; any other value means "no override".
While it is set, the Settings row keeps the saved value and shows "CLIFEXP_THEME=… is set: it overrides this setting". The TUI
ignores the key: it draws with the terminal's own colours.

## 2. Persisted Data Files (`data_dir`)

| File | Release | Format |
|---|---|---|
| `history` | v1.5 | Newline-separated, newest last, at most 1000 |
| `bookmarks.toml` | v1.1 (store & desktop sidebar, T125) / v1.5 (`:bookmark`/`:jump`, T092) | `[bookmarks]` `name = "/abs/path"` or per-OS table |

Writes are atomic (write to `*.tmp`, then rename) so a concurrent instance can never corrupt them. Last writer wins.

## 3. Bookmarks (v1.1 desktop store T125; v1.5 CLI commands FR-5.2, T092)

- **v1.1 (`clifexp_platform::bookmarks::BookmarkStore`, T125):** loaded from `<data_dir>/bookmarks.toml` and displayed in the desktop sidebar between Places and Devices. Clicking navigates; missing targets or entries without a key for the current OS show dimmed with `?`. Right-click offers Rename and Remove; **Add to Bookmarks** in the Folder menu and folder entry menu saves under the folder's sanitized name (prompting on clash). Writes are atomic (`*.tmp` + rename). Every change (add, rename, remove) reloads the file first and saves only that result (`BookmarkStore::update_file`, T133). If the file exists but cannot be read or parsed (invalid TOML, bytes that are not UTF-8, a directory at that path, or an unknown top-level key such as a misspelled `[bookmark]` table), the change is refused, the file is left byte for byte as it is, and the error (`failed to parse bookmarks.toml: …` / `bookmarks.toml I/O error: …`) is shown. The same error is shown once at startup (and listed in `:messages`) without replacing an existing config error; the sidebar list stays empty. Once the file is repaired, changes work again without a restart. A missing file is an empty list and is created by the first change.
- **v1.5 (`T092`, CLI commands):** `:bookmark <name>` saves the cwd (or `:bookmark <name> <path>`). A name matches `[A-Za-z0-9_-]+`. Overwriting asks for confirmation.
- `:jump <name>` cds there. A missing path gives the error `bookmark 'x' points to a missing dir`. Palette completion covers bookmark names.
- `:bookmarks` lists them in the Output tab. `:bookmark -d <name>` deletes one.
- Paths are stored in native form. A bookmark created on another OS (shared dotfiles) that doesn't resolve is shown with `?` in the list.
- **Per-OS targets** (BRD v2.1 FR-5.2): a bookmark can be a plain string or a table keyed by OS, so a single synced `bookmarks.toml` works everywhere:
  ```toml
  [bookmarks]
  dl   = "/home/me/Downloads"
  work = { windows = 'C:\Users\Dev\Projects', macos = "~/projects", linux = "~/projects" }
  ```
  `:bookmark work` on the current OS updates only that OS's key (it converts a plain string into a table when the existing string points elsewhere and the user confirms). `:jump work` resolves the current OS key (with `~` expanded). If the key is missing → error `bookmark 'work' has no target for <os>`.

## 4. Clipboard (v1.5, FR-5.3)

- `:yank path` copies the absolute paths of the selection, or of the cursor entry (newline-joined).
- `:yank name` copies the file names only.
- `:yank content` copies a text file's content (≤ 10 MB, UTF-8). For an image file it copies the image bitmap (arboard `set_image`). In the image
  modal it copies the current image, and in a doc tab the rendered plain text.
- Backend selection and the OSC 52 fallback are in filesystem-platform.md §6. Status: `yanked 3 paths` / `yanked 1.2 KB`.
