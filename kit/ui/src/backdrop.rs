//! Backdrops: a painted scene behind the terminal's text, printed as ordered
//! dither in a few colours. Every theme has one, painted in that theme's own
//! colours, so changing theme changes the picture. Made once per layout off
//! the UI thread; nothing moves, so it costs nothing after that.

use gpui::RenderImage;
use std::sync::Arc;
use univrs_core::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene {
    /// A ringed planet low in the corner, its rings sweeping up the pane.
    Orbit,
    /// A planet's edge at dawn: a streak of light under a rim of sky.
    Horizon,
    /// Layered ridges under a sunset.
    Dusk,
    /// Curtains of light over a dark sky.
    Aurora,
    /// Smoke drifting through the accent colour.
    Drift,
    /// Sparks rising off a low glow.
    Embers,
    /// Faceted ice peaks under a cold sky.
    Ice,
    /// A trail map's contour lines.
    Contours,
    /// Stars, a band of galaxy and a crescent moon.
    Night,
    /// Two sets of ripples crossing.
    Ripples,
    /// Ink-wash mountains in mist.
    Ink,
    /// Radio rings and a waveform.
    Signal,
    /// The planet with one slender orbit around it and a glint, like the icon.
    Ring,
    /// A cratered crescent with faint earthshine on the night side.
    Moon,
    /// A shooting star low in the frame, its tail thinning up and away.
    Comet,
    /// A scene an app brings of its own.
    Own(&'static OwnScene),
}

/// A scene only one app offers: the app paints it, the kit prints it as it
/// does Moon's and the comet.
pub struct OwnScene {
    /// As written in the app's settings.
    pub name: &'static str,
    /// As shown in Settings.
    pub label: &'static str,
    /// The colour of the dot at (x, y), both 0..1, for an image `aspect`
    /// wide. The last argument is the dot's dither threshold, 0..1.
    pub dot: fn(&Look, f32, f32, f32, f32) -> Rgb,
}

// A scene is its name.
impl PartialEq for OwnScene {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for OwnScene {}

impl std::hash::Hash for OwnScene {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl std::fmt::Debug for OwnScene {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

impl Scene {
    pub const ALL: [Scene; 13] = [
        Scene::Orbit,
        Scene::Horizon,
        Scene::Dusk,
        Scene::Aurora,
        Scene::Drift,
        Scene::Embers,
        Scene::Ice,
        Scene::Contours,
        Scene::Night,
        Scene::Ripples,
        Scene::Ink,
        Scene::Signal,
        Scene::Ring,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Scene::Orbit => "orbit",
            Scene::Horizon => "horizon",
            Scene::Dusk => "dusk",
            Scene::Aurora => "aurora",
            Scene::Drift => "drift",
            Scene::Embers => "embers",
            Scene::Ice => "ice",
            Scene::Contours => "contours",
            Scene::Night => "night",
            Scene::Ripples => "ripples",
            Scene::Ink => "ink",
            Scene::Signal => "signal",
            Scene::Ring => "ring",
            Scene::Moon => "moon",
            Scene::Comet => "comet",
            Scene::Own(own) => own.name,
        }
    }

    /// The name shown in Settings.
    pub fn label(self) -> &'static str {
        match self {
            Scene::Orbit => "Saturn",
            Scene::Horizon => "Horizon",
            Scene::Dusk => "Dusk",
            Scene::Aurora => "Aurora",
            Scene::Drift => "Drift",
            Scene::Embers => "Embers",
            Scene::Ice => "Ice",
            Scene::Contours => "Contours",
            Scene::Night => "Night sky",
            Scene::Ripples => "Ripples",
            Scene::Ink => "Ink wash",
            Scene::Signal => "Signal",
            Scene::Ring => "Orbit ring",
            Scene::Moon => "Lunar crescent",
            Scene::Comet => "Shooting star",
            Scene::Own(own) => own.label,
        }
    }

    pub fn from_name(s: &str) -> Option<Scene> {
        Scene::ALL
            .into_iter()
            .chain([Scene::Moon, Scene::Comet])
            .find(|sc| sc.name() == s)
    }

    /// The scene that suits a theme: each original has its own, the
    /// community favourites are hand-picked, and any other theme gets a
    /// steady pick from its name.
    pub fn for_theme(name: &str) -> Scene {
        if name.eq_ignore_ascii_case("Moon") || name.eq_ignore_ascii_case("Moon Light") {
            return Scene::Moon;
        }
        if ["Reach", "Reach Light", "Reach Blue"]
            .iter()
            .any(|r| name.eq_ignore_ascii_case(r))
        {
            return Scene::Comet;
        }
        match name {
            "Orbit" | "Orbit Light" => Scene::Ring,
            "Copper" | "One Dark" => Scene::Horizon,
            "Ember" => Scene::Embers,
            "Glacier" | "Nord" => Scene::Ice,
            "Moss" | "Everforest" => Scene::Contours,
            "Midnight" | "Tokyo Night" => Scene::Night,
            "Mono" | "Solarized Dark" => Scene::Ripples,
            "Paper" | "Catppuccin Latte" | "Kanagawa" => Scene::Ink,
            "Signal" => Scene::Signal,
            "Dusk" | "Gruvbox Dark" => Scene::Dusk,
            "Catppuccin Mocha" => Scene::Aurora,
            "Dracula" | "Rosé Pine" => Scene::Drift,
            _ => {
                let h = name
                    .bytes()
                    .fold(5381u32, |a, b| a.wrapping_mul(33) ^ b as u32);
                Scene::ALL[h as usize % Scene::ALL.len()]
            }
        }
    }
}

/// What to paint: a scene and the colours it's painted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub scene: Scene,
    /// The darkest tone (the terminal's background).
    pub deep: u32,
    /// The sky: the theme's blue, pushed toward the background.
    pub sky: u32,
    /// The light itself: the theme's accent.
    pub glow: u32,
    /// Its hottest core: the accent toward the foreground.
    pub hot: u32,
    /// The rim of the sky, and aurora curtains: the theme's info and cyan.
    pub rim: u32,
    pub aura: u32,
    /// A rare second tint: the theme's magenta.
    pub tint: u32,
    /// Light themes print the scene as coloured ink on this paper.
    pub paper: Option<u32>,
}

impl Look {
    /// `setting` is "theme" for the theme's own scene, or a scene's name.
    pub fn new(setting: &str, theme: &Theme) -> Option<Look> {
        let scene = match setting {
            "off" | "" => return None,
            "theme" => Scene::for_theme(&theme.name),
            s => Scene::from_name(s)?,
        };
        Some(Look::of(scene, theme))
    }

    /// `scene` in `theme`'s colours.
    pub fn of(scene: Scene, theme: &Theme) -> Look {
        let c = |r: univrs_core::Rgb| u32::from_be_bytes([0, r.r, r.g, r.b]);
        // A light theme's scene is painted at night, then printed on its paper.
        let deep = if theme.light {
            theme.ui.fg.mix(univrs_core::Rgb::hex(0x000000), 0.8)
        } else {
            theme.terminal.background
        };
        let n = &theme.terminal.normal;
        Look {
            scene,
            deep: c(deep),
            sky: c(n[4].mix(deep, 0.72)),
            glow: c(theme.ui.accent),
            hot: c(theme.ui.accent.mix(theme.ui.fg, 0.55)),
            rim: c(theme.ui.info),
            aura: c(n[6]),
            tint: c(n[5]),
            paper: theme.light.then(|| c(theme.terminal.background)),
        }
    }
}

/// Where a pane's slice sits in the window, in device pixels: the window's
/// size, then the slice's origin and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slice {
    pub window: (u32, u32),
    pub origin: (u32, u32),
    pub size: (u32, u32),
}

