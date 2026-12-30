use std::fs::{self, File};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use clifexp_core::state::MessageLevel;
use clifexp_platform::config::Appearance;
use clifexp_platform::git::GitBadge;
use egui::{
    Color32, Context, CornerRadius, FontData, FontFamily, FontInsert, FontPriority, InsertFontFamily, Stroke,
    Style, Theme, ThemePreference, Visuals, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_ARTICLE, ICON_CODE, ICON_DESCRIPTION, ICON_DRAFT, ICON_ERROR, ICON_FOLDER, ICON_FOLDER_ZIP,
    ICON_HTML, ICON_IMAGE, ICON_LINK, ICON_LINK_OFF, ICON_PICTURE_AS_PDF, ICON_SETTINGS, ICON_TABLE_CHART,
};

use crate::explorer::FileIcon;
use crate::view::Mode;

pub const ACCENT: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);
pub const ON_ACCENT: Color32 = Color32::WHITE;
pub const RADIUS_BUTTON: u8 = 6;
pub const RADIUS_ROW: u8 = 8;
pub const RADIUS_POPOVER: u8 = 12;
pub const SIDEBAR_AUTO_HIDE_WIDTH: f32 = 640.0;
pub const SEARCH_MAX_WIDTH: f32 = 480.0;
pub const SEARCH_BAR_HEIGHT: f32 = 44.0;
pub const PILL_HEIGHT: f32 = 34.0;
pub const THEME_ENV: &str = "CLIFEXP_THEME";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub window: Color32,
    pub sidebar: Color32,
    pub view: Color32,
    pub header: Color32,
    pub popover: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub focus: Color32,
    pub pill: Color32,
    pub border: Color32,
    pub keycap: Color32,
    pub text: Color32,
    pub weak: Color32,
}

pub const DARK: Palette = Palette {
    window: Color32::from_rgb(0x22, 0x22, 0x26),
    sidebar: Color32::from_rgb(0x2e, 0x2e, 0x32),
    view: Color32::from_rgb(0x1d, 0x1d, 0x20),
    header: Color32::from_rgb(0x2e, 0x2e, 0x32),
    popover: Color32::from_rgb(0x36, 0x36, 0x3a),
    hover: Color32::from_rgba_premultiplied(18, 18, 18, 18),
    selected: Color32::from_rgba_premultiplied(30, 30, 30, 30),
    focus: ACCENT,
    pill: Color32::from_rgba_premultiplied(22, 22, 22, 22),
    border: Color32::from_rgb(0x44, 0x44, 0x48),
    keycap: Color32::from_rgb(0x4a, 0x4a, 0x4f),
    text: Color32::from_rgb(0xf0, 0xf0, 0xf2),
    weak: Color32::from_rgb(0xa0, 0xa0, 0xa6),
};

pub const LIGHT: Palette = Palette {
    window: Color32::from_rgb(0xfa, 0xfa, 0xfb),
    sidebar: Color32::from_rgb(0xeb, 0xeb, 0xed),
    view: Color32::from_rgb(0xff, 0xff, 0xff),
    header: Color32::from_rgb(0xff, 0xff, 0xff),
    popover: Color32::from_rgb(0xff, 0xff, 0xff),
    hover: Color32::from_rgba_premultiplied(0, 0, 0, 12),
    selected: Color32::from_rgba_premultiplied(0, 0, 0, 22),
    focus: ACCENT,
    pill: Color32::from_rgba_premultiplied(0, 0, 0, 16),
    border: Color32::from_rgb(0xd8, 0xd8, 0xdc),
    keycap: Color32::from_rgb(0xf2, 0xf2, 0xf4),
    text: Color32::from_rgb(0x1e, 0x1e, 0x22),
    weak: Color32::from_rgb(0x6e, 0x6e, 0x76),
};

pub mod viewer {
    use egui::Color32;

