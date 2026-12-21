use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clifexp_platform::meta::{Entry, EntryKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};

use crate::event::AppEvent;
use crate::state::{AppState, CliMode, Clock, FakeClock, Focus, TabKind, update};
use crate::ui::{draw, is_no_color_env, layout};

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
        doc.loading = false;
    }
    if let TabKind::Document(doc) = &mut state.tabs.tabs[2].kind {
        doc.loading = false;
    }
    state.tabs.select(2);
    state
}

fn render_frame(state: &AppState, width: u16, height: u16) -> (Buffer, Option<Position>) {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("create test terminal");
    let _ = terminal.draw(|frame| draw(state, frame)).expect("draw frame");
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
        vec!["drwxr-xr-x src".to_owned(), "-rw-r--r-- Cargo.toml".to_owned()],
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
