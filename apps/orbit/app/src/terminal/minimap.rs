//! A picture of the terminal without the letters: each line reduced to
//! runs of ink in their own colours. The scrollback map and the Overview's
//! live miniatures are both drawn from this.

use super::element::{resolve, resolve_bg, smart_rgb};
use crate::state::{hsla, Palette};
use gpui::{fill, point, px, size, Bounds, Pixels, Window};
use orbit_vt::{Color as AnsiColor, Flags, Term};
use univrs_core::Rgb;

/// Columns `from..to` of a line, inked in one colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub from: u16,
    pub to: u16,
    pub color: Rgb,
}

/// Grow the last run over this cell, or start a new one. A single blank
/// between words doesn't break a run, so a sentence reads as one bar.
pub fn push_ink(out: &mut Vec<Ink>, col: u16, color: Rgb) {
    match out.last_mut() {
        Some(last) if last.color == color && col <= last.to + 1 => last.to = col + 1,
        _ => out.push(Ink {
            from: col,
            to: col + 1,
            color,
        }),
    }
}

/// One grid line as runs of ink.
pub fn line_ink(term: &Term, line: i32, p: &Palette) -> Vec<Ink> {
    let grid = term.grid();
    let colors = term.colors();
    let row = &grid[line];
    let mut out = Vec::new();
    // The same smart colours the terminal paints, so a miniature looks like
    // the pane it stands for.
    let cols = grid.cols().min(u16::MAX as usize);
    let kinds = super::highlight::row_kinds((0..cols).map(|c| row[c].c));
    for c in 0..cols {
        let cell = &row[c];
        if cell
            .flags
            .intersects(Flags::WIDE_SPACER | Flags::LEADING_SPACER | Flags::HIDDEN)
        {
            continue;
        }
        let inverse = cell.flags.contains(Flags::INVERSE);
        let filled = inverse || cell.bg != AnsiColor::Default;
        let blank = matches!(cell.c, ' ' | '\0');
        if blank && !filled {
            continue;
        }
        let fg = resolve(cell.fg, colors, p, false);
        let bg = resolve_bg(cell.bg, colors, p);
        let (ink, fill) = if inverse { (bg, fg) } else { (fg, bg) };
        // A coloured block shows as its background; text as its ink.
        let color = if filled && blank {
            fill
        } else {
            match kinds.as_ref().and_then(|k| k.get(c)) {
                Some(&k) if k != 0 && !inverse && cell.fg == AnsiColor::Default => {
                    smart_rgb(k, ink, p)
                }
                _ => ink,
            }
        };
        push_ink(&mut out, c as u16, color);
    }
    out
}

/// What a pane looks like right now, for a miniature.
#[derive(Clone, Default)]
pub struct Thumb {
    pub cols: usize,
    pub rows: Vec<Vec<Ink>>,
    pub cursor: Option<(usize, usize)>,
}

pub fn thumb(term: &Term, p: &Palette) -> Thumb {
    let grid = term.grid();
    let offset = grid.display_offset() as i32;
    let lines = grid.lines();
    let rows = (0..lines as i32)
        .map(|r| line_ink(term, r - offset, p))
        .collect();
    let c = term.cursor_point();
    let row = c.line + offset;
    Thumb {
        cols: grid.cols(),
        rows,
        cursor: (row >= 0 && (row as usize) < lines).then_some((row as usize, c.col)),
    }
}

