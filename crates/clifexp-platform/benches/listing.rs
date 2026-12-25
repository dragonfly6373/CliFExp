use std::hint::black_box;

use clifexp_platform::listing::{ListOptions, list_dir, list_dir_with_threshold};
use clifexp_platform::test_support::make_large_dir;
use clifexp_platform::vfs::LocalFs;
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};

fn bench_list_10k(c: &mut Criterion) {
    let dir = make_large_dir(10_000);
    let vfs = LocalFs;
    let opts = ListOptions::default();

    c.bench_function("bench_list_10k", |b| {
        b.iter(|| list_dir(&vfs, black_box(dir.path()), black_box(&opts)).unwrap());
    });
}

fn bench_parallel_threshold(c: &mut Criterion) {
    let vfs = LocalFs;
    let opts = ListOptions::default();
    let mut group = c.benchmark_group("list_threshold");
    for size in [250, 500, 1_000, 2_000, 4_000] {
        let dir = make_large_dir(size);
        for (mode, threshold) in [("sequential", usize::MAX), ("parallel", 0)] {
            group.bench_with_input(BenchmarkId::new(mode, size), &threshold, |b, &threshold| {
                b.iter(|| list_dir_with_threshold(&vfs, black_box(dir.path()), &opts, threshold).unwrap());
            });
        }
    }
    group.finish();
}

criterion_group!(benches, bench_list_10k, bench_parallel_threshold);
criterion_main!(benches);
