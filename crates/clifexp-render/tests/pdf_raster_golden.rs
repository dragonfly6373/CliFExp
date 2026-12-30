use std::fmt::Write as _;
use std::io::Cursor;
use std::sync::Arc;

use clifexp_render::pdf::ENCRYPTED;
use clifexp_render::pdf_raster::{HayroRaster, PageRenderResult, PageRotation, PdfRaster, RenderedPage};
use image::{DynamicImage, ImageFormat, RgbaImage};

const UNENCRYPTED_FIXTURES: &[&str] = &[
    "text-heavy",
    "multi-column",
    "cjk",
    "scanned",
    "broken-xref",
    "large",
    "form",
    "ligatures",
    "rotated",
];

fn load_fixture(name: &str) -> Arc<Vec<u8>> {
    let path = format!("{}/tests/fixtures/pdf/{name}.pdf", env!("CARGO_MANIFEST_DIR"));
    Arc::new(std::fs::read(&path).unwrap_or_else(|err| panic!("{path}: {err}")))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn encode_png(page: &RenderedPage) -> Vec<u8> {
    let img =
        RgbaImage::from_raw(page.width, page.height, page.rgba.clone()).expect("valid RGBA page buffer");
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut out, ImageFormat::Png)
        .expect("encode PNG");
    out.into_inner()
}

fn fingerprint(name: &str, scale: f32) -> String {
    let mut doc = HayroRaster::default()
        .open(load_fixture(name))
        .unwrap_or_else(|err| panic!("{name}: {err}"));
    let page = match doc.render(0, scale, PageRotation::Deg0) {
        PageRenderResult::Rendered(rendered) => rendered,
        PageRenderResult::Placeholder(placeholder) => {
            panic!("{name} page 1 failed: {}", placeholder.reason);
        }
    };
    let png = encode_png(&page);
    let non_white = page
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| **px != [255, 255, 255, 255])
        .count();
    let img = DynamicImage::ImageRgba8(
        RgbaImage::from_raw(page.width, page.height, page.rgba.clone()).expect("valid rgba"),
    );
    let thumb_w = 48u32;
    let thumb_h = ((u64::from(page.height) * u64::from(thumb_w)).div_ceil(u64::from(page.width).max(1) * 2))
        .clamp(1, 48);
    let thumb_h = u32::try_from(thumb_h).unwrap_or(48);
    let small = img.thumbnail_exact(thumb_w, thumb_h).into_luma8();
    let ramp = b" .:-=+*#%@";

    let mut out = String::new();
    let _ = writeln!(out, "fixture: {name}.pdf");
    let _ = writeln!(out, "scale: {scale:.2}");
    let _ = writeln!(out, "pages: {}", doc.page_count());
    let _ = writeln!(out, "dimensions: {}x{}", page.width, page.height);
    let _ = writeln!(out, "non_white_pixels: {non_white}");
    let _ = writeln!(out, "rgba_fnv1a64: {:016x}", fnv1a_64(&page.rgba));
    let _ = writeln!(out, "png_bytes: {}", png.len());
    let _ = writeln!(out, "png_fnv1a64: {:016x}", fnv1a_64(&png));
    let _ = writeln!(out, "thumbnail_{thumb_w}x{thumb_h}:");
    for y in 0..thumb_h {
        for x in 0..thumb_w {
            let luma = small.get_pixel(x, y).0[0];
            let darkness = 255u8.saturating_sub(luma);
            let idx = (usize::from(darkness) * (ramp.len() - 1)) / 255;
            out.push(char::from(ramp[idx]));
        }
        out.push('\n');
    }
    out
}

#[test]
fn golden_text_heavy_page_1_at_1x() {
    insta::assert_snapshot!(fingerprint("text-heavy", 1.0));
}

#[test]
fn golden_cjk_page_1_at_1x() {
    insta::assert_snapshot!(fingerprint("cjk", 1.0));
}

#[test]
fn golden_rotated_page_1_at_1x() {
    insta::assert_snapshot!(fingerprint("rotated", 1.0));
}

#[test]
fn encrypted_fixture_keeps_encrypted_error() {
    let err = HayroRaster::default()
        .open(load_fixture("encrypted"))
        .err()
        .expect("encrypted PDF must fail");
    assert_eq!(err, ENCRYPTED);
}

#[test]
fn unencrypted_corpus_meets_adr_0027_failure_gate() {
    let raster = HayroRaster::default();
    let mut failures = Vec::new();
    for &name in UNENCRYPTED_FIXTURES {
        match raster.open(load_fixture(name)) {
            Ok(mut doc) => {
                if doc.page_count() == 0 {
                    failures.push(format!("{name}: 0 pages"));
                    continue;
                }
                match doc.render(0, 1.0, PageRotation::Deg0) {
                    PageRenderResult::Rendered(rendered) => {
                        assert!(rendered.width > 0 && rendered.height > 0, "{name}");
                        assert!(
                            rendered
                                .rgba
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .any(|px| *px != [255, 255, 255, 255]),
                            "{name} rendered blank"
                        );
                    }
                    PageRenderResult::Placeholder(placeholder) => {
                        failures.push(format!("{name}: {}", placeholder.reason));
                    }
                }
            }
            Err(err) => failures.push(format!("{name}: {err}")),
        }
    }
    assert!(
        failures.len() <= 2,
        "more than 2 unencrypted fixtures failed: {failures:?}"
    );
}
