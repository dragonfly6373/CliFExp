use std::fs::Metadata;
use std::io;
use std::path::Path;

#[must_use]
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.') && name != "." && name != ".."
}

#[must_use]
pub fn is_hidden(name: &str, metadata: Option<&Metadata>) -> bool {
    if is_hidden_name(name) {
        return true;
    }
    let Some(meta) = metadata else {
        return false;
    };
    is_hidden_by_metadata(meta)
}

#[cfg(target_os = "macos")]
fn is_hidden_by_metadata(meta: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const UF_HIDDEN: u32 = 0x8000;
    (meta.st_flags() & UF_HIDDEN) != 0
}

#[cfg(windows)]
fn is_hidden_by_metadata(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    (meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN) != 0
}

#[cfg(not(any(target_os = "macos", windows)))]
fn is_hidden_by_metadata(_meta: &Metadata) -> bool {
    false
}

pub fn apply_hidden_on_create(path: &Path, no_hide: bool) -> io::Result<()> {
    if no_hide {
        return Ok(());
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Ok(());
    };
    if !is_hidden_name(name) {
        return Ok(());
    }
    #[cfg(windows)]
    {
        crate::windows::set_hidden_attribute(path)
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotfile_name_rule() {
        assert!(is_hidden_name(".gitignore"));
        assert!(is_hidden_name(".config"));
        assert!(is_hidden_name("..hidden"));
        assert!(!is_hidden_name("."));
        assert!(!is_hidden_name(".."));
        assert!(!is_hidden_name(""));
        assert!(!is_hidden_name("README.md"));
        assert!(is_hidden(".env", None));
        assert!(!is_hidden("main.rs", None));
    }

    #[cfg(unix)]
    #[test]
    fn apply_hidden_is_noop_on_unix() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".secret");
        std::fs::write(&file, b"ok").unwrap();
        assert!(apply_hidden_on_create(&file, false).is_ok());
        assert!(apply_hidden_on_create(&file, true).is_ok());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_uf_hidden_detected() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("visible_name");
        std::fs::write(&file, b"ok").unwrap();
        let status = std::process::Command::new("chflags")
            .args(["hidden"])
            .arg(&file)
            .status()
            .unwrap();
        assert!(status.success());
        let meta = std::fs::metadata(&file).unwrap();
        assert!(is_hidden("visible_name", Some(&meta)));
    }

    #[cfg(windows)]
    #[test]
    fn windows_hidden_attribute_set_and_detected() {
        let dir = tempfile::tempdir().unwrap();
        let dotfile = dir.path().join(".hidden_test");
        std::fs::write(&dotfile, b"ok").unwrap();
        apply_hidden_on_create(&dotfile, false).unwrap();
        let meta = std::fs::metadata(&dotfile).unwrap();
        assert!(is_hidden("plain_alias", Some(&meta)));

        let skipped = dir.path().join(".no_hide_test");
        std::fs::write(&skipped, b"ok").unwrap();
        apply_hidden_on_create(&skipped, true).unwrap();
        let meta_skipped = std::fs::metadata(&skipped).unwrap();
        assert!(!is_hidden("plain_alias", Some(&meta_skipped)));
    }
}
