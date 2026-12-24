use std::hint::black_box;
use std::path::Path;

use clifexp_render::code::{CodeRender, CodeStyle};
use criterion::{Criterion, criterion_group, criterion_main};

const LINES: usize = 200_000;
const SCREEN: usize = 60;

fn rust_source() -> String {
    let unit = include_str!("../src/code.rs");
    let mut out = String::new();
    while out.lines().count() < LINES {
        out.push_str(unit);
    }
    out.lines().take(LINES).collect::<Vec<_>>().join("\n")
}

fn code_render_200k_lines(c: &mut Criterion) {
    let text = rust_source();
    let style = CodeStyle::terminal();
    let mut group = c.benchmark_group("code_render");
    group.sample_size(10);
    group.bench_function("first_screen_200k_lines", |b| {
        b.iter(|| {
            let mut code = CodeRender::new(Path::new("big.rs"), black_box(text.clone()), 100, style);
            let mut doc = code.plain_doc();
            let patch = code.advance(SCREEN).expect("patch");
            patch.apply(&mut doc)
        });
    });
    group.bench_function("new_200k_lines", |b| {
        b.iter(|| CodeRender::new(Path::new("big.rs"), black_box(text.clone()), 100, style));
    });
    let code = CodeRender::new(Path::new("big.rs"), text.clone(), 100, style);
    group.bench_function("plain_doc_200k_lines", |b| {
        b.iter(|| code.plain_doc());
    });
    group.bench_function("jump_to_end_window_200k_lines", |b| {
        b.iter(|| code.window(black_box(LINES - SCREEN), SCREEN).expect("window"));
    });
    group.bench_function("sequential_1000_lines", |b| {
        b.iter(|| {
            let mut code = CodeRender::new(Path::new("big.rs"), black_box(text.clone()), 100, style);
            code.advance(1000).expect("patch")
        });
    });
    group.finish();
}

criterion_group!(benches, code_render_200k_lines);
criterion_main!(benches);
