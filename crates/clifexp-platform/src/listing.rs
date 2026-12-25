use std::cmp::Ordering;
use std::io;
use std::num::NonZero;
use std::path::Path;
use std::thread;

use crate::config::{GeneralConfig, SortBy};
use crate::hidden::is_hidden_name;
use crate::meta::{Entry, EntryKind};
use crate::vfs::{VDirEntry, VMetadata, VPath, VfsCaps, VfsRegistry, VirtualFs};

pub const PARALLEL_THRESHOLD: usize = 1_000;
const ENTRIES_PER_WORKER: usize = 500;
const MAX_WORKERS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListOptions {
    pub show_hidden: bool,
    pub sort: SortBy,
    pub sort_reverse: bool,
    pub dirs_first: bool,
}

impl Default for ListOptions {
    fn default() -> Self {
        Self {
            show_hidden: false,
            sort: SortBy::Name,
            sort_reverse: false,
            dirs_first: true,
        }
    }
}

impl From<&GeneralConfig> for ListOptions {
    fn from(cfg: &GeneralConfig) -> Self {
        Self {
            show_hidden: cfg.show_hidden,
            sort: cfg.sort,
            sort_reverse: cfg.sort_reverse,
            dirs_first: cfg.dirs_first,
        }
    }
}

pub fn list_vpath(registry: &VfsRegistry, vpath: &VPath, opts: &ListOptions) -> io::Result<Vec<Entry>> {
    let vfs = registry.resolve(vpath)?;
    list_dir(vfs.as_ref(), &vpath.path, opts)
}

pub fn list_dir(vfs: &dyn VirtualFs, path: &Path, opts: &ListOptions) -> io::Result<Vec<Entry>> {
    list_dir_with_threshold(vfs, path, opts, PARALLEL_THRESHOLD)
}

pub fn list_dir_with_threshold(
    vfs: &dyn VirtualFs,
    path: &Path,
    opts: &ListOptions,
    threshold: usize,
) -> io::Result<Vec<Entry>> {
    let iter = vfs.read_dir(path)?;
    let has_hidden_attr = vfs.capabilities().contains(VfsCaps::HIDDEN_ATTR);

    let mut raw = Vec::new();
    for item in iter {
        let Ok(de) = item else {
            continue;
        };
        if !opts.show_hidden && is_hidden_name(&de.name) {
            continue;
        }
        raw.push(de);
    }

    let mut entries = build_entries(vfs, raw, opts.show_hidden || !has_hidden_attr, threshold);
    sort_entries(&mut entries, opts);
    Ok(entries)
}

fn worker_count(entries: usize, cores: usize) -> usize {
    entries
        .div_ceil(ENTRIES_PER_WORKER)
        .clamp(1, cores.clamp(1, MAX_WORKERS))
}

fn build_entries(
    vfs: &dyn VirtualFs,
    raw: Vec<VDirEntry>,
    keep_all_hidden_attr: bool,
    threshold: usize,
) -> Vec<Entry> {
    if raw.len() <= threshold {
        let mut out = Vec::with_capacity(raw.len());
        for de in raw {
            let entry = resolve_entry(vfs, de);
            if keep_all_hidden_attr || !entry.is_hidden {
                out.push(entry);
            }
        }
        return out;
    }

    let cores = thread::available_parallelism().map_or(2, NonZero::get);
    let workers = worker_count(raw.len(), cores);
    let chunk_size = raw.len().div_ceil(workers);
    let mut chunks: Vec<Vec<VDirEntry>> = Vec::with_capacity(workers);
    let mut iter = raw.into_iter();
    loop {
        let chunk: Vec<VDirEntry> = iter.by_ref().take(chunk_size).collect();
        if chunk.is_empty() {
            break;
        }
        chunks.push(chunk);
    }

    let parts: Vec<Vec<Entry>> = thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                scope.spawn(move || {
                    let mut local = Vec::with_capacity(chunk.len());
                    for de in chunk {
                        let entry = resolve_entry(vfs, de);
                        if keep_all_hidden_attr || !entry.is_hidden {
                            local.push(entry);
                        }
                    }
                    local
                })
            })
            .collect();

        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });

    let total: usize = parts.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(total);
    for mut part in parts {
        out.append(&mut part);
    }
    out
}

fn resolve_entry(vfs: &dyn VirtualFs, de: VDirEntry) -> Entry {
    if let Some(meta) = de.metadata {
        return entry_from_vmeta(de.name, de.path, meta);
    }
    match vfs.symlink_metadata(&de.path) {
        Ok(meta) => entry_from_vmeta(de.name, de.path, meta),
        Err(err) => Entry {
            is_hidden: is_hidden_name(&de.name),
            name: de.name,
            path: de.path,
            kind: EntryKind::Unknown,
            size: None,
            mtime: None,
            perms: None,
            link_target: None,
            error: Some(err.to_string()),
        },
    }
}

