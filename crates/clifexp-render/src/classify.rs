use std::fs::File;
use std::io::Read as _;
use std::path::Path;
use std::sync::OnceLock;

use clifexp_platform::vfs::VirtualFs;
use syntect::parsing::SyntaxSet;

pub const SNIFF_MAX_BYTES: usize = 8 * 1024;
pub const MAX_TEXT_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 50_000_000;
pub const IMAGE_HEADER_MAX_BYTES: usize = 64 * 1024;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    Csv,
    Tsv,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Tar,
    TarGz,
    SevenZ,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTarget {
    Image,
    Markdown,
    Html,
    Pdf,
    Code { syntax: Option<String> },
    Data(DataKind),
    Archive(ArchiveKind),
    Binary { mime: Option<String> },
}

impl OpenTarget {
    #[must_use]
    pub const fn is_doc_tab(&self) -> bool {
        matches!(
            self,
            Self::Markdown | Self::Html | Self::Pdf | Self::Code { .. } | Self::Data(_)
        )
    }

    #[must_use]
    pub const fn is_text_like(&self) -> bool {
        matches!(
            self,
            Self::Markdown | Self::Html | Self::Code { .. } | Self::Data(_)
        )
    }

    #[must_use]
    pub const fn is_image(&self) -> bool {
        matches!(self, Self::Image)
    }