/// Draw a miniature filling `b`.
pub fn paint_thumb(t: &Thumb, b: Bounds<Pixels>, alpha: f32, p: &Palette, window: &mut Window) {
    if t.cols == 0 || t.rows.is_empty() {
        return;
    }
    let pad = (f32::from(b.size.width) * 0.018).clamp(2.0, 12.0);
    let inner_w = f32::from(b.size.width) - pad * 2.0;
    let inner_h = f32::from(b.size.height) - pad * 2.0;
    let cw = inner_w / t.cols as f32;
    let rh = inner_h / t.rows.len() as f32;
    let bar = (rh * 0.52).max(1.0);
    let (x0, y0) = (f32::from(b.origin.x) + pad, f32::from(b.origin.y) + pad);
    for (r, ink) in t.rows.iter().enumerate() {
        let y = y0 + r as f32 * rh + (rh - bar) / 2.0;
        for run in ink {
            let mut color = hsla(run.color);
            color.a *= alpha * 0.66;
            let origin = point(px(x0 + run.from as f32 * cw), px(y));
            let w = ((run.to - run.from) as f32 * cw).max(1.0);
            window.paint_quad(
                fill(Bounds::new(origin, size(px(w), px(bar))), color)
                    .corner_radii(px((bar / 2.0).min(1.5))),
            );
        }
    }
    if let Some((r, c)) = t.cursor {
        let mut color = hsla(p.cursor);
        color.a *= alpha;
        let origin = point(px(x0 + c as f32 * cw), px(y0 + r as f32 * rh));
        window.paint_quad(fill(
            Bounds::new(origin, size(px(cw.max(1.5)), px(rh.max(1.5)))),
            color,
        ));
    }
}

// ── scrollback map ───────────────────────────────────────────────────────

/// The map's width, and the strip along the pane's edge that opens it.
pub const MAP_W: f32 = 84.0;
pub const MAP_EDGE: f32 = 12.0;
const MAP_PAD: f32 = 8.0;
/// Pixels per sampled line: tall enough that lines read as lines.
const MIN_PITCH: f32 = 2.0;
const MAX_PITCH: f32 = 3.0;

/// Where lines fall on a track `h` px tall holding `total` lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapScale {
    pub total: usize,
    /// Pixels per line of history (below `MIN_PITCH` when compressed).
    pub per_line: f32,
    /// How many rows the map samples.
    pub samples: usize,
}

impl MapScale {
    pub fn new(total: usize, h: f32) -> Self {
        let per_line = (h / total.max(1) as f32).min(MAX_PITCH);
        let samples = if per_line >= MIN_PITCH {
            total
        } else {
            (h / MIN_PITCH) as usize
        };
        Self {
            total,
            per_line,
            samples,
        }
    }

    /// Lines from the top of history → pixels from the top of the track.
    pub fn y(&self, line: f32) -> f32 {
        line * self.per_line
    }

    /// The history line drawn on sample `i`.
    pub fn line_of(&self, i: usize) -> usize {
        i * self.total / self.samples.max(1)
    }

    /// The display offset that centres the track position `y` in a screen
    /// of `screen` lines.
    pub fn offset_at(&self, y: f32, screen: usize) -> usize {
        let history = self.total.saturating_sub(screen);
        let top = (y / self.per_line.max(0.001) - screen as f32 / 2.0).max(0.0) as usize;
        history.saturating_sub(top.min(history))
    }
}

/// The sampled map, kept until output or the pane's height changes.
pub struct MapData {
    pub scale: MapScale,
    pub rows: Vec<Vec<Ink>>,
}

pub fn build_map(term: &Term, h: f32, p: &Palette) -> MapData {
    let grid = term.grid();
    let history = grid.history();
    let total = history + grid.lines();
    let scale = MapScale::new(total, h);
    let rows = (0..scale.samples)
        .map(|i| line_ink(term, scale.line_of(i) as i32 - history as i32, p))
        .collect();
    MapData { scale, rows }
}

/// Everything the map draws in one frame.
pub struct MapFrame {
    pub data: std::rc::Rc<MapData>,
    pub cols: usize,
    /// The screen's first line and length, in lines from the top of history.
    pub lens: (f32, f32),
    /// Failed commands and search matches, in the same lines.
    pub failed: Vec<f32>,
    pub found: Vec<f32>,
    /// How far open the map is, 0..=1.
    pub open: f32,
}

