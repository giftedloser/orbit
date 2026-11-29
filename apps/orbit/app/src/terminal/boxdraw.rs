//! Procedural box-drawing, block and Powerline glyphs.
//!
//! Fonts draw these with gaps whenever line-height > 1.0, which breaks every
//! TUI border. Drawing them as geometry makes borders connect perfectly at
//! any font size or line height.

use gpui::{point, px, size, Bounds, Hsla, PathBuilder, Pixels, Window};

/// Arms for U+2500..=U+257F: [up, right, down, left]; 0 none, 1 light,
/// 2 heavy, 3 double, 9 = not a simple line glyph (dashes / diagonals).
const ARMS: &str = "\
0101020210102020999999999999999999999999\
9999999901100210012002200011001200210022\
1100120021002200100110022001200211101210\
2110112021202210122022201011101220111021\
2021201210222022011101120211021201210122\
0221022211011102120112022101210222012202\
1111111212111212211111212121211222111122\
1221221212222122222122229999999999999999\
0303303003100130033000130031003313003100\
3300100330013003131031303330101330313033\
0313013103331303310133031313313133330110\
0011100111009999999999990001100001000010\
00022000020000200201102001022010";

fn arms(c: char) -> Option<[u8; 4]> {
    let i = (c as u32).checked_sub(0x2500)? as usize;
    if i > 0x7f {
        return None;
    }
    let s = &ARMS.as_bytes()[i * 4..i * 4 + 4];
    let a = [s[0] - b'0', s[1] - b'0', s[2] - b'0', s[3] - b'0'];
    if a.contains(&9) {
        None
    } else {
        Some(a)
    }
}

/// Prints the Orbit mark, in any program, with no font installed:
/// `printf '\U10C0DE'`. Plane 16 is private use, and the rest is a pun.
pub const MARK: char = '\u{10C0DE}';

/// The mark, Saturn, drawn across its own cell and the one after it (the
/// space that follows an icon), so it's as big as the title bar's. The same
/// vector as `Icon::Mark`, so it stays sharp at any size.
pub fn paint_mark(b: Bounds<Pixels>, color: Hsla, window: &mut Window, cx: &gpui::App) {
    let (w, h) = (f32::from(b.size.width) * 2.0, f32::from(b.size.height));
    let side = w.min(h);
    let origin = point(
        b.origin.x + px((w - side) / 2.0),
        b.origin.y + px((h - side) / 2.0),
    );
    let _ = window.paint_svg(
        Bounds::new(origin, size(px(side), px(side))),
        crate::ui::icons::Icon::Mark.path().into(),
        gpui::TransformationMatrix::unit(),
        color,
        cx,
    );
}

pub fn is_custom(c: char) -> bool {
    c == MARK
        || braille_dots(c).is_some()
        || sextant_cells(c).is_some()
        || (matches!(c as u32, 0x2500..=0x259f | 0xe0b0..=0xe0b3 | 0xe0b4 | 0xe0b6)
            && (arms(c).is_some() || !matches!(c as u32, 0x2571..=0x2573)))
}

/// Which dots of a Braille cell are raised, as a bitmask over (col, row):
/// bit `row * 2 + col`, rows 0-3 from the top.
fn braille_dots(c: char) -> Option<u8> {
    let v = (c as u32).checked_sub(0x2800).filter(|v| *v <= 0xff)? as u8;
    // Unicode numbers the dots down each column, with the bottom row last.
    const POS: [(u8, u8); 8] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (1, 0),
        (1, 1),
        (1, 2),
        (0, 3),
        (1, 3),
    ];
    let mut out = 0u8;
    for (bit, (col, row)) in POS.iter().enumerate() {
        if v & (1 << bit) != 0 {
            out |= 1 << (row * 2 + col);
        }
    }
    Some(out)
}

