# Spec: Bottom CLI Command Language

- **Status:** Living
- **ADRs:** 0005 (in-process engine), 0006 (output routing), 0007 (delete safety)

## 1. Input Modes

| Prefix | Mode | Behavior |
|---|---|---|
| `:` | Command | The line is a **script**. A leading `:` inside the buffer is optional: `:cp a b` and `cp a b` are equivalent. |
| `/` | Filter/Search | Context-dependent, see §5. No parsing; the raw text is the query. |

CLI editing keys: `←/→`, `Home/End` (or `Ctrl+A/E`), `Ctrl+W` (delete word), `Ctrl+U` (delete to start),
`Ctrl+K` (delete to end), `↑/↓` history (prefix-filtered by the current buffer), `Tab` path/command completion
(v1.0: common-prefix completion; v1.5: fuzzy palette), `Enter` execute, `Esc` cancel.
History is kept for the session in v1.0. From v1.5 it is persisted to `<data_dir>/history` with at most 1000 entries and no duplicates in a row.

## 2. Grammar (EBNF)

```
script     = list ;
list       = and_or { ";" and_or } [ ";" ] [ "&" ] ;          (* ";" v1.5, trailing "&" v2.0 *)
and_or     = command { "&&" command } ;
command    = word { word } ;
word       = { unquoted | single_quoted | double_quoted | escape } ;
```

- v1.0 accepts exactly **one command** per line. If it finds `&&`, `;` or a trailing `&`, it returns the parse error
  `chaining is available in v1.5` / `background jobs are available in v2.0`, which points at the offending token.
- Pipes `|` and redirections `> <` are **not supported**. They return a clear error that names the token (non-goal for now).
- The lexer tracks byte spans for every token so errors can show a caret under the CLI line.

### Lexing rules
- Whitespace separates words unless it is quoted or escaped.
- `'…'` is literal. `"…"` allows `$VAR` expansion and `\"`, `\\`, `\$`.
- `\` escapes the next character **only on non-Windows, or when followed by space, a quote, `$` or `\`**. On
  Windows a lone `\` is a path separator, so `cd C:\Users\me` works unquoted.
- `~` at the start of a word expands to the home directory (`~user` is not supported).

### Lexer and parser details (T030, `clifexp_engine::syntax`)
- Words are lists of parts: `Literal { text, quoted }`, `Var { name, quoted }` and `Tilde`. Quoted or escaped text is
  `quoted: true`, so the expansion pass (T031) never globs it and never treats it as `~`.
- Whitespace is space, tab, CR and LF. Operators are recognized with or without spaces around them: `&&`, `;`, `&`, and the
  unsupported `|`, `||`, `<`, `<<`, `>`, `>>`.
- `$NAME` needs `[A-Za-z_][A-Za-z0-9_]*`. A `$` that is not followed by a name is a literal `$` (`$1`, `$-`, `a$`).
- `~` becomes a `Tilde` part only when it is unquoted at the start of a word and followed by the end of the word or `/`
  (on Windows also `\`). `~user` and `~~` stay literal.
- Inside `"…"`, a `\` that is not followed by `"`, `\` or `$` stays a literal backslash (`"C:\Users"` works on every platform).
- A trailing `\` is the error `unterminated escape` on Unix and macOS, and a literal `\` on Windows.
- `quote(word)` returns a form that lexes back to exactly that word on every platform. Words made only of letters, digits
  and `_ - . / : , + = @ %` are left bare. Anything else is wrapped in `'…'`, with `'` written as `'\''`.
- The AST is `Script { lists: Vec<AndOr>, separators: Vec<Span>, background: Option<Span> }` (spans instead of the
  `background: bool` in adr/0005, so the gate error can point at the token). `Script::single_command()` is the v1.0
  executor gate. It reports the earliest `;` or `&&` (a lone trailing `;` included) as `chaining is available in v1.5`,
  otherwise a trailing `&` as `background jobs are available in v2.0`.
- Error messages: `unterminated single quote`, `unterminated double quote` (span from the opening quote to the end of the
  line), `unterminated escape`, `unsupported operator \`|\`: pipes are not supported`,
  `unsupported operator \`>\`: redirections are not supported` (also `>>`, `<`, `<<`),
  `unsupported operator \`||\`: only \`&&\` and \`;\` chain commands`, `expected a command before \`<op>\``,
  `expected a command after \`&&\``, `expected end of line after \`&\``.
- `ParseError::caret_line(input)` puts `^` under the span, measured in display columns (wide characters count 2, tabs are
  kept as tabs). An empty span gets one caret. `render(input)` returns `parse error: <msg>`, the line and the caret line.

## 3. Expansion (in order)

1. **Variables** (v1.0: `$HOME`, `$PWD`, and environment variables; v1.5 adds `$DIR`, `$SEL`, `$SEL1..n`).
   `$SEL` expands to **one word per selected path** (array semantics, never re-split). An empty selection
   gives an error for commands that need operands.
2. **Tilde** expansion.
3. **Globbing** (`* ? [abc] **`) against the filesystem relative to the cwd, using the `globset`/`glob` crates.
   Case-insensitive on Windows and macOS (default APFS), sensitive on Linux. No match → error
   `no match: <pattern>` (bash `failglob` behavior, which is safer for `rm`).
4. **Path normalization** of path-typed operands (filesystem-platform.md §2).

### Expansion details (T031, `clifexp_engine::expand`)
- `Expander { platform, cwd, home, vars, glob }` expands a `Command` or a `Word` into `Arg { text, span }`. `Expander::path(arg)`
  is step 4, called by builtins for path-typed operands. A leading `~` that is still in an argument at that point came from
  quoted text, so `path` treats it as a file name (`./~`) and does not expand it again.
- `$HOME` and `$PWD` come from the context (`home`, `cwd`). Other names come from `Vars` (environment plus engine variables;
  names are case-insensitive on Windows). An **unknown variable is an error** `unbound variable: $NAME`, pointing at the
  variable, instead of expanding to empty. This is safer for commands like `rm $DIR/x`.
- Variable values and the home directory are never re-split and never globbed, quoted or not. Only unquoted literal text
  can glob.
- An array variable (v1.5 `$SEL`) gives one argument per element, like bash `"$@"`: text before it joins the first element and
  text after it joins the last (`pre$SEL` → `pre<first>`, …). An empty array alone gives no argument.
- A word globs when its unquoted text contains `*`, `?` or a closed `[…]` class. An unclosed `[` and `{…}` are literal (no
  brace expansion). The pattern passed to `GlobProvider::glob(pattern, cwd, platform)` escapes literal metacharacters as
  one-character classes (`[*]`, `[[]`, `[]]`, `[{]`).
