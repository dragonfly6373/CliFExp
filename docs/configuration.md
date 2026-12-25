<!-- Generated from `DEFAULT_CONFIG_TOML` (crates/clifexp-platform/src/config.rs). Do not edit: run `CLIFEXP_UPDATE_DOCS=1 cargo test -p clifexp-core reference_docs`. -->

# Configuration reference

Every key with its default value, as `clifexp --print-default-config` prints it. Save it as `config.toml` in the config folder (Linux `~/.config/clifexp/`, macOS `~/Library/Application Support/clifexp/`, Windows `%APPDATA%\clifexp\`) or pass `--config <file>`; missing keys keep their defaults.

```toml
[general]
show_hidden = false
sort = "name"                 # name|size|mtime|ext
sort_reverse = false
dirs_first = true
delete_mode = "trash"         # trash|permanent
trash_fallback = "prompt"     # prompt|permanent|error
confirm_quit_with_jobs = true

[preview]
enabled = true
min_width = 100               # hide preview pane below this terminal width
max_text_bytes = 20_971_520

[image]
protocol = "auto"             # auto|kitty|sixel|iterm2|halfblocks|ascii|none
modal_percent = 80
open_in = "modal"             # desktop: Enter, double-click and :open show images in the modal | a window

[ui]
icon_theme = "none"           # TUI explorer icons: none | unicode (1-cell symbols) | emoji (2-cell color emoji)
theme = "terminal"            # terminal (16-color) | truecolor theme name for syntect
appearance = "system"         # desktop: window theme: system (follows the OS light/dark setting) | dark | light
date_format = "%Y-%m-%d %H:%M"
tab_bar = "auto"              # desktop: auto (hidden while only the Explorer is open) | always
client_decorations = false    # desktop: draw the window controls in the header bar
density = "comfortable"       # desktop: comfortable (48 px rows) | compact (28 px rows)
zoom = 100                    # desktop: GUI zoom in percent (50-300), saved when it changes
remember_window_size = false  # desktop: save the window size on exit and restore it at launch

[cache]
remote_max_bytes = 1_073_741_824

# Named remotes (v2.5). `:connect <name>` uses them.
# [remotes.r2-assets]
# type = "s3"
# bucket = "my-assets"
# endpoint = "https://<account_id>.r2.cloudflarestorage.com"
# region = "auto"
# credential_profile = "r2"

[selection]
sel_fallback_to_cursor = false
keep_selection_on_cd = false
```
