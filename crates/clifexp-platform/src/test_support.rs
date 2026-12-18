//! Test helpers shared by the workspace crates (adr/0013, T004).
//!
//! Available in this crate's own unit tests, and to other crates through the `test-support` feature:
//!
//! ```toml
//! [dev-dependencies]
//! clifexp-platform = { workspace = true, features = ["test-support"] }
//! ```

use std::fs;
use std::path::{Path, PathBuf};

/// Root of the committed fixture tree (`tests/fixtures/` at the workspace root).
pub fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// Path of a committed fixture, relative to `tests/fixtures/`, for example `fixture_path("docs/README.md")`.
///
/// # Panics
/// If the fixture does not exist, so that a typo fails loudly instead of testing a missing file.
/// Use [`fixtures_root`] to build paths that are expected to be missing.
pub fn fixture_path(name: &str) -> PathBuf {
    let path = fixtures_root().join(name);
    assert!(
        path.symlink_metadata().is_ok(),
        "fixture `{name}` not found at {} (see tests/fixtures/README.md)",
        path.display()
    );
    path
}

/// Every `DIR_EVERY`-th entry of [`make_large_dir`] is a directory.
pub const DIR_EVERY: usize = 10;
/// Every `HIDDEN_EVERY`-th entry of [`make_large_dir`] is a dotfile.
pub const HIDDEN_EVERY: usize = 25;

const EXTENSIONS: [&str; 8] = ["txt", "rs", "md", "png", "jpg", "pdf", "toml", "tar.gz"];

/// Creates a temporary directory holding exactly `n` direct entries, for listing benchmarks (`bench_list_10k`)
/// and virtualized-list tests. The directory is deleted when the returned guard is dropped.
///
/// The content is deterministic for a given `n`:
/// - entry `i` is a directory when `i % DIR_EVERY == 0` (named `dir-{i:05}`);
/// - otherwise a file `file-{i:05}.{ext}` (8 extensions in rotation), or `.hidden-{i:05}` when `i % HIDDEN_EVERY == 0`;
/// - file `i` contains `i % 4096` bytes, so sizes vary for metadata formatting and size sorting.
///
/// # Panics
/// If the temporary directory or an entry cannot be created (this is test code).
pub fn make_large_dir(n: usize) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("clifexp-large-")
        .tempdir()
        .expect("create temp dir");
    for i in 0..n {
        let path = dir.path().join(large_dir_entry_name(i));
        if i.is_multiple_of(DIR_EVERY) {
            fs::create_dir(&path).expect("create dir entry");
        } else {
            fs::write(&path, vec![b'x'; i % 4096]).expect("create file entry");
        }
    }
    dir
}

/// Name of entry `i` of [`make_large_dir`].
pub fn large_dir_entry_name(i: usize) -> String {
    if i.is_multiple_of(DIR_EVERY) {
        format!("dir-{i:05}")
    } else if i.is_multiple_of(HIDDEN_EVERY) {
        format!(".hidden-{i:05}")
    } else {
        format!("file-{i:05}.{}", EXTENSIONS[i % EXTENSIONS.len()])
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use assert_fs::fixture::ChildPath;
    use assert_fs::prelude::*;
    use proptest::prelude::*;

    use super::*;

    fn names_in(dir: &Path) -> BTreeSet<String> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    #[test]
    fn fixture_tree_has_the_cases_later_tasks_rely_on() {
        for name in [
            "tree/.hidden-file",
            "tree/.config/settings.toml",
            "tree/empty.txt",
            "tree/docs/nested/deep/leaf.txt",
            "tree/with space/file name with spaces.txt",
            "tree/unicode/café.txt",
            "tree/unicode/日本語.md",
            "tree/unicode/emoji-🎉.txt",
            "docs/README.md",
            "docs/page.html",
            "docs/sample.pdf",
            "docs/main.rs",
            "docs/script.py",
            "images/sample.png",
            "images/sample.jpg",
            "images/sample.gif",
            "images/sample.webp",
            "images/sample.bmp",
        ] {
            ChildPath::new(fixture_path(name)).assert(predicates::path::is_file());
        }
        ChildPath::new(fixture_path("tree/empty.txt")).assert("");
    }

    #[test]
    fn fixture_images_stay_small() {
        for entry in fs::read_dir(fixture_path("images")).unwrap() {
            let entry = entry.unwrap();
            let len = entry.metadata().unwrap().len();
            assert!(
                len <= 50 * 1024,
                "{} is {len} bytes (limit 50 KB)",
                entry.path().display()
            );
        }
    }

    // Git checks symlinks out as plain files on Windows without symlink support, so this runs on Unix only.
    #[cfg(unix)]
    #[test]
    fn fixture_symlinks_are_checked_out_as_links() {
        let link = fixture_path("tree/link-to-readme");
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(fs::read_link(&link).unwrap(), Path::new("README.txt"));
        assert!(fixture_path("tree/link-to-docs").is_dir());
        let dangling = fixture_path("tree/dangling-link");
        assert!(dangling.symlink_metadata().unwrap().file_type().is_symlink());
        assert!(!dangling.exists(), "dangling-link must point to a missing target");
    }

    #[test]
    #[should_panic(expected = "fixture `no/such/file` not found")]
    fn fixture_path_panics_on_missing_fixture() {
        let _ = fixture_path("no/such/file");
    }

    #[test]
    fn large_dir_mixes_dirs_hidden_files_and_sizes() {
        let dir = make_large_dir(100);
        let names = names_in(dir.path());
        assert_eq!(names.len(), 100);
        assert!(dir.path().join("dir-00000").is_dir());
        assert!(dir.path().join(".hidden-00025").is_file());
        assert_eq!(fs::metadata(dir.path().join("file-00099.png")).unwrap().len(), 99);
        let dirs = names.iter().filter(|n| n.starts_with("dir-")).count();
        assert_eq!(dirs, 10);
    }

    #[test]
    fn large_dir_is_removed_on_drop() {
        let dir = make_large_dir(3);
        let path = dir.path().to_path_buf();
        drop(dir);
        assert!(!path.exists());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(16))]

        #[test]
        fn large_dir_has_exactly_n_entries_with_predicted_names(n in 0usize..300) {
            let dir = make_large_dir(n);
            let expected: BTreeSet<String> = (0..n).map(large_dir_entry_name).collect();
            prop_assert_eq!(names_in(dir.path()), expected);
        }
    }
}