fn entry_from_vmeta(name: String, path: std::path::PathBuf, meta: VMetadata) -> Entry {
    Entry {
        name,
        path,
        kind: meta.kind,
        size: Some(meta.size),
        mtime: meta.mtime,
        perms: meta.perms,
        is_hidden: meta.is_hidden,
        link_target: meta.link_target,
        error: None,
    }
}

pub fn sort_entries(entries: &mut [Entry], opts: &ListOptions) {
    entries.sort_unstable_by(|a, b| compare_entries(a, b, opts));
}

#[must_use]
pub fn compare_entries(a: &Entry, b: &Entry, opts: &ListOptions) -> Ordering {
    if opts.dirs_first {
        let a_dir = is_dir_like(a.kind);
        let b_dir = is_dir_like(b.kind);
        if a_dir != b_dir {
            return if a_dir { Ordering::Less } else { Ordering::Greater };
        }
    }

    let primary = match opts.sort {
        SortBy::Name => natural_cmp(&a.name, &b.name),
        SortBy::Size => a.size.cmp(&b.size).then_with(|| natural_cmp(&a.name, &b.name)),
        SortBy::Mtime => a.mtime.cmp(&b.mtime).then_with(|| natural_cmp(&a.name, &b.name)),
        SortBy::Ext => natural_cmp_ci(entry_ext(a), entry_ext(b)).then_with(|| natural_cmp(&a.name, &b.name)),
    };

    if opts.sort_reverse {
        primary.reverse()
    } else {
        primary
    }
}

#[must_use]
pub const fn is_dir_like(kind: EntryKind) -> bool {
    matches!(
        kind,
        EntryKind::Dir
            | EntryKind::Link {
                target_is_dir: true,
                ..
            }
    )
}

fn entry_ext(entry: &Entry) -> &str {
    if is_dir_like(entry.kind) {
        return "";
    }
    match entry.name.rfind('.') {
        Some(pos) if pos > 0 && pos + 1 < entry.name.len() => &entry.name[pos + 1..],
        _ => "",
    }
}

#[must_use]
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    natural_cmp_ci(a, b).then_with(|| a.cmp(b))
}

