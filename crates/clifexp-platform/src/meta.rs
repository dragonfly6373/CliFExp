use std::fs::{self, DirEntry, Metadata};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::hidden::{is_hidden, is_hidden_name};

pub const DEFAULT_DATE_FORMAT: &str = "%Y-%m-%d %H:%M";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Link { target_is_dir: bool, broken: bool },
    Fifo,
    Socket,
    BlockDevice,
    CharDevice,
    Other,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perms {
    Unix(u32),
    Windows {
        readonly: bool,
        hidden: bool,
        system: bool,
        archive: bool,
        executable: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub kind: EntryKind,
    pub size: Option<u64>,
    pub mtime: Option<SystemTime>,
    pub perms: Option<Perms>,
    pub is_hidden: bool,
    pub link_target: Option<PathBuf>,
    pub error: Option<String>,
}

impl Entry {
    #[must_use]
    pub fn from_dir_entry(dir_entry: &DirEntry) -> Self {
        let path = dir_entry.path();
        let name = dir_entry.file_name().to_string_lossy().into_owned();
        Self::from_path_and_name(path, name)
    }

    #[must_use]
    pub fn from_path(path: &Path) -> Self {
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        Self::from_path_and_name(path.to_path_buf(), name)
    }

    #[must_use]
    pub fn from_path_and_name(path: PathBuf, name: String) -> Self {
        match fs::symlink_metadata(&path) {
            Ok(meta) => Self::from_metadata(path, name, &meta),
            Err(err) => Self {
                is_hidden: is_hidden_name(&name),
                name,
                path,
                kind: EntryKind::Unknown,
                size: None,
                mtime: None,
                perms: None,
                link_target: None,
                error: Some(err.to_string()),
            },
        }
    }

    pub(crate) fn from_metadata(path: PathBuf, name: String, meta: &Metadata) -> Self {
        let ft = meta.file_type();
        let (kind, link_target) = if ft.is_symlink() {
            let target = fs::read_link(&path).ok();
            let (target_is_dir, broken) = match fs::metadata(&path) {
                Ok(tmeta) => (tmeta.is_dir(), false),
                Err(_) => (false, true),
            };
            (
                EntryKind::Link {
                    target_is_dir,
                    broken,
                },
                target,
            )
        } else if ft.is_dir() {
            (EntryKind::Dir, None)
        } else if ft.is_file() {
            (EntryKind::File, None)
        } else {
            (special_kind(meta), None)
        };

        let hidden = is_hidden(&name, Some(meta));
        let perms = extract_perms(&name, meta);
        let size = Some(meta.len());
        let mtime = meta.modified().ok();

        Self {
            name,
            path,
            kind,
            size,
            mtime,
            perms,
            is_hidden: hidden,
            link_target,
            error: None,
        }
    }
}

#[cfg(unix)]
fn special_kind(meta: &Metadata) -> EntryKind {
    use std::os::unix::fs::FileTypeExt;
    let ft = meta.file_type();
    if ft.is_fifo() {
        EntryKind::Fifo
    } else if ft.is_socket() {
        EntryKind::Socket
    } else if ft.is_block_device() {
        EntryKind::BlockDevice
    } else if ft.is_char_device() {
        EntryKind::CharDevice
    } else {
        EntryKind::Other
    }
}

#[cfg(not(unix))]
fn special_kind(_meta: &Metadata) -> EntryKind {
    EntryKind::Other
}

#[cfg(unix)]
fn extract_perms(_name: &str, meta: &Metadata) -> Option<Perms> {
    use std::os::unix::fs::MetadataExt;
    Some(Perms::Unix(meta.mode()))
}

#[cfg(windows)]
fn extract_perms(name: &str, meta: &Metadata) -> Option<Perms> {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x20;
    let attrs = meta.file_attributes();
    let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.PS1".to_owned());
    Some(Perms::Windows {
        readonly: (attrs & FILE_ATTRIBUTE_READONLY) != 0,
        hidden: (attrs & FILE_ATTRIBUTE_HIDDEN) != 0,
        system: (attrs & FILE_ATTRIBUTE_SYSTEM) != 0,
        archive: (attrs & FILE_ATTRIBUTE_ARCHIVE) != 0,
        executable: is_windows_executable(name, &pathext),
    })
}

#[cfg(not(any(unix, windows)))]
fn extract_perms(_name: &str, _meta: &Metadata) -> Option<Perms> {
    None
}

#[must_use]
pub fn is_windows_executable(name: &str, pathext: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    for ext in pathext.split(';') {
        let trimmed = ext.trim();
        if !trimmed.is_empty() && lower.ends_with(&trimmed.to_ascii_lowercase()) {
            return true;
        }
    }
    false
}

#[must_use]
pub fn format_perms(kind: EntryKind, perms: Option<&Perms>) -> String {
    match perms {
        Some(Perms::Unix(mode)) => format_unix_perms(kind, *mode),
        Some(Perms::Windows {
            readonly, executable, ..
        }) => format_windows_perms(kind, *readonly, *executable),
        None => "?".to_owned(),
    }
}

#[must_use]
pub fn format_unix_perms(kind: EntryKind, mode: u32) -> String {
    let type_ch = match kind {
        EntryKind::Dir => 'd',
        EntryKind::Link { .. } => 'l',
        EntryKind::Fifo => 'p',
        EntryKind::Socket => 's',
        EntryKind::BlockDevice => 'b',
        EntryKind::CharDevice => 'c',
        EntryKind::File | EntryKind::Other | EntryKind::Unknown => '-',
    };

    let ur = if (mode & 0o400) != 0 { 'r' } else { '-' };
    let uw = if (mode & 0o200) != 0 { 'w' } else { '-' };
    let ux = match ((mode & 0o100) != 0, (mode & 0o4000) != 0) {
        (true, true) => 's',
        (false, true) => 'S',
        (true, false) => 'x',
        (false, false) => '-',
    };

    let gr = if (mode & 0o040) != 0 { 'r' } else { '-' };
    let gw = if (mode & 0o020) != 0 { 'w' } else { '-' };
    let gx = match ((mode & 0o010) != 0, (mode & 0o2000) != 0) {
        (true, true) => 's',
        (false, true) => 'S',
        (true, false) => 'x',
        (false, false) => '-',
    };

    let or = if (mode & 0o004) != 0 { 'r' } else { '-' };
    let ow = if (mode & 0o002) != 0 { 'w' } else { '-' };
    let ox = match ((mode & 0o001) != 0, (mode & 0o1000) != 0) {
        (true, true) => 't',
        (false, true) => 'T',
        (true, false) => 'x',
        (false, false) => '-',
    };

    format!("{type_ch}{ur}{uw}{ux}{gr}{gw}{gx}{or}{ow}{ox}")
}

#[must_use]
pub fn format_windows_perms(kind: EntryKind, readonly: bool, executable: bool) -> String {
    let type_ch = match kind {
        EntryKind::Dir => 'd',
        EntryKind::Link { .. } => 'l',
        _ => '-',
    };
    let w = if readonly { '-' } else { 'w' };
    let x = if executable { 'x' } else { '-' };
    format!("{type_ch}r{w}{x}")
}

#[must_use]
pub fn format_windows_attrs(hidden: bool, system: bool, archive: bool, readonly: bool) -> String {
    let h = if hidden { 'H' } else { '-' };
    let s = if system { 'S' } else { '-' };
    let a = if archive { 'A' } else { '-' };
    let r = if readonly { 'R' } else { '-' };
    format!("{h}{s}{a}{r}")
}

#[must_use]
pub fn format_size(size: Option<u64>) -> String {
    let Some(bytes) = size else {
        return "?".to_owned();
    };
    if bytes < 1024 {
        return bytes.to_string();
    }
    const UNITS: [char; 6] = ['K', 'M', 'G', 'T', 'P', 'E'];
    let mut unit_idx = 0usize;
    let mut divisor: u64 = 1024;
    while unit_idx + 1 < UNITS.len() && bytes / divisor >= 1024 {
        divisor *= 1024;
        unit_idx += 1;
    }

    let whole = bytes / divisor;
    let rem = bytes % divisor;
    if whole < 10 {
        let tenths = (u128::from(rem) * 10 + u128::from(divisor) / 2) / u128::from(divisor);
        let total_tenths = u128::from(whole) * 10 + tenths;
        if total_tenths >= 100 {
            let rounded = total_tenths / 10;
            return format!("{rounded}{}", UNITS[unit_idx]);
        }
        let w = total_tenths / 10;
        let t = total_tenths % 10;
        format!("{w}.{t}{}", UNITS[unit_idx])
    } else {
        let rounded = whole + u64::from(rem * 2 >= divisor);
        if rounded >= 1024 && unit_idx + 1 < UNITS.len() {
            format!("1.0{}", UNITS[unit_idx + 1])
        } else {
            format!("{rounded}{}", UNITS[unit_idx])
        }
    }
}

#[must_use]
pub fn format_size_si(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["kB", "MB", "GB", "TB", "PB", "EB"];
    match bytes {
        0 => return "0 bytes".to_owned(),
        1 => return "1 byte".to_owned(),
        2..1000 => return format!("{bytes} bytes"),
        _ => {}
    }
    let mut unit = 0;
    let mut divisor: u128 = 1000;
    let value = u128::from(bytes);
    let tenths = |divisor: u128| (value * 10 + divisor / 2) / divisor;
    while unit + 1 < UNITS.len() && tenths(divisor) >= 10_000 {
        divisor *= 1000;
        unit += 1;
    }
    let tenths = tenths(divisor);
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

#[must_use]
pub fn format_mtime(mtime: Option<SystemTime>, fmt: &str) -> String {
    format_mtime_with_offset(mtime, 0, fmt)
}

#[must_use]
pub fn format_mtime_with_offset(mtime: Option<SystemTime>, offset_secs: i64, fmt: &str) -> String {
    let Some(t) = mtime else {
        return "-".to_owned();
    };
    let unix_secs: i64 = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_secs()).unwrap_or(i64::MAX),
    };
    let adjusted = unix_secs.saturating_add(offset_secs);
    let (year, month, day, hour, minute, second) = civil_from_unix(adjusted);
    apply_date_format(fmt, year, month, day, hour, minute, second)
}

