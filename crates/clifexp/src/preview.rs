use std::io::Read as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use clifexp_platform::listing::{self, ListOptions, is_dir_like};
use clifexp_platform::meta::{EntryKind, Perms};
use clifexp_platform::vfs::{VPath, VfsRegistry, VirtualFs};
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub const PREVIEW_MAX_BYTES: usize = 64 * 1024;
pub const PREVIEW_MAX_DIR_ENTRIES: usize = 200;
pub const PREVIEW_MAX_TEXT_LINES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    WebP,
    Bmp,
}

impl ImageFormat {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Gif => "GIF",
            Self::WebP => "WebP",
            Self::Bmp => "BMP",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewDirEntry {
    pub name: String,
    pub kind: EntryKind,
    pub is_hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewMeta {
    pub kind: EntryKind,
    pub type_label: String,
    pub size: Option<u64>,
    pub mtime: Option<SystemTime>,
    pub perms: Option<Perms>,
    pub link_target: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewContent {
    Directory {
        entries: Vec<PreviewDirEntry>,
        total: usize,
        truncated: bool,
    },
    Text {
        lines: Vec<String>,
        truncated: bool,
    },
    Image {
        format: ImageFormat,
        width: u32,
        height: u32,
        size: u64,
        mtime: Option<SystemTime>,
        perms: Option<Perms>,
    },
    Metadata(PreviewMeta),
    Error(String),
}

pub struct LoadPreviewHandler {
    vfs: Arc<VfsRegistry>,
}

impl LoadPreviewHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }
}

impl EffectHandler<Effect, AppEvent> for LoadPreviewHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::LoadPreview { req, path, opts } = effect else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let result = load_preview(&self.vfs, path, opts, cancel);
        if cancel.is_cancelled() {
            return true;
        }
        let _ = tx.send(AppEvent::PreviewLoaded {
            req: *req,
            path: path.clone(),
            result,
        });
        true
    }
}

pub fn load_preview(
    registry: &VfsRegistry,
    vpath: &VPath,
    opts: &ListOptions,
    cancel: &CancelToken,
) -> Result<PreviewContent, String> {
    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }
    let vfs = registry
        .resolve(vpath)
        .map_err(|err| format!("{}: {err}", vpath.path.display()))?;
    load_preview_with_vfs(vfs.as_ref(), &vpath.path, opts, cancel)
}

pub fn load_preview_with_vfs(
    vfs: &dyn VirtualFs,
    path: &std::path::Path,
    opts: &ListOptions,
    cancel: &CancelToken,
) -> Result<PreviewContent, String> {
    let smeta = vfs
        .symlink_metadata(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;

    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }

    if is_dir_like(smeta.kind) {
        let entries =
            listing::list_dir(vfs, path, opts).map_err(|err| format!("{}: {err}", path.display()))?;
        let total = entries.len();
        let truncated = total > PREVIEW_MAX_DIR_ENTRIES;
        let preview_entries = entries
            .into_iter()
            .take(PREVIEW_MAX_DIR_ENTRIES)
            .map(|e| PreviewDirEntry {
                name: e.name,
                kind: e.kind,
                is_hidden: e.is_hidden,
            })
            .collect();
        return Ok(PreviewContent::Directory {
            entries: preview_entries,
            total,
            truncated,
        });
    }

    let is_readable_file = matches!(
        smeta.kind,
        EntryKind::File
            | EntryKind::Link {
                target_is_dir: false,
                broken: false
            }
    );
    if !is_readable_file {
        return Ok(PreviewContent::Metadata(PreviewMeta {
            kind: smeta.kind,
            type_label: entry_kind_label(smeta.kind).to_owned(),
            size: Some(smeta.size),
            mtime: smeta.mtime,
            perms: smeta.perms,
            link_target: smeta.link_target,
        }));
    }

    let target_meta = if matches!(smeta.kind, EntryKind::Link { .. }) {
        vfs.metadata(path).unwrap_or(smeta.clone())
    } else {
        smeta.clone()
    };

    let reader = vfs
        .open_read(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let cap = usize::try_from(target_meta.size.min(PREVIEW_MAX_BYTES as u64)).unwrap_or(0);
    let mut buf = Vec::with_capacity(cap);
    reader
        .take(PREVIEW_MAX_BYTES as u64)
        .read_to_end(&mut buf)
        .map_err(|err| format!("{}: {err}", path.display()))?;

    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }

    if let Some((format, width, height)) = parse_image_header(&buf) {
        return Ok(PreviewContent::Image {
            format,
            width,
            height,
            size: target_meta.size,
            mtime: target_meta.mtime,
            perms: target_meta.perms,
        });
    }

    let truncated_bytes = target_meta.size > PREVIEW_MAX_BYTES as u64;
    if !is_binary_magic(&buf)
        && let Some(text) = decode_preview_utf8(&buf, truncated_bytes)
    {
        let mut lines = Vec::new();
        let mut truncated_lines = false;
        for line in text.lines() {
            if lines.len() >= PREVIEW_MAX_TEXT_LINES {
                truncated_lines = true;
                break;
            }
            lines.push(sanitize_text_line(line));
        }
        return Ok(PreviewContent::Text {
            lines,
            truncated: truncated_bytes || truncated_lines,
        });
    }

    Ok(PreviewContent::Metadata(PreviewMeta {
        kind: smeta.kind,
        type_label: binary_type_label(&buf).to_owned(),
        size: Some(target_meta.size),
        mtime: target_meta.mtime,
        perms: target_meta.perms,
        link_target: smeta.link_target,
    }))
}

