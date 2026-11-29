//! Dot-matrix loaders: a small grid of round LED dots that light up in a
//! pattern. Orbit's own take on the look (no third-party code): dim dots
//! stay faintly visible, lit dots fade along a soft trail.
//!
//! Every loader reads one shared clock, so loaders on screen move in step.
//! Paused loaders draw a still frame and stop asking for frames.

use gpui::{
    fill, point, px, size, App, Bounds, Element, ElementId, EntityId, GlobalElementId, Hsla,
    IntoElement, LayoutId, Pixels, Style, Window,
};
use std::{
    cell::RefCell,
    collections::HashSet,
    sync::OnceLock,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// A lit head runs round the edge with a fading tail.
    Orbit,
    /// Rings spread out from the centre.
    Ripple,
    /// A bright column sweeps left to right (sending, broadcasting).
    Scan,
    /// Each column rises and falls a beat after the last (listening).
    Wave,
}

/// A loader `size` px square of `grid`×`grid` dots.
pub struct DotMatrix {
    id: ElementId,
    grid: usize,
    size: f32,
    color: Hsla,
    pattern: Pattern,
    cycle: f32,
    active: bool,
}

pub fn dot_matrix(
    id: impl Into<ElementId>,
    pattern: Pattern,
    grid: usize,
    size: f32,
    color: Hsla,
) -> DotMatrix {
    DotMatrix {
        id: id.into(),
        grid: grid.max(2),
        size,
        color,
        pattern,
        cycle: match pattern {
            Pattern::Orbit => 0.9,
            Pattern::Ripple => 1.5,
            Pattern::Scan => 1.1,
            Pattern::Wave => 1.3,
        },
        active: true,
    }
}

impl DotMatrix {
    /// A paused loader holds a dim, still frame (running but quiet).
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

const BASE: f32 = 0.18;

pub fn clock() -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

/// Repaint soon, at 24 fps: a few dots don't need every display refresh,
/// and a long-running job shouldn't cost battery for its loader. One timer
/// per view, however many loaders it holds.
pub fn next_tick(window: &mut Window, cx: &mut App) {
    thread_local! {
        static PENDING: RefCell<HashSet<EntityId>> = RefCell::default();
    }
    let view = window.current_view();
    if !PENDING.with(|p| p.borrow_mut().insert(view)) {
        return;
    }
    window
        .spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1000 / 24))
                .await;
            PENDING.with(|p| p.borrow_mut().remove(&view));
            let _ = cx.update(|_, cx| cx.notify(view));
        })
        .detach();
}

/// Soft trail: 1 at the head, easing to 0 over `len` of the loop.
fn trail(behind: f32, len: f32) -> f32 {
    if behind < 0.0 || behind > len {
        return 0.0;
    }
    let x = 1.0 - behind / len;
    x * x * (3.0 - 2.0 * x)
}

/// Clockwise position of an edge dot, or None for interior dots.
fn perimeter_index(r: usize, c: usize, n: usize) -> Option<usize> {
    let last = n - 1;
    if r == 0 {
        Some(c)
    } else if c == last {
        Some(last + r)
    } else if r == last {
        Some(2 * last + (last - c))
    } else if c == 0 {
        Some(3 * last + (last - r))
    } else {
        None
    }
}

/// How lit dot (r, c) is at loop phase `t` (0..1).
pub fn intensity(pattern: Pattern, r: usize, c: usize, n: usize, t: f32) -> f32 {
    let f = |x: f32| x - x.floor();
    match pattern {
        Pattern::Orbit => match perimeter_index(r, c, n) {
            Some(i) => {
                let len = (4 * (n - 1)) as f32;
                let behind = f(t - i as f32 / len);
                trail(behind, 0.55)
            }
            // The core glows softly in time with each lap.
            None => 0.25 + 0.2 * (1.0 - (t * 2.0 - 1.0).abs()),
        },
        Pattern::Ripple => {
            let mid = (n - 1) as f32 / 2.0;
            let d = ((r as f32 - mid).powi(2) + (c as f32 - mid).powi(2)).sqrt();
            let maxd = (2.0 * mid * mid).sqrt().max(0.5);
            let behind = f(t - 0.75 * d / maxd);
            trail(behind, 0.4)
        }
        Pattern::Scan => {
            let behind = f(t - c as f32 / n as f32);
            trail(behind, 0.45) * (0.85 + 0.15 * ((r + c) % 2) as f32)
        }
        Pattern::Wave => {
            let h = 0.5 + 0.5 * (std::f32::consts::TAU * (t - c as f32 / n as f32)).sin();
            let level = (n - 1 - r) as f32 / (n - 1).max(1) as f32;
            if level <= h {
                0.35 + 0.65 * (1.0 - (h - level)).clamp(0.0, 1.0)
            } else {
                0.0
            }
        }
    }
}