    #[must_use]
    pub const fn is_binary(&self) -> bool {
        matches!(self, Self::Binary { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageTooLarge {
    pub width: u32,
    pub height: u32,
    pub pixels: u64,
}

impl ImageTooLarge {
    #[must_use]
    pub fn message(self) -> String {
        let mp_tenths = self.pixels / 100_000;
        let whole = mp_tenths / 10;
        let frac = mp_tenths % 10;
        format!(
            "image too large: {}x{} ({whole}.{frac} MP exceeds 50 MP limit)",
            self.width, self.height
        )
    }
}

pub const fn check_image_size_guard(width: u32, height: u32) -> Result<(), ImageTooLarge> {
    let pixels = (width as u64).saturating_mul(height as u64);
    if pixels > MAX_IMAGE_PIXELS {
        Err(ImageTooLarge {
            width,
            height,
            pixels,
        })
    } else {
        Ok(())
    }
}

#[must_use]
pub const fn is_text_truncated(size_bytes: u64) -> bool {
    size_bytes > MAX_TEXT_BYTES
}

fn syntax_set() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

#[must_use]
pub fn classify_by_extension(path: &Path) -> Option<OpenTarget> {
    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && name.to_ascii_lowercase().ends_with(".tar.gz")
    {
        return Some(OpenTarget::Archive(ArchiveKind::TarGz));
    }

    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Some(OpenTarget::Image),
        "md" | "markdown" => Some(OpenTarget::Markdown),
        "html" | "htm" | "xhtml" => Some(OpenTarget::Html),
        "pdf" => Some(OpenTarget::Pdf),
        "csv" => Some(OpenTarget::Data(DataKind::Csv)),
        "tsv" => Some(OpenTarget::Data(DataKind::Tsv)),
        "json" => Some(OpenTarget::Data(DataKind::Json)),
        "zip" => Some(OpenTarget::Archive(ArchiveKind::Zip)),
        "tar" => Some(OpenTarget::Archive(ArchiveKind::Tar)),
        "tgz" => Some(OpenTarget::Archive(ArchiveKind::TarGz)),
        "7z" => Some(OpenTarget::Archive(ArchiveKind::SevenZ)),
        "txt" | "log" => Some(OpenTarget::Code { syntax: None }),
        other => syntax_set()
            .find_syntax_by_extension(other)
            .map(|syn| OpenTarget::Code {
                syntax: Some(syn.name.clone()),
            }),
    }
}

#[must_use]
pub fn classify_bytes(path: &Path, sample: &[u8]) -> OpenTarget {
    if let Some(target) = classify_by_extension(path) {
        return target;
    }

    let buf = &sample[..sample.len().min(SNIFF_MAX_BYTES)];
    if buf.is_empty() {
        return OpenTarget::Code {
            syntax: syntax_by_filename(path),
        };
    }

    if let Some(kind) = infer::get(buf) {
        match kind.mime_type() {
            "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp" => {
                return OpenTarget::Image;
            }
            "application/pdf" => return OpenTarget::Pdf,
            "text/html" => return OpenTarget::Html,
            "application/zip" => return OpenTarget::Archive(ArchiveKind::Zip),
            "application/x-tar" => return OpenTarget::Archive(ArchiveKind::Tar),
            "application/gzip" => return OpenTarget::Archive(ArchiveKind::TarGz),
            "application/x-7z-compressed" => return OpenTarget::Archive(ArchiveKind::SevenZ),
            "application/x-shellscript" => {}
            "application/xml" => {
                let syntax = syntax_set()
                    .find_syntax_by_extension("xml")
                    .map(|s| s.name.clone());
                return OpenTarget::Code { syntax };
            }
            mime if mime.starts_with("text/") => {}
            mime => {
                return OpenTarget::Binary {
                    mime: Some(mime.to_owned()),
                };
            }
        }
    }

    if let Some(text) = decode_utf16_with_bom(buf) {
        return classify_text(path, &text);
    }

    let utf8_slice = buf.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(buf);
    if utf8_slice.contains(&0) {
        return OpenTarget::Binary { mime: None };
    }

    let truncated = sample.len() >= SNIFF_MAX_BYTES;
    match decode_utf8_sample(utf8_slice, truncated) {
        Some(text) => classify_text(path, text),
        None => OpenTarget::Binary { mime: None },
    }
}

#[must_use]
pub fn classify(path: &Path) -> OpenTarget {
    if let Some(target) = classify_by_extension(path) {
        return target;
    }
    let Ok(file) = File::open(path) else {
        return OpenTarget::Binary { mime: None };
    };
    let mut buf = Vec::with_capacity(SNIFF_MAX_BYTES);
    if file.take(SNIFF_MAX_BYTES as u64).read_to_end(&mut buf).is_err() {
        return OpenTarget::Binary { mime: None };
    }
    classify_bytes(path, &buf)
}

#[must_use]
pub fn classify_with_vfs(vfs: &dyn VirtualFs, path: &Path) -> OpenTarget {
    if let Some(target) = classify_by_extension(path) {
        return target;
    }
    let Ok(reader) = vfs.open_read(path) else {
        return OpenTarget::Binary { mime: None };
    };
    let mut buf = Vec::with_capacity(SNIFF_MAX_BYTES);
    if reader.take(SNIFF_MAX_BYTES as u64).read_to_end(&mut buf).is_err() {
        return OpenTarget::Binary { mime: None };
    }
    classify_bytes(path, &buf)
}

#[must_use]
pub fn read_image_dimensions_with_vfs(vfs: &dyn VirtualFs, path: &Path) -> Option<(u32, u32)> {
    let reader = vfs.open_read(path).ok()?;
    let mut buf = Vec::with_capacity(IMAGE_HEADER_MAX_BYTES);
    reader
        .take(IMAGE_HEADER_MAX_BYTES as u64)
        .read_to_end(&mut buf)
        .ok()?;
    parse_image_header(&buf).map(|(_, w, h)| (w, h))
}

fn classify_text(path: &Path, text: &str) -> OpenTarget {
    let first_line = text.lines().next().unwrap_or("");
    let syntax = syntax_set()
        .find_syntax_by_first_line(first_line)
        .map(|s| s.name.clone())
        .or_else(|| syntax_by_filename(path));
    OpenTarget::Code { syntax }
}

fn syntax_by_filename(path: &Path) -> Option<String> {
    if path.extension().is_some() {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    syntax_set()
        .find_syntax_by_extension(name)
        .map(|s| s.name.clone())
}

fn decode_utf16_with_bom(buf: &[u8]) -> Option<String> {
    let (rest, le) = if buf.starts_with(&[0xff, 0xfe]) {
        if buf.starts_with(&[0xff, 0xfe, 0x00, 0x00]) {
            return None;
        }
        (&buf[2..], true)
    } else if buf.starts_with(&[0xfe, 0xff]) {
        (&buf[2..], false)
    } else {
        return None;
    };

    let (chunks, _) = rest.as_chunks::<2>();
    let units = chunks.iter().map(|&pair| {
        if le {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });

    let mut out = String::new();
    for decoded in char::decode_utf16(units) {
        let ch = decoded.ok()?;
        if ch == '\0' {
            return None;
        }
        out.push(ch);
    }
    Some(out)
}

fn decode_utf8_sample(buf: &[u8], truncated: bool) -> Option<&str> {
    match std::str::from_utf8(buf) {
        Ok(s) => Some(s),
        Err(err) if truncated && err.error_len().is_none() => {
            std::str::from_utf8(&buf[..err.valid_up_to()]).ok()
        }
        Err(_) => None,
    }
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
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::SystemTime;

    use clifexp_platform::test_support::fixture_path;
    use clifexp_platform::vfs::{
        BackendId, MemFs, ReadSeek, VDirEntry, VMetadata, VfsCaps, VirtualFs, WriteOpts,
    };

    use super::*;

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
    fn classifies_fixture_files() {
        type TargetCheck = fn(&OpenTarget) -> bool;
        let cases: &[(&str, TargetCheck)] = &[
            ("docs/README.md", |t| matches!(t, OpenTarget::Markdown)),
            ("docs/page.html", |t| matches!(t, OpenTarget::Html)),
            ("docs/sample.pdf", |t| matches!(t, OpenTarget::Pdf)),
            ("docs/main.rs", |t| {
                matches!(t, OpenTarget::Code { syntax: Some(_) })
            }),
            ("docs/script.py", |t| {
                matches!(t, OpenTarget::Code { syntax: Some(_) })
            }),
            ("images/sample.png", |t| matches!(t, OpenTarget::Image)),
            ("images/sample.jpg", |t| matches!(t, OpenTarget::Image)),
            ("images/sample.gif", |t| matches!(t, OpenTarget::Image)),
            ("images/sample.webp", |t| matches!(t, OpenTarget::Image)),
            ("images/sample.bmp", |t| matches!(t, OpenTarget::Image)),
        ];
        for &(rel, check) in cases {
            let path = fixture_path(rel);
            let target = classify(&path);
            assert!(check(&target), "fixture {rel} classified as {target:?}");
        }
    }

    #[test]
    fn classifies_extensions_case_insensitively() {
        let cases: &[(&str, OpenTarget)] = &[
            ("PHOTO.PNG", OpenTarget::Image),
            ("PIC.JPEG", OpenTarget::Image),
            ("NOTES.MD", OpenTarget::Markdown),
            ("GUIDE.MARKDOWN", OpenTarget::Markdown),
            ("INDEX.XHTML", OpenTarget::Html),
            ("REPORT.PDF", OpenTarget::Pdf),
            ("TABLE.CSV", OpenTarget::Data(DataKind::Csv)),
            ("TABLE.TSV", OpenTarget::Data(DataKind::Tsv)),
            ("CONFIG.JSON", OpenTarget::Data(DataKind::Json)),
            ("BUNDLE.ZIP", OpenTarget::Archive(ArchiveKind::Zip)),
            ("BACKUP.TAR", OpenTarget::Archive(ArchiveKind::Tar)),
            ("BACKUP.TAR.GZ", OpenTarget::Archive(ArchiveKind::TarGz)),
            ("BACKUP.TGZ", OpenTarget::Archive(ArchiveKind::TarGz)),
            ("BACKUP.7Z", OpenTarget::Archive(ArchiveKind::SevenZ)),
            ("README.TXT", OpenTarget::Code { syntax: None }),
            ("APP.LOG", OpenTarget::Code { syntax: None }),
        ];
        for (name, expected) in cases {
            assert_eq!(
                classify_by_extension(Path::new(name)).as_ref(),
                Some(expected),
                "case {name}"
            );
        }
        assert!(matches!(
            classify_by_extension(Path::new("MAIN.RS")),
            Some(OpenTarget::Code { syntax: Some(_) })
        ));
    }

    #[test]
    fn classifies_synthetic_content_cases() {
        let shebang_py = classify_bytes(Path::new("myscript"), b"#!/usr/bin/env python3\nprint(1)\n");
        assert!(
            matches!(shebang_py, OpenTarget::Code { syntax: Some(_) }),
            "got {shebang_py:?}"
        );

        let shebang_sh = classify_bytes(Path::new("run"), b"#!/bin/sh\necho hi\n");
        assert!(
            matches!(shebang_sh, OpenTarget::Code { syntax: Some(_) }),
            "got {shebang_sh:?}"
        );

        let plain = classify_bytes(Path::new("NOTES"), b"just plain utf-8 text\n");
        assert_eq!(plain, OpenTarget::Code { syntax: None });

        let mut utf16_le = vec![0xff, 0xfe];
        for ch in "hello utf16\n".encode_utf16() {
            utf16_le.extend_from_slice(&ch.to_le_bytes());
        }
        assert!(
            matches!(
                classify_bytes(Path::new("utf16le"), &utf16_le),
                OpenTarget::Code { .. }
            ),
            "UTF-16 LE BOM should classify as text"
        );

        let mut utf16_be = vec![0xfe, 0xff];
        for ch in "hello utf16\n".encode_utf16() {
            utf16_be.extend_from_slice(&ch.to_be_bytes());
        }
        assert!(
            matches!(
                classify_bytes(Path::new("utf16be"), &utf16_be),
                OpenTarget::Code { .. }
            ),
            "UTF-16 BE BOM should classify as text"
        );

        let nul_bytes = classify_bytes(Path::new("data"), b"hello\0world");
        assert!(matches!(nul_bytes, OpenTarget::Binary { .. }));

        let bad_utf8 = classify_bytes(Path::new("raw"), &[0xff, 0x80, 0x81, 0x82]);
        assert!(matches!(bad_utf8, OpenTarget::Binary { .. }));

        let mut elf_bytes = vec![0u8; 64];
        elf_bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        let elf = classify_bytes(Path::new("a.out"), &elf_bytes);
        assert!(matches!(elf, OpenTarget::Binary { mime: Some(_) }));

        let png_bytes = std::fs::read(fixture_path("images/sample.png")).unwrap();
        assert_eq!(
            classify_bytes(Path::new("no_ext_img"), &png_bytes),
            OpenTarget::Image
        );

        let pdf_bytes = std::fs::read(fixture_path("docs/sample.pdf")).unwrap();
        assert_eq!(
            classify_bytes(Path::new("no_ext_pdf"), &pdf_bytes),
            OpenTarget::Pdf
        );
    }

    #[test]
    fn sniffing_reads_at_most_8kb() {
        let bytes_read = Arc::new(AtomicUsize::new(0));
        let fs = CountingFs {
            inner: MemFs::new(),
            bytes_read: Arc::clone(&bytes_read),
        };
        let payload = "line of plain text\n".repeat(2000);
        assert!(payload.len() > SNIFF_MAX_BYTES * 3);
        {
            let mut w = fs
                .create_write(Path::new("/big_no_ext"), WriteOpts::default())
                .unwrap();
            w.write_all(payload.as_bytes()).unwrap();
        }

        let target = classify_with_vfs(&fs, Path::new("/big_no_ext"));
        assert_eq!(target, OpenTarget::Code { syntax: None });
        assert!(
            bytes_read.load(Ordering::Relaxed) <= SNIFF_MAX_BYTES,
            "read {} bytes, expected <= {SNIFF_MAX_BYTES}",
            bytes_read.load(Ordering::Relaxed)
        );
    }

    #[test]
    fn size_guards_enforce_limits() {
        assert!(!is_text_truncated(MAX_TEXT_BYTES));
        assert!(is_text_truncated(MAX_TEXT_BYTES + 1));

        assert!(check_image_size_guard(5000, 10_000).is_ok());
        let err = check_image_size_guard(5001, 10_000).unwrap_err();
        assert!(err.message().contains("50 MP"));
    }
}
