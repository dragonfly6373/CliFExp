<!-- Generated from the in-app help (crates/clifexp-core/src/state/help.rs). Do not edit: run `CLIFEXP_UPDATE_DOCS=1 cargo test -p clifexp-core reference_docs`. -->

# Desktop reference (clifexp)

Press a key below, or type a command after `:` on the command line. `:help <command>` jumps to that command here; `?` opens this page.

## Keyboard Shortcuts

### Navigation

| Keys | Action | Command |
| --- | --- | --- |
| `j` `Down` | Next Item | `:next` |
| `k` `Up` | Previous Item | `:prev` |
| `Home` `g g` | First Item | `:top` |
| `G` `End` | Last Item | `:bottom` |
| `Ctrl+d` | Half Page Down | `:pagedown` |
| `Ctrl+u` | Half Page Up | `:pageup` |
| `Page Down` | Page Down | `:pagedown` |
| `Page Up` | Page Up | `:pageup` |
| `l` `Right` `Enter` | Open Item | `:open` |
| `h` `Left` `Backspace` | Parent Folder | `cd ..` |
| `~` | Home Folder | `cd` |
| `Alt+Left` | Back | `:back` |
| `Alt+Right` | Forward | `:forward` |
| `Ctrl+L` | Edit Location | `cd` |
| `Ctrl+Shift+F` | Search Home | `:search-home` |

### Command Line

| Keys | Action | Command |
| --- | --- | --- |
| `:` | Focus Command Line | `:` |
| `/` | Search Current Folder | `/` |
| `Ctrl+c` | Cancel Job or Clear Message | `:cancel` |
| `Esc` | Clear Search | `/` |
| `Enter` | Run Command or Keep Search |  |
| `Esc` | Leave Command Line |  |
| `Tab` | Complete Path or Command |  |
| `Up` `Down` | Older / Newer Command | `:history` |
| `Ctrl+A` `Home` | Start of Line |  |
| `Ctrl+E` `End` | End of Line |  |
| `Ctrl+W` | Delete Word Before Cursor |  |
| `Ctrl+U` | Delete to Start of Line |  |
| `Ctrl+K` | Delete to End of Line |  |

### View

| Keys | Action | Command |
| --- | --- | --- |
| `.` | Show Hidden Files | `:hidden` |
| `r` `F5` | Reload | `:reload` |
| `F9` | Toggle Sidebar |  |
| `Alt+Enter` | Properties |  |
| `Ctrl++` `Ctrl+=` | Zoom In |  |
| `Ctrl+-` | Zoom Out |  |
| `Ctrl+0` | Reset Zoom |  |

### Tabs

| Keys | Action | Command |
| --- | --- | --- |
| `Ctrl+Tab` `Alt+.` `g t` | Next Tab | `:next` |
| `Ctrl+Shift+Tab` `Alt+,` `g T` | Previous Tab | `:prev` |
| `Alt+1` `Alt+2` `Alt+3` `Alt+4` `Alt+5` `Alt+6` `Alt+7` `Alt+8` `Alt+9` `Ctrl+1` | Go to Tab (9 = last) | `:tab` |

### Image Viewer

| Keys | Action | Command |
| --- | --- | --- |
| `n` `Right` `l` | Next Image | `:next` |
| `p` `Left` `h` | Previous Image | `:prev` |
| `Esc` `q` | Close Viewer | `:close` |
| `+` `=` | Zoom In | `:zoom in` |
| `-` | Zoom Out | `:zoom out` |
| `0` | Fit to View | `:zoom fit` |
| `r` | Rotate Clockwise | `:rotate` |
| `f` | Fullscreen | `:fullscreen` |
| `w` | Open in New Window | `:window` |
| `n` `Right` `l` | Next Image | `:next` |
| `p` `Left` `h` | Previous Image | `:prev` |
| `+` `=` | Zoom In | `:zoom in` |
| `-` | Zoom Out | `:zoom out` |
| `0` | Fit to View | `:zoom fit` |
| `r` | Rotate Clockwise | `:rotate` |
| `f` | Fullscreen | `:fullscreen` |
| `Esc` `q` `Ctrl+w` | Close Image Window | `:close` |

