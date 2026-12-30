use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use clifexp_core::image::DecodedImage;
use std::time::{Duration, Instant, UNIX_EPOCH};

use clifexp_platform::config::SortBy;
use clifexp_platform::meta::{Entry, EntryKind, Perms};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};

use crate::image::{ImageSupport, ImageView, Protocol, Source};
use crate::term_caps::ColorDepth;
use crate::ui::{draw, is_no_color_env, layout};
use clifexp_core::event::AppEvent;
use clifexp_core::state::{
    AppState, CliMode, Clock, FakeClock, Focus, ImageModalState, Overlay, TabKind, update,
};

fn base_state() -> AppState {
    let mut state = AppState::new(PathBuf::from("/home/user/projects/clifexp"));
    state.config.home_dir = Some(PathBuf::from("/home/user"));
    state.explorer.entries = vec![
        make_entry("src", EntryKind::Dir, false),
        make_entry("Cargo.toml", EntryKind::File, false),
        make_entry(".gitignore", EntryKind::File, true),
    ];
    state
}

fn make_entry(name: &str, kind: EntryKind, is_hidden: bool) -> Entry {
    Entry {
        name: name.to_owned(),
        path: PathBuf::from("/home/user/projects/clifexp").join(name),
        kind,
        size: Some(128),
        mtime: None,
        perms: None,
        is_hidden,
        link_target: None,
        error: None,
    }
}

fn five_tab_overflow_state() -> AppState {
    let mut state = base_state();
    let names = [
        "architecture-specification-overview-document.md",
        "quarterly-financial-summary-report-2026.pdf",
        "implementation-checklist-and-verification.md",
        "very-long-integration-test-output-transcript.txt",
    ];
    for name in names {
        state
            .tabs
            .open_doc(PathBuf::from("/home/user/projects/clifexp").join(name));
    }
    if let TabKind::Document(doc) = &mut state.tabs.tabs[1].kind {
        doc.view.loading = false;
    }
    if let TabKind::Document(doc) = &mut state.tabs.tabs[2].kind {
        doc.view.loading = false;
    }
    state.tabs.select(2);
    state
}

fn render_frame(state: &AppState, width: u16, height: u16) -> (Buffer, Option<Position>) {
    render_frame_with_protocol(state, width, height, "halfblocks")
}

fn render_frame_with_protocol(
    state: &AppState,
    width: u16,
    height: u16,
    image_protocol: &str,
) -> (Buffer, Option<Position>) {
    let mut images = ImageView::halfblocks();
    if image_protocol == "kitty" {
        images.support.protocol = Protocol::Kitty;
    }
    render_with_view(state, width, height, &mut images)
}

fn render_with_view(
    state: &AppState,
    width: u16,
    height: u16,
    images: &mut ImageView,
) -> (Buffer, Option<Position>) {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("create test terminal");
    let _ = terminal
        .draw(|frame| draw(state, frame, images))
        .expect("draw frame");
    let cursor = terminal
        .get_cursor_position()
        .ok()
        .filter(|pos| *pos != Position::ORIGIN);
    let buffer = terminal.backend().buffer().clone();
    (buffer, cursor)
}

fn format_snapshot(buffer: &Buffer, cursor: Option<Position>) -> String {
    let area = buffer.area;
    let mut out = String::new();
    let horiz = "─".repeat(usize::from(area.width));
    let _ = writeln!(out, "┌{horiz}┐");
    for y in 0..area.height {
        out.push('│');
        for x in 0..area.width {
            out.push_str(buffer[(x, y)].symbol());
        }
        out.push_str("│\n");
    }
    let _ = writeln!(out, "└{horiz}┘");
    if let Some(pos) = cursor {
        let _ = writeln!(out, "cursor: ({}, {})", pos.x, pos.y);
    }
    out.push_str("styles:\n");
    for y in 0..area.height {
        let mut x = 0u16;
        while x < area.width {
            let style = buffer[(x, y)].style();
            let start = x;
            while x < area.width && buffer[(x, y)].style() == style {
                x += 1;
            }
            if style != Style::default() {
                let _ = writeln!(out, "  row {y} [{start}..{x}]: {}", format_style(style));
            }
        }
    }
    out
}

fn format_style(style: Style) -> String {
    let mut parts = Vec::new();
    if let Some(fg) = style.fg
        && fg != Color::Reset
    {
        parts.push(format!("fg={fg:?}"));
    }
    if let Some(bg) = style.bg
        && bg != Color::Reset
    {
        parts.push(format!("bg={bg:?}"));
    }
    if !style.add_modifier.is_empty() {
        parts.push(format!("mod={}", format_modifier(style.add_modifier)));
    }
    if parts.is_empty() {
        "default".to_owned()
    } else {
        parts.join(" ")
    }
}

fn format_modifier(m: Modifier) -> String {
    let mut names = Vec::new();
    if m.contains(Modifier::BOLD) {
        names.push("BOLD");
    }
    if m.contains(Modifier::DIM) {
        names.push("DIM");
    }
    if m.contains(Modifier::ITALIC) {
        names.push("ITALIC");
    }
    if m.contains(Modifier::UNDERLINED) {
        names.push("UNDERLINED");
    }
    if m.contains(Modifier::REVERSED) {
        names.push("REVERSED");
    }
    names.join("|")
}

fn render_snapshot(state: &AppState, width: u16, height: u16) -> String {
    let (buffer, cursor) = render_frame(state, width, height);
    format_snapshot(&buffer, cursor)
}

fn assert_no_ansi_colors(buffer: &Buffer) {
    let area = buffer.area;
    for y in 0..area.height {
        for x in 0..area.width {
            let style = buffer[(x, y)].style();
            assert!(
                matches!(style.fg, None | Some(Color::Reset)),
                "unexpected fg color {:?} at ({x}, {y})",
                style.fg
            );
            assert!(
                matches!(style.bg, None | Some(Color::Reset)),
                "unexpected bg color {:?} at ({x}, {y})",
                style.bg
            );
        }
    }
}

