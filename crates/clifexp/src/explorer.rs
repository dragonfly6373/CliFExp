use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::SystemTime;

use clifexp_core::preview::PreviewContent;
use clifexp_platform::config::{Density, SortBy};
use clifexp_platform::meta::{Entry, EntryKind, Perms, format_perms, format_size_si};
use clifexp_render::classify::{ArchiveKind, DataKind, OpenTarget, classify_by_extension};
use time::{Month, OffsetDateTime, UtcOffset, Weekday};

pub const SIZE_WIDTH: f32 = 96.0;
pub const TYPE_WIDTH: f32 = 150.0;
pub const MODIFIED_WIDTH: f32 = 150.0;
pub const NAME_MIN_WIDTH: f32 = 180.0;
pub const HIDDEN_ALPHA: f32 = 0.55;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub row_height: f32,
    pub icon_size: f32,
    pub name_x: f32,
    pub tile: f32,
    pub tile_icon: f32,
}

pub const fn metrics(density: Density) -> Metrics {
    match density {
        Density::Comfortable => Metrics {
            row_height: 48.0,
            icon_size: 30.0,
            name_x: 60.0,
            tile: 128.0,
            tile_icon: 56.0,
        },
        Density::Compact => Metrics {
            row_height: 28.0,
            icon_size: 18.0,
            name_x: 44.0,
            tile: 112.0,
            tile_icon: 40.0,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileIcon {
    Folder,
    Image,
    Pdf,
    Html,
    Markdown,
    Code,
    Text,
    Data,
    Archive,
    Link,
    BrokenLink,
    Special,
    Binary,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileKind {
    pub icon: FileIcon,
    pub label: String,
}

impl FileKind {
    fn new(icon: FileIcon, label: impl Into<String>) -> Self {
        Self {
            icon,
            label: label.into(),
        }
    }
}

#[derive(Debug, Default)]
pub struct FileKinds {
    by_ext: HashMap<String, FileKind>,
}

impl FileKinds {
    pub fn of_entry(&mut self, entry: &Entry) -> FileKind {
        if entry.error.is_some() {
            return FileKind::new(FileIcon::Error, "Unreadable");
        }
        self.of(&entry.name, entry.kind)
    }

    pub fn of(&mut self, name: &str, kind: EntryKind) -> FileKind {
        match kind {
            EntryKind::Dir => FileKind::new(FileIcon::Folder, "Folder"),
            EntryKind::Link {
                target_is_dir: true,
                broken: false,
            } => FileKind::new(FileIcon::Folder, "Folder link"),
            EntryKind::Link { broken: true, .. } => FileKind::new(FileIcon::BrokenLink, "Broken link"),
            EntryKind::Link { .. } => {
                let mut target = self.of_file(name);
                target.label = format!("Link to {}", lowercase_first(&target.label));
                FileKind::new(FileIcon::Link, target.label)
            }
            EntryKind::Fifo => FileKind::new(FileIcon::Special, "Named pipe"),
            EntryKind::Socket => FileKind::new(FileIcon::Special, "Socket"),
            EntryKind::BlockDevice => FileKind::new(FileIcon::Special, "Block device"),
            EntryKind::CharDevice => FileKind::new(FileIcon::Special, "Character device"),
            EntryKind::Other | EntryKind::Unknown => FileKind::new(FileIcon::Special, "Special file"),
            EntryKind::File => self.of_file(name),
        }
    }

    fn of_file(&mut self, name: &str) -> FileKind {
        let key = extension_key(name);
        if key.is_empty() {
            return FileKind::new(FileIcon::Binary, "File");
        }
        self.by_ext
            .entry(key)
            .or_insert_with_key(|key| file_kind_for_extension(key))
            .clone()
    }
}

fn extension_key(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".tar.gz") {
        return "tar.gz".to_owned();
    }
    Path::new(&lower)
        .extension()
        .and_then(|ext| ext.to_str())
        .filter(|_| !lower.starts_with('.') || lower[1..].contains('.'))
        .map_or_else(String::new, ToOwned::to_owned)
}

fn file_kind_for_extension(ext: &str) -> FileKind {
    let probe = format!("file.{ext}");
    match classify_by_extension(Path::new(&probe)) {
        Some(OpenTarget::Image) => {
            let upper = match ext {
                "jpg" | "jpeg" => "JPEG".to_owned(),
                other => other.to_ascii_uppercase(),
            };
            FileKind::new(FileIcon::Image, format!("{upper} image"))
        }
        Some(OpenTarget::Markdown) => FileKind::new(FileIcon::Markdown, "Markdown"),
        Some(OpenTarget::Html) => FileKind::new(FileIcon::Html, "HTML document"),
        Some(OpenTarget::Pdf) => FileKind::new(FileIcon::Pdf, "PDF document"),
        Some(OpenTarget::Data(DataKind::Csv)) => FileKind::new(FileIcon::Data, "CSV data"),
        Some(OpenTarget::Data(DataKind::Tsv)) => FileKind::new(FileIcon::Data, "TSV data"),
        Some(OpenTarget::Data(DataKind::Json)) => FileKind::new(FileIcon::Data, "JSON document"),
        Some(OpenTarget::Archive(kind)) => FileKind::new(FileIcon::Archive, archive_label(kind)),
        Some(OpenTarget::Code { syntax: None }) => FileKind::new(FileIcon::Text, "Plain text"),
        Some(OpenTarget::Code { syntax: Some(name) }) => {
            FileKind::new(FileIcon::Code, format!("{name} source"))
        }
        Some(OpenTarget::Binary { .. }) | None => match ext {
            "toml" => FileKind::new(FileIcon::Text, "TOML document"),
            "yaml" | "yml" => FileKind::new(FileIcon::Text, "YAML document"),
            "ini" | "cfg" | "conf" => FileKind::new(FileIcon::Text, "Configuration"),
            "lock" => FileKind::new(FileIcon::Text, "Lock file"),
            other => FileKind::new(FileIcon::Binary, format!("{} file", other.to_ascii_uppercase())),
        },
    }
}

const fn archive_label(kind: ArchiveKind) -> &'static str {
    match kind {
        ArchiveKind::Zip => "ZIP archive",
        ArchiveKind::Tar => "Tar archive",
        ArchiveKind::TarGz => "Gzip tar archive",
        ArchiveKind::SevenZ => "7-Zip archive",
    }
}

fn lowercase_first(label: &str) -> String {
    let mut chars = label.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let second_is_upper = chars.clone().next().is_some_and(char::is_uppercase);
    if second_is_upper {
        label.to_owned()
    } else {
        first.to_lowercase().chain(chars).collect()
    }
}

pub fn size_cell(entry: &Entry, child_counts: &BTreeMap<String, usize>) -> String {
    match entry.kind {
        EntryKind::Dir
        | EntryKind::Link {
            target_is_dir: true,
            broken: false,
        } => child_counts
            .get(&entry.name)
            .map_or_else(|| "—".to_owned(), |&n| items_label(n)),
        EntryKind::File | EntryKind::Link { .. } => entry.size.map_or_else(|| "—".to_owned(), format_size_si),
        _ => "—".to_owned(),
    }
}

pub fn items_label(count: usize) -> String {
    if count == 1 {
        "1 item".to_owned()
    } else {
        format!("{count} items")
    }
}

pub fn local_offset(offset_secs: i32) -> UtcOffset {
    UtcOffset::from_whole_seconds(offset_secs).unwrap_or(UtcOffset::UTC)
}

pub fn modified_cell(mtime: Option<SystemTime>, now: SystemTime, offset: UtcOffset) -> String {
    let Some(mtime) = mtime else {
        return "—".to_owned();
    };
    let when = OffsetDateTime::from(mtime).to_offset(offset);
    let today = OffsetDateTime::from(now).to_offset(offset).date();
    let clock = format!("{:02}:{:02}", when.hour(), when.minute());
    match (today - when.date()).whole_days() {
        0 => format!("Today, {clock}"),
        1 => format!("Yesterday, {clock}"),
        2..=6 => weekday_name(when.weekday()).to_owned(),
        7..=13 => "Last week".to_owned(),
        _ => short_date(when),
    }
}

const fn weekday_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

pub fn full_timestamp(mtime: Option<SystemTime>, offset: UtcOffset) -> String {
    mtime.map_or_else(
        || "—".to_owned(),
        |mtime| {
            let when = OffsetDateTime::from(mtime).to_offset(offset);
            format!("{}, {:02}:{:02}", short_date(when), when.hour(), when.minute())
        },
    )
}

fn short_date(when: OffsetDateTime) -> String {
    format!("{} {} {}", when.day(), month_abbrev(when.month()), when.year())
}

const fn month_abbrev(month: Month) -> &'static str {
    match month {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Name,
    Size,
    Type,
    Modified,
}

impl Column {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Size => "Size",
            Self::Type => "Type",
            Self::Modified => "Modified",
        }
    }

    pub const fn sort(self) -> SortBy {
        match self {
            Self::Name => SortBy::Name,
            Self::Size => SortBy::Size,
            Self::Type => SortBy::Ext,
            Self::Modified => SortBy::Mtime,
        }
    }

    pub const fn width(self) -> f32 {
        match self {
            Self::Name => NAME_MIN_WIDTH,
            Self::Size => SIZE_WIDTH,
            Self::Type => TYPE_WIDTH,
            Self::Modified => MODIFIED_WIDTH,
        }
    }
}