### Document

| Keys | Action | Command |
| --- | --- | --- |
| `j` `Down` | Scroll Down | `:next` |
| `k` `Up` | Scroll Up | `:prev` |
| `Ctrl+d` | Half Page Down | `:pagedown` |
| `Ctrl+u` | Half Page Up | `:pageup` |
| `Page Down` `Space` | Page Down | `:pagedown` |
| `Page Up` | Page Up | `:pageup` |
| `Home` `g g` | Top of Document | `:top` |
| `End` `G` | End of Document | `:bottom` |
| `/` | Find in Document | `/` |
| `n` | Next Match | `:search-next` |
| `N` | Previous Match | `:search-prev` |
| `t` | Table of Contents | `:toc` |
| `v` | Formatted / Source View | `:view toggle` |
| `]` | Next Page | `:page +1` |
| `[` | Previous Page | `:page -1` |
| `+` `=` | Zoom In | `:zoom in` |
| `-` | Zoom Out | `:zoom out` |
| `0` | Cycle Fit Width / Fit Page | `:zoom fit` |
| `R` | Rotate Clockwise | `:rotate` |
| `Ctrl+p` | Print PDF | `:print` |
| `r` | Reload Document | `:reload` |
| `q` `Ctrl+w` | Close Window | `:close` |
| `Esc` | Clear Search | `/` |

### Settings

| Keys | Action | Command |
| --- | --- | --- |
| `j` `Down` | Next Setting |  |
| `k` `Up` | Previous Setting |  |
| `G` | Last Setting |  |
| `l` `Right` `Enter` `Space` | Next Value | `:settings next` |
| `h` `Left` | Previous Value | `:settings prev` |
| `q` | Close Tab | `:tabclose` |
| `g g` | First Setting |  |

### Command Output

| Keys | Action | Command |
| --- | --- | --- |
| `g o` | Show or Leave Command Output | `:output` |
| `j` `Down` | Next Line |  |
| `k` `Up` | Previous Line |  |
| `Ctrl+d` | Half Page Down |  |
| `Ctrl+u` | Half Page Up |  |
| `Page Down` | Page Down | `:pagedown` |
| `Page Up` | Page Up | `:pageup` |
| `Home` `g g` | First Line | `:top` |
| `End` `G` | Last Line | `:bottom` |
| `Enter` | Open Result (File at Line, Folder or Web Address) | `:open` |
| `o` | Open Web Address in Browser | `:output browse` |
| `y` | Copy Line or Selection | `:output copy` |
| `Y` | Copy All Output | `:output copy all` |
| `v` | Select Lines | `:output select` |
| `t` | Open Output in Tab | `:output tab` |
| `r` | Run Command Again | `:output rerun` |
| `+` `=` | Taller Output Panel | `:output grow` |
| `-` | Shorter Output Panel | `:output shrink` |
| `n` | Next Match | `:search-next` |
| `N` | Previous Match | `:search-prev` |
| `Esc` `q` | Clear Selection or Search, Close Output | `:output close` |

### General

| Keys | Action | Command |
| --- | --- | --- |
| `?` | Help | `:help` |
| `g s` | Settings | `:settings` |
| `q` | Quit | `:quit` |
| `Ctrl+Shift+N` | New Folder | `mkdir` |
| `Ctrl+X` | Cut | `:cut` |
| `Ctrl+V` | Paste | `:paste` |
| `Delete` | Move to Trash | `:trash` |
| `Ctrl+?` | Keyboard Shortcuts |  |
| `Ctrl+,` | Preferences | `:settings` |

## Commands

Commands that start with `:` act on CliFExp itself; type them on the command line.

### :next

`:next` (also `:n`): cursor down, next image or next tab.

### :prev

`:prev` (also `:p`): cursor up, previous image or previous tab.

### :open

`:open [file]`: open the selection or a file.

### :window

`:window [file]`: open the selection, the viewed image or a file in its own window (desktop).

### :close

`:close` (also `:q`): close the modal or tab; quit from the Explorer.

### :quit

`:quit` (also `:qa`): quit CliFExp.

