//! The plates: one scene for every theme, drawn as a set. Each works out how
//! much light falls on a dot, and one printer turns that into crisp dots on a
//! clean sky, or ink on a light theme's paper. All keep their subject low and
//! to the right, so text starts on quiet ground.
use super::*;
use std::f32::consts::{PI, TAU};

/// What a plate says about one dot.
struct Dot {
    /// How brightly it's lit, 0 to 1, printed against the dither.
    light: f32,
    /// The light's colour. The brightest dots lean to the theme's hottest.
    hue: Rgb,
    /// Soft unprinted glow in the sky behind, and its colour.
    air: f32,
    air_hue: Rgb,
    /// Drawn whatever the dither says, so a fine line doesn't break up.
    drawn: bool,
}

impl Dot {
    fn new(light: f32, hue: Rgb) -> Dot {
        Dot {
            light,
            hue,
            air: 0.,
            air_hue: hue,
            drawn: false,
        }
    }
    fn air(mut self, amount: f32, hue: Rgb) -> Dot {
        self.air = amount;
        self.air_hue = hue;
        self
    }
    fn drawn(mut self, yes: bool) -> Dot {
        self.drawn = yes;
        self
    }
    fn print(self, look: &Look, th: f32) -> Rgb {
        let deep = rgb(look.deep);
        let light = self.light.clamp(0., 1.);
        let on = light > if self.drawn { 0.05 } else { th.max(0.045) };
        let tone = smooth(0., 0.95, light);
        if let Some(paper) = look.paper {
            let paper = rgb(paper);
            return if on {
                mix(paper, mix(self.hue, deep, 0.3), 0.22 + 0.6 * tone)
            } else {
                paper
            };
        }
        if on {
            let hue = mix(self.hue, rgb(look.hot), light * light * 0.85);
            scale(hue, 0.4 + 0.6 * tone)
        } else {
            mix(deep, self.air_hue, self.air.clamp(0., 1.))
        }
    }
}

/// A plate as a scene anyone can pick.
macro_rules! plate {
    ($id:ident, $name:literal, $label:literal, $paint:ident) => {
        pub const $id: Scene = Scene::Own(&OwnScene {
            name: $name,
            label: $label,
            dot: |look, x, y, aspect, th| {
                let (x, aspect) = strip(x, aspect);
                $paint(look, x * aspect, y, aspect).print(look, th)
            },
        });
    };
}

/// Narrower than this, a print is a strip a few dots wide, as in Reach's
/// rail.
const STRIP: f32 = 0.12;
/// How much wider than its strip a plate is drawn, and the place in it that
/// goes in the strip's middle. The plates keep their subject right of centre.
const STRIP_ZOOM: f32 = 1.7;
const STRIP_MIDDLE: f32 = 0.78;

/// Where a strip's `x`, 0 to 1 across it, falls in its plate, and the
/// plate's aspect. Anything wider is left as it is.
fn strip(x: f32, aspect: f32) -> (f32, f32) {
    if aspect < STRIP {
        ((x - 0.5) / STRIP_ZOOM + STRIP_MIDDLE, aspect * STRIP_ZOOM)
    } else {
        (x, aspect)
    }
}

plate!(RINGS, "rings", "Ring plane", rings);
plate!(EARTHRISE, "earthrise", "Earthrise", earthrise);
/// Has a strip of its own, so it isn't made with `plate!`.
pub const METEORS: Scene = Scene::Own(&OwnScene {
    name: "meteors",
    label: "Meteor shower",
    dot: |look, x, y, aspect, th| meteors(look, x * aspect, y, aspect).print(look, th),
});
plate!(TRANSIT, "transit", "Transit", transit);
plate!(SPIRAL, "spiral", "Spiral galaxy", spiral);
plate!(STORM, "storm", "Great storm", storm);
plate!(FLARE, "flare", "Solar flare", flare);
plate!(PLUME, "plume", "Ice moon", plume);
plate!(GLOBE, "globe", "Survey globe", globe);
plate!(TRAILS, "trails", "Star trails", trails);
plate!(HORIZON, "event-horizon", "Event horizon", event_horizon);
plate!(ORRERY, "orrery", "Orrery", orrery);
plate!(PULSAR, "pulsar", "Pulsar", pulsar);
plate!(DUNES, "dunes", "Dunes", dunes);
plate!(CLOUDS, "clouds", "Cloud tops", clouds);
plate!(NEBULA, "nebula", "Nebula", nebula);
plate!(EYE, "eye", "Eye nebula", eye);
plate!(PINES, "pines", "Treeline", pines);
plate!(MESA, "mesa", "Mesa", mesa);
plate!(WAVE, "wave", "Great wave", wave);
plate!(FJORD, "fjord", "Fjord", fjord);
plate!(TWINS, "twins", "Twin worlds", twins);
plate!(ROSE, "rose", "Rose", rose);
plate!(SUNSPOTS, "sunspots", "Sun chart", sunspots);
plate!(SKYLINE, "skyline", "Skyline", skyline);

pub const PLATES: [Scene; 25] = [
    RINGS, EARTHRISE, METEORS, TRANSIT, SPIRAL, STORM, FLARE, PLUME, GLOBE, TRAILS, HORIZON,
    ORRERY, PULSAR, DUNES, CLOUDS, NEBULA, EYE, PINES, MESA, WAVE, FJORD, TWINS, ROSE, SUNSPOTS,
    SKYLINE,
];

// ── shared pieces ────────────────────────────────────────────────────────

/// Sparse stars on a fixed grid. `rate` is the share of cells with one.
fn stars(px: f32, y: f32, seed: i64, rate: f32) -> f32 {
    let cell = 0.007;
    let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
    if hash(ix, iy, seed) < rate {
        0.22 + 0.5 * hash(ix, iy, seed + 1).powi(2)
    } else {
        0.
    }
}

/// A soft bump, 1 at 0 and falling away over `w`.
fn bell(x: f32, w: f32) -> f32 {
    (-(x / w).powi(2)).exp()
}

/// A line one or two dots wide, `d` from its middle.
fn hair(d: f32) -> f32 {
    smooth(0.0042, 0.0022, d.abs())
}

/// Lambert light on a unit sphere at (dx, dy) from direction `l`.
fn lit(dx: f32, dy: f32, l: [f32; 3]) -> f32 {
    let z = (1. - dx * dx - dy * dy).max(0.).sqrt();
    let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    ((dx * l[0] + dy * l[1] + z * l[2]) / n).max(0.)
}

fn turn(x: f32, y: f32, angle: f32) -> (f32, f32) {
    let (s, c) = angle.sin_cos();
    (x * c + y * s, y * c - x * s)
}

/// A full moon's face on a unit disc: seas, a few bright rays, soft limb.
fn full_moon(dx: f32, dy: f32, seed: i64) -> f32 {
    let warp = fbm(dx * 2.5, dy * 2.5, seed, 3) - 0.5;
    let sea = fbm(dx * 1.5 + warp + 2.3, dy * 1.5 - warp + 6.1, seed + 11, 4);
    let sea = smooth(0.46, 0.60, sea - 0.10 * dx - 0.06 * dy);
    let (rx, ry) = (dx + 0.22, dy - 0.62);
    let ray = (ry.atan2(rx) * 7. + 2. * warp).cos().max(0.).powi(6);
    let ray = 0.16 * ray * (-rx.hypot(ry) * 1.7).exp();
    let rock = 0.14 * (fbm(dx * 11., dy * 11., seed + 21, 3) - 0.5);
    0.84 - 0.42 * sea + ray + rock - 0.22 * dx.hypot(dy).powi(5)
}

/// Four fine spikes and a core: the family's glint.
fn glint(dx: f32, dy: f32, size: f32) -> f32 {
    let r = dx.hypot(dy);
    let fine = (size * 0.05).max(0.0022);
    let spike = |a: f32, b: f32| (-a.abs() / fine).exp() * (-b.abs() / (size * 0.7)).exp();
    (bell(r, size * 0.2) + 0.55 * bell(r, size * 0.6) + spike(dx, dy) + spike(dy, dx)).min(1.)
}

/// A width that suits both a wide window and a narrow dock.
fn fit(aspect: f32, share: f32, most: f32) -> f32 {
    (aspect * share).min(most)
}

// ── the family's own five ────────────────────────────────────────────────

/// Orbit: skimming a giant's rings, the globe rising behind them.
fn rings(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let r = fit(aspect, 0.36, 0.46);
    let (dx, dy) = ((px - aspect * 0.80) / r, (y - 0.70) / r);
    let (u, v) = turn(dx, dy, -0.36);
    const FLAT: f32 = 0.20;
    let ring_r = u.hypot(v / FLAT);
    let r2 = dx * dx + dy * dy;
    let globe = r2 < 1.;
    // Fine grooves, one wide gap and a thin outer strand.
    let t = (ring_r - 1.28) / 1.42;
    let ring = if (0. ..1.).contains(&t) {
        let groove = 0.55 + 0.45 * fbm(ring_r * 34., 0.5, 1501, 3) + 0.2 * (ring_r * 95.).sin();
        let part = match t {
            t if t < 0.16 => 0.26,
            t if t < 0.55 => 0.95,
            t if t < 0.63 => 0.03,
            t if t < 0.90 => 0.62,
            t if t < 0.94 => 0.02,
            _ => 0.42,
        };
        part * groove * smooth(0., 0.03, t) * smooth(1., 0.98, t)
    } else {
        0.
    };
    let sun = [-0.74, -0.52, 0.42];
    // The far side passes behind the globe, and through its shadow.
    let near = v > 0.;
    if ring > 0.03 && (near || !globe) {
        let shadow = !near && u > 0.1 && (v / FLAT).abs() < 1.6 && u < 2.1;
        let light = ring * if shadow { 0.16 } else { 0.86 };
        return Dot::new(light, glow);
    }
    if globe {
        let z = (1. - r2).sqrt();
        let lat = v - z * FLAT;
        let eddy = fbm(u * 2.4, lat * 11., 1511, 3);
        let bands = 0.76 + 0.16 * (lat * 15. + eddy).sin() + 0.08 * (lat * 43.).sin();
        // The rings throw a thin shadow on the cloud tops.
        let cast = 1. - 0.65 * bell(v + 0.13, 0.05);
        let light = lit(dx, dy, sun).powf(1.25) * bands * cast;
        return Dot::new(light * 0.95, glow).air(0.05, rgb(look.sky));
    }
    let halo = (-(r2.sqrt() - 1.) * 5.).exp();
    let day = (0.5 - 0.5 * dx - 0.35 * dy).clamp(0., 1.);
    Dot::new(stars(px, y, 1521, 0.0028), glow).air(0.16 * halo * day, glow)
}

