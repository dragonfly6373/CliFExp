use std::sync::Arc;
use std::time::{Duration, Instant};

use clifexp_render::pdf::ENCRYPTED;
use clifexp_render::pdf_raster::{HayroRaster, PageRenderResult, PageRotation, PdfRaster};

const FIXTURES: &[&str] = &[
    "text-heavy",
    "multi-column",
    "cjk",
    "scanned",
    "encrypted",
    "broken-xref",
    "large",
    "form",
    "ligatures",
    "rotated",
];

fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let value = rest.split_whitespace().next()?;
            return value.parse::<u64>().ok();
        }
    }
    None
}

fn median_ms(samples: &mut [f64]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(f64::total_cmp);
    let mid = samples.len() / 2;
    if samples.len().is_multiple_of(2) {
        f64::midpoint(samples[mid - 1], samples[mid])
    } else {
        samples[mid]
    }
}

fn duration_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn is_blank_white(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .all(|px| *px == [255, 255, 255, 255])
}

fn measure_scale(scale: f32) -> (usize, bool, Vec<f64>, Vec<f64>) {
    let raster = HayroRaster::default();
    let mut unencrypted_failures = 0usize;
    let mut encrypted_ok = false;
    let mut first_render_times = Vec::new();
    let mut first_total_times = Vec::new();

    println!("\n=== Scale {scale}x ===");
    println!(
        "| Fixture | Pages | Failures | Open (ms) | First page (ms) | First+Open (ms) | Median page (ms) | Total (ms) | Page 1 px | Content | Peak RSS (MiB) | Notes |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---|---|---:|---|");

    for &name in FIXTURES {
        let path = format!("{}/tests/fixtures/pdf/{name}.pdf", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("read {path}: {err}"));
        let open_start = Instant::now();
        let opened = raster.open(Arc::new(bytes));
        let open_ms = duration_ms(open_start.elapsed());

        let mut doc = match opened {
            Ok(doc) => doc,
            Err(err) => {
                let rss = peak_rss_kib().map_or(0.0, |kib| kib as f64 / 1024.0);
                if name == "encrypted" {
                    encrypted_ok = err == ENCRYPTED;
                } else {
                    unencrypted_failures += 1;
                }
                println!(
                    "| `{name}.pdf` | 0 | open error | {open_ms:.2} | - | - | - | {open_ms:.2} | - | - | {rss:.1} | {err} |"
                );
                continue;
            }
        };

        let count = doc.page_count();
        let mut page_times = Vec::with_capacity(count);
        let mut failed_pages = 0usize;
        let mut first_dims = String::from("-");
        let mut first_blank = String::from("-");
        let mut failure_note = String::new();
        let total_start = Instant::now();

        for index in 0..count {
            let page_start = Instant::now();
            let result = doc.render(index, scale, PageRotation::Deg0);
            let elapsed = duration_ms(page_start.elapsed());
            page_times.push(elapsed);
            match result {
                PageRenderResult::Rendered(rendered) => {
                    if index == 0 {
                        first_dims = format!("{}x{}", rendered.width, rendered.height);
                        first_blank = if is_blank_white(&rendered.rgba) {
                            "blank".to_owned()
                        } else {
                            "non-blank".to_owned()
                        };
                    }
                }
                PageRenderResult::Placeholder(placeholder) => {
                    failed_pages += 1;
                    if failure_note.is_empty() {
                        failure_note = format!("p{}: {}", index + 1, placeholder.reason);
                    }
                }
            }
        }

        let total_ms = open_ms + duration_ms(total_start.elapsed());
        let first_ms = page_times.first().copied().unwrap_or(0.0);
        let first_total_ms = open_ms + first_ms;
        let med_ms = median_ms(&mut page_times);
        let rss = peak_rss_kib().map_or(0.0, |kib| kib as f64 / 1024.0);

        if name != "encrypted" {
            if failed_pages > 0 || count == 0 {
                unencrypted_failures += 1;
            } else {
                first_render_times.push(first_ms);
                first_total_times.push(first_total_ms);
            }
        }

        let note = if failure_note.is_empty() {
            "ok".to_owned()
        } else {
            failure_note
        };
        println!(
            "| `{name}.pdf` | {count} | {failed_pages} | {open_ms:.2} | {first_ms:.2} | {first_total_ms:.2} | {med_ms:.2} | {total_ms:.2} | {first_dims} | {first_blank} | {rss:.1} | {note} |"
        );
    }

    (
        unencrypted_failures,
        encrypted_ok,
        first_render_times,
        first_total_times,
    )
}

fn main() {
    let (fail_1x, enc_1x, mut first_1x, mut first_total_1x) = measure_scale(1.0);
    let (fail_2x, enc_2x, mut first_2x, mut first_total_2x) = measure_scale(2.0);

    let med_first_1x = median_ms(&mut first_1x);
    let med_first_total_1x = median_ms(&mut first_total_1x);
    let med_first_2x = median_ms(&mut first_2x);
    let med_first_total_2x = median_ms(&mut first_total_2x);
    let peak_mib = peak_rss_kib().map_or(0.0, |kib| kib as f64 / 1024.0);

    let gate_pass = fail_1x <= 2 && enc_1x && med_first_total_1x < 500.0;

    println!("\n=== ADR 0027 Gate Summary ===");
    println!("1x unencrypted fixture failures: {fail_1x} / 9 (limit <= 2)");
    println!("2x unencrypted fixture failures: {fail_2x} / 9");
    println!("encrypted.pdf keeps v1.0 error: 1x={enc_1x}, 2x={enc_2x}");
    println!(
        "1x median first page: {med_first_1x:.2} ms render-only, {med_first_total_1x:.2} ms open+render (limit < 500 ms)"
    );
    println!(
        "2x median first page: {med_first_2x:.2} ms render-only, {med_first_total_2x:.2} ms open+render"
    );
    println!("Peak RSS (VmHWM): {peak_mib:.1} MiB");
    println!("Gate verdict: {}", if gate_pass { "PASS" } else { "FAIL" });
}
