use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use clifexp_core::state::AppState;
use clifexp_platform::meta::{Entry, EntryKind, Perms};
use clifexp_tui::ui;
use criterion::{Criterion, criterion_group, criterion_main};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn make_10k_state() -> AppState {
    let mut state = AppState::new(PathBuf::from("/bench/large"));
    state.config.home_dir = Some(PathBuf::from("/bench"));
    state.viewport_size = (200, 60);
    let mtime = Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    state.explorer.entries = (0..10_000)
        .map(|i| {
            let is_dir = i < 500;
            let name = if is_dir {
                format!("dir_{i:05}")
            } else {
                format!("file_{i:05}.rs")
            };
            Entry {
                path: PathBuf::from("/bench/large").join(&name),
                name,
                kind: if is_dir { EntryKind::Dir } else { EntryKind::File },
                size: Some(u64::try_from(i).unwrap_or(0) * 137 + 512),
                mtime,
                perms: Some(Perms::Unix(if is_dir { 0o755 } else { 0o644 })),
                is_hidden: false,
                link_target: None,
                error: None,
            }
        })
        .collect();
    state.explorer.cursor = 5_000;
    state.explorer.scroll = 4_980;
    state
}

fn bench_render_explorer(c: &mut Criterion) {
    let state = make_10k_state();
    let backend = TestBackend::new(200, 60);
    let mut terminal = Terminal::new(backend).expect("create test terminal");
    let mut images = clifexp_tui::image::ImageView::halfblocks();

    c.bench_function("bench_render_explorer", |b| {
        b.iter(|| {
            terminal
                .draw(|frame| ui::draw(black_box(&state), frame, &mut images))
                .expect("draw frame");
        });
    });
}

fn bench_filter_10k_entries(c: &mut Criterion) {
    let mut state = make_10k_state();
    let mut toggle = false;

    c.bench_function("bench_filter_10k_entries", |b| {
        b.iter(|| {
            let query = if toggle { "file_05" } else { "file_052" };
            toggle = !toggle;
            state.explorer.set_filter(black_box(query));
            black_box(state.explorer.visible_len());
        });
    });
}

criterion_group!(benches, bench_render_explorer, bench_filter_10k_entries);
criterion_main!(benches);
