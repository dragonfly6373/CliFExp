# ADR 0026: Desktop OS integration: Open With, file clipboard shared with other apps, Set as Background

- **Status:** Accepted (PO, 2026-12-25, as written; see §PO decisions)
- **Date:** 2026-12-25
- **Follows:** adr/0022 (GNOME Files–style shell), adr/0025 (OS integration without child processes), adr/0017 (trash).
  T125 amends `ui-layout-and-state.md` §1 (sidebar, entry and Folder menus; drops "There is no Open With…"),
  `configuration.md` §3 (bookmarks) and `product-scope.md` §2 (new desktop FRs for v1.1).

## Context
On 2026-12-25 the user asked for these desktop features:
- a sidebar Search Home and Bookmarks;
- in the entry menu: Open With…, Cut, Copy, Move to Trash and Set as Background.

Three of them reach outside CliFExp:
- launching another application;
- exchanging files with other applications through the clipboard;
- changing the desktop wallpaper.

The spec says "There is no Open With…". Each of these is a new OS side effect, so the decision is recorded here.

Constraints:
- **No shell, no child process.** No `sh`, `cmd.exe`, PowerShell, `xdg-open`, `gio`, `gsettings` or `osascript`
  (INSTRUCTIONS §1, product-scope §4, adr/0025 §2). Each feature uses a documented OS API.
- **The static TUI does not change** (adr/0011). Everything here is desktop-only and lives in the `clifexp` desktop crate,
  so `clifexp-tui` gains no dependency.
- New crates must pass `cargo deny`.

## Decision

### 1. Open With…
- **Linux:** the XDG Desktop Portal `org.freedesktop.portal.OpenURI.OpenFile` with `ask: true`, over `zbus` (already in the
  graph through `accesskit`). The portal shows the desktop's own app chooser. If there is no portal, the item is shown
  disabled with the tooltip `needs xdg-desktop-portal`.
- **Windows:** `SHOpenWithDialog` with `OAIF_EXEC`, which shows the system "How do you want to open this file?" dialog.
- **macOS:** there is no system chooser. A submenu lists `NSWorkspace.URLsForApplicationsToOpenURL` (the default app first),
  and the file opens with `NSWorkspace.openURLs:withApplicationAtURL:`.
- Offered for files only, not folders. A failure goes to the status bar as `open with: <reason>`.

### 2. File clipboard, shared with other apps (PO decision 2)
- Cut and Copy put the focused entry, or the selection once T070 lands, on the **OS clipboard as a file list**.
  CliFExp also keeps its own copy of the list for paste.
- Formats written:
  - **Linux:** `text/uri-list` and `x-special/gnome-copied-files` (`copy` or `cut` line, then the URIs), plus the paths as
    `text/plain`. This works on X11 and Wayland.
  - **Windows:** `CF_HDROP` plus the `Preferred DropEffect` format (`DROPEFFECT_COPY` or `DROPEFFECT_MOVE`).
  - **macOS:** file URLs on the general `NSPasteboard`. Finder has no "cut" for files, so other apps paste a cut as a copy;
    inside CliFExp a cut still moves.
- **Paste** (`Ctrl+V`) reads the OS clipboard's file list, so files copied in another file manager paste too, and runs the
  engine's `cp` or `mv` into the current folder. Both are journaled (v1.5 `:undo` applies) and use the engine's existing
  conflict prompts. A cut that was pasted clears the clipboard, as file managers do.
- A cut entry is drawn dimmed until it is pasted or the clipboard changes.
- **Crate choice:** made in T125 after a `cargo deny` check. Candidates are a cross-platform clipboard crate with file-list
  support, `wl-clipboard-rs` for Wayland, and direct `windows-sys` and `objc2` calls. egui's own clipboard handles text
  only.

### 3. Set as Background
- **Linux:** the portal `org.freedesktop.portal.Wallpaper.SetWallpaperFile` (`set-on: background`, `show-preview: true`).
  The desktop shows its own confirmation, so CliFExp does not ask again. When the Wallpaper portal interface is absent
  (such as XFCE without `xdg-desktop-portal-xapp`), CliFExp falls back to `org.xfce.Xfconf` over D-Bus (`xfce4-desktop`
  channel, `/backdrop/.../last-image`) with zero child processes and asks first (`Set sample.png as the desktop background? (y/n)`).
- **Windows:** `SystemParametersInfoW(SPI_SETDESKWALLPAPER, …, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)`.
- **macOS:** `NSWorkspace.setDesktopImageURL:forScreen:options:` on every screen.
- Windows, macOS, and the Linux Xfconf fallback have no system preview, so CliFExp asks first:
  `Set sample.png as the desktop background? (y/n)`.
- Offered for images in formats the OS accepts: png, jpg and bmp everywhere, webp where the OS supports it. A failure goes
  to the status bar.

### 4. Shortcuts (PO decisions 1 and 5)
- `Ctrl+X` and `Ctrl+C` act on the Explorer list. `Ctrl+C` copies only while the file list is focused and no job is
  running; with a job running it still cancels (the global meaning), and `Esc` clears messages.
- `Ctrl+V` pastes. `Delete` moves to trash through engine `rm` (adr/0017). `Shift+Delete` is not bound.
- `Ctrl+Shift+F` opens Search Home, which searches `~` only. The sidebar 🔍 does the same. `/` and the header search keep
  filtering the current folder.

### 5. Structure and testing
- The code lives in a desktop-crate module (`crates/clifexp/src/os/`), with a trait per feature so tests use fakes.
- Calls run off the UI thread; the portal calls are asynchronous D-Bus requests.
- **Tests never touch the user's real clipboard, wallpaper or apps.** Automated tests use the fakes. The real-OS checks
  (paste into another file manager, the wallpaper changes, the chooser opens) are manual and are run by the PO; they are
  listed in T062's carried checks.

## Consequences
- The spec line "There is no Open With…" is removed. The Folder menu's Paste and Add to Bookmarks are enabled in v1.1.
- The desktop gains per-OS code paths that CI can only compile, not exercise. Manual checks per release cover them.
- Linux without a portal (some minimal window managers) loses Open With… and Set as Background, shown disabled with the
  reason. The clipboard does not need the portal.
- The TUI is unchanged; its later bindings for cut, copy and paste would use only the internal list, because OSC 52
  carries text.

## PO decisions (2026-12-25)
1. `Ctrl+C` copies in the focused file list when no job runs; it cancels a running job; `Esc` clears messages.
2. Files are shared with other apps through the OS clipboard, in both directions.
3. Open With… and Set as Background are recorded in this ADR before coding.
4. Search Home searches the home folder only, shortcut `Ctrl+Shift+F`.
5. T125 ships in a new **v1.1** release, between v1.0 and v1.5.
