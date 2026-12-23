//! Trash integration (adr/0007, adr/0017, adr/0019 §4).
//!
//! Spec: filesystem-platform.md §5. `rm` reaches the OS trash only through [`TrashBackend`], so the unmaintained
//! `trash` crate can be replaced without touching the engine, and tests can use a fake.

use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrashedItem {
    pub id: String,
}

pub trait TrashBackend: Send + Sync {
    fn trash(&self, path: &Path) -> io::Result<TrashedItem>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemTrash;

impl TrashBackend for SystemTrash {
    fn trash(&self, path: &Path) -> io::Result<TrashedItem> {
        let deleted_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        trash::delete(path).map_err(|error| io::Error::other(error.to_string()))?;
        Ok(TrashedItem {
            id: deleted_at.to_string(),
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoTrash;

impl TrashBackend for NoTrash {
    fn trash(&self, _path: &Path) -> io::Result<TrashedItem> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "trash unavailable"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_trash_is_unsupported() {
        let error = NoTrash.trash(Path::new("/x")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    }

    #[cfg(any(
        windows,
        all(
            unix,
            not(target_os = "macos"),
            not(target_os = "ios"),
            not(target_os = "android")
        )
    ))]
    #[test]
    #[ignore = "moves a file to the real OS trash; run with --ignored"]
    fn system_trash_moves_a_file_into_the_os_trash() {
        let base = directories::BaseDirs::new()
            .map_or_else(std::env::temp_dir, |dirs| dirs.home_dir().to_path_buf());
        let dir = tempfile::tempdir_in(base).unwrap();
        let file = dir.path().join("clifexp-trash-probe.txt");
        std::fs::write(&file, b"probe").unwrap();

        let item = SystemTrash.trash(&file).unwrap();
        assert!(!file.exists());
        assert!(item.id.parse::<u64>().is_ok());

        let canonical_dir = dir.path().canonicalize().unwrap();
        let found: Vec<_> = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|entry| entry.original_parent == canonical_dir && entry.name == "clifexp-trash-probe.txt")
            .collect();
        assert_eq!(found.len(), 1);
        trash::os_limited::purge_all(found).unwrap();
    }
}
