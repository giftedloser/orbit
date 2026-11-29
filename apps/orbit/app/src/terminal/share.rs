//! A command and its output as an image: a themed card to paste into a
//! chat or a bug report. Drawn in software with the bundled fonts, so it
//! looks the same on every platform and needs no window.

#![allow(clippy::too_many_arguments)] // Drawing primitives take coordinates.

use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use univrs_core::Rgb;

#[derive(Clone, Copy)]
pub struct Glyph {
    pub ch: char,
    pub fg: Rgb,
    pub bold: bool,
}

pub struct Card {
    pub command: String,
    /// Colour of the status mark, and the chip text beside the command.
    pub status: (Rgb, Option<String>),
    pub lines: Vec<Vec<Glyph>>,
    /// Lines left out at the end of a very long output.
    pub more: usize,
    pub fg: Rgb,
    pub dim: Rgb,
    pub accent: Rgb,
    pub terminal: Rgb,
    pub light: bool,
}

/// Longest line and most lines on a card; beyond this it stops being a
/// picture of anything.
pub const MAX_LINES: usize = 80;
pub const MAX_COLS: usize = 140;

const SCALE: f32 = 2.0;

struct Fonts {
    regular: Font,
    bold: Font,
    serif: Font,
    /// For symbols Geist Mono doesn't have.
    sans: Font,
}

fn font(bytes: &[u8]) -> Font {
    Font::from_bytes(bytes, FontSettings::default()).expect("bundled font")
}

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

fn rgb(c: Rgb) -> [f32; 3] {
    [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0]
}

impl Canvas {
    fn blend(&mut self, x: usize, y: usize, c: [f32; 3], a: f32) {
        let p = &mut self.px[y * self.w + x];
        for i in 0..3 {
            p[i] += (c[i] - p[i]) * a;
        }
    }

    /// Distance from a point to a rounded rectangle (negative inside).
    fn rounded(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
        let qx = (px - (x + w / 2.0)).abs() - w / 2.0 + r;
        let qy = (py - (y + h / 2.0)).abs() - h / 2.0 + r;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 3], a: f32) {
        let (x0, x1) = (
            (x - 1.0).max(0.0) as usize,
            ((x + w + 2.0) as usize).min(self.w),
        );
        let (y0, y1) = (
            (y - 1.0).max(0.0) as usize,
            ((y + h + 2.0) as usize).min(self.h),
        );
        for py in y0..y1 {
            for px in x0..x1 {
                let d = Self::rounded(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, c, cov * a);
                }
            }
        }
    }

    /// A soft shadow: darkness falling off with distance from the card.
    fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, a: f32) {
        for py in 0..self.h {
            for px in 0..self.w {
                let d = Self::rounded(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                if d < blur {
                    // Solid inside; the card is painted over it afterwards.
                    let t = (1.0 - d / blur).min(1.0);
                    self.blend(px, py, [0.0; 3], a * t * t);
                }
            }
        }
    }

    /// A round-capped line, for the symbols no bundled font has.
    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: [f32; 3]) {
        let (x0, x1) = (a.0.min(b.0) - width, a.0.max(b.0) + width);
        let (y0, y1) = (a.1.min(b.1) - width, a.1.max(b.1) + width);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = (dx * dx + dy * dy).max(0.001);
        for py in (y0.max(0.0) as usize)..(y1 as usize).min(self.h) {
            for px in (x0.max(0.0) as usize)..(x1 as usize).min(self.w) {
                let (fx, fy) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                let t = ((fx * dx + fy * dy) / len2).clamp(0.0, 1.0);
                let d = (fx - t * dx).hypot(fy - t * dy) - width / 2.0;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, c, cov);
                }
            }
        }
    }

    /// ✓ ✗ ❯ and friends, drawn in a cell. Returns false for anything else.
    fn symbol(
        &mut self,
        ch: char,
        x: f32,
        baseline: f32,
        cell: f32,
        size: f32,
        c: [f32; 3],
    ) -> bool {
        let w = size * 0.1;
        let at = |u: f32, v: f32| (x + u * cell, baseline - v * size * 0.72);
        match ch {
            '✓' | '✔' => {
                self.stroke(at(0.14, 0.42), at(0.4, 0.14), w, c);
                self.stroke(at(0.4, 0.14), at(0.86, 0.86), w, c);
            }
            '✗' | '✘' | '✕' | '✖' => {
                self.stroke(at(0.18, 0.84), at(0.82, 0.12), w, c);
                self.stroke(at(0.18, 0.12), at(0.82, 0.84), w, c);
            }
            '❯' | '›' => {
                self.stroke(at(0.26, 0.86), at(0.74, 0.48), w, c);
                self.stroke(at(0.74, 0.48), at(0.26, 0.1), w, c);
            }
            _ => return false,
        }
        true
    }

    fn glyph(&mut self, g: &Bitmap, x: f32, baseline: f32, c: [f32; 3]) {
        let gx = x.round() as i32 + g.left;
        let gy = baseline.round() as i32 - g.top;
        for row in 0..g.h {
            for col in 0..g.w {
                let (px, py) = (gx + col as i32, gy + row as i32);
                if px < 0 || py < 0 || px as usize >= self.w || py as usize >= self.h {
                    continue;
                }
                let a = g.cov[row * g.w + col] as f32 / 255.0;
                if a > 0.0 {
                    self.blend(px as usize, py as usize, c, a);
                }
            }
        }
    }
}