pub fn columns_for_width(width: f32) -> Vec<Column> {
    let mut columns = vec![Column::Name, Column::Size, Column::Type, Column::Modified];
    for drop in [Column::Type, Column::Modified, Column::Size] {
        let needed: f32 = columns.iter().map(|c| c.width()).sum();
        if needed <= width {
            break;
        }
        columns.retain(|c| *c != drop);
    }
    columns
}

pub fn sort_after_click(current: SortBy, reverse: bool, clicked: SortBy) -> (SortBy, bool) {
    if current == clicked {
        (clicked, !reverse)
    } else {
        (clicked, false)
    }
}

pub fn reveal_offset(row: usize, offset: f32, viewport: f32, row_height: f32, center: bool) -> Option<f32> {
    #[allow(clippy::cast_precision_loss)]
    let top = row as f32 * row_height;
    let bottom = top + row_height;
    if center {
        let target = (top - (viewport - row_height) / 2.0).max(0.0);
        return ((target - offset).abs() > f32::EPSILON).then_some(target);
    }
    if top < offset {
        Some(top)
    } else if bottom > offset + viewport {
        Some((bottom - viewport).max(0.0))
    } else {
        None
    }
}

pub fn highlight_segments(name: &str, indices: &[u32]) -> Vec<(String, bool)> {
    let mut segments: Vec<(String, bool)> = Vec::new();
    let mut marks = indices.iter().copied().peekable();
    for (idx, ch) in name.chars().enumerate() {
        let idx = u32::try_from(idx).unwrap_or(u32::MAX);
        while marks.next_if(|&m| m < idx).is_some() {}
        let hit = marks.next_if_eq(&idx).is_some();
        match segments.last_mut() {
            Some((text, flag)) if *flag == hit => text.push(ch),
            _ => segments.push((ch.to_string(), hit)),
        }
    }
    segments
}

