use std::hint::black_box;

use clifexp_render::code::CodeStyle;
use clifexp_render::html::render;
use criterion::{Criterion, criterion_group, criterion_main};

const TARGET_BYTES: usize = 5 * 1024 * 1024;

fn five_megabytes() -> String {
    let page = include_str!("../tests/fixtures/page.html");
    let body = page
        .split("<body>")
        .nth(1)
        .and_then(|rest| rest.split("</body>").next())
        .unwrap_or(page);
    let mut out = String::from("<!DOCTYPE html><html><head><title>big</title></head><body>\n");
    while out.len() < TARGET_BYTES {
        out.push_str(body);
    }
    out.push_str("</body></html>\n");
    out
}

fn html_render_5mb(c: &mut Criterion) {
    let text = five_megabytes();
    let mut group = c.benchmark_group("html_render");
    group.sample_size(10);
    group.bench_function("render_5mb", |b| {
        b.iter(|| render(black_box(&text), 100, CodeStyle::terminal()));
    });
    group.bench_function("events_5mb", |b| {
        b.iter(|| clifexp_render::html::events(black_box(&text)));
    });
    group.finish();
}

criterion_group!(benches, html_render_5mb);
criterion_main!(benches);
