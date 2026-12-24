use image::RgbaImage;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect, Size};
use ratatui::style::Color;

use crate::term_caps::ColorDepth;

pub const RAMP: &[u8; 10] = b" .:-=+*#%@";

const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

const ANSI16: [(Color, [u8; 3]); 15] = [
    (Color::Red, [205, 0, 0]),
    (Color::Green, [0, 205, 0]),
    (Color::Yellow, [205, 205, 0]),
    (Color::Blue, [0, 0, 238]),
    (Color::Magenta, [205, 0, 205]),
    (Color::Cyan, [0, 205, 205]),
    (Color::Gray, [229, 229, 229]),
    (Color::DarkGray, [127, 127, 127]),
    (Color::LightRed, [255, 0, 0]),
    (Color::LightGreen, [0, 255, 0]),
    (Color::LightYellow, [255, 255, 0]),
    (Color::LightBlue, [92, 92, 255]),
    (Color::LightMagenta, [255, 0, 255]),
    (Color::LightCyan, [0, 255, 255]),
    (Color::White, [255, 255, 255]),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsciiArt {
    size: Size,
    cells: Vec<(char, Option<Color>)>,
}

impl AsciiArt {
    #[must_use]
    pub fn new(image: &RgbaImage, depth: ColorDepth, max: Size) -> Self {
        let columns = image.width().min(u32::from(max.width));
        let rows = image.height().div_ceil(2).min(u32::from(max.height));
        let size = Size::new(to_u16(columns), to_u16(rows));
        let mut cells = Vec::with_capacity(usize::from(size.width) * usize::from(size.height));
        for row in 0..rows {
            let top = row * 2;
            let bottom = (top + 1).min(image.height() - 1);
            for column in 0..columns {
                let rgb = average(image.get_pixel(column, top).0, image.get_pixel(column, bottom).0);
                cells.push(cell(rgb, depth));
            }
        }
        Self { size, cells }
    }

    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer) {
        let width = usize::from(self.size.width);
        if width == 0 {
            return;
        }
        for (index, (ch, color)) in self.cells.iter().enumerate() {
            let column = to_u16_usize(index % width);
            let row = to_u16_usize(index / width);
            if column >= area.width || row >= area.height {
                continue;
            }
            if let Some(target) = buf.cell_mut(Position::new(area.x + column, area.y + row)) {
                let _ = target.set_char(*ch);
                if let Some(color) = color {
                    let _ = target.set_fg(*color);
                }
            }
        }
    }
}

fn to_u16(value: u32) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

fn to_u16_usize(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

fn to_u8(value: u32) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

fn average(top: [u8; 4], bottom: [u8; 4]) -> [u8; 3] {
    let channel = |index: usize| {
        let a = u32::from(top[index]) * u32::from(top[3]);
        let b = u32::from(bottom[index]) * u32::from(bottom[3]);
        to_u8((a + b) / (2 * 255))
    };
    [channel(0), channel(1), channel(2)]
}

#[must_use]
pub fn luminance([r, g, b]: [u8; 3]) -> u8 {
    to_u8((54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b)) >> 8)
}

#[must_use]
pub fn ramp_char(luma: u8) -> char {
    char::from(RAMP[usize::from(luma) * RAMP.len() / 256])
}

fn cell(rgb: [u8; 3], depth: ColorDepth) -> (char, Option<Color>) {
    let ch = ramp_char(luminance(rgb));
    if ch == ' ' {
        return (ch, None);
    }
    (ch, quantize(rgb, depth))
}

#[must_use]
pub fn quantize(rgb: [u8; 3], depth: ColorDepth) -> Option<Color> {
    match depth {
        ColorDepth::TrueColor => Some(Color::Rgb(rgb[0], rgb[1], rgb[2])),
        ColorDepth::Indexed256 => Some(Color::Indexed(indexed256(rgb))),
        ColorDepth::Ansi16 => Some(ansi16(rgb)),
        ColorDepth::Mono => None,
    }
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(y)).pow(2))
        .sum()
}

fn nearest_level(value: u8) -> usize {
    CUBE_LEVELS
        .iter()
        .enumerate()
        .min_by_key(|(_, level)| level.abs_diff(value))
        .map_or(0, |(index, _)| index)
}

