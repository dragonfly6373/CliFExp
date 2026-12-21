use std::hint::black_box;

use clifexp_platform::listing::{ListOptions, list_dir};
use clifexp_platform::test_support::make_large_dir;
use clifexp_platform::vfs::LocalFs;
use criterion::{Criterion, criterion_group, criterion_main};

fn bench_list_10k(c: &mut Criterion) {
    let dir = make_large_dir(10_000);
    let vfs = LocalFs;
    let opts = ListOptions::default();

    c.bench_function("bench_list_10k", |b| {
        b.iter(|| list_dir(&vfs, black_box(dir.path()), black_box(&opts)).unwrap());
    });
}

criterion_group!(benches, bench_list_10k);
criterion_main!(benches);

