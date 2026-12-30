use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use clifexp_core::state::{FileClipboard, FileClipboardOp};

pub type ClipboardClearCallback = Arc<dyn Fn() + Send + Sync>;

pub trait FileClipboardBackend: Send + Sync + 'static {
    fn write(&self, clipboard: Option<&FileClipboard>) -> Result<(), String>;
    fn read(&self) -> Result<Option<FileClipboard>, String>;
}

#[must_use]
pub fn file_uri_from_path(path: &Path) -> String {
    let raw = path.as_os_str().as_encoded_bytes();
    let mut out = String::with_capacity(7 + raw.len());
    out.push_str("file://");
    for &byte in raw {
        if is_uri_unreserved(byte) || byte == b'/' {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[must_use]
pub fn path_from_file_uri(uri: &str) -> Option<PathBuf> {
    let trimmed = uri.trim();
    let rest = trimmed.strip_prefix("file://")?;
    let path_part = if let Some(after_local) = rest.strip_prefix("localhost/") {
        format!("/{after_local}")
    } else if rest.starts_with('/') {
        rest.to_owned()
    } else {
        return None;
    };
    let decoded = percent_decode(path_part.as_bytes())?;
    let text = String::from_utf8(decoded).ok()?;
    Some(PathBuf::from(text))
}

#[must_use]
pub fn encode_uri_list(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for path in paths {
        out.push_str(&file_uri_from_path(path));
        out.push_str("\r\n");
    }
    out
}

#[must_use]
pub fn decode_uri_list(data: &str) -> Vec<PathBuf> {
    data.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(path_from_file_uri)
        .collect()
}

#[must_use]
pub fn encode_gnome_copied_files(op: FileClipboardOp, paths: &[PathBuf]) -> String {
    let header = match op {
        FileClipboardOp::Copy => "copy",
        FileClipboardOp::Cut => "cut",
    };
    let mut out = String::from(header);
    for path in paths {
        out.push('\n');
        out.push_str(&file_uri_from_path(path));
    }
    out
}

#[must_use]
pub fn decode_gnome_copied_files(data: &str) -> Option<FileClipboard> {
    let mut lines = data.lines().map(str::trim).filter(|line| !line.is_empty());
    let op = match lines.next()? {
        "copy" => FileClipboardOp::Copy,
        "cut" => FileClipboardOp::Cut,
        _ => return None,
    };
    let paths: Vec<PathBuf> = lines.filter_map(path_from_file_uri).collect();
    if paths.is_empty() {
        return None;
    }
    Some(FileClipboard { op, paths })
}

#[must_use]
pub fn encode_plain_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

const fn is_uri_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

fn percent_decode(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' {
            let hi = hex_nibble(*bytes.get(idx + 1)?)?;
            let lo = hex_nibble(*bytes.get(idx + 2)?)?;
            out.push((hi << 4) | lo);
            idx += 3;
        } else {
            out.push(bytes[idx]);
            idx += 1;
        }
    }
    Some(out)
}

const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub struct SystemFileClipboard {
    fallback: Mutex<Option<FileClipboard>>,
    #[cfg(all(unix, not(target_os = "macos")))]
    x11: x11::X11FileClipboard,
}

impl Default for SystemFileClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemFileClipboard {
    #[must_use]
    pub fn new() -> Self {
        Self::with_on_clear(None)
    }

    #[must_use]
    pub fn with_on_clear(on_clear: Option<ClipboardClearCallback>) -> Self {
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        let _ = on_clear;
        Self {
            fallback: Mutex::new(None),
            #[cfg(all(unix, not(target_os = "macos")))]
            x11: x11::X11FileClipboard::new(on_clear),
        }
    }

    fn write_fallback(&self, clipboard: Option<&FileClipboard>) {
        *self
            .fallback
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = clipboard.cloned();
        if let Ok(mut board) = arboard::Clipboard::new() {
            match clipboard {
                Some(clip) => {
                    let _ = board.set_text(encode_plain_paths(&clip.paths));
                }
                None => {
                    let _ = board.clear();
                }
            }
        }
    }

    fn read_fallback(&self) -> Option<FileClipboard> {
        if let Ok(mut board) = arboard::Clipboard::new()
            && let Ok(text) = board.get_text()
        {
            if let Some(gnome) = decode_gnome_copied_files(&text) {
                return Some(gnome);
            }
            let uris = decode_uri_list(&text);
            if !uris.is_empty() {
                return Some(FileClipboard {
                    op: FileClipboardOp::Copy,
                    paths: uris,
                });
            }
        }
        self.fallback
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl FileClipboardBackend for SystemFileClipboard {
    fn write(&self, clipboard: Option<&FileClipboard>) -> Result<(), String> {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if self.x11.write(clipboard).is_ok() {
                *self
                    .fallback
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = clipboard.cloned();
                return Ok(());
            }
        }
        self.write_fallback(clipboard);
        Ok(())
    }

    fn read(&self) -> Result<Option<FileClipboard>, String> {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Ok(result) = self.x11.read() {
                return Ok(result);
            }
        }
        Ok(self.read_fallback())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod x11 {
    use std::sync::Mutex;
    use std::thread;
    use std::time::{Duration, Instant};

    use clifexp_core::state::{FileClipboard, FileClipboardOp};
    use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
        SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
    };
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    use super::{
        ClipboardClearCallback, decode_gnome_copied_files, decode_uri_list, encode_gnome_copied_files,
        encode_plain_paths, encode_uri_list,
    };

    const POLL_STEP: Duration = Duration::from_millis(20);
    const READ_TIMEOUT: Duration = Duration::from_millis(500);

    enum OwnerCmd {
        Set(Option<FileClipboard>),
        Read(Sender<Result<Option<FileClipboard>, String>>),
    }

    struct EncodedClip {
        clip: FileClipboard,
        gnome: Vec<u8>,
        uri_list: Vec<u8>,
        plain: Vec<u8>,
    }

    impl EncodedClip {
        fn new(clip: FileClipboard) -> Self {
            let gnome = encode_gnome_copied_files(clip.op, &clip.paths).into_bytes();
            let uri_list = encode_uri_list(&clip.paths).into_bytes();
            let plain = encode_plain_paths(&clip.paths).into_bytes();
            Self {
                clip,
                gnome,
                uri_list,
                plain,
            }
        }
    }

    struct Atoms {
        clipboard: Atom,
        targets: Atom,
        utf8_string: Atom,
        string: Atom,
        text: Atom,
        text_plain: Atom,
        text_plain_utf8: Atom,
        uri_list: Atom,
        gnome_copied_files: Atom,
        prop: Atom,
    }

    impl Atoms {
        fn intern(conn: &RustConnection) -> Result<Self, String> {
            let get = |name: &str| -> Result<Atom, String> {
                conn.intern_atom(false, name.as_bytes())
                    .map_err(|e| e.to_string())?
                    .reply()
                    .map(|r| r.atom)
                    .map_err(|e| e.to_string())
            };
            Ok(Self {
                clipboard: get("CLIPBOARD")?,
                targets: get("TARGETS")?,
                utf8_string: get("UTF8_STRING")?,
                string: Atom::from(AtomEnum::STRING),
                text: get("TEXT")?,
                text_plain: get("text/plain")?,
                text_plain_utf8: get("text/plain;charset=utf-8")?,
                uri_list: get("text/uri-list")?,
                gnome_copied_files: get("x-special/gnome-copied-files")?,
                prop: get("CLIFEXP_CLIP_DATA")?,
            })
        }

        fn target_list(&self) -> [Atom; 7] {
            [
                self.targets,
                self.gnome_copied_files,
                self.uri_list,
                self.text_plain_utf8,
                self.text_plain,
                self.utf8_string,
                self.string,
            ]
        }
    }

    pub struct X11FileClipboard {
        tx: Mutex<Option<Sender<OwnerCmd>>>,
        on_clear: Option<ClipboardClearCallback>,
    }

    impl X11FileClipboard {
        pub fn new(on_clear: Option<ClipboardClearCallback>) -> Self {
            Self {
                tx: Mutex::new(None),
                on_clear,
            }
        }

        fn ensure_worker(&self) -> Result<Sender<OwnerCmd>, String> {
            let mut guard = self.tx.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(tx) = guard.as_ref() {
                return Ok(tx.clone());
            }
            let (conn, screen_num) = RustConnection::connect(None).map_err(|e| e.to_string())?;
            let atoms = Atoms::intern(&conn)?;
            let win = conn.generate_id().map_err(|e| e.to_string())?;
            let root = conn.setup().roots[screen_num].root;
            conn.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                win,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .map_err(|e| e.to_string())?;
            conn.flush().map_err(|e| e.to_string())?;

            let (tx, rx) = crossbeam_channel::unbounded();
            let on_clear = self.on_clear.clone();
            thread::Builder::new()
                .name("x11-file-clipboard".to_owned())
                .spawn(move || run_worker(&conn, win, &atoms, &rx, on_clear.as_ref()))
                .map_err(|e| e.to_string())?;
            *guard = Some(tx.clone());
            Ok(tx)
        }

        pub fn write(&self, clipboard: Option<&FileClipboard>) -> Result<(), String> {
            let tx = self.ensure_worker()?;
            tx.send(OwnerCmd::Set(clipboard.cloned()))
                .map_err(|e| e.to_string())
        }

        pub fn read(&self) -> Result<Option<FileClipboard>, String> {
            let tx = self.ensure_worker()?;
            let (reply_tx, reply_rx) = crossbeam_channel::bounded(1);
            tx.send(OwnerCmd::Read(reply_tx)).map_err(|e| e.to_string())?;
            reply_rx
                .recv_timeout(READ_TIMEOUT * 2)
                .map_err(|e| e.to_string())?
        }
    }

    fn run_worker(
        conn: &RustConnection,
        win: Window,
        atoms: &Atoms,
        rx: &Receiver<OwnerCmd>,
        on_clear: Option<&ClipboardClearCallback>,
    ) {
        let mut owned: Option<EncodedClip> = None;
        loop {
            match rx.recv_timeout(POLL_STEP) {
                Ok(OwnerCmd::Set(Some(clip))) => {
                    owned = Some(EncodedClip::new(clip));
                    let _ = conn.set_selection_owner(win, atoms.clipboard, x11rb::CURRENT_TIME);
                    let _ = conn.flush();
                }
                Ok(OwnerCmd::Set(None)) => {
                    owned = None;
                    let _ = conn.set_selection_owner(x11rb::NONE, atoms.clipboard, x11rb::CURRENT_TIME);
                    let _ = conn.flush();
                }
                Ok(OwnerCmd::Read(reply_tx)) => {
                    drain_events(conn, atoms, &mut owned, on_clear);
                    let result = if let Some(encoded) = &owned {
                        Ok(Some(encoded.clip.clone()))
                    } else {
                        read_from_x11(conn, win, atoms, &mut owned, on_clear)
                    };
                    let _ = reply_tx.send(result);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            drain_events(conn, atoms, &mut owned, on_clear);
        }
    }

    fn drain_events(
        conn: &RustConnection,
        atoms: &Atoms,
        owned: &mut Option<EncodedClip>,
        on_clear: Option<&ClipboardClearCallback>,
    ) {
        while let Ok(Some(event)) = conn.poll_for_event() {
            handle_event(conn, atoms, owned, on_clear, &event);
        }
    }

    fn handle_event(
        conn: &RustConnection,
        atoms: &Atoms,
        owned: &mut Option<EncodedClip>,
        on_clear: Option<&ClipboardClearCallback>,
        event: &Event,
    ) {
        match event {
            Event::SelectionRequest(req) => serve_request(conn, atoms, owned.as_ref(), *req),
            Event::SelectionClear(clear) => {
                if clear.selection == atoms.clipboard
                    && owned.take().is_some()
                    && let Some(cb) = on_clear
                {
                    cb();
                }
            }
            _ => {}
        }
    }

    fn serve_request(
        conn: &RustConnection,
        atoms: &Atoms,
        owned: Option<&EncodedClip>,
        req: SelectionRequestEvent,
    ) {
        let property = if req.property == x11rb::NONE {
            req.target
        } else {
            req.property
        };
        let reply_prop = if req.selection == atoms.clipboard
            && let Some(data) = owned
        {
            if req.target == atoms.targets {
                let targets = atoms.target_list();
                let ok = conn
                    .change_property32(
                        PropMode::REPLACE,
                        req.requestor,
                        property,
                        AtomEnum::ATOM,
                        &targets,
                    )
                    .is_ok();
                if ok { property } else { x11rb::NONE }
            } else if req.target == atoms.gnome_copied_files {
                write_prop8(conn, req.requestor, property, req.target, &data.gnome)
            } else if req.target == atoms.uri_list {
                write_prop8(conn, req.requestor, property, req.target, &data.uri_list)
            } else if req.target == atoms.utf8_string
                || req.target == atoms.text_plain_utf8
                || req.target == atoms.text_plain
                || req.target == atoms.string
                || req.target == atoms.text
            {
                write_prop8(conn, req.requestor, property, req.target, &data.plain)
            } else {
                x11rb::NONE
            }
        } else {
            x11rb::NONE
        };

        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: req.time,
            requestor: req.requestor,
            selection: req.selection,
            target: req.target,
            property: reply_prop,
        };
        let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify);
        let _ = conn.flush();
    }

    fn write_prop8(
        conn: &RustConnection,
        requestor: Window,
        property: Atom,
        target: Atom,
        bytes: &[u8],
    ) -> Atom {
        if conn
            .change_property8(PropMode::REPLACE, requestor, property, target, bytes)
            .is_ok()
        {
            property
        } else {
            x11rb::NONE
        }
    }

    fn read_from_x11(
        conn: &RustConnection,
        win: Window,
        atoms: &Atoms,
        owned: &mut Option<EncodedClip>,
        on_clear: Option<&ClipboardClearCallback>,
    ) -> Result<Option<FileClipboard>, String> {
        if let Some(bytes) = fetch_selection(conn, win, atoms, atoms.gnome_copied_files, owned, on_clear)?
            && let Ok(text) = std::str::from_utf8(&bytes)
            && let Some(clip) = decode_gnome_copied_files(text)
        {
            return Ok(Some(clip));
        }
        if let Some(bytes) = fetch_selection(conn, win, atoms, atoms.uri_list, owned, on_clear)?
            && let Ok(text) = std::str::from_utf8(&bytes)
        {
            let paths = decode_uri_list(text);
            if !paths.is_empty() {
                return Ok(Some(FileClipboard {
                    op: FileClipboardOp::Copy,
                    paths,
                }));
            }
        }
        Ok(None)
    }

    fn fetch_selection(
        conn: &RustConnection,
        win: Window,
        atoms: &Atoms,
        target: Atom,
        owned: &mut Option<EncodedClip>,
        on_clear: Option<&ClipboardClearCallback>,
    ) -> Result<Option<Vec<u8>>, String> {
        let _ = conn.delete_property(win, atoms.prop);
        conn.convert_selection(win, atoms.clipboard, target, atoms.prop, x11rb::CURRENT_TIME)
            .map_err(|e| e.to_string())?;
        conn.flush().map_err(|e| e.to_string())?;

        let deadline = Instant::now() + READ_TIMEOUT;
        while Instant::now() < deadline {
            match conn.poll_for_event().map_err(|e| e.to_string())? {
                Some(Event::SelectionNotify(notify)) if notify.selection == atoms.clipboard => {
                    if notify.property == x11rb::NONE {
                        return Ok(None);
                    }
                    let reply = conn
                        .get_property(true, win, notify.property, AtomEnum::ANY, 0, u32::MAX / 4)
                        .map_err(|e| e.to_string())?
                        .reply()
                        .map_err(|e| e.to_string())?;
                    if reply.value.is_empty() {
                        return Ok(None);
                    }
                    return Ok(Some(reply.value));
                }
                Some(other) => handle_event(conn, atoms, owned, on_clear, &other),
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct FakeFileClipboard {
    slot: Mutex<Option<FileClipboard>>,
}

#[cfg(test)]
impl FakeFileClipboard {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slot: Mutex::new(None),
        }
    }

    #[must_use]
    pub fn current(&self) -> Option<FileClipboard> {
        self.slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
impl FileClipboardBackend for FakeFileClipboard {
    fn write(&self, clipboard: Option<&FileClipboard>) -> Result<(), String> {
        *self
            .slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = clipboard.cloned();
        Ok(())
    }

    fn read(&self) -> Result<Option<FileClipboard>, String> {
        Ok(self.current())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uri_round_trips_spaces_and_unicode() {
        let path = Path::new("/home/alice/My Docs/résumé 100%.pdf");
        let uri = file_uri_from_path(path);
        assert_eq!(uri, "file:///home/alice/My%20Docs/r%C3%A9sum%C3%A9%20100%25.pdf");
        assert_eq!(path_from_file_uri(&uri), Some(path.to_path_buf()));
        assert_eq!(
            path_from_file_uri("file://localhost/tmp/a%20b.txt"),
            Some(PathBuf::from("/tmp/a b.txt"))
        );
    }

    #[test]
    fn gnome_copied_files_round_trips_copy_and_cut() {
        let paths = vec![PathBuf::from("/tmp/one file.txt"), PathBuf::from("/tmp/dir")];
        for op in [FileClipboardOp::Copy, FileClipboardOp::Cut] {
            let encoded = encode_gnome_copied_files(op, &paths);
            let decoded = decode_gnome_copied_files(&encoded).expect("decode");
            assert_eq!(
                decoded,
                FileClipboard {
                    op,
                    paths: paths.clone()
                }
            );
        }
        assert_eq!(decode_gnome_copied_files("invalid\nfile:///tmp/a"), None);
    }

    #[test]
    fn uri_list_skips_comments_and_blank_lines() {
        let paths = vec![PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b c.png")];
        let encoded = format!("# comment\r\n{}\r\n", encode_uri_list(&paths));
        assert_eq!(decode_uri_list(&encoded), paths);
    }

    #[test]
    fn fake_file_clipboard_reads_writes_and_clears() {
        let fake = FakeFileClipboard::new();
        assert_eq!(fake.read().expect("read empty"), None);
        let clip = FileClipboard {
            op: FileClipboardOp::Cut,
            paths: vec![PathBuf::from("/tmp/x.rs")],
        };
        fake.write(Some(&clip)).expect("write");
        assert_eq!(fake.read().expect("read"), Some(clip));
        fake.write(None).expect("clear");
        assert_eq!(fake.read().expect("read cleared"), None);
    }
}