/// Moon: a blue world coming up over the cratered horizon.
fn earthrise(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, sky) = (rgb(look.glow), rgb(look.sky));
    let across = px - aspect * 0.5;
    let horizon = moon_horizon(px, aspect);
    if y > horizon {
        // Ground in perspective: rows bunch toward the horizon.
        let t = (y - horizon) / 0.30;
        let far = 1. / (0.07 + t);
        let (gx, gz) = (across * far * 1.5, far * 1.9);
        let mut light = 0.34 + 0.30 * fbm(gx * 2.2, gz * 2.2, 1611, 4);
        for (cell, seed, share) in [(1.0f32, 1621i64, 0.62f32), (0.42, 1631, 0.5)] {
            let (kx, kz) = ((gx / cell).floor() as i64, (gz / cell).floor() as i64);
            for oz in -1..=1 {
                for ox in -1..=1 {
                    let (cx, cz) = (kx + ox, kz + oz);
                    if hash(cx, cz, seed) > share {
                        continue;
                    }
                    let size = cell * (0.16 + 0.30 * hash(cx, cz, seed + 1));
                    let mx = (cx as f32 + 0.2 + 0.6 * hash(cx, cz, seed + 2)) * cell;
                    let mz = (cz as f32 + 0.2 + 0.6 * hash(cx, cz, seed + 3)) * cell;
                    let (ux, uz) = ((gx - mx) / size, (gz - mz) / size);
                    let d = ux.hypot(uz);
                    // Low sun from the left: the near wall dark, the far one lit.
                    let bowl = smooth(1., 0.75, d);
                    light += bowl * (0.42 * ux - 0.24);
                    light += bell(d - 1.05, 0.12) * (0.18 - 0.42 * ux);
                }
            }
        }
        let depth = 0.55 + 0.45 * smooth(0., 0.35, t);
        let rim = 0.4 * (-(y - horizon) / 0.006).exp();
        return Dot::new((light * depth * 0.86 + rim).clamp(0., 1.), glow);
    }
    let r = fit(aspect, 0.24, 0.155);
    let (dx, dy) = ((px - aspect * 0.70) / r, (y - 0.43) / r);
    let d = dx.hypot(dy);
    if d < 1. {
        let sun = [-0.66, -0.62, 0.22];
        let swirl = fbm(dx * 2. + 4., dy * 2., 1641, 3);
        let cloud = smooth(0.46, 0.68, fbm(dx * 2.6 + swirl * 2.4, dy * 5.2, 1651, 4));
        let land = smooth(0.52, 0.6, fbm(dx * 1.9 + 9., dy * 1.9, 1661, 4));
        let light = lit(dx, dy, sun) * (0.42 + 0.2 * land + 0.62 * cloud);
        return Dot::new(light * 1.12, glow).air(0.5, scale(sky, 0.6));
    }
    let day = (0.5 - 0.42 * dx / d - 0.42 * dy / d).clamp(0., 1.);
    let halo = (-(d - 1.) * 3.2).exp() * day;
    let rim = 0.6 * bell(d - 1.03, 0.04) * day;
    Dot::new(rim.max(stars(px, y, 1671, 0.0034)), glow).air(0.34 * halo, glow)
}

/// Reach: a shower falling out of one corner of the sky.
fn meteors(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    if aspect < STRIP {
        return meteor_strip(look, px, y, aspect);
    }
    let glow = rgb(look.glow);
    // Every streak points back at the same spot, off the top left.
    let (ox, oy) = (aspect * 0.12 - 0.55 * aspect.min(1.), -0.75);
    let (dx, dy) = (px - ox, y - oy);
    let (r, angle) = (dx.hypot(dy), dx.atan2(dy));
    let hero = (aspect * 0.70 - ox).atan2(0.76 - oy);
    let spread = 0.44 * aspect.min(1.);
    let (mut light, mut air) = (0f32, 0f32);
    for i in 0..13i64 {
        let main = i == 0;
        let at = if main {
            hero
        } else {
            hero + spread * (hash(i, 0, 1701) * 2. - 0.8)
        };
        let end = if main {
            (aspect * 0.70 - ox).hypot(0.76 - oy)
        } else {
            0.95 + 1.05 * hash(i, 1, 1701)
        };
        let long = if main {
            0.92
        } else {
            0.10 + 0.30 * hash(i, 2, 1701)
        };
        let power = if main {
            1.
        } else {
            0.30 + 0.50 * hash(i, 3, 1701)
        };
        let side = (angle - at) * r;
        let back = (end - r) / long;
        if (0. ..1.).contains(&back) {
            let wide = (if main { 0.0165 } else { 0.0042 }) * (1. - 0.75 * back) + 0.0016;
            let grain = 0.72 + 0.28 * fbm(back * 26., i as f32, 1711, 2);
            light = light.max(power * bell(side, wide) * (1. - back).powf(1.25) * grain);
            if main {
                let smoke = fbm(side * 60. + 5., back * 9., 1721, 3);
                let trail = bell(side, 0.060 * (0.25 + back)) * (1. - back).powf(1.4);
                light = light.max(0.72 * trail * smooth(0.34, 0.72, smoke));
                air = air.max(0.20 * bell(side, 0.07) * (1. - back).powi(2));
            }
        }
        let (hx, hy) = (ox + end * at.sin(), oy + end * at.cos());
        let size = if main {
            fit(aspect, 0.40, 0.150)
        } else {
            0.017 * power
        };
        if main || (px - hx).abs().max((y - hy).abs()) < 0.06 {
            light = light.max(power * glint(px - hx, y - hy, size));
        }
        if main {
            air = air.max(0.30 * (-(px - hx).hypot(y - hy) / 0.10).exp());
        }
    }
    Dot::new(light.max(stars(px, y, 1731, 0.0034)), glow).air(air, glow)
}

/// Where the strip's star is, and where its trail starts.
const STRIP_HEAD: f32 = 0.84;
const STRIP_TOP: f32 = 0.30;

/// The meteors in a strip a few dots wide, such as Reach's rail: one star
/// at the foot of its trail, sized to the width, which is all there is.
fn meteor_strip(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let u = px / aspect - 0.5;
    let v = (y - STRIP_HEAD) / aspect;
    let (mut light, mut air) = (0f32, 0f32);
    // The trail, a dot wide, its dust widening toward the star.
    let t = (y - STRIP_TOP) / (STRIP_HEAD - STRIP_TOP);
    if (0. ..1.).contains(&t) {
        let grain = 0.55 + 0.45 * fbm(u * 5., y / aspect * 1.4, 1711, 2);
        light = 0.72 * bell(u, 0.045 + 0.030 * t) * t.powf(0.7);
        light = light.max(0.60 * bell(u, 0.08 + 0.17 * t) * t.powf(1.6) * grain);
        air = 0.16 * bell(u, 0.40) * t.powi(3);
    }
    // Two small ones far behind it, either side.
    for (at, end, long) in [(-0.30, 0.44, 0.07), (0.30, 0.60, 0.09)] {
        let back = (end - y) / long;
        if (0. ..1.).contains(&back) {
            light = light.max(0.70 * bell(u - at, 0.05) * (1. - back).powf(1.2));
        }
    }
    // The star: four curved points, the width of the strip, and its rays.
    let d = u.hypot(v);
    let points = (u.abs() / 0.56).powf(0.66) + (v.abs() / 0.80).powf(0.66);
    let star = smooth(1.06, 0.72, points);
    let ray = |along: f32, across: f32, reach: f32| {
        (1. - along.abs() / reach).max(0.).powf(0.6) * bell(across, 0.045)
    };
    light = light.max(star).max(ray(u, v, 0.50)).max(ray(v, u, 1.45));
    air = air.max(0.45 * (-(d / 0.42).powi(2)).exp());
    Dot::new(light.max(stars(px, y, 1731, 0.012)), glow).air(air, glow)
}

/// The eclipse's sibling: a small world crossing the face of its sun.
fn transit(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    // Gold where it's hot, toward orange where it's not.
    let warm = [glow[0], glow[1] * 0.66, glow[2] * 0.36];
    let ember = mix(warm, rgb(look.deep), 0.25);
    let gold = |light: f32| mix(warm, glow, smooth(0.15, 0.8, light));
    let r = fit(aspect, 0.52, 0.66);
    let (cx, cy) = (aspect * 0.86, 0.98);
    let (dx, dy) = ((px - cx) / r, (y - cy) / r);
    let d = dx.hypot(dy);
    let at = |a: f32, k: f32| (cx + r * k * a.cos(), cy + r * k * a.sin());
    if d < 1. {
        let small = r * 0.115;
        let (wx, wy) = at(-2.36, 0.70);
        let w = (px - wx).hypot(y - wy) / small;
        if w < 1. {
            // The world itself is only an outline.
            return Dot::new(0., glow);
        }
        let z = (1. - d * d).sqrt();
        // Dim in the middle, where text may run, and bright at the limb.
        let swirl = fbm(dx * 3. + 5., dy * 3., 1801, 3) - 0.5;
        let grain = fbm(dx * 34., dy * 34., 1805, 2) - 0.5;
        let thread = fbm(dx * 3.4 + swirl * 1.6, dy * 6.5 - swirl * 1.6, 1811, 4);
        let dark = bell(thread - 0.5, 0.020) * smooth(1., 0.90, d);
        let edge = (-(1. - d) * 9.).exp();
        let face = 0.13 + 0.40 * (1. - z) + 0.34 * swirl + 0.20 * grain;
        let ring = 0.9 * bell(w - 1.06, 0.07);
        let light = ((face + 0.62 * edge) * (1. - 0.85 * dark)).max(ring);
        return Dot::new(light, gold(light)).air(0.16 + 0.10 * edge, ember);
    }
    // Loops and spray off the edge.
    let a = dy.atan2(dx);
    let out = d - 1.;
    let tuft = fbm(a * 13., out * 5. - 1., 1821, 4);
    let reach = 0.018 + 0.16 * smooth(0.50, 0.80, fbm(a * 5.5, 0.4, 1831, 3));
    let spray = (-out / reach).exp() * smooth(0.34, 0.66, tuft);
    let mut loops = 0f32;
    for (foot, wide) in [(-2.02f32, 0.070f32), (-2.86, 0.050)] {
        let (lx, ly) = at(foot, 1.);
        let q = (px - lx).hypot(y - ly) / r;
        loops = loops
            .max(0.9 * bell(q - wide, 0.010))
            .max(0.5 * bell(q - wide * 1.4, 0.007));
    }
    let light = (0.85 * spray).max(loops).max(0.95 * bell(out, 0.007));
    let light = light.max(stars(px, y, 1841, 0.0028));
    Dot::new(light, gold(light)).air(0.30 * (-out * 6.).exp(), ember)
}