/// Filled cells of a sextant, bit `row * 2 + col`. Unicode skips the two
/// patterns that already exist as half blocks.
fn sextant_cells(c: char) -> Option<u8> {
    let i = (c as u32).checked_sub(0x1fb00).filter(|i| *i <= 0x3b)? as u8;
    let mut v = i + 1;
    if v >= 21 {
        v += 1;
    }
    if v >= 42 {
        v += 1;
    }
    Some(v)
}

/// Paint `c` into the cell `b` with colour `fg`. Returns false when the glyph
/// is not handled (caller should fall back to the font).
pub fn paint(c: char, b: Bounds<Pixels>, fg: Hsla, font_size: f32, window: &mut Window) -> bool {
    let cp = c as u32;
    let x0 = b.origin.x;
    let y0 = b.origin.y;
    let w = b.size.width;
    let h = b.size.height;
    let rect = |window: &mut Window, x: Pixels, y: Pixels, ww: Pixels, hh: Pixels, color: Hsla| {
        if ww > px(0.) && hh > px(0.) {
            window.paint_quad(gpui::fill(Bounds::new(point(x, y), size(ww, hh)), color));
        }
    };
    let light = px((font_size / 13.0).round().max(1.0));
    let heavy = light * 2.0;

    // Braille: spinners and graphs read best as round dots on a true grid.
    if let Some(dots) = braille_dots(c) {
        let (cw, rh) = (f32::from(w) / 2.0, f32::from(h) / 4.0);
        let d = (cw.min(rh) * 0.72).round().max(1.0);
        for row in 0..4u8 {
            for col in 0..2u8 {
                if dots & (1 << (row * 2 + col)) != 0 {
                    let x = (f32::from(x0) + cw * (col as f32 + 0.5) - d / 2.0).round();
                    let y = (f32::from(y0) + rh * (row as f32 + 0.5) - d / 2.0).round();
                    window.paint_quad(
                        gpui::fill(Bounds::new(point(px(x), px(y)), size(px(d), px(d))), fg)
                            .corner_radii(px(d / 2.0)),
                    );
                }
            }
        }
        return true;
    }

    // Sextants: edges on whole pixels, so neighbours join without seams.
    if let Some(cells) = sextant_cells(c) {
        let xs = [
            f32::from(x0),
            (f32::from(x0) + f32::from(w) / 2.0).round(),
            f32::from(x0 + w),
        ];
        let ys = [
            f32::from(y0),
            (f32::from(y0) + f32::from(h) / 3.0).round(),
            (f32::from(y0) + f32::from(h) * 2.0 / 3.0).round(),
            f32::from(y0 + h),
        ];
        for row in 0..3usize {
            for col in 0..2usize {
                if cells & (1 << (row * 2 + col)) != 0 {
                    rect(
                        window,
                        px(xs[col]),
                        px(ys[row]),
                        px(xs[col + 1] - xs[col]),
                        px(ys[row + 1] - ys[row]),
                        fg,
                    );
                }
            }
        }
        return true;
    }

    // Lines, corners, tees, crosses.
    if let Some(a) = arms(c) {
        // Snap the centre to whole pixels so 1px lines stay crisp.
        let cx = (x0 + w / 2.0).floor();
        let cy = (y0 + h / 2.0).floor();
        let rounded = matches!(cp, 0x256d..=0x2570);
        if rounded {
            let t = light;
            let r = (w.min(h) / 2.0).min(px(8.0));
            let mut p = PathBuilder::stroke(t);
            let (sx, sy, ex, ey, cxp, cyp) = match cp {
                0x256d => (cx, y0 + h, x0 + w, cy, cx, cy), // ╭ down→right
                0x256e => (cx, y0 + h, x0, cy, cx, cy),     // ╮ down→left
                0x256f => (cx, y0, x0, cy, cx, cy),         // ╯ up→left
                _ => (cx, y0, x0 + w, cy, cx, cy),          // ╰ up→right
            };
            let _ = r;
            p.move_to(point(sx + t / 2.0, sy));
            p.line_to(point(
                cxp + t / 2.0,
                if sy > cyp { cyp + r } else { cyp - r },
            ));
            p.curve_to(
                point(if ex > cxp { cxp + r } else { cxp - r }, cyp + t / 2.0),
                point(cxp + t / 2.0, cyp + t / 2.0),
            );
            p.line_to(point(ex, ey + t / 2.0));
            if let Ok(path) = p.build() {
                window.paint_path(path, fg);
            }
            return true;
        }
        let thick = |v: u8| if v == 2 { heavy } else { light };
        let [up, right, down, left] = a;
        let g = light; // half-gap between the two strokes of a double line
                       // Stroke positions for double lines.
        let (vx_l, vx_r) = (cx - g - light, cx + g); // left / right vertical strokes
        let (hy_t, hy_b) = (cy - g - light, cy + g); // top / bottom horizontal strokes
        let dbl = |v: u8| v == 3;

        // Vertical arms
        if up != 0 {
            if dbl(up) {
                // Each stroke stops at the near stroke of a double side arm,
                // otherwise runs to the far stroke (outer corner).
                let end_l = if dbl(left) {
                    hy_t + light
                } else {
                    hy_b + light
                };
                let end_r = if dbl(right) {
                    hy_t + light
                } else {
                    hy_b + light
                };
                rect(window, vx_l, y0, light, end_l - y0, fg);
                rect(window, vx_r, y0, light, end_r - y0, fg);
            } else {
                let t = thick(up);
                rect(window, cx - (t / 2.0).floor(), y0, t, cy + light - y0, fg);
            }
        }
        if down != 0 {
            if dbl(down) {
                let start_l = if dbl(left) { hy_b } else { hy_t };
                let start_r = if dbl(right) { hy_b } else { hy_t };
                rect(window, vx_l, start_l, light, y0 + h - start_l, fg);
                rect(window, vx_r, start_r, light, y0 + h - start_r, fg);
            } else {
                let t = thick(down);
                rect(window, cx - (t / 2.0).floor(), cy, t, y0 + h - cy, fg);
            }
        }
        // Horizontal arms
        if left != 0 {
            if dbl(left) {
                let end_t = if dbl(up) { vx_l + light } else { vx_r + light };
                let end_b = if dbl(down) {
                    vx_l + light
                } else {
                    vx_r + light
                };
                rect(window, x0, hy_t, end_t - x0, light, fg);
                rect(window, x0, hy_b, end_b - x0, light, fg);
            } else {
                let t = thick(left);
                rect(window, x0, cy - (t / 2.0).floor(), cx + light - x0, t, fg);
            }
        }
        if right != 0 {
            if dbl(right) {
                let start_t = if dbl(up) { vx_r } else { vx_l };
                let start_b = if dbl(down) { vx_r } else { vx_l };
                rect(window, start_t, hy_t, x0 + w - start_t, light, fg);
                rect(window, start_b, hy_b, x0 + w - start_b, light, fg);
            } else {
                let t = thick(right);
                rect(window, cx, cy - (t / 2.0).floor(), x0 + w - cx, t, fg);
            }
        }
        return true;
    }

    match cp {
        // Dashed lines ┄┅┆┇┈┉┊┋ ╌╍╎╏
        0x2504..=0x250b | 0x254c..=0x254f => {
            let (horizontal, heavy_line, dashes) = match cp {
                0x2504 => (true, false, 3),
                0x2505 => (true, true, 3),
                0x2506 => (false, false, 3),
                0x2507 => (false, true, 3),
                0x2508 => (true, false, 4),
                0x2509 => (true, true, 4),
                0x250a => (false, false, 4),
                0x250b => (false, true, 4),
                0x254c => (true, false, 2),
                0x254d => (true, true, 2),
                0x254e => (false, false, 2),
                _ => (false, true, 2),
            };
            let t = if heavy_line { heavy } else { light };
            let cx = (x0 + w / 2.0).floor();
            let cy = (y0 + h / 2.0).floor();
            let len = if horizontal { w } else { h };
            let seg = len / dashes as f32;
            for i in 0..dashes {
                let start = seg * i as f32;
                let dash = seg * 0.6;
                if horizontal {
                    rect(window, x0 + start, cy - (t / 2.0).floor(), dash, t, fg);
                } else {
                    rect(window, cx - (t / 2.0).floor(), y0 + start, t, dash, fg);
                }
            }
            true
        }
        // ▀ upper half, ▔ upper eighth
        0x2580 => {
            rect(window, x0, y0, w, (h / 2.0).round(), fg);
            true
        }
        0x2594 => {
            rect(window, x0, y0, w, (h / 8.0).round().max(px(1.)), fg);
            true
        }
        // ▁..█ lower eighths
        0x2581..=0x2588 => {
            let n = (cp - 0x2580) as f32;
            let hh = (h * n / 8.0).round();
            rect(window, x0, y0 + h - hh, w, hh, fg);
            true
        }
        // ▉..▏ left eighths (7/8 .. 1/8)
        0x2589..=0x258f => {
            let n = (0x2590 - cp) as f32;
            rect(window, x0, y0, (w * n / 8.0).round(), h, fg);
            true
        }
        0x2590 => {
            let ww = (w / 2.0).round();
            rect(window, x0 + w - ww, y0, ww, h, fg);
            true
        }
        0x2595 => {
            let ww = (w / 8.0).round().max(px(1.));
            rect(window, x0 + w - ww, y0, ww, h, fg);
            true
        }
        // ░▒▓ shades
        0x2591..=0x2593 => {
            let alpha = match cp {
                0x2591 => 0.25,
                0x2592 => 0.5,
                _ => 0.75,
            };
            let mut c = fg;
            c.a *= alpha;
            rect(window, x0, y0, w, h, c);
            true
        }
        // Quadrants ▖▗▘▙▚▛▜▝▞▟
        0x2596..=0x259f => {
            // bits: UL, UR, LL, LR
            let q: u8 = match cp {
                0x2596 => 0b0010,
                0x2597 => 0b0001,
                0x2598 => 0b1000,
                0x2599 => 0b1011,
                0x259a => 0b1001,
                0x259b => 0b1110,
                0x259c => 0b1101,
                0x259d => 0b0100,
                0x259e => 0b0110,
                _ => 0b0111,
            };
            let hw = (w / 2.0).round();
            let hh = (h / 2.0).round();
            if q & 0b1000 != 0 {
                rect(window, x0, y0, hw, hh, fg);
            }
            if q & 0b0100 != 0 {
                rect(window, x0 + hw, y0, w - hw, hh, fg);
            }
            if q & 0b0010 != 0 {
                rect(window, x0, y0 + hh, hw, h - hh, fg);
            }
            if q & 0b0001 != 0 {
                rect(window, x0 + hw, y0 + hh, w - hw, h - hh, fg);
            }
            true
        }
        // Powerline: solid / thin arrows and half circles
        0xe0b0 | 0xe0b2 => {
            let mut p = PathBuilder::fill();
            if cp == 0xe0b0 {
                p.add_polygon(
                    &[
                        point(x0, y0),
                        point(x0 + w, y0 + h / 2.0),
                        point(x0, y0 + h),
                    ],
                    true,
                );
            } else {
                p.add_polygon(
                    &[
                        point(x0 + w, y0),
                        point(x0, y0 + h / 2.0),
                        point(x0 + w, y0 + h),
                    ],
                    true,
                );
            }
            if let Ok(path) = p.build() {
                window.paint_path(path, fg);
            }
            true
        }
        0xe0b1 | 0xe0b3 => {
            let mut p = PathBuilder::stroke(light);
            if cp == 0xe0b1 {
                p.move_to(point(x0, y0));
                p.line_to(point(x0 + w - light, y0 + h / 2.0));
                p.line_to(point(x0, y0 + h));
            } else {
                p.move_to(point(x0 + w, y0));
                p.line_to(point(x0 + light, y0 + h / 2.0));
                p.line_to(point(x0 + w, y0 + h));
            }
            if let Ok(path) = p.build() {
                window.paint_path(path, fg);
            }
            true
        }
        0xe0b4 | 0xe0b6 => {
            let mut p = PathBuilder::fill();
            let k = 0.5523; // circle approximation constant
            if cp == 0xe0b4 {
                p.move_to(point(x0, y0));
                p.cubic_bezier_to(
                    point(x0 + w, y0 + h / 2.0),
                    point(x0 + w * k * 1.8, y0),
                    point(x0 + w, y0 + h / 2.0 * (1.0 - k)),
                );
                p.cubic_bezier_to(
                    point(x0, y0 + h),
                    point(x0 + w, y0 + h / 2.0 * (1.0 + k)),
                    point(x0 + w * k * 1.8, y0 + h),
                );
            } else {
                p.move_to(point(x0 + w, y0));
                p.cubic_bezier_to(
                    point(x0, y0 + h / 2.0),
                    point(x0 + w - w * k * 1.8, y0),
                    point(x0, y0 + h / 2.0 * (1.0 - k)),
                );
                p.cubic_bezier_to(
                    point(x0 + w, y0 + h),
                    point(x0, y0 + h / 2.0 * (1.0 + k)),
                    point(x0 + w - w * k * 1.8, y0 + h),
                );
            }
            p.close();
            if let Ok(path) = p.build() {
                window.paint_path(path, fg);
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn braille_maps_dots_to_the_grid() {
        assert_eq!(braille_dots('\u{2800}'), Some(0));
        assert_eq!(braille_dots('⠁'), Some(0b0000_0001), "dot 1: top left");
        assert_eq!(braille_dots('⠈'), Some(0b0000_0010), "dot 4: top right");
        assert_eq!(braille_dots('⡀'), Some(0b0100_0000), "dot 7: bottom left");
        assert_eq!(braille_dots('⢀'), Some(0b1000_0000), "dot 8: bottom right");
        assert_eq!(braille_dots('⣿'), Some(0xff));
        assert_eq!(braille_dots('a'), None);
    }

    #[test]
    fn sextants_skip_the_half_blocks() {
        assert_eq!(sextant_cells('\u{1fb00}'), Some(1));
        // 20, then 22: 21 is the left half block.
        assert_eq!(sextant_cells('\u{1fb13}'), Some(20));
        assert_eq!(sextant_cells('\u{1fb14}'), Some(22));
        // 62 is the last; 42 (right half) and 63 (full) don't exist.
        assert_eq!(sextant_cells('\u{1fb3b}'), Some(62));
        assert_eq!(sextant_cells('\u{1fb3c}'), None);
        assert!((0x1fb00..=0x1fb3b)
            .filter_map(char::from_u32)
            .filter_map(sextant_cells)
            .all(|v| v != 21 && v != 42));
    }
    #[test]
    fn table_spot_checks() {
        assert_eq!(arms('─'), Some([0, 1, 0, 1]));
        assert_eq!(arms('│'), Some([1, 0, 1, 0]));
        assert_eq!(arms('┌'), Some([0, 1, 1, 0]));
        assert_eq!(arms('┼'), Some([1, 1, 1, 1]));
        assert_eq!(arms('╋'), Some([2, 2, 2, 2]));
        assert_eq!(arms('═'), Some([0, 3, 0, 3]));
        assert_eq!(arms('╔'), Some([0, 3, 3, 0]));
        assert_eq!(arms('╬'), Some([3, 3, 3, 3]));
        assert_eq!(arms('╭'), Some([0, 1, 1, 0]));
        assert_eq!(arms('╰'), Some([1, 1, 0, 0]));
        assert_eq!(arms('╴'), Some([0, 0, 0, 1]));
        assert_eq!(arms('╿'), Some([2, 0, 1, 0]));
        assert_eq!(arms('┄'), None);
        assert_eq!(ARMS.len(), 128 * 4);
    }
}
