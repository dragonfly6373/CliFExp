use std::hint::black_box;

use clifexp_render::code::{CodeRender, CodeStyle};
use clifexp_render::search::find;
use criterion::{Criterion, criterion_group, criterion_main};

const LINES: usize = 100_000;

fn hundred_thousand_lines() -> String {
    let mut text = String::new();
    for index in 0..LINES {
        text.push_str(&format!(
            "let value_{index} = compute(input, {index}); // keeps the Needle count steady across the file\n"
        ));
    }
    text
}

fn doc_search_100k(c: &mut Criterion) {
    let doc = CodeRender::new(
        std::path::Path::new("big.txt"),
        hundred_thousand_lines(),
        120,
        CodeStyle::terminal(),
    )
    .plain_doc();
    let mut group = c.benchmark_group("doc_search");
    group.sample_size(20);
    group.bench_function("smart_case_100k_lines", |b| {
        b.iter(|| find(black_box(&doc), black_box("needle")));
    });
    group.bench_function("case_sensitive_100k_lines", |b| {
        b.iter(|| find(black_box(&doc), black_box("Needle")));
    });
    group.finish();
}

criterion_group!(benches, doc_search_100k);
criterion_main!(benches);
