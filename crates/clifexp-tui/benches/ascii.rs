use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Arc;

use clifexp_core::image::DecodedImage;
use clifexp_core::state::{AppState, ImageModalState, Overlay};
use clifexp_tui::ascii::AsciiArt;
use clifexp_tui::image::{ImageSupport, ImageView, Protocol, Source};
use clifexp_tui::term_caps::ColorDepth;
use clifexp_tui::ui;
use criterion::{Criterion, criterion_group, criterion_main};
use image::{Rgba, RgbaImage};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};

fn pattern(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let r = u8::try_from(x * 255 / width).unwrap_or(u8::MAX);
        let g = u8::try_from(y * 255 / height).unwrap_or(u8::MAX);
        let b = u8::try_from((x + y) % 256).unwrap_or(u8::MAX);
        Rgba([r, g, b, 255])
    })
}

fn bench_ascii_frame(c: &mut Criterion) {
    let image = pattern(200, 120);
    let area = Rect::new(0, 0, 200, 60);
    for (name, depth) in [
        ("ascii_frame_200x60_truecolor", ColorDepth::TrueColor),
        ("ascii_frame_200x60_256", ColorDepth::Indexed256),
        ("ascii_frame_200x60_16", ColorDepth::Ansi16),
    ] {
        c.bench_function(name, |b| {
            let mut buf = Buffer::empty(area);
            b.iter(|| {
                let art = AsciiArt::new(black_box(&image), depth, Size::new(200, 60));
                art.render(area, &mut buf);
                black_box(&buf);
            });
        });
    }
}

fn bench_fullscreen_modal(c: &mut Criterion) {
    let image = pattern(198, 116);
    let mut state = AppState::new(PathBuf::from("/bench"));
    state.config.ascii = true;
    let mut modal = ImageModalState::new(vec![PathBuf::from("/bench/a.png")], 0);
    modal.fullscreen = true;
    modal.decoded = Some(Arc::new(DecodedImage {
        width: image.width(),
        height: image.height(),
        source_width: image.width(),
        source_height: image.height(),
        rgba: image.into_raw(),
    }));
    state.overlay = Overlay::Image(modal);
    let mut images = ImageView::new(ImageSupport {
        protocol: Protocol::Ascii,
        source: Source::AsciiAuto,
        picker: None,
        query_time: None,
        warning: None,
    });
    images.color = ColorDepth::Indexed256;
    let mut terminal = Terminal::new(TestBackend::new(200, 60)).expect("terminal");
    c.bench_function("ascii_fullscreen_modal_draw_200x60", |b| {
        b.iter(|| {
            let _ = terminal
                .draw(|frame| ui::draw(black_box(&state), frame, &mut images))
                .expect("draw");
        });
    });
}

criterion_group!(benches, bench_ascii_frame, bench_fullscreen_modal);
criterion_main!(benches);