### :tab

`:tab <num|file>`: go to tab n or open a file in a tab.

### :tabnew

`:tabnew <file>`: open a file in a tab.

### :tabclose

`:tabclose [num]`: close the active tab or tab n.

### :sort

`:sort <name|size|mtime|ext> [rev]`: sort the Explorer list.

### :hidden

`:hidden [on|off]`: show or hide hidden files.

### :reload

`:reload`: reload the Explorer list.

### :help

`:help [cmd]`: open help, or show help for a command.

### :settings

`:settings [next|prev]`: open the Settings tab, or change the selected setting.

### :output

`:output [close|tab|copy [all]|select|browse|rerun|grow|shrink]`: show the command output panel, or act on its result.

### :messages

`:messages`: show the message history.

### :log

`:log`: show the session journal.

### :toc

`:toc`: toggle the table of contents.

### :view

`:view <formatted|source|page|text|toggle>`: switch Markdown, HTML or PDF view mode.

### :page

`:page <n|+k|-k>`: go to a document page.

### :export

`:export txt [path]`: save the text of a PDF document or the Output tab to a file.

### :print

`:print [file]`: print the current or given PDF document.

### :top

`:top`: go to the first row or line.

### :bottom

`:bottom`: go to the last row or line.

### :pagedown

`:pagedown`: move one page down.

### :pageup

`:pageup`: move one page up.

### :back

`:back`: go back in directory history.

### :forward

`:forward`: go forward in directory history.

### :cancel

`:cancel`: cancel running commands or clear the message.

### :zoom

`:zoom <in|out|fit|width|page|10-800>`: zoom the image viewer or PDF page view.

### :rotate

`:rotate`: rotate the image or PDF pages a quarter turn clockwise.

### :fullscreen

`:fullscreen`: toggle the full-screen image view.

### :search-next

`:search-next`: jump to the next match.

### :search-prev

`:search-prev`: jump to the previous match.

### :cut

`:cut`: cut the focused item to the clipboard.

### :copy

`:copy`: copy the focused item to the clipboard.

### :paste

`:paste`: paste clipboard items into the current folder.

### :trash

`:trash`: move the focused item to the OS trash.

### :search-home

`:search-home <query>`: search the home folder by name.

## Shell Commands

Shell commands run in the Explorer folder and write to the Output tab; `<command> --help` prints the full help there.

### cd

Change the Explorer directory (no DIR: home, -: previous directory)

Usage: `cd [DIR]`

- `--help`: Print help

### cp

Copy files and directories (SOURCE... DEST)

Usage: `cp [OPTIONS] [PATH]...`

- `-r, --recursive`: Copy directories recursively (links stay links)
- `-n, --no-clobber`: Never overwrite an existing file
- `-f, --force`: Overwrite without asking
- `-i, --interactive`: Ask before overwriting (default)
- `-v, --verbose`: Print each copied path
- `-p, --preserve`: Keep modification time and permissions
- `--help`: Print help

### dd

Copy a regular file block by block (if= of= bs= count= skip= seek= status=)

Usage: `dd [OPERAND]...`

- `--help`: Print help

### du

Summarize the size of files and directories

Usage: `du [OPTIONS] [PATH]...`

- `-s, --summarize`: Print only a total for each operand
- `-h, --human-readable`: Print sizes like 1.5K, 23M, 2.1G
- `-a, --all`: Print files too, not only directories
- `-d, --max-depth <N>`: Print totals only N or fewer levels below the operands
- `--help`: Print help

### echo

Print the arguments separated by spaces

Usage: `echo [STRING]...`

- `--help`: Print help

### find

Search for files in a directory tree

Usage: `find [OPTIONS] [PATH]...`

- `--name <GLOB>`: Base name matches GLOB
- `--iname <GLOB>`: Base name matches GLOB, ignoring case
- `--type <f|d|l>`: File, directory or symbolic link
- `--maxdepth <N>`: Descend at most N levels below the starting points
- `--mindepth <N>`: Ignore entries less than N levels deep
- `--size <[+-]N[ckMG]>`: Size is more than (+), less than (-) or exactly N units
- `--newer <FILE>`: Modified more recently than FILE
- `--gitignore`: Skip paths ignored by .gitignore files
- `--help`: Print help

