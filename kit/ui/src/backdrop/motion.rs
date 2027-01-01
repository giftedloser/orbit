//! Analytic lighting for the signature prints. Positions are in units
//! of window height, so split panes sample one scene and one clock.
use super::*;
use std::f32::consts::TAU;

/// The scene a backdrop setting draws under a theme: "theme" is the
/// theme's own, "off" or "" is none.
pub fn scene_of(setting: &str, theme: &str) -> Option<Scene> {
    match setting {
        "off" | "" => None,
        "theme" => Some(Scene::for_theme(theme)),
        s => Scene::from_name(s),
    }
}

/// The apps' own scenes, now and before, have live light. Every app shows it, under
/// any theme, whichever app the scene comes from.
pub fn animated(scene: Scene) -> bool {
    matches!(scene, Scene::Ring | Scene::Moon | Scene::Comet)
        || scene == ECLIPSE
        || scene == PARALLAX
        || plates::lively(scene)
}

/// Whether the Motion switch applies: the setting draws a signature scene.
pub fn moves(setting: &str, theme: &str) -> bool {
    scene_of(setting, theme).is_some_and(animated)
}

/// What the Motion switch does for the scene the setting draws.
pub fn motion_hint(setting: &str, theme: &str) -> Option<&'static str> {
    Some(match scene_of(setting, theme)? {
        Scene::Ring => "Move the light along the printed ring.",
        Scene::Moon => "Let sunlight shift across the crater rims.",
        Scene::Comet => "Let light flow along the comet’s tail.",
        s if s == ECLIPSE => "Let the corona brighten around the eclipse.",
        s if s == PARALLAX => "Let the bright star flare and settle.",
        s if s == plates::RINGS => "Let the ice in the rings catch the sun.",
        s if s == plates::EARTHRISE => "Let sunlight run along the horizon.",
        s if s == plates::METEORS => "Let sparks stream down the trail.",
        s if s == plates::TRANSIT => "Let the sun’s edge flicker behind the planet.",
        s if s == plates::SPIRAL => "Let starlight wind along the arms.",
        _ => return None,
    })
}

/// The Scene stepper's order: "theme" first, then every scene.
pub fn step_scene(current: &str, by: isize) -> String {
    let all: Vec<&str> = std::iter::once("theme")
        .chain(Scene::family().map(Scene::name))
        .collect();
    let at = all.iter().position(|n| *n == current).unwrap_or(0) as isize;
    all[(at + by).rem_euclid(all.len() as isize) as usize].to_string()
}

/// The Scene row's value and hint: a scene's own name, or "Theme" with
/// the theme's scene as the hint.
pub fn scene_label(setting: &str, theme: &str) -> (&'static str, Option<&'static str>) {
    match Scene::from_name(setting) {
        Some(scene) => (scene.label(), None),
        None => ("Theme", Some(Scene::for_theme(theme).label())),
    }
}

/// Strength steps by 5% within 5% and 80%.
pub fn step_strength(strength: f32, by: i8) -> f32 {
    ((strength + 0.05 * f32::from(by)) * 20.)
        .round()
        .clamp(1., 16.)
        / 20.
}

impl Look {
    /// With live light when `motion` is on. Only the ring prints
    /// differently: its glint is left out to be painted live.
    pub fn live(mut self, motion: bool) -> Look {
        self.moving_ring = motion && self.scene == Scene::Ring && !crate::still();
        self
    }
}

const PERIOD: f32 = 24.;

// A projected ellipse. Spend most of the revolution on the visible arc,
// sweeping quickly through the offscreen part of the original composition.
fn satellite(aspect: f32, phase: f32) -> (f32, f32, bool) {
    let (cx, cy, r, tilt) = planet_frame(Scene::Ring, aspect);
    let start = ((GLINT_ANGLE * 0.5).tan() / 4.).atan();
    let (s, c) = (start + phase * TAU * 0.5).sin_cos();
    let angle = 2. * (4. * s).atan2(c);
    let (dx, dy) = ring_point(angle, tilt);
    (cx + dx * r, cy + dy * r, angle.sin() < 0.)
}

