//! A theme resolved into ready-to-paint GPUI colours, plus derived tints,
//! and the easing between two of them when the theme changes.

use gpui::{Hsla, Rgba};
use univrs_core::{theme::Theme, Rgb};

pub fn hsla(c: Rgb) -> Hsla {
    Rgba {
        r: c.r as f32 / 255.0,
        g: c.g as f32 / 255.0,
        b: c.b as f32 / 255.0,
        a: c.a as f32 / 255.0,
    }
    .into()
}

pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let m = |x: f32, y: f32| x + (y - x) * t;
    Rgba {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
    .into()
}

fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Rgb {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
}

/// The theme resolved into GPUI colours, plus derived tints.
#[derive(Clone, PartialEq)]
pub struct Palette {
    pub light: bool,
    pub bg: Hsla,
    pub panel: Hsla,
    pub panel_2: Hsla,
    pub terminal: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub fg: Hsla,
    pub fg_muted: Hsla,
    pub fg_dim: Hsla,
    pub fg_faint: Hsla,
    pub accent: Hsla,
    pub accent_fg: Hsla,
    pub accent_soft: Hsla,
    pub accent_line: Hsla,
    pub accent_hover: Hsla,
    pub ok: Hsla,
    pub warn: Hsla,
    pub err: Hsla,
    pub secret: Hsla,
    pub secret_soft: Hsla,
    pub secret_line: Hsla,
    pub hover: Hsla,
    pub backdrop: Hsla,
    pub shadow: Hsla,
    /// Terminal colours as raw RGB for the renderer (index 0..=255 + fg/bg/cursor).
    pub ansi: [Rgb; 256],
    pub term_fg: Rgb,
    pub term_bg: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
}

impl Palette {
    pub fn from_theme(t: &Theme, opacity: f32) -> Self {
        let ui = &t.ui;
        let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut ansi = [Rgb::default(); 256];
        ansi[..8].copy_from_slice(&t.terminal.normal);
        ansi[8..16].copy_from_slice(&t.terminal.bright);
        // 6x6x6 colour cube
        let steps = [0u8, 95, 135, 175, 215, 255];
        for r in 0..6 {
            for g in 0..6 {
                for b in 0..6 {
                    ansi[16 + r * 36 + g * 6 + b] = Rgb {
                        r: steps[r],
                        g: steps[g],
                        b: steps[b],
                        a: 255,
                    };
                }
            }
        }
        for i in 0..24 {
            let v = 8 + i as u8 * 10;
            ansi[232 + i] = Rgb {
                r: v,
                g: v,
                b: v,
                a: 255,
            };
        }
        let accent = ui.accent;
        let hover_base = if t.light {
            Rgb::hex(0x000000)
        } else {
            Rgb::hex(0xffffff)
        };
        Self {
            light: t.light,
            bg: hsla(ui.bg.with_alpha(alpha)),
            panel: hsla(ui.panel.with_alpha(alpha)),
            panel_2: hsla(ui.panel_2),
            terminal: hsla(t.terminal.background.with_alpha(alpha)),
            line: hsla(ui.line),
            line_strong: hsla(ui.line_strong),
            fg: hsla(ui.fg),
            fg_muted: hsla(ui.fg_muted),
            fg_dim: hsla(ui.fg_dim),
            fg_faint: hsla(ui.fg_faint),
            accent: hsla(accent),
            accent_fg: hsla(t.accent_fg()),
            accent_soft: hsla(accent.with_alpha(0x24)),
            accent_line: hsla(accent.with_alpha(0x5c)),
            accent_hover: hsla(accent.mix(Rgb::hex(0xffffff), 0.12)),
            ok: hsla(ui.ok),
            warn: hsla(ui.warn),
            err: hsla(ui.err),
            secret: hsla(ui.secret),
            secret_soft: hsla(ui.secret.with_alpha(0x24)),
            secret_line: hsla(ui.secret.with_alpha(0x66)),
            hover: hsla(hover_base.with_alpha(if t.light { 0x0d } else { 0x0c })),
            backdrop: hsla(Rgb::hex(0x050607).with_alpha(if t.light { 0x40 } else { 0x8c })),
            shadow: hsla(Rgb::hex(0x000000).with_alpha(if t.light { 0x30 } else { 0x80 })),
            ansi,
            term_fg: t.terminal.foreground,
            term_bg: t.terminal.background,
            cursor: t.terminal.cursor,
            selection: t.selection(),
        }
    }

    /// `self` at t = 0, `to` at t = 1. The ANSI cube and greys are the same
    /// in every theme, so only the first sixteen colours need mixing.
    pub fn lerp(&self, to: &Palette, t: f32) -> Palette {
        let mut out = to.clone();
        out.light = if t < 0.5 { self.light } else { to.light };
        macro_rules! colors {
            ($($f:ident),*) => { $( out.$f = mix(self.$f, to.$f, t); )* };
        }
        colors!(
            bg,
            panel,
            panel_2,
            terminal,
            line,
            line_strong,
            fg,
            fg_muted,
            fg_dim,
            fg_faint,
            accent,
            accent_fg,
            accent_soft,
            accent_line,
            accent_hover,
            ok,
            warn,
            err,
            secret,
            secret_soft,
            secret_line,
            hover,
            backdrop,
            shadow
        );
        for i in 0..16 {
            out.ansi[i] = mix_rgb(self.ansi[i], to.ansi[i], t);
        }
        out.term_fg = mix_rgb(self.term_fg, to.term_fg, t);
        out.term_bg = mix_rgb(self.term_bg, to.term_bg, t);
        out.cursor = mix_rgb(self.cursor, to.cursor, t);
        out.selection = mix_rgb(self.selection, to.selection, t);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palettes() -> (Palette, Palette) {
        // Built-ins only: tests never read (or migrate) the real config folder.
        let themes = univrs_core::theme::builtin();
        let dark = themes.iter().find(|t| !t.light).unwrap().clone();
        let light = themes.iter().find(|t| t.light).unwrap().clone();
        (
            Palette::from_theme(&dark, 1.0),
            Palette::from_theme(&light, 1.0),
        )
    }

    #[test]
    fn morph_lands_exactly_on_both_ends() {
        let (a, b) = palettes();
        let close = |x: Hsla, y: Hsla| (Rgba::from(x).r - Rgba::from(y).r).abs() < 0.01;
        let start = a.lerp(&b, 0.0);
        let end = a.lerp(&b, 1.0);
        assert!(close(start.terminal, a.terminal));
        assert!(close(end.terminal, b.terminal));
        assert_eq!(start.ansi[..16], a.ansi[..16]);
        assert_eq!(end.ansi[..16], b.ansi[..16]);
        assert_eq!(start.term_bg, a.term_bg);
        assert_eq!(end.term_bg, b.term_bg);
        assert!(!start.light && end.light);
    }

    #[test]
    fn morph_midpoint_lies_between() {
        let (a, b) = palettes();
        let m = a.lerp(&b, 0.5);
        let (lo, hi) = (a.term_bg.r.min(b.term_bg.r), a.term_bg.r.max(b.term_bg.r));
        assert!(m.term_bg.r >= lo && m.term_bg.r <= hi);
    }
}