- `FsGlob` walks through `VirtualFs`: `*`/`?`/`[…]` never cross a separator; `**` matches zero or more directories and does
  not follow symlinked directories; a final `**` means `**/*`. Names starting with `.` match only when the pattern component
  starts with `.`. A trailing separator keeps directories only. Matching is case-sensitive on Unix and case-insensitive on
  macOS and Windows. Results are sorted, deduplicated, and keep the literal prefix as typed (`./*.md` → `./c.md`,
  `/abs/*.md` → `/abs/c.md`); on Windows, `\` joins matched components when the pattern used `\`.
- Errors: `no match: <pattern>` (the expanded word) and `invalid pattern: <pattern>: <reason>` both point at the word.

## 4. Built-in Commands (v1.0)

Flags are parsed per command with `clap` (`try_parse_from`), so `-rf` is equivalent to `-r -f` and `--help` prints usage in the Output tab.
"Output" below means command stdout, routed according to §10.

| Command | Supported flags / args | Semantics & notes |
|---|---|---|
| `cd [dir]` | `-` (previous dir) | No arg → home. Changes the Explorer cwd and triggers LoadDir. |
| `pwd` | — | Prints the normalized cwd (status line). |
| `ls [paths…]` | `-l -a -h -1 -R`(depth ≤ 3) | Without `-l`/`-R`/`-1`, `ls [DIR]` shows DIR in the Explorer like `cd` (`-a` toggles hidden). `ls -la`, `-R`, `-1`, file operands or several operands print to Output. |
| `find [path…] [expr]` | `-name <glob> -iname <glob> -type f\|d\|l -maxdepth N -mindepth N -size [+-]N[ckMG] -newer <file>` | Walks through `VirtualFs` (T037). Respects no ignore files by default; `--gitignore` applies `.gitignore` rules (`ignore` crate matcher). |
| `grep <pattern> [paths…]` | `-r -i -n -l -c -v -w -F -E`(default regex) `--include <glob> --exclude <glob> -m N` | Uses `grep-regex` + `grep-searcher`. Binary files are skipped. Output is `path:line:text`. |
| `du [paths…]` | `-s -h -a -d N` | Apparent size. Hard links are counted once (Unix inode set). |
| `dd` | `if= of= bs= count= skip= seek= status=none\|progress` | Regular files only (A11). `bs` suffixes `K M G`. |
| `cp <src…> <dst>` | `-r -n -f -v -p`(preserve mtime/perm) `-i`(default on conflict → prompt) | Uses `fs_extra` / `std::fs::copy`. Records an `FsOp::Copy`. Copying a dir without `-r` is an error. |
| `mv <src…> <dst>` | `-n -f -v -i` | `rename` first. On a cross-device error it copies to a temporary sibling of the target, verifies it, renames it over the target, then deletes the source; the destination is never removed before that. Records `FsOp::Move`. |
| `rm <path…>` | `-r -f -v --permanent --trash` | Trash first (`delete_mode`). If the trash is unavailable, `trash_fallback` applies. **`-f` = immediate permanent delete, no prompt, not undoable.** Root guards always apply (adr/0007, adr/0017). Records `FsOp::Trash` / `DeletePermanent`. |
| `mkdir <dir…>` | `-p -v` | Creating a dotdir on Windows sets the HIDDEN attribute. |
| `touch <file…>` | `-c` (no create) | Creates the file or updates its mtime (`filetime` crate). Dotfile → HIDDEN on Windows. |
| `tar` | `-c -x -t -z -f <archive> -C <dir> -v` | `tar` + `flate2`. `-z` is also inferred from `.tar.gz`/`.tgz`. |
| `zip <archive> <paths…>` | `-r -q` | `zip` crate, deflate. |
| `unzip <archive>` | `-d <dir> -l -o -n` | Rejects entries that escape the target dir (zip-slip guard; tar gets the same guard). |

Shared conventions:
- Conflicts without `-f`/`-n` open a `ConfirmState` (overwrite / skip / all / cancel).
- Every builtin accepts the `ExecContext { cwd, selection, cancel: Arc<AtomicBool>, show_hidden, platform }`.
- Exit status is modeled as `CommandOutcome { status: Ok | Err(code), stdout: Vec<String>, effects: Vec<UiEffect>, journal: Option<Transaction> }`.
- Partial failure (some sources failed) still journals the successful ops and reports `n failed` with details in Output.

### Execution details (T032, `clifexp_engine::{exec, builtins, journal}`)
- `exec::execute(line, &ExecContext) -> CommandOutcome` runs parse → v1.0 gate (`single_command`) → expansion → dispatch with the
  standard registry. `Registry::new(&'static [Builtin])` makes another table (tests). The command name is expanded first, so an unknown
  command is reported before its operands are globbed. A leading `:` on the name is dropped (`:cp`, `: cp`); an empty line or a lone `:` is a no-op.
- `ExecContext { fs: Arc<dyn VirtualFs>, cwd: VPath, home, platform, vars, selection, show_hidden, config: ExecConfig, cancel: Arc<AtomicBool>, prompter, trash: Arc<dyn TrashBackend>, oldpwd, utc_offset_secs }`.
  `trash` defaults to `NoTrash` (always unavailable); the app's `RunCommandHandler` injects `SystemTrash` (T036).
  `ExecConfig` is the command view of the config (`delete_mode`, `trash_fallback`). `ctx.path(operand)` is step 4 of §3.
- `CommandOutcome { command_line, status: Status::{Ok, Err(code)}, stdout, stderr, warnings, help, error_span, effects: Vec<UiEffect>, journal: Option<Transaction> }`.
  `warnings` (T036, `Output::warn`, prefixed `<cmd>: `) are non-fatal notices such as a bypassed trash.
  `command_line` is the trimmed line; `error_span` is a byte span in the untrimmed line (parse, gate, expansion and unknown-command errors).
  `help` is set for `--help` output, which routing always sends to the Output tab. `UiEffect` (v1.0 so far): `ChangeDir(path)`, `Reload`, `SetShowHidden(bool)`.
- Exit codes: parse/gate error 2, expansion error 1, unknown command 127, usage error 2, I/O or other failure 1, cancelled 130.
  A builtin that reports failures through `Output::fail` and still returns `Ok` ends with status 1; its recorded ops are still journaled.
- Builtins implement `BuiltinArgs` (a clap derive struct plus `NAME`, `ALIASES`, `SUMMARY`, `MUTATES` and `run`) and are registered with
  `Builtin::of::<T>()`. Every builtin gets only a long `--help` (`-h` stays free for `ls -h`/`du -h`) and no `--version`; clap colors are off.
- Usage errors follow coreutils: `<cmd>: unrecognized option '--x'`, `<cmd>: invalid option -- 'x'`, `<cmd>: extra operand 'x'`,
  `<cmd>: missing operand`, otherwise clap's first message line; all followed by `Try '<cmd> --help' for more information.`
  (`--x=v` is reported as `'--x'`, which is what clap gives.)
- Completion/help metadata: `Builtin::{usage, help, arg_spec}`. `ArgSpec` lists flags (short, long, value name, help) and operands; an
  operand is `Path` for clap `ValueHint::{AnyPath, FilePath, ExecutablePath}`, `Dir` for `DirPath`, otherwise `Text`.
- Journal: `Journal::record(tx)` assigns ids 1, 2, …; `render_log(utc_offset_secs)` gives `#<id> HH:MM:SS  <command line>` and one indented
  line per op (`create  dir /p`, `copy    a -> b`, `move    a -> b`, `trash   /p`, `delete  /p (permanent)`), or `journal is empty`.

## 5. UI Commands & Context Matrix

| Command | ExplorerNormal | ImageModal | DocumentTab |
|---|---|---|---|
| `:next` / `:n` | cursor down 1 | next image | next tab |
| `:prev` / `:p` | cursor up 1 | previous image | previous tab |
| `:open <file>` | image → modal, doc → tab, dir → cd | replace the modal image (non-image → open it as a tab and close the modal) | open in a new tab |
| `:close` / `:q` | confirm, then quit | close modal | close tab |
| `:quit` / `:qa` | confirm, then quit | same | same |
| `:tab <n>` | go to tab n | close modal, go to tab n | go to tab n |
| `:tab <file>` / `:tabnew <file>` | doc → new tab; image → modal; unsupported → error; bare `:tabnew` → usage error (FR-1.2b) | doc: close modal, open in tab; image: replace modal image | doc → new tab; image → switch to tab 1 + modal |
| `:tabclose` | error (Explorer can't close) | — | close active tab |
| FS builtins | run, refresh list | run on a worker, refresh the list behind the modal | run against the **Explorer cwd** |
| `/<query>` | live fuzzy filter of the list (`nucleo-matcher`) | filter the gallery list (n/p cycle within matches) | search and highlight as you type (smart case); `Enter` keeps it, `Esc` clears it; `n`/`N` jump with wraparound (T052) |

Other UI commands (v1.0): `:toc`, `:page <n>`, `:export txt [path]`, `:sort <name|size|mtime|ext> [rev]`,
`:hidden [on|off]`, `:reload`, `:help [cmd]`, `:settings [next|prev]` (T059), `:log` (session journal), `:messages` (message history),
`:zoom <in|out|fit|width|page|10-800>`, `:rotate`, `:fullscreen` (image modal, T047; PDF Page view zoom & rotate, T129/T131), `:window [file]` (desktop image and document windows, T123).
v1.1 (T125, T130): `:cut`, `:copy`, `:paste` (OS file clipboard on desktop, internal staged list otherwise; runs engine `cp -r`/`mv`), `:trash` (runs engine `rm --trash` on the focused item, with `-r` for a folder, so it goes to the trash even when `delete_mode = "permanent"`; the Delete key and the Move to Trash menu entries run the same command; if the trash is unavailable, `trash_fallback` applies as for `rm`, adr/0017), `:search-home <query>` (streams up to 1,000 home-folder matches into the output panel with reveal-on-open links), `:print [file]` (prints the original PDF unchanged via XDG Desktop Portal `Print` on Linux desktop with a CUPS IPP fallback dialog, or direct CUPS IPP with a confirmation naming printer and host in the TUI; respects `CUPS_SERVER`; CUPS jobs are submitted once with Create-Job + Send-Document and reconciled, never resent; `ipps://`, `https://`, port 443, an unparseable `CUPS_SERVER` and `CUPS_ENCRYPTION=Required|Always` on a remote TCP server are refused with the reason shown, see adr/0028).
v1.5: `:mark <glob>`, `:unmark [glob]`, `:undo`, `:redo`, `:bookmark`, `:jump`, `:bookmarks`, `:yank path|content`,
`:git diff [path]`, `:git log [path]`, `:extract [dest]`, `:sort <col>` (table viewer).
v2.0: `:vsplit [n]` (alias `:split`), `:only`, `:jobs`, `:kill <id>`, `:diffimg`.
v2.5 (Remote Extension): `:connect <ssh-alias|sftp://…|s3://…>`, `:disconnect [name]`, `:remotes`. URI operands are accepted by `cd` and the file builtins, so `cp ./a.txt sftp://prod-web/srv/` uploads. Password/passphrase prompts appear masked in the CLI bar (FR-6.2, filesystem-platform.md §10).

### UI command table (T040)

- **Routing.** `ui_commands::dispatch` runs in `update()` before any worker. The verb is the first word with an optional
  leading `:`. An engine builtin name always goes to the engine, so `:cp a b` and `cp a b` stay the same command (§1).
  Otherwise a name from the UI table runs here, with or without the `:`. A `:`-prefixed v1.5/v2.0/v2.5 name
  (`:mark`, `:undo`, `:git`, `:vsplit`/`:split`, `:only`, `:jobs`, `:kill`, `:diffimg`, `:connect`, …) shows
  the info message `:<name> is available in <release>`. Anything else (including a lone `:`) goes to the engine, which
  reports unknown commands. The rest of the line is one operand: surrounding `"…"`/`'…'` quotes are stripped, so
  `:open my notes.md` works without quoting.
- **Table.** `:next`/`:n`, `:prev`/`:p`, `:open [file]`, `:close`/`:q`, `:quit`/`:qa`, `:tab <num|file>`,
  `:tabnew <file>`, `:tabclose [num]`, `:sort <name|size|mtime|ext> [rev]`, `:hidden [on|off]`, `:reload`,
  `:help [cmd]`, `:messages`, `:log`, `:window [file]` (T123), `:toc`, `:page <n|+k|-k>` (T056: page starts of PDFs), `:export txt [path]` (T056, previews-and-renderers §3), `:print [file]` (T130, adr/0027 §4), `:zoom <in|out|fit|10-800>`, `:rotate`, `:fullscreen`, plus the keymap aliases `:top`, `:bottom`,
  `:pagedown`, `:pageup`, `:back`, `:forward`, `:cancel`, `:search-next`, `:search-prev`. Every `Action::cli_command()`
  is checked against this table and the engine registry. For each context, every bound key is checked to change the
  state exactly as its command does. The exceptions are listed in the test (`CONTEXT_REMAPS`): Ctrl+Tab in the
  Explorer and modal (`:next` moves the cursor or image there), half-page keys (`:pagedown` is a full page), and
  `j`/`k` scrolling in a document (`:next` switches tabs there).
- **File operands.** `:open <file>`, `:tab <file>` and `:tabnew <file>` resolve the path against the Explorer cwd (`~`
  expands) and emit `Effect::ResolveOpen`. The open worker stats the path (following links) and classifies regular files.
  It answers `AppEvent::OpenResolved` with Directory, Special or File{target, size, dims}, or with the error
  `no such file or directory: <file>`. The answer shares the `open_req` slot, so only the latest open applies.
  The request is "in a tab" for `:tab`/`:tabnew` and for any request made while a document tab is active:
  - A directory, archive, binary or special file in a tab gives `cannot open <kind> in a tab: <file>`, and nothing else changes.
  - Outside a tab, a directory is a `cd`, an archive shows the v1.0 peek message, and a binary shows its info message.
  - Docs and data open or focus their tab (closing the modal). Images open the floating modal, replacing the current
    image when it is already open. From a document tab, focus first moves to tab 1.
  - Desktop (adr/0023, T074): docs and data open or focus their **document window** instead of a tab, for `:open`, `:tab`
    and `:tabnew` alike. The window starts in the preview pane's view mode; a 9th window (document and image windows
    together) gives `too many windows`. With `image.open_in = "window"`, images open in an image window (T123).
    `:toc`, `:reload`, `:zoom`, `:rotate` and `:close` typed in the main window act on the most recently focused window, or give
    `no document window is open`. `:view formatted|source|page|text|toggle` (T069, T129, T131) sets the view mode of the preview pane (desktop, and the TUI
    Explorer tab), the focused PDF document window (`page`/`text`/`toggle`), or the active document tab (TUI, where `:zoom` and `:rotate` also act on an active PDF Page-view tab). Source-only files give
    `only source view is available`; a bad argument gives `Usage: :view <formatted|source|page|text|toggle>`.
  - `:window <file>` (T123, desktop) resolves like `:open` and opens an image in an image window and a document in a document
    window. A directory, special file, archive or binary gives `cannot open <kind> in a window: <file>`. A bare `:window` opens the
    Explorer selection in a window, or moves the modal's image into one; elsewhere it gives `Usage: :window <file>`. The TUI gives
    `windows need the desktop app`.
  - The gallery holds the cwd's images only when the image is listed in the cwd. Otherwise it holds just that image;
    T048 owns galleries built from other directories.
- **Bare forms and errors.** `:tab` gives `Usage: :tab <num|file>`. `:tabnew` gives the FR-1.2b usage line. `:tab <n>` is
  strict: `no tab <n>` when n is 0 or past the last tab (`Alt+9` keeps its "last tab" meaning). `:tabclose` on the
  Explorer, or `:tabclose 1`, gives `cannot close Explorer`. In the image modal, a bare `:tabclose` does nothing.
  A bare `:open` opens the Explorer selection, and outside the Explorer it gives `Usage: :open <file>`. UI command
  errors also go to `:messages`.
- **`:help [cmd]`.** A bare `:help` (or `?`) opens the Help tab, or focuses it. `:help <cmd>` opens it scrolled to that
  command's section: a builtin name or alias first (`:help cp`), else a UI command name or alias (`:help page`,
  `:help :n` → `:next`); a leading `:` looks only at UI commands. An unknown name gives `no help for '<cmd>'`.
  `<builtin> --help` still prints clap's full help in the Output tab (T057).