pub(super) fn flecks(
    scene: Scene,
    aspect: f32,
    phase: f32,
    mut dot: impl FnMut(f32, f32, f32, f32),
) {
    let angle = phase * TAU;
    match scene {
        Scene::Moon => {
            let (x, y, r) = moon_frame(aspect);
            // Raking sunlight follows the sunward wall of each actual basin.
            let sun = 3.52 + 0.48 * angle.sin();
            for (u, v, size) in CRATERS {
                let light = 0.16 + 0.52 * (0.5 + 0.5 * (angle - v * 3.).cos()).powi(2);
                for j in -5..=5 {
                    let t = j as f32 * 0.18;
                    let (s, c) = (sun + t).sin_cos();
                    dot(
                        x + r * (u + 0.8 * size * c),
                        y + r * (v + size * s),
                        r * size * 0.17,
                        light * t.cos().powi(3),
                    );
                }
            }
        }
        Scene::Comet => {
            let (hx, hy, k, vx, vy) = comet_frame(aspect);
            let len = vx.hypot(vy);
            for i in 0..72 {
                let t = (phase * (2. + (i % 3) as f32) + hash(i, 0, 1107)).fract();
                let d = tail_bend(k, t) + k * (hash(i, 1, 1107) - 0.5) * (0.24 + 0.92 * t);
                let a = (t.sqrt() * TAU * 0.5).sin().powi(2) * (1. - t);
                dot(
                    hx + vx * t + d * vy / len,
                    hy + vy * t - d * vx / len,
                    (k * 0.035).max(0.0015),
                    a,
                );
            }
            dot(hx, hy, k * 0.04, 0.45 + 0.35 * (angle * 3.).sin());
        }
        scene if scene == PARALLAX => {
            // Match the contained frame of the original 2560 by 1600 print.
            let scale = (aspect / 1.6).min(1.);
            let x = aspect * 0.5 + (1894. - 1280.) / 1600. * scale;
            let y = 0.5 + (320. - 800.) / 1600. * scale;
            for i in -8i32..=8 {
                let d = i as f32 * 0.004 * scale;
                let a =
                    (1. - i.abs() as f32 / 9.) * (0.5 + 0.45 * (angle * 3. - d.abs() * 90.).cos());
                dot(x + d, y, 0.003 * scale, a);
                if i != 0 {
                    dot(x, y + d, 0.003 * scale, a);
                }
            }
        }
        Scene::Own(own) if own.name == "eclipse" => {
            let (x, y, r) = eclipse_frame(aspect);
            let breath = 0.5 + 0.5 * (angle * 3.).sin();
            // Light spreads out from the bead along the existing solar limb.
            for j in -60..=60 {
                let t = j as f32 * 0.012;
                let (s, c) = (ECLIPSE_BEAD + t).sin_cos();
                let fall = (1. - t.abs() / 0.74).powi(2);
                let a = 0.14 + 0.65 * breath * (0.5 + 0.5 * (angle * 3. - t.abs() * 6.).cos());
                dot(x + r * 1.02 * c, y + r * 1.02 * s, r * 0.015, fall * a);
            }
        }
        scene => plates::live(scene, aspect, phase, dot),
    }
}

// GPUI adapter
use gpui::{fill, point, px, size, App, Bounds, Pixels, Window};
use std::{
    cell::RefCell,
    collections::HashSet,
    sync::OnceLock,
    time::{Duration, Instant},
};

/// The canvas is clipped to its pane. A window has at most one wake-up
/// pending, even when several documents share it. No persistent ticker.
fn wake(window: &mut Window, cx: &App, delay: u64) {
    thread_local! {
        static WAITING: RefCell<HashSet<gpui::WindowId>> = RefCell::default();
    }
    let id = window.window_handle().window_id();
    if window.is_window_active() && WAITING.with(|pending| pending.borrow_mut().insert(id)) {
        window
            .spawn(cx, async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                WAITING.with(|pending| pending.borrow_mut().remove(&id));
                let _ = cx.update(|w, _| {
                    if w.is_window_active() {
                        w.refresh()
                    }
                });
            })
            .detach();
    }
}

/// Project the light using the aspect ratio of the *cached* print. While
/// resizing, apply the same stretch to both textures until the new one lands.
pub fn paint_satellite(
    bounds: Bounds<Pixels>,
    window: &mut Window,
    app: &App,
    image: Arc<RenderImage>,
    phase: f32,
    made: (u32, u32),
) {
    let frame = Bounds::new(point(px(0.), px(0.)), window.viewport_size());
    paint_ring(frame, bounds, window, app, image, phase, made)
}

