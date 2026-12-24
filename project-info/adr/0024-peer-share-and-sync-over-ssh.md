# ADR 0024: Peer file sharing and folder sync between CliFExp instances over SSH/SFTP, a browser share over HTTPS, and one-shot share sessions

- **Status:** Accepted (PO decisions 2026-12-24, see §PO decisions)
- **Date:** 2026-12-24
- **Amends:** adr/0016. It adds a **server role** (a CliFExp instance serves a share over SSH/SFTP, or over HTTPS to a browser) and
  peer folder sync to the v2.5 Remote Extension. FTP/FTPS, SMB and WebDAV stay excluded. It also amends `product-scope.md` (new FR-6.6 / FR-6.7),
  `command-language.md` §5, `filesystem-platform.md` §10, `configuration.md` (`[peer]`) and `plans/v2.5-remote-extension.md`.

## Context
The user asked (2026-12-24) for two capabilities between devices that may run different OSes:

- **Send and get files.** One device shares; the other connects with the sharer's IP address and a passcode.
- **Sync a folder recursively**, server → client, client → server, or both ways.

Requirements stated by the user:

- **CliFExp on both sides:** desktop or TUI, so no third-party client has to be supported.
- **Security:** passcode, and/or a self-signed certificate, or a public key.
- **One-shot:** the server closes as soon as the transfer is done.

Options that were researched:

| Option | Why it was not chosen |
|---|---|
| SMB | Needs OS sharing or Samba; port 445 is often blocked; not pure Rust |
| FTP | Sends the password in clear text; breaks across NAT |
| rsync | Not shipped on Windows; there is no mature pure-Rust rsync wire protocol; running the binary would break the no-shell-spawning rule |
| HTTPS between peers | Workable, but would need a custom API and a custom auth scheme. HTTPS is used only for browser access (§8) |
| SSH/SFTP (`russh` + `russh-sftp`, which also has a server side) | Already planned for v2.5 (adr/0016) |

## Decision

### 1. Transports: SSH/SFTP between CliFExp peers, HTTPS for browsers
- Both peers run CliFExp. The **sharer** runs the server and the **peer** connects as the client.
- The transport is `russh` (server) with the `russh-sftp` server handler. It lives in `clifexp-remote`, behind the `remote` feature, on
  the contained tokio runtime (adr/0016 §3–4). The local engine and the UI loop stay tokio-free.
- No legacy SCP. It would need `scp -t` remote-command emulation, and OpenSSH 9+ `scp` already runs over SFTP.
- **Between CliFExp peers, SSH/SFTP is the only transport.** A second peer transport would double the protocol and auth code, and the
  attack surface, for no gain while both ends are CliFExp.
- **HTTPS serves browsers only** (§8): a read-only page to save files and to review Markdown live. It reuses the session, passcode
  and lifecycle layers (§3–§5), so it is a second adapter, not a second design.
- Because the server is standard SFTP, OpenSSH `sftp`/`scp` clients also work against a share. This is a fallback, not a supported
  path, and it works only with passcode or public-key auth.

### 2. Server identity: a pinned host key (the "self-signed certificate")
- Each install has one Ed25519 host key, created on first share at `<config_dir>/peer/host_ed25519` (mode 0600; user-only ACL on Windows).
- The share produces a **share string**, and on the desktop also a QR code:
  `clifexp://<host>:<port>?fp=SHA256:<base64>&code=<passcode>`. With public-key auth it has no `code`.
- A client that connects from a share string **pins `fp`**. It refuses any other host key before it sends a credential.
- A client that types `host:port` by hand gets the fingerprint shown as a short word list. The user must confirm that it matches the
  sharer's screen. No silent trust on first use.

### 3. Client authentication: passcode, public key, or both
| Mode | Mechanism | Use |
|---|---|---|
| `code` (default) | One-time passcode via SSH keyboard-interactive | Quick one-off sharing |
| `key` | Client Ed25519 key listed in `<config_dir>/peer/trusted_peers` (name, key, date added) | Paired devices, repeated sync |
| `code+key` | Both are required (SSH partial success) | High-security mode |