/// Far out: a whole galaxy, tilted, with its arms in focus.
fn spiral(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, tint) = (rgb(look.glow), rgb(look.tint));
    let size = fit(aspect, 0.46, 0.60);
    let (u, v) = turn((px - aspect * 0.66) / size, (y - 0.58) / size, -0.42);
    let (dx, dy) = (u, v / 0.46);
    let r = dx.hypot(dy).max(1e-4);
    let a = dy.atan2(dx);
    let wander = fbm(dx * 3. + 7., dy * 3., 1901, 4) - 0.5;
    // Two arms and a fainter pair between them.
    let wound = a - 3.1 * (r + 0.05).ln() + wander * 1.15;
    let arm = (0.5 + 0.5 * (2. * wound).cos()).powf(2.6);
    let minor = (0.5 + 0.5 * (4. * wound + 1.3).cos()).powi(5);
    let knots = fbm(dx * 17., dy * 17., 1911, 3);
    let lane = smooth(0.30, 0.80, (0.5 + 0.5 * (2. * wound - 0.95).cos()).powi(3));
    let disc = (-(r / 0.60).powf(1.7)).exp() * smooth(0.03, 0.22, r);
    let body =
        disc * (0.10 + 0.95 * arm + 0.24 * minor) * (0.42 + 1.05 * knots) * (1. - 0.6 * lane);
    let core = (-r / 0.085).exp() * 1.15 + 0.30 * (-r / 0.23).exp();
    let cell = 0.0048;
    let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
    let cluster = if hash(ix, iy, 1921) < 0.09 * disc * arm {
        0.92
    } else {
        0.
    };
    let light = (body + core).max(cluster).max(stars(px, y, 1931, 0.003));
    let hue = mix(glow, tint, 0.45 * smooth(0.25, 0.9, r));
    Dot::new(light, hue).air(0.26 * (-r * 2.1).exp(), glow)
}

// ── worlds and stars ─────────────────────────────────────────────────────

/// Bands of cloud sheared round one old storm.
fn storm(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let r = fit(aspect, 0.52, 0.64);
    let (dx, dy) = ((px - aspect * 0.80) / r, (y - 0.82) / r);
    let d = dx.hypot(dy);
    if d >= 1. {
        let day = (0.5 - 0.42 * dx / d - 0.5 * dy / d).clamp(0., 1.);
        return Dot::new(stars(px, y, 2041, 0.0028), glow)
            .air(0.24 * (-(d - 1.) * 7.).exp() * day, glow);
    }
    let z = (1. - d * d).sqrt();
    let (u, v) = turn(dx, dy, -0.20);
    let lon = (u / (1. - v * v).max(0.02).sqrt()).clamp(-1., 1.).asin();
    // Round the storm the bands bend out of the way, and inside they wind up.
    let (sx, sy) = ((lon + 0.42) / 0.33, (v + 0.27) / 0.150);
    let s = sx.hypot(sy);
    let part = (-(s - 1.).max(0.) * 1.5).exp();
    let bent = v + 0.060 * part * sy.signum() * smooth(0., 0.5, sy.abs());
    let curl = fbm(lon * 5. + 3., bent * 15., 2011, 4);
    let flow = bent + 0.040 * (curl - 0.5) + 0.010 * (lon * 21. + curl * 9.).sin() * part;
    let bands = 0.52 + 0.27 * (flow * 21.).sin() + 0.15 * (flow * 51. + 1.).sin();
    let thread = 0.75 + 0.5 * fbm(lon * 3.5, flow * 62., 2021, 3);
    let mut tone = bands * thread;
    if s < 1. {
        let wind = sy.atan2(sx) + 7. * s;
        tone = 0.60 + 0.30 * (wind * 2.).sin() * s + 0.22 * (1. - s);
    }
    tone *= 1. - 0.72 * bell(s - 1.05, 0.09);
    let light = lit(dx, dy, [-0.60, -0.66, 0.46]).powf(1.1) * tone * 1.18;
    let rim = 0.25 * (1. - z).powi(4);
    Dot::new(light + rim * light, glow).air(0.07, glow)
}

/// Plasma arching off the edge of a sun.
fn flare(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let r = 1.25;
    let (cx, cy) = (aspect * 0.60, 0.80 + r);
    let (dx, dy) = (px - cx, y - cy);
    let out = dx.hypot(dy) - r;
    let along = dx.atan2(-dy) * r;
    if out < 0. {
        let grain = fbm(along * 24., out * 30., 2111, 3);
        let face = 0.26 + 0.44 * smooth(0.60, 0.42, grain);
        let fade = 0.35 + 0.65 * (out / 0.10).exp();
        return Dot::new((face * fade).max(0.95 * (out / 0.008).exp()), glow).air(0.20, glow);
    }
    // Arches of plasma, combed along their length: bright where they leave
    // the surface and at the crown, thin between.
    let near = fit(aspect, 0.8, 1.);
    let mut light = 0f32;
    for (n, (mid, wide, tall, lean, thick)) in [
        (0.08f32, 0.215f32, 0.330f32, 0.16f32, 0.30f32),
        (0.13, 0.095, 0.120, -0.10, 0.36),
        (0.50, 0.070, 0.085, 0.10, 0.40),
        (-0.42, 0.090, 0.115, 0.20, 0.38),
    ]
    .into_iter()
    .enumerate()
    {
        let seed = 2121 + 10 * n as i64;
        let h = out / (tall * near);
        let q = (along - mid * aspect.min(1.6) - lean * out) / (wide * near);
        let a = q.atan2(h.max(0.));
        let sag = 0.10 * (fbm(a * 2.2 + 9., n as f32, seed, 2) - 0.5);
        // 0 at the arch's outer edge, 1 at its inner one.
        let t = (1. - q.hypot(h) + sag) / thick;
        if !(-0.05..1.).contains(&t) {
            continue;
        }
        let strand = fbm(t * 9. + 0.6 * (a * 3.).sin(), a * 1.3, seed + 1, 3);
        let knot = fbm(t * 3., a * 5.5, seed + 2, 2);
        let body = smooth(-0.05, 0.10, t) * (1. - t).powf(0.8);
        let ends = 0.55 + 0.45 * (a.abs() / 1.45).powi(3) + 0.25 * bell(a, 0.5);
        light = light.max(body * ends * 1.5 * smooth(0.36, 0.72, strand) * (0.45 + 0.9 * knot));
    }
    let grass = fbm(along * 46., out * 7., 2141, 3);
    let spicule = (-out / (0.012 + 0.030 * grass)).exp() * smooth(0.30, 0.62, grass);
    // Drops thrown clear of the big arch.
    let cell = 0.018;
    let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
    let near = bell(along - 0.18 * aspect.min(1.6), 0.24) * smooth(0.55, 0.12, out);
    let drop = if hash(ix, iy, 2151) < 0.075 * near {
        let (qx, qy) = (px / cell - ix as f32 - 0.5, y / cell - iy as f32 - 0.5);
        0.9 * bell(qx.hypot(qy), 0.22)
    } else {
        0.
    };
    let light = light.max(spicule).max(drop).max(0.97 * bell(out, 0.005));
    Dot::new(light.max(stars(px, y, 2161, 0.002)), glow).air(0.34 * (-out * 7.5).exp(), glow)
}

/// A cracked ice moon venting into space.
fn plume(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, rim_hue) = (rgb(look.glow), rgb(look.rim));
    let r = fit(aspect, 0.28, 0.33);
    let (dx, dy) = ((px - aspect * 0.73) / r, (y - 0.67) / r);
    let d = dx.hypot(dy);
    let sun = [0.70, 0.34, 0.50];
    if d < 1. {
        let z = (1. - d * d).sqrt();
        // Long fractures, thin where two plates meet.
        let (gx, gy) = (dx + 0.32 * z, dy - 0.2 * z);
        let warp = fbm(gx * 2.2, gy * 2.2, 2211, 3) - 0.5;
        let crack = |a: f32, k: f32, seed: i64| {
            let (u, v) = turn(gx, gy, a);
            let n = fbm(u * 0.9 + warp, v * k + warp * 1.6, seed, 3);
            bell(n - 0.5, 0.013)
        };
        let lines = crack(0.5, 3.6, 2221)
            .max(0.8 * crack(-0.7, 3., 2231))
            .max(0.6 * crack(1.5, 4.4, 2241));
        let ice = 0.60 + 0.42 * fbm(gx * 7., gy * 7., 2251, 4);
        let day = lit(dx, dy, sun);
        let night = 0.13 * z * ice;
        let light = (day.powf(0.9) * ice * (1. - 0.75 * lines)).max(night + 0.30 * lines * z);
        return Dot::new(light, glow).air(0.24, scale(rgb(look.sky), 0.8));
    }
    // Jets from the fractures at the upper left, spreading as they go.
    let mut jets = 0f32;
    for (i, a) in [-2.70f32, -2.46, -2.27, -2.02].into_iter().enumerate() {
        let (ax, ay) = (a.cos(), a.sin());
        let (ex, ey) = (dx - ax * 0.94, dy - ay * 0.94);
        let along = ex * ax + ey * ay;
        let side = ex * ay - ey * ax;
        if along <= 0. {
            continue;
        }
        let long = 0.30 + 0.34 * hash(i as i64, 0, 2261);
        let wide = 0.030 + 0.19 * along;
        let mist = 0.42 + 0.85 * fbm(side * 15. + i as f32 * 5., along * 7., 2271, 3);
        jets = jets.max(bell(side, wide) * (-along / long).exp() * mist);
    }
    let limb = (0.5 + 0.5 * (dx * 0.86 + dy * 0.42) / d).clamp(0., 1.);
    let edge = 0.75 * bell(d - 1.012, 0.012) * limb;
    let light = (jets * 0.95).max(edge).max(stars(px, y, 2281, 0.0034));
    Dot::new(light, glow).air(0.16 * jets + 0.18 * (-(d - 1.) * 4.).exp() * limb, rim_hue)
}

/// A world as a surveyor draws it: only its contour lines.
fn globe(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let r = fit(aspect, 0.33, 0.41);
    let (dx, dy) = ((px - aspect * 0.70) / r, (y - 0.62) / r);
    let d = dx.hypot(dy);
    if d >= 1. {
        // A graduated ring round it, long marks every tenth.
        let a = dy.atan2(dx) / TAU * 120.;
        let tick = (a - a.round()).abs() * TAU / 120. * d * r;
        let tall = if (a.round() as i64).rem_euclid(10) == 0 {
            0.055
        } else {
            0.026
        };
        let on = d > 1.075 && d < 1.075 + tall && tick < 0.0030;
        let light: f32 = if on { 0.55 } else { 0. };
        return Dot::new(light.max(stars(px, y, 2341, 0.002)), glow)
            .air(0.12 * (-(d - 1.) * 5.).exp(), glow)
            .drawn(on);
    }
    let height = |dx: f32, dy: f32| {
        let z = (1. - dx * dx - dy * dy).max(0.).sqrt();
        let (u, v) = turn(dx, dy, -0.35);
        // Wrapped round the ball, so lines close up toward its edge.
        fbm(u * 1.35 + 0.5 * z + 3., v * 1.35 - 0.4 * z + 5., 2311, 2)
    };
    let e = 0.004;
    let h = height(dx, dy);
    let slope = ((height(dx + e, dy) - h) / e)
        .hypot((height(dx, dy + e) - h) / e)
        .max(0.08);
    let n = 17.;
    let level = (h * n).round();
    let away = (h * n - level).abs() / (n * slope) * r;
    let index = (level as i64).rem_euclid(4) == 0;
    let line = if index { 1. } else { 0.52 } * hair(away);
    let day = 0.24 + 0.86 * lit(dx, dy, [-0.52, -0.56, 0.62]);
    let land = 0.30 * smooth(0.50, 0.74, h) * day;
    let edge = 0.8 * bell(1. - d, 0.010);
    let line = line * (0.25 + 0.75 * day);
    Dot::new(line.max(land).max(edge * day), glow)
        .air(0.05 + 0.06 * day, glow)
        .drawn(line > 0.12)
}