fn entry_kind_label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::File => "File",
        EntryKind::Dir => "Directory",
        EntryKind::Link { broken: true, .. } => "Broken symlink",
        EntryKind::Link { .. } => "Symlink",
        EntryKind::Fifo => "Named pipe (FIFO)",
        EntryKind::Socket => "Socket",
        EntryKind::BlockDevice => "Block device",
        EntryKind::CharDevice => "Character device",
        EntryKind::Other | EntryKind::Unknown => "Special file",
    }
}

fn is_binary_magic(buf: &[u8]) -> bool {
    buf.starts_with(b"%PDF-")
        || buf.starts_with(b"PK\x03\x04")
        || buf.starts_with(b"\x1f\x8b")
        || buf.starts_with(b"7z\xbc\xaf\x27\x1c")
        || buf.starts_with(b"\x7fELF")
        || buf.starts_with(b"\x00asm")
}

fn binary_type_label(buf: &[u8]) -> &'static str {
    if buf.starts_with(b"%PDF-") {
        "PDF document"
    } else if buf.starts_with(b"PK\x03\x04") {
        "ZIP archive"
    } else if buf.starts_with(b"\x1f\x8b") {
        "Gzip archive"
    } else if buf.starts_with(b"7z\xbc\xaf\x27\x1c") {
        "7z archive"
    } else if buf.starts_with(b"\x7fELF") {
        "ELF binary"
    } else if buf.starts_with(b"\x00asm") {
        "WebAssembly binary"
    } else {
        "Binary file"
    }
}

fn decode_preview_utf8(buf: &[u8], truncated: bool) -> Option<&str> {
    if buf.contains(&0) {
        return None;
    }
    match std::str::from_utf8(buf) {
        Ok(s) => Some(s),
        Err(err) if truncated && err.error_len().is_none() => {
            std::str::from_utf8(&buf[..err.valid_up_to()]).ok()
        }
        Err(_) => None,
    }
}

fn sanitize_text_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        if ch == '\t' {
            out.push_str("    ");
        } else if ch.is_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

#[must_use]
pub fn parse_image_header(buf: &[u8]) -> Option<(ImageFormat, u32, u32)> {
    parse_png(buf)
        .or_else(|| parse_gif(buf))
        .or_else(|| parse_bmp(buf))
        .or_else(|| parse_webp(buf))
        .or_else(|| parse_jpeg(buf))
}