/// A slice as an image GPUI can draw.
pub fn image(look: Look, slice: Slice) -> Option<Arc<RenderImage>> {
    let (w, h) = slice.size;
    let buf = image::RgbaImage::from_raw(w, h, render(look, slice))?;
    Some(Arc::new(RenderImage::new([image::Frame::new(buf)])))
}

// ── painting ─────────────────────────────────────────────────────────────
//
// The helpers an app's own scene needs too are public.

/// Red, green and blue, 0..1.
pub type Rgb = [f32; 3];

pub fn rgb(h: u32) -> Rgb {
    [
        ((h >> 16) & 0xff) as f32 / 255.0,
        ((h >> 8) & 0xff) as f32 / 255.0,
        (h & 0xff) as f32 / 255.0,
    ]
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn scale(a: Rgb, k: f32) -> Rgb {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn add(a: Rgb, b: Rgb) -> Rgb {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub const WHITE: Rgb = [1.0, 1.0, 1.0];

/// 0 below `e0`, 1 above `e1`, eased between.
pub fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from p to the segment a–b.
fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / (vx * vx + vy * vy).max(1e-9)).clamp(0.0, 1.0);
    let (dx, dy) = (p.0 - a.0 - vx * t, p.1 - a.1 - vy * t);
    ((dx * dx + dy * dy).sqrt(), t)
}

fn grad(stops: &[(f32, Rgb)], t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if t <= b {
            let f = if b > a { (t - a) / (b - a) } else { 0.0 };
            return mix(ca, cb, f);
        }
    }
    stops.last().map_or([0.0; 3], |s| s.1)
}

/// A steady random number, 0..1, for a grid cell.
pub fn hash(ix: i64, iy: i64, seed: i64) -> f32 {
    let mut h = (ix.wrapping_mul(374_761_393))
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h & 0xffff) as f32 / 65535.0
}

fn vnoise(x: f32, y: f32, seed: i64) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (ix, iy) = (ix as i64, iy as i64);
    let a = hash(ix, iy, seed);
    let b = hash(ix + 1, iy, seed);
    let c = hash(ix, iy + 1, seed);
    let d = hash(ix + 1, iy + 1, seed);
    (a * (1.0 - fx) + b * fx) * (1.0 - fy) + (c * (1.0 - fx) + d * fx) * fy
}