/// A night's exposure over a small observatory.
fn trails(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, aura) = (rgb(look.glow), rgb(look.aura));
    let (cx, cy) = (aspect * 0.68, 0.56);
    // Ridge and dome stand black against the sky.
    let ridge = 0.885 - 0.05 * fbm(px * 2.6, 0.7, 2411, 5) - 0.05 * bell(px - cx, 0.34);
    let (bx, by) = (px - cx, y - (0.885 - 0.05 - 0.036));
    let dome = 0.080;
    let house = bx.abs() < dome * 0.94 && by > -0.002 && by < 0.05;
    let slit = (bx - 0.35 * (by + dome)).abs() < 0.0095 && by < -0.010;
    if y > ridge || house || (by <= 0. && bx.hypot(by) < dome) {
        let edge = (bx.hypot(by) - dome).abs() < 0.0045 && by < 0. && y < ridge;
        let light = if slit && y < ridge {
            0.95
        } else if edge {
            0.55
        } else if y > ridge {
            0.40 * (-(y - ridge) / 0.010).exp()
        } else {
            0.
        };
        return Dot::new(light, glow).drawn(edge);
    }
    let (dx, dy) = (px - cx, y - cy);
    let r = dx.hypot(dy);
    let gap = 0.0190;
    let k = (r / gap).round();
    let ring = k as i64;
    let mut light = 0f32;
    // Several stars share a circle; all have turned by the same angle.
    let a = dy.atan2(dx) / TAU + 0.5;
    for i in 0..3 {
        if hash(ring, i, 2421) < 0.42 {
            continue;
        }
        let from = hash(ring, i, 2431);
        let turned = (a - from).rem_euclid(1.);
        let arc = 0.155 + 0.03 * hash(ring, i, 2441);
        if turned < arc {
            let power = 0.20 + 0.75 * hash(ring, i, 2451).powf(1.6);
            light = light.max(power * (0.35 + 0.65 * turned / arc));
        }
    }
    light *= hair(r - k * gap) * smooth(1.45, 0.25, r);
    let light = light.max(if r < 0.004 { 0.9 } else { 0. });
    let low = smooth(0.35, 0.95, y);
    Dot::new(light, mix(glow, aura, 0.5 * hash(ring, 9, 2461)))
        .air(0.55 * low, rgb(look.sky))
        .drawn(light > 0.16)
}

/// Light bent round a hole in it.
fn event_horizon(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let rs = fit(aspect, 0.115, 0.135);
    let (u, v) = turn((px - aspect * 0.69) / rs, (y - 0.60) / rs, -0.20);
    let d = u.hypot(v).max(1e-4);
    // Gas coming toward you is brighter than gas going away.
    let beam = (0.62 - 0.40 * u / (1. + d * 0.5)).clamp(0.12, 1.1);
    let streak =
        |radius: f32, a: f32, seed: i64| 0.35 + 0.95 * fbm(radius * 8.5, a * 1.3 + 20., seed, 4);
    // The near half of the disc, seen almost edge on.
    let flat = 0.135;
    let disc_r = u.hypot(v / flat);
    let disc = smooth(1.5, 1.8, disc_r) * (-(disc_r - 1.6).max(0.) / 1.35).exp();
    let front = disc * streak(disc_r, (v / flat).atan2(u), 2511) * smooth(-0.06, 0.05, v);
    // The far half, lifted over the top and under the bottom.
    let over =
        smooth(1.12, 1.24, d) * (-(d - 1.2).max(0.) / if v < 0. { 0.40 } else { 0.12 }).exp();
    let over = over * streak(d * 2.4, v.atan2(u), 2521) * (0.55 + 0.45 * (v.abs() / d));
    let photon = 0.95 * bell(d - 1.06, 0.030);
    let wings = disc * streak(disc_r, 0.3, 2531) * bell(v, 0.13) * smooth(1.05, 1.5, u.abs());
    let light = if d < 1. && front < 0.02 {
        0.
    } else {
        ((front.max(wings) * 1.35).max(over * 1.05) * (0.45 + beam))
            .max(photon * (0.5 + 0.6 * beam))
    };
    // Stars smear into arcs near it and stay points far off.
    let star = if d > 4. {
        stars(px, y, 2541, 0.0032)
    } else {
        0.
    };
    let air = if d < 1. {
        0.
    } else {
        0.20 * (-(d - 1.) * 0.55).exp()
    };
    Dot::new(light.max(star), glow).air(air, glow)
}

/// An engraver's plate of a small solar system.
fn orrery(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, slate) = (rgb(look.glow), rgb(look.sky));
    let ink = if look.paper.is_some() {
        slate
    } else {
        rgb(look.hot)
    };
    let size = fit(aspect, 0.42, 0.62);
    let (cx, cy) = (aspect * 0.70, 0.62);
    let (x0, y0) = (px - cx, y - cy);
    let (u, v) = turn(x0 / size, y0 / size, -0.24);
    const FLAT: f32 = 0.44;
    let sun = x0.hypot(y0) / size;
    let mut light = 0f32;
    let mut hue = ink;
    for (i, (radius, at, ball, ringed)) in [
        (0.20f32, 0.7f32, 0.022f32, false),
        (0.32, 3.9, 0.034, false),
        (0.47, 2.4, 0.040, false),
        (0.68, 5.3, 0.082, true),
        (0.92, 3.0, 0.054, false),
    ]
    .into_iter()
    .enumerate()
    {
        // Distance to the ellipse in window units, for one line weight.
        let (oa, ob) = (radius, radius * FLAT);
        let e = (u / oa).hypot(v / ob).max(1e-4);
        let grad = (u / (oa * oa)).hypot(v / (ob * ob)) / e;
        let line = (e - 1.).abs() / grad * size;
        let (s, c) = at.sin_cos();
        let (bx, by) = turn(oa * c, ob * s, 0.24);
        let (qx, qy) = ((x0 / size - bx) / ball, (y0 / size - by) / ball);
        let q = qx.hypot(qy);
        if q < 1.45 && !ringed || q < 1.12 {
            if q < 1. {
                // Hatched on the side away from the sun.
                let n = bx.hypot(by).max(1e-4);
                let shade = 0.5 + 0.5 * (qx * bx + qy * by) / n;
                let shade = if look.paper.is_some() {
                    shade
                } else {
                    1. - shade
                };
                return Dot::new((0.10 + 0.9 * shade).max(0.9 * bell(1. - q, 0.10)), ink);
            }
            return Dot::new(0., ink);
        }
        if ringed {
            let (ru, rv) = turn(qx, qy, -0.5);
            let rr = ru.hypot(rv / 0.30);
            if (1.45..2.10).contains(&rr) {
                return Dot::new(0.75, glow).drawn(true);
            }
        }
        let dashed = i == 2 && ((v / FLAT).atan2(u) * 26.).sin() < -0.1;
        if !dashed {
            light = light.max(0.66 * hair(line));
        }
    }
    // The outer scale: two rules with a mark each degree or so.
    let (su, sv) = (u / 1.12, v / (1.12 * FLAT));
    let e = su.hypot(sv);
    let a = sv.atan2(su) / TAU * 144.;
    let long = (a.round() as i64).rem_euclid(12) == 0;
    let rim = (e - 1.).abs() < 0.0050 || (e - 1.055).abs() < 0.0050;
    let mark = e > 1. && e < if long { 1.055 } else { 1.028 } && (a - a.round()).abs() < 0.10;
    if rim || mark {
        light = light.max(0.6);
    }
    let ray = (y0.atan2(x0) * 12.).cos();
    if sun < 0.062 {
        light = 0.95;
        hue = glow;
    } else if sun < 0.078 {
        light = 0.;
    } else if sun < 0.108 + 0.030 * ray.max(0.) && ray > 0.55 {
        light = 0.9;
        hue = glow;
    }
    Dot::new(light, hue)
        .air(0.16 * (-sun * 5.).exp(), glow)
        .drawn(light > 0.12)
}

/// Eighty pulses of one dead star, stacked.
fn pulsar(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let half = fit(aspect, 0.46, 0.50);
    let across = (px - aspect * 0.66) / half;
    if across.abs() >= 1. {
        return Dot::new(0., glow);
    }
    let rows = 23;
    let (top, foot) = (0.36, 0.95);
    let step = (foot - top) / rows as f32;
    let height = |row: i32, a: f32| {
        let i = row as i64;
        // Off to the sides the lines are nearly flat.
        let hump = bell(a - 0.26 * (hash(i, 0, 2611) - 0.5), 0.34);
        let peaks = fbm(a * 10. + i as f32 * 17.3, 0.5, 2621, 2);
        let quiet = 0.10 * fbm(a * 40., i as f32 * 3.1, 2631, 2);
        0.27 * half * hump * smooth(0.30, 0.80, peaks) * (0.40 + 0.85 * hash(i, 1, 2611))
            + 0.05 * quiet
    };
    // Front row first: under its line, whatever is behind is hidden.
    for row in (0..rows).rev() {
        let base = top + step * (row as f32 + 1.);
        let line = base - height(row, across);
        if y > base + 0.01 {
            break;
        }
        let e = 0.004;
        let slope = (height(row, across + e) - height(row, across)) / (e * half);
        let away = (y - line).abs() / slope.hypot(1.);
        let near = hair(away);
        if near > 0.3 {
            let ends = smooth(1., 0.72, across.abs());
            let rise = smooth(0., 0.06, base - line);
            return Dot::new(ends * (0.34 + 0.62 * rise), glow).drawn(true);
        }
        if y > line {
            break;
        }
    }
    Dot::new(0., glow).air(0.07 * bell(across, 0.5) * bell(y - 0.66, 0.3), glow)
}

// ── ground and weather ───────────────────────────────────────────────────