pub fn meta_rows(content: &PreviewContent, offset: UtcOffset) -> Vec<(&'static str, String)> {
    match content {
        PreviewContent::Image {
            format,
            width,
            height,
            size,
            mtime,
            perms,
        } => {
            let mut rows = vec![
                ("Format", format.label().to_owned()),
                ("Dimensions", format!("{width} x {height}")),
                ("Size", format_size_si(*size)),
                ("Modified", full_timestamp(*mtime, offset)),
            ];
            push_perms(&mut rows, EntryKind::File, perms.as_ref());
            rows
        }
        PreviewContent::Metadata(meta) => {
            let mut rows = vec![("Type", meta.type_label.clone())];
            if let Some(size) = meta.size {
                rows.push(("Size", format_size_si(size)));
            }
            rows.push(("Modified", full_timestamp(meta.mtime, offset)));
            push_perms(&mut rows, meta.kind, meta.perms.as_ref());
            if let Some(target) = &meta.link_target {
                rows.push(("Target", target.to_string_lossy().into_owned()));
            }
            rows
        }
        PreviewContent::Directory { .. }
        | PreviewContent::Text { .. }
        | PreviewContent::Document { .. }
        | PreviewContent::PdfPage { .. }
        | PreviewContent::Error(_) => Vec::new(),
    }
}