Passcode rules:
- 6 digits shown as `482-913` by default; `[peer] code_length` can raise it.
- Generated with the OS CSPRNG and valid for one session only.
- Expires with the session (default 5 minutes before login).
- 3 failed attempts end the session.
- Compared in constant time, and never written to disk, history, the journal or logs (adr/0016 §7).

Pinning (§2) stops a man-in-the-middle from capturing the code. The encrypted channel and the 3-attempt limit stop guessing.

**Pairing:** after a session authenticated with a code, either side may choose "Trust this device". The two client keys are then
exchanged and added to each other's `trusted_peers`, so later sessions can use `key` mode. Trust can be revoked from the list.

### 4. One-shot share sessions
Lifecycle: `Listening → Authenticated → Transferring → Closed`.

1. **Starting a share** fixes:
   - the shared paths, which form a virtual SFTP root;
   - the mode: `send` (the peer downloads), `receive` (the peer uploads into one target folder) or `sync` (§6);
   - read/write rights, the auth mode, the expiry and the bind address.
2. **Network:** the listener binds to private-network (LAN) addresses only by default; `--bind` overrides this. The port is random unless
   `--port` or `[peer] port` sets one.
3. **First successful login:** the server closes the listener at once. It serves **exactly one** client, and a new share needs a new code.
4. **The session closes**, and the server stops, on the first of:
   - the requested job is complete (all requested files, or one full sync run);
   - either side cancels;
   - it expires before login;
   - it stays idle for 60 s after login;
   - 3 authentication failures.
5. **A dropped connection closes the session at once** (PO, 2026-12-24). The receiver deletes its partial temporary files, and the
   peer needs a new share and a new code. There is no resume across sessions.

### 5. Containment of the shared tree
- The SFTP root is virtual: only the shared paths are visible.
- `..` traversal, absolute paths and symlinks that leave the shared tree are refused. Symlinks are listed but never followed.
- A `send` share is read-only.
- In `receive` and `sync`, incoming files go to a temporary name first, have their BLAKE3 hash checked, and are then renamed into place.
  A name collision follows the receiver's policy: ask, keep both (`name (1).ext`) or overwrite. "Ask" is the default.
  Received files are journaled as `Create` (local, undoable).

### 6. Folder sync
- **The client drives the sync.** The server answers an SFTP extended request `manifest@clifexp` with
  `(path, size, mtime, BLAKE3)` for the shared tree. Hashes are recomputed only when size or mtime changed.
- **Directions** are named from the user's point of view: `server-to-client`, `client-to-server`, `both`.
- **One-way modes** mirror new and changed files. Deleting extra files on the target is off by default. With `--delete`, the user sees a
  dry-run list and must confirm.
- **`both`** uses a **baseline**: the manifest of the last successful run. It is stored on the client per peer fingerprint and folder
  pair, under `<data_dir>/peer/sync/`. The rules:

  | Case | Result |
  |---|---|
  | Changed on one side only | Copied across |
  | Changed on both sides | Both kept; the incoming copy is renamed `name (conflict <peer> <date>).ext` |
  | Deleted on one side, unchanged on the other | Deleted |
  | Deleted on one side, changed on the other | The changed copy is kept |
  | No baseline (first run) | Union of both sides; differing files become conflicts |

- **Every run previews first:** it computes the plan and shows the counts (copy, delete, conflict) before it applies anything.
- **Cross-OS checks** run before any write. They reject or rename:
  - names that collide only by case on case-insensitive targets;
  - Windows reserved names (`CON`, `NUL`, …) and reserved characters (`:*?"<>|`);
  - names in different Unicode forms (NFC vs. NFD) that would collide.

  Modification times compare with a 2 s tolerance (FAT/exFAT). Unix permissions are not synced in v2.5.
- **Transfers** copy whole files (no resume, §4.5). Chunk-level deltas (content-defined chunking with FastCDC + BLAKE3) are a
  later optimisation; they don't change the protocol, because they would be a second extended request.

### 7. Commands and UI (draft names, fixed in T117)
- **Sharing side:**
  `:share [paths…] [--receive <dir> | --sync <dir> --direction server-to-client|client-to-server|both] [--auth code|key|code+key] [--expires 5m] [--port N] [--bind ADDR]`