/// Knife-edged sand under a wide low sun.
fn dunes(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, tint) = (rgb(look.glow), rgb(look.tint));
    let mut hit: Option<Dot> = None;
    for (i, (base, amp, wave, phase)) in [
        (0.640f32, 0.028f32, 3.1f32, 1.2f32),
        (0.745, 0.060, 2.0, 3.6),
        (0.890, 0.085, 1.5, 0.9),
    ]
    .into_iter()
    .enumerate()
    {
        let k = i as f32;
        let p = px * wave + phase;
        // Slow up the windward side, steep off the crest.
        let ridge = base - amp * (p.sin() + 0.24 * (2. * p + 0.6).sin());
        if y < ridge {
            continue;
        }
        let below = y - ridge;
        // From each crest a spine winds down toward you: sun on its right.
        let crest = ((p - PI / 2.) / TAU).round() * TAU + PI / 2.;
        let depth = below / amp;
        let bend = 0.55 * (depth * 1.25 + k).sin() * depth.min(1.) - 0.34 * depth;
        let across = p - crest - bend;
        let lee = smooth(0.05, -0.05, across);
        let ripple = fbm(px * 6., y * 12., 2721, 2);
        let ripple = 0.78 + 0.34 * (below * 260. + 9. * ripple + px * 20.).sin();
        let sunny = (0.80 - 0.12 * k) * (-below / (0.26 + 0.10 * k)).exp();
        let glance = (1.08 - 0.17 * across.abs()).clamp(0.4, 1.) * smooth(PI, 1.7, across);
        let light = sunny * ripple * glance * (1. - lee) + 0.045 * lee;
        let edge = 0.92 * hair(below) * (1. - 0.6 * lee);
        let spine = 0.75 * bell(across, 0.045) * (-depth * 0.55).exp();
        hit = Some(
            Dot::new(light.max(edge).max(spine), mix(glow, tint, 0.12 + 0.16 * k))
                .air(0.06, tint)
                .drawn(edge > 0.3),
        );
    }
    if let Some(dot) = hit {
        return dot;
    }
    let r = fit(aspect, 0.22, 0.165);
    let d = (px - aspect * 0.70).hypot(y - 0.50) / r;
    let haze = smooth(0.12, 0.66, y);
    if d < 1. {
        // Thin cloud across the lower face.
        let bars = fbm(px * 2.2, y * 46., 2731, 2);
        let cut = smooth(0.52, 0.60, bars) * smooth(0.47, 0.55, y);
        return Dot::new(0.92 - 0.62 * cut - 0.12 * d * d, glow).air(0.35, glow);
    }
    let streak = 0.42 * haze * smooth(0.54, 0.74, fbm(px * 1.4, y * 30., 2741, 4));
    Dot::new(streak * (-(d - 1.) * 0.45).exp(), mix(glow, tint, 0.4)).air(
        0.36 * (-(d - 1.) * 1.3).exp() + 0.16 * haze,
        mix(glow, tint, 0.55),
    )
}

/// Above the weather: cumulus to the horizon.
fn clouds(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, slate) = (rgb(look.glow), rgb(look.sky));
    let paper = look.paper.is_some();
    let body = if paper {
        mix(slate, glow, 0.30)
    } else {
        rgb(look.aura)
    };
    for (i, (base, wide, tall, seed)) in [
        (1.02f32, 0.190f32, 0.200f32, 2811i64),
        (0.87, 0.135, 0.165, 2821),
        (0.755, 0.095, 0.120, 2831),
        (0.675, 0.060, 0.070, 2841),
    ]
    .into_iter()
    .enumerate()
    {
        // The front bank first. Its top is the tops of overlapping rounds,
        // heaped higher here and there.
        let far = i as f32 / 3.;
        let heap = |x: f32| {
            let slow = fbm(x * (1.5 + 0.7 * i as f32), 0.3, seed + 9, 2);
            tall * smooth(0.25, 0.75, slow)
        };
        let mut top = base;
        let mut lap = 0f32;
        for (step, size, lift) in [
            (1f32, 0.62f32, 0f32),
            (0.55, 0.36, 0.20),
            (0.30, 0.20, 0.34),
        ] {
            let step = wide * step;
            let k0 = (px / step).floor() as i64;
            for k in k0 - 2..=k0 + 2 {
                let mx = (k as f32 + 0.2 + 0.6 * hash(k, 1, seed)) * step;
                let r = wide * size * (0.65 + 0.55 * hash(k, 2, seed));
                let my = base - heap(mx) - wide * lift * hash(k, 3, seed);
                let dx = (px - mx) / r;
                if dx.abs() >= 1. {
                    continue;
                }
                let line = my - r * (1. - dx * dx).sqrt();
                // A round's own edge shows faintly inside the bank.
                lap = lap.max(hair(y - line) * smooth(0.95, 0.4, dx.abs()));
                top = top.min(line);
            }
        }
        if y < top {
            continue;
        }
        let below = (y - top) / (wide * 1.25);
        // White tops, deepening to the bank in front. By night, lit tops.
        let light = if paper {
            (0.58 - 0.26 * far) * smooth(0.06, 1.1, below)
        } else {
            (0.80 - 0.34 * far) * (-below * 1.9).exp()
        };
        let edge = hair(y - top) * (0.55 - 0.25 * far);
        let light = light.max(edge).max(0.26 * lap * smooth(0.9, 0.2, below));
        return Dot::new(light, body).air(0.10, body).drawn(edge > 0.2);
    }
    let r = fit(aspect, 0.16, 0.100);
    let d = (px - aspect * 0.74).hypot(y - 0.33) / r;
    let ring = |at: f32, light: f32| light * hair((d - at) * r);
    let rings = ring(1.55, 0.34).max(ring(2.2, 0.24)).max(ring(2.95, 0.16));
    let light = if d < 1. { 0.90 - 0.25 * d * d } else { rings };
    Dot::new(light, glow)
        .air(0.20 * (-(d - 1.).max(0.) * 0.6).exp(), glow)
        .drawn(d >= 1. && rings > 0.08)
}

/// A nursery of stars, crossed by lanes of dust.
fn nebula(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, tint, aura) = (rgb(look.glow), rgb(look.tint), rgb(look.aura));
    let (dx, dy) = (px - aspect * 0.66, y - 0.56);
    let w1 = fbm(px * 2.2, y * 2.2, 2911, 4);
    let w2 = fbm(px * 2.2 + 9., y * 2.2 + 4., 2921, 4);
    let gas = fbm(px * 2.6 + w1 * 2.2, y * 2.6 + w2 * 2.2, 2931, 5);
    let (u, v) = turn(dx, dy, -0.45);
    let room = bell(u, 0.72 * aspect.min(1.5)) * bell(v + 0.10 * (u * 4.).sin(), 0.34);
    let cloud = smooth(0.30, 0.72, gas + 0.10 * room) * room;
    // Dark lanes wander through it, lit along one bank.
    let lane = |y: f32| {
        let n = fbm(px * 1.9 + w2 * 1.5 + 3., y * 3.4 + w1 * 2.2, 2941, 4);
        n - 0.5
    };
    let here = lane(y);
    let dust = bell(here, 0.045) * smooth(0.10, 0.45, room);
    let bank = bell(here - 0.055, 0.022) * smooth(0.25, 0.7, room);
    let light = cloud * (0.16 + 0.62 * gas) * (1. - 0.93 * dust) + 0.30 * bank * cloud;
    let core = 0.20 * (-(u / 0.26).powi(2) - (v / 0.15).powi(2)).exp() * (1. - 0.8 * dust);
    let star = stars(px, y, 2961, 0.0030 + 0.010 * room) * (1. - 0.7 * dust);
    let mut young = 0f32;
    for (x, at, size) in [
        (0.05f32, -0.06f32, 0.085f32),
        (0.13, 0.03, 0.045),
        (-0.06, 0.05, 0.038),
        (0.01, -0.15, 0.030),
        (0.22, -0.11, 0.034),
    ] {
        young = young.max(glint(dx - x, dy - at, size));
    }
    let hue = mix(mix(tint, glow, 0.5), aura, smooth(0.42, 0.66, w1));
    let light = (light + core).max(star).max(young);
    Dot::new(light, mix(hue, glow, young)).air(0.34 * cloud * (1. - 0.8 * dust), hue)
}

/// A star's last breath, looking back.
fn eye(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, tint, aura) = (rgb(look.glow), rgb(look.tint), rgb(look.aura));
    let r = fit(aspect, 0.25, 0.30);
    let (u, v) = turn((px - aspect * 0.70) / r, (y - 0.60) / r, 0.5);
    let (dx, dy) = (u / 1.16, v / 0.92);
    let d = dx.hypot(dy).max(1e-4);
    let (cx, cy) = (dx / d, dy / d);
    // Noise round the circle has no seam.
    let lash = fbm(cx * 19. + 20., cy * 19. + d * 1.5, 3011, 4);
    let broad = fbm(cx * 2.4 + 5., cy * 2.4, 3021, 3);
    let wall = 0.86 + 0.13 * (broad - 0.5);
    let ring = bell(d - wall, 0.17) * (0.52 + 0.62 * smooth(0.30, 0.70, lash));
    let inner = bell(d - 0.62, 0.030) * smooth(0.46, 0.62, fbm(cx * 21., cy * 21., 3031, 2));
    // Knots with tails, all pointing out.
    let spoke = smooth(0.55, 0.66, fbm(cx * 26. + 7., cy * 26., 3041, 2));
    let tails = 0.7 * spoke * smooth(0.52, 0.60, d) * smooth(1.05, 0.60, d);
    let shell = 0.42 * bell(d - 1.42 - 0.12 * (broad - 0.5), 0.09) * smooth(0.36, 0.66, lash);
    let iris = 0.20 * smooth(0.60, 0.10, d) * fbm(dx * 5., dy * 5., 3051, 3);
    let star = glint(px - aspect * 0.70, y - 0.60, r * 0.20);
    let light = ring.max(inner).max(tails).max(shell).max(iris).max(star);
    let field = if d > 1.7 {
        stars(px, y, 3061, 0.0034)
    } else {
        0.
    };
    let hue = if d < 0.60 {
        mix(aura, glow, 0.45)
    } else {
        mix(glow, tint, smooth(0.75, 1.3, d) * 0.8)
    };
    Dot::new(light.max(field), hue).air(0.26 * bell(d - 0.8, 0.55), glow)
}