fn civil_from_unix(unix_secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let hour = u32::try_from(secs_of_day / 3600).unwrap_or(0);
    let minute = u32::try_from((secs_of_day % 3600) / 60).unwrap_or(0);
    let second = u32::try_from(secs_of_day % 60).unwrap_or(0);

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = u64::try_from(z - era * 146_097).unwrap_or(0);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);

    (
        year,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
        hour,
        minute,
        second,
    )
}

fn apply_date_format(
    fmt: &str,
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> String {
    let mut out = String::with_capacity(fmt.len() + 8);
    let mut chars = fmt.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.next() {
                Some('Y') => out.push_str(&format!("{year:04}")),
                Some('m') => out.push_str(&format!("{month:02}")),
                Some('d') => out.push_str(&format!("{day:02}")),
                Some('H') => out.push_str(&format!("{hour:02}")),
                Some('M') => out.push_str(&format!("{minute:02}")),
                Some('S') => out.push_str(&format!("{second:02}")),
                Some('%') => out.push('%'),
                Some(other) => {
                    out.push('%');
                    out.push(other);
                }
                None => out.push('%'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn format_size_si_uses_decimal_units() {
        for (bytes, expected) in [
            (0, "0 bytes"),
            (1, "1 byte"),
            (255, "255 bytes"),
            (999, "999 bytes"),
            (1000, "1.0 kB"),
            (1500, "1.5 kB"),
            (11_900, "11.9 kB"),
            (999_949, "999.9 kB"),
            (999_950, "1.0 MB"),
            (3_100_000, "3.1 MB"),
            (1_000_000_000, "1.0 GB"),
            (u64::MAX, "18.4 EB"),
        ] {
            assert_eq!(format_size_si(bytes), expected, "{bytes}");
        }
    }

    use std::time::Duration;

    use super::*;

    #[test]
    fn unix_perms_formatting() {
        assert_eq!(format_unix_perms(EntryKind::Dir, 0o755), "drwxr-xr-x");
        assert_eq!(format_unix_perms(EntryKind::File, 0o644), "-rw-r--r--");
        assert_eq!(
            format_unix_perms(
                EntryKind::Link {
                    target_is_dir: false,
                    broken: false
                },
                0o777
            ),
            "lrwxrwxrwx"
        );
        assert_eq!(format_unix_perms(EntryKind::File, 0o4755), "-rwsr-xr-x");
        assert_eq!(format_unix_perms(EntryKind::File, 0o4644), "-rwSr--r--");
        assert_eq!(format_unix_perms(EntryKind::Dir, 0o2755), "drwxr-sr-x");
        assert_eq!(format_unix_perms(EntryKind::Dir, 0o1777), "drwxrwxrwt");
        assert_eq!(format_unix_perms(EntryKind::Dir, 0o1666), "drw-rw-rwT");
        assert_eq!(format_perms(EntryKind::File, None), "?");
    }

    #[test]
    fn windows_perms_and_attrs_formatting() {
        assert_eq!(format_windows_perms(EntryKind::Dir, false, false), "drw-");
        assert_eq!(format_windows_perms(EntryKind::File, true, false), "-r--");
        assert_eq!(format_windows_perms(EntryKind::File, false, true), "-rwx");
        assert_eq!(format_windows_perms(EntryKind::File, true, true), "-r-x");
        assert_eq!(format_windows_attrs(true, false, true, true), "H-AR");
        assert!(is_windows_executable("app.EXE", ".COM;.EXE;.BAT"));
        assert!(!is_windows_executable("notes.txt", ".COM;.EXE;.BAT"));
    }

    #[test]
    fn human_size_formatting() {
        assert_eq!(format_size(None), "?");
        assert_eq!(format_size(Some(0)), "0");
        assert_eq!(format_size(Some(1023)), "1023");
        assert_eq!(format_size(Some(1024)), "1.0K");
        assert_eq!(format_size(Some(1536)), "1.5K");
        assert_eq!(format_size(Some(10 * 1024)), "10K");
        assert_eq!(format_size(Some(5 * 1024 * 1024 * 1024)), "5.0G");
        assert_eq!(format_size(Some(34 * 1024 * 1024)), "34M");
    }

    #[test]
    fn mtime_formatting() {
        assert_eq!(format_mtime(None, DEFAULT_DATE_FORMAT), "-");
        let ts = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(format_mtime(Some(ts), DEFAULT_DATE_FORMAT), "2023-11-14 22:13");
        assert_eq!(
            format_mtime_with_offset(Some(ts), 7 * 3600, "%Y/%m/%d %H:%M:%S"),
            "2023/11/15 05:13:20"
        );
    }

    #[cfg(unix)]
    #[test]
    fn broken_symlink_and_unreadable_entry() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken_link");
        symlink("does_not_exist", &broken).unwrap();
        let entry = Entry::from_path(&broken);
        assert_eq!(
            entry.kind,
            EntryKind::Link {
                target_is_dir: false,
                broken: true
            }
        );
        assert_eq!(entry.link_target.as_deref(), Some(Path::new("does_not_exist")));
        assert!(entry.error.is_none());

        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        let inside = locked.join("secret.txt");
        fs::write(&inside, b"hi").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let unreadable = Entry::from_path(&inside);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        if unreadable.error.is_some() {
            assert_eq!(unreadable.kind, EntryKind::Unknown);
            assert!(unreadable.size.is_none());
            assert!(unreadable.mtime.is_none());
            assert!(unreadable.perms.is_none());
        }
    }
}