fn indexed256(rgb: [u8; 3]) -> u8 {
    let [r, g, b] = rgb.map(nearest_level);
    let cube = [CUBE_LEVELS[r], CUBE_LEVELS[g], CUBE_LEVELS[b]];
    let cube_index = to_u8(u32::try_from(16 + 36 * r + 6 * g + b).unwrap_or(u32::MAX));
    let mean = (u32::from(rgb[0]) + u32::from(rgb[1]) + u32::from(rgb[2])) / 3;
    let step = (mean.saturating_sub(3) / 10).min(23);
    let gray_value = to_u8(8 + step * 10);
    if distance(rgb, [gray_value; 3]) < distance(rgb, cube) {
        to_u8(232 + step)
    } else {
        cube_index
    }
}

fn ansi16(rgb: [u8; 3]) -> Color {
    ANSI16
        .iter()
        .min_by_key(|(_, value)| distance(rgb, *value))
        .map_or(Color::Gray, |(color, _)| *color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)))
    }

    #[test]
    fn ramp_spans_dark_to_bright() {
        assert_eq!(ramp_char(0), ' ');
        assert_eq!(ramp_char(255), '@');
        assert_eq!(ramp_char(luminance([128, 128, 128])), '+');
        let chars: Vec<char> = (0..=255u8).map(ramp_char).collect();
        assert!(
            chars
                .windows(2)
                .all(|pair| RAMP.iter().position(|&c| char::from(c) == pair[0])
                    <= RAMP.iter().position(|&c| char::from(c) == pair[1]))
        );
    }

    #[test]
    fn two_pixel_rows_make_one_cell_row() {
        let art = AsciiArt::new(
            &image(4, 5, |_, _| [255, 255, 255, 255]),
            ColorDepth::Mono,
            Size::new(80, 24),
        );
        assert_eq!(art.size(), Size::new(4, 3));
        let clipped = AsciiArt::new(
            &image(100, 100, |_, _| [0, 0, 0, 255]),
            ColorDepth::Mono,
            Size::new(10, 5),
        );
        assert_eq!(clipped.size(), Size::new(10, 5));
    }

    #[test]
    fn transparent_pixels_count_as_dark() {
        let art = AsciiArt::new(
            &image(1, 2, |_, _| [255, 255, 255, 0]),
            ColorDepth::TrueColor,
            Size::new(1, 1),
        );
        assert_eq!(art.cells, vec![(' ', None)]);
        let half = AsciiArt::new(
            &image(1, 2, |_, y| {
                if y == 0 {
                    [255, 255, 255, 255]
                } else {
                    [0, 0, 0, 0]
                }
            }),
            ColorDepth::TrueColor,
            Size::new(1, 1),
        );
        assert_eq!(half.cells, vec![('=', Some(Color::Rgb(127, 127, 127)))]);
    }

    #[test]
    fn colors_are_quantized_per_depth() {
        let red = [200, 10, 10];
        assert_eq!(
            quantize(red, ColorDepth::TrueColor),
            Some(Color::Rgb(200, 10, 10))
        );
        assert_eq!(quantize(red, ColorDepth::Indexed256), Some(Color::Indexed(160)));
        assert_eq!(quantize(red, ColorDepth::Ansi16), Some(Color::Red));
        assert_eq!(quantize(red, ColorDepth::Mono), None);
        assert_eq!(
            quantize([128, 128, 128], ColorDepth::Indexed256),
            Some(Color::Indexed(244))
        );
        assert_eq!(
            quantize([255, 255, 255], ColorDepth::Indexed256),
            Some(Color::Indexed(231))
        );
        assert_eq!(quantize([20, 20, 20], ColorDepth::Ansi16), Some(Color::DarkGray));
        assert_eq!(
            quantize([90, 90, 250], ColorDepth::Ansi16),
            Some(Color::LightBlue)
        );
    }

    #[test]
    fn render_writes_cells_inside_the_area_only() {
        let art = AsciiArt::new(
            &image(4, 4, |_, _| [255, 255, 255, 255]),
            ColorDepth::Ansi16,
            Size::new(4, 2),
        );
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 3));
        art.render(Rect::new(1, 1, 3, 1), &mut buf);
        let lines: Vec<String> = (0..3)
            .map(|y| (0..6).map(|x| buf[(x, y)].symbol().to_owned()).collect())
            .collect();
        assert_eq!(lines, ["      ", " @@@  ", "      "]);
        assert_eq!(buf[(1, 1)].fg, Color::White);
    }
}