/// Firs standing in ground mist, the moon behind them.
fn pines(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let glow = rgb(look.glow);
    let pale = mix(glow, rgb(look.aura), 0.35);
    let (mx0, my0) = (aspect * 0.70, 0.44);
    for (i, (base, wide, tall, seed)) in [
        (1.05f32, 0.135f32, 0.42f32, 3111i64),
        (0.95, 0.080, 0.27, 3121),
        (0.875, 0.050, 0.165, 3131),
        (0.815, 0.030, 0.090, 3141),
    ]
    .into_iter()
    .enumerate()
    {
        let k0 = (px / wide).floor() as i64;
        let ground = base - 0.05 * fbm(px * 2.2, 0.4, seed + 5, 3);
        let mut inside = y > ground;
        let mut edge = 0f32;
        for k in k0 - 2..=k0 + 2 {
            let h = tall * (0.42 + 0.66 * hash(k, 0, seed));
            let mx = (k as f32 + 0.15 + 0.7 * hash(k, 1, seed)) * wide;
            let down = (y - (ground + 0.02 - h)) / h;
            if !(0. ..1.05).contains(&down) {
                continue;
            }
            // Boughs: a saw-edged cone, drooping at each tier.
            let tier = (down * 10.).fract();
            let spread = h * 0.20;
            let half = spread * (down.powf(0.9) * (0.55 + 0.45 * tier)) + 0.0022;
            let jag = 0.14 * spread * down * (hash((y / 0.006) as i64, k, seed + 2) - 0.5);
            let side = (px - mx).abs() - half - jag;
            if side < 0. {
                inside = true;
                // Moonlight catches the side that faces it.
                if (mx0 - mx) * (px - mx) > 0. {
                    edge = edge.max(bell(side, 0.0036) * (0.35 + 0.65 * tier));
                }
            }
        }
        if inside {
            // Each row back is paler, sunk in the mist before it.
            let far = i as f32 / 3.;
            let mist = 0.34 * far.powf(1.2) + 0.10 * far * smooth(ground - tall, ground, y);
            let light = mist.max((0.60 - 0.25 * far) * edge);
            return Dot::new(light, pale).air(0.015 + 0.15 * far, pale);
        }
    }
    let r = fit(aspect, 0.22, 0.165);
    let (dx, dy) = ((px - mx0) / r, (y - my0) / r);
    let d = dx.hypot(dy);
    if d < 1. {
        return Dot::new(full_moon(dx, dy, 3151), glow).air(0.3, glow);
    }
    let veil = smooth(0.50, 0.72, fbm(px * 1.4, y * 13., 3161, 4)) * bell(y - 0.50, 0.15);
    let light = (0.46 * veil * (-(d - 1.) * 0.6).exp()).max(stars(px, y, 3171, 0.0026));
    let low = 0.14 * smooth(0.45, 0.85, y);
    Dot::new(light, pale).air(0.30 * (-(d - 1.) * 1.1).exp() + low, pale)
}

/// Buttes under a sliced sun.
fn mesa(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, tint) = (rgb(look.glow), rgb(look.tint));
    let warm = mix(glow, tint, 0.25);
    // (middle, half width, top, foot): flat caps on spreading skirts.
    for (mid, half, top, foot, k) in [
        (0.96f32, 0.115f32, 0.585f32, 0.90f32, 0f32),
        (0.42, 0.055, 0.700, 0.90, 0.),
        (0.60, 0.030, 0.725, 0.84, 1.),
        (0.80, 0.060, 0.690, 0.84, 1.),
    ] {
        let mid = mid * aspect;
        let half = half * aspect.min(1.7);
        if !(top..foot).contains(&y) {
            continue;
        }
        let down = (y - top) / (foot - top);
        // A cliff, then scree.
        let skirt =
            half * (1. + 0.05 * smooth(0., 0.45, down) + 1.05 * smooth(0.42, 1., down).powf(1.4));
        let rough = 0.008 * (fbm(y * 38., mid, 3211, 3) - 0.5);
        let q = (px - mid) / (skirt + rough);
        if q.abs() < 1. {
            let strata = 0.55 + 0.45 * ((y * 175. + 2.4 * fbm(px * 4., y * 6., 3221, 2)).sin());
            let flute = 0.55 + 0.75 * fbm(px * 34., y * 2.5, 3231, 3);
            let day = smooth(0.35, -0.75, q);
            let light = (0.07 + 0.52 * day * flute * strata) * (1. - 0.38 * k);
            let cap = 0.72 * bell(y - top, 0.004) * (0.35 + 0.65 * day);
            return Dot::new(light.max(cap), warm).air(0.05 + 0.03 * k, tint);
        }
    }
    let ground = 0.84 + 0.006 * (fbm(px * 6., 0.2, 3241, 3) - 0.5);
    if y > ground {
        let t = (y - ground) / 0.16;
        let row = fbm(px * 3. / (0.2 + t), 9. / (0.12 + t), 3251, 3);
        let light =
            0.30 * smooth(0.48, 0.66, row) * (1. - 0.55 * t) + 0.5 * bell(y - ground, 0.003);
        return Dot::new(light, warm).air(0.03, tint);
    }
    let r = fit(aspect, 0.26, 0.235);
    let (dx, dy) = ((px - aspect * 0.68) / r, (y - 0.60) / r);
    let d = dx.hypot(dy);
    if d < 1. {
        // Slats that widen as they near the ground.
        let t = (dy + 0.25) / 1.25;
        let slat = t > 0. && (t * 7.5).fract() < 0.16 + 0.42 * t;
        let light = if slat {
            0.
        } else {
            0.88 - 0.34 * smooth(-1., 1., dy)
        };
        return Dot::new(light, glow).air(0.13, glow);
    }
    Dot::new(stars(px, y, 3261, 0.0022) * smooth(0.6, 0.2, y), glow)
        .air(0.24 * (-(d - 1.) * 1.6).exp(), warm)
}

/// After Hokusai: one wave about to fall, and the mountain it dwarfs.
fn wave(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, aura) = (rgb(look.glow), rgb(look.aura));
    let sea = if look.paper.is_some() {
        rgb(look.sky)
    } else {
        mix(aura, rgb(look.hot), 0.25)
    };
    let k = fit(aspect, 0.62, 1.);
    // The hollow under the crest; the wave wraps round it.
    let (hx, hy) = (aspect * 0.70, 0.800 - 0.145 * k);
    let (dx, dy) = ((px - hx) / k, (y - hy) / k);
    let r = dx.hypot(dy);
    let a = dy.atan2(dx);
    let hollow = 0.165;
    // Swept from the trough (right, 0) back round the left to the tip.
    let sweep = (-a).rem_euclid(TAU);
    let tip = 0.62 + PI * 0.10;
    let body = ((TAU - sweep) / (TAU - tip)).clamp(0., 1.);
    let thick = 0.055 + 0.33 * (1. - body).powf(0.85) * smooth(0., 0.12, 1. - body);
    let claw = 0.018 * (a * 23.).sin().abs() * smooth(0.45, 0.95, body);
    // Out of the hollow the water runs on nearly level, not round the tube.
    let out = (dx - 0.62 * hollow).max(0.);
    let level = 0.785 * hollow - 0.10 * out + 0.012 * (out * 16.).sin();
    let running = dx > 0.62 * hollow && a > -tip;
    let on_wave = if running {
        dy > level
    } else {
        sweep > tip && r > hollow - claw * 0.8 && r < hollow + thick + claw
    };
    // Ordinary swell in front of and behind it.
    let swell = 0.80 - 0.045 * (px * 5.2 / k + 0.6).sin() - 0.022 * (px * 11. / k).sin();
    let front = 0.905 - 0.035 * (px * 6.3 / k + 2.6).sin();
    if y > front {
        let depth = y - front;
        let line = bell(
            ((depth + 0.012 * (px * 14.).sin()) * 34.).fract() - 0.5,
            0.17,
        );
        let foam = 0.9 * bell(depth, 0.0055);
        return Dot::new(foam.max(0.52 * line * (-depth * 7.).exp()), sea).air(0.06, sea);
    }
    if on_wave && running {
        let depth = (dy - level) * k;
        let band = (depth * 27.).fract();
        let stripe = smooth(0.40, 0.52, band) * smooth(1., 0.90, band);
        let light = (0.9 * hair(depth)).max(0.55 * stripe * (-depth * 3.).exp());
        return Dot::new(light, sea).air(0.08, sea);
    }
    if on_wave {
        let in_from = (r - hollow) / (thick + claw);
        // Bands of blue running up the back and over.
        let band = ((r - hollow) * 27. + 0.9 * body).fract();
        let stripe = smooth(0.40, 0.52, band) * smooth(1., 0.90, band);
        let crest = smooth(0.52, 0.95, body);
        let edge = 0.95 * bell((1. - in_from) * thick, 0.006 + 0.012 * crest);
        let lip = 0.85 * bell(in_from * thick, 0.005 + 0.010 * crest);
        let froth = crest * smooth(0.42, 0.60, fbm(px * 42., y * 42., 3311, 2));
        return Dot::new(edge.max(lip).max(0.60 * stripe).max(0.8 * froth), sea).air(0.08, sea);
    }
    // Spray flung off the crest.
    let cell = 0.0125;
    let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
    let near = smooth(0.17, 0., (r - hollow - 0.08).abs())
        * smooth(1.9, 0.9, sweep)
        * smooth(0.05, 0.6, sweep);
    let spray = if hash(ix, iy, 3321) < 0.42 * near {
        let (qx, qy) = (px / cell - ix as f32 - 0.5, y / cell - iy as f32 - 0.5);
        0.9 * bell(qx.hypot(qy), 0.30)
    } else {
        0.
    };
    if y > swell {
        let depth = y - swell;
        let line = bell((depth * 30.).fract() - 0.5, 0.17);
        let light = (0.75 * bell(depth, 0.005)).max(0.40 * line * (-depth * 8.).exp());
        return Dot::new(light.max(spray), sea).air(0.05, sea);
    }
    // The mountain, small and far, seen through the hollow's mouth.
    let (mx, my) = (px - hx - 0.30 * k, y - hy + 0.015);
    let cone = 0.62 * mx.abs() + 0.9 * mx * mx;
    if my > cone && dy < level {
        let snow = my < 0.040 + 0.012 * (mx * 190.).sin();
        let light: f32 = if snow { 0.85 } else { 0.24 };
        return Dot::new(light.max(spray), sea).air(0.10, sea);
    }
    let sun_r = fit(aspect, 0.12, 0.070);
    let sun = (px - aspect * 0.70 - 0.30 * k).hypot(y - 0.30) / sun_r;
    if sun < 1. {
        return Dot::new(0.88, glow);
    }
    let haze = 0.22 * smooth(0.55, 0.72, fbm(px * 1.3, y * 26., 3331, 3)) * bell(y - 0.5, 0.14);
    Dot::new(haze.max(spray), sea).air(0.12 * smooth(0.2, 0.8, y), rgb(look.sky))
}