    pub const BACKDROP: Color32 = Color32::from_black_alpha(150);
    pub const CHROME: Color32 = Color32::from_rgba_premultiplied(12, 18, 34, 235);
    pub const DOCK: Color32 = Color32::from_rgba_premultiplied(24, 26, 30, 240);
    pub const TEXT: Color32 = Color32::WHITE;
    pub const WEAK: Color32 = Color32::from_gray(190);
    pub const FAINT: Color32 = Color32::from_gray(150);
    pub const DIVIDER: Color32 = Color32::from_gray(90);
    pub const PLACEHOLDER: Color32 = Color32::from_gray(60);
    pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x7b, 0x72);
}

pub const fn palette_for(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub const fn palette(visuals: &Visuals) -> &'static Palette {
    palette_for(visuals.dark_mode)
}

pub fn theme_override(value: Option<&str>) -> ThemePreference {
    match value.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("dark") => ThemePreference::Dark,
        Some("light") => ThemePreference::Light,
        _ => ThemePreference::System,
    }
}

pub fn env_theme() -> ThemePreference {
    static FORCED: OnceLock<ThemePreference> = OnceLock::new();
    *FORCED.get_or_init(|| theme_override(std::env::var(THEME_ENV).ok().as_deref()))
}

pub const fn appearance_hint(index: usize) -> &'static str {
    match index {
        0 => "Follow the system light/dark setting",
        1 => "Dark windows",
        _ => "Light windows",
    }
}

pub fn env_override_note() -> Option<String> {
    let name = match env_theme() {
        ThemePreference::Dark => "dark",
        ThemePreference::Light => "light",
        ThemePreference::System => return None,
    };
    Some(format!("{THEME_ENV}={name} is set: it overrides this setting"))
}

pub const fn preference(appearance: Appearance, forced: ThemePreference) -> ThemePreference {
    match (forced, appearance) {
        (ThemePreference::Dark, _) | (ThemePreference::System, Appearance::Dark) => ThemePreference::Dark,
        (ThemePreference::Light, _) | (ThemePreference::System, Appearance::Light) => ThemePreference::Light,
        (ThemePreference::System, Appearance::System) => ThemePreference::System,
    }
}
pub const ROW_HEIGHT: f32 = 28.0;
pub const ICON_SIZE: f32 = 18.0;
pub const HEADER_HEIGHT: f32 = 48.0;
pub const TAB_BAR_HEIGHT: f32 = 34.0;
pub const STATUS_HEIGHT: f32 = 26.0;
pub const CLI_HEIGHT: f32 = 40.0;
pub const SIDEBAR_WIDTH: f32 = 200.0;
pub const LIST_HEADER_HEIGHT: f32 = 28.0;
pub const PREVIEW_MIN_WIDTH: f32 = 220.0;
pub const PREVIEW_DEFAULT_FRACTION: f32 = 0.38;

const GREEN: Color32 = Color32::from_rgb(0x26, 0xa2, 0x69);
const RED: Color32 = Color32::from_rgb(0xe0, 0x1b, 0x24);
const ORANGE: Color32 = Color32::from_rgb(0xe6, 0x61, 0x00);
const PURPLE: Color32 = Color32::from_rgb(0x91, 0x41, 0xac);
const TEAL: Color32 = Color32::from_rgb(0x21, 0x90, 0xa4);
const BROWN: Color32 = Color32::from_rgb(0x98, 0x6a, 0x44);
const AMBER: Color32 = Color32::from_rgb(0xc8, 0x88, 0x00);

pub const fn file_glyph(icon: FileIcon) -> MaterialIcon {
    match icon {
        FileIcon::Folder => ICON_FOLDER,
        FileIcon::Image => ICON_IMAGE,
        FileIcon::Pdf => ICON_PICTURE_AS_PDF,
        FileIcon::Html => ICON_HTML,
        FileIcon::Markdown => ICON_ARTICLE,
        FileIcon::Code => ICON_CODE,
        FileIcon::Text => ICON_DESCRIPTION,
        FileIcon::Data => ICON_TABLE_CHART,
        FileIcon::Archive => ICON_FOLDER_ZIP,
        FileIcon::Link => ICON_LINK,
        FileIcon::BrokenLink => ICON_LINK_OFF,
        FileIcon::Special => ICON_SETTINGS,
        FileIcon::Binary => ICON_DRAFT,
        FileIcon::Error => ICON_ERROR,
    }
}