struct Bitmap {
    w: usize,
    h: usize,
    left: i32,
    top: i32,
    cov: Vec<u8>,
}

fn rasterize(f: &Font, ch: char, size: f32) -> Bitmap {
    let (m, cov) = f.rasterize(ch, size);
    Bitmap {
        w: m.width,
        h: m.height,
        left: m.xmin,
        top: m.height as i32 + m.ymin,
        cov,
    }
}

/// Draw a run of text in one font; returns the pen's end.
fn text(
    c: &mut Canvas,
    cache: &mut HashMap<(char, u8), Bitmap>,
    f: &Font,
    key: u8,
    size: f32,
    s: &str,
    mut x: f32,
    baseline: f32,
    color: [f32; 3],
    step: Option<f32>,
) -> f32 {
    for ch in s.chars() {
        if !ch.is_whitespace() {
            let g = cache
                .entry((ch, key))
                .or_insert_with(|| rasterize(f, ch, size));
            c.glyph(g, x, baseline, color);
        }
        x += step.unwrap_or_else(|| f.metrics(ch, size).advance_width);
    }
    x
}

fn width(f: &Font, size: f32, s: &str) -> f32 {
    s.chars().map(|c| f.metrics(c, size).advance_width).sum()
}

/// Render a card to PNG bytes.
pub fn render(card: &Card) -> Result<Vec<u8>, png::EncodingError> {
    let fonts = Fonts {
        regular: font(crate::assets::FONTS[3]),
        bold: font(crate::assets::FONTS[5]),
        serif: font(crate::assets::FONTS[8]),
        sans: font(crate::assets::FONTS[0]),
    };
    let s = SCALE;
    let size = 13.0 * s;
    let small = 11.0 * s;
    let cell = fonts.regular.metrics('M', size).advance_width;
    let line = (size * 1.5).round();
    let margin = 44.0 * s;
    let pad = 20.0 * s;
    let head = 40.0 * s;
    let foot = 34.0 * s;

    let cols = card
        .lines
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(card.command.chars().count() + 12)
        .clamp(56, MAX_COLS);
    let rows = card.lines.len() + usize::from(card.more > 0);
    let body = rows as f32 * line;
    let card_w = cols as f32 * cell + pad * 2.0;
    let card_h = head + body + if rows > 0 { pad * 1.6 } else { 0.0 };
    let w = (card_w + margin * 2.0).ceil() as usize;
    let h = (card_h + margin + foot + 8.0 * s).ceil() as usize;

    // Backdrop: the theme's colour, a low accent glow, and fine noise so the
    // gradient doesn't band once chat apps recompress it.
    let tone = if card.light { 0.92 } else { 0.72 };
    let base = rgb(card.terminal).map(|v| v * tone);
    let accent = rgb(card.accent);
    let mut seed: u32 = 0x9e37_79b9;
    let mut c = Canvas {
        w,
        h,
        px: vec![base; w * h],
    };
    let reach = (w as f32).max(h as f32) * 0.8;
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - w as f32 / 2.0;
            let d = dx.hypot(y as f32 + 120.0 * s) / reach;
            let glow = (1.0 - d).clamp(0.0, 1.0).powi(2) * if card.light { 0.10 } else { 0.16 };
            c.blend(x, y, accent, glow);
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = ((seed >> 24) as f32 / 255.0 - 0.5) * 0.008;
            let p = &mut c.px[y * w + x];
            p.iter_mut().for_each(|v| *v += n);
        }
    }

    let (x, y) = (margin, margin);
    let r = 11.0 * s;
    let depth = if card.light { 0.14 } else { 0.42 };
    c.shadow(x, y + 10.0 * s, card_w, card_h, r, 42.0 * s, depth);
    c.rect(x, y, card_w, card_h, r, rgb(card.terminal), 1.0);
    // Hairline rim, so a dark card holds its edge on a dark backdrop.
    let rim = if card.light { [0.0; 3] } else { [1.0; 3] };
    for (px, py, a) in rim_pixels(x, y, card_w, card_h, r, w, h) {
        c.blend(px, py, rim, a * 0.10);
    }

    let mut cache: HashMap<(char, u8), Bitmap> = HashMap::new();
    let ascent = |f: &Font, sz: f32| f.horizontal_line_metrics(sz).map_or(sz * 0.8, |m| m.ascent);

    // Header: status mark, prompt, command, chip.
    let (mark, chip) = (&card.status.0, &card.status.1);
    let tx = x + pad;
    let mid = y + head / 2.0;
    c.rect(
        tx - 9.0 * s,
        mid - 7.0 * s,
        2.0 * s,
        14.0 * s,
        1.0 * s,
        rgb(*mark),
        1.0,
    );
    let base_h = mid + ascent(&fonts.regular, size) / 2.0 - 1.0 * s;
    let dim = rgb(card.dim);
    let fg = rgb(card.fg);
    c.symbol('❯', tx, base_h, cell, size, accent);
    let cmd_x = tx + 2.0 * cell;
    let mut chip_w = 0.0;
    if let Some(label) = chip {
        let tw = width(&fonts.regular, small, label);
        chip_w = tw + 14.0 * s;
        let cx = x + card_w - pad - chip_w;
        c.rect(
            cx,
            mid - 9.5 * s,
            chip_w,
            19.0 * s,
            5.0 * s,
            rgb(*mark),
            0.14,
        );
        let b = mid + ascent(&fonts.regular, small) / 2.0 - 1.0 * s;
        text(
            &mut c,
            &mut cache,
            &fonts.regular,
            2,
            small,
            label,
            cx + 7.0 * s,
            b,
            rgb(*mark),
            None,
        );
    }
    let room = ((card_w - pad * 2.0 - 2.0 * cell - chip_w - 12.0 * s) / cell).max(4.0) as usize;
    let shown: String = if card.command.chars().count() > room {
        let cut: String = card.command.chars().take(room - 1).collect();
        format!("{cut}…")
    } else {
        card.command.clone()
    };
    text(
        &mut c,
        &mut cache,
        &fonts.bold,
        1,
        size,
        &shown,
        cmd_x,
        base_h,
        fg,
        Some(cell),
    );

    // Output.
    if rows > 0 {
        let rule = rgb(card.fg);
        c.rect(x, y + head, card_w, 1.0 * s.max(1.0), 0.0, rule, 0.08);
        let top = y + head + pad * 0.8;
        let off = (line - size) / 2.0 + ascent(&fonts.regular, size);
        for (i, l) in card.lines.iter().enumerate() {
            let b = top + i as f32 * line + off;
            for (col, g) in l.iter().enumerate().take(cols) {
                if g.ch.is_whitespace() || g.ch == '\0' {
                    continue;
                }
                let (mut f, mut key) = if g.bold {
                    (&fonts.bold, 1)
                } else {
                    (&fonts.regular, 0)
                };
                if !f.has_glyph(g.ch) {
                    if c.symbol(g.ch, tx + col as f32 * cell, b, cell, size, rgb(g.fg)) {
                        continue;
                    }
                    if !fonts.sans.has_glyph(g.ch) {
                        continue;
                    }
                    (f, key) = (&fonts.sans, 4);
                }
                let bm = cache
                    .entry((g.ch, key))
                    .or_insert_with(|| rasterize(f, g.ch, size));
                c.glyph(bm, tx + col as f32 * cell, b, rgb(g.fg));
            }
        }
        if card.more > 0 {
            let b = top + card.lines.len() as f32 * line + off;
            let note = format!("… {} more lines", card.more);
            text(
                &mut c,
                &mut cache,
                &fonts.regular,
                0,
                size,
                &note,
                tx,
                b,
                dim,
                Some(cell),
            );
        }
    }

    // Wordmark, quiet, under the card.
    let wm = 12.5 * s;
    let label = "Orbit";
    let wx = x + card_w - width(&fonts.serif, wm, label);
    let wy = y + card_h + (foot + 8.0 * s) / 2.0 + ascent(&fonts.serif, wm) / 2.0;
    text(
        &mut c,
        &mut cache,
        &fonts.serif,
        3,
        wm,
        label,
        wx,
        wy,
        dim,
        None,
    );

    encode(&c)
}

