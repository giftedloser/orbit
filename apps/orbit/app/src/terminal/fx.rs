//! Small pieces of motion shared by the terminal view and its element:
//! time-based easing, the ribbon shape of a selection and the comet tail
//! of a cursor that jumps. No gpui state here, so it can all be tested.

use std::time::{Duration, Instant};

/// Snapshot runs can't advance frames: everything renders at rest.
pub fn still() -> bool {
    static STILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *STILL.get_or_init(|| std::env::var_os("ORBIT_SNAPSHOT").is_some())
}

/// A value that chases its target. Time-based, so it takes the same time
/// on a 60 Hz and a 120 Hz display.
#[derive(Clone, Copy, Debug)]
pub struct Ease {
    pub value: f32,
    last: Option<Instant>,
}

impl Ease {
    pub const fn new(value: f32) -> Self {
        Self { value, last: None }
    }

    /// Move towards `target`; `ms` is the time constant (about two thirds
    /// of the way in `ms`). True while still moving.
    pub fn step(&mut self, target: f32, ms: f32) -> bool {
        let now = Instant::now();
        let dt = self
            .last
            .map(|l| now.duration_since(l).as_secs_f32() * 1000.0)
            .unwrap_or(16.0);
        self.advance(target, ms, dt, now)
    }

    fn advance(&mut self, target: f32, ms: f32, dt: f32, now: Instant) -> bool {
        if still() {
            self.value = target;
        }
        if (self.value - target).abs() < 0.004 {
            self.value = target;
            self.last = None;
            return false;
        }
        // Long gaps (a hidden window) don't count as elapsed animation.
        let k = 1.0 - (-dt.min(50.0) / ms).exp();
        self.value += (target - self.value) * k;
        self.last = Some(now);
        true
    }
}

/// 1 → 0 over `ms` from `at`, eased; None once it has run out.
pub fn fade(at: Instant, ms: u64) -> Option<f32> {
    let e = at.elapsed();
    let d = Duration::from_millis(ms);
    (e < d).then(|| {
        let t = 1.0 - e.as_secs_f32() / d.as_secs_f32();
        t * t
    })
}

/// Which corners of each selection row are outer corners: (top-left,
/// top-right, bottom-right, bottom-left). Rows are (y, x0, x1) in any
/// order; where a neighbouring row overhangs, the corner stays square so
/// the rows join into one ribbon.
pub fn ribbon(rows: &[(i32, f32, f32)]) -> Vec<[bool; 4]> {
    let touching = |y: i32, x0: f32, x1: f32| {
        rows.iter()
            .filter(move |r| r.0 == y && r.1 < x1 && r.2 > x0)
            .map(|r| (r.1, r.2))
    };
    rows.iter()
        .map(|&(y, x0, x1)| {
            let e = 0.5;
            let above: Vec<_> = touching(y - 1, x0, x1).collect();
            let below: Vec<_> = touching(y + 1, x0, x1).collect();
            [
                !above.iter().any(|a| a.0 <= x0 + e),
                !above.iter().any(|a| a.1 >= x1 - e),
                !below.iter().any(|b| b.1 >= x1 - e),
                !below.iter().any(|b| b.0 <= x0 + e),
            ]
        })
        .collect()
}

/// A jump this far (in cells) earns a tail; less is ordinary typing.
pub fn comet_worthy(dx_cells: f32, dy_cells: f32) -> bool {
    dy_cells.abs() >= 2.0 || dx_cells.abs() >= 8.0
}

/// The tail of a cursor moving from `tail` to `head` (top-left corners of
/// a `w`×`h` cell): a sliver at the tail, the full cell edge at the head.
/// Returns the polygon as (x, y) corners.
pub fn comet(tail: (f32, f32), head: (f32, f32), w: f32, h: f32) -> [(f32, f32); 4] {
    let t = (tail.0 + w / 2.0, tail.1 + h / 2.0);
    let (hx, hy) = (head.0 + w / 2.0, head.1 + h / 2.0);
    let (dx, dy) = (hx - t.0, hy - t.1);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    // Across the direction of travel.
    let (nx, ny) = (-dy / len, dx / len);
    let half = (nx.abs() * w + ny.abs() * h) / 2.0;
    let sliver = half.min(1.0);
    [
        (t.0 + nx * sliver, t.1 + ny * sliver),
        (hx + nx * half, hy + ny * half),
        (hx - nx * half, hy - ny * half),
        (t.0 - nx * sliver, t.1 - ny * sliver),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_settles_exactly() {
        let mut e = Ease::new(0.0);
        let now = Instant::now();
        let mut steps = 0;
        while e.advance(1.0, 80.0, 16.0, now) {
            steps += 1;
            assert!(steps < 200, "never settled");
        }
        assert_eq!(e.value, 1.0);
        assert!(steps > 3, "should take a few frames");
    }

    #[test]
    fn ease_ignores_long_gaps() {
        let mut e = Ease::new(0.0);
        e.advance(1.0, 80.0, 60_000.0, Instant::now());
        assert!(e.value < 0.5, "jumped: {}", e.value);
    }

    #[test]
    fn one_row_is_a_pill() {
        assert_eq!(ribbon(&[(3, 10.0, 50.0)]), vec![[true; 4]]);
    }

    #[test]
    fn rows_join_into_a_ribbon() {
        // A typical run: starts mid-line, full line, ends mid-line.
        let c = ribbon(&[(0, 40.0, 100.0), (1, 0.0, 100.0), (2, 0.0, 30.0)]);
        // First row: open at the top, closed along the bottom.
        assert_eq!(c[0], [true, true, false, false]);
        // Middle: its top-left overhangs the row above, bottom-right the
        // row below; the other two corners are flush with a neighbour.
        assert_eq!(c[1], [true, false, true, false]);
        // Last row: the row above overhangs both top corners.
        assert_eq!(c[2], [false, false, true, true]);
    }

    #[test]
    fn rows_that_do_not_overlap_stay_separate() {
        let c = ribbon(&[(0, 60.0, 100.0), (1, 0.0, 20.0)]);
        assert_eq!(c, vec![[true; 4], [true; 4]]);
    }

    #[test]
    fn typing_never_earns_a_comet() {
        assert!(!comet_worthy(1.0, 0.0));
        assert!(!comet_worthy(7.0, 1.0));
        assert!(comet_worthy(0.0, 3.0));
        assert!(comet_worthy(-12.0, 0.0));
    }

    #[test]
    fn comet_tapers_to_the_tail() {
        let p = comet((0.0, 0.0), (100.0, 0.0), 8.0, 16.0);
        let width = |a: (f32, f32), b: (f32, f32)| (a.1 - b.1).abs();
        assert!(width(p[0], p[3]) <= 2.0);
        assert_eq!(width(p[1], p[2]), 16.0);
    }
}