pub const fn file_color(icon: FileIcon, weak: Color32) -> Color32 {
    match icon {
        FileIcon::Folder | FileIcon::Markdown => ACCENT,
        FileIcon::Image => GREEN,
        FileIcon::Pdf | FileIcon::BrokenLink | FileIcon::Error => RED,
        FileIcon::Html => ORANGE,
        FileIcon::Code => PURPLE,
        FileIcon::Data => TEAL,
        FileIcon::Archive => BROWN,
        FileIcon::Text | FileIcon::Link | FileIcon::Special | FileIcon::Binary => weak,
    }
}

pub const fn badge_color(badge: GitBadge) -> Color32 {
    match badge {
        GitBadge::Staged => GREEN,
        GitBadge::Modified => AMBER,
        GitBadge::Untracked => Color32::from_rgb(0xc0, 0x4b, 0x4b),
        GitBadge::Conflict => RED,
    }
}

pub const fn badge_hint(badge: GitBadge) -> &'static str {
    match badge {
        GitBadge::Staged => "Staged",
        GitBadge::Modified => "Modified",
        GitBadge::Untracked => "Untracked",
        GitBadge::Conflict => "Conflicted",
    }
}

pub const fn mode_color(mode: Mode) -> Color32 {
    match mode {
        Mode::Normal => ACCENT,
        Mode::Viewer => GREEN,
        Mode::Command | Mode::Output => ORANGE,
        Mode::Preview => PURPLE,
    }
}

pub const fn message_color(level: MessageLevel) -> Color32 {
    match level {
        MessageLevel::Info => ACCENT,
        MessageLevel::Warn => Color32::from_rgb(0xc6, 0x46, 0x00),
        MessageLevel::Error => RED,
    }
}

pub fn apply(ctx: &Context) {
    egui_material_icons::initialize(ctx);
    install_fallback_fonts(ctx);
    for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |style| configure(style, palette));
    }
}

const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CMAP_BYTES: u32 = 4 * 1024 * 1024;
const MAX_TTC_FACES: usize = 64;
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
const MAX_FONT_SCAN_ENTRIES: usize = 10_000;
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
const MAX_FONT_SCAN_DEPTH: usize = 6;

const SCRIPT_JP: u8 = 0b001;
const SCRIPT_ZH: u8 = 0b010;
const SCRIPT_KO: u8 = 0b100;
const SCRIPT_ALL_CJK: u8 = SCRIPT_JP | SCRIPT_ZH | SCRIPT_KO;

type FontBlob = Arc<dyn AsRef<[u8]> + Send + Sync>;
type LoadedFace = (String, FontBlob, u32);

fn install_fallback_fonts(ctx: &Context) {
    static FALLBACK_FONTS: OnceLock<Vec<LoadedFace>> = OnceLock::new();
    let fonts = FALLBACK_FONTS.get_or_init(load_system_fallback_fonts);
    for (name, bytes, index) in fonts {
        ctx.add_font(FontInsert::new(
            name,
            FontData::from_blob(Arc::clone(bytes), *index),
            vec![
                InsertFontFamily {
                    family: FontFamily::Proportional,
                    priority: FontPriority::Lowest,
                },
                InsertFontFamily {
                    family: FontFamily::Monospace,
                    priority: FontPriority::Lowest,
                },
            ],
        ));
    }
}