#[must_use]
pub fn natural_cmp_ci(a: &str, b: &str) -> Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let mut ia = 0;
    let mut ib = 0;

    while ia < ab.len() && ib < bb.len() {
        let ba = ab[ia];
        let bp = bb[ib];

        if ba.is_ascii_digit() && bp.is_ascii_digit() {
            let ja = scan_digits(ab, ia);
            let jb = scan_digits(bb, ib);
            let ord = compare_digit_runs(&ab[ia..ja], &bb[ib..jb]);
            if ord != Ordering::Equal {
                return ord;
            }
            ia = ja;
            ib = jb;
        } else if ba < 0x80 && bp < 0x80 {
            let ord = ba.to_ascii_lowercase().cmp(&bp.to_ascii_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
            ia += 1;
            ib += 1;
        } else {
            let ca = a[ia..].chars().next().unwrap_or('\0');
            let cb = b[ib..].chars().next().unwrap_or('\0');
            let ord = ca.to_lowercase().cmp(cb.to_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
            ia += ca.len_utf8();
            ib += cb.len_utf8();
        }
    }

    ab.len().saturating_sub(ia).cmp(&bb.len().saturating_sub(ib))
}

fn scan_digits(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i
}

fn compare_digit_runs(a: &[u8], b: &[u8]) -> Ordering {
    let a_trimmed = trim_leading_zeros(a);
    let b_trimmed = trim_leading_zeros(b);
    a_trimmed
        .len()
        .cmp(&b_trimmed.len())
        .then_with(|| a_trimmed.cmp(b_trimmed))
}

fn trim_leading_zeros(bytes: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < bytes.len() && bytes[i] == b'0' {
        i += 1;
    }
    &bytes[i..]
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write as _;
    use std::time::{Duration, UNIX_EPOCH};

    use crate::vfs::{LocalFs, MemFs, WriteOpts};

    use super::*;

    fn make_entry(name: &str, kind: EntryKind, size: Option<u64>, mtime_secs: Option<u64>) -> Entry {
        Entry {
            name: name.to_owned(),
            path: std::path::PathBuf::from(name),
            kind,
            size,
            mtime: mtime_secs.map(|s| UNIX_EPOCH + Duration::from_secs(s)),
            perms: None,
            is_hidden: is_hidden_name(name),
            link_target: None,
            error: None,
        }
    }

    #[test]
    fn natural_sort_numbers_case_and_unicode() {
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(natural_cmp("file10", "file2"), Ordering::Greater);
        assert_eq!(natural_cmp("a1b2", "a1b10"), Ordering::Less);
        assert_eq!(
            natural_cmp("99999999999999999999999999", "100000000000000000000000000"),
            Ordering::Less
        );

        assert_eq!(natural_cmp("Alpha", "beta"), Ordering::Less);
        assert_eq!(natural_cmp("alpha", "Beta"), Ordering::Less);
        assert_eq!(natural_cmp_ci("Alpha", "alpha"), Ordering::Equal);

        assert_eq!(natural_cmp("café2", "café10"), Ordering::Less);
        assert_eq!(natural_cmp("日本語2.txt", "日本語10.txt"), Ordering::Less);
        assert_eq!(natural_cmp_ci("Äpfel", "äpfel"), Ordering::Equal);
    }

    #[test]
    fn sort_dirs_first_and_modes() {
        let mut entries = vec![
            make_entry("file10.txt", EntryKind::File, Some(50), Some(200)),
            make_entry("file2.rs", EntryKind::File, Some(300), Some(100)),
            make_entry("z_dir", EntryKind::Dir, Some(0), Some(300)),
            make_entry("a_dir", EntryKind::Dir, Some(0), Some(50)),
        ];

        sort_entries(&mut entries, &ListOptions::default());
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["a_dir", "z_dir", "file2.rs", "file10.txt"]);

        let rev_name = ListOptions {
            sort_reverse: true,
            ..ListOptions::default()
        };
        sort_entries(&mut entries, &rev_name);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["z_dir", "a_dir", "file10.txt", "file2.rs"]);

        let by_size = ListOptions {
            sort: SortBy::Size,
            ..ListOptions::default()
        };
        sort_entries(&mut entries, &by_size);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["a_dir", "z_dir", "file10.txt", "file2.rs"]);

        let by_mtime = ListOptions {
            sort: SortBy::Mtime,
            ..ListOptions::default()
        };
        sort_entries(&mut entries, &by_mtime);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["a_dir", "z_dir", "file2.rs", "file10.txt"]);

        let by_ext = ListOptions {
            sort: SortBy::Ext,
            ..ListOptions::default()
        };
        sort_entries(&mut entries, &by_ext);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["a_dir", "z_dir", "file2.rs", "file10.txt"]);

        let mixed = ListOptions {
            dirs_first: false,
            ..ListOptions::default()
        };
        sort_entries(&mut entries, &mixed);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["a_dir", "file2.rs", "file10.txt", "z_dir"]);
    }

    #[test]
    fn list_dir_works_on_local_and_mem_vfs() {
        let mem = MemFs::new();
        mem.create_dir(Path::new("/sub")).unwrap();
        {
            let mut w = mem
                .create_write(Path::new("/.hidden"), WriteOpts::default())
                .unwrap();
            w.write_all(b"x").unwrap();
        }
        {
            let mut w = mem
                .create_write(Path::new("/file10"), WriteOpts::default())
                .unwrap();
            w.write_all(b"10").unwrap();
        }
        {
            let mut w = mem
                .create_write(Path::new("/file2"), WriteOpts::default())
                .unwrap();
            w.write_all(b"2").unwrap();
        }

        let visible = list_dir(&mem, Path::new("/"), &ListOptions::default()).unwrap();
        let names: Vec<&str> = visible.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["sub", "file2", "file10"]);

        let with_hidden = list_dir(
            &mem,
            Path::new("/"),
            &ListOptions {
                show_hidden: true,
                ..ListOptions::default()
            },
        )
        .unwrap();
        let names: Vec<&str> = with_hidden.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["sub", ".hidden", "file2", "file10"]);

        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("alpha")).unwrap();
        fs::write(dir.path().join("file10.txt"), b"a").unwrap();
        fs::write(dir.path().join("file2.txt"), b"b").unwrap();
        fs::write(dir.path().join(".secret"), b"c").unwrap();

        let local = list_dir(&LocalFs, dir.path(), &ListOptions::default()).unwrap();
        let names: Vec<&str> = local.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "file2.txt", "file10.txt"]);
    }

    #[test]
    fn worker_count_scales_with_entries_and_stays_within_cores() {
        assert_eq!(worker_count(0, 12), 1);
        assert_eq!(worker_count(250, 12), 1);
        assert_eq!(worker_count(1_001, 12), 3);
        assert_eq!(worker_count(2_000, 12), 4);
        assert_eq!(worker_count(10_000, 12), MAX_WORKERS);
        assert_eq!(worker_count(10_000, 2), 2);
        assert_eq!(worker_count(10_000, 1), 1);
        assert_eq!(worker_count(10_000, 0), 1);
    }

    #[test]
    fn list_dir_parallel_path_above_threshold() {
        let mem = MemFs::new();
        let count = PARALLEL_THRESHOLD + 50;
        for i in 0..count {
            let p = format!("/item_{i}");
            let mut w = mem.create_write(Path::new(&p), WriteOpts::default()).unwrap();
            w.write_all(b"x").unwrap();
        }

        let entries = list_dir(&mem, Path::new("/"), &ListOptions::default()).unwrap();
        assert_eq!(entries.len(), count);
        assert_eq!(entries[0].name, "item_0");
        assert_eq!(entries[2].name, "item_2");
        assert_eq!(entries[10].name, "item_10");
    }
}