fn parse_png(buf: &[u8]) -> Option<(ImageFormat, u32, u32)> {
    if buf.len() < 24 || &buf[0..8] != b"\x89PNG\r\n\x1a\n" || &buf[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
    let height = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
    (width > 0 && height > 0).then_some((ImageFormat::Png, width, height))
}

fn parse_gif(buf: &[u8]) -> Option<(ImageFormat, u32, u32)> {
    if buf.len() < 10 || (&buf[0..6] != b"GIF87a" && &buf[0..6] != b"GIF89a") {
        return None;
    }
    let width = u32::from(u16::from_le_bytes([buf[6], buf[7]]));
    let height = u32::from(u16::from_le_bytes([buf[8], buf[9]]));
    (width > 0 && height > 0).then_some((ImageFormat::Gif, width, height))
}

fn parse_bmp(buf: &[u8]) -> Option<(ImageFormat, u32, u32)> {
    if buf.len() < 26 || &buf[0..2] != b"BM" {
        return None;
    }
    let dib_size = u32::from_le_bytes([buf[14], buf[15], buf[16], buf[17]]);
    let (width, height) = if dib_size == 12 {
        let w = u32::from(u16::from_le_bytes([buf[18], buf[19]]));
        let h = u32::from(u16::from_le_bytes([buf[20], buf[21]]));
        (w, h)
    } else if dib_size >= 40 {
        let w = i32::from_le_bytes([buf[18], buf[19], buf[20], buf[21]]).unsigned_abs();
        let h = i32::from_le_bytes([buf[22], buf[23], buf[24], buf[25]]).unsigned_abs();
        (w, h)
    } else {
        return None;
    };
    (width > 0 && height > 0).then_some((ImageFormat::Bmp, width, height))
}

fn parse_webp(buf: &[u8]) -> Option<(ImageFormat, u32, u32)> {
    if buf.len() < 30 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WEBP" {
        return None;
    }
    let (width, height) = match &buf[12..16] {
        b"VP8 " => {
            if buf[23..26] != [0x9d, 0x01, 0x2a] {
                return None;
            }
            let w = u32::from(u16::from_le_bytes([buf[26], buf[27]]) & 0x3fff);
            let h = u32::from(u16::from_le_bytes([buf[28], buf[29]]) & 0x3fff);
            (w, h)
        }
        b"VP8L" => {
            if buf[20] != 0x2f {
                return None;
            }
            let bits = u32::from_le_bytes([buf[21], buf[22], buf[23], buf[24]]);
            let w = (bits & 0x3fff) + 1;
            let h = ((bits >> 14) & 0x3fff) + 1;
            (w, h)
        }
        b"VP8X" => {
            let w = u32::from_le_bytes([buf[24], buf[25], buf[26], 0]) + 1;
            let h = u32::from_le_bytes([buf[27], buf[28], buf[29], 0]) + 1;
            (w, h)
        }
        _ => return None,
    };
    (width > 0 && height > 0).then_some((ImageFormat::WebP, width, height))
}