- **`:messages` / `:log`.** These reuse the Output tab with a `$ :messages` / `$ :log` header. Message lines are
  `info|warning|error: <text>`. When there is nothing to show, the status line says `no messages` /
  `journal is empty`.
- **`:sort`, `:hidden`.** These go through the same paths as `AppEvent::SetSort` and `ToggleHidden`, reloading with the
  selection kept. `:hidden on|off` does nothing when the setting is already in that state. `:reload` reloads the
  Explorer (with a forced git refresh) from any context.

### Completion (T041)

- **Provider.** `clifexp_engine::complete::complete(line, cursor, env, lister)` is a pure function. It scans the text
  before the cursor with the lexer's quoting rules (`'…'`, `"…"`, backslash escapes, and the Windows escape subset), and
  resets the word index after `;`, `|` and `&`. The result is `Ready(Completion{start, end, typed, common, candidates,
  total})` or `NeedsListing{dir, hidden}`:
  - Word 0 gives builtin names. A leading `:` gives UI commands instead, so `c` → `cd`, `cp`.
  - A word starting with `-` (before `--`) gives the flags of the current builtin from `Builtin::arg_spec()`:
    `-s`, `--long`, and `-name` for `SINGLE_DASH_LONGS`.
  - Anything else is a path. The text after the last separator is the prefix. The directory part resolves against the
    cwd (`~` expands), and directories get a trailing separator.
  - Builtins whose operands are all `DirPath` (`cd`, `mkdir`) only offer directories.
  - Hidden entries are offered only when the prefix starts with `.`. Matching is case-insensitive on Windows only.
  - The list is capped at `MAX_CANDIDATES` (200): directories first, then case-folded name order, picked with
    `select_nth_unstable`. `common` and `total` cover every match.
  - `DirLister::entries` borrows names, so only the shown candidates are allocated.
