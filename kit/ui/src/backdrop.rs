//! Backdrops: a painted scene behind the terminal's text, printed as ordered
//! dither in a few colours. Every theme has one, painted in that theme's own
//! colours, so changing theme changes the picture. Made once per layout off
//! the UI thread. Optional motion is drawn separately over this cached print.

mod motion;
use gpui::RenderImage;
pub use motion::{
    animated, motion_hint, moves, paint_live, paint_motion, paint_satellite, scene_label, scene_of,
    step_scene, step_strength,
};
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

mod corona;
pub use corona::ECLIPSE;
pub mod plates;
pub const PARALLAX: Scene = Scene::Own(&OwnScene {
    name: "parallax",
    label: "Parallax",
    dot: parallax_dot,
});
fn parallax_dot(look: &Look, x: f32, y: f32, aspect: f32, _: f32) -> Rgb {
    static ART: std::sync::OnceLock<image::RgbImage> = std::sync::OnceLock::new();
    let art = ART.get_or_init(|| {
        image::load_from_memory(include_bytes!("../../assets/backdrops/parallax.png"))
            .expect("bundled Parallax PNG")
            .into_rgb8()
    });
    let ratio = art.width() as f32 / art.height() as f32;
    let u = (x - 0.5) * (aspect / ratio).max(1.) + 0.5;
    let v = (y - 0.5) * (ratio / aspect).max(1.) + 0.5;
    // Contain the entire original print, with the surrounding sky in the same ink.
    if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
        return rgb(look.paper.unwrap_or(look.deep));
    }
    // Preserve fine stars between sample centres in the already dithered artwork.
    let x = ((u * art.width() as f32) as u32).min(art.width() - 1);
    let y = ((v * art.height() as f32) as u32).min(art.height() - 1);
    let mut px = art.get_pixel(x, y).0;
    for sy in y.saturating_sub(1)..=(y + 1).min(art.height() - 1) {
        for sx in x.saturating_sub(1)..=(x + 1).min(art.width() - 1) {
            let other = art.get_pixel(sx, sy).0;
            if other[0] > px[0] {
                px = other;
            }
        }
    }
    let intensity = ((px[0] as f32 - 13.) / 242.).clamp(0., 1.).sqrt();
    if let Some(paper) = look.paper {
        mix(rgb(paper), rgb(look.glow), intensity)
    } else {
        mix(
            mix(rgb(look.deep), rgb(look.glow), intensity),
            rgb(look.hot),
            ((px[1] as f32 - 90.) / 165.).clamp(0., 1.),
        )
    }
}
impl Scene {
    pub fn family() -> impl Iterator<Item = Scene> {
        Self::ALL
            .into_iter()
            .chain([Self::Moon, Self::Comet, ECLIPSE, PARALLAX])
            .chain(plates::PLATES)
    }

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
        Self::family().find(|sc| sc.name() == s)
    }

    /// The scene that suits a theme: each original has its own, the
    /// community favourites are hand-picked, and any other theme gets a
    /// steady pick from its name.
    pub fn for_theme(name: &str) -> Scene {
        if matches!(name, "Corona" | "Corona Light") {
            return plates::TRANSIT;
        }
        if matches!(name, "Parallax" | "Parallax Light") {
            return plates::SPIRAL;
        }
        if name.eq_ignore_ascii_case("Moon") || name.eq_ignore_ascii_case("Moon Light") {
            return plates::EARTHRISE;
        }
        if ["Reach", "Reach Light", "Reach Blue"]
            .iter()
            .any(|r| name.eq_ignore_ascii_case(r))
        {
            return plates::METEORS;
        }
        match name {
            "Orbit" | "Orbit Light" => plates::RINGS,
            "Copper" => plates::STORM,
            "Ember" => plates::FLARE,
            "Glacier" => plates::PLUME,
            "Moss" => plates::GLOBE,
            "Midnight" => plates::TRAILS,
            "Mono" => plates::HORIZON,
            "Paper" => plates::ORRERY,
            "Signal" => plates::PULSAR,
            "Dusk" => plates::DUNES,
            "Catppuccin Latte" => plates::CLOUDS,
            "Catppuccin Mocha" => plates::NEBULA,
            "Dracula" => plates::EYE,
            "Everforest" => plates::PINES,
            "Gruvbox Dark" => plates::MESA,
            "Kanagawa" => plates::WAVE,
            "Nord" => plates::FJORD,
            "One Dark" => plates::TWINS,
            "Rosé Pine" => plates::ROSE,
            "Solarized Dark" => plates::SUNSPOTS,
            "Tokyo Night" => plates::SKYLINE,
            _ => {
                let h = name
                    .bytes()
                    .fold(5381u32, |a, b| a.wrapping_mul(33) ^ b as u32);
                plates::PLATES[h as usize % plates::PLATES.len()]
            }
        }
    }
}