/// The ring's satellite, over a print of the whole scene at `frame`,
/// shown within `bounds`.
fn paint_ring(
    frame: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    app: &App,
    image: Arc<RenderImage>,
    phase: f32,
    made: (u32, u32),
) {
    let aspect = made.0 as f32 / made.1.max(1) as f32;
    let (x, y, behind) = satellite(aspect, phase);
    let sx = frame.size.width / aspect;
    let sy = frame.size.height;
    let half = GLINT_WIDTH * 0.5;
    let rect = Bounds::new(
        point(
            frame.origin.x + sx * (x - half),
            frame.origin.y + sy * (y - half),
        ),
        size(sx * GLINT_WIDTH, sy * GLINT_WIDTH),
    );
    let (cx, cy, r, _) = planet_frame(Scene::Ring, aspect);
    let distance = (x - cx).hypot(y - cy);
    let extent = half * std::f32::consts::SQRT_2;
    let visible = (!behind || distance + extent > r) && rect.intersects(&frame);
    wake(window, app, if visible { 33 } else { 80 });
    if !visible || !rect.intersects(&bounds) {
        return;
    }
    if !behind || distance >= r + extent {
        let _ = window.paint_image(rect, gpui::Corners::default(), image, 1, false);
        return;
    }
    // Only at the far limb: clip the cached light against the globe.
    // Each band reveals the two intervals outside the circle. The core,
    // halo and thin spikes disappear in turn rather than blinking out.
    let bands = 32;
    let step = GLINT_WIDTH / bands as f32;
    for i in 0..bands {
        let top = y - half + step * i as f32;
        let dy = top + step * 0.5 - cy;
        let chord = (r * r - dy * dy).max(0.).sqrt();
        for (lo, hi) in [
            (x - half, (cx - chord).min(x + half)),
            ((cx + chord).max(x - half), x + half),
        ] {
            if hi <= lo {
                continue;
            }
            let mask = Bounds::new(
                point(frame.origin.x + sx * lo, frame.origin.y + sy * top),
                size(sx * (hi - lo), sy * step),
            );
            if mask.intersects(&bounds) {
                window.with_content_mask(Some(gpui::ContentMask { bounds: mask }), |w| {
                    let _ = w.paint_image(rect, gpui::Corners::default(), image.clone(), 1, false);
                });
            }
        }
    }
}

/// The flecks of light over a card's own slice. Parallax is printed to the
/// card; the other scenes span the window.
pub fn paint_motion(look: Look, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
    let frame = if look.scene == PARALLAX {
        bounds
    } else {
        Bounds::new(point(px(0.), px(0.)), window.viewport_size())
    };
    paint_flecks(look, frame, bounds, window, cx)
}

/// Live light over a signature print, in any app: the ring's satellite
/// (when the look was made [`Look::live`]) or the other scenes' flecks.
/// `frame` is where the whole scene sits, the window or the card it was
/// printed for; `bounds` is the part shown here; `made` is the device size
/// of the whole scene as printed.
pub fn paint_live(
    look: Look,
    image: &Arc<RenderImage>,
    frame: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    made: (u32, u32),
    window: &mut Window,
    cx: &App,
) {
    if look.moving_ring {
        let phase = live_phase(window);
        paint_ring(frame, bounds, window, cx, image.clone(), phase, made)
    } else {
        paint_flecks(look, frame, bounds, window, cx)
    }
}

/// One clock for the ring in every window. It runs only while a window is
/// active and never catches up a stall or a sleep.
fn live_phase(window: &Window) -> f32 {
    thread_local! {
        static CLOCK: RefCell<(Option<Instant>, Duration)> = RefCell::default();
    }
    let running = window.is_window_active() && !crate::still();
    CLOCK.with(|clock| {
        let (last, elapsed) = &mut *clock.borrow_mut();
        if running {
            let now = Instant::now();
            if let Some(before) = last.replace(now) {
                *elapsed += now
                    .saturating_duration_since(before)
                    .min(Duration::from_millis(100));
            }
        }
        (elapsed.as_secs_f64() / PERIOD as f64).fract() as f32
    })
}