- **Insertion.** `render(value, kind, finished)` keeps a leading `~/` unquoted and quotes the rest with `syntax::quote`.
  An unfinished common prefix keeps its quote open (`'my f`) so the next Tab can continue it. A finished command, flag
  or file gets a trailing space; a directory does not, so Tab can continue into it. `apply` replaces only
  `start..cursor`.
- **State.** `CliState::completion: Option<CompletionView>` is recomputed in `update()` after every edit in Command mode.
  The live view is skipped when the current word is empty, and an exact single command or flag match is hidden.
  - **Listing.** When the directory is the cwd (and hidden files are not needed, or are shown), the cached Explorer
    listing is used synchronously: 0.8 ms for 10k matches in release. Any other directory emits
    `Effect::ListCompletions`, answered by `AppEvent::CompletionsListed`. That runs off-thread, capped at 50k entries,
    keeps only the latest request (`listing_req`), and caches the result for one directory.
  - **History.** History lines containing the word (newest first, at most 3) are listed with their age. History now
    records `Instant`s (`push_history_at`), and `relative_age` formats them.
  - **Keys:**
    - `Tab` extends to the common prefix when that adds text. Otherwise it accepts the highlighted row (the first one by
      default; the ghost text shows what it would insert). A Tab with no view first only lists an ambiguous set,
      bash-style.
    - `↑/↓` move the highlight while the popup is visible. Otherwise they browse history by prefix, as before.
    - `Enter` applies a moved highlight (a candidate or a whole history line) and then runs.
    - `Esc` closes the popup first; a second `Esc` leaves the CLI.
    - `AppEvent::AcceptCompletion(row)` accepts a clicked row.