fn load_system_fallback_fonts() -> Vec<LoadedFace> {
    let candidates = discover_candidate_font_paths();
    let mut loaded: Vec<LoadedFace> = Vec::new();
    let mut missing = SCRIPT_ALL_CJK;
    let mut used_paths: Vec<PathBuf> = Vec::new();

    for path in &candidates {
        if missing == 0 {
            break;
        }
        let faces = inspect_font_cjk_coverage(path);
        if faces.is_empty() {
            continue;
        }
        let mut chosen_indices: Vec<u32> = Vec::new();
        while missing != 0 {
            let best = faces
                .iter()
                .filter(|(idx, _)| !chosen_indices.contains(idx))
                .map(|&(idx, mask)| (idx, mask & missing))
                .filter(|&(_, gain)| gain != 0)
                .max_by_key(|&(_, gain)| gain.count_ones());
            let Some((idx, gain)) = best else {
                break;
            };
            chosen_indices.push(idx);
            missing &= !gain;
        }
        if chosen_indices.is_empty() {
            continue;
        }
        let Some(blob) = read_font_blob(path) else {
            continue;
        };
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("fallback");
        for face_idx in chosen_indices {
            let id = loaded.len();
            loaded.push((
                format!("clifexp-cjk-{id}-{stem}-{face_idx}"),
                Arc::clone(&blob),
                face_idx,
            ));
        }
        used_paths.push(path.clone());
    }

    for path in discover_unicode_fallback_paths() {
        if used_paths.contains(&path) {
            continue;
        }
        let Some(blob) = read_font_blob(&path) else {
            continue;
        };
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("unicode");
        let id = loaded.len();
        loaded.push((format!("clifexp-uni-{id}-{stem}"), blob, 0));
        break;
    }

    loaded
}

fn read_font_blob(path: &Path) -> Option<FontBlob> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FONT_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(Arc::new(bytes))
}

fn inspect_font_cjk_coverage(path: &Path) -> Vec<(u32, u8)> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let Some(offsets) = read_face_offsets(&mut file) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, offset) in offsets.into_iter().enumerate() {
        let Ok(face_idx) = u32::try_from(idx) else {
            break;
        };
        let Some(cmap) = read_cmap_table(&mut file, offset) else {
            continue;
        };
        let mask = cjk_script_mask(&cmap);
        if mask != 0 {
            out.push((face_idx, mask));
        }
    }
    out
}

fn read_face_offsets(file: &mut File) -> Option<Vec<u32>> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut hdr = [0u8; 12];
    file.read_exact(&mut hdr).ok()?;
    match &hdr[0..4] {
        b"ttcf" => {
            let count = usize::try_from(u32::from_be_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]))
                .ok()?
                .min(MAX_TTC_FACES);
            let mut raw = vec![0u8; count * 4];
            file.read_exact(&mut raw).ok()?;
            Some(
                raw.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| u32::from_be_bytes(*c))
                    .collect(),
            )
        }
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1" => Some(vec![0]),
        _ => None,
    }
}

fn read_cmap_table(file: &mut File, face_offset: u32) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(u64::from(face_offset))).ok()?;
    let mut sfnt = [0u8; 12];
    file.read_exact(&mut sfnt).ok()?;
    let num_tables = usize::from(u16::from_be_bytes([sfnt[4], sfnt[5]])).min(256);
    let mut dir = vec![0u8; num_tables * 16];
    file.read_exact(&mut dir).ok()?;
    for rec in dir.as_chunks::<16>().0 {
        if &rec[0..4] != b"cmap" {
            continue;
        }
        let table_off = u32::from_be_bytes([rec[8], rec[9], rec[10], rec[11]]);
        let table_len = u32::from_be_bytes([rec[12], rec[13], rec[14], rec[15]]);
        if !(4..=MAX_CMAP_BYTES).contains(&table_len) {
            return None;
        }
        let len = usize::try_from(table_len).ok()?;
        file.seek(SeekFrom::Start(u64::from(table_off))).ok()?;
        let mut buf = vec![0u8; len];
        file.read_exact(&mut buf).ok()?;
        return Some(buf);
    }
    None
}

