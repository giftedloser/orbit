use super::*;
pub const ECLIPSE: Scene = Scene::Own(&OwnScene {
    name: "eclipse",
    label: "Eclipse",
    dot: eclipse_dot,
});

/// Printed dot by dot, as the kit's moon and comet are: a total eclipse. The moon's disc, darker than the sky, inside a thin ring of
/// light; the corona streaming off it in faint filaments; and one bright
/// bead on the ring where the sun breaks through, with the family's glint.
/// Low on the open side of the picture, like Moon's crescent, so text never
/// starts on it. The app icon prints the same mark.
fn eclipse_dot(look: &Look, x: f32, y: f32, aspect: f32, threshold: f32) -> Rgb {
    let deep = rgb(look.deep);
    let glow = rgb(look.glow);
    let hot = rgb(look.hot);
    let paper = look.paper.map(rgb);
    let (cx, cy, radius) = eclipse_frame(aspect);
    let (px, py) = (x * aspect, y);
    let (dx, dy) = ((px - cx) / radius, (py - cy) / radius);
    let r = (dx * dx + dy * dy).sqrt();
    let in_disc = r < 1.0;
    let floor = |v: f32| if v < 0.045 { 0.0 } else { v.min(1.0) };

    // The ring: thin, just outside the disc's edge.
    let ring = floor((-((r - 1.02) / 0.026).powi(2)).exp());
    // The corona: soft light off the rim, combed into filaments that run
    // outward. Noise is sampled round the circle, so it has no seam.
    let (ux, uy) = (dx / r.max(1e-4), dy / r.max(1e-4));
    let broad = fbm(ux * 1.6 + 3.0, uy * 1.6 - 2.0, 617, 3);
    // Wind combs the outer streamers into curved rays. Sample the
    // direction vector instead of an angle to keep the seam invisible.
    let twist = 0.16 * (r - 1.) * (broad - 0.38);
    let (nx, ny) = (ux - uy * twist, uy + ux * twist);
    let fil = fbm(nx * 12. + 11., ny * 12. - r * 0.44, 613, 4);
    let ray = smooth(0.43, 0.72, fil);
    let corona = if in_disc {
        0.0
    } else {
        let fall = (-(r - 1.0) / (0.09 + 0.38 * broad.powi(2) + 0.13 * ray)).exp();
        floor(fall * (0.21 + 0.72 * ray) + 0.58 * (-(r - 1.) / 0.065).exp())
    };

    // The bead, up and to the left on the ring, facing the open picture.
    let at = ECLIPSE_BEAD;
    let (bx, by) = (at.cos() * 1.02, at.sin() * 1.02);
    let (rx, ry) = ((dx - bx) * radius, (dy - by) * radius);
    let bd = (rx * rx + ry * ry).sqrt();
    let core = (-(bd / (radius * 0.07)).powi(2)).exp();
    let bloom = floor((-(bd / (radius * 0.34)).powi(2)).exp());
    let fine = (radius * 0.022).max(0.0022);
    let reach = radius * 0.58;
    let spike = |a: f32, b: f32| (-(a.abs() / fine)).exp() * (-(b.abs() / reach)).exp();
    // The spikes stop at the moon's edge: its disc stays clean.
    let glint = (spike(rx, ry) + spike(ry, rx)).min(1.0) * if in_disc { 0.0 } else { 1.0 };
    let head = floor((core + 0.85 * glint).min(1.0));
    // The ring brightens toward the bead.
    let near = {
        let mut d = (uy.atan2(ux) - at).abs();
        if d > std::f32::consts::PI {
            d = std::f32::consts::TAU - d;
        }
        (-(d / 0.9).powi(2)).exp()
    };
    let ring = ring * (0.6 + 0.4 * near);

    // A few faint stars, clear of the corona.
    let cell = 0.007;
    let (ix, iy) = ((px / cell).floor() as i64, (py / cell).floor() as i64);
    let star = if r > 2.2 && hash(ix, iy, 619) < 0.0028 {
        0.25 + 0.35 * hash(ix, iy, 620)
    } else {
        0.0
    };

    if let Some(paper) = paper {
        // An etching: the disc inked in close dots, the light as the
        // theme's ink, darkest where it is brightest.
        let ink = mix(glow, deep, 0.35);
        let shadow = mix(deep, paper, 0.5);
        let mut col = paper;
        if in_disc && 0.32 + 0.36 * r.powi(3) > threshold {
            col = shadow;
        }
        if corona > threshold.max(0.04) {
            col = mix(paper, ink, 0.2 + 0.4 * smooth(0.0, 0.9, corona));
        }
        if ring > threshold {
            col = mix(ink, deep, 0.25);
        }
        if head + 0.5 * bloom > threshold.max(0.05) {
            col = mix(paper, ink, 0.62 + 0.35 * head);
        }
        if star > threshold.max(0.05) {
            col = mix(glow, paper, 0.45);
        }
        return col;
    }
    // Bent strands of amber behind the finer gold corona. The disc
    // occludes the glow so the edge stays sharp even at low opacity.
    let amber = [glow[0], glow[1] * 0.56, glow[2] * 0.32];
    let haze = (-(r - 1.).max(0.) * 2.65).exp() * (0.21 + 0.22 * broad);
    let mut col = mix(deep, amber, haze);
    if in_disc {
        // Darker than the sky: the moon in front of the sun.
        col = mix(scale(deep, 0.48), amber, 0.11 * r.powi(14));
    }
    if corona > threshold.max(0.04) {
        let tone = smooth(0.0, 0.9, corona);
        col = mix(
            col,
            mix(amber, glow, 0.32 + 0.68 * tone),
            0.39 + 0.61 * tone,
        );
    }
    if ring > threshold || (r - 1.012).abs() < 0.009 {
        col = mix(hot, WHITE, 0.36 * near);
    }
    if star > threshold.max(0.05) {
        col = scale(mix(hot, WHITE, 0.3), 0.38);
    }
    // The bead, printed in dots like the rest: a white core in a warm bloom.
    col = mix(col, glow, bloom * 0.46);
    if head + 0.6 * bloom > threshold.max(0.05) {
        col = mix(mix(glow, hot, 0.6), WHITE, (core + glint).min(1.0) * 0.8);
    }
    col
}