/// Layered noise, 0..1.
pub fn fbm(x: f32, y: f32, seed: i64, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut total, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves {
        sum += amp * vnoise(x * f, y * f, seed + o as i64);
        total += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    sum / total
}

/// The colour at (x, y), both 0..1, for an image `aspect` wide.
fn shade(look: &Look, x: f32, y: f32, aspect: f32) -> Rgb {
    let rot = |ang: f32| {
        let (s, c) = ang.sin_cos();
        let (px, py) = ((x - 0.5) * aspect, y - 0.5);
        (px * c + py * s, -px * s + py * c)
    };
    let deep = rgb(look.deep);
    let sky = rgb(look.sky);
    let glow = rgb(look.glow);
    let hot = rgb(look.hot);
    match look.scene {
        Scene::Horizon => {
            let (u, v) = rot(-0.42);
            let warp = fbm(u * 1.5, v * 1.5, 11, 4);
            // The light crosses the lower right, away from where text starts.
            let v2 = v - 0.14 + 0.05 * (u * 2.2).sin() + 0.08 * (warp - 0.5);
            let streak = fbm(u * 2.0, v2 * 38.0, 21, 5);
            let streak2 = fbm(u * 1.2, v2 * 14.0, 31, 4);
            let band = (-(v2 / 0.09).powi(2)).exp();
            let hotline = (-((v2 - 0.01) / 0.025).powi(2)).exp();
            let base = if v2 > 0.0 {
                let ground = mix(deep, glow, 0.08);
                scale(
                    grad(&[(0.0, ground), (1.0, scale(deep, 0.5))], v2 * 3.0),
                    0.7 + 0.6 * streak2,
                )
            } else {
                let t = -v2 * 1.4 + 0.25 * (fbm(u * 2.0, v * 2.0, 41, 4) - 0.5) + 0.3;
                scale(
                    grad(
                        &[
                            (0.0, mix(sky, rgb(look.rim), 0.25)),
                            (0.35, sky),
                            (0.7, mix(sky, deep, 0.6)),
                            (1.0, scale(deep, 0.6)),
                        ],
                        t,
                    ),
                    0.75 + 0.5 * fbm(u * 3.0, v * 10.0, 51, 4),
                )
            };
            let rim = (-((v2 + 0.05) / 0.06).powi(2)).exp() * (0.5 + 0.8 * streak2);
            let base = add(base, scale(rgb(look.rim), rim * 0.55));
            let t = band * (0.45 + 0.9 * streak) * (0.6 + 0.6 * streak2) + hotline * 0.55 * streak;
            let fire = grad(
                &[
                    (0.0, scale(deep, 0.4)),
                    (0.25, mix(deep, glow, 0.35)),
                    (0.5, scale(glow, 0.8)),
                    (0.72, glow),
                    (0.88, hot),
                    (1.0, mix(hot, WHITE, 0.7)),
                ],
                t,
            );
            mix(
                scale(base, 1.0 - t.clamp(0.0, 1.0)),
                fire,
                (t * 1.3).clamp(0.0, 1.0),
            )
        }
        Scene::Dusk => {
            let sky_t = y * 1.15 + 0.08 * (fbm(x * 3.0, y * 12.0, 5, 4) - 0.5);
            let mut c = grad(
                &[
                    (0.0, scale(deep, 0.8)),
                    (0.38, sky),
                    (0.6, mix(sky, glow, 0.6)),
                    (0.72, glow),
                    (0.85, hot),
                ],
                sky_t,
            );
            // The sun, low on the far ridge, in thin bands of haze.
            let (sx, sy) = ((x - 0.7) * aspect, y - 0.6);
            let d = (sx * sx + sy * sy).sqrt();
            let halo = (-d / 0.16).exp() * 0.8;
            let bands = 0.75 + 0.25 * ((y * 140.0).sin() * 0.5 + 0.5);
            c = add(c, scale(mix(glow, hot, 0.5), halo * bands));
            if d < 0.075 {
                c = mix(
                    c,
                    mix(hot, WHITE, 0.35),
                    ((0.075 - d) / 0.01).min(1.0) * bands,
                );
            }
            let ridges = [
                (0.6, 0.07, 0.55, 0.5),
                (0.7, 0.06, 0.7, 0.3),
                (0.82, 0.05, 0.85, 0.0),
            ];
            for (i, (base, amp, dark, haze)) in ridges.into_iter().enumerate() {
                let n = fbm(x * (2.5 + i as f32), i as f32 * 3.1, 60 + i as i64, 6);
                let ridge = base - amp * (n - 0.3) * 2.0;
                if y > ridge {
                    let col = mix(mix(sky, rgb(look.tint), 0.15), deep, dark);
                    let layer = grad(&[(0.0, col), (1.0, scale(deep, 0.5))], (y - ridge) * 3.0);
                    c = mix(scale(c, haze * 0.5), layer, 1.0 - haze);
                }
            }
            c
        }
        Scene::Aurora => {
            let base = grad(&[(0.0, scale(deep, 0.6)), (1.0, mix(deep, sky, 0.5))], y);
            let aura = rgb(look.aura);
            let w = fbm(x * 2.0, y * 0.8, 71, 4);
            let centre = 0.56 + 0.13 * (x * 5.5 + w * 4.0).sin();
            let curtain =
                (-(y - centre).max(0.0) / 0.05).exp() * (-(centre - y).max(0.0) / 0.22).exp();
            let rays = fbm(x * 60.0 + w * 8.0, y * 1.5, 81, 4);
            let t = curtain * (0.35 + 0.9 * rays);
            let col = grad(
                &[
                    (0.0, [0.0; 3]),
                    (0.3, mix(aura, deep, 0.65)),
                    (0.6, aura),
                    (0.85, mix(aura, WHITE, 0.55)),
                    (1.0, mix(aura, WHITE, 0.85)),
                ],
                t,
            );
            let tint = scale(
                rgb(look.tint),
                (-(centre - 0.12 - y).max(0.0) / 0.08).exp() * curtain * 0.3,
            );
            add(add(base, scale(col, (t * 1.4).clamp(0.0, 1.0))), tint)
        }
        // Printed per dot in `saturn_dot`.
        Scene::Orbit | Scene::Ring | Scene::Moon | Scene::Comet | Scene::Own(_) => deep,
        Scene::Embers => {
            let px = x * aspect;
            let rise = (-(1.0 - y) / 0.17).exp() * (0.5 + 0.5 * fbm(px * 2.5, y * 1.5, 111, 4));
            let shimmer = 0.8 + 0.2 * fbm(px * 14.0, y * 2.5, 121, 3);
            let c = grad(
                &[
                    (0.0, scale(deep, 0.7)),
                    (0.35, mix(deep, glow, 0.22)),
                    (0.75, glow),
                    (1.0, hot),
                ],
                rise * shimmer * 1.15,
            );
            // Sparks: short streaks drifting up and right, thicker near the glow.
            let cell = 0.04;
            let (gx, gy) = (px / cell, y / cell);
            let mut spark = 0.0f32;
            for oy in -1..=1 {
                for ox in -1..=1 {
                    let (ix, iy) = (gx.floor() as i64 + ox, gy.floor() as i64 + oy);
                    let sy = (iy as f32 + hash(ix, iy, 132)) * cell;
                    if hash(ix, iy, 131) > 0.015 + 0.3 * sy.clamp(0.0, 1.0).powi(4) {
                        continue;
                    }
                    let sx = (ix as f32 + hash(ix, iy, 133)) * cell;
                    let len = 0.01 + 0.028 * hash(ix, iy, 134);
                    let head = (sx + len * 0.4, sy - len);
                    let (d, t) = seg_dist((px, y), (sx, sy), head);
                    let b = (0.35 + 0.65 * hash(ix, iy, 135)) * (0.25 + 0.75 * t);
                    spark = spark.max(b * (-(d / 0.0035).powi(2)).exp());
                }
            }
            add(c, scale(mix(glow, hot, 0.6), spark * 1.3))
        }
        Scene::Ice => {
            let px = x * aspect;
            let rim = rgb(look.rim);
            let mut c = grad(
                &[
                    (0.0, scale(deep, 0.7)),
                    (0.5, mix(deep, sky, 0.6)),
                    (0.78, mix(sky, rim, 0.3)),
                ],
                y,
            );
            // Three ranges of jagged peaks, far to near, lit from the right:
            // snow bright at the ridges, fading into shadow below.
            for (base, amp, width, seed, haze) in [
                (0.6, 0.14, 0.24, 141i64, 0.62f32),
                (0.74, 0.15, 0.33, 151, 0.32),
                (0.89, 0.12, 0.46, 157, 0.0),
            ] {
                let k0 = (px / width).floor() as i64;
                let mut best = (f32::MAX, 0.0f32, 0.0f32);
                for k in k0 - 4..=k0 + 4 {
                    let peak_x = (k as f32 + 0.15 + 0.7 * hash(k, 0, seed)) * width;
                    let peak_y = base - amp * (0.25 + 0.75 * hash(k, 1, seed).powf(1.5));
                    let slope = 0.6 + 1.3 * hash(k, 2, seed);
                    let top = peak_y + slope * (px - peak_x).abs();
                    if top < best.0 {
                        best = (top, peak_x, peak_y);
                    }
                }
                let (top, peak_x, peak_y) = best;
                let top = top + 0.02 * (fbm(px * 9.0, 0.5, seed + 7, 4) - 0.5);
                if y > top {
                    let lit = px - peak_x > -(y - peak_y) * 0.35;
                    let tex = fbm(px * 10.0 + y * 6.0, y * 34.0, seed + 3, 3);
                    let below = y - top;
                    let face = if lit {
                        scale(
                            mix(rim, WHITE, 0.3),
                            (0.2 + 0.6 * (-below / 0.07).exp()) * (0.7 + 0.3 * tex),
                        )
                    } else {
                        scale(mix(sky, deep, 0.55), 0.6 + 0.3 * tex)
                    };
                    let face = mix(face, scale(deep, 0.6), (below * 2.2).min(1.0));
                    c = mix(face, c, haze);
                }
            }
            c
        }
        Scene::Contours => {
            let px = x * aspect;
            let hill = |px: f32, y: f32| {
                fbm(px * 1.3, y * 1.3, 161, 5)
                    + 0.35 * (-((px - aspect * 0.78).powi(2) + (y - 0.72).powi(2)) / 0.16).exp()
            };
            let h = hill(px, y);
            let e = 0.002;
            let (gx, gy) = ((hill(px + e, y) - h) / e, (hill(px, y + e) - h) / e);
            let g = (gx * gx + gy * gy).sqrt().max(0.05);
            let n = 22.0;
            let f = h * n;
            let index = (f.round() as i64).rem_euclid(5) == 0;
            let dist = (f - f.round()).abs() / (n * g);
            let w = if index { 0.0026 } else { 0.0016 };
            let line = (-(dist / w).powi(2)).exp() * if index { 1.0 } else { 0.7 };
            let fill = grad(&[(0.0, scale(deep, 0.7)), (1.0, mix(deep, sky, 0.6))], h);
            let fade = smooth(0.25, 0.95, x * 0.55 + y * 0.65);
            let ink = if index {
                mix(glow, hot, 0.3)
            } else {
                mix(deep, glow, 0.7)
            };
            mix(fill, ink, line * fade)
        }
        Scene::Night => {
            let px = x * aspect;
            let aura = rgb(look.aura);
            let mut c = grad(&[(0.0, scale(deep, 0.6)), (1.0, mix(deep, sky, 0.55))], y);
            // The galaxy: a cloudy band with dark dust lanes.
            let (u, v) = rot(0.5);
            let cloud = fbm(u * 3.0, v * 3.0, 171, 5);
            let band = (-(v / 0.16).powi(2)).exp();
            let dust = smooth(0.5, 0.68, fbm(u * 6.0 + 3.0, v * 9.0, 181, 4));
            let g = band * (0.3 + 0.8 * cloud) * (1.0 - 0.75 * dust * band);
            c = add(
                c,
                scale(mix(aura, rgb(look.tint), 0.3 + 0.3 * cloud), g * 0.42),
            );
            let cell = 0.0065;
            let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
            if hash(ix, iy, 191) < 0.016 + 0.05 * band {
                let b = 0.3 + 0.7 * hash(ix, iy, 192).powi(3);
                c = add(c, scale(mix(WHITE, aura, 0.25), b));
            }
            // A crescent moon, low on the right, lit from the right.
            let (mx, my) = (px - (aspect - 0.24), y - 0.74);
            let md = (mx * mx + my * my).sqrt();
            let rm = 0.072;
            let (sx, sy) = (mx + 0.03, my + 0.012);
            let sd = (sx * sx + sy * sy).sqrt();
            let disc = 1.0 - smooth(rm - 0.004, rm, md);
            let lit = smooth(rm * 0.97, rm * 1.03, sd);
            let tex = 0.85 + 0.15 * fbm(mx * 40.0, my * 40.0, 201, 3);
            let moon = mix(mix(deep, sky, 0.6), scale(mix(hot, WHITE, 0.55), tex), lit);
            c = mix(c, moon, disc);
            add(
                c,
                scale(
                    hot,
                    (-(md - rm).max(0.0) / 0.05).exp() * 0.12 * (1.0 - disc),
                ),
            )
        }
        Scene::Ripples => {
            let px = x * aspect;
            let ring = |cx: f32, cy: f32, k: f32| {
                let d = ((px - cx).powi(2) + (y - cy).powi(2)).sqrt();
                (0.5 + 0.5 * (d * k).cos()) * (-d / 0.55).exp()
            };
            let w = ring(aspect * 0.86, 1.08, 70.0) + ring(aspect * 1.08, 0.6, 77.0);
            let t = (w * 0.8).clamp(0.0, 1.0);
            grad(
                &[
                    (0.0, scale(deep, 0.7)),
                    (0.5, mix(deep, hot, 0.22)),
                    (1.0, mix(deep, hot, 0.75)),
                ],
                t * t,
            )
        }
        Scene::Ink => {
            // Painted as light on dark; on paper the light becomes ink.
            // `a` is how much ink lies on the paper, 0 to 1.
            let px = x * aspect;
            let mut a = 0.0f32;
            for (i, (base, amp, strength)) in [
                (0.5, 0.16, 0.4),
                (0.61, 0.15, 0.55),
                (0.72, 0.13, 0.75),
                (0.86, 0.1, 0.95),
            ]
            .into_iter()
            .enumerate()
            {
                let i32_ = i as f32;
                let n = fbm(px * (1.4 + i32_ * 0.6), i32_ * 7.3, 221 + i as i64, 6);
                let ridge = base - amp * (n - 0.3) * 2.0;
                if y > ridge {
                    let brush = 0.75 + 0.25 * fbm(px * 22.0, y * 70.0, 231 + i as i64, 3);
                    let wash = strength * (-(y - ridge) / (0.08 + 0.04 * i32_)).exp() * brush;
                    // Mist at the foot of each ridge hides what's behind.
                    a = a * (0.3 + 0.7 * wash) + (1.0 - a) * wash;
                }
            }
            let (sx, sy) = (px - (aspect - 0.5), y - 0.34);
            let sun = (1.0 - smooth(0.054, 0.06, (sx * sx + sy * sy).sqrt())) * (1.0 - a);
            if let Some(paper) = look.paper {
                // Slate ink straight onto the paper, and a vermilion-ish sun
                // in the accent (this scene skips `ink`).
                let paper = rgb(paper);
                let wash = mix(paper, mix(deep, sky, 0.35), a * 0.8);
                return mix(wash, mix(glow, paper, 0.1), sun * 0.9);
            }
            let hue = mix(sky, WHITE, 0.85);
            let v = 0.18 * smooth(0.0, 0.05, a) + 0.45 * a;
            mix(scale(hue, v), scale(glow, 0.9), sun)
        }
        Scene::Signal => {
            let px = x * aspect;
            let (dx, dy) = (px - (aspect + 0.04), y - 1.06);
            let r = (dx * dx + dy * dy).sqrt();
            let ang = dy.atan2(dx);
            let sp = 0.075;
            let k = (r / sp).round();
            let on = smooth(0.42, 0.5, fbm(ang * 6.0, k * 1.7, 211, 3));
            let rings = (-((r - k * sp) / 0.0022).powi(2)).exp() * on * (-r / 0.9).exp();
            let base = grad(
                &[(0.0, scale(deep, 0.7)), (1.0, mix(deep, sky, 0.5))],
                1.0 - r * 0.8,
            );
            let c = add(base, scale(mix(glow, rgb(look.rim), 0.3), rings * 0.9));
            // A trace across the lower right, swelling in the middle.
            let env = (-((px - aspect * 0.62) / (aspect * 0.22)).powi(2)).exp();
            let wob = 0.6 + 0.4 * (px * 9.0).sin();
            let wy = 0.84 + 0.045 * env * (px * 55.0).sin() * wob;
            let slope = 0.045 * env * 55.0 * (px * 55.0).cos() * wob;
            let wd = (y - wy).abs() / (1.0 + slope * slope).sqrt();
            let trace = (-(wd / 0.0028).powi(2)).exp() * (0.3 + 0.7 * env);
            add(c, scale(mix(glow, hot, 0.4), trace * 0.9))
        }
        Scene::Drift => {
            let (u, v) = rot(0.18);
            let w = fbm(u * 1.2, v * 1.2, 91, 4);
            let s = fbm(u * 1.6 + w, v * 16.0 + w * 3.0, 101, 6);
            let t = ((s - 0.42) * 2.4).clamp(0.0, 1.0) * (-((v + 0.05) / 0.28).powi(2)).exp();
            grad(
                &[
                    (0.0, scale(deep, 0.7)),
                    (0.35, mix(deep, glow, 0.12)),
                    (0.65, mix(deep, glow, 0.55)),
                    (0.85, glow),
                    (1.0, hot),
                ],
                t,
            )
        }
    }
}

/// Saturn, in height-normalised space: the planet's centre measured from
/// the right edge and the top, its radius, the rings' tilt, how flat they
/// look, and their inner and outer edge in planet radii.
const SAT_C: (f32, f32) = (0.3, 0.98);
const SAT_R: f32 = 0.4;
const SAT_TILT: f32 = 0.36;
const SAT_FLAT: f32 = 0.24;
const SAT_RINGS: (f32, f32) = (1.3, 2.2);
/// The Orbit ring scene's orbit, in planet radii along its long axis.
const ORBIT_A: f32 = 2.6;

/// How much ring there is at `r` planet radii: a faint inner ring, a
/// bright broad one, a dark gap, then the outer ring, all finely banded.
fn ring_density(r: f32) -> f32 {
    let t = (r - SAT_RINGS.0) / (SAT_RINGS.1 - SAT_RINGS.0);
    if !(0.0..=1.0).contains(&t) {
        return 0.0;
    }
    let base = if t < 0.18 {
        0.28
    } else if t < 0.66 {
        0.85
    } else if t < 0.72 {
        0.04
    } else {
        0.6
    };
    let bands = 0.7 + 0.3 * fbm(r * 38.0, 0.5, 241, 3);
    base * bands * smooth(0.0, 0.03, t) * smooth(1.0, 0.97, t)
}

/// One dot of the Saturn scene. `th` is the dot's Bayer threshold (0..1):
/// light is printed as crisp dots, on or off.
fn saturn_dot(look: &Look, x: f32, y: f32, aspect: f32, th: f32) -> Rgb {
    let orbit = look.scene == Scene::Ring;
    let deep = rgb(look.deep);
    let glow = rgb(look.glow);
    let hot = rgb(look.hot);
    let (px, py) = (x * aspect, y);
    let (dx, dy) = ((px - (aspect - SAT_C.0)) / SAT_R, (py - SAT_C.1) / SAT_R);
    let r2 = dx * dx + dy * dy;
    let in_planet = r2 < 1.0;
    // The rings' own plane: u along them, v across (positive is the near side).
    let (s, c) = SAT_TILT.sin_cos();
    let (u, v) = (dx * c + dy * s, -dx * s + dy * c);
    let ring_r = (u * u + (v / SAT_FLAT).powi(2)).sqrt();
    let visible = !in_planet || v > 0.0;
    let ring = if visible && !orbit {
        ring_density(ring_r)
    } else {
        0.0
    };
    // Or one slender orbit, well out from the planet: distance to the
    // ellipse in height units, so the line keeps one weight all round.
    let (oa, ob) = (ORBIT_A, ORBIT_A * SAT_FLAT);
    let e = ((u / oa).powi(2) + (v / ob).powi(2)).sqrt().max(1e-4);
    let gn = ((u / (oa * oa)).powi(2) + (v / (ob * ob)).powi(2)).sqrt() / e;
    let line_d = (e - 1.0).abs() / gn.max(1e-4) * SAT_R;
    let on_orbit = orbit && visible && line_d < 0.0032;
    // Its glint rides the near side, out in open space on the left.
    let (gu, gv) = (oa * 2.3f32.cos(), ob * 2.3f32.sin());
    let (gx, gy) = (gu * c - gv * s, gu * s + gv * c);
    let gd = ((dx - gx).powi(2) + (dy - gy).powi(2)).sqrt() * SAT_R;
    let core = if orbit {
        (-(gd / 0.008).powi(2)).exp()
    } else {
        0.0
    };
    let bloom = if orbit {
        (-(gd / 0.045).powi(2)).exp()
    } else {
        0.0
    };
    // Sunlight from the upper right; the planet's bands follow the rings.
    let l = [0.62f32, -0.6, 0.5];
    let ln = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    let planet = if in_planet {
        let z = (1.0 - r2).max(0.0).sqrt();
        let lam = ((dx * l[0] + dy * l[1] + z * l[2]) / ln).max(0.0);
        let bands = 0.86 + 0.14 * (v * 13.0 + 2.0 * fbm(u * 2.0, v * 7.0, 251, 3)).sin();
        // The rings' shadow: a thin dark band just above the near ring.
        let shade = if orbit {
            1.0
        } else {
            1.0 - 0.6 * (-((v + 0.16) / 0.035).powi(2)).exp()
        };
        (lam.powf(1.3) * bands * shade).min(1.0)
    } else {
        0.0
    };
    // A few faint stars, away from the planet.
    let cell = 0.007;
    let (ix, iy) = ((px / cell).floor() as i64, (py / cell).floor() as i64);
    let star = if !in_planet && ring == 0.0 && hash(ix, iy, 261) < 0.004 {
        0.25 + 0.35 * hash(ix, iy, 262)
    } else {
        0.0
    };
    if let Some(paper) = look.paper {
        // An etching: ink dots in the planet's shadow, copper rings.
        let paper = rgb(paper);
        let ink = mix(deep, paper, 0.42);
        let mut col = paper;
        if in_planet && 0.05 + 0.72 * (1.0 - planet) > th {
            col = ink;
        }
        if ring * 0.75 > th || on_orbit {
            col = mix(glow, paper, 0.15);
        }
        if core + 0.5 * bloom > th.max(0.05) {
            col = mix(glow, paper, 0.3 * (1.0 - core));
        }
        col
    } else {
        let mut col = scale(deep, 0.85);
        if in_planet {
            col = mix(deep, glow, 0.035);
            if planet > th {
                col = mix(glow, hot, ((planet - 0.8) / 0.2).clamp(0.0, 1.0) * 0.55);
            }
        }
        // Rings catch the light evenly, a paler tone than the planet.
        if ring * 0.8 > th {
            col = mix(hot, glow, 0.45);
        } else if ring > 0.0 && in_planet {
            col = scale(col, 0.8);
        }
        if star > th {
            col = scale(mix(hot, WHITE, 0.3), 0.38);
        }
        if on_orbit {
            // Bright on the near side, fading where it swings behind.
            col = if v > 0.0 { hot } else { mix(glow, deep, 0.55) };
        }
        // The glint, printed in dots like the rest: a white core in a warm bloom.
        if core + 0.6 * bloom > th.max(0.05) {
            col = mix(mix(glow, hot, 0.6), WHITE, core.min(1.0) * 0.8);
        }
        col
    }
}

/// Moon's scene, printed dot by dot as Saturn is: a crescent lit from the
/// open side of the picture, its night side a faint disc, a soft halo on
/// the lit limb, and stars across the whole sky. The moon alone: no orbit
/// line, so it reads as the moon and not as Orbit's planet. Craters and seas are fixed on the disc, so
/// the detail stays put across pane sizes and slices.
fn moon_dot(look: &Look, x: f32, y: f32, aspect: f32, threshold: f32) -> Rgb {
    let deep = rgb(look.deep);
    let glow = rgb(look.glow);
    let hot = rgb(look.hot);
    let paper = look.paper.map(rgb);
    let radius = (aspect * 0.25).min(0.36);
    let (px, py) = (x * aspect, y);
    let (dx, dy) = ((px - 0.77 * aspect) / radius, (py - 0.70) / radius);
    let r2 = dx * dx + dy * dy;
    let in_disc = r2 < 1.0;
    // Sunlight from the left and a little behind: a crescent that faces the
    // open side of the window, never the edge that crops it.
    let sun = {
        let s = [-0.86f32, -0.34, -0.12];
        let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
        [s[0] / n, s[1] / n, s[2] / n]
    };

    // A few faint stars, everywhere but on the moon.
    let cell = 0.007;
    let (ix, iy) = ((px / cell).floor() as i64, (py / cell).floor() as i64);
    let star = if !in_disc && hash(ix, iy, 417) < 0.004 {
        0.25 + 0.35 * hash(ix, iy, 418)
    } else {
        0.0
    };

    // The lit limb's halo, just outside the disc.
    let rr = r2.sqrt();
    let halo = if in_disc {
        0.0
    } else {
        let toward = ((dx / rr) * sun[0] + (dy / rr) * sun[1]).max(0.0);
        let h = (-(rr - 1.0) / 0.07).exp() * toward * 0.55;
        if h < 0.03 {
            0.0
        } else {
            h
        }
    };

    // The surface: lit fraction, seas and craters.
    let (lit, night) = if in_disc {
        let z = (1.0 - r2).sqrt();
        let lam = (dx * sun[0] + dy * sun[1] + z * sun[2]).max(0.0);
        let terrain = fbm(dx * 4.3 + 2.0, dy * 4.3, 419, 4);
        let mut albedo = 0.80 + 0.18 * terrain;
        // Seas: broad darker plains, as the real moon's maria.
        let sea = smooth(0.50, 0.62, fbm(dx * 1.6 + 5.0, dy * 1.6 - 1.0, 433, 3));
        albedo -= 0.30 * sea;
        for (cx, cy, size) in [
            (-0.58, -0.30, 0.16),
            (-0.74, 0.18, 0.11),
            (-0.40, -0.64, 0.095),
            (-0.55, 0.46, 0.075),
            (-0.82, -0.12, 0.06),
        ] {
            let cu = (dx - cx) / (size * 0.80);
            let cv = (dy - cy) / size;
            let d = (cu * cu + cv * cv).sqrt();
            let basin = smooth(1.0, 0.56, d);
            let rim = smooth(0.72, 0.96, d) * smooth(1.17, 0.98, d);
            // The rim facing the sun catches it.
            let catch = (cu * sun[0] + cv * sun[1]).max(0.0);
            albedo += rim * (0.06 + 0.26 * catch) - 0.36 * basin;
        }
        (
            (lam.powf(0.9) * albedo * 1.15).min(1.0),
            0.06 * z, // earthshine on the night side
        )
    } else {
        (0.0, 0.0)
    };

    if let Some(paper) = paper {
        // Printed as the dark scene is, in ink: the lit crescent (craters
        // and seas included) in the theme's teal, darker where the light is
        // strongest, and the night side a faint ghost of the disc. Inking
        // the shadow instead, as Saturn's etching does, left a flat dotted
        // disc with no crescent to read.
        let ink = mix(glow, deep, 0.35);
        let mut col = paper;
        if in_disc {
            if night * 0.7 > threshold.max(0.02) {
                col = mix(paper, ink, 0.22);
            }
            if lit > threshold {
                col = mix(paper, ink, 0.30 + 0.45 * smooth(0.0, 0.9, lit));
            }
        }
        if star > threshold.max(0.05) {
            col = mix(glow, paper, 0.45);
        }
        return col;
    }
    let mut col = scale(deep, 0.85);
    if in_disc {
        // The night side: a faint disc, as Saturn's is.
        col = mix(deep, glow, 0.035);
        if night > threshold {
            col = mix(deep, glow, 0.16);
        }
        if lit > threshold {
            let tone = smooth(0.0, 0.9, lit);
            col = scale(mix(glow, hot, (lit * 0.7).min(1.0)), 0.45 + 0.55 * tone);
        }
    } else if halo > threshold.max(0.05) {
        col = mix(glow, deep, 0.55);
    } else if star > threshold.max(0.05) {
        col = scale(mix(hot, WHITE, 0.3), 0.38);
    }
    col
}

/// Reach's scene, printed dot by dot as Saturn and the moon are: a comet low
/// in the frame. A hot core in a soft coma, a shell of light ahead of it, a
/// broad dust tail streaming back in filaments and curving a little, a thin
/// straight ion tail beside it, sparks shed along the way, and stars. Laid
/// out in units of the picture's height and sized to its width, so a narrow
/// dock and a wide window both hold the whole of it.
fn comet_dot(look: &Look, x: f32, y: f32, aspect: f32, threshold: f32) -> Rgb {
    let deep = rgb(look.deep);
    let glow = rgb(look.glow);
    let hot = rgb(look.hot);
    let rim = rgb(look.rim);
    let paper = look.paper.map(rgb);
    let (px, py) = (x * aspect, y);
    // The coma's radius; everything else is measured by it.
    let k = (aspect * 0.25).clamp(0.045, 0.20);
    let hx = aspect * if aspect < 0.12 { 0.5 } else { 0.64 };
    let hy = 0.80;
    let (tx, ty) = (-aspect * 0.12, 0.04);
    let (vx, vy) = (tx - hx, ty - hy);
    let len = (vx * vx + vy * vy).sqrt().max(1e-4);
    let (ux, uy) = (vx / len, vy / len);
    let (rx, ry) = (px - hx, py - hy);
    // s runs back along the tail, d across it; t is s as a share of it.
    let (s, d) = (rx * ux + ry * uy, rx * uy - ry * ux);
    let t = s / len;
    let r = (rx * rx + ry * ry).sqrt();

    // Faint values would light the lowest dither cells everywhere as a
    // regular lattice: below a floor, nothing.
    let floor = |v: f32| if v < 0.045 { 0.0 } else { v.min(1.0) };
    let on_tail = smooth(-0.4 * k, 0.5 * k, s) * (1.0 - t).clamp(0.0, 1.0);

    // Dust: widening as it goes, bent aside, combed into filaments.
    let width = k * (0.34 + 0.62 * t.clamp(0.0, 1.0).powf(0.7));
    let bent = d - 0.55 * k * t.clamp(0.0, 1.0).powi(2);
    let body = (-(bent / width).powi(2)).exp();
    let comb = fbm(bent / (k * 0.16), s * 2.4, 523, 4);
    let wisps = fbm(bent / (k * 0.5) + 7.0, s * 7.0, 541, 4);
    let dust = floor(body * on_tail.powf(1.25) * (0.18 + 1.05 * comb) * (0.55 + 0.75 * wisps));

    // Ion: thin, straight and cooler, on the other side.
    let ion_d = d + 0.30 * k * smooth(0.0, 0.35, t);
    let ion_w = k * (0.05 + 0.10 * t.clamp(0.0, 1.0));
    let ion = floor((-(ion_d / ion_w).powi(2)).exp() * on_tail.powf(0.9) * 0.85);

    // The head: a soft coma, a lit shell ahead of it, a hot core, and the
    // family's glint as four fine spikes.
    let coma = floor((-(r / (k * 0.62)).powi(2)).exp() * 0.95);
    let shell = floor(
        (-((r - k * 0.66) / (k * 0.13)).powi(2)).exp() * 0.42 * smooth(0.25, -0.9, s / r.max(1e-4)),
    );
    let core = (-(r / (k * 0.20)).powi(2)).exp();
    let fine = (k * 0.030).max(0.0024);
    let reach = k * 0.55;
    let spike = |a: f32, b: f32| (-(a.abs() / fine)).exp() * (-(b.abs() / reach)).exp();
    let glint = (spike(rx, ry) + spike(ry, rx)).min(1.0);
    let head = floor((core + 0.85 * glint).min(1.0));

    // Sparks shed into the tail, and stars in the open sky.
    let cell = 0.007;
    let (ix, iy) = ((px / cell).floor() as i64, (py / cell).floor() as i64);
    let near = (-(bent / (width * 1.7)).powi(2)).exp() * on_tail;
    let (fx, fy) = ((px / 0.0042).floor() as i64, (py / 0.0042).floor() as i64);
    let spark = if hash(fx, fy, 531) < 0.022 * near {
        0.35 + 0.5 * hash(fx, fy, 532)
    } else {
        0.0
    };
    let open = near < 0.10 && r > k * 1.3;
    let star = if open && hash(ix, iy, 517) < 0.0045 {
        0.25 + 0.40 * hash(ix, iy, 518)
    } else {
        0.0
    };

    let light = dust.max(coma).max(shell);
    if let Some(paper) = paper {
        // The same light as ink, darker where it is strongest.
        let ink = mix(glow, deep, 0.35);
        let mut col = paper;
        if light > threshold.max(0.03) {
            col = mix(paper, ink, 0.22 + 0.46 * smooth(0.0, 0.9, light));
        }
        if ion > threshold.max(0.05) {
            col = mix(paper, mix(rim, deep, 0.15), 0.62);
        }
        if spark > threshold.max(0.05) {
            col = mix(paper, ink, 0.55);
        }
        if head > threshold {
            col = mix(paper, ink, 0.62 + 0.35 * head);
        }
        if star > threshold.max(0.05) {
            col = mix(glow, paper, 0.45);
        }
        return col;
    }
    let mut col = scale(deep, 0.85);
    if light > threshold.max(0.03) {
        let tone = smooth(0.0, 0.9, light);
        col = scale(mix(glow, hot, (light * 0.5).min(1.0)), 0.38 + 0.62 * tone);
    }
    if ion > threshold.max(0.05) {
        col = scale(mix(rim, hot, 0.35), 0.42 + 0.5 * ion);
    }
    if spark > threshold.max(0.05) {
        col = scale(mix(hot, WHITE, 0.25), 0.35 + 0.5 * spark);
    }
    if head > threshold {
        col = mix(mix(glow, hot, 0.8), WHITE, 0.35 + 0.65 * head);
    }
    if star > threshold.max(0.05) {
        col = scale(mix(hot, WHITE, 0.3), 0.38);
    }
    col
}

/// On a light theme, the night scene's light becomes coloured ink on the
/// theme's paper; its darkness becomes the paper itself.
fn ink(look: &Look, c: Rgb) -> Rgb {
    let Some(paper) = look.paper else {
        return c;
    };
    let lum = c[0].max(c[1]).max(c[2]);
    if lum <= 0.0 {
        return rgb(paper);
    }
    // Softened toward the paper, like ink that soaked in.
    let hue = mix(scale(c, 0.85 / lum), rgb(paper), 0.25);
    let t = ((lum - 0.28) / 0.6).clamp(0.0, 1.0);
    mix(rgb(paper), hue, 0.85 * t * t * (3.0 - 2.0 * t))
}

const BAYER: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];
/// Device pixels per dot, and the colour levels each channel snaps to.
const CELL: u32 = 3;
const LEVELS: f32 = 5.0;