fn paint_flecks(
    look: Look,
    frame: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &App,
) {
    if crate::still() || !window.is_window_active() {
        return;
    }
    let delay = match look.scene {
        Scene::Moon => 125,
        Scene::Comet => 80,
        scene if scene == PARALLAX => 100,
        scene if scene == ECLIPSE || plates::lively(scene) => 100,
        _ => return,
    };
    wake(window, cx, delay);
    static START: OnceLock<Instant> = OnceLock::new();
    let time = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    let phase = (time / PERIOD as f64).fract() as f32;
    let (viewport, offset) = (frame.size, frame.origin);
    let h = f32::from(viewport.height).max(1.);
    let aspect = f32::from(viewport.width) / h;
    let ink = if look.paper.is_some() {
        rgb(look.glow)
    } else {
        mix(rgb(look.hot), WHITE, 0.5)
    };
    let scale = window.scale_factor();
    let min = point(f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let max = point(
        min.x + f32::from(bounds.size.width),
        min.y + f32::from(bounds.size.height),
    );
    flecks(look.scene, aspect, phase, |x, y, width, alpha| {
        if alpha < 0.03 {
            return;
        }
        let side = (width * h * scale).round().max(1.) / scale;
        let left = ((f32::from(offset.x) + x * h - side * 0.5) * scale).round() / scale;
        let top = ((f32::from(offset.y) + y * h - side * 0.5) * scale).round() / scale;
        if left < min.x || top < min.y || left + side > max.x || top + side > max.y {
            return;
        }
        let rect = Bounds::new(point(px(left), px(top)), size(px(side), px(side)));
        window.paint_quad(fill(
            rect,
            gpui::Rgba {
                r: ink[0],
                g: ink[1],
                b: ink[2],
                a: alpha,
            },
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_signature_scene_moves_under_any_theme() {
        let signatures = [
            "ring",
            "moon",
            "comet",
            "eclipse",
            "parallax",
            plates::RINGS.name(),
            plates::EARTHRISE.name(),
            plates::METEORS.name(),
            plates::TRANSIT.name(),
            plates::SPIRAL.name(),
        ];
        for theme in [
            "Orbit",
            "Moon Light",
            "Reach Blue",
            "Corona",
            "Parallax",
            "Dracula",
        ] {
            for setting in signatures {
                assert!(moves(setting, theme), "{setting} under {theme}");
                assert!(motion_hint(setting, theme).is_some());
            }
            for setting in ["off", "", "ice", "orbit", "dusk", "other"] {
                assert!(!moves(setting, theme), "{setting} under {theme}");
            }
        }
        for theme in [
            "Orbit",
            "Moon",
            "Reach",
            "Reach Blue",
            "Corona Light",
            "Parallax Light",
        ] {
            assert!(moves("theme", theme), "{theme}'s own scene");
        }
        assert!(!moves("theme", "Copper"));
        let last = plates::PLATES[plates::PLATES.len() - 1].name();
        assert_eq!(step_scene("theme", -1), last);
        assert_eq!(step_scene(last, 1), "theme");
        assert_eq!(step_strength(0.8, 1), 0.8);
        assert_eq!(step_strength(0.05, -1), 0.05);
        assert_eq!(step_strength(0.25, 1), 0.3);
    }

    #[test]
    fn satellite_starts_at_printed_glint_and_tracks_the_original_ellipse() {
        for aspect in [0.35, 0.75, 1., 1.65, 2.4, 3.5] {
            let (cx, cy, r, tilt) = planet_frame(Scene::Ring, aspect);
            let (sin, cos) = tilt.sin_cos();
            let (x, y, _) = satellite(aspect, 0.);
            let (gx, gy) = ring_point(GLINT_ANGLE, tilt);
            assert!((x - cx - r * gx).hypot(y - cy - r * gy) < 1e-5);
            for i in 0..720 {
                let (x, y, behind) = satellite(aspect, i as f32 / 720.);
                let (u, v) = ((x - cx) / r, (y - cy) / r);
                let (dx, dy) = (u * cos + v * sin, v * cos - u * sin);
                assert!((dx.hypot(dy / SAT_FLAT) - ORBIT_A).abs() < 1e-4);
                if dy < 0. && u.hypot(v) < 1. {
                    assert!(behind);
                }
            }
        }
    }

    #[test]
    fn moving_ring_has_one_highlight_in_a_bounded_texture() {
        let mut look = Look::of(Scene::Ring, &univrs_core::theme::builtin()[0]);
        let slice = Slice {
            window: (960, 540),
            origin: (0, 0),
            size: (960, 540),
        };
        let still = render(look, slice);
        look.moving_ring = true;
        let base = render(look, slice);
        let (x, y, _) = satellite(960. / 540., 0.);
        let mut changed = 0;
        for (i, (a, b)) in still
            .as_chunks::<4>()
            .0
            .iter()
            .zip(base.as_chunks::<4>().0)
            .enumerate()
        {
            if a != b {
                let dx = (i % 960) as f32 / 540. - x;
                let dy = (i / 960) as f32 / 540. - y;
                assert!(dx.abs().max(dy.abs()) < GLINT_WIDTH * 0.5 + 0.005);
                changed += 1;
            }
        }
        assert!(changed > 100);
        let (n, pixels) = glint_texture(&look, 4320);
        assert!(n <= 351 && pixels.len() == (n * n * 4) as usize);
        assert_eq!(pixels[3], 0);
        assert_eq!(pixels[pixels.len() / 2 + 1], 255);
    }

    #[test]
    fn lights_are_bounded_and_other_scenes_are_idle() {
        // The ring's light is a satellite, painted its own way.
        for scene in Scene::family().filter(|s| *s != Scene::Ring) {
            for aspect in [0.035, 0.22, 1., 3.5] {
                let mut count = 0;
                for i in 0..120 {
                    let mut n = 0;
                    flecks(scene, aspect, i as f32 / 120., |x, y, d, a| {
                        assert!(
                            x.is_finite() && y.is_finite() && d > 0. && (0.0..=1.).contains(&a)
                        );
                        n += 1;
                    });
                    assert!(n <= 121);
                    count += n;
                }
                assert_eq!(count > 0, animated(scene), "{}", scene.name());
            }
        }
    }
}
