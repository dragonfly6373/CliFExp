use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsKind {
    Linux,
    Macos,
    Windows,
}

impl OsKind {
    #[must_use]
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::Macos
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Self::Linux
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Macos => "macos",
            Self::Windows => "windows",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BookmarkTarget {
    Path(String),
    PerOs(BTreeMap<String, String>),
}

impl BookmarkTarget {
    #[must_use]
    pub fn raw_for_os(&self, os: OsKind) -> Option<&str> {
        match self {
            Self::Path(s) => Some(s.as_str()),
            Self::PerOs(map) => map.get(os.as_str()).map(String::as_str),
        }
    }

    #[must_use]
    pub fn resolve(&self, os: OsKind, home: Option<&Path>) -> Option<PathBuf> {
        let raw = self.raw_for_os(os)?;
        if raw.is_empty() {
            return None;
        }
        Some(expand_tilde(raw, home))
    }

    pub fn set_for_os(&mut self, os: OsKind, path: String) {
        match self {
            Self::Path(existing) => {
                if *existing == path {
                    return;
                }
                let mut map = BTreeMap::new();
                map.insert(os.as_str().to_owned(), path);
                *self = Self::PerOs(map);
            }
            Self::PerOs(map) => {
                map.insert(os.as_str().to_owned(), path);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBookmark {
    pub name: String,
    pub path: Option<PathBuf>,
    pub exists: bool,
}

#[derive(Debug)]
pub enum BookmarkError {
    InvalidName(String),
    AlreadyExists(String),
    NotFound(String),
    Parse(String),
    Io(io::Error),
}

impl fmt::Display for BookmarkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName(name) => {
                write!(f, "invalid bookmark name '{name}' (use letters, digits, _ or -)")
            }
            Self::AlreadyExists(name) => write!(f, "bookmark '{name}' already exists"),
            Self::NotFound(name) => write!(f, "bookmark '{name}' does not exist"),
            Self::Parse(msg) => write!(f, "failed to parse bookmarks.toml: {msg}"),
            Self::Io(err) => write!(f, "bookmarks.toml I/O error: {err}"),
        }
    }
}

impl std::error::Error for BookmarkError {}

impl From<io::Error> for BookmarkError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookmarkStore {
    #[serde(default)]
    pub bookmarks: BTreeMap<String, BookmarkTarget>,
}

impl BookmarkStore {
    #[must_use]
    pub fn is_valid_name(name: &str) -> bool {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }

    #[must_use]
    pub fn suggest_name(path: &Path) -> String {
        let raw = path.file_name().and_then(|n| n.to_str()).unwrap_or("bookmark");
        let mut out = String::with_capacity(raw.len());
        for ch in raw.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                out.push(ch);
            } else if ch.is_whitespace() || ch == '.' {
                out.push('-');
            }
        }
        let trimmed = out.trim_matches('-').to_owned();
        if trimmed.is_empty() {
            "bookmark".to_owned()
        } else {
            trimmed
        }
    }

    pub fn parse(src: &str) -> Result<Self, BookmarkError> {
        toml::from_str(src).map_err(|e| BookmarkError::Parse(e.to_string()))
    }

    pub fn load(path: &Path) -> Result<Self, BookmarkError> {
        match fs::read_to_string(path) {
            Ok(content) => Self::parse(&content),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(BookmarkError::Io(err)),
        }
    }

    pub fn update_file<F>(path: &Path, change: F) -> Result<Self, BookmarkError>
    where
        F: FnOnce(&mut Self) -> Result<(), BookmarkError>,
    {
        let mut store = Self::load(path)?;
        change(&mut store)?;
        store.save(path)?;
        Ok(store)
    }

    pub fn save(&self, path: &Path) -> Result<(), BookmarkError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let serialized = toml::to_string_pretty(self).map_err(|e| BookmarkError::Parse(e.to_string()))?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bookmarks.toml");
        let tmp_name = format!(".{file_name}.{}.tmp", std::process::id());
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, serialized)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    #[must_use]
    pub fn resolved_entries(&self, os: OsKind, home: Option<&Path>) -> Vec<ResolvedBookmark> {
        self.bookmarks
            .iter()
            .map(|(name, target)| {
                let path = target.resolve(os, home);
                let exists = path.as_deref().is_some_and(Path::is_dir);
                ResolvedBookmark {
                    name: name.clone(),
                    path,
                    exists,
                }
            })
            .collect()
    }

    pub fn add(&mut self, name: &str, path: &Path) -> Result<(), BookmarkError> {
        if !Self::is_valid_name(name) {
            return Err(BookmarkError::InvalidName(name.to_owned()));
        }
        if self.bookmarks.contains_key(name) {
            return Err(BookmarkError::AlreadyExists(name.to_owned()));
        }
        self.bookmarks.insert(
            name.to_owned(),
            BookmarkTarget::Path(path.to_string_lossy().into_owned()),
        );
        Ok(())
    }

    pub fn upsert_for_os(&mut self, name: &str, path: &Path, os: OsKind) -> Result<(), BookmarkError> {
        if !Self::is_valid_name(name) {
            return Err(BookmarkError::InvalidName(name.to_owned()));
        }
        let raw = path.to_string_lossy().into_owned();
        if let Some(existing) = self.bookmarks.get_mut(name) {
            existing.set_for_os(os, raw);
        } else {
            self.bookmarks.insert(name.to_owned(), BookmarkTarget::Path(raw));
        }
        Ok(())
    }

    pub fn rename(&mut self, old_name: &str, new_name: &str) -> Result<(), BookmarkError> {
        if !Self::is_valid_name(new_name) {
            return Err(BookmarkError::InvalidName(new_name.to_owned()));
        }
        if old_name == new_name {
            return if self.bookmarks.contains_key(old_name) {
                Ok(())
            } else {
                Err(BookmarkError::NotFound(old_name.to_owned()))
            };
        }
        if self.bookmarks.contains_key(new_name) {
            return Err(BookmarkError::AlreadyExists(new_name.to_owned()));
        }
        let Some(target) = self.bookmarks.remove(old_name) else {
            return Err(BookmarkError::NotFound(old_name.to_owned()));
        };
        self.bookmarks.insert(new_name.to_owned(), target);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        self.bookmarks.remove(name).is_some()
    }
}