/// A slice of the window-sized scene as BGRA pixels: one sample per dot,
/// snapped to a few levels through an 8×8 Bayer matrix, with a dim gutter
/// between dots. Dots sit on the window's grid, so neighbouring panes line up.
pub fn render(look: Look, slice: Slice) -> Vec<u8> {
    let (ww, wh) = (slice.window.0.max(1) as f32, slice.window.1.max(1) as f32);
    let (x0, y0) = slice.origin;
    let (w, h) = slice.size;
    let mut out = vec![0u8; (w * h * 4) as usize];
    let aspect = ww / wh;
    let moon_paper = look
        .paper
        .filter(|_| matches!(look.scene, Scene::Moon | Scene::Comet | Scene::Own(_)))
        .map(rgb);
    let mut last: Option<((u32, u32), Rgb)> = None;
    for py in 0..h {
        for px in 0..w {
            let (gx, gy) = (x0 + px, y0 + py);
            let cell = (gx / CELL, gy / CELL);
            let q = match last {
                Some((c, q)) if c == cell => q,
                _ => {
                    let x = (cell.0 as f32 + 0.5) * CELL as f32 / ww;
                    let y = (cell.1 as f32 + 0.5) * CELL as f32 / wh;
                    let th =
                        BAYER[(cell.1 % 8) as usize][(cell.0 % 8) as usize] as f32 / 64.0 - 0.5;
                    // Saturn prints each dot itself, on or off.
                    let q = if look.scene == Scene::Moon {
                        moon_dot(&look, x, y, aspect, th + 0.5)
                    } else if look.scene == Scene::Comet {
                        comet_dot(&look, x, y, aspect, th + 0.5)
                    } else if let Scene::Own(own) = look.scene {
                        (own.dot)(&look, x, y, aspect, th + 0.5)
                    } else if matches!(look.scene, Scene::Orbit | Scene::Ring) {
                        saturn_dot(&look, x, y, aspect, th + 0.5).map(|v| v.clamp(0.0, 1.0))
                    } else {
                        let c = shade(&look, x, y, aspect);
                        // Ink wash paints its own paper.
                        let c = if look.scene == Scene::Ink {
                            c
                        } else {
                            ink(&look, c)
                        };
                        c.map(|v| {
                            ((v.clamp(0.0, 1.0) * (LEVELS - 1.0) + 0.5 + th * 0.95).floor()
                                / (LEVELS - 1.0))
                                .clamp(0.0, 1.0)
                        })
                    };
                    last = Some((cell, q));
                    q
                }
            };
            let gutter = if gx % CELL == CELL - 1 || gy % CELL == CELL - 1 {
                0.6
            } else {
                1.0
            };
            // The white of the lunar print stays clean between dots.
            let q = match moon_paper {
                Some(paper) => mix(paper, q, gutter),
                None => scale(q, gutter),
            };
            let i = ((py * w + px) * 4) as usize;
            out[i] = (q[2] * 255.0) as u8;
            out[i + 1] = (q[1] * 255.0) as u8;
            out[i + 2] = (q[0] * 255.0) as u8;
            out[i + 3] = 255;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use univrs_core::theme::builtin;

    fn theme(name: &str) -> Theme {
        builtin().into_iter().find(|t| t.name == name).unwrap()
    }

    fn copper_look(setting: &str) -> Look {
        Look::new(setting, &theme("Copper")).unwrap()
    }

    fn whole(w: u32, h: u32) -> Slice {
        Slice {
            window: (w, h),
            origin: (0, 0),
            size: (w, h),
        }
    }

    #[test]
    fn every_scene_fills_the_frame_with_light_and_dark() {
        for scene in Scene::ALL {
            let px = render(copper_look(scene.name()), whole(64, 36));
            assert_eq!(px.len(), 64 * 36 * 4);
            assert!(px.chunks(4).all(|p| p[3] == 255));
            let lum: Vec<u32> = px
                .chunks(4)
                .map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32)
                .collect();
            assert!(lum.iter().max() > lum.iter().min());
        }
    }

    #[test]
    fn comet_prints_a_head_brighter_than_its_sky() {
        for name in ["Orbit", "Orbit Light"] {
            let look = Look::new("comet", &theme(name)).unwrap();
            let (w, h) = (120u32, 400u32);
            let px = render(look, whole(w, h));
            let lum = |x: u32, y: u32| {
                let i = ((y * w + x) * 4) as usize;
                px[i] as i32 + px[i + 1] as i32 + px[i + 2] as i32
            };
            let sky = lum(6, 390);
            // Around the head: some dot differs strongly from the empty sky.
            let (hx, hy) = ((w as f32 * 0.64) as u32, (h as f32 * 0.80) as u32);
            let mut most = 0;
            for y in hy - 4..hy + 4 {
                for x in hx - 4..hx + 4 {
                    most = most.max((lum(x, y) - sky).abs());
                }
            }
            assert!(most > 120, "{name}: head barely visible ({most})");
        }
    }

    #[test]
    fn slices_line_up_with_the_whole() {
        let look = copper_look("horizon");
        let part = Slice {
            window: (90, 60),
            origin: (31, 17),
            size: (20, 10),
        };
        let (a, b) = (render(look, whole(90, 60)), render(look, part));
        for y in 0..10u32 {
            for x in 0..20u32 {
                let i = ((y * 20 + x) * 4) as usize;
                let j = (((y + 17) * 90 + x + 31) * 4) as usize;
                assert_eq!(b[i..i + 4], a[j..j + 4]);
            }
        }
    }

    #[test]
    fn each_theme_paints_its_own_picture() {
        let a = Look::new("theme", &theme("Copper")).unwrap();
        let b = Look::new("theme", &theme("Glacier")).unwrap();
        assert_ne!(a, b);
        assert_eq!(a.scene, Scene::Horizon);
        assert_eq!(Look::new("off", &theme("Copper")), None);
        assert_eq!(Look::new("nonsense", &theme("Copper")), None);
        let orbit = Look::new("theme", &theme("Orbit")).unwrap();
        assert_eq!(orbit.scene, Scene::Ring);
        for theme in univrs_core::theme::moon_themes() {
            let look = Look::new("theme", &theme).unwrap();
            assert_eq!(look.scene, Scene::Moon);
            let pixels = render(look, whole(160, 100));
            assert_ne!(pixels, render(orbit, whole(160, 100)));
            assert!(pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3] != pixels[..3]));
        }
        // Imported themes get a steady pick.
        assert_eq!(
            Scene::for_theme("Someone's Theme"),
            Scene::for_theme("Someone's Theme")
        );
    }
}

/// `BACKDROP_PREVIEW=<dir> cargo test --release -p orbit backdrop_preview -- --ignored`
/// writes every theme's scene to <dir> as PPM, for judging the art.
#[cfg(test)]
mod preview {
    use super::*;

    #[test]
    #[ignore]
    fn backdrop_preview() {
        let Ok(dir) = std::env::var("BACKDROP_PREVIEW") else {
            return;
        };
        let mut themes = univrs_core::theme::builtin();
        themes.extend(univrs_core::theme_import::popular());
        let (w, h) = (960u32, 600u32);
        let mut jobs: Vec<(String, Look)> = themes
            .iter()
            .filter_map(|t| Some((t.name.clone(), Look::new("theme", t)?)))
            .collect();
        for t in themes.iter().filter(|t| t.name.starts_with("Orbit")) {
            jobs.push((format!("{} ring", t.name), Look::new("ring", t).unwrap()));
        }
        for (name, look) in jobs {
            let px = render(
                look,
                Slice {
                    window: (w, h),
                    origin: (0, 0),
                    size: (w, h),
                },
            );
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            for p in px.chunks(4) {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            std::fs::write(format!("{dir}/{}.ppm", name.replace(' ', "_")), out).unwrap();
        }
    }
}
