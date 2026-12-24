use std::hint::black_box;
use std::io::Cursor;

use clifexp_render::image_decode::decode_bytes;
use criterion::{Criterion, criterion_group, criterion_main};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};

fn jpeg_24mp() -> Vec<u8> {
    let image = RgbImage::from_fn(6000, 4000, |x, y| {
        let noise = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) % 32;
        Rgb([
            u8::try_from((x / 24 + noise) % 256).unwrap_or(0),
            u8::try_from((y / 16 + noise) % 256).unwrap_or(0),
            u8::try_from(((x + y) / 40) % 256).unwrap_or(0),
        ])
    });
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(image)
        .write_to(&mut out, ImageFormat::Jpeg)
        .expect("encode fixture");
    out.into_inner()
}

fn decode_24mp_jpeg_to_1600x900(c: &mut Criterion) {
    let bytes = jpeg_24mp();
    let mut group = c.benchmark_group("image_decode");
    group.sample_size(10);
    group.bench_function("jpeg_24mp_to_1600x900", |b| {
        b.iter(|| decode_bytes(black_box(&bytes), (1600, 900)).expect("decode"));
    });
    group.finish();
}

criterion_group!(benches, decode_24mp_jpeg_to_1600x900);
criterion_main!(benches);