/// Paint the map in `b`, the pane's full height at its right edge.
pub fn paint_map(m: &MapFrame, b: Bounds<Pixels>, p: &Palette, window: &mut Window) {
    let w = MAP_W;
    let right = f32::from(b.right());
    let x0 = right - w * m.open;
    let top = f32::from(b.top());
    let h = f32::from(b.size.height);
    let panel = Bounds::new(point(px(x0), px(top)), size(px(w), px(h)));
    let mut bg = p.panel_2;
    bg.a = 0.94;
    window.paint_quad(fill(panel, bg));
    window.paint_quad(fill(
        Bounds::new(point(px(x0), px(top)), size(px(1.), px(h))),
        p.line,
    ));

    let scale = m.data.scale;
    let inner = w - MAP_PAD * 2.0;
    let cw = inner / m.cols.clamp(40, 120) as f32;
    let step = h.min(scale.total as f32 * scale.per_line) / scale.samples.max(1) as f32;
    let bar = (step * 0.68).max(1.0);
    for (i, ink) in m.data.rows.iter().enumerate() {
        let y = top + i as f32 * step;
        for run in ink {
            let from = x0 + MAP_PAD + run.from as f32 * cw;
            let end = (x0 + w - MAP_PAD).min(from + (run.to - run.from) as f32 * cw);
            if end <= from {
                continue;
            }
            let mut color = hsla(run.color);
            color.a *= 0.62;
            window.paint_quad(fill(
                Bounds::new(point(px(from), px(y)), size(px(end - from), px(bar))),
                color,
            ));
        }
    }

    let tick = |line: f32, color, window: &mut Window| {
        let y = top + scale.y(line);
        window.paint_quad(
            fill(
                Bounds::new(point(px(x0 + 2.), px(y)), size(px(3.), px(3.))),
                color,
            )
            .corner_radii(px(1.)),
        );
    };
    for &l in &m.found {
        tick(l, p.warn, window);
    }
    for &l in &m.failed {
        tick(l, p.err, window);
    }

    // The lens: what's on screen now.
    let lens_y = top + scale.y(m.lens.0);
    let lens_h = scale.y(m.lens.1).max(10.0);
    let lens = Bounds::new(point(px(x0 + 1.), px(lens_y)), size(px(w - 1.), px(lens_h)));
    window.paint_quad(
        fill(lens, p.accent.opacity(0.12))
            .border_widths(px(1.))
            .border_color(p.accent.opacity(0.55))
            .corner_radii(px(2.)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(v: u8) -> Rgb {
        Rgb {
            r: v,
            g: v,
            b: v,
            a: 255,
        }
    }

    #[test]
    fn single_blanks_join_words_into_a_bar() {
        let mut out = vec![];
        for c in [0, 1, 2, 4, 5, 9] {
            push_ink(&mut out, c, rgb(1));
        }
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].from, out[0].to), (0, 6));
        assert_eq!((out[1].from, out[1].to), (9, 10));
    }

    #[test]
    fn colours_break_runs() {
        let mut out = vec![];
        push_ink(&mut out, 0, rgb(1));
        push_ink(&mut out, 1, rgb(2));
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn short_history_keeps_every_line() {
        let s = MapScale::new(100, 800.0);
        assert_eq!(s.samples, 100);
        assert_eq!(s.per_line, 3.0);
        assert_eq!(s.line_of(42), 42);
    }

    #[test]
    fn long_history_is_sampled_to_fit() {
        let s = MapScale::new(10_000, 800.0);
        assert_eq!(s.samples, 400);
        assert_eq!(s.line_of(399), 9975);
        assert!((s.y(10_000.0) - 800.0).abs() < 0.01);
    }

    #[test]
    fn scrubbing_clamps_to_history() {
        let s = MapScale::new(10_000, 800.0);
        assert_eq!(s.offset_at(0.0, 40), 9960, "the top is all the way back");
        assert_eq!(s.offset_at(800.0, 40), 0, "the bottom is live");
        // Half way down centres line 5000: the screen starts at 4980, and
        // 9960 - 4980 lines are left below it.
        assert_eq!(s.offset_at(400.0, 40), 4980);
    }
}