fn push_perms(rows: &mut Vec<(&'static str, String)>, kind: EntryKind, perms: Option<&Perms>) {
    if perms.is_some() {
        rows.push(("Permissions", format_perms(kind, perms)));
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    use clifexp_core::preview::{ImageFormat, PreviewMeta};

    use super::*;

    fn entry(name: &str, kind: EntryKind, size: Option<u64>) -> Entry {
        Entry {
            name: name.to_owned(),
            path: PathBuf::from("/p").join(name),
            kind,
            size,
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: None,
        }
    }

    #[test]
    fn file_kinds_map_extensions_to_icons_and_labels() {
        let mut kinds = FileKinds::default();
        let cases = [
            ("src", EntryKind::Dir, FileIcon::Folder, "Folder"),
            ("shot.PNG", EntryKind::File, FileIcon::Image, "PNG image"),
            ("bay.jpg", EntryKind::File, FileIcon::Image, "JPEG image"),
            ("README.md", EntryKind::File, FileIcon::Markdown, "Markdown"),
            ("notes.html", EntryKind::File, FileIcon::Html, "HTML document"),
            ("arch.pdf", EntryKind::File, FileIcon::Pdf, "PDF document"),
            ("build.rs", EntryKind::File, FileIcon::Code, "Rust source"),
            ("log.txt", EntryKind::File, FileIcon::Text, "Plain text"),
            ("Cargo.toml", EntryKind::File, FileIcon::Text, "TOML document"),
            ("data.csv", EntryKind::File, FileIcon::Data, "CSV data"),
            ("a.tar.gz", EntryKind::File, FileIcon::Archive, "Gzip tar archive"),
            ("blob.xyz", EntryKind::File, FileIcon::Binary, "XYZ file"),
            ("LICENSE", EntryKind::File, FileIcon::Binary, "File"),
            (".bashrc", EntryKind::File, FileIcon::Binary, "File"),
            ("sock", EntryKind::Socket, FileIcon::Special, "Socket"),
        ];
        for (name, kind, icon, label) in cases {
            let got = kinds.of(name, kind);
            assert_eq!((got.icon, got.label.as_str()), (icon, label), "{name}");
        }
        let link = kinds.of(
            "latest.md",
            EntryKind::Link {
                target_is_dir: false,
                broken: false,
            },
        );
        assert_eq!(
            (link.icon, link.label.as_str()),
            (FileIcon::Link, "Link to markdown")
        );
        let pdf_link = kinds.of(
            "a.pdf",
            EntryKind::Link {
                target_is_dir: false,
                broken: false,
            },
        );
        assert_eq!(pdf_link.label, "Link to PDF document");
        let dir_link = kinds.of(
            "cur",
            EntryKind::Link {
                target_is_dir: true,
                broken: false,
            },
        );
        assert_eq!(dir_link.icon, FileIcon::Folder);
        let broken = kinds.of(
            "gone",
            EntryKind::Link {
                target_is_dir: false,
                broken: true,
            },
        );
        assert_eq!(broken.icon, FileIcon::BrokenLink);
        let mut unreadable = entry("x", EntryKind::File, None);
        unreadable.error = Some("denied".into());
        assert_eq!(kinds.of_entry(&unreadable).icon, FileIcon::Error);
    }

    #[test]
    fn size_cell_shows_child_counts_for_folders_and_human_sizes_for_files() {
        let counts: BTreeMap<String, usize> = [("src".to_owned(), 12), ("one".to_owned(), 1)].into();
        assert_eq!(
            size_cell(&entry("src", EntryKind::Dir, Some(4096)), &counts),
            "12 items"
        );
        assert_eq!(size_cell(&entry("one", EntryKind::Dir, None), &counts), "1 item");
        assert_eq!(size_cell(&entry("new", EntryKind::Dir, None), &counts), "—");
        assert_eq!(
            size_cell(&entry("a", EntryKind::File, Some(255)), &counts),
            "255 bytes"
        );
        assert_eq!(
            size_cell(&entry("b", EntryKind::File, Some(1536)), &counts),
            "1.5 kB"
        );
        assert_eq!(size_cell(&entry("c", EntryKind::Fifo, None), &counts), "—");
    }

    #[test]
    fn modified_cell_is_relative_in_the_local_offset() {
        let offset = local_offset(7 * 3600);
        let now = UNIX_EPOCH + Duration::from_secs(1_797_996_000);
        let at = |secs_before: u64| Some(now - Duration::from_secs(secs_before));
        assert_eq!(modified_cell(at(0), now, offset), "Today, 10:20");
        assert_eq!(modified_cell(at(10 * 3600), now, offset), "Today, 00:20");
        assert_eq!(modified_cell(at(11 * 3600), now, offset), "Yesterday, 23:20");
        assert_eq!(modified_cell(at(2 * 86_400), now, offset), "Monday");
        assert_eq!(modified_cell(at(5 * 86_400), now, offset), "Friday");
        assert_eq!(modified_cell(at(6 * 86_400), now, offset), "Thursday");
        assert_eq!(modified_cell(at(7 * 86_400), now, offset), "Last week");
        assert_eq!(modified_cell(at(13 * 86_400), now, offset), "Last week");
        assert_eq!(modified_cell(at(14 * 86_400), now, offset), "9 Dec 2026");
        let ahead = Some(now + Duration::from_secs(2 * 86_400));
        assert_eq!(modified_cell(ahead, now, offset), "25 Dec 2026");
        assert_eq!(modified_cell(None, now, offset), "—");
        assert_eq!(
            modified_cell(at(10 * 3600), now, UtcOffset::UTC),
            "Yesterday, 17:20"
        );
        assert_eq!(full_timestamp(at(0), offset), "23 Dec 2026, 10:20");
        assert_eq!(local_offset(i32::MAX), UtcOffset::UTC);
    }

    #[test]
    fn density_sets_row_and_icon_metrics() {
        let comfortable = metrics(Density::Comfortable);
        assert_eq!((comfortable.row_height, comfortable.icon_size), (48.0, 30.0));
        let compact = metrics(Density::Compact);
        assert_eq!((compact.row_height, compact.icon_size), (28.0, 18.0));
        for m in [comfortable, compact] {
            assert!(m.name_x > m.icon_size);
            assert!(m.tile > m.tile_icon);
        }
        assert_eq!(
            reveal_offset(20, 0.0, 480.0, 48.0, false),
            Some(21.0 * 48.0 - 480.0)
        );
        assert_eq!(reveal_offset(5, 0.0, 480.0, 48.0, false), None);
    }

    #[test]
    fn columns_drop_type_then_modified_then_size_when_narrow() {
        let all = [Column::Name, Column::Size, Column::Type, Column::Modified];
        assert_eq!(columns_for_width(900.0), all);
        assert_eq!(
            columns_for_width(500.0),
            [Column::Name, Column::Size, Column::Modified]
        );
        assert_eq!(columns_for_width(300.0), [Column::Name, Column::Size]);
        assert_eq!(columns_for_width(150.0), [Column::Name]);
    }

    #[test]
    fn clicking_the_sorted_column_toggles_direction() {
        assert_eq!(
            sort_after_click(SortBy::Name, false, SortBy::Name),
            (SortBy::Name, true)
        );
        assert_eq!(
            sort_after_click(SortBy::Name, true, SortBy::Size),
            (SortBy::Size, false)
        );
        assert_eq!(Column::Type.sort(), SortBy::Ext);
        assert_eq!(Column::Modified.sort(), SortBy::Mtime);
    }

    #[test]
    fn reveal_offset_scrolls_minimally_or_centers() {
        assert_eq!(reveal_offset(5, 0.0, 280.0, 28.0, false), None);
        assert_eq!(reveal_offset(10, 0.0, 280.0, 28.0, false), Some(28.0));
        assert_eq!(reveal_offset(2, 100.0, 280.0, 28.0, false), Some(56.0));
        assert_eq!(reveal_offset(50, 0.0, 280.0, 28.0, true), Some(1400.0 - 126.0));
        assert_eq!(reveal_offset(0, 0.0, 280.0, 28.0, true), None);
        assert_eq!(reveal_offset(0, 300.0, 280.0, 28.0, true), Some(0.0));
    }

    #[test]
    fn highlight_segments_group_matched_chars() {
        assert_eq!(
            highlight_segments("cargo.toml", &[0, 1, 6]),
            [
                ("ca".to_owned(), true),
                ("rgo.".to_owned(), false),
                ("t".to_owned(), true),
                ("oml".to_owned(), false),
            ]
        );
        assert_eq!(
            highlight_segments("é-x", &[2]),
            [("é-".to_owned(), false), ("x".to_owned(), true)]
        );
        assert_eq!(highlight_segments("abc", &[]), [("abc".to_owned(), false)]);
    }

    #[test]
    fn meta_rows_describe_images_and_metadata() {
        let offset = UtcOffset::UTC;
        let image = PreviewContent::Image {
            format: ImageFormat::Png,
            width: 640,
            height: 480,
            size: 2048,
            mtime: None,
            perms: Some(Perms::Unix(0o644)),
        };
        let rows = meta_rows(&image, offset);
        assert_eq!(rows[0], ("Format", "PNG".to_owned()));
        assert_eq!(rows[1], ("Dimensions", "640 x 480".to_owned()));
        assert_eq!(rows[2], ("Size", "2.0 kB".to_owned()));
        assert_eq!(rows[4].0, "Permissions");

        let meta = PreviewContent::Metadata(PreviewMeta {
            kind: EntryKind::File,
            type_label: "ELF binary".into(),
            size: Some(10),
            mtime: None,
            perms: None,
            link_target: Some(PathBuf::from("/usr/bin/x")),
        });
        let rows = meta_rows(&meta, offset);
        let labels: Vec<_> = rows.iter().map(|r| r.0).collect();
        assert_eq!(labels, ["Type", "Size", "Modified", "Target"]);
        assert!(meta_rows(&PreviewContent::Error("x".into()), offset).is_empty());
    }
}