### grep

Print lines that match a pattern

Usage: `grep [OPTIONS] <PATTERN> [PATH]...`

- `-r, --recursive`: Search directories recursively (the current directory without PATH)
- `-i, --ignore-case`: Ignore case
- `-n, --line-number`: Prefix each line with its line number
- `-l, --files-with-matches`: Print only the names of files with selected lines
- `-c, --count`: Print only a count of selected lines per file
- `-v, --invert-match`: Select non-matching lines
- `-w, --word-regexp`: Match only whole words
- `-F, --fixed-strings`: PATTERN is a literal string
- `-E, --extended-regexp`: PATTERN is a regular expression (default)
- `--include <GLOB>`: Search only files whose base name matches GLOB
- `--exclude <GLOB>`: Skip files whose base name matches GLOB
- `-m, --max-count <N>`: Stop after N selected lines per file
- `--help`: Print help

### ls

Show a directory in the Explorer like cd (-a toggles hidden files); -l, -R, -1 or file operands list to Output

Usage: `ls [OPTIONS] [PATH]...`

- `-l`: Long listing: permissions, size, modified time
- `-a, --all`: Include entries starting with .
- `-h, --human-readable`: Sizes like 4.2K with -l
- `-1`: Print the names, one per line, to Output
- `-R, --recursive`: List subdirectories (at most 3 levels)
- `--help`: Print help

### mkdir

Create directories

Usage: `mkdir [OPTIONS] <DIR>...`

- `-p, --parents`: Create parent directories; no error if the directory exists
- `-v, --verbose`: Print each created directory
- `--help`: Print help

### mv

Move or rename files and directories (SOURCE... DEST)

Usage: `mv [OPTIONS] [PATH]...`

- `-n, --no-clobber`: Never overwrite an existing file
- `-f, --force`: Overwrite without asking
- `-i, --interactive`: Ask before overwriting (default)
- `-v, --verbose`: Print each moved path
- `--help`: Print help

### pwd

Print the current directory

Usage: `pwd`

- `--help`: Print help

### rm

Remove files and directories (to the trash by default; -f deletes permanently)

Usage: `rm [OPTIONS] [PATH]...`

- `-r, --recursive`: Remove directories and their contents
- `-f, --force`: Delete permanently at once: no trash, no prompt, ignore missing files (not undoable)
- `-v, --verbose`: Print each removed path
- `--permanent`: Delete permanently instead of using the trash; asks before deleting a directory
- `--trash`: Use the trash, even with -f or delete\_mode = "permanent"
- `--no-preserve-root`: Do not refuse the root, the home directory or the current directory and its ancestors
- `--help`: Print help

### tar

Create (-c), extract (-x) or list (-t) tar and tar.gz archives

Usage: `tar [OPTIONS] --file <ARCHIVE> <--create|--extract|--list> [PATH]...`

- `-c, --create`: Create an archive from PATHs
- `-x, --extract`: Extract the archive
- `-t, --list`: List the archive
- `-z, --gzip`: Compress with gzip
- `-f, --file <ARCHIVE>`: The archive file
- `-C, --directory <DIR>`: Work in DIR (source base for -c, destination for -x)
- `-v, --verbose`: Print each entry
- `--help`: Print help

### touch

Create empty files or update their modification time

Usage: `touch [OPTIONS] <FILE>...`

- `-c, --no-create`: Do not create missing files
- `--help`: Print help

### unzip

List (-l) or extract a zip archive

Usage: `unzip [OPTIONS] <ARCHIVE>`

- `-l`: List the archive
- `-o`: Overwrite existing files without asking
- `-n`: Never overwrite existing files
- `-d <DIR>`: Extract into DIR (created if missing)
- `--help`: Print help

### zip

Create a zip archive (ARCHIVE PATH...)

Usage: `zip [OPTIONS] <ARCHIVE> <PATH>...`

- `-r, --recurse-paths`: Add directories with their contents
- `-q, --quiet`: Do not print each added entry
- `--help`: Print help

