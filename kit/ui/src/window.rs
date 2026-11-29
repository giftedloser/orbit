//! The size the family's windows first open at.

use gpui::{px, size, App, Bounds, Pixels, Size};

/// Width and height, in points, until a window's own size is remembered.
pub const DEFAULT_SIZE: (f32, f32) = (1240., 800.);

/// Kept inside a display this big, with the desktop showing round it.
fn fit(want: (f32, f32), display: (f32, f32)) -> (f32, f32) {
    (want.0.min(display.0 * 0.92), want.1.min(display.1 * 0.88))
}

/// A first window: the family's size, centred on the main display.
pub fn default_bounds(cx: &App) -> Bounds<Pixels> {
    let (w, h) = cx
        .primary_display()
        .map(|d| d.bounds().size)
        .map(|s: Size<Pixels>| fit(DEFAULT_SIZE, (f32::from(s.width), f32::from(s.height))))
        .unwrap_or(DEFAULT_SIZE);
    Bounds::centered(None, size(px(w), px(h)), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_small_displays_and_leaves_large_ones_alone() {
        assert_eq!(fit(DEFAULT_SIZE, (1920., 1080.)), DEFAULT_SIZE);
        let (w, h) = fit(DEFAULT_SIZE, (1280., 720.));
        assert!(w < 1280. && h < 720.);
    }
}