fn parse_jpeg(buf: &[u8]) -> Option<(ImageFormat, u32, u32)> {
    if buf.len() < 4 || buf[0] != 0xff || buf[1] != 0xd8 {
        return None;
    }
    let mut i = 2usize;
    while i + 1 < buf.len() {
        while i < buf.len() && buf[i] != 0xff {
            i += 1;
        }
        while i < buf.len() && buf[i] == 0xff {
            i += 1;
        }
        if i >= buf.len() {
            break;
        }
        let marker = buf[i];
        i += 1;
        if matches!(marker, 0xd8 | 0xd9 | 0x01 | 0xd0..=0xd7) {
            if marker == 0xd9 {
                break;
            }
            continue;
        }
        if marker == 0xda {
            break;
        }
        if i + 2 > buf.len() {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([buf[i], buf[i + 1]]));
        if seg_len < 2 || i + seg_len > buf.len() {
            break;
        }
        let is_sof = matches!(
            marker,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf
        );
        if is_sof && seg_len >= 7 {
            let height = u32::from(u16::from_be_bytes([buf[i + 3], buf[i + 4]]));
            let width = u32::from(u16::from_be_bytes([buf[i + 5], buf[i + 6]]));
            if width > 0 && height > 0 {
                return Some((ImageFormat::Jpeg, width, height));
            }
        }
        i += seg_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use std::io::{self, Read, Seek, SeekFrom, Write as _};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use clifexp_platform::vfs::{BackendId, MemFs, ReadSeek, VDirEntry, VMetadata, VfsCaps, WriteOpts};

    use super::*;
    use crate::event::{EffectRegistry, WorkerPool};
    use crate::state::ReqSlot;

    struct CountingReader {
        inner: Box<dyn ReadSeek + Send>,
        bytes_read: Arc<AtomicUsize>,
    }

    impl Read for CountingReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.bytes_read.fetch_add(n, Ordering::Relaxed);
            Ok(n)
        }
    }

    impl Seek for CountingReader {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.inner.seek(pos)
        }
    }

    struct CountingFs {
        inner: MemFs,
        bytes_read: Arc<AtomicUsize>,
    }

    impl VirtualFs for CountingFs {
        fn id(&self) -> BackendId {
            BackendId::Remote("counting".to_owned())
        }

        fn capabilities(&self) -> VfsCaps {
            self.inner.capabilities()
        }

        fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>> {
            self.inner.read_dir(p)
        }

        fn metadata(&self, p: &Path) -> io::Result<VMetadata> {
            self.inner.metadata(p)
        }

        fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata> {
            self.inner.symlink_metadata(p)
        }

        fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>> {
            let inner = self.inner.open_read(p)?;
            Ok(Box::new(CountingReader {
                inner,
                bytes_read: Arc::clone(&self.bytes_read),
            }))
        }

        fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn io::Write + Send>> {
            self.inner.create_write(p, opts)
        }

        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.inner.rename(from, to)
        }

        fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64> {
            self.inner.copy_file(from, to, progress)
        }

        fn remove_file(&self, p: &Path) -> io::Result<()> {
            self.inner.remove_file(p)
        }

        fn remove_dir(&self, p: &Path) -> io::Result<()> {
            self.inner.remove_dir(p)
        }

        fn create_dir(&self, p: &Path) -> io::Result<()> {
            self.inner.create_dir(p)
        }

        fn set_times(
            &self,
            p: &Path,
            atime: Option<SystemTime>,
            mtime: Option<SystemTime>,
        ) -> io::Result<()> {
            self.inner.set_times(p, atime, mtime)
        }

        fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
            self.inner.canonicalize(p)
        }
    }

    #[test]
    fn preview_reads_at_most_64kb() {
        let bytes_read = Arc::new(AtomicUsize::new(0));
        let fs = CountingFs {
            inner: MemFs::new(),
            bytes_read: Arc::clone(&bytes_read),
        };
        let payload = "hello world line\n".repeat(10_000);
        assert!(payload.len() > PREVIEW_MAX_BYTES * 2);
        {
            let mut w = fs
                .create_write(Path::new("/big.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(payload.as_bytes()).unwrap();
        }

        let cancel = CancelToken::new();
        let content =
            load_preview_with_vfs(&fs, Path::new("/big.txt"), &ListOptions::default(), &cancel).unwrap();
        assert!(bytes_read.load(Ordering::Relaxed) <= PREVIEW_MAX_BYTES);
        match content {
            PreviewContent::Text { lines, truncated } => {
                assert!(truncated);
                assert!(!lines.is_empty());
                assert_eq!(lines[0], "hello world line");
            }
            other => panic!("expected Text preview, got {other:?}"),
        }
    }

    #[test]
    fn preview_loads_directory_and_binary_metadata() {
        let mem = MemFs::new();
        mem.create_dir(Path::new("/sub")).unwrap();
        {
            let mut w = mem
                .create_write(Path::new("/sub/notes.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(b"line1\nline2\n").unwrap();
        }
        {
            let mut w = mem
                .create_write(Path::new("/blob.bin"), WriteOpts::default())
                .unwrap();
            w.write_all(&[0x7f, b'E', b'L', b'F', 0, 1, 2, 3]).unwrap();
        }

        let cancel = CancelToken::new();
        let dir = load_preview_with_vfs(&mem, Path::new("/sub"), &ListOptions::default(), &cancel).unwrap();
        match dir {
            PreviewContent::Directory {
                entries,
                total,
                truncated,
            } => {
                assert_eq!(total, 1);
                assert!(!truncated);
                assert_eq!(entries[0].name, "notes.txt");
            }
            other => panic!("expected Directory preview, got {other:?}"),
        }

        let bin =
            load_preview_with_vfs(&mem, Path::new("/blob.bin"), &ListOptions::default(), &cancel).unwrap();
        match bin {
            PreviewContent::Metadata(meta) => {
                assert_eq!(meta.type_label, "ELF binary");
                assert_eq!(meta.size, Some(8));
            }
            other => panic!("expected Metadata preview, got {other:?}"),
        }
    }

    #[test]
    fn parses_png_gif_bmp_webp_jpeg_headers() {
        let mut png = vec![0u8; 24];
        png[0..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[12..16].copy_from_slice(b"IHDR");
        png[16..20].copy_from_slice(&1920u32.to_be_bytes());
        png[20..24].copy_from_slice(&1080u32.to_be_bytes());
        assert_eq!(parse_image_header(&png), Some((ImageFormat::Png, 1920, 1080)));

        let mut gif = vec![0u8; 10];
        gif[0..6].copy_from_slice(b"GIF89a");
        gif[6..8].copy_from_slice(&320u16.to_le_bytes());
        gif[8..10].copy_from_slice(&240u16.to_le_bytes());
        assert_eq!(parse_image_header(&gif), Some((ImageFormat::Gif, 320, 240)));

        let mut bmp = vec![0u8; 26];
        bmp[0..2].copy_from_slice(b"BM");
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&640i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&(-480i32).to_le_bytes());
        assert_eq!(parse_image_header(&bmp), Some((ImageFormat::Bmp, 640, 480)));

        let mut webp = vec![0u8; 30];
        webp[0..4].copy_from_slice(b"RIFF");
        webp[8..12].copy_from_slice(b"WEBP");
        webp[12..16].copy_from_slice(b"VP8L");
        webp[20] = 0x2f;
        let bits = (800u32 - 1) | ((600u32 - 1) << 14);
        webp[21..25].copy_from_slice(&bits.to_le_bytes());
        assert_eq!(parse_image_header(&webp), Some((ImageFormat::WebP, 800, 600)));

        let jpeg = [
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x08, 0x08, 0x02, 0x58, 0x03, 0x20, 0x01, 0xff, 0xd9,
        ];
        assert_eq!(parse_image_header(&jpeg), Some((ImageFormat::Jpeg, 800, 600)));
    }

    #[test]
    fn load_preview_handler_runs_async_on_worker_pool() {
        let mem = Arc::new(MemFs::new());
        {
            let mut w = mem
                .create_write(Path::new("/hello.txt"), WriteOpts::default())
                .unwrap();
            w.write_all(b"hi from worker\n").unwrap();
        }
        let mut vfs_reg = VfsRegistry::new();
        vfs_reg.register(mem);
        let mut eff_reg = EffectRegistry::new();
        eff_reg.register(LoadPreviewHandler::new(Arc::new(vfs_reg)));

        let (tx, rx) = crossbeam_channel::unbounded();
        let pool = WorkerPool::new(2, eff_reg, &tx, |message| AppEvent::WorkerError { message }).unwrap();

        let mut slot = ReqSlot::new();
        let req = slot.next();
        let path = VPath {
            backend: BackendId::Remote("mem".to_owned()),
            path: PathBuf::from("/hello.txt"),
        };
        pool.submit(Effect::LoadPreview {
            req,
            path: path.clone(),
            opts: ListOptions::default(),
        });

        let ev = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        match ev {
            AppEvent::PreviewLoaded {
                req: got_req,
                path: got_path,
                result,
            } => {
                assert_eq!(got_req, req);
                assert_eq!(got_path, path);
                assert_eq!(
                    result.unwrap(),
                    PreviewContent::Text {
                        lines: vec!["hi from worker".to_owned()],
                        truncated: false,
                    }
                );
            }
            other => panic!("unexpected event: {other:?}"),
        }

        pool.shutdown();
    }
}
