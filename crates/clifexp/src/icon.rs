use std::sync::Arc;

use egui::IconData;

const WINDOW_ICON_PNG: &[u8] = include_bytes!("../assets/icon/png/clifexp-256.png");

#[must_use]
pub fn window_icon() -> Option<Arc<IconData>> {
    eframe::icon_data::from_png_bytes(WINDOW_ICON_PNG)
        .ok()
        .map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_window_icon_decodes_to_rgba() {
        let icon = window_icon().unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert_eq!(icon.rgba[3], 0);
        let center = (128 * 256 + 128) * 4;
        assert_eq!(icon.rgba[center + 3], 255);
    }
}