/// Northern lights over still water.
fn fjord(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, aura, tint) = (rgb(look.glow), rgb(look.aura), rgb(look.tint));
    let shore = 0.745;
    let water = y > shore;
    // Below the shore is the same view upside down, broken by ripples.
    let depth = y - shore;
    let (qx, qy) = if water {
        let shake = 0.010 * fbm(px * 5., depth * 90., 3411, 2) * (0.3 + 6. * depth);
        (px + shake, shore - depth * 2.1)
    } else {
        (px, y)
    };
    let peak = |x: f32, base: f32, amp: f32, wide: f32, seed: i64| {
        let k0 = (x / wide).floor() as i64;
        let mut best = (f32::MAX, 0f32);
        for k in k0 - 3..=k0 + 3 {
            let mx = (k as f32 + 0.2 + 0.6 * hash(k, 0, seed)) * wide;
            let top = base - amp * (0.30 + 0.70 * hash(k, 1, seed));
            let line = top + (0.70 + 0.75 * hash(k, 2, seed)) * (x - mx).abs();
            if line < best.0 {
                best = (line, mx);
            }
        }
        (
            best.0 + 0.020 * (fbm(x * 11., 0.5, seed + 1, 4) - 0.5),
            best.1,
        )
    };
    let open = smooth(0.05, 0.34, (qx - aspect * 0.60).abs());
    let mut dot = None;
    for (base, amp, wide, seed, near) in [
        (0.80f32, 0.36f32, 0.33f32, 3421i64, 1f32),
        (0.765, 0.27, 0.21, 3431, 0.),
    ] {
        let (line, mx) = peak(
            qx,
            base + 0.05 * (1. - open) * near,
            amp * (0.55 + 0.45 * open),
            wide,
            seed,
        );
        if qy > line {
            let below = qy - line;
            let face = qx > mx - 0.10 * below;
            let gully = fbm(qx * 15. + qy * 8., qy * 26., seed + 3, 3);
            let snow = (-below / (0.13 + 0.06 * near)).exp() * (0.35 + 1.05 * gully);
            let light = if face { 0.92 * snow } else { 0.24 * snow } + 0.45 * hair(below);
            dot = Some(Dot::new(light * (0.72 + 0.28 * near), glow).air(0.05, rgb(look.sky)));
            break;
        }
    }
    let mut dot = dot.unwrap_or_else(|| {
        let bend = fbm(qx * 1.7, 0.3, 3441, 3);
        let foot = 0.46 + 0.10 * (qx * 3.3 + bend * 2.6).sin() - 0.10 * (qx / aspect - 0.5);
        let up = foot - qy;
        let ray = fbm(qx * 58. + 3. * bend, qy * 1.4, 3451, 3);
        let curtain = if up > 0. {
            (-up / (0.05 + 0.24 * ray)).exp()
        } else {
            (up / 0.010).exp()
        };
        let side = smooth(0.12, 0.60, qx / aspect);
        let light = curtain * (0.22 + 0.95 * smooth(0.28, 0.72, ray)) * side;
        let hue = mix(aura, tint, smooth(0.04, 0.26, up));
        Dot::new(light.max(stars(qx, qy, 3461, 0.0032)), hue).air(0.24 * curtain * side, hue)
    });
    if water {
        let gone = (-depth * 2.2).exp() * (0.52 + 0.35 * fbm(px * 9., depth * 120., 3471, 2));
        dot.light = (dot.light * gone).max(0.6 * bell(depth, 0.0028));
        dot.air *= 0.5;
    }
    dot
}

/// A dark world with its cities lit, and a moon going by.
fn twins(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, rim_hue) = (rgb(look.glow), rgb(look.rim));
    let mr = fit(aspect, 0.105, 0.088);
    let (mx, my) = ((px - aspect * 0.49) / mr, (y - 0.44) / mr);
    let sun = [-0.42, -0.86, -0.02];
    let m = mx.hypot(my);
    if m < 1. {
        let rock = 0.60 + 0.5 * fbm(mx * 4., my * 4., 3511, 4);
        let light = lit(mx, my, [-0.45, -0.80, 0.30]) * rock * 1.1;
        return Dot::new(light.max(0.07 * rock), glow).air(0.05, rgb(look.sky));
    }
    let r = fit(aspect, 0.62, 0.74);
    let (dx, dy) = ((px - aspect * 0.80) / r, (y - 1.10) / r);
    let d = dx.hypot(dy);
    let toward = (0.5 + 0.5 * (dx * sun[0] + dy * sun[1]) / d).clamp(0., 1.);
    if d < 1. {
        let z = (1. - d * d).sqrt();
        let (gx, gy) = (dx / (0.35 + z), dy / (0.35 + z));
        let land = smooth(0.47, 0.55, fbm(gx * 2.3 + 6., gy * 2.3, 3521, 5));
        // Lights crowd along coasts and thin inland.
        let crowd = smooth(0.50, 0.74, fbm(gx * 7., gy * 7. + 3., 3531, 3)) * land;
        let cell = 0.0062;
        let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
        let city = if hash(ix, iy, 3541) < 0.55 * crowd * z.sqrt() {
            0.35 + 0.6 * hash(ix, iy, 3542)
        } else {
            0.
        };
        // Dawn: a thin lit edge, and cloud catching it.
        let dawn = (-(1. - d) / 0.045).exp() * toward.powf(1.5);
        let cloud = 0.5 + 0.8 * fbm(gx * 9., gy * 16., 3551, 3);
        let light = (dawn * cloud * 1.05).max(city).max(0.05 * land);
        return Dot::new(light, glow).air(0.10 + 0.20 * dawn, rgb(look.sky));
    }
    let out = d - 1.;
    let line = 0.98 * bell(out, 0.0065) * toward.powf(0.8);
    let glowband = (-out / 0.050).exp() * toward.powi(2);
    let light = line.max(0.62 * glowband).max(stars(px, y, 3561, 0.0034));
    Dot::new(light, mix(glow, rim_hue, 0.4)).air(0.42 * (-out / 0.13).exp() * toward, rim_hue)
}

/// One bloom, petal over petal.
fn rose(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, tint) = (rgb(look.glow), rgb(look.tint));
    let size = fit(aspect, 0.30, 0.37);
    let (dx, dy) = ((px - aspect * 0.70) / size, (y - 0.62) / size);
    let golden = PI * (3. - 5f32.sqrt());
    let d = dx.hypot(dy);
    if d < 1.35 {
        // From the heart outward: the first petal that covers the dot wins.
        for i in 0..34 {
            let k = i as f32;
            let out = 0.018 + 0.134 * k.sqrt();
            let a = k * golden + 0.9;
            let half = 0.062 + 0.070 * k.sqrt();
            let (ux, uy) = turn(dx, dy, a);
            // Petals are wider than long and flare at the lip.
            let (qx, qy) = ((ux - out * 0.72) / (half * 0.94), uy / (half * 1.22));
            let lip = 1. + 0.050 * (uy.atan2(ux) * 9. + k).sin();
            let q = qx.hypot(qy) / lip;
            if q >= 1. || ux < -half * 0.2 {
                continue;
            }
            // Curled edge bright, throat dark, fine veins between.
            let lift = smooth(-0.5, 1., qx);
            let curl = bell(1. - q, 0.085 + 0.09 * (-k * 0.3).exp()) * (0.35 + 0.65 * lift);
            let (wx, wy) = turn(1., 0., -a);
            let day = 0.60 - 0.30 * wx - 0.38 * wy;
            let vein = 0.86 + 0.22 * (qy * 17. + k).sin();
            let bowl = lift.powf(1.4) * (0.70 - 0.22 * q) * vein;
            let light = (0.05 + bowl * day.max(0.12)).max(0.92 * curl * (0.40 + 0.60 * day));
            let hue = mix(glow, tint, 0.45 * smooth(6., 34., k));
            return Dot::new(light, hue).air(0.10, hue);
        }
    }
    // Loose pollen drifting up and away.
    let cell = 0.021;
    let (ix, iy) = ((px / cell).floor() as i64, (y / cell).floor() as i64);
    let drift = bell(d - 1.35, 0.75) * smooth(0.9, -0.7, dx + dy);
    let mote = if hash(ix, iy, 3611) < 0.085 * drift {
        let (qx, qy) = (px / cell - ix as f32 - 0.5, y / cell - iy as f32 - 0.5);
        (0.3 + 0.6 * hash(ix, iy, 3612)) * bell(qx.hypot(qy), 0.13)
    } else {
        0.
    };
    Dot::new(mote.max(stars(px, y, 3621, 0.0016)), glow)
        .air(0.17 * (-(d - 1.).max(0.) * 2.2).exp(), tint)
}

/// The sun on an observer's chart, spots marked.
fn sunspots(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, aura) = (rgb(look.glow), rgb(look.aura));
    let r = fit(aspect, 0.27, 0.325);
    let (dx, dy) = ((px - aspect * 0.71) / r, (y - 0.61) / r);
    let d = dx.hypot(dy);
    if d < 1. {
        let z = (1. - d * d).sqrt();
        let (u, v) = turn(dx, dy, -0.30);
        let (lat, lon) = (
            v.clamp(-1., 1.).asin(),
            (u / (1. - v * v).max(1e-3).sqrt()).clamp(-1., 1.).asin(),
        );
        let grain = fbm(dx * 15., dy * 15., 3711, 3);
        let mut light = 0.10 + 0.52 * z.sqrt() * (0.72 + 0.50 * grain);
        // Two belts of spots, leading and trailing in pairs.
        for (sa, so, size) in [
            (-0.33f32, -0.52f32, 0.150f32),
            (-0.37, -0.18, 0.085),
            (-0.27, 0.42, 0.105),
            (0.29, -0.14, 0.135),
            (0.34, 0.20, 0.072),
            (0.24, 0.80, 0.085),
            (-0.31, 0.64, 0.055),
        ] {
            let q = ((lat - sa) * 1.05).hypot((lon - so) * sa.cos()) / size;
            let rag = 0.30 * (fbm(lon * 22., lat * 22., 3721, 3) - 0.5);
            light = light * smooth(0.40, 1.05, q + rag) + 0.26 * bell(q + rag - 0.72, 0.16);
            light += 0.24 * bell(q - 1.45, 0.42) * smooth(0.48, 0.62, grain);
        }
        // Fine meridians and parallels every thirty degrees.
        let step = PI / 6.;
        let near = |a: f32, k: f32| ((a / step) - (a / step).round()).abs() * step * k * r < 0.0026;
        if near(lat, z.max(0.25)) || near(lon, z.max(0.1) * lat.cos()) {
            light *= 0.12;
        }
        return Dot::new(light.max(0.9 * bell(1. - d, 0.010)), glow).air(0.12, glow);
    }
    let a = dy.atan2(dx) / TAU * 72.;
    let tick = (a - a.round()).abs() * TAU / 72. * d * r;
    let tall = if (a.round() as i64).rem_euclid(6) == 0 {
        0.085
    } else {
        0.036
    };
    let marks = d > 1.10 && d < 1.10 + tall && tick < 0.0030;
    let circle = (d - 1.10).abs() * r < 0.0028;
    // The axis runs out past the scale on both sides.
    let (ax, ay) = turn(dx, dy, -0.30);
    let axis = ax.abs() * r < 0.0028 && ay.abs() > 1.0 && ay.abs() < 1.34;
    let light = if marks || circle || axis { 0.55 } else { 0. };
    Dot::new(light, mix(glow, aura, 0.4))
        .air(0.14 * (-(d - 1.) * 3.5).exp(), glow)
        .drawn(light > 0.)
}

