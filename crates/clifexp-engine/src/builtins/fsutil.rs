use std::io;
use std::path::{Path, PathBuf};

use clifexp_platform::meta::EntryKind;
use clifexp_platform::vfs::{VDirEntry, VMetadata};

use crate::exec::ExecContext;

pub struct DirItem {
    pub name: String,
    pub path: PathBuf,
    pub meta: Option<VMetadata>,
}

pub fn read_dir_sorted(ctx: &ExecContext, path: &Path, show_hidden: bool) -> io::Result<Vec<DirItem>> {
    let mut items = Vec::new();
    for entry in ctx.fs.read_dir(path)? {
        let VDirEntry { name, path, metadata } = entry?;
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let meta = metadata.or_else(|| ctx.fs.symlink_metadata(&path).ok());
        items.push(DirItem { name, path, meta });
    }
    items.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(items)
}

pub const fn is_dir(kind: EntryKind) -> bool {
    matches!(kind, EntryKind::Dir)
}

pub fn join_display(base: &str, name: &str, separator: char) -> String {
    if base.is_empty() || base == "." {
        name.to_owned()
    } else if base.ends_with(['/', separator]) {
        format!("{base}{name}")
    } else {
        format!("{base}{separator}{name}")
    }
}
