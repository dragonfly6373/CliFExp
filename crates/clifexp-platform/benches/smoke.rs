use std::fs;
use std::hint::black_box;

use clifexp_platform::test_support::make_large_dir;
use clifexp_platform::vfs::{LocalFs, VirtualFs};
use criterion::{Criterion, criterion_group, criterion_main};

fn list_10k(c: &mut Criterion) {
    let dir = make_large_dir(10_000);
    c.bench_function("list_10k_read_dir_metadata_sort", |b| {
        b.iter(|| {
            let mut entries: Vec<_> = fs::read_dir(black_box(dir.path()))
                .unwrap()
                .map(|e| {
                    let e = e.unwrap();
                    let meta = e.metadata().unwrap();
                    (e.file_name(), meta.len(), meta.is_dir())
                })
                .collect();
            entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            entries
        });
    });

    let vfs = LocalFs;
    c.bench_function("list_10k_local_vfs_read_dir_sort", |b| {
        b.iter(|| {
            let mut entries: Vec<_> = vfs
                .read_dir(black_box(dir.path()))
                .unwrap()
                .map(|e| e.unwrap().name)
                .collect();
            entries.sort_unstable();
            entries
        });
    });
}

criterion_group!(benches, list_10k);
criterion_main!(benches);
