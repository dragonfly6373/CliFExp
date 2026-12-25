use clifexp_platform::config::IconTheme;
use clifexp_platform::meta::{Entry, EntryKind};
use clifexp_render::classify::{OpenTarget, classify_by_extension};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Dir,
    Link,
    Broken,
    Image,
    Document,
    Pdf,
    Code,
    Data,
    Archive,
    File,
}

#[must_use]
pub fn kind_of(entry: &Entry) -> IconKind {
    if entry.error.is_some() {
        return IconKind::Broken;
    }
    match entry.kind {
        EntryKind::Dir => IconKind::Dir,
        EntryKind::Link { broken: true, .. } => IconKind::Broken,
        EntryKind::Link { .. } => IconKind::Link,
        EntryKind::File => match classify_by_extension(&entry.path) {
            Some(OpenTarget::Image) => IconKind::Image,
            Some(OpenTarget::Markdown | OpenTarget::Html) => IconKind::Document,
            Some(OpenTarget::Pdf) => IconKind::Pdf,
            Some(OpenTarget::Code { .. }) => IconKind::Code,
            Some(OpenTarget::Data(_)) => IconKind::Data,
            Some(OpenTarget::Archive(_)) => IconKind::Archive,
            Some(OpenTarget::Binary { .. }) | None => IconKind::File,
        },
        _ => IconKind::File,
    }
}

#[must_use]
pub const fn glyph(kind: IconKind, theme: IconTheme, ascii: bool) -> &'static str {
    match (theme, ascii) {
        (IconTheme::None, _) => "",
        (_, true) => match kind {
            IconKind::Dir => "+",
            IconKind::Link => "@",
            IconKind::Broken => "!",
            _ => "-",
        },
        (IconTheme::Unicode, false) => match kind {
            IconKind::Dir => "▸",
            IconKind::Link => "→",
            IconKind::Broken => "✗",
            IconKind::Image => "▣",
            IconKind::Document => "≡",
            IconKind::Pdf => "¶",
            IconKind::Code => "λ",
            IconKind::Data => "⋮",
            IconKind::Archive => "▤",
            IconKind::File => "·",
        },
        (IconTheme::Emoji, false) => match kind {
            IconKind::Dir => "📁",
            IconKind::Link => "🔗",
            IconKind::Broken => "❌",
            IconKind::Image => "📷",
            IconKind::Document => "📝",
            IconKind::Pdf => "📕",
            IconKind::Code => "📜",
            IconKind::Data => "📊",
            IconKind::Archive => "📦",
            IconKind::File => "📄",
        },
    }
}

#[must_use]
pub fn icon(entry: &Entry, theme: IconTheme, ascii: bool) -> &'static str {
    glyph(kind_of(entry), theme, ascii)
}

pub const SAMPLES: [(IconKind, &str); 8] = [
    (IconKind::Dir, "src/"),
    (IconKind::Document, "README.md"),
    (IconKind::Code, "main.rs"),
    (IconKind::Data, "data.json"),
    (IconKind::Image, "logo.png"),
    (IconKind::Pdf, "guide.pdf"),
    (IconKind::Archive, "release.zip"),
    (IconKind::Link, "latest"),
];

#[cfg(test)]
mod tests {
    use unicode_width::UnicodeWidthStr;

    use super::*;

    const KINDS: [IconKind; 10] = [
        IconKind::Dir,
        IconKind::Link,
        IconKind::Broken,
        IconKind::Image,
        IconKind::Document,
        IconKind::Pdf,
        IconKind::Code,
        IconKind::Data,
        IconKind::Archive,
        IconKind::File,
    ];

    #[test]
    fn unicode_icons_take_one_cell_emoji_two_and_ascii_stays_ascii() {
        for kind in KINDS {
            assert_eq!(glyph(kind, IconTheme::None, false), "");
            assert_eq!(glyph(kind, IconTheme::Unicode, false).width(), 1, "{kind:?}");
            assert_eq!(glyph(kind, IconTheme::Emoji, false).width(), 2, "{kind:?}");
            for theme in [IconTheme::Unicode, IconTheme::Emoji] {
                let fallback = glyph(kind, theme, true);
                assert!(fallback.is_ascii() && fallback.width() == 1, "{kind:?}");
            }
        }
    }

    #[test]
    fn entries_map_to_kinds_by_type_and_extension() {
        let entry = |name: &str, kind: EntryKind| Entry {
            name: name.to_owned(),
            path: std::path::PathBuf::from("/w").join(name),
            kind,
            size: Some(1),
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: None,
        };
        assert_eq!(kind_of(&entry("src", EntryKind::Dir)), IconKind::Dir);
        assert_eq!(kind_of(&entry("a.md", EntryKind::File)), IconKind::Document);
        assert_eq!(kind_of(&entry("a.rs", EntryKind::File)), IconKind::Code);
        assert_eq!(kind_of(&entry("a.png", EntryKind::File)), IconKind::Image);
        assert_eq!(kind_of(&entry("a.tar.gz", EntryKind::File)), IconKind::Archive);
        let broken = EntryKind::Link {
            target_is_dir: false,
            broken: true,
        };
        assert_eq!(kind_of(&entry("gone", broken)), IconKind::Broken);
    }
}