/// A city at two in the morning.
fn skyline(look: &Look, px: f32, y: f32, aspect: f32) -> Dot {
    let (glow, tint, aura) = (rgb(look.glow), rgb(look.tint), rgb(look.aura));
    // A lattice tower stands over the roofs, lit from its feet.
    let (tx, top, foot) = (px - aspect * 0.60, 0.335, 0.93);
    let down = (y - top) / (foot - top);
    for (i, (wide, low, high, seed)) in [
        (0.082f32, 0.90f32, 0.66f32, 3811i64),
        (0.058, 0.80, 0.545, 3821),
        (0.043, 0.72, 0.50, 3831),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 1 && (0. ..1.).contains(&down) {
            let half = 0.0035 + 0.075 * down.powf(2.3) + 0.006 * smooth(0.20, 0.26, down);
            if tx.abs() < half {
                let braced = ((down * 34. + tx / half * 1.).fract() - 0.5).abs() < 0.16
                    || ((down * 34. - tx / half * 1.).fract() - 0.5).abs() < 0.16;
                let leg = half - tx.abs() < 0.0040;
                let deck = (down - 0.33).abs() < 0.012 || (down - 0.62).abs() < 0.014;
                let arch = down > 0.80 && tx.abs() < half * 0.62 * smooth(0.80, 1., down).sqrt();
                if (leg || braced || deck) && !arch {
                    return Dot::new(if deck { 0.95 } else { 0.50 + 0.30 * down }, tint);
                }
            }
        }
        let k = (px / wide).floor() as i64;
        let (inset, h) = (0.06 * hash(k, 3, seed), hash(k, 0, seed));
        let across = px / wide - k as f32;
        // Tallest toward the middle of the picture's right side.
        let rise = 0.35 + 0.65 * bell(px - aspect * 0.76, 0.42 * aspect.min(1.6));
        let mut roof = low - (low - high) * h * rise;
        if hash(k, 1, seed) < 0.38 && (0.28..0.72).contains(&across) {
            roof -= 0.026;
        }
        let mast = hash(k, 2, seed) < 0.24 && (across - 0.5).abs() * wide < 0.0018;
        if mast && y > roof - 0.055 && y < roof {
            let lamp = y < roof - 0.050;
            return Dot::new(if lamp { 0.95 } else { 0.34 }, tint);
        }
        if y < roof || across < inset || across > 1. - inset {
            continue;
        }
        let far = i as f32;
        // Windows in rows, most of them dark, some floors all lit.
        let (cw, ch) = (0.0098, 0.0125);
        let (cx, cy) = ((px / cw).floor() as i64, ((y - roof) / ch).floor() as i64);
        let (fx, fy) = (px / cw - cx as f32, (y - roof) / ch - cy as f32);
        let pane = (0.22..0.80).contains(&fx) && (0.28..0.74).contains(&fy) && cy > 0;
        let floor_on = hash(cy, k, seed + 4) < 0.10;
        let awake =
            hash(cx, cy + k * 91, seed + 5) < if floor_on { 0.85 } else { 0.20 - 0.03 * far };
        let hue = match hash(cx, cy, seed + 6) {
            h if h < 0.62 => glow,
            h if h < 0.84 => aura,
            _ => tint,
        };
        let light = if pane && awake {
            (0.92 - 0.26 * far) * (0.55 + 0.45 * hash(cx, cy, seed + 7))
        } else if y - roof < 0.0035 {
            0.30
        } else {
            0.
        };
        return Dot::new(light, hue).air(0.03 + 0.055 * far, tint);
    }
    let r = fit(aspect, 0.22, 0.175);
    let (dx, dy) = ((px - aspect * 0.77) / r, (y - 0.42) / r);
    let d = dx.hypot(dy);
    let haze = smooth(0.30, 0.86, y);
    if d < 1. {
        let light = 0.88 * full_moon(dx, dy, 3841) - 0.24 * smooth(-0.2, 1., dy);
        return Dot::new(light, glow).air(0.24, glow);
    }
    Dot::new(stars(px, y, 3851, 0.0028) * (1. - haze), glow).air(
        0.22 * (-(d - 1.) * 1.7).exp() + 0.20 * haze,
        mix(glow, tint, 0.5),
    )
}

// ── live light ───────────────────────────────────────────────────────────

/// The edge of the ground in the earthrise.
fn moon_horizon(px: f32, aspect: f32) -> f32 {
    let across = px - aspect * 0.5;
    0.735 + 0.10 * across * across + 0.022 * (fbm(px * 7., 3.5, 1601, 4) - 0.5)
}

/// Whether a plate has light that moves over its print.
pub(super) fn lively(scene: Scene) -> bool {
    [RINGS, EARTHRISE, METEORS, TRANSIT, SPIRAL].contains(&scene)
}

/// The moving light of the five apps' own plates: small lit dots, placed by
/// the same geometry the print uses. `phase` runs 0 to 1 and joins up.
/// `dot` takes a place, a width (both in window heights) and a strength.
pub(super) fn live(scene: Scene, aspect: f32, phase: f32, mut dot: impl FnMut(f32, f32, f32, f32)) {
    // A strip shows the middle of a wider plate: put its light there too.
    let shown = aspect;
    let aspect = if scene == METEORS {
        aspect
    } else {
        strip(0., aspect).1
    };
    let mut dot = |x: f32, y: f32, width: f32, strength: f32| {
        let x = if aspect == shown {
            x
        } else {
            ((x / aspect - STRIP_MIDDLE) * STRIP_ZOOM + 0.5) * shown
        };
        dot(x, y, width, strength)
    };
    let turned = phase * TAU;
    if scene == RINGS {
        // Ice catching the sun as it rides round the two broad bands.
        let r = fit(aspect, 0.36, 0.46);
        for i in 0..120 {
            let t = if i % 3 == 0 {
                0.66 + 0.22 * hash(i, 0, 5101)
            } else {
                0.18 + 0.35 * hash(i, 0, 5101)
            };
            let q = 1.28 + 1.42 * t;
            let (s, c) = (TAU * hash(i, 1, 5101) + turned).sin_cos();
            let (dx, dy) = turn(q * c, q * s * 0.20, 0.36);
            // Not where the globe or its shadow is in the way.
            if s < 0. && (dx.hypot(dy) < 1.03 || c > 0.) {
                continue;
            }
            let blink = 0.5 + 0.5 * (turned * 5. + TAU * hash(i, 2, 5101)).cos();
            dot(
                aspect * 0.80 + r * dx,
                0.70 + r * dy,
                (r * 0.0095).max(0.0018),
                0.15 + 0.75 * blink.powi(2),
            );
        }
    } else if scene == EARTHRISE {
        // Sunlight running along the edge of the ground.
        let at = aspect * (0.5 + 0.42 * turned.sin());
        for i in 0..100 {
            let px = aspect * (i as f32 + hash(i, 0, 5201)) / 100.;
            let near = bell(px - at, 0.20 * aspect.max(0.4));
            let blink = 0.55 + 0.45 * (turned * 6. + TAU * hash(i, 1, 5201)).cos();
            let deep = 0.012 * hash(i, 2, 5201);
            dot(
                px,
                moon_horizon(px, aspect) + 0.003 + deep,
                0.0026,
                0.75 * near * blink,
            );
        }
    } else if scene == METEORS {
        // Sparks shed from the head, back along the trail.
        let ((ox, oy), (hx, hy), broad) = if aspect < STRIP {
            let x = aspect * 0.5;
            ((x, STRIP_TOP), (x, STRIP_HEAD), aspect * 0.5)
        } else {
            let x = aspect * 0.12 - 0.55 * aspect.min(1.);
            ((x, -0.75), (aspect * 0.70, 0.76), 0.05)
        };
        let (vx, vy) = (ox - hx, oy - hy);
        let len = vx.hypot(vy);
        for i in 0..72 {
            let t = (phase * (2 + i % 3) as f32 + hash(i, 0, 5301)).fract();
            let side = broad * (hash(i, 1, 5301) - 0.5) * (0.25 + t);
            let along = 0.80 * t * len.min(1.);
            dot(
                hx + (vx * along - vy * side) / len,
                hy + (vy * along + vx * side) / len,
                0.0034,
                0.85 * (1. - t).powi(2) * smooth(0., 0.06, t),
            );
        }
        dot(hx, hy, 0.007, 0.45 + 0.35 * (turned * 3.).sin());
    } else if scene == TRANSIT {
        // The limb brightening in turn, out from beside the crossing world.
        let r = fit(aspect, 0.52, 0.66);
        let (cx, cy) = (aspect * 0.86, 0.98);
        for j in -60..=60 {
            let t = j as f32 * 0.013;
            let (s, c) = (-2.36 + t).sin_cos();
            let wave = 0.5 + 0.5 * (turned * 3. - t.abs() * 7.).cos();
            let fall = (1. - t.abs() / 0.80).max(0.).powf(1.4);
            dot(
                cx + r * 0.995 * c,
                cy + r * 0.995 * s,
                r * 0.009,
                fall * (0.08 + 0.62 * wave * wave),
            );
        }
    } else if scene == SPIRAL {
        // Starlight winding outward along the two arms.
        let size = fit(aspect, 0.46, 0.60);
        for i in 0..90 {
            let t = (phase * (1 + i % 2) as f32 + hash(i, 0, 5501)).fract();
            let r = 0.07 + 0.72 * t;
            let mut a = 3.1 * (r + 0.05).ln() + (i % 2) as f32 * TAU * 0.5;
            // The print's arms wander; settle onto the same line.
            for _ in 0..3 {
                let (s, c) = a.sin_cos();
                let wander = fbm(r * c * 3. + 7., r * s * 3., 1901, 4) - 0.5;
                a = 3.1 * (r + 0.05).ln() + (i % 2) as f32 * TAU * 0.5 - wander * 1.15;
            }
            a += 0.34 * (hash(i, 1, 5501) - 0.5);
            let (s, c) = a.sin_cos();
            let (dx, dy) = turn(r * c, r * s * 0.46, 0.42);
            let blink = 0.6 + 0.4 * (turned * 4. + TAU * hash(i, 2, 5501)).cos();
            dot(
                aspect * 0.66 + size * dx,
                0.58 + size * dy,
                (size * 0.006).max(0.0016),
                0.75 * blink * smooth(0., 0.12, t) * (1. - t).powf(0.8),
            );
        }
    }
}