- **Browser share:** `:share --browser [paths…] [--expires 5m] [--port N]`. The share card shows the `https://` URL, the code and the
  certificate fingerprint.
- **Peer side:** `:peer <share-string | host:port> [--to <dir>] [--delete]`. It prompts for the code (masked, in the CLI bar) when
  needed, and asks for the fingerprint check when there is no share string.
- **Desktop:** the sharer sees a share card with the share string, the QR code, the fingerprint words, the countdown, progress and Cancel.
  The peer sees progress, the sync plan preview and conflict results.
- **TUI:** the same information in a modal, without the QR code. The TUI can host a share, which helps on headless servers.

### 8. Browser share over HTTPS (`:share --browser`)
- **Read-only:** a browser share is always `send` mode. There are no uploads from a browser in v2.5. Plain HTTP is not offered,
  because the passcode would travel in clear.
- **TLS:** a self-signed certificate per install, generated with `rcgen` and stored next to the host key, served by `rustls` with
  `hyper`/`axum` on the contained runtime (rustls only, adr/0011).
  - The browser shows its untrusted-certificate warning. The share card shows the certificate's SHA-256 fingerprint and words, so the
    user can compare them before continuing.
  - The share URL is `https://<lan-ip>:<port>/`, with the same LAN-only bind rule (§4.2).
- **Login:**
  - The page asks for the 6-digit code.
  - Success sets a random 256-bit session cookie (`HttpOnly; Secure; SameSite=Strict`).
  - Only that one browser session is served: requests without the cookie get the login page, and a second login is refused.
  - 3 wrong codes end the share.
- **Page:**
  - Plain HTML and CSS with no framework, plus one small script for the live view.
  - Served under a strict Content-Security-Policy (`default-src 'self'`; no inline script, no remote images).
  - Lists the shared folders and files with their sizes. Clicking a file saves it (`Content-Disposition: attachment`).
- **Live Markdown review:**
  - `.md` files also have a **View** link. The server renders the Markdown to HTML with `pulldown-cmark`'s HTML writer: raw HTML is
    escaped, never passed through; relative images inside the share are served; remote images are blocked by the CSP.
  - The view subscribes to a server-sent-events stream. The server checks the file's mtime and size once a second and pushes `changed`,
    and the page re-fetches the rendered fragment, keeping its scroll position.
- **Lifecycle:** a browser cannot tell the server it is done. A browser share closes on whichever comes first:
  - the sharer cancels;
  - it expires before login (5 min);
  - 10 min without requests and with no live view open (`[peer] browser_idle`);
  - 3 wrong codes;
  - for a share of exactly one file with no live view open, the end of that file's download.

### 9. Scope and release
Ships in v2.5, as a new phase after T112 (it reuses the russh stack). Internet use is limited to an address the peer can reach (for
example, port forwarding). NAT traversal and relay servers are out of scope.

## PO decisions (2026-12-24)
1. **Binding:** LAN-only by default, with `--bind` for other addresses (§4.2).
2. **Passcode:** a 6-digit code with the 3-attempt limit is enough (§3).
3. **TUI as host:** a TUI instance may host every mode, including `receive` shares that accept uploads (confirmed 2026-12-24).
4. **Dropped connection:** the session closes at once, with no resume (§4.5).
5. **Browser access:** HTTPS is in scope now, with a simple page where a click saves a file, and a live Markdown review (§8).

## Consequences
- `clifexp-remote` gains a server side and a key store; the binary-size delta is measured in T115.
- A new attack surface: a listening port. The v2.5 gate adds:
  - fuzzing of the SFTP request handler and of the HTTPS request routing;
  - browser-share tests: no file is served without the session cookie, and raw HTML in Markdown is escaped;
  - path-containment tests (traversal, symlinks, Windows names);
  - a secrets audit that covers passcodes.
- On first share, Windows and macOS show a firewall prompt; the docs describe it.
- Tasks T115–T118 and T120 (browser share) are in `plans/v2.5-remote-extension.md` Phase 13. T115's first step amends the specs.
- `pulldown-cmark` gains its `html` feature, and `rcgen`, `hyper`/`axum` and `rustls` join `clifexp-remote`. All of them are only in
  builds with `remote`.