#[test]
fn explorer_only_100x30() {
    let state = base_state();
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn explorer_only_160x40() {
    let state = base_state();
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn five_tabs_overflow_100x30() {
    let state = five_tab_overflow_state();
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn five_tabs_overflow_160x40() {
    let state = five_tab_overflow_state();
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn tabbar_loading_and_output_100x30() {
    let mut state = base_state();
    let _ = state
        .tabs
        .open_doc(PathBuf::from("/home/user/projects/clifexp/README.md"));
    let _ = state.tabs.open_or_replace_output(
        "ls -la",
        vec![
            "$ ls -la".to_owned(),
            "drwxr-xr-x src".to_owned(),
            "-rw-r--r-- Cargo.toml".to_owned(),
        ],
    );
    let (buffer, cursor) = render_frame(&state, 100, 30);
    let tab_row: String = (0..100).map(|x| buffer[(x, 0)].symbol()).collect();
    assert!(tab_row.contains("2: README.md *"));
    assert!(tab_row.contains("[3: Output]"));
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn error_message_100x30() {
    let mut state = base_state();
    state.status.set_error("permission denied: /root/secret");
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn error_message_160x40() {
    let mut state = base_state();
    state.status.set_error("permission denied: /root/secret");
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn cli_focused_100x30() {
    let mut state = base_state();
    state.focus = Focus::Cli(CliMode::Command);
    state.cli.push_str("cd src");
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn cli_focused_160x40() {
    let mut state = base_state();
    state.focus = Focus::Cli(CliMode::Command);
    state.cli.push_str("cd src");
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn cli_long_input_scrolls_100x30() {
    let mut state = base_state();
    state.focus = Focus::Cli(CliMode::Command);
    state.cli.push_str(
        "cp /very/long/source/directory/path/archive-2026-final.tar.gz /another/very/long/destination/directory/path/backup-2026/",
    );
    let (buffer, cursor) = render_frame(&state, 100, 30);
    assert_eq!(cursor, Some(Position::new(99, 29)));
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn cli_wide_chars_scroll_and_cursor_display_width() {
    let mut state = base_state();
    state.focus = Focus::Cli(CliMode::Command);
    state.cli.push_str("cp 日本語🚀");
    let (_, cursor) = render_frame(&state, 100, 30);
    assert_eq!(cursor, Some(Position::new(13, 29)));

    let (vis, col) = crate::ui::cli::visible_slice("あいうえおか", "あいうえおか".len(), 10);
    assert_eq!(vis, "うえおか");
    assert_eq!(col, 8);
}

#[test]
fn too_small_39x11() {
    let state = base_state();
    insta::assert_snapshot!(render_snapshot(&state, 39, 11));
}

#[test]
fn no_color_explorer_100x30() {
    let mut state = base_state();
    state.config.no_color = is_no_color_env(Some(OsStr::new("1")));
    let (buffer, cursor) = render_frame(&state, 100, 30);
    assert_no_ansi_colors(&buffer);
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn no_color_error_100x30() {
    let mut state = base_state();
    state.config.no_color = is_no_color_env(Some(OsStr::new("1")));
    state.status.set_error("permission denied: /root/secret");
    let (buffer, cursor) = render_frame(&state, 100, 30);
    assert_no_ansi_colors(&buffer);
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn no_color_env_parsing() {
    assert!(!is_no_color_env(None));
    assert!(!is_no_color_env(Some(OsStr::new(""))));
    assert!(is_no_color_env(Some(OsStr::new("1"))));
    assert!(is_no_color_env(Some(OsStr::new("true"))));
}

#[test]
fn layout_min_threshold() {
    assert!(!layout::is_too_small(Rect::new(0, 0, 40, 12)));
    assert!(layout::is_too_small(Rect::new(0, 0, 39, 12)));
    assert!(layout::is_too_small(Rect::new(0, 0, 40, 11)));
    assert!(layout::is_too_small(Rect::new(0, 0, 39, 11)));
}

#[test]
fn message_expires_after_4s_via_tick_and_restores_status_line() {
    let clock = Arc::new(FakeClock::new(Instant::now()));
    let mut state = AppState::with_clock(
        PathBuf::from("/home/user/projects/clifexp"),
        Arc::clone(&clock) as Arc<dyn Clock>,
    );
    state.config.home_dir = Some(PathBuf::from("/home/user"));
    state.set_info("copied 3 files");

    let (before, _) = render_frame(&state, 100, 30);
    let before_row: String = (0..100).map(|x| before[(x, 28)].symbol()).collect();
    assert!(before_row.contains("copied 3 files"));

    clock.advance(Duration::from_millis(3999));
    let _ = update(&mut state, AppEvent::Tick);
    assert!(state.status.message.is_some());

    clock.advance(Duration::from_millis(1));
    let _ = update(&mut state, AppEvent::Tick);
    assert!(state.status.message.is_none());

    let (after, _) = render_frame(&state, 100, 30);
    let after_row: String = (0..100).map(|x| after[(x, 28)].symbol()).collect();
    assert!(!after_row.contains("copied 3 files"));
    assert!(after_row.contains("~/projects/clifexp"));
}

fn rich_explorer_state() -> AppState {
    let mut state = AppState::new(PathBuf::from("/home/user/projects/clifexp"));
    state.config.home_dir = Some(PathBuf::from("/home/user"));
    let ts = Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    state.explorer.entries = vec![
        Entry {
            name: "crates".to_owned(),
            path: PathBuf::from("/home/user/projects/clifexp/crates"),
            kind: EntryKind::Dir,
            size: Some(4096),
            mtime: ts,
            perms: Some(Perms::Unix(0o755)),
            is_hidden: false,
            link_target: None,
            error: None,
        },
        Entry {
            name: "Cargo.toml".to_owned(),
            path: PathBuf::from("/home/user/projects/clifexp/Cargo.toml"),
            kind: EntryKind::File,
            size: Some(2560),
            mtime: ts,
            perms: Some(Perms::Unix(0o644)),
            is_hidden: false,
            link_target: None,
            error: None,
        },
        Entry {
            name: "README.md".to_owned(),
            path: PathBuf::from("/home/user/projects/clifexp/README.md"),
            kind: EntryKind::File,
            size: Some(15_360),
            mtime: ts,
            perms: Some(Perms::Unix(0o644)),
            is_hidden: false,
            link_target: None,
            error: None,
        },
    ];
    state.explorer.cursor = 1;
    state
}

#[test]
fn explorer_normal_dir_120x20() {
    let state = rich_explorer_state();
    insta::assert_snapshot!(render_snapshot(&state, 120, 20));
}

#[test]
fn explorer_narrow_width_80x20_drops_perms() {
    let state = rich_explorer_state();
    insta::assert_snapshot!(render_snapshot(&state, 80, 20));
}

#[test]
fn explorer_narrow_width_60x20_drops_perms_and_mtime() {
    let state = rich_explorer_state();
    insta::assert_snapshot!(render_snapshot(&state, 60, 20));
}

#[test]
fn explorer_narrow_width_45x20_drops_size_too() {
    let state = rich_explorer_state();
    insta::assert_snapshot!(render_snapshot(&state, 45, 20));
}

#[test]
fn explorer_symlinks_and_broken_links_120x20() {
    let mut state = AppState::new(PathBuf::from("/home/user/links"));
    state.config.home_dir = Some(PathBuf::from("/home/user"));
    let ts = Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    state.explorer.entries = vec![
        Entry {
            name: "docs-link".to_owned(),
            path: PathBuf::from("/home/user/links/docs-link"),
            kind: EntryKind::Link {
                target_is_dir: true,
                broken: false,
            },
            size: Some(12),
            mtime: ts,
            perms: Some(Perms::Unix(0o777)),
            is_hidden: false,
            link_target: Some(PathBuf::from("../docs")),
            error: None,
        },
        Entry {
            name: "readme-link".to_owned(),
            path: PathBuf::from("/home/user/links/readme-link"),
            kind: EntryKind::Link {
                target_is_dir: false,
                broken: false,
            },
            size: Some(9),
            mtime: ts,
            perms: Some(Perms::Unix(0o777)),
            is_hidden: false,
            link_target: Some(PathBuf::from("README.md")),
            error: None,
        },
        Entry {
            name: "dangling".to_owned(),
            path: PathBuf::from("/home/user/links/dangling"),
            kind: EntryKind::Link {
                target_is_dir: false,
                broken: true,
            },
            size: Some(14),
            mtime: ts,
            perms: Some(Perms::Unix(0o777)),
            is_hidden: false,
            link_target: Some(PathBuf::from("missing_target")),
            error: None,
        },
    ];
    insta::assert_snapshot!(render_snapshot(&state, 120, 20));
}

#[test]
fn explorer_empty_dir_100x20() {
    let mut state = AppState::new(PathBuf::from("/home/user/empty"));
    state.config.home_dir = Some(PathBuf::from("/home/user"));
    let (buffer, cursor) = render_frame(&state, 100, 20);
    let buf = &buffer;
    let body: String = (1..18)
        .flat_map(|y| (0..100).map(move |x| buf[(x, y)].symbol()))
        .collect();
    assert!(body.contains("(empty)"));
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn explorer_error_entries_120x20() {
    let mut state = AppState::new(PathBuf::from("/home/user/restricted"));
    state.config.home_dir = Some(PathBuf::from("/home/user"));
    let ts = Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    state.explorer.entries = vec![
        Entry {
            name: "ok.txt".to_owned(),
            path: PathBuf::from("/home/user/restricted/ok.txt"),
            kind: EntryKind::File,
            size: Some(64),
            mtime: ts,
            perms: Some(Perms::Unix(0o644)),
            is_hidden: false,
            link_target: None,
            error: None,
        },
        Entry {
            name: "secret.key".to_owned(),
            path: PathBuf::from("/home/user/restricted/secret.key"),
            kind: EntryKind::Unknown,
            size: None,
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: Some("Permission denied".to_owned()),
        },
    ];
    insta::assert_snapshot!(render_snapshot(&state, 120, 20));
}

#[test]
fn explorer_row_cache_only_formats_visible_rows_and_invalidates_on_key_change() {
    let mut state = AppState::new(PathBuf::from("/tmp/big"));
    state.explorer.entries = (0..10_000)
        .map(|i| make_entry(&format!("item_{i:05}.txt"), EntryKind::File, false))
        .collect();
    state.explorer.cursor = 500;
    state.explorer.scroll = 490;

    let _ = render_frame(&state, 120, 20);
    {
        let cache = state.explorer.row_cache.borrow();
        let cache = cache.as_ref().expect("cache populated");
        assert_eq!(cache.rows.len(), 16);
        assert!(cache.rows.contains_key(&490));
        assert!(cache.rows.contains_key(&505));
        assert!(!cache.rows.contains_key(&0));
    }

    state.explorer.sort = SortBy::Size;
    let _ = render_frame(&state, 120, 20);
    {
        let cache = state.explorer.row_cache.borrow();
        let cache = cache.as_ref().expect("cache repopulated");
        assert_eq!(cache.key.sort, SortBy::Size);
        assert_eq!(cache.rows.len(), 16);
    }

    state.explorer.set_filter("item_005");
    let _ = render_frame(&state, 80, 20);
    {
        let cache = state.explorer.row_cache.borrow();
        let cache = cache.as_ref().expect("cache invalidated on width/filter");
        assert_eq!(cache.key.width, 80);
        assert_eq!(cache.key.filter_gen, 1);
        assert_eq!(cache.rows.len(), 16);
    }
}

fn modal_state(index: usize) -> AppState {
    let mut state = base_state();
    let dir = PathBuf::from("/home/user/pics");
    let gallery = ["a.png", "sunset.jpg", "c.png"].map(|n| dir.join(n)).to_vec();
    state.overlay = Overlay::Image(ImageModalState::new(gallery, index));
    state
}

fn two_tone(width: u32, height: u32) -> Arc<DecodedImage> {
    let mut rgba = Vec::new();
    for _ in 0..height {
        for x in 0..width {
            if x < width / 2 {
                rgba.extend_from_slice(&[255, 0, 0, 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 255, 255]);
            }
        }
    }
    Arc::new(DecodedImage {
        width,
        height,
        source_width: width,
        source_height: height,
        rgba,
    })
}

#[test]
fn image_modal_loading_60x20() {
    let state = modal_state(1);
    insta::assert_snapshot!(render_snapshot(&state, 60, 20));
}

#[test]
fn image_modal_error_60x20() {
    let mut state = modal_state(1);
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.error = Some("cannot decode image: corrupt".to_owned());
    }
    insta::assert_snapshot!(render_snapshot(&state, 60, 20));
}

#[test]
fn image_modal_halfblocks_image_60x20() {
    let mut state = modal_state(1);
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.decoded = Some(two_tone(200, 160));
        modal.decoded_size = Some((200, 160));
    }
    insta::assert_snapshot!(render_snapshot(&state, 60, 20));
}

#[test]
fn image_modal_protocol_none_shows_a_message() {
    let mut state = modal_state(0);
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.decoded = Some(two_tone(4, 4));
    }
    let mut images = ImageView::halfblocks();
    images.support.protocol = Protocol::None;
    images.support.picker = None;
    let (buffer, _) = render_with_view(&state, 80, 20, &mut images);
    let text: String = (0..20u16)
        .flat_map(|y| (0..80u16).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("image preview is off"), "{text}");
}

#[test]
fn fullscreen_modal_covers_the_whole_frame() {
    let mut state = modal_state(0);
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.fullscreen = true;
    }
    let (buffer, _) = render_frame(&state, 60, 20);
    assert_eq!(buffer[(0, 0)].symbol(), "╭");
    assert_eq!(buffer[(59, 19)].symbol(), "╯");
}

#[test]
fn graphics_cleanup_is_requested_when_the_image_goes_away() {
    let mut state = modal_state(0);
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.decoded = Some(two_tone(8, 8));
    }
    let mut images = ImageView::halfblocks();
    images.support.protocol = Protocol::Sixel;
    let frame = |state: &AppState, images: &mut ImageView| {
        images.begin_frame();
        let _ = render_with_view(state, 60, 20, images);
        images.end_frame()
    };
    assert!(!frame(&state, &mut images));
    assert!(!frame(&state, &mut images));
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.quarter_turns = 1;
    }
    assert!(frame(&state, &mut images));
    state.overlay = Overlay::None;
    assert!(frame(&state, &mut images));
    assert!(!frame(&state, &mut images));

    let mut halfblocks = ImageView::halfblocks();
    let mut state = modal_state(0);
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.decoded = Some(two_tone(8, 8));
    }
    assert!(!frame(&state, &mut halfblocks));
    state.overlay = Overlay::None;
    assert!(!frame(&state, &mut halfblocks));
}

#[test]
fn image_view_box_is_the_modal_inner_area_in_pixels() {
    let state = modal_state(0);
    let images = ImageView::halfblocks();
    let view_box = crate::ui::image_view_box(&state, Rect::new(0, 0, 100, 30), &images);
    assert_eq!(view_box, Some((780, 380)));
    assert_eq!(
        crate::ui::image_view_box(&base_state(), Rect::new(0, 0, 100, 30), &images),
        None
    );
}

#[test]
fn image_modal_status_shows_the_chosen_protocol() {
    let mut state = base_state();
    let dir = PathBuf::from("/home/user/pics");
    let mut modal = ImageModalState::new(vec![dir.join("a.png"), dir.join("b.png")], 1);
    modal.decoded_size = Some((640, 480));
    state.overlay = Overlay::Image(modal);
    let (buffer, _) = render_frame_with_protocol(&state, 120, 20, "kitty");
    let status_row: String = (0..120).map(|x| buffer[(x, 18)].symbol()).collect();
    assert!(status_row.contains("b.png (2/2)"), "{status_row}");
    assert!(status_row.contains("640×480"), "{status_row}");
    assert!(status_row.contains("kitty"), "{status_row}");
    assert!(
        status_row.find("kitty") < status_row.find("n/p: Next/Prev"),
        "{status_row}"
    );
}

#[test]
fn explorer_filtered_highlight_120x20() {
    let mut state = rich_explorer_state();
    state.explorer.set_filter("cr");
    let (buffer, cursor) = render_frame(&state, 120, 20);
    let status_row: String = (0..120).map(|x| buffer[(x, 18)].symbol()).collect();
    assert!(status_row.contains("filter: cr"));

    let mut highlighted_chars = Vec::new();
    for y in 2..4u16 {
        for x in 0..40u16 {
            let cell = &buffer[(x, y)];
            if cell.style().fg == Some(Color::Yellow)
                && cell.style().add_modifier.contains(Modifier::UNDERLINED)
            {
                highlighted_chars.push(cell.symbol().to_owned());
            }
        }
    }
    assert!(
        highlighted_chars.len() >= 4,
        "expected matched characters to be highlighted, got {highlighted_chars:?}"
    );
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn preview_pane_hidden_at_99_columns_and_when_disabled() {
    use clifexp_core::preview::PreviewContent;
    use clifexp_platform::vfs::VPath;

    let mut state = base_state();
    state.explorer.preview.path = Some(VPath::local("/home/user/projects/clifexp/Cargo.toml"));
    state.explorer.preview.content = Some(PreviewContent::Text {
        lines: vec![clifexp_render::doc::SLine::plain("PREVIEW_MARKER_LINE", 0)],
        truncated: false,
    });

    let (buf99, _) = render_frame(&state, 99, 40);
    let buf99_ref = &buf99;
    let text99: String = (0..40)
        .flat_map(|y| (0..99).map(move |x| buf99_ref[(x, y)].symbol().to_owned()))
        .collect();
    assert!(!text99.contains("PREVIEW_MARKER_LINE"));

    let (buf100, _) = render_frame(&state, 100, 40);
    let buf100_ref = &buf100;
    let text100: String = (0..40)
        .flat_map(|y| (0..100).map(move |x| buf100_ref[(x, y)].symbol().to_owned()))
        .collect();
    assert!(text100.contains("PREVIEW_MARKER_LINE"));

    state.config.file.preview.enabled = false;
    let (buf_disabled, _) = render_frame(&state, 160, 40);
    let buf_disabled_ref = &buf_disabled;
    let text_disabled: String = (0..40)
        .flat_map(|y| (0..160).map(move |x| buf_disabled_ref[(x, y)].symbol().to_owned()))
        .collect();
    assert!(!text_disabled.contains("PREVIEW_MARKER_LINE"));
}

#[test]
fn preview_directory_160x40() {
    use clifexp_core::preview::{PreviewContent, PreviewDirEntry};
    use clifexp_platform::vfs::VPath;

    let mut state = base_state();
    state.explorer.cursor = 0;
    state.explorer.preview.path = Some(VPath::local("/home/user/projects/clifexp/src"));
    state.explorer.preview.content = Some(PreviewContent::Directory {
        entries: vec![
            PreviewDirEntry {
                name: "state".to_owned(),
                kind: EntryKind::Dir,
                is_hidden: false,
            },
            PreviewDirEntry {
                name: "ui".to_owned(),
                kind: EntryKind::Dir,
                is_hidden: false,
            },
            PreviewDirEntry {
                name: "main.rs".to_owned(),
                kind: EntryKind::File,
                is_hidden: false,
            },
            PreviewDirEntry {
                name: "event.rs".to_owned(),
                kind: EntryKind::File,
                is_hidden: false,
            },
        ],
        total: 4,
        truncated: false,
    });
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn preview_text_160x40() {
    use clifexp_core::preview::PreviewContent;
    use clifexp_platform::vfs::VPath;

    let mut state = base_state();
    state.explorer.cursor = 1;
    state.explorer.preview.path = Some(VPath::local("/home/user/projects/clifexp/Cargo.toml"));
    state.explorer.preview.content = Some(PreviewContent::Text {
        lines: [
            "[package]",
            "name = \"clifexp\"",
            "version = \"0.1.0\"",
            "edition = \"2024\"",
        ]
        .iter()
        .enumerate()
        .map(|(index, text)| clifexp_render::doc::SLine::plain(*text, index))
        .collect(),
        truncated: false,
    });
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn preview_formatted_markdown_peek_120x16() {
    use clifexp_core::preview::PreviewContent;
    use clifexp_core::state::{PREVIEW_PANE_CHROME, preview_pane_columns};
    use clifexp_platform::vfs::VPath;
    use clifexp_render::code::CodeStyle;

    let mut state = base_state();
    state
        .explorer
        .entries
        .push(make_entry("README.md", EntryKind::File, false));
    state.explorer.cursor = 3;
    state.explorer.preview.path = Some(VPath::local("/home/user/projects/clifexp/README.md"));
    let width = usize::from(preview_pane_columns(120) - PREVIEW_PANE_CHROME);
    let text = "# CliFExp\n\nA fast **file explorer** for the terminal and the desktop.\n\n## Install\n\n- `cargo install clifexp`\n- download a release\n\n## Usage\n\nRun `clifexp` in any folder.\n";
    let doc = clifexp_render::markdown::render(text, width, CodeStyle::terminal());
    state.explorer.preview.content = Some(PreviewContent::Document {
        doc: Arc::new(doc),
        truncated: true,
    });
    insta::assert_snapshot!(render_snapshot(&state, 120, 16));
}

#[test]
fn preview_image_160x40() {
    use clifexp_core::preview::{ImageFormat, PreviewContent};
    use clifexp_platform::vfs::VPath;

    let mut state = base_state();
    state
        .explorer
        .entries
        .push(make_entry("photo.png", EntryKind::File, false));
    state.explorer.cursor = 3;
    state.explorer.preview.path = Some(VPath::local("/home/user/projects/clifexp/photo.png"));
    state.explorer.preview.content = Some(PreviewContent::Image {
        format: ImageFormat::Png,
        width: 1920,
        height: 1080,
        size: 245_760,
        mtime: Some(UNIX_EPOCH + Duration::from_secs(1_766_300_000)),
        perms: Some(Perms::Unix(0o100_644)),
    });
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn preview_metadata_160x40() {
    use clifexp_core::preview::{PreviewContent, PreviewMeta};
    use clifexp_platform::vfs::VPath;

    let mut state = base_state();
    state
        .explorer
        .entries
        .push(make_entry("archive.zip", EntryKind::File, false));
    state.explorer.cursor = 3;
    state.explorer.preview.path = Some(VPath::local("/home/user/projects/clifexp/archive.zip"));
    state.explorer.preview.content = Some(PreviewContent::Metadata(PreviewMeta {
        kind: EntryKind::File,
        type_label: "ZIP archive".to_owned(),
        size: Some(1_048_576),
        mtime: Some(UNIX_EPOCH + Duration::from_secs(1_766_300_000)),
        perms: Some(Perms::Unix(0o100_644)),
        link_target: None,
    }));
    insta::assert_snapshot!(render_snapshot(&state, 160, 40));
}

#[test]
fn git_badges_arrive_after_dir_loaded_before_and_after_render() {
    use clifexp_platform::git::{GitBadge, GitRepoStatus};
    use clifexp_platform::vfs::VPath;
    use std::collections::HashMap;

    let repo_root = PathBuf::from("/home/user/projects/clifexp");
    let mut state = AppState::new(repo_root.clone());
    state.config.home_dir = Some(PathBuf::from("/home/user"));
    state.config.file.preview.enabled = false;

    let dir_req = match state.explorer.request_load(VPath::local(repo_root.clone()), None) {
        clifexp_core::event::Effect::LoadDir { req, .. } => req,
        other => panic!("expected LoadDir, got {other:?}"),
    };
    let entries = vec![
        make_entry("conflict_dir", EntryKind::Dir, false),
        make_entry("modified.rs", EntryKind::File, false),
        make_entry("staged.rs", EntryKind::File, false),
        make_entry("untracked.rs", EntryKind::File, false),
        make_entry("clean.rs", EntryKind::File, false),
    ];
    let effects = update(
        &mut state,
        AppEvent::DirLoaded {
            req: dir_req,
            path: VPath::local(repo_root.clone()),
            result: Ok(entries),
        },
    );
    let git_req = match effects.as_slice() {
        [clifexp_core::event::Effect::LoadGitStatus { req, .. }] => *req,
        other => panic!("expected LoadGitStatus, got {other:?}"),
    };

    let (before_buf, _) = render_frame(&state, 100, 12);
    for row in 2..7 {
        assert_eq!(before_buf[(0, row)].symbol(), " ");
    }
    let before_status: String = (0..100).map(|x| before_buf[(x, 10)].symbol()).collect();
    assert!(!before_status.contains("main"));

    let mut badges = HashMap::new();
    badges.insert(PathBuf::from("conflict_dir"), GitBadge::Conflict);
    badges.insert(PathBuf::from("modified.rs"), GitBadge::Modified);
    badges.insert(PathBuf::from("staged.rs"), GitBadge::Staged);
    badges.insert(PathBuf::from("untracked.rs"), GitBadge::Untracked);
    let _ = update(
        &mut state,
        AppEvent::GitStatusLoaded {
            req: git_req,
            path: VPath::local(repo_root.clone()),
            result: Ok(Some(GitRepoStatus {
                root: repo_root,
                alias_root: None,
                branch: Some("main".to_owned()),
                dirty: true,
                badges,
                skipped: None,
            })),
        },
    );

    let (after_buf, _) = render_frame(&state, 100, 12);
    assert_eq!(after_buf[(0, 2)].symbol(), "!");
    assert_eq!(after_buf[(0, 2)].style().fg, Some(Color::Red));
    assert!(after_buf[(0, 2)].style().add_modifier.contains(Modifier::BOLD));

    assert_eq!(after_buf[(0, 3)].symbol(), "M");
    assert_eq!(after_buf[(0, 3)].style().fg, Some(Color::Yellow));

    assert_eq!(after_buf[(0, 4)].symbol(), "S");
    assert_eq!(after_buf[(0, 4)].style().fg, Some(Color::Green));

    assert_eq!(after_buf[(0, 5)].symbol(), "U");
    assert_eq!(after_buf[(0, 5)].style().fg, Some(Color::Red));
    assert!(after_buf[(0, 5)].style().add_modifier.contains(Modifier::DIM));

    assert_eq!(after_buf[(0, 6)].symbol(), " ");

    let after_status: String = (0..100).map(|x| after_buf[(x, 10)].symbol()).collect();
    assert!(after_status.contains("main*"));
}

#[test]
fn git_status_detached_head_large_repo_and_non_repo() {
    use clifexp_platform::git::{GitRepoStatus, GitSkipReason};
    use std::collections::HashMap;

    let mut state = base_state();
    state.config.file.preview.enabled = false;
    state.explorer.git = Some(GitRepoStatus {
        root: PathBuf::from("/home/user/projects/clifexp"),
        alias_root: None,
        branch: Some("@a1b2c3d".to_owned()),
        dirty: false,
        badges: HashMap::new(),
        skipped: None,
    });
    let (detached_buf, _) = render_frame(&state, 100, 12);
    let detached_status: String = (0..100).map(|x| detached_buf[(x, 10)].symbol()).collect();
    assert!(detached_status.contains("@a1b2c3d"));
    assert!(!detached_status.contains("@a1b2c3d*"));

    state.explorer.git = Some(GitRepoStatus {
        root: PathBuf::from("/home/user/projects/clifexp"),
        alias_root: None,
        branch: Some("main".to_owned()),
        dirty: false,
        badges: HashMap::new(),
        skipped: Some(GitSkipReason::LargeRepo),
    });
    state.explorer.git_gen = state.explorer.git_gen.wrapping_add(1);
    let (large_buf, _) = render_frame(&state, 120, 12);
    let large_status: String = (0..120).map(|x| large_buf[(x, 10)].symbol()).collect();
    assert!(large_status.contains("git: skipped (large repo)"));
    assert_eq!(large_buf[(0, 2)].symbol(), " ");

    state.explorer.git = None;
    state.explorer.git_gen = state.explorer.git_gen.wrapping_add(1);
    let (non_repo_buf, _) = render_frame(&state, 100, 12);
    let non_repo_status: String = (0..100).map(|x| non_repo_buf[(x, 10)].symbol()).collect();
    assert!(!non_repo_status.contains("main"));
    assert!(!non_repo_status.contains("git:"));
    assert_eq!(non_repo_buf[(0, 2)].symbol(), " ");
}

fn row_text(buffer: &Buffer, row: u16) -> String {
    (0..buffer.area.width)
        .map(|x| buffer[(x, row)].symbol())
        .collect::<String>()
}

#[test]
fn completion_candidates_fill_the_status_line_and_ghost_follows_the_cursor() {
    let mut state = base_state();
    let _ = update(
        &mut state,
        AppEvent::Action(clifexp_core::state::Action::FocusCliCommand),
    );
    let _ = update(
        &mut state,
        AppEvent::Key(clifexp_core::input::KeyInput::new(
            clifexp_core::input::KeyCode::Char('c'),
            clifexp_core::input::KeyModifiers::NONE,
        )),
    );
    let (buffer, _) = render_frame(&state, 100, 30);
    assert!(
        row_text(&buffer, 28).starts_with("cd  cp"),
        "{:?}",
        row_text(&buffer, 28)
    );
    assert!(
        row_text(&buffer, 29).starts_with(": cd"),
        "{:?}",
        row_text(&buffer, 29)
    );
    assert!(buffer[(0, 28)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn completion_status_line_shows_at_most_eight_candidates() {
    let mut state = base_state();
    state.explorer.entries = (0..12)
        .map(|i| make_entry(&format!("file{i:02}"), EntryKind::File, false))
        .collect();
    state.focus = Focus::Cli(CliMode::Command);
    state.cli.push_str("cat fi");
    let view = clifexp_core::state::CompletionView {
        line: "cat fi".to_owned(),
        start: 4,
        end: 6,
        typed: "fi".to_owned(),
        common: "file".to_owned(),
        items: (0..12)
            .map(|i| clifexp_core::state::CompletionItem {
                value: format!("file{i:02}"),
                kind: clifexp_core::state::CandidateKind::File,
                detail: String::new(),
                count: None,
            })
            .collect(),
        total: 12,
        history: Vec::new(),
        selected: 0,
        moved: false,
        ghost: "le".to_owned(),
    };
    let (shown, hidden) = crate::ui::status::candidate_labels(&view);
    assert_eq!(shown.len(), crate::ui::status::MAX_CANDIDATES);
    assert_eq!(hidden, 4);
    state.cli.completion = Some(view);
    let (buffer, _) = render_frame(&state, 100, 30);
    let status = row_text(&buffer, 28);
    assert!(
        status.contains("file07") && !status.contains("file08"),
        "{status:?}"
    );
    assert!(status.contains("(+4 more)"), "{status:?}");
    assert!(
        row_text(&buffer, 29).starts_with(": cat file "),
        "{:?}",
        row_text(&buffer, 29)
    );
}

fn gradient(width: u32, height: u32) -> Arc<DecodedImage> {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let value = u8::try_from(x * 255 / (width - 1)).unwrap_or(u8::MAX);
            if y < height / 2 {
                rgba.extend_from_slice(&[value, value / 4, value / 4, 255]);
            } else {
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
    }
    Arc::new(DecodedImage {
        width,
        height,
        source_width: width,
        source_height: height,
        rgba,
    })
}

fn ascii_view(color: ColorDepth) -> ImageView {
    let mut images = ImageView::new(ImageSupport {
        protocol: Protocol::Ascii,
        source: Source::AsciiAuto,
        picker: None,
        query_time: None,
        warning: None,
    });
    images.color = color;
    images
}

fn ascii_modal_snapshot(color: ColorDepth, no_color: bool) -> String {
    let mut state = modal_state(1);
    state.config.ascii = true;
    state.config.no_color = no_color;
    if let Overlay::Image(modal) = &mut state.overlay {
        modal.decoded = Some(gradient(40, 16));
        modal.decoded_size = Some((40, 16));
    }
    let mut images = ascii_view(color);
    let (buffer, cursor) = render_with_view(&state, 60, 20, &mut images);
    format_snapshot(&buffer, cursor)
}

#[test]
fn image_modal_ascii_16_colors_60x20() {
    insta::assert_snapshot!(ascii_modal_snapshot(ColorDepth::Ansi16, false));
}

#[test]
fn image_modal_ascii_mono_60x20() {
    insta::assert_snapshot!(ascii_modal_snapshot(ColorDepth::Mono, true));
}

#[test]
fn ascii_modal_view_box_uses_one_by_two_pixel_cells() {
    let state = modal_state(1);
    let images = ascii_view(ColorDepth::Ansi16);
    let view_box = crate::ui::image_view_box(&state, Rect::new(0, 0, 60, 20), &images);
    let inner = crate::ui::modal::inner_area(crate::ui::modal::outer_area(
        &state,
        match &state.overlay {
            Overlay::Image(modal) => modal,
            _ => unreachable!(),
        },
        Rect::new(0, 0, 60, 20),
        layout::split(Rect::new(0, 0, 60, 20), 0).viewport,
    ));
    assert_eq!(
        view_box,
        Some((u32::from(inner.width), u32::from(inner.height) * 2))
    );
}

#[test]
fn ascii_loading_and_error_bodies_use_ascii_glyphs() {
    let mut state = modal_state(1);
    state.config.ascii = true;
    let mut images = ascii_view(ColorDepth::Ansi16);
    let (buffer, _) = render_with_view(&state, 60, 20, &mut images);
    let text: String = (0..20u16)
        .flat_map(|y| (0..60u16).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("| Loading..."), "{text}");
    assert!(text.is_ascii(), "{text}");
}

#[test]
fn explorer_ascii_glyphs_80x12() {
    let mut state = five_tab_overflow_state();
    state.config.ascii = true;
    let _ = state.tabs.select(0);
    state.set_info("✓ cp a.txt b.txt — done…");
    let (buffer, _) = render_frame(&state, 80, 12);
    let snapshot = format_snapshot(&buffer, None);
    let body: String = snapshot.lines().skip(1).take(12).collect();
    assert!(
        body.chars()
            .filter(|ch| !matches!(ch, '│'))
            .all(|ch| ch.is_ascii()),
        "{snapshot}"
    );
    insta::assert_snapshot!(snapshot);
}

#[test]
fn doc_tab_ascii_glyphs_80x12() {
    let mut state = five_tab_overflow_state();
    state.config.ascii = true;
    insta::assert_snapshot!(render_snapshot(&state, 80, 12));
}

#[test]
fn ascii_text_replaces_known_glyphs_only() {
    assert_eq!(
        crate::ui::ascii_text("✓ done… 3×4 ‹a› — ☐"),
        "ok done... 3x4 <a> - [ ]"
    );
    assert!(matches!(
        crate::ui::ascii_text("plain"),
        std::borrow::Cow::Borrowed("plain")
    ));
    assert_eq!(crate::ui::ascii_text("日本"), "日本");
}

#[test]
fn shortened_paths_use_ascii_in_ascii_mode() {
    let mut state = base_state();
    state.config.ascii = true;
    state.explorer.cwd.path =
        PathBuf::from("/srv/very/long/directory/structure/that/needs/shortening/in/the/tab/bar/pics");
    let (buffer, _) = render_frame(&state, 60, 12);
    let text: String = (0..12u16)
        .flat_map(|y| (0..60u16).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("..."), "{text}");
    assert!(text.is_ascii(), "{text}");
}

fn synthetic_doc() -> clifexp_render::doc::StyledDoc {
    use clifexp_render::doc::{DocKind, DocMeta, SColor, SLine, SStyle, StyledDoc};

    let heading = SStyle {
        bold: true,
        fg: Some(SColor::Ansi(4)),
        ..SStyle::PLAIN
    };
    let code = SStyle {
        code: true,
        fg: Some(SColor::Rgb(200, 80, 40)),
        ..SStyle::PLAIN
    };
    let mut lines = Vec::new();
    for section in 0..6 {
        let source = section * 20;
        let mut title = SLine::new(source);
        title.push(format!("Section {section}"), heading);
        lines.push(title);
        for row in 1..20 {
            let mut body = SLine::new(source + row);
            body.push(
                format!("Body line {} of section {section}, calls ", source + row),
                SStyle::PLAIN,
            );
            body.push(format!("fn_{row}()"), code);
            body.push(" and ", SStyle::PLAIN);
            body.push(
                "returns",
                SStyle {
                    italic: true,
                    ..SStyle::PLAIN
                },
            );
            lines.push(body);
        }
    }
    StyledDoc {
        meta: DocMeta {
            kind: DocKind::Markdown,
            title: Some("guide.md".to_owned()),
            wrap_width: 100,
            source_lines: lines.len(),
            gutter: 0,
        },
        lines,
        ..StyledDoc::default()
    }
}

fn doc_tab_state() -> AppState {
    let mut state = base_state();
    state.viewport_size = (100, 30);
    let effects = update(
        &mut state,
        AppEvent::OpenTab {
            path: PathBuf::from("/home/user/projects/clifexp/guide.md"),
            canonical: None,
        },
    );
    let [clifexp_core::event::Effect::RenderDoc { host, req, width, .. }] = effects.as_slice() else {
        panic!("expected RenderDoc: {effects:?}");
    };
    assert_eq!(*width, 100);
    let _ = update(
        &mut state,
        AppEvent::DocRendered {
            host: *host,
            req: *req,
            result: Ok(clifexp_core::doc::RenderedDoc {
                doc: synthetic_doc(),
                source: Arc::from(Vec::new()),
                ..clifexp_core::doc::RenderedDoc::default()
            }),
        },
    );
    state
}

fn scroll_doc_to(state: &mut AppState, line: usize) {
    let rows = state.doc_rows();
    if let TabKind::Document(doc) = &mut state.tabs.active_tab_mut().kind {
        let _ = doc.view.scroll_to(line, rows);
    }
}

#[test]
fn document_tab_top_100x30() {
    let state = doc_tab_state();
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn document_tab_search_highlights_matches_and_the_current_one_100x30() {
    use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};

    let mut state = doc_tab_state();
    for ch in "/calls fn_2(".chars() {
        let _ = update(
            &mut state,
            AppEvent::Key(KeyInput::new(KeyCode::Char(ch), KeyModifiers::NONE)),
        );
    }
    let _ = update(
        &mut state,
        AppEvent::Key(KeyInput::new(KeyCode::Enter, KeyModifiers::NONE)),
    );
    let _ = update(
        &mut state,
        AppEvent::Key(KeyInput::new(KeyCode::Char('n'), KeyModifiers::NONE)),
    );
    let snapshot = render_snapshot(&state, 100, 30);
    assert!(snapshot.contains("match 2/6"));
    insta::assert_snapshot!(snapshot);
}

#[test]
fn document_tab_middle_100x30() {
    let mut state = doc_tab_state();
    scroll_doc_to(&mut state, 50);
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn document_tab_bottom_100x30() {
    let mut state = doc_tab_state();
    let _ = update(
        &mut state,
        AppEvent::Action(clifexp_core::state::Action::ScrollBottom),
    );
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn document_tab_status_line_reports_line_total_and_percent() {
    let mut state = doc_tab_state();
    let status_row = |state: &AppState| {
        let (buffer, _) = render_frame(state, 100, 30);
        (0..100)
            .map(|x| buffer[(x, 28)].symbol().to_owned())
            .collect::<String>()
    };
    assert!(
        status_row(&state).contains("Line 1/120 (22%)"),
        "{}",
        status_row(&state)
    );
    scroll_doc_to(&mut state, 50);
    assert!(
        status_row(&state).contains("Line 51/120 (64%)"),
        "{}",
        status_row(&state)
    );
    scroll_doc_to(&mut state, usize::MAX);
    assert!(
        status_row(&state).contains("Line 94/120 (100%)"),
        "{}",
        status_row(&state)
    );
}

#[test]
fn document_tab_spans_keep_their_styles_and_drop_colors_with_no_color() {
    let mut state = doc_tab_state();
    let (buffer, _) = render_frame(&state, 100, 30);
    let heading = buffer[(0, 1)].style();
    assert_eq!(buffer[(0, 1)].symbol(), "S");
    assert_eq!(heading.fg, Some(Color::Indexed(4)));
    assert!(heading.add_modifier.contains(Modifier::BOLD));
    let code_x = u16::try_from("Body line 1 of section 0, calls ".len()).expect("x");
    assert_eq!(buffer[(code_x, 2)].style().fg, Some(Color::Rgb(200, 80, 40)));

    state.config.no_color = true;
    let (buffer, _) = render_frame(&state, 100, 30);
    assert!(buffer[(0, 1)].style().add_modifier.contains(Modifier::BOLD));
    assert_no_ansi_colors(&buffer);
}

#[test]
fn document_tab_shows_rendering_then_error_before_a_document_arrives() {
    let mut state = base_state();
    state.viewport_size = (100, 30);
    let effects = update(
        &mut state,
        AppEvent::OpenTab {
            path: PathBuf::from("/tmp/missing.md"),
            canonical: None,
        },
    );
    let (buffer, _) = render_frame(&state, 100, 30);
    let row = |buffer: &Buffer| {
        (0..40)
            .map(|x| buffer[(x, 1)].symbol().to_owned())
            .collect::<String>()
    };
    assert!(row(&buffer).starts_with(crate::ui::doc::LOADING_TEXT));
    let [clifexp_core::event::Effect::RenderDoc { host, req, .. }] = effects.as_slice() else {
        panic!("expected RenderDoc");
    };
    let _ = update(
        &mut state,
        AppEvent::DocRendered {
            host: *host,
            req: *req,
            result: Err("missing.md: not found".to_owned()),
        },
    );
    let (buffer, _) = render_frame(&state, 100, 30);
    assert!(row(&buffer).starts_with("missing.md: not found"));
}

fn press(state: &mut AppState, code: clifexp_core::input::KeyCode) -> Vec<clifexp_core::event::Effect> {
    update(
        state,
        AppEvent::Key(clifexp_core::input::KeyInput::new(
            code,
            clifexp_core::input::KeyModifiers::NONE,
        )),
    )
}

fn toc_state() -> AppState {
    let mut state = doc_tab_state();
    let effects = press(&mut state, clifexp_core::input::KeyCode::Char('t'));
    let [clifexp_core::event::Effect::RenderDoc { host, req, width, .. }] = effects.as_slice() else {
        panic!("expected RenderDoc: {effects:?}");
    };
    assert_eq!(*width, 70);
    let mut text = String::new();
    for section in 0..4 {
        let _ = write!(text, "# Part {section}\n\nIntro of part {section}.\n\n");
        for sub in 0..2 {
            let _ = write!(
                text,
                "## Topic {section}.{sub} with a long heading that needs clipping\n\n{}\n\n",
                "Body text that wraps across the document column. ".repeat(3)
            );
        }
    }
    let _ = update(
        &mut state,
        AppEvent::DocRendered {
            host: *host,
            req: *req,
            result: Ok(clifexp_core::doc::RenderedDoc {
                doc: clifexp_render::markdown::render(&text, 70, clifexp_render::code::CodeStyle::terminal()),
                source: Arc::from(Vec::new()),
                ..clifexp_core::doc::RenderedDoc::default()
            }),
        },
    );
    state
}

#[test]
fn document_tab_toc_focused_100x30() {
    let mut state = toc_state();
    let _ = press(&mut state, clifexp_core::input::KeyCode::Char('j'));
    let _ = press(&mut state, clifexp_core::input::KeyCode::Char('j'));
    let (buffer, _) = render_frame(&state, 100, 30);
    assert!(buffer[(2, 4)].style().add_modifier.contains(Modifier::REVERSED));
    assert!(!buffer[(2, 3)].style().add_modifier.contains(Modifier::REVERSED));
    insta::assert_snapshot!(render_snapshot(&state, 100, 30));
}

#[test]
fn document_tab_toc_unfocused_marks_the_active_section_and_empty_outline_says_so() {
    let mut state = toc_state();
    let _ = press(&mut state, clifexp_core::input::KeyCode::Char('G'));
    let _ = press(&mut state, clifexp_core::input::KeyCode::Enter);
    let (buffer, _) = render_frame(&state, 100, 30);
    let marked: Vec<u16> = (2..15)
        .filter(|y| buffer[(2, *y)].style().fg == Some(Color::Blue))
        .collect();
    assert_eq!(marked.len(), 1, "{marked:?}");
    assert!((2..15).all(|y| !buffer[(2, y)].style().add_modifier.contains(Modifier::REVERSED)));

    let mut empty = doc_tab_state();
    let _ = press(&mut empty, clifexp_core::input::KeyCode::Char('t'));
    if let TabKind::Document(doc) = &mut empty.tabs.active_tab_mut().kind {
        Arc::make_mut(doc.view.doc.as_mut().expect("doc")).outline.clear();
    }
    let (buffer, _) = render_frame(&empty, 100, 30);
    let text = (0..30)
        .map(|x| buffer[(x, 2)].symbol().to_owned())
        .collect::<String>();
    assert!(text.starts_with("No headings"), "{text}");
}

#[test]
fn output_result_links_show_a_line_cursor_100x30() {
    use clifexp_engine::exec::OutputLink;

    let mut state = base_state();
    let _ = state.tabs.open_or_replace_output(
        "grep -rn TODO",
        vec![
            "$ grep -rn TODO".to_owned(),
            "src/main.rs:12:    // TODO parse flags".to_owned(),
            "src/lib.rs:40:    // TODO cache rows".to_owned(),
            "README.md:3:TODO screenshots".to_owned(),
        ],
    );
    if let TabKind::Output(out) = &mut state.tabs.active_tab_mut().kind {
        out.links = (1..=3)
            .map(|line| OutputLink {
                line,
                path: PathBuf::from("/home/user/projects/clifexp/src/main.rs"),
                line_number: Some(12),
            })
            .collect();
        out.cursor = 2;
    }
    let (buffer, cursor) = render_frame(&state, 100, 30);
    let row_style = |y: u16| buffer[(5, y)].style();
    assert!(row_style(3).add_modifier.contains(Modifier::REVERSED));
    assert!(!row_style(2).add_modifier.contains(Modifier::REVERSED));
    assert!(!row_style(4).add_modifier.contains(Modifier::REVERSED));
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

fn icon_state(theme: clifexp_platform::config::IconTheme) -> AppState {
    let mut state = base_state();
    state.explorer.entries = vec![
        make_entry("src", EntryKind::Dir, false),
        make_entry("README.md", EntryKind::File, false),
        make_entry("main.rs", EntryKind::File, false),
        make_entry("logo.png", EntryKind::File, false),
        make_entry("data.json", EntryKind::File, false),
        make_entry("guide.pdf", EntryKind::File, false),
        make_entry("release.zip", EntryKind::File, false),
        make_entry("notes", EntryKind::File, false),
        make_entry(
            "latest",
            EntryKind::Link {
                target_is_dir: true,
                broken: false,
            },
            false,
        ),
        make_entry(
            "gone",
            EntryKind::Link {
                target_is_dir: false,
                broken: true,
            },
            false,
        ),
    ];
    state.config.file.ui.icon_theme = Some(theme);
    state
}

#[test]
fn explorer_unicode_icons_90x16() {
    let state = icon_state(clifexp_platform::config::IconTheme::Unicode);
    let snapshot = render_snapshot(&state, 90, 16);
    assert!(snapshot.contains("▸ src/"));
    insta::assert_snapshot!(snapshot);
}

#[test]
fn explorer_emoji_icons_90x16() {
    let state = icon_state(clifexp_platform::config::IconTheme::Emoji);
    let snapshot = render_snapshot(&state, 90, 16);
    assert!(snapshot.contains("📁"));
    insta::assert_snapshot!(snapshot);
}

#[test]
fn explorer_emoji_icons_no_color_90x16() {
    let mut state = icon_state(clifexp_platform::config::IconTheme::Emoji);
    state.config.no_color = true;
    let (buffer, cursor) = render_frame(&state, 90, 16);
    assert_no_ansi_colors(&buffer);
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn explorer_icons_fall_back_to_ascii_90x16() {
    let mut state = icon_state(clifexp_platform::config::IconTheme::Emoji);
    state.config.ascii = true;
    let snapshot = render_snapshot(&state, 90, 16);
    assert!(snapshot.contains("+ src/"));
    assert!(snapshot.is_ascii() || !snapshot.contains('📁'));
    insta::assert_snapshot!(snapshot);
}

#[test]
fn explorer_without_icons_keeps_plain_names_90x16() {
    let state = icon_state(clifexp_platform::config::IconTheme::None);
    let snapshot = render_snapshot(&state, 90, 16);
    assert!(snapshot.contains("│  src/ "));
}

#[test]
fn settings_tab_with_the_icon_preview_100x30() {
    let mut state = icon_state(clifexp_platform::config::IconTheme::Unicode);
    state.config_path = Some(PathBuf::from("/home/user/.config/clifexp/config.toml"));
    let _ = update(
        &mut state,
        AppEvent::Action(clifexp_core::state::Action::OpenSettings),
    );
    let snapshot = render_snapshot(&state, 100, 30);
    assert!(snapshot.contains("‹unicode›"));
    assert!(snapshot.contains("≡ README.md"));
    insta::assert_snapshot!(snapshot);
}

#[test]
fn settings_tab_ascii_100x30() {
    let mut state = icon_state(clifexp_platform::config::IconTheme::Emoji);
    state.config.ascii = true;
    let _ = update(
        &mut state,
        AppEvent::Action(clifexp_core::state::Action::OpenSettings),
    );
    let snapshot = render_snapshot(&state, 100, 30);
    assert!(snapshot.contains("<emoji>"));
    insta::assert_snapshot!(snapshot);
}

fn ran(state: &mut AppState, line: &str, stdout: &[&str], links: Vec<clifexp_engine::exec::OutputLink>) {
    let _ = update(
        state,
        AppEvent::Action(clifexp_core::state::Action::FocusCliCommand),
    );
    let _ = update(state, AppEvent::Paste(line.to_owned()));
    let effects = update(
        state,
        AppEvent::Key(clifexp_core::input::KeyInput::new(
            clifexp_core::input::KeyCode::Enter,
            clifexp_core::input::KeyModifiers::NONE,
        )),
    );
    let Some(clifexp_core::state::Effect::RunCommand(request)) = effects.first() else {
        panic!("expected RunCommand, got {effects:?}");
    };
    let mut outcome = clifexp_engine::exec::CommandOutcome::new(line);
    outcome.stdout = stdout.iter().map(|s| (*s).to_owned()).collect();
    outcome.links = links;
    let _ = update(
        state,
        AppEvent::CommandDone {
            req: request.req,
            line: line.to_owned(),
            outcome,
        },
    );
}

fn panel_state() -> AppState {
    let mut state = rich_explorer_state();
    let _ = update(&mut state, AppEvent::Resize(100, 24));
    let links = vec![clifexp_engine::exec::OutputLink {
        line: 0,
        path: PathBuf::from("/home/user/projects/clifexp/src/main.rs"),
        line_number: Some(12),
    }];
    ran(
        &mut state,
        "grep -rn fn src",
        &[
            "src/main.rs:12:fn main() {",
            "src/lib.rs:3:pub fn run() {}",
            "docs: https://example.com/clifexp",
            "src/ui.rs:40:fn draw() {}",
        ],
        links,
    );
    let _ = update(&mut state, ch_key('j'));
    state
}

fn ch_key(ch: char) -> AppEvent {
    AppEvent::Key(clifexp_core::input::KeyInput::new(
        clifexp_core::input::KeyCode::Char(ch),
        clifexp_core::input::KeyModifiers::NONE,
    ))
}

#[test]
fn output_panel_expanded_100x24() {
    let state = panel_state();
    assert!(state.tabs.is_explorer_active());
    let snapshot = render_snapshot(&state, 100, 24);
    assert!(snapshot.contains("$ grep -rn fn src"));
    assert!(snapshot.contains("4 lines"));
    assert!(snapshot.contains("r: Re-run"));
    assert!(snapshot.contains("README.md"));
    assert!(snapshot.contains(crate::ui::panel::PANEL_HINT));
    insta::assert_snapshot!(snapshot);
}

#[test]
fn output_panel_collapsed_100x24() {
    let mut state = panel_state();
    let _ = update(
        &mut state,
        AppEvent::Key(clifexp_core::input::KeyInput::new(
            clifexp_core::input::KeyCode::Esc,
            clifexp_core::input::KeyModifiers::NONE,
        )),
    );
    let collapsed = render_snapshot(&state, 100, 24);
    assert!(!collapsed.contains("$ grep"));
    let mut fresh = rich_explorer_state();
    let _ = update(&mut fresh, AppEvent::Resize(100, 24));
    assert_eq!(collapsed, render_snapshot(&fresh, 100, 24));
    insta::assert_snapshot!(collapsed);
}

#[test]
fn output_panel_running_with_a_selection_ascii_100x24() {
    let mut state = panel_state();
    state.config.ascii = true;
    let _ = update(&mut state, ch_key('v'));
    let _ = update(&mut state, ch_key('j'));
    let _ = update(&mut state, ch_key('r'));
    assert_eq!(state.commands.running.len(), 1);
    let snapshot = render_snapshot(&state, 100, 24);
    assert!(snapshot.contains("running...  Ctrl+C: Stop"));
    assert!(snapshot.contains("2 selected"));
    insta::assert_snapshot!(snapshot);
}

#[test]
fn output_panel_no_color_100x24() {
    let mut state = panel_state();
    state.config.no_color = true;
    let (buffer, _) = render_frame(&state, 100, 24);
    assert_no_ansi_colors(&buffer);
}

#[test]
fn output_panel_resized_with_keys_100x24() {
    let mut state = panel_state();
    for _ in 0..3 {
        let _ = update(&mut state, ch_key('-'));
    }
    assert_eq!(state.panel_rows(), 5);
    let (buffer, _) = render_frame(&state, 100, 24);
    let row = |y: u16| {
        (0..100)
            .map(|x| buffer[(x, y)].symbol().to_owned())
            .collect::<String>()
    };
    assert!(row(17).contains("$ grep -rn fn src"));
    assert!(row(21).contains("src/ui.rs:40"));
}

fn synthetic_pdf_page(width: u32, height: u32) -> clifexp_render::pdf::RenderedPage {
    let mut rgba = vec![255u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let border = x < 4 || x + 4 >= width || y < 4 || y + 4 >= height;
            let header = (18..46).contains(&y) && x >= 24 && x + 24 < width;
            let body_bar = ((72..86).contains(&y) || (104..118).contains(&y) || (136..150).contains(&y))
                && x >= 24
                && x + 48 < width;
            let accent = (176..236).contains(&y) && (24..width / 2).contains(&x);
            let pixel = if border {
                [80, 80, 80, 255]
            } else if header {
                [24, 52, 110, 255]
            } else if body_bar {
                [32, 32, 32, 255]
            } else if accent {
                [180, 60, 40, 255]
            } else {
                [255, 255, 255, 255]
            };
            rgba[idx..idx + 4].copy_from_slice(&pixel);
        }
    }
    clifexp_render::pdf::RenderedPage { width, height, rgba }
}

fn pdf_page_tab_state(width: u16, height: u16) -> AppState {
    use clifexp_core::pdf_raster::{PageSizePt, PdfDocumentInfo};
    use clifexp_core::state::{DocHost, PdfViewState, ViewMode};
    use clifexp_render::pdf::{PageRenderResult, PageRotation};

    let mut state = base_state();
    state.viewport_size = (width, height);
    let _ = update(
        &mut state,
        AppEvent::OpenTab {
            path: PathBuf::from("/home/user/projects/clifexp/report.pdf"),
            canonical: None,
        },
    );
    let tab_id = state.tabs.active_id();
    let open_effects = update(
        &mut state,
        AppEvent::Key(clifexp_core::input::KeyInput::new(
            clifexp_core::input::KeyCode::Char('v'),
            clifexp_core::input::KeyModifiers::NONE,
        )),
    );
    let open_req = open_effects
        .iter()
        .find_map(|eff| match eff {
            clifexp_core::event::Effect::OpenPdfRaster { req, .. } => Some(*req),
            _ => None,
        })
        .expect("OpenPdfRaster");
    let body_rows = u32::from(height.saturating_sub(3));
    let (vw, vh, ppp) =
        PdfViewState::normalize_viewport(u32::from(width) * 10 * 100, body_rows * 20 * 100, 1000);
    let _ = update(
        &mut state,
        AppEvent::DocTabPdfViewport {
            id: tab_id,
            width_centipt: vw,
            height_centipt: vh,
            pixels_per_point_milli: ppp,
        },
    );
    let page_effects = update(
        &mut state,
        AppEvent::PdfOpened {
            host: DocHost::Tab(tab_id),
            req: open_req,
            result: Ok(PdfDocumentInfo {
                page_sizes: vec![PageSizePt::from_pt(612.0, 792.0); 3],
                outline: Vec::new(),
            }),
        },
    );
    let (page_req, scale_milli) = page_effects
        .iter()
        .find_map(|eff| match eff {
            clifexp_core::event::Effect::RenderPdfPages { req, requests, .. } => {
                Some((*req, requests[0].scale_milli))
            }
            _ => None,
        })
        .expect("RenderPdfPages");
    let _ = update(
        &mut state,
        AppEvent::PdfPageRendered {
            host: DocHost::Tab(tab_id),
            req: page_req,
            page: 0,
            scale_milli,
            rotation: PageRotation::Deg0,
            thumbnail: false,
            result: Arc::new(PageRenderResult::Rendered(synthetic_pdf_page(417, 540))),
        },
    );
    let TabKind::Document(doc) = &state.tabs.active_tab().kind else {
        panic!("expected PDF tab");
    };
    assert_eq!(doc.view.mode, ViewMode::Page);
    state
}

#[test]
fn pdf_page_view_halfblocks_100x30() {
    let state = pdf_page_tab_state(100, 30);
    let mut images = ImageView::halfblocks();
    let (buffer, cursor) = render_with_view(&state, 100, 30, &mut images);
    let status = row_text(&buffer, 28);
    assert!(status.contains("Page 1/3"), "{status}");
    assert!(status.contains("Fit Page (68%)"), "{status}");
    assert!(status.contains("halfblocks"), "{status}");
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn pdf_page_view_ascii_100x30() {
    let mut state = pdf_page_tab_state(100, 30);
    state.config.ascii = true;
    let mut images = ascii_view(ColorDepth::Ansi16);
    let (buffer, cursor) = render_with_view(&state, 100, 30, &mut images);
    let status = row_text(&buffer, 28);
    assert!(status.contains("Page 1/3"), "{status}");
    assert!(status.contains("Fit Page (68%)"), "{status}");
    assert!(status.contains("ascii"), "{status}");
    for y in 0..30u16 {
        let line = row_text(&buffer, y);
        assert!(line.is_ascii(), "non-ASCII on row {y}: {line:?}");
    }
    insta::assert_snapshot!(format_snapshot(&buffer, cursor));
}

#[test]
fn pdf_page_view_handles_placeholder_none_protocol_and_graphics_cleanup_on_resize() {
    use clifexp_core::state::{DocHost, PdfZoom};
    use clifexp_render::pdf::{PagePlaceholder, PageRenderResult, PageRotation};
    use ratatui_image::picker::{Picker, ProtocolType};

    let mut state = pdf_page_tab_state(100, 30);
    let mut picker = Picker::halfblocks();
    picker.set_protocol_type(ProtocolType::Kitty);
    let mut kitty = ImageView::new(ImageSupport {
        protocol: Protocol::Kitty,
        source: Source::Config,
        picker: Some(picker),
        query_time: None,
        warning: None,
    });
    kitty.begin_frame();
    let _ = render_with_view(&state, 100, 30, &mut kitty);
    assert!(!kitty.end_frame());

    kitty.begin_frame();
    let _ = render_with_view(&state, 80, 24, &mut kitty);
    assert!(kitty.end_frame());

    let _ = update(
        &mut state,
        AppEvent::Key(clifexp_core::input::KeyInput::new(
            clifexp_core::input::KeyCode::Char('R'),
            clifexp_core::input::KeyModifiers::SHIFT,
        )),
    );
    let (rot_buf, _) = render_frame(&state, 100, 30);
    assert!(row_text(&rot_buf, 28).contains("90°"));

    let mut none_images = ImageView::new(ImageSupport {
        protocol: Protocol::None,
        source: Source::Config,
        picker: None,
        query_time: None,
        warning: None,
    });
    let (none_buf, _) = render_with_view(&state, 100, 30, &mut none_images);
    let none_body: String = (1..28u16).map(|y| row_text(&none_buf, y)).collect();
    assert!(none_body.contains("image.protocol = none"), "{none_body}");

    let mut placeholder_state = pdf_page_tab_state(100, 30);
    let tab_id = placeholder_state.tabs.active_id();
    let req = match &placeholder_state.tabs.active_tab().kind {
        TabKind::Document(doc) => doc.view.pdf.as_ref().expect("pdf").page_req.latest(),
        _ => unreachable!(),
    };
    let _ = update(
        &mut placeholder_state,
        AppEvent::PdfPageRendered {
            host: DocHost::Tab(tab_id),
            req,
            page: 0,
            scale_milli: 682,
            rotation: PageRotation::Deg0,
            thumbnail: false,
            result: Arc::new(PageRenderResult::Placeholder(PagePlaceholder::new(
                0,
                595,
                842,
                "decode failed",
            ))),
        },
    );
    let (ph_buf, _) = render_frame(&placeholder_state, 100, 30);
    let ph_body: String = (1..28u16).map(|y| row_text(&ph_buf, y)).collect();
    assert!(ph_body.contains("page 1 could not be drawn"), "{ph_body}");
    assert!(ph_body.contains("Text view may still work"), "{ph_body}");

    let mut zoomed = pdf_page_tab_state(100, 30);
    if let TabKind::Document(doc) = &mut zoomed.tabs.active_tab_mut().kind {
        let pdf = doc.view.pdf.as_mut().expect("pdf");
        assert!(pdf.set_zoom(PdfZoom::Percent(200)));
    }
    let (top_buf, _) = render_frame(&zoomed, 100, 30);
    assert!(row_text(&top_buf, 28).contains("200%"));
}