#[must_use]
fn expand_tilde(raw: &str, home: Option<&Path>) -> PathBuf {
    if let Some(home_dir) = home {
        if raw == "~" {
            return home_dir.to_path_buf();
        }
        if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
            return home_dir.join(rest);
        }
    }
    PathBuf::from(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_per_os_targets() {
        let src = r#"
[bookmarks]
dl = "/home/me/Downloads"
work = { windows = 'C:\Users\Dev\Projects', macos = "~/projects", linux = "~/projects" }
"#;
        let store = BookmarkStore::parse(src).expect("parse bookmarks");
        let home = Path::new("/home/me");
        assert_eq!(
            store.bookmarks["dl"].resolve(OsKind::Linux, Some(home)),
            Some(PathBuf::from("/home/me/Downloads"))
        );
        assert_eq!(
            store.bookmarks["work"].resolve(OsKind::Linux, Some(home)),
            Some(PathBuf::from("/home/me/projects"))
        );
        assert_eq!(
            store.bookmarks["work"].resolve(OsKind::Macos, Some(home)),
            Some(PathBuf::from("/home/me/projects"))
        );
        assert_eq!(
            store.bookmarks["work"].resolve(OsKind::Windows, Some(home)),
            Some(PathBuf::from(r"C:\Users\Dev\Projects"))
        );
    }

    #[test]
    fn missing_os_key_resolves_to_none() {
        let src = r#"
[bookmarks]
win_only = { windows = 'C:\Work' }
"#;
        let store = BookmarkStore::parse(src).expect("parse");
        let resolved = store.resolved_entries(OsKind::Linux, Some(Path::new("/home/me")));
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].name, "win_only");
        assert_eq!(resolved[0].path, None);
        assert!(!resolved[0].exists);
    }

    #[test]
    fn add_rename_remove_and_clash_validation() {
        let mut store = BookmarkStore::default();
        assert!(matches!(
            store.add("bad name!", Path::new("/tmp")),
            Err(BookmarkError::InvalidName(_))
        ));
        store.add("proj_1", Path::new("/tmp/a")).expect("add");
        assert!(matches!(
            store.add("proj_1", Path::new("/tmp/b")),
            Err(BookmarkError::AlreadyExists(_))
        ));
        store.add("docs-2", Path::new("/tmp/docs")).expect("add second");
        assert!(matches!(
            store.rename("proj_1", "docs-2"),
            Err(BookmarkError::AlreadyExists(_))
        ));
        store.rename("proj_1", "clifexp").expect("rename");
        assert!(!store.bookmarks.contains_key("proj_1"));
        assert!(store.bookmarks.contains_key("clifexp"));
        assert!(store.remove("clifexp"));
        assert!(!store.remove("clifexp"));
    }

    #[test]
    fn atomic_save_and_reload_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("bookmarks.toml");
        let target_dir = dir.path().join("my-folder");
        fs::create_dir_all(&target_dir).expect("mkdir");

        let mut store = BookmarkStore::default();
        store.add("work", &target_dir).expect("add");
        store
            .add("gone", &dir.path().join("missing"))
            .expect("add missing");
        store.save(&file).expect("save");

        let reloaded = BookmarkStore::load(&file).expect("load");
        assert_eq!(reloaded, store);

        let resolved = reloaded.resolved_entries(OsKind::current(), None);
        let work = resolved.iter().find(|b| b.name == "work").expect("work");
        let gone = resolved.iter().find(|b| b.name == "gone").expect("gone");
        assert!(work.exists);
        assert!(!gone.exists);
    }

    #[test]
    fn suggest_name_sanitizes_folder_names() {
        assert_eq!(
            BookmarkStore::suggest_name(Path::new("/home/u/My Project.v1")),
            "My-Project-v1"
        );
        assert_eq!(BookmarkStore::suggest_name(Path::new("/")), "bookmark");
    }

    #[test]
    fn a_misspelled_top_level_table_is_a_parse_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("bookmarks.toml");
        fs::write(&file, "[bookmark]\ndl = \"/tmp\"\n").expect("write");
        assert!(matches!(BookmarkStore::load(&file), Err(BookmarkError::Parse(_))));
        assert!(matches!(
            BookmarkStore::parse("[bookmarks]\na = \"/x\"\n[extra]\nb = 1\n"),
            Err(BookmarkError::Parse(_))
        ));
    }

    fn broken_files(dir: &Path) -> Vec<(&'static str, PathBuf)> {
        let malformed = dir.join("malformed.toml");
        fs::write(&malformed, "[bookmarks\ndl = ").expect("write");
        let binary = dir.join("binary.toml");
        fs::write(&binary, [0x5b, 0xff, 0xfe, 0x00, 0x80]).expect("write");
        let misspelled = dir.join("misspelled.toml");
        fs::write(&misspelled, "[bookmark]\nkeep = \"/keep\"\n").expect("write");
        let folder = dir.join("folder.toml");
        fs::create_dir(&folder).expect("mkdir");
        vec![
            ("malformed", malformed),
            ("non-utf8", binary),
            ("misspelled", misspelled),
            ("directory", folder),
        ]
    }

    fn snapshot(path: &Path) -> Option<Vec<u8>> {
        fs::read(path).ok()
    }

    #[test]
    fn unreadable_files_are_never_overwritten_by_add_rename_or_remove() {
        let dir = tempfile::tempdir().expect("tempdir");
        for (label, file) in broken_files(dir.path()) {
            let before = snapshot(&file);
            let added = BookmarkStore::update_file(&file, |store| store.add("new", Path::new("/tmp")));
            assert!(
                matches!(added, Err(BookmarkError::Parse(_) | BookmarkError::Io(_))),
                "{label}: {added:?}"
            );
            let renamed = BookmarkStore::update_file(&file, |store| store.rename("keep", "other"));
            assert!(
                matches!(renamed, Err(BookmarkError::Parse(_) | BookmarkError::Io(_))),
                "{label}: {renamed:?}"
            );
            let removed = BookmarkStore::update_file(&file, |store| {
                if store.remove("keep") {
                    Ok(())
                } else {
                    Err(BookmarkError::NotFound("keep".to_owned()))
                }
            });
            assert!(
                matches!(removed, Err(BookmarkError::Parse(_) | BookmarkError::Io(_))),
                "{label}: {removed:?}"
            );
            assert_eq!(snapshot(&file), before, "{label}");
            assert_eq!(file.is_dir(), label == "directory", "{label}");
        }
        assert_eq!(fs::read_dir(dir.path()).expect("read_dir").count(), 4);
    }

    #[test]
    fn the_error_text_is_the_bookmark_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = broken_files(dir.path());
        let parse = BookmarkStore::load(&files[0].1).expect_err("malformed");
        assert!(parse.to_string().starts_with("failed to parse bookmarks.toml: "));
        let io = BookmarkStore::load(&files[3].1).expect_err("directory");
        assert!(io.to_string().starts_with("bookmarks.toml I/O error: "));
    }

    #[test]
    fn repairing_the_file_makes_changes_work_again() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("bookmarks.toml");
        fs::write(&file, "[bookmark]\nold = \"/old\"\n").expect("write");
        assert!(BookmarkStore::update_file(&file, |s| s.add("a", Path::new("/a"))).is_err());
        fs::write(&file, "[bookmarks]\nold = \"/old\"\n").expect("repair");
        let store = BookmarkStore::update_file(&file, |s| s.add("a", Path::new("/a"))).expect("add");
        assert_eq!(store.bookmarks.len(), 2);
        let store = BookmarkStore::update_file(&file, |s| s.rename("a", "b")).expect("rename");
        assert!(store.bookmarks.contains_key("b"));
        let store = BookmarkStore::update_file(&file, |s| {
            s.remove("old");
            Ok(())
        })
        .expect("remove");
        assert_eq!(BookmarkStore::load(&file).expect("reload"), store);
        assert_eq!(store.bookmarks.keys().collect::<Vec<_>>(), vec!["b"]);
    }

    #[test]
    fn a_missing_file_is_an_empty_list_and_is_created_by_the_first_change() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("nested/bookmarks.toml");
        assert_eq!(
            BookmarkStore::load(&file).expect("load"),
            BookmarkStore::default()
        );
        let store = BookmarkStore::update_file(&file, |s| s.add("a", Path::new("/a"))).expect("add");
        assert_eq!(BookmarkStore::load(&file).expect("reload"), store);
    }

    #[test]
    fn a_rejected_change_leaves_a_valid_file_untouched() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("bookmarks.toml");
        fs::write(&file, "# mine\n[bookmarks]\na = \"/a\"\n").expect("write");
        let before = snapshot(&file);
        let clash = BookmarkStore::update_file(&file, |s| s.add("a", Path::new("/b")));
        assert!(matches!(clash, Err(BookmarkError::AlreadyExists(_))));
        assert_eq!(snapshot(&file), before);
    }
}