fn rim_pixels(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    cw: usize,
    ch: usize,
) -> Vec<(usize, usize, f32)> {
    let mut out = Vec::new();
    let (x0, x1) = (
        (x - 2.0).max(0.0) as usize,
        ((x + w + 3.0) as usize).min(cw),
    );
    let (y0, y1) = (
        (y - 2.0).max(0.0) as usize,
        ((y + h + 3.0) as usize).min(ch),
    );
    for py in y0..y1 {
        for px in x0..x1 {
            let d = Canvas::rounded(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r).abs();
            if d < 1.5 {
                out.push((px, py, 1.0 - d / 1.5));
            }
        }
    }
    out
}

fn encode(c: &Canvas) -> Result<Vec<u8>, png::EncodingError> {
    let mut data = Vec::with_capacity(c.w * c.h * 3);
    for p in &c.px {
        for v in p {
            data.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
    }
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, c.w as u32, c.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()?.write_image_data(&data)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b, a: 255 }
    }

    fn card(lines: usize) -> Card {
        let fg = c(230, 230, 225);
        Card {
            command: "cargo build --release".into(),
            status: (c(220, 80, 70), Some("exit 101 · 1m 12s".into())),
            lines: (0..lines)
                .map(|_| {
                    "error: linking failed"
                        .chars()
                        .map(|ch| Glyph {
                            ch,
                            fg,
                            bold: false,
                        })
                        .collect()
                })
                .collect(),
            more: 0,
            fg,
            dim: c(120, 120, 120),
            accent: c(200, 118, 62),
            terminal: c(12, 13, 14),
            light: false,
        }
    }

    #[test]
    fn makes_a_png() {
        let bytes = render(&card(3)).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");
    }

    #[test]
    fn height_grows_with_output() {
        let size = |b: Vec<u8>| u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
        assert!(size(render(&card(10)).unwrap()) > size(render(&card(1)).unwrap()));
    }

    #[test]
    fn no_output_still_renders() {
        assert!(render(&card(0)).is_ok());
    }
}