/// Dots of light travelling down a line: what a broadcast looks like in
/// the dividers between the panes it links. `along_y` is the line's direction.
pub fn paint_signal(
    b: Bounds<Pixels>,
    along_y: bool,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    const PITCH: f32 = 9.0;
    const CYCLE: f32 = 1.8;
    let length = f32::from(if along_y { b.size.height } else { b.size.width });
    let n = (length / PITCH) as usize;
    let c = clock() / CYCLE;
    let t = if crate::still() { 0.4 } else { c - c.floor() };
    let d = 2.0;
    for i in 0..n {
        let at = i as f32 / n.max(1) as f32;
        // Three pulses in the line at any moment.
        let phase = (t * 3.0 - at * 3.0).rem_euclid(1.0);
        let mut dot = color;
        dot.a *= 0.1 + 0.9 * trail(phase, 0.3);
        let along = i as f32 * PITCH + (PITCH - d) / 2.0;
        let origin = if along_y {
            point(b.center().x - px(d / 2.0), b.top() + px(along))
        } else {
            point(b.left() + px(along), b.center().y - px(d / 2.0))
        };
        window.paint_quad(
            fill(Bounds::new(origin, size(px(d), px(d))), dot).corner_radii(px(d / 2.0)),
        );
    }
    if !crate::still() {
        next_tick(window, cx);
    }
}

impl IntoElement for DotMatrix {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for DotMatrix {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = px(self.size).into();
        style.size.height = px(self.size).into();
        style.flex_shrink = 0.0;
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let n = self.grid;
        let pitch = self.size / n as f32;
        let dot = (pitch * 0.72).max(1.0);
        let inset = (pitch - dot) / 2.0;
        let animate = self.active && !crate::still();
        let t = if animate {
            let c = clock() / self.cycle;
            c - c.floor()
        } else {
            0.18
        };
        for r in 0..n {
            for c in 0..n {
                let lit = if self.active {
                    intensity(self.pattern, r, c, n, t)
                } else {
                    // Paused: an even, quiet grid with the core a touch up.
                    let mid = r * 2 + 1 == n && c * 2 + 1 == n;
                    if mid {
                        0.3
                    } else {
                        0.0
                    }
                };
                let mut color = self.color;
                color.a *= BASE + (1.0 - BASE) * lit.clamp(0.0, 1.0);
                let origin = point(
                    bounds.origin.x + px(c as f32 * pitch + inset),
                    bounds.origin.y + px(r as f32 * pitch + inset),
                );
                window.paint_quad(
                    fill(Bounds::new(origin, size(px(dot), px(dot))), color)
                        .corner_radii(px(dot / 2.0)),
                );
            }
        }
        if animate {
            next_tick(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perimeter_runs_clockwise_once() {
        let n = 4;
        let mut seen: Vec<usize> = (0..n)
            .flat_map(|r| (0..n).map(move |c| (r, c)))
            .filter_map(|(r, c)| perimeter_index(r, c, n))
            .collect();
        seen.sort();
        assert_eq!(seen, (0..12).collect::<Vec<_>>());
        assert_eq!(perimeter_index(0, 3, 4), Some(3));
        assert_eq!(perimeter_index(3, 3, 4), Some(6));
        assert_eq!(perimeter_index(3, 0, 4), Some(9));
        assert_eq!(perimeter_index(1, 0, 4), Some(11));
        assert_eq!(perimeter_index(1, 1, 4), None);
    }

    #[test]
    fn intensities_stay_in_range() {
        for p in [
            Pattern::Orbit,
            Pattern::Ripple,
            Pattern::Scan,
            Pattern::Wave,
        ] {
            for step in 0..40 {
                let t = step as f32 / 40.0;
                for r in 0..5 {
                    for c in 0..5 {
                        let i = intensity(p, r, c, 5, t);
                        assert!((0.0..=1.0).contains(&i), "{p:?} {r},{c} t={t}: {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn trail_fades_from_the_head() {
        assert_eq!(trail(0.0, 0.3), 1.0);
        assert!(trail(0.15, 0.3) < 1.0 && trail(0.15, 0.3) > 0.0);
        assert_eq!(trail(0.31, 0.3), 0.0);
    }

    #[test]
    fn orbit_head_is_brightest() {
        // At t = 0 the head sits on perimeter index 0, the top-left dot.
        let head = intensity(Pattern::Orbit, 0, 0, 3, 0.0);
        let ahead = intensity(Pattern::Orbit, 0, 1, 3, 0.0);
        assert!(head > 0.95 && ahead < 0.05);
    }
}