/// What to paint: a scene and the colours it's painted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub scene: Scene,
    /// Omit the printed glint only when its live counterpart is enabled.
    pub moving_ring: bool,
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
            moving_ring: false,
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
    let base = image::Frame::new(buf);
    if look.moving_ring {
        // GPUI owns both textures under one image ID. Dropping a retired
        // slice also drops the small highlight texture from the atlas.
        let (side, pixels) = glint_texture(&look, slice.window.1);
        let light = image::RgbaImage::from_raw(side, side, pixels)?;
        Some(Arc::new(RenderImage::new(vec![
            base,
            image::Frame::new(light),
        ])))
    } else {
        Some(Arc::new(RenderImage::new([base])))
    }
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
            let v2 = v - 0.19 + 0.22 * (u - 0.2).powi(2) + 0.036 * (warp - 0.5);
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
            let sunrise = (-((u - 0.31) / 0.18).powi(2)).exp();
            let t = band * (0.22 + 0.74 * streak) * (0.54 + 0.62 * streak2)
                + hotline * (0.34 + 0.68 * sunrise);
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
            // Broad bands of twilight and three uninterrupted silhouettes.
            // Place the sun just inside the pass, with the lower edge hidden.
            let px = x * aspect;
            let dx = px - aspect * 0.70;
            let d = dx.hypot(y - 0.547);
            let plum = mix(sky, rgb(look.tint), 0.24);
            let sky_light = grad(
                &[
                    (0., deep),
                    (0.30, sky),
                    (0.46, plum),
                    (0.61, mix(glow, plum, 0.68)),
                    (0.70, glow),
                ],
                y,
            );
            let mut c = add(sky_light, scale(glow, 0.44 * (-d * 5.).exp()));
            c = mix(c, mix(hot, WHITE, 0.28), smooth(0.066, 0.062, d));
            for (i, base) in [0.595, 0.715, 0.86].into_iter().enumerate() {
                if y < base - 0.16 {
                    continue;
                }
                let u = dx * (2.4 + i as f32 * 0.7);
                let ridge = base
                    - 0.13 * (fbm(u, 1.5, 60 + i as i64, 4) - 0.45)
                    - 0.058 * (1. - (u * 2.1 + i as f32).cos());
                if y > ridge {
                    let hue = mix(plum, glow, 0.16);
                    c = mix(deep, hue, [0.72, 0.35, 0.11][i] * (-(y - ridge) * 2.).exp());
                }
            }
            c
        }
        Scene::Aurora => {
            let px = x * aspect;
            let aura = rgb(look.aura);
            let mut c = mix(deep, sky, 0.32 * y);
            for i in 0..2 {
                let k = i as f32;
                let u = px + 0.09 * y + k * 0.31;
                let fold = fbm(u * 2.4, 0.4, 71 + i, 3);
                let foot =
                    0.55 + 0.19 * k + 0.105 * (u * 4.1 + fold * 1.8).sin() + 0.032 * (u * 8.).cos();
                let v = foot - y;
                let ray = fbm(u * 85., y * 1.6, 81 + i, 3);
                let curtain = (-(v.max(0.) / (0.12 + 0.24 * ray) + (-v).max(0.) / 0.019)).exp();
                let tint = mix(aura, rgb(look.tint), smooth(0., 0.32, v) + 0.13 * k);
                let edge = (-v.abs() * 68.).exp();
                let brightness = (0.24 + 0.84 * ray) * curtain + 0.28 * edge;
                c = add(c, scale(tint, brightness * (0.30 + 0.57 * k)));
            }
            c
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
            let v = px - 0.26 * (1. - y) + 0.034 * (y * 12.).sin();
            let curl = fbm(v * 3., y * 1.6, 136, 3);
            let smoke = fbm(v * 5. + curl * 3.8, y * 2.7, 137, 4);
            let fire = smooth(0.43, 0.72, smoke) * (0.34 + 0.66 * curl) * y.powi(2);
            let c = add(c, scale(glow, fire * 0.38));
            add(c, scale(mix(glow, hot, 0.7), spark * 1.28))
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
            let n = 17.0;
            let f = h * n;
            let index = (f.round() as i64).rem_euclid(5) == 0;
            let dist = (f - f.round()).abs() / (n * g);
            let w = if index { 0.0042 } else { 0.0024 };
            let line = (-(dist / w).powi(2)).exp() * if index { 1.0 } else { 0.7 };
            let fill = grad(&[(0.0, scale(deep, 0.7)), (1.0, mix(deep, sky, 0.6))], h);
            let fade = smooth(0.12, 0.85, x * 0.55 + y * 0.65);
            let fill = mix(fill, glow, 0.068 * fade * smooth(0.24, 0.85, h));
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
            let band = (-((v + 0.14 * (cloud - 0.5)) / 0.19).powi(2)).exp();
            let dust = smooth(0.5, 0.68, fbm(u * 6.0 + 3.0, v * 9.0, 181, 4));
            let g = band * (0.3 + 0.8 * cloud) * (1.0 - 0.75 * dust * band);
            c = add(
                c,
                scale(mix(aura, rgb(look.tint), 0.3 + 0.3 * cloud), g * 0.48),
            );
            let cell = 0.0065;
            let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
            if hash(ix, iy, 191) < 0.007 + 0.024 * band {
                let b = 0.3 + 0.7 * hash(ix, iy, 192).powi(3);
                c = add(c, scale(mix(WHITE, aura, 0.25), b));
            }
            // A crescent moon, low on the right, lit from the right.
            let (mx, my) = (px - (aspect - 0.24f32.min(aspect * 0.32)), y - 0.74);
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
            // Quiet ellipses. A single grazing highlight travels across
            // each crest, with the last rings dissolving into the sky.
            let dx = (x - 0.69) * aspect;
            let dy = (y - 0.69) * 2.65;
            let radius = dx.hypot(dy);
            let crest = (0.5 + 0.5 * (radius * 36.).cos()).powi(5);
            let reflection = (dy.abs() / radius.max(0.001)).powi(3);
            let light = (0.18 + 0.82 * reflection) * (-radius * 1.95).exp();
            mix(deep, hot, light * (0.21 + 0.79 * crest))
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
            let (sx, sy) = (px - (aspect - 0.5f32.min(aspect * 0.33)), y - 0.29);
            let sun = (1.0 - smooth(0.058, 0.062, (sx * sx + sy * sy).sqrt())) * (1.0 - a);
            if let Some(paper) = look.paper {
                // Slate ink straight onto the paper, and a vermilion-ish sun
                // in the accent (this scene skips `ink`).
                let paper = rgb(paper);
                let wash = mix(paper, mix(deep, sky, 0.35), a * 0.82);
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
            let rings = (-((r - k * sp) / 0.0031).powi(2)).exp() * on * (-r / 0.9).exp();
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
            let (u, v) = rot(-0.28);
            let v = v - 0.092 * (u * 3.2).sin() - 0.1;
            let w = fbm(u * 1.2, v * 1.2, 91, 4);
            let s = fbm(u * 1.6 + w, v * 13.0 + w * 4.0, 101, 6);
            let t = ((s - 0.395) * 2.34).clamp(0.0, 1.0) * (-((v + 0.05) / 0.28).powi(2)).exp();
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

/// Window-height units. Orbit crops the planet at the foot of the
/// screen. Saturn shows the complete ring system on a rising diagonal.
fn planet_frame(scene: Scene, aspect: f32) -> (f32, f32, f32, f32) {
    if scene == Scene::Orbit {
        let r = (aspect * 0.209).min(0.245);
        (aspect - (aspect * 0.5).min(2.23 * r), 0.595, r, -0.41)
    } else {
        let r = (aspect * 0.27).min(0.32);
        (aspect - r * 1.24, 0.765, r, 0.36)
    }
}
const SAT_FLAT: f32 = 0.24;
const SAT_RINGS: (f32, f32) = (1.3, 2.2);
/// The Orbit ring scene's orbit, in planet radii along its long axis.
const ORBIT_A: f32 = 2.6;

const GLINT_ANGLE: f32 = 2.3;

fn ring_point(angle: f32, tilt: f32) -> (f32, f32) {
    let (v, u) = angle.sin_cos();
    let (u, v) = (u * ORBIT_A, v * (ORBIT_A * SAT_FLAT));
    let (s, c) = tilt.sin_cos();
    (u * c - v * s, u * s + v * c)
}

const CRATERS: [(f32, f32, f32); 11] = [
    (-0.58, -0.30, 0.115),
    (-0.74, 0.18, 0.054),
    (-0.40, -0.64, 0.095),
    (-0.55, 0.46, 0.108),
    (-0.82, -0.12, 0.06),
    (-0.31, 0.12, 0.071),
    (-0.19, -0.38, 0.08),
    (-0.51, 0.24, 0.044),
    (0.06, -0.78, 0.108),
    (-0.25, -0.74, 0.047),
    (-0.61, -0.02, 0.056),
];

fn moon_frame(aspect: f32) -> (f32, f32, f32) {
    (aspect * 0.735, 0.63, (aspect * 0.25).min(0.36))
}

pub fn eclipse_frame(aspect: f32) -> (f32, f32, f32) {
    (aspect * 0.71, 0.59, (aspect * 0.19).min(0.25))
}
pub const ECLIPSE_BEAD: f32 = -2.3;

fn comet_frame(aspect: f32) -> (f32, f32, f32, f32, f32) {
    let k = (aspect * 0.25).clamp(0.045, 0.20);
    let hx = aspect * if aspect < 0.12 { 0.5 } else { 0.64 };
    let hy = 0.80;
    (hx, hy, k, -aspect * 0.12 - hx, 0.04 - hy)
}

fn tail_bend(k: f32, t: f32) -> f32 {
    0.55 * k * t.clamp(0., 1.).powi(2)
}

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
    let bands = 0.56 + 0.4 * fbm(r * 38.0, 0.5, 241, 3) + 0.15 * (r * 126.).sin();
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
    let (cx, cy, radius, tilt) = planet_frame(look.scene, aspect);
    let (dx, dy) = ((px - cx) / radius, (py - cy) / radius);
    let r2 = dx * dx + dy * dy;
    let in_planet = r2 < 1.0;
    // The rings' own plane: u along them, v across (positive is the near side).
    let (s, c) = tilt.sin_cos();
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
    let line_d = (e - 1.0).abs() / gn.max(1e-4) * radius;
    let on_orbit = orbit && visible && line_d < 0.0031;
    // Fine debris follows two confocal lanes. Hide the back half behind the globe.
    let dust = if orbit && visible {
        let lane = (-((ring_r - 2.39) / 0.042).powi(2)).exp();
        let veil = (-((ring_r - 2.68) / 0.145).powi(2)).exp();
        (0.22 * lane + 0.12 * veil) * (0.72 + 0.28 * (u * 17. + v * 8.).sin())
    } else {
        0.
    };
    // Sunlight from the upper right; the planet's bands follow the rings.
    let l = [0.62f32, -0.6, 0.5];
    let ln = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    let planet = if in_planet {
        let z = (1.0 - r2).max(0.0).sqrt();
        let lam = ((dx * l[0] + dy * l[1] + z * l[2]) / ln).max(0.0);
        // Project the latitudes around the visible hemisphere.
        let lat = v * (1.0 - SAT_FLAT * SAT_FLAT).sqrt() - z * SAT_FLAT;
        let eddy = fbm(u * 3.0, lat * 14., 251, 3);
        let belt = lat + 0.042 * eddy;
        let bands = 0.79
            + 0.13 * (belt * 17.).sin()
            + 0.075 * (belt * 55. + eddy).sin()
            + 0.05 * (belt * 104.).cos();
        // The rings' shadow: a thin dark band just above the near ring.
        let shade = if orbit {
            1.0
        } else {
            1.0 - 0.6 * (-((v + 0.16) / 0.035).powi(2)).exp()
        };
        (lam.powf(1.12) * bands * shade + 0.58 * (1. - z).powi(4) * (0.25 + 0.75 * lam)).min(1.)
    } else {
        0.0
    };
    // A few faint stars, away from the planet.
    let cell = 0.007;
    let (ix, iy) = ((px / cell).floor() as i64, (py / cell).floor() as i64);
    let star = if !in_planet && ring == 0.0 && hash(ix, iy, 261) < 0.0028 {
        0.25 + 0.35 * hash(ix, iy, 262)
    } else {
        0.0
    };
    let base = if let Some(paper) = look.paper {
        // An etching: ink dots in the planet's shadow, copper rings.
        let paper = rgb(paper);
        let ink = mix(mix(deep, glow, 0.25), paper, 0.34);
        let mut col = paper;
        if in_planet && 0.05 + 0.72 * (1.0 - planet) > th {
            col = ink;
        }
        if dust > th {
            col = mix(paper, glow, 0.4);
        }
        if ring * 0.75 > th || on_orbit {
            col = mix(glow, paper, 0.15);
        }
        col
    } else {
        // A cold umbra against a copper sun. Let the sky approach the
        // limb gradually, then draw a hairline of scattered light.
        let halo = (-(r2 - 1.).max(0.) * 1.75).exp();
        let sunlight = (0.48 + 0.35 * dx - 0.33 * dy).clamp(0., 1.);
        let mut col = mix(deep, rgb(look.sky), 0.42 * halo);
        col = mix(col, glow, halo * sunlight * 0.12);
        if in_planet {
            col = mix(deep, rgb(look.sky), 0.26 * (1. - planet));
            if planet > th {
                col = scale(
                    mix(glow, hot, smooth(0.48, 0.97, planet) * 0.9),
                    0.68 + 0.32 * planet,
                );
            }
        }
        if (r2 - 1.).abs() < 0.024 && sunlight > 0.18 {
            col = mix(col, hot, 0.48 * sunlight);
        }
        if ring * 0.8 > th {
            col = mix(hot, glow, 0.45);
        } else if ring > 0.0 && in_planet {
            col = scale(col, 0.8);
        }
        if star > th {
            col = scale(mix(hot, WHITE, 0.3), 0.38);
        }
        if !in_planet && r2 < 1.28 {
            let halo = (-(r2 - 1.) * 15.).exp() * (0.2 + 0.8 * (dx * 0.62 - dy * 0.6).max(0.));
            if halo > th {
                col = mix(deep, glow, 0.24 + 0.46 * halo);
            }
        }
        if dust > th {
            col = mix(deep, hot, 0.35 + 0.4 * dust);
        }
        if on_orbit {
            // Bright on the near side, fading where it swings behind.
            col = if v > 0.0 { hot } else { mix(glow, deep, 0.55) };
        }
        col
    };
    if !orbit || look.moving_ring {
        return base;
    }
    let (gx, gy) = ring_point(GLINT_ANGLE, tilt);
    let (colour, alpha) = glint(look, dx - gx, dy - gy, radius, th);
    if alpha == 1. {
        colour
    } else {
        mix(base, colour, alpha)
    }
}

/// The print and the moving light use exactly the same optical profile.
fn glint(look: &Look, dx: f32, dy: f32, radius: f32, th: f32) -> (Rgb, f32) {
    let gd = (dx.powi(2) + dy.powi(2)).sqrt() * radius;
    let core = (-(gd / 0.008).powi(2)).exp();
    let bloom = (-(gd / 0.045).powi(2)).exp();
    let glow = rgb(look.glow);
    if let Some(paper) = look.paper {
        let a = if core + 0.5 * bloom > th.max(0.05) {
            1.
        } else {
            0.
        };
        return (mix(glow, rgb(paper), 0.3 * (1. - core)), a);
    }
    let hot = rgb(look.hot);
    if core + 0.6 * bloom > th.max(0.05) {
        return (mix(mix(glow, hot, 0.6), WHITE, core.min(1.) * 0.8), 1.);
    }
    let (a, b) = (dx.abs() * radius, dy.abs() * radius);
    let spike = (-(a.min(b) * 320. + a.max(b) * 19.)).exp();
    if spike > th.max(0.08) {
        (mix(hot, WHITE, 0.7), 1.)
    } else {
        (hot, 0.24 * bloom)
    }
}

const GLINT_WIDTH: f32 = 0.27;
fn glint_texture(look: &Look, height: u32) -> (u32, Vec<u8>) {
    // At most 351 x 351 BGRA, built on the same worker as the base.
    let cells = (((height as f32 * GLINT_WIDTH / CELL as f32).round() as u32) | 1).clamp(9, 117);
    let n = cells * CELL;
    let mut buf = vec![0; (n * n * 4) as usize];
    let offset = |i: u32| (i as f32 - (cells / 2) as f32) * GLINT_WIDTH / cells as f32;
    for y in 0..cells {
        for x in 0..cells {
            let (q, a) = glint(look, offset(x), offset(y), 1., threshold(x, y) + 0.5);
            if a < 1. / 255. {
                continue;
            }
            for j in 0..CELL {
                for i in 0..CELL {
                    let k = (((y * CELL + j) * n + x * CELL + i) * 4) as usize;
                    let v = if i + 1 == CELL || j + 1 == CELL {
                        look.paper
                            .map_or_else(|| scale(q, 0.6), |p| mix(rgb(p), q, 0.6))
                    } else {
                        q
                    };
                    buf[k..k + 4].copy_from_slice(&[
                        (v[2] * 255.) as u8,
                        (v[1] * 255.) as u8,
                        (v[0] * 255.) as u8,
                        (a * 255.) as u8,
                    ]);
                }
            }
        }
    }
    (n, buf)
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
    let (mx, my, radius) = moon_frame(aspect);
    let (px, py) = (x * aspect, y);
    let (dx, dy) = ((px - mx) / radius, (py - my) / radius);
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
    let star = if !in_disc && hash(ix, iy, 417) < 0.0028 {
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
        // Project two scales of broken highland ridges onto the sphere.
        // The line of sunset cuts through that relief instead of a flat mask.
        let stone = fbm(dx * 19. + z * 5., dy * 19. - z * 3., 431, 4);
        let lam = (lam + smooth(0., 0.12, lam) * (stone - 0.5) * 0.13).max(0.);
        let mut albedo = 0.64 + 0.44 * terrain + 0.15 * (stone - 0.5);
        // Seas: broad darker plains, as the real moon's maria.
        let sea = smooth(0.50, 0.62, fbm(dx * 1.6 + 5.0, dy * 1.6 - 1.0, 433, 3));
        albedo -= 0.37 * sea;
        for (cx, cy, size) in CRATERS {
            let cu = (dx - cx) / (size * 0.80);
            let cv = (dy - cy) / size;
            let d = (cu * cu + cv * cv).sqrt() + (stone - 0.5) * 0.18;
            let basin = smooth(1.0, 0.56, d);
            let rim = smooth(0.72, 0.96, d) * smooth(1.17, 0.98, d);
            // The rim facing the sun catches it.
            let facing = cu * sun[0] + cv * sun[1];
            let wall = smooth(0.35, 0.85, d) * smooth(1., 0.84, d);
            albedo += rim * (0.18 + 0.58 * facing) - 0.42 * basin - 0.48 * wall * facing;
        }
        (
            (lam.powf(0.9) * albedo * 1.15).min(1.0),
            0.19 * z * albedo, // earthshine on the night side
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
            if night + 0.32 * smooth(0.88, 1., rr) > threshold.max(0.02) {
                col = mix(paper, ink, 0.22);
            }
            if lit > threshold {
                col = mix(paper, ink, 0.38 + 0.52 * smooth(0.0, 0.9, lit));
            }
        }
        if star > threshold.max(0.05) {
            col = mix(glow, paper, 0.45);
        }
        return col;
    }
    let phase = (0.46 + 0.45 * (-dx - 0.4 * dy)).clamp(0., 1.);
    let veil = (-(rr - 1.).max(0.) * 3.2).exp();
    let mut col = mix(deep, rgb(look.sky), 0.58 * veil);
    col = mix(col, glow, 0.115 * phase * veil);
    if in_disc {
        // The night side: a faint disc, as Saturn's is.
        col = mix(deep, rgb(look.sky), 0.15 + 0.45 * rr.powi(4));
        if night > threshold {
            col = mix(deep, glow, 0.22);
        }
        if lit > threshold {
            let tone = smooth(0.0, 0.9, lit);
            col = scale(mix(glow, hot, (lit * 0.7).min(1.0)), 0.59 + 0.41 * tone);
        }
        if rr > 0.986 {
            col = mix(col, hot, 0.04 + 0.47 * phase);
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
    let (hx, hy, k, vx, vy) = comet_frame(aspect);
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
    let bent = d - tail_bend(k, t);
    let body = (-(bent / width).powi(2)).exp();
    let strand = bent / (k * (0.08 + 0.10 * t.max(0.))) + 0.38 * (s * 11.).sin();
    let comb = fbm(strand, s * 2.4, 523, 4);
    let wisps = fbm(bent / (k * 0.5) + 7.0, s * 7.0, 541, 4);
    let stream = smooth(0.44, 0.75, comb);
    let dust = floor(body * on_tail.powf(1.12) * (0.16 + 1.28 * stream) * (0.52 + 0.86 * wisps));

    // Ion: thin, straight and cooler, on the other side.
    let ion_d = d + k * (0.43 + 0.045 * (s * 18.).sin()) * smooth(0.0, 0.35, t);
    let ion_w = k * (0.043 + 0.066 * t.clamp(0.0, 1.0));
    let ion = floor((-(ion_d / ion_w).powi(2)).exp() * on_tail.powf(0.9) * 0.85);

    // The head: a soft coma, a lit shell ahead of it, a hot core, and the
    // family's glint as four fine spikes.
    let coma = floor((-(r / (k * 0.62)).powi(2)).exp() * 0.95);
    let shell = floor(
        (-((r - k * 0.66) / (k * 0.13)).powi(2)).exp() * 0.42 * smooth(0.25, -0.9, s / r.max(1e-4)),
    );
    let core = (-(r / (k * 0.20)).powi(2)).exp();
    let fine = (k * 0.030).max(0.0024);
    let reach = k * 0.82;
    let spike = |a: f32, b: f32| (-(a.abs() / fine)).exp() * (-(b.abs() / reach)).exp();
    let glint = (spike(rx, ry) + spike(ry, rx)).min(1.0);
    let head = floor((core + 1.24 * glint).min(1.0));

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
    let star = if open && hash(ix, iy, 517) < 0.003 {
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
    // The dust fan reflects warmer light. The ion wake has a
    // narrower, bluer edge.
    let wake = (-((bent / width) * 0.45).powi(2)).exp() * on_tail;
    let halo = (-r / (k * 0.95)).exp();
    let mut col = mix(deep, rgb(look.tint), 0.078 * wake);
    col = mix(col, glow, 0.21 * halo + 0.10 * body * on_tail);
    if light > threshold.max(0.03) {
        let tone = smooth(0.0, 0.9, light);
        col = scale(mix(glow, hot, (light * 0.5).min(1.0)), 0.51 + 0.49 * tone);
    }
    if ion > threshold.max(0.05) {
        col = scale(mix(rgb(look.aura), hot, 0.35), 0.42 + 0.5 * ion);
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

fn threshold(cx: u32, cy: u32) -> f32 {
    // A small, stable threshold perturbation breaks the
    // repeated 8-cell lattice in faint atmospheric tones.
    let rank = BAYER[(cy % 8) as usize][(cx % 8) as usize] as f32;
    let noise = hash(cx as i64, cy as i64, 897);
    let dither = (rank + 0.5) / 64.;
    // Reflect the extremes rather than wrapping specks of white into
    // a dark sky (or black into a light wash).
    let perturbed = dither + (noise - 0.5) * 0.16;
    0.5 - (1. - perturbed.abs()).abs()
}

/// A slice of the window-sized scene as BGRA pixels: one sample per dot,
/// snapped to a few levels through an 8×8 Bayer matrix, with a dim gutter
/// between dots. Dots sit on the window's grid, so neighbouring panes line up.
pub fn render(look: Look, slice: Slice) -> Vec<u8> {
    let (ww, wh) = (slice.window.0.max(1) as f32, slice.window.1.max(1) as f32);
    let (x0, y0) = slice.origin;
    let (w, h) = slice.size;
    let mut out = vec![0u8; (w * h * 4) as usize];
    let cell = if look.scene == PARALLAX { 1 } else { CELL };
    let aspect = ww / wh;
    let paper = look.paper.map(rgb);
    // Evaluate even partially covered cells exactly once, irrespective of
    // how the window was split. The gutter is anchored to the global grid.
    if w == 0 || h == 0 {
        return out;
    }
    for cy in y0 / cell..=(y0 + h - 1) / cell {
        for cx in x0 / cell..=(x0 + w - 1) / cell {
            let x = (cx as f32 + 0.5) * cell as f32 / ww;
            let y = (cy as f32 + 0.5) * cell as f32 / wh;
            let th = threshold(cx, cy);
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
                    let print = ((v.clamp(0.0, 1.0) * (LEVELS - 1.0) + 0.5 + th * 0.95).floor()
                        / (LEVELS - 1.0))
                        .clamp(0.0, 1.0);
                    if look.scene == Scene::Ice {
                        print
                    } else {
                        0.75 * print + 0.25 * v.clamp(0., 1.)
                    }
                })
            };
            let pack = |c: Rgb| {
                [
                    (c[2] * 255.) as u8,
                    (c[1] * 255.) as u8,
                    (c[0] * 255.) as u8,
                    255,
                ]
            };
            let solid = pack(q);
            let gap = pack(match paper {
                Some(p) => mix(p, q, 0.60),
                None => scale(q, 0.60),
            });
            for gy in (cy * cell).max(y0)..((cy + 1) * cell).min(y0 + h) {
                let row = (gy - y0) * w;
                for gx in (cx * cell).max(x0)..((cx + 1) * cell).min(x0 + w) {
                    let i = ((row + gx - x0) * 4) as usize;
                    let gutter = cell > 1 && (gx % cell == cell - 1 || gy % cell == cell - 1);
                    out[i..i + 4].copy_from_slice(if gutter { &gap } else { &solid });
                }
            }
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
    fn unaligned_tiles_reproduce_the_full_print() {
        let themes = [theme("Orbit"), theme("Moon Light")];
        for t in &themes {
            for scene in Scene::family().filter(|s| *s != PARALLAX) {
                let look = Look::of(scene, t);
                let frame = whole(71, 47);
                let full = render(look, frame);
                let tile = render(
                    look,
                    Slice {
                        origin: (7, 11),
                        size: (43, 28),
                        ..frame
                    },
                );
                for y in 0..28 {
                    let offset = ((y + 11) * 71 + 7) * 4;
                    assert_eq!(
                        &tile[y * 172..(y + 1) * 172],
                        &full[offset..offset + 172],
                        "{scene:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_scene_fills_the_frame_with_light_and_dark() {
        for scene in Scene::ALL.into_iter().chain(plates::PLATES) {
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
    fn a_strip_shows_the_meteor_in_its_middle() {
        // Reach's rail: the brightest dot is the star, near the middle of
        // the strip and well down it.
        for name in ["Reach", "Orbit"] {
            let look = Look::new("meteors", &theme(name)).unwrap();
            let (w, h) = (46u32, 1170u32);
            let px = render(look, whole(w, h));
            let row = |y: u32| -> u32 {
                (0..w)
                    .map(|x| {
                        let i = ((y * w + x) * 4) as usize;
                        px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32
                    })
                    .sum()
            };
            let star: u32 = (960..1005).map(row).sum();
            let sky: u32 = (1080..1125).map(row).sum();
            assert!(star > sky * 3, "{name}: star {star}, sky {sky}");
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
        assert_eq!(a.scene, plates::STORM);
        assert_eq!(Look::new("off", &theme("Copper")), None);
        assert_eq!(Look::new("nonsense", &theme("Copper")), None);
        let orbit = Look::new("theme", &theme("Orbit")).unwrap();
        assert_eq!(orbit.scene, plates::RINGS);
        for theme in univrs_core::theme::moon_themes() {
            let look = Look::new("theme", &theme).unwrap();
            assert_eq!(look.scene, plates::EARTHRISE);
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
        // `BACKDROP_SIZE=46x1170` for a dock, or any other window.
        let size = std::env::var("BACKDROP_SIZE").unwrap_or("960x600".into());
        let (w, h) = size.split_once('x').unwrap();
        let (w, h): (u32, u32) = (w.parse().unwrap(), h.parse().unwrap());
        let light = std::env::var("BACKDROP_LIGHT")
            .ok()
            .and_then(|v| v.parse::<f32>().ok());
        let mut jobs: Vec<(String, Look)> = themes
            .iter()
            .filter_map(|t| Some((t.name.clone(), Look::new("theme", t)?)))
            .collect();
        for t in themes.iter().filter(|t| t.name.starts_with("Orbit")) {
            jobs.push((format!("{} ring", t.name), Look::new("ring", t).unwrap()));
        }
        for (name, look) in jobs {
            let mut px = render(
                look,
                Slice {
                    window: (w, h),
                    origin: (0, 0),
                    size: (w, h),
                },
            );
            // `BACKDROP_LIGHT=0.3`: with its moving light, that far round.
            if let Some(phase) = light {
                let (wf, hf) = (w as f32, h as f32);
                motion::flecks(look.scene, wf / hf, phase, |x, y, d, a| {
                    let side = (d * hf).round().max(1.);
                    let (l, t) = ((x * hf - side / 2.).round(), (y * hf - side / 2.).round());
                    for py in 0..side as i32 {
                        for qx in 0..side as i32 {
                            let (qx, py) = (l as i32 + qx, t as i32 + py);
                            if qx < 0 || py < 0 || qx >= w as i32 || py >= h as i32 {
                                continue;
                            }
                            let at = ((py as u32 * w + qx as u32) * 4) as usize;
                            for c in &mut px[at..at + 3] {
                                *c = (*c as f32 * (1. - a) + 255. * a) as u8;
                            }
                        }
                    }
                });
            }
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            for p in px.chunks(4) {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            std::fs::write(format!("{dir}/{}.ppm", name.replace(' ', "_")), out).unwrap();
        }
    }
}