- **Desktop.** The ghost text is weak text after the cursor in the wrapped galley, with `Tab accept · Esc cancel` at the
  right. The popup is an `egui::Area` pivoted bottom-left at the CLI panel's top edge, aligned with the prompt (so it is
  never over the sidebar), and at most 560 px wide. It has COMMANDS / FLAGS / DIRECTORIES / FILES sections (directory
  item counts come from the Explorer's child counts), a HISTORY section with relative ages, the typed text highlighted,
  an 8-row window that follows the selection, `… N more`, and the footer `Tab complete · ↑↓ select · Enter run`.
- **TUI.** The status line shows up to 8 candidates with the highlighted one reversed, plus `(+N more)`. The CLI line
  draws the ghost text in the hint style.

## 6. Selection (v1.5)

- `Space` toggles the entry under the cursor. `:mark <glob>` adds matches in the cwd. `:unmark` clears everything; `:unmark <glob>` clears matches.
- The selection is a set of absolute paths, cleared on `cd` (config `keep_selection_on_cd = false`).
- When the selection is empty, `$SEL` expands to the entry under the cursor only if `sel_fallback_to_cursor = true` (default **false**, which is safer).

## 7. Chaining (v1.5)

`a && b` runs b only if a succeeded. `a ; b` always runs b. UI-affecting builtins (`cd`, `:open`, `:tab`) may appear in a chain. `cd` updates the
cwd for the **following** commands in the same chain (e.g. `mkdir -p dist && cp *.pdf dist/ && cd dist`). Execution is sequential on one worker, and the
explorer refreshes once at the end. Every mutating command in a chain is journaled as **one** transaction, so
`:undo` reverts the whole line.

## 8. Background `&` (v2.0)

`<list> &` enqueues the list as a job and returns at once with `[job 3] started`. Progress is reported per
job as `(done_bytes, total_bytes)` when the total is knowable via a pre-scan, otherwise as a file counter. See architecture.md §5.

## 9. Fuzzy Palette & Undo (v1.5)

- Palette: a floating list (at most 10 rows) above the CLI line. Candidates are builtins and UI commands first, then
  flags of the current command, then paths relative to the cwd for path-typed args. Ranking uses `nucleo-matcher`.
  `Tab`/`↓` move, `Enter` accepts, `Esc` dismisses (the CLI keeps focus).
- Undo: a `Transaction` stack (session-scoped, at most 100). Inverses: Copy → trash the copy, Move → move back,
  Create → trash it if still empty/unchanged, Trash → restore from trash (via the `trash` crate's restore API on
  Linux/Windows; on macOS restore relies on the recorded trash path). `DeletePermanent` cannot be undone, and `:undo` says so. Remote operations (v2.5) are journaled as non-undoable, and `:undo` gives `cannot undo remote operation` (FR-6.4).
  Before applying an inverse, the engine verifies preconditions (the destination doesn't exist, the source is unchanged). On a mismatch it refuses and leaves the stack intact.

## 10. Output Routing (adr/0006, adr/0021)

| stdout lines | Destination |
|---|---|
| 0 | Status line `✓ <command>` (info) |
| 1 | Status line (info) |
| ≥ 2 or `--help` | **Output panel** above the CLI line (T050): it keeps the last result, titled `$ <command line>` |
| more than 10 000 | The reusable **Output tab** (header `$ <command line>`), with the status `N lines: opened in the Output tab` |
| errors | Status line (error, sticky until next key); with 2 or more error or output lines the details go to the panel too |

The Output tab is a normal document tab: it is scrollable, `/` search works, and `:export txt` saves it. It is still used for
`:messages`, `:log`, very large results and results moved there from the panel (`t`, `:output tab`).

Output panel as built (T050): the CLI input stays one line. A result opens the panel and gives it focus (key context
`OutputPanel`); the Explorer or document stays visible above it. In the TUI the panel takes a title row plus `height` rows
between the viewport and the status line (default 10, at least 3, and the view keeps at least 3 rows); the desktop draws it as
a resizable bottom panel above the CLI bar (drag its top edge; the row count is kept in step with the state). The height is
kept for the session, also after the panel closes. Result lines are typed: the builtin's links (path, file:line) plus any
`http://`/`https://` address found in a line (`OutputTabState.urls`, trailing `.,;:!?)]}'">` dropped; the platform only
opens http(s) addresses, through `webbrowser`, never a shell). `:output [close|tab|copy [all]|select|browse|rerun|grow|shrink]`
gives every panel action a command; keys are listed in ui-layout-and-state.md §6. A running command shows `Stop` (the same as
`Ctrl+C`/`:cancel`), a finished one `Re-run`; re-running while a command runs warns `a command is running; Ctrl+C stops it`.
Copies go to the system clipboard: the desktop through egui, the TUI through an OSC 52 escape sequence written after the frame.
`grep -n` results are rendered so that `Enter` on a result line opens that file at that line (T058).

Result links as built (T058): while the Output tab has result links (grep, find, du) it shows a line cursor (the TUI reverses
the row, the desktop fills it with the selection colour). It starts on the first result; `j`/`k`, `Ctrl+d`/`Ctrl+u`,
`PageDown`/`PageUp`, `g g`/`G` move it instead of scrolling, the view follows it, and `n`/`N` or a live `/` search put it on
the match. `Enter` (`Action::OpenLink`, also `:open` without an argument) opens the link on the cursor line through the
normal open resolution (`OpenMode::Link(line)`):
- A file with a line number opens in the TUI in a tab (desktop: a document window, or focuses its window) centred on that
  line. A new Markdown or HTML host opens in Source mode so the line is exact; an open host keeps its mode and maps the line.
  The line is kept in `DocView.target` until the first complete render arrives and is the worker's highlight hint.
- A file without a line number opens like `:open` (images in the image modal, archives and binaries report as usual).
- A directory becomes the Explorer folder and the Explorer tab is focused.
- A line without a link reports `no result on this line`.
The TUI status bar adds `Enter: Open Result`; on the desktop a click moves the cursor and a double-click opens the result.
Output without links or web addresses scrolls as before. The same cursor and `Enter` work in the output panel, where the
cursor is always shown while the panel has focus.

### Navigation builtins (T034, `clifexp_engine::builtins::nav`)
- `cd [DIR]`: no DIR → `ExecContext.home`; `-` → `ExecContext.oldpwd` (the top of the Explorer's Back history), printed like bash, or
  `cd: OLDPWD not set`. The target must exist (`cd: <dir>: no such file or directory`), be a directory after following links
  (`cd: <dir>: not a directory`) and be listable (`cd: <dir>: permission denied`). Success emits `UiEffect::ChangeDir`.
- `pwd` prints `ExecContext.cwd` (one line → status line).
- `ls` (changed 2026-12-23 at the user's request) has two modes. **View mode** (none of `-l`, `-R`, `-1`; zero operands or one
  directory operand) prints nothing and drives the Explorer like `cd`: `ls DIR` checks DIR exactly like `cd` (same errors) and emits
  `UiEffect::ChangeDir` (a bare `ls` or `ls .` emits `UiEffect::Reload` instead), and `-a` emits
  `UiEffect::SetShowHidden(!show_hidden)` (toggle) in addition. **List mode** (`-l`, `-la`, `-R`, `-1`, a file operand or several
  operands; no PATH means `.`) prints one name per line to Output: file operands first, then each directory
  under a `<operand>:` header when there are several operands or `-R`, blocks separated by an empty line. Names are sorted
  case-insensitively; `-a` adds names starting with `.` (no `.`/`..` entries). `-l` prints `perms size YYYY-MM-DD HH:MM name` with aligned
  columns (T022 `format_perms`; bytes, or `format_size` with `-h`; local time from `ExecContext.utc_offset_secs`) and `name -> target`
  for links. `-R` descends at most 3 levels below each operand and does not follow symlinked directories. Missing or unreadable
  operands are reported (`ls: <op>: <reason>`) and the rest is still listed (status 1). Output is always one entry per line.

### File builtins (T035, `clifexp_engine::builtins::{fileops, copy}`)
- `cp`/`mv` take `SOURCE... DEST`. One operand: `missing destination file operand after '<x>'` (usage). Several sources need an existing
  directory DEST (`target '<dest>' is not a directory`). A source goes to `DEST/<name>` when DEST is a directory.
- Conflicts: `-n` never overwrites, `-f` overwrites without asking (unless `-i` is also given), the default and `-i` ask
  `overwrite '<path>'?` with yes/no/all/cancel (`PromptRequest::with_all`); All overwrites the rest silently, Cancel stops the command
  (status 130). With no interactive prompter (`NoPrompter`) the answer is No, so nothing is overwritten.
- Copies go through 1 MiB chunks into `.<name>.clifexp-part` next to the destination, then a rename; cancellation is checked per chunk,
  and a cancelled or failed copy removes the part file. `cp` follows links for operands without `-r`; with `-r`/`-R` links are copied as
  links (`VirtualFs::symlink`). `-p` keeps the mtime and permissions (`VirtualFs::set_permissions`). Errors inside a tree are reported and
  the rest continues. One `FsOp::Copy { from, to }` is journaled per source that created something. `-v` prints `'src' -> 'dst'`.
- `cp` refuses a directory without `-r` (`-r not specified; omitting directory '<x>'`), a directory into itself, and the same file.
- `mv` renames. On `CrossesDevices` it first applies the same-device rules (a directory onto a non-empty directory: `directory not empty`;
  a directory onto a non-directory: `not a directory`; nothing is touched), then copies the tree (links as links, attributes kept) to a
  uniquely named temporary sibling of the target and verifies the copied byte count against the source size. Only a verified copy is
  renamed over the target, and only then is the source deleted. On any failure (copy error, cancel, size mismatch, final rename) only the
  temporary copy is removed and source and destination stay as they were; the temporary path never reaches the journal or the messages
  (filesystem-platform.md §8). A rename
  where source and destination are the same file (case-only rename on case-insensitive file systems) goes through a temporary name.
  It refuses moving a directory into itself and overwriting a directory with a non-directory. Journals `FsOp::Move`; `-v` prints `renamed '…' -> '…'`.
- `mkdir` journals `FsOp::Create { kind: Dir }` for every directory it creates; `-p` creates the missing ancestors and accepts existing
  directories. `touch` creates empty files (`create_new`, journaled `Create { kind: File }`) or sets atime/mtime to now on existing files
  and directories (not journaled, `UiEffect::Reload`); `-c` skips missing files. `LocalFs` hides dot names on Windows when it creates them.
- `VirtualFs` gained default methods `symlink` and `set_permissions` (Unsupported unless a backend implements them; `LocalFs` does), and
  `LocalFs::set_times` now works on directories and read-only files.

### Remove builtin (T036, `clifexp_engine::builtins::rm`, `clifexp_platform::trash`)
- Flags: `-r`/`-R`, `-f`, `-v`, `--permanent`, `--trash` (conflicts with `--permanent`, a usage error), `--no-preserve-root`. `rm --help`
  states that `-f` is permanent and not undoable (adr/0017).
- Mode: `--trash` → trash (even with `-f` or `delete_mode = "permanent"`); else `-f` → permanent, never asks; else `--permanent` or
  `delete_mode = "permanent"` → permanent, and each **directory** operand asks `Permanently delete '<op>' and everything in it?`
  (files are not asked, like GNU without `-i`); else trash.
- Per operand: `symlink_metadata` (links are removed, never followed). Missing → `rm: <op>: no such file or directory`, silent with `-f`;
  `rm -f` with no operands is a no-op, `rm` alone is `missing operand`. A directory without `-r` is `rm: <op>: is a directory` in every mode.
- Guards run before anything else and also with `-f`/`--trash`: `rm: refusing to remove '<op>': it is a root directory | it is the home
  directory | it is the current directory | it contains the current directory (use --no-preserve-root to override)`. `protection(path,
  home, cwd, platform)` compares the lexically normalized operand, then again the real path (canonical parent + name for a link, so an
  alias such as `link/sub` is caught while `rm link` removes only the link). Roots: `/`; on Windows `X:\` and `\\server\share`, also in
  `\\?\` form. Windows and macOS compare case-insensitively. `--no-preserve-root` lifts every guard.
- Trash: only when the backend has `VfsCaps::TRASH`; otherwise, or when `TrashBackend::trash` fails, `trash_fallback` applies:
  `prompt` asks `Trash unavailable on this filesystem. Permanently delete <op>?` (the frontends render the `[y/n]` keys, so `[y/N]` is
  not part of the text; No/Esc keeps it), `permanent` deletes and adds the warning `rm: trash unavailable; permanently deleted '<op>'`,
  `error` fails with `rm: <op>: trash unavailable`. Prompts offer All/Cancel when there are several operands; All answers the rest of
  that prompt kind, Cancel stops (status 130).
- Permanent deletion walks the tree depth-first through `VirtualFs` (cancel checked per entry), reports each failure and goes on; an
  operand is journaled `FsOp::DeletePermanent` only when it is fully gone. Trash journals `FsOp::Trash { original, trash_id }`.
  Anything removed (even partially) emits `UiEffect::Reload`. `-v` prints `trashed '<op>'`, `removed '<op>'`, `removed directory '<op>'`.
- `TrashBackend` (`clifexp_platform::trash`): `SystemTrash` wraps `trash::delete` (`trash = "=5.4.2"`, kept as is: no RUSTSEC advisory
  on 2026-12-23, so no fork) and returns `TrashedItem { id }` = Unix seconds just before the call; T077 matches it with the original
  path against `os_limited::list()` `time_deleted`. `NoTrash` always fails (`Unsupported`).
- Routing: warnings go to `:messages` (Warn), are appended to the Output tab when it is shown, and the first warning replaces the
  success status message (warning level).

### Search builtins (T037, `clifexp_engine::builtins::{find, grep}`)
- Both walk through `VirtualFs` (`read_dir_sorted`, names sorted case-insensitively, hidden names included) instead of `walkdir`, per
  adr/0015. grep reads through `VirtualFs::open_read` + `grep_searcher::Searcher::search_reader`; `find --gitignore` reads `.gitignore`
  files through `VirtualFs` and feeds the lines to `ignore::gitignore::GitignoreBuilder::add_line`. Cancellation is checked per entry,
  per file, and per read (a reader wrapper fails once the flag is set), so `grep -r` over 10k files stops well within 100 ms.
- Result lines carry `OutputLink { line, path, line_number }` (`Output::link_line`, `CommandOutcome.links`; `line` indexes `stdout`).
  The core copies them to `OutputTabState.links` shifted by one for the `$ <command>` header (T058 opens them).
- Results are collected in memory and delivered with `CommandDone` (no live streaming in v1.0); after `MAX_RESULT_LINES` (100,000)
  result lines the command stops with the warning `<cmd>: output truncated after 100000 lines`. Cancelled runs keep their partial output.
- `BuiltinArgs::SINGLE_DASH_LONGS` (also `Builtin::single_dash_longs`, for T041 completion) maps GNU single-dash long options
  (`-name` → `--name`) before clap parses, so `find` accepts both forms.
- `find [PATH...] [predicates]`: no PATH means `.`. Output is the operand as typed, then `<operand>/<name>` below it (`find` → `.`,
  `./a`; `find src` → `src/a`). Predicates are ANDed (repeatable `-name`/`-iname`/`-size`), `-o`/`!` are not supported. `-name`/`-iname`
  match the base name (the operand text at depth 0) with globset; `*` matches leading dots, `-iname` folds Unicode case. `-type f|d|l`;
  symbolic links are never followed (GNU `-P`), including operands. `-maxdepth`/`-mindepth` count the operand as depth 0.
  `-size [+-]N[ckMG]`: no suffix = 512-byte blocks, the size is rounded up to the unit, `+` more than, `-` less than. `-newer FILE`
  compares mtimes strictly (FILE's links followed). `--gitignore` skips `.git` and paths ignored by `.gitignore` files from the
  repository root (the nearest ancestor with `.git`) down, plus `.git/info/exclude`; deeper files win, `!` re-includes. Errors:
  `find: invalid argument '<x>' to -size`, `find: <op>: <reason>`; unreadable directories are reported and the walk goes on.
- `grep PATTERN [PATH...]`: `PATTERN` is Rust `regex` syntax (`-E` is the default and accepted; `-F` literal; `-E -F` is a usage error).
  Without PATH, `-r` searches `.` and prints names relative to it (`src/a.rs`); `grep -r x .` prints `./src/a.rs` (GNU). Without `-r`,
  PATH is required (`missing file operand (standard input is not supported)`), and a directory operand is `<op>: is a directory`.
  File names are shown with `-r` or several operands. Formats: `[name:][n:]text` (`-n` adds the line number), `-c` `[name:]count`,
  `-l` `name`. Lines are split on LF with an optional CR (CRLF files match `$` and print without `\r`); `-i` and `-w` are
  Unicode-aware; `-v` inverts; `-m N` limits selected lines per file. `--include`/`--exclude GLOB` (repeatable) filter base names of
  all files, operands included. `-r` follows links given as operands but not links met below them; non-regular files are skipped
  (operands: `<op>: not a regular file`). Binary files (a NUL byte) are skipped silently, including matches before the NUL.
  No selected line and no other error → status 1 with `grep: no match`; an invalid pattern is a usage error (status 2).
- New dependencies: `grep-matcher` 0.1.10, `grep-regex` 0.1.15, `grep-searcher` 0.1.18, `ignore` 0.4.35 (all pure Rust, MIT/Unlicense).

### Disk builtins (T038, `clifexp_engine::builtins::{du, dd}`)
- `du [-s] [-h] [-a] [-d N] [PATH...]` (no PATH = `.`; `-s` = `-d 0` and conflicts with `-d`). A rayon `par_iter` scan through
  `VirtualFs` builds an ordered tree (cancel checked per entry); a sequential pass then sums it, so the output and the hard-link
  attribution are deterministic. Sizes are apparent sizes of non-directory entries (a directory's own entry size, 4096 on ext4 and 0
  elsewhere, is not counted, so totals agree across platforms); links are not followed and count their own length. Hard links are
  counted once across all operands, and a repeated link is not printed with `-a`; `VMetadata.hard_link: Option<FileId { dev, ino }>`
  is set by `LocalFs` on Unix when nlink > 1 (None elsewhere). Rows are post-order (children before the directory), `-d N` limits
  printed depth (operand = 0), file operands are always printed. Format: `<size>  <path>` with sizes right-aligned (spaces, not GNU's
  tab, so both frontends align); sizes are KiB rounded up, or `format_size` with `-h`. Paths follow the find rule (`./sub`, `src/x`).
  Each row carries an `OutputLink` to its path. Unreadable directories are reported and still summed as far as possible.
- `dd if= of= [bs=] [count=] [skip=] [seek=] [status=none|progress]`: operands are parsed by hand from clap's raw `OPERAND...`
  (so `--help` still works). Both files are required (no stdin/stdout) and must be regular files; existing non-files, device
  paths (`/dev/...` via metadata, `\\.\...` by prefix) and directories are refused with `dd: <p>: not a regular file`. Numbers take
  `c w b k K KiB M MiB G GiB kB KB MB GB`; `bs` must be 1..=1G. Unknown keys: `dd: unrecognized operand '<x>'` (usage).
  The output is built in `.<name>.clifexp-part` (first `seek×bs` bytes of the old output, zero-padded, then the copied blocks) and
  renamed over the target, which reproduces GNU truncation after the data; the old file's permissions are kept. Cancellation is checked
  per block and removes the part file, leaving the old output untouched. A new output journals `Create { File }`; overwriting emits
  `UiEffect::Reload`. Summary (unless `status=none`; `progress` gives the summary only until v2.0 job progress exists):
  `<n> bytes (<human>) copied, <full>+<partial> records in, <full>+<partial> records out`.
- New dependency: `rayon` 1.12.

### Archive builtins (T039, `clifexp_engine::builtins::{archive, tar_cmd, zip_cmd}`)
- All reading and writing goes through `VirtualFs` (`open_read` gives the seekable reader `ZipArchive` needs; archives are written with
  `tar::Builder` / `zip::ZipWriter::new_stream` into `.<name>.clifexp-part`, then renamed). An existing archive is replaced only after
  `overwrite '<archive>'?`. A new archive journals `Create { File }`; a replaced one emits `UiEffect::Reload`. The archive being
  written (and its part file) is skipped when the cwd is archived.
- Stored names: the operand as typed with `/` separators; `.` components dropped, leading `/`, drive letters and `../` removed, inner
  `..` resolved; `.` alone is stored as `.` (the `tar` crate writes its children as `name`, not `./name`). Directories are walked sorted,
  symlinks are stored as links (zip like Info-ZIP `-y`), Unix modes and mtimes are kept; zip uses deflate and DOS local time built with
  `ExecContext.utc_offset_secs` (2 s resolution).
- `tar -c|-x|-t [-z] -f ARCHIVE [-C DIR] [-v] [PATH...]` (exactly one mode, an ArgGroup). gzip with `-z` or a `.tar.gz`/`.tgz` name on
  create, detected from the magic bytes when reading. `-t` prints names; `-tv` prints `perms size YYYY-MM-DD HH:MM name[ -> target]`.
  `-C` is the source base for `-c` and the (existing) destination for `-x`. `-c` without PATH: `cowardly refusing to create an empty
  archive`. Hard-link and special entries are reported and skipped.
- `zip [-r] [-q] ARCHIVE PATH...`: without `-r` a directory operand adds only its entry; prints `  adding: <name>` unless `-q`.
- `unzip [-l] [-o|-n] [-d DIR] ARCHIVE`: `-l` prints the Info-ZIP table (`Length Date Time Name`, totals `<n> files`). `-d` is created
  (with parents) if missing. Conflicts: `-o` overwrite, `-n` keep, otherwise ask per file with yes/no/all/cancel.
- Extraction (`archive::Extractor`, shared): `safe_relative(name)` refuses empty names, absolute names (`/x`, `\x`, `C:...`) and any
  `..` component (`<entry>: '..' refused (outside the destination)`, `<entry>: absolute path refused (outside the destination)`),
  treating `\` as a separator. Symlink entries are refused when their target is absolute or climbs above the destination counted from
  the link's own directory (`<entry>: symbolic link to '<t>' refused (outside the destination)`). Every parent below the destination is
  checked with `symlink_metadata`: a symbolic link there refuses the entry (`refusing to extract through the symbolic link '<p>'`), which
  also blocks chains such as `x -> .` followed by `x/l -> ../out`; missing parents are created. Each refused entry is reported and the
  rest continues (status 1). Files are written with `create_new` in 64 KiB chunks (cancel checked per chunk; a partial file is removed),
  then mode and mtime are applied; directory mtimes are applied at the end, deepest first. Journal: `Create` for each new top-level
  entry of the destination, or only the destination itself when `unzip -d` created it. Summary line: `extracted <n> entries[ to <dir>]`
  (tar prints names instead with `-v`).
- New dependencies: `tar` 0.4.47 (no default features), `zip` 9.10.1 (`deflate-flate2` only), `flate2` 1.1.11 (miniz_oxide, pure Rust),
  and `time` in the engine for DOS time conversion.

### Execution plumbing (T033, `clifexp_core::{command, state::command_flow}`)
- Enter in command mode first tries the in-process UI commands (`q`, `quit`, `close`, `tab`, `tabclose`, `reload`; T040 adds the rest; a
  leading `:` is ignored). Anything else becomes `Effect::RunCommand(CommandRequest { req, line, cwd, home, show_hidden, config })` with the
  raw line. The run is tracked in `AppState.commands.running`, and `status.active_jobs` follows its length (spinner).
- `RunCommandHandler` (worker) builds the `ExecContext` (backend from `VfsRegistry`, `Vars::from_env()`, the job's cancel flag) and sends
  `AppEvent::CommandDone { req, line, outcome }`.
- Prompts: builtins call `ctx.ask(&PromptRequest)` / `ctx.confirm(prompt)`. The worker's `ChannelPrompter` sends
  `AppEvent::ConfirmRequest { req, request, reply }` and blocks on the reply channel; cancellation or a dropped reply answers `Cancel`.
  `update()` shows `Overlay::Confirm` with `ConfirmAction::Command`: `y` Yes, `n` No, and with `allow_all` also `a` All, `c`/Esc Cancel
  (Esc is No for a yes/no question). A request for a command that is no longer running, or one replaced by a newer request, is answered `Cancel`.
- Ctrl+C (`Action::CancelOrClearMessage`) emits `Effect::CancelCommands` while commands run (warning `cancelling…`); otherwise it clears
  the message. The runtime keeps the tokens of submitted commands. Quitting with running commands asks first and cancels them.
- `CommandDone` routing: `help` → Output tab; any error status or error line → sticky status error (first error line; `Try '…'` hints
  don't count as errors), each error also goes to `:messages`, and when there are ≥ 2 errors or ≥ 2 stdout lines the Output tab gets
  stdout followed by stderr. Success: 0 lines → `✓ <command>`, 1 line → that line, ≥ 2 → Output tab. Output tab lines start with `$ <command>`.
- `error_span` puts `CliErrorCaret { line, start, end }` in `CliState`; both frontends show the line with the span marked in the idle
  CLI bar until the next key.
- A `journal` transaction is recorded in `AppState.journal` and reloads the Explorer. `UiEffect::ChangeDir` navigates (with history);
  otherwise `UiEffect::Reload` or a transaction triggers exactly one reload that keeps the selection.

## 11. Error Message Format

`<cmd>: <path>: <reason>`, for example `cp: ./a.txt: permission denied`, following GNU coreutils conventions. Parse errors
are rendered as `parse error: <msg>` with a caret span in the CLI line until the next keystroke.