fn cjk_script_mask(cmap: &[u8]) -> u8 {
    let mut mask = 0;
    if cmap_contains(cmap, 0x3042) && cmap_contains(cmap, 0x30A2) {
        mask |= SCRIPT_JP;
    }
    if cmap_contains(cmap, 0x8FD9) && cmap_contains(cmap, 0x6587) {
        mask |= SCRIPT_ZH;
    }
    if cmap_contains(cmap, 0xD55C) && cmap_contains(cmap, 0xD0D0) {
        mask |= SCRIPT_KO;
    }
    mask
}

fn read_be_u16(data: &[u8], off: usize) -> Option<u16> {
    let slice = data.get(off..off + 2)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_be_u32(data: &[u8], off: usize) -> Option<u32> {
    let slice = data.get(off..off + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn cmap_contains(cmap: &[u8], codepoint: u32) -> bool {
    let Some(num_subtables) = read_be_u16(cmap, 2).map(usize::from) else {
        return false;
    };
    for i in 0..num_subtables {
        let rec_off = 4 + i * 8;
        let (Some(platform), Some(encoding), Some(sub_off_u32)) = (
            read_be_u16(cmap, rec_off),
            read_be_u16(cmap, rec_off + 2),
            read_be_u32(cmap, rec_off + 4),
        ) else {
            break;
        };
        let is_unicode = platform == 0 || (platform == 3 && matches!(encoding, 1 | 10));
        if !is_unicode {
            continue;
        }
        let Ok(sub_off) = usize::try_from(sub_off_u32) else {
            continue;
        };
        let Some(format) = read_be_u16(cmap, sub_off) else {
            continue;
        };
        let found = match format {
            4 => cmap_format4_contains(cmap, sub_off, codepoint),
            12 => cmap_format12_contains(cmap, sub_off, codepoint),
            _ => false,
        };
        if found {
            return true;
        }
    }
    false
}

fn cmap_format12_contains(cmap: &[u8], sub_off: usize, codepoint: u32) -> bool {
    let Some(num_groups) = read_be_u32(cmap, sub_off + 12).and_then(|n| usize::try_from(n).ok()) else {
        return false;
    };
    let groups_base = sub_off + 16;
    if groups_base.saturating_add(num_groups.saturating_mul(12)) > cmap.len() {
        return false;
    }
    let mut lo = 0;
    let mut hi = num_groups;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let g_off = groups_base + mid * 12;
        let (Some(start), Some(end), Some(start_glyph)) = (
            read_be_u32(cmap, g_off),
            read_be_u32(cmap, g_off + 4),
            read_be_u32(cmap, g_off + 8),
        ) else {
            return false;
        };
        if codepoint < start {
            hi = mid;
        } else if codepoint > end {
            lo = mid + 1;
        } else {
            return start_glyph.wrapping_add(codepoint - start) != 0;
        }
    }
    false
}

fn cmap_format4_contains(cmap: &[u8], sub_off: usize, codepoint: u32) -> bool {
    let Ok(cp) = u16::try_from(codepoint) else {
        return false;
    };
    let Some(seg_count_x2) = read_be_u16(cmap, sub_off + 6).map(usize::from) else {
        return false;
    };
    let seg_count = seg_count_x2 / 2;
    let end_codes_off = sub_off + 14;
    let start_codes_off = end_codes_off + seg_count_x2 + 2;
    let id_delta_off = start_codes_off + seg_count_x2;
    let id_range_off = id_delta_off + seg_count_x2;
    if id_range_off + seg_count_x2 > cmap.len() {
        return false;
    }
    for s in 0..seg_count {
        let off = s * 2;
        let (Some(end_c), Some(start_c)) = (
            read_be_u16(cmap, end_codes_off + off),
            read_be_u16(cmap, start_codes_off + off),
        ) else {
            return false;
        };
        if cp > end_c {
            continue;
        }
        if cp < start_c {
            return false;
        }
        let (Some(delta), Some(range_off)) = (
            read_be_u16(cmap, id_delta_off + off),
            read_be_u16(cmap, id_range_off + off),
        ) else {
            return false;
        };
        if range_off == 0 {
            return cp.wrapping_add(delta) != 0;
        }
        let glyph_pos = id_range_off + off + usize::from(range_off) + usize::from(cp - start_c) * 2;
        return read_be_u16(cmap, glyph_pos).is_some_and(|g| g != 0 && g.wrapping_add(delta) != 0);
    }
    false
}

#[cfg(all(unix, not(target_os = "macos")))]
fn discover_candidate_font_paths() -> Vec<PathBuf> {
    const DIRECT_PATHS: &[&str] = &[
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
        "/usr/share/fonts/truetype/unfonts-core/UnDotum.ttf",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    ];
    let mut out: Vec<PathBuf> = DIRECT_PATHS
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect();

    let mut roots = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".local/share/fonts"));
    }
    let mut scanned = Vec::new();
    let mut remaining = MAX_FONT_SCAN_ENTRIES;
    for root in roots {
        collect_font_files(&root, 0, &mut remaining, &mut scanned);
    }
    scanned.sort_by_key(|p| font_candidate_rank(p));
    for path in scanned {
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn discover_unicode_fallback_paths() -> Vec<PathBuf> {
    [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    ]
    .into_iter()
    .map(PathBuf::from)
    .filter(|p| p.is_file())
    .collect()
}

#[cfg(target_os = "macos")]
fn discover_candidate_font_paths() -> Vec<PathBuf> {
    [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    ]
    .into_iter()
    .map(PathBuf::from)
    .filter(|p| p.is_file())
    .collect()
}

#[cfg(target_os = "macos")]
fn discover_unicode_fallback_paths() -> Vec<PathBuf> {
    ["/System/Library/Fonts/Supplemental/Arial Unicode.ttf"]
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect()
}

#[cfg(target_os = "windows")]
fn discover_candidate_font_paths() -> Vec<PathBuf> {
    [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\YuGothR.ttc",
        r"C:\Windows\Fonts\malgun.ttf",
    ]
    .into_iter()
    .map(PathBuf::from)
    .filter(|p| p.is_file())
    .collect()
}

#[cfg(target_os = "windows")]
fn discover_unicode_fallback_paths() -> Vec<PathBuf> {
    [r"C:\Windows\Fonts\segoeui.ttf"]
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect()
}

#[cfg(not(any(unix, target_os = "windows")))]
fn discover_candidate_font_paths() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(any(unix, target_os = "windows")))]
fn discover_unicode_fallback_paths() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn collect_font_files(dir: &Path, depth: usize, remaining: &mut usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_FONT_SCAN_DEPTH || *remaining == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_font_files(&path, depth + 1, remaining, out);
        } else if (file_type.is_file() || file_type.is_symlink()) && is_font_file(&path) {
            out.push(path);
        }
    }
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn is_font_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc"))
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn font_name_lower(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map_or_default(str::to_ascii_lowercase)
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn is_regular_weight(name: &str) -> bool {
    ![
        "bold", "italic", "oblique", "light", "thin", "black", "heavy", "medium", "demi",
    ]
    .iter()
    .any(|tag| name.contains(tag))
}

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn font_candidate_rank(path: &Path) -> (u8, bool, String) {
    let name = font_name_lower(path);
    const PREFERRED: &[&str] = &[
        "notosanscjk",
        "notoserifcjk",
        "sourcehansans",
        "sourcehanserif",
        "notosanskr",
        "notoserifkr",
        "nanumgothic",
        "nanumbarun",
        "undotum",
        "baekmuk",
        "pretendard",
        "notosansjp",
        "notoserifjp",
        "ipag",
        "notosanssc",
        "notosanstc",
        "sarasa",
        "droidsansfallback",
        "wqy-zenhei",
        "wqy-microhei",
    ];
    let group = PREFERRED
        .iter()
        .position(|pat| name.contains(pat))
        .and_then(|idx| u8::try_from(idx).ok())
        .unwrap_or(u8::MAX);
    (group, !is_regular_weight(&name), name)
}

fn configure(style: &mut Style, palette: &Palette) {
    style.spacing.item_spacing = vec2(6.0, 4.0);
    style.spacing.button_padding = vec2(8.0, 4.0);
    style.spacing.interact_size.y = 26.0;
    style.spacing.menu_margin = egui::Margin::same(6);
    let visuals = &mut style.visuals;
    visuals.panel_fill = palette.window;
    visuals.window_fill = palette.popover;
    visuals.extreme_bg_color = palette.view;
    visuals.faint_bg_color = palette.hover;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_POPOVER);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_POPOVER);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, ON_ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.hovered.weak_bg_fill = palette.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.weak_bg_fill = palette.selected;
    visuals.widgets.open.weak_bg_fill = palette.selected;
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(RADIUS_BUTTON);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_override_accepts_dark_and_light_only() {
        assert_eq!(theme_override(Some("dark")), ThemePreference::Dark);
        assert_eq!(theme_override(Some(" Light ")), ThemePreference::Light);
        assert_eq!(theme_override(Some("solarized")), ThemePreference::System);
        assert_eq!(theme_override(None), ThemePreference::System);
    }

    #[test]
    fn the_environment_overrides_the_appearance_setting() {
        let system = ThemePreference::System;
        assert_eq!(preference(Appearance::System, system), ThemePreference::System);
        assert_eq!(preference(Appearance::Dark, system), ThemePreference::Dark);
        assert_eq!(preference(Appearance::Light, system), ThemePreference::Light);
        for appearance in Appearance::ALL {
            assert_eq!(
                preference(appearance, ThemePreference::Dark),
                ThemePreference::Dark
            );
            assert_eq!(
                preference(appearance, ThemePreference::Light),
                ThemePreference::Light
            );
        }
    }

    #[test]
    fn palettes_differ_and_follow_dark_mode() {
        assert_eq!(palette_for(true), &DARK);
        assert_eq!(palette_for(false), &LIGHT);
        assert_ne!(DARK.view, LIGHT.view);
        assert_eq!(DARK.focus, ACCENT);
    }

    #[test]
    fn font_candidate_rank_prefers_regular_cjk_fonts() {
        let mut files = vec![
            PathBuf::from("/fonts/Other.ttf"),
            PathBuf::from("/fonts/NotoSansCJK-Bold.ttc"),
            PathBuf::from("/fonts/NanumGothic.ttf"),
            PathBuf::from("/fonts/NotoSansCJK-Regular.ttc"),
        ];
        files.sort_by_key(|p| font_candidate_rank(p));
        assert_eq!(
            files,
            vec![
                PathBuf::from("/fonts/NotoSansCJK-Regular.ttc"),
                PathBuf::from("/fonts/NotoSansCJK-Bold.ttc"),
                PathBuf::from("/fonts/NanumGothic.ttf"),
                PathBuf::from("/fonts/Other.ttf"),
            ]
        );
    }

    #[test]
    fn cmap_format12_detects_korean_japanese_and_chinese_coverage() {
        let mut cmap = Vec::new();
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&3u16.to_be_bytes());
        cmap.extend_from_slice(&10u16.to_be_bytes());
        cmap.extend_from_slice(&12u32.to_be_bytes());
        cmap.extend_from_slice(&12u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&(16u32 + 24).to_be_bytes());
        cmap.extend_from_slice(&0u32.to_be_bytes());
        cmap.extend_from_slice(&2u32.to_be_bytes());
        cmap.extend_from_slice(&0x3040u32.to_be_bytes());
        cmap.extend_from_slice(&0x30FFu32.to_be_bytes());
        cmap.extend_from_slice(&1u32.to_be_bytes());
        cmap.extend_from_slice(&0xAC00u32.to_be_bytes());
        cmap.extend_from_slice(&0xD7A3u32.to_be_bytes());
        cmap.extend_from_slice(&200u32.to_be_bytes());

        assert_eq!(cjk_script_mask(&cmap), SCRIPT_JP | SCRIPT_KO);
    }
}
