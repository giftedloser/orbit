//! Themes from the wider ecosystem. Terminal colour schemes (Ghostty,
//! Alacritty, iTerm2 — e.g. the iTerm2-Color-Schemes collection) only
//! define 16 colours plus background/foreground/cursor; the app chrome is
//! derived from those so every imported scheme restyles the whole window.

use crate::{
    Rgb,
    theme::{TermPalette, Theme, UiPalette},
};

fn saturation(c: Rgb) -> f32 {
    let (r, g, b) = (c.r as f32, c.g as f32, c.b as f32);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max <= 0.0 { 0.0 } else { (max - min) / max }
}

/// Build a full theme from a terminal palette. `accent` defaults to the
/// cursor colour when it's colourful, else the scheme's blue.
#[allow(clippy::too_many_arguments)]
pub fn from_terminal(
    name: &str,
    bg: Rgb,
    fg: Rgb,
    cursor: Option<Rgb>,
    selection: Option<Rgb>,
    normal: [Rgb; 8],
    bright: [Rgb; 8],
    accent: Option<Rgb>,
) -> Theme {
    let light = bg.luminance() > 0.5;
    let cursor = cursor.unwrap_or(fg);
    let accent = accent.unwrap_or(if saturation(cursor) > 0.35 && cursor != fg {
        cursor
    } else {
        bright[4]
    });
    // Chrome sits a touch off the terminal background, toward the text.
    let step = |t: f32| bg.mix(fg, t);
    let ui = UiPalette {
        bg: step(if light { 0.03 } else { 0.035 }),
        panel: step(if light { 0.05 } else { 0.06 }),
        panel_2: step(if light { 0.09 } else { 0.11 }),
        titlebar: bg,
        line: step(0.12),
        line_strong: step(0.2),
        fg,
        fg_muted: fg.mix(bg, 0.3),
        fg_dim: fg.mix(bg, 0.5),
        fg_faint: fg.mix(bg, 0.68),
        accent,
        accent_fg: None,
        ok: normal[2],
        warn: normal[3],
        err: normal[1],
        info: normal[4],
        secret: normal[5],
    };
    Theme {
        name: name.to_string(),
        light,
        ui,
        terminal: TermPalette {
            background: bg,
            foreground: fg,
            cursor,
            selection,
            normal,
            bright,
        },
    }
}

/// `palette = 3=#e0af68`, `background = 1a1b26`, `cursor-color = …`.
pub fn parse_ghostty(name: &str, text: &str) -> Option<Theme> {
    let mut pal: [Option<Rgb>; 16] = [None; 16];
    let (mut bg, mut fg, mut cursor, mut sel) = (None, None, None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "palette" => {
                let entry = v.split_once('=').and_then(|(i, c)| {
                    Some((i.trim().parse::<usize>().ok()?, Rgb::parse(c.trim())?))
                });
                if let Some((i, c)) = entry.filter(|(i, _)| *i < 16) {
                    pal[i] = Some(c);
                }
            }
            "background" => bg = Rgb::parse(v),
            "foreground" => fg = Rgb::parse(v),
            "cursor-color" => cursor = Rgb::parse(v),
            "selection-background" => sel = Rgb::parse(v),
            _ => {}
        }
    }
    let pal: Vec<Rgb> = pal
        .iter()
        .map(|c| c.unwrap_or_default())
        .collect::<Vec<_>>();
    if pal.iter().all(|c| *c == Rgb::default()) {
        return None;
    }
    Some(from_terminal(
        name,
        bg?,
        fg?,
        cursor,
        sel,
        pal[..8].try_into().ok()?,
        pal[8..].try_into().ok()?,
        None,
    ))
}

/// Alacritty TOML: `[colors.primary]`, `[colors.normal]`, `[colors.bright]`.
pub fn parse_alacritty(name: &str, text: &str) -> Option<Theme> {
    let v: toml::Value = toml::from_str(text).ok()?;
    let colors = v.get("colors")?;
    let get = |sec: &str, key: &str| {
        colors
            .get(sec)
            .and_then(|s| s.get(key))
            .and_then(|c| c.as_str())
            .and_then(Rgb::parse)
    };
    let names = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    let mut normal = [Rgb::default(); 8];
    let mut bright = [Rgb::default(); 8];
    for (i, n) in names.iter().enumerate() {
        normal[i] = get("normal", n)?;
        bright[i] = get("bright", n).unwrap_or(normal[i]);
    }
    Some(from_terminal(
        name,
        get("primary", "background")?,
        get("primary", "foreground")?,
        get("cursor", "cursor"),
        get("selection", "background"),
        normal,
        bright,
        None,
    ))
}

/// iTerm2 `.itermcolors` (XML plist of colour dicts with float components).
pub fn parse_iterm(name: &str, text: &str) -> Option<Theme> {
    fn component(dict: &str, key: &str) -> Option<f32> {
        let i = dict.find(&format!("<key>{key}</key>"))?;
        let rest = &dict[i..];
        let s = rest.find("<real>")? + 6;
        let e = rest[s..].find("</real>")? + s;
        rest[s..e].trim().parse().ok()
    }
    let color = |key: &str| -> Option<Rgb> {
        let i = text.find(&format!("<key>{key}</key>"))?;
        let rest = &text[i..];
        let s = rest.find("<dict>")?;
        let e = rest[s..].find("</dict>")? + s;
        let d = &rest[s..e];
        let ch = |k: &str| (component(d, k).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(Rgb {
            r: ch("Red Component"),
            g: ch("Green Component"),
            b: ch("Blue Component"),
            a: 255,
        })
    };
    let mut normal = [Rgb::default(); 8];
    let mut bright = [Rgb::default(); 8];
    for i in 0..8 {
        normal[i] = color(&format!("Ansi {i} Color"))?;
        bright[i] = color(&format!("Ansi {} Color", i + 8))?;
    }
    Some(from_terminal(
        name,
        color("Background Color")?,
        color("Foreground Color")?,
        color("Cursor Color"),
        color("Selection Color"),
        normal,
        bright,
        None,
    ))
}

/// Read any supported theme file. `name` comes from the file name.
pub fn parse_any(name: &str, text: &str) -> Result<Theme, String> {
    if text.contains("<plist") {
        return parse_iterm(name, text).ok_or_else(|| "not a complete iTerm2 color scheme".into());
    }
    if text.contains("[colors") {
        return parse_alacritty(name, text)
            .ok_or_else(|| "not a complete Alacritty color scheme".into());
    }
    if text.contains("[ui]") || text.contains("[terminal]") {
        return toml::from_str::<Theme>(text).map_err(|e| e.message().to_string());
    }
    if text.lines().any(|l| l.trim_start().starts_with("palette")) {
        return parse_ghostty(name, text).ok_or_else(|| "not a complete Ghostty theme".into());
    }
    Err("unrecognised theme format".into())
}

/// Popular open-source schemes, bundled. Palettes from each project's
/// published spec (MIT / open licences).
pub fn popular() -> Vec<Theme> {
    let h = Rgb::hex;
    let t = |name: &str,
             bg: u32,
             fg: u32,
             cursor: u32,
             n: [u32; 8],
             b: [u32; 8],
             accent: Option<u32>| {
        from_terminal(
            name,
            h(bg),
            h(fg),
            Some(h(cursor)),
            None,
            n.map(h),
            b.map(h),
            accent.map(h),
        )
    };
    vec![
        t(
            "Catppuccin Mocha",
            0x1e1e2e,
            0xcdd6f4,
            0xf5e0dc,
            [
                0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
            ],
            [
                0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
            ],
            Some(0xcba6f7),
        ),
        t(
            "Catppuccin Latte",
            0xeff1f5,
            0x4c4f69,
            0xdc8a78,
            [
                0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be,
            ],
            [
                0x6c6f85, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xbcc0cc,
            ],
            Some(0x8839ef),
        ),
        t(
            "Tokyo Night",
            0x1a1b26,
            0xc0caf5,
            0xc0caf5,
            [
                0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
            ],
            [
                0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
            ],
            Some(0x7aa2f7),
        ),
        t(
            "Gruvbox Dark",
            0x282828,
            0xebdbb2,
            0xebdbb2,
            [
                0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
            ],
            [
                0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
            ],
            Some(0xfe8019),
        ),
        t(
            "Nord",
            0x2e3440,
            0xd8dee9,
            0xd8dee9,
            [
                0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
            ],
            [
                0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
            ],
            Some(0x88c0d0),
        ),
        t(
            "Dracula",
            0x282a36,
            0xf8f8f2,
            0xf8f8f2,
            [
                0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
            ],
            [
                0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
            ],
            Some(0xbd93f9),
        ),
        t(
            "Rosé Pine",
            0x191724,
            0xe0def4,
            0xe0def4,
            [
                0x26233a, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
            ],
            [
                0x6e6a86, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
            ],
            Some(0xebbcba),
        ),
        t(
            "Solarized Dark",
            0x002b36,
            0x839496,
            0x93a1a1,
            [
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
            ],
            [
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ],
            Some(0x268bd2),
        ),
        t(
            "One Dark",
            0x282c34,
            0xabb2bf,
            0x528bff,
            [
                0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf,
            ],
            [
                0x5c6370, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
            ],
            Some(0x61afef),
        ),
        t(
            "Kanagawa",
            0x1f1f28,
            0xdcd7ba,
            0xc8c093,
            [
                0x16161d, 0xc34043, 0x76946a, 0xc0a36e, 0x7e9cd8, 0x957fb8, 0x6a9589, 0xc8c093,
            ],
            [
                0x727169, 0xe82424, 0x98bb6c, 0xe6c384, 0x7fb4ca, 0x938aa9, 0x7aa89f, 0xdcd7ba,
            ],
            Some(0xffa066),
        ),
        t(
            "Everforest",
            0x2d353b,
            0xd3c6aa,
            0xd3c6aa,
            [
                0x475258, 0xe67e80, 0xa7c080, 0xdbbc7f, 0x7fbbb3, 0xd699b6, 0x83c092, 0xd3c6aa,
            ],
            [
                0x475258, 0xe67e80, 0xa7c080, 0xdbbc7f, 0x7fbbb3, 0xd699b6, 0x83c092, 0xd3c6aa,
            ],
            Some(0xa7c080),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghostty() {
        let mut s =
            String::from("background = 1a1b26\nforeground = c0caf5\ncursor-color = ff9e64\n");
        for i in 0..16 {
            s.push_str(&format!(
                "palette = {i}=#{:06x}\n",
                0x101010 * (i as u32 % 15 + 1)
            ));
        }
        let t = parse_any("Night", &s).unwrap();
        assert_eq!(t.terminal.background, Rgb::hex(0x1a1b26));
        assert_eq!(t.ui.accent, Rgb::hex(0xff9e64));
        assert!(!t.light);
    }

    #[test]
    fn alacritty() {
        let s = r##"
[colors.primary]
background = "#eff1f5"
foreground = "#4c4f69"
[colors.normal]
black = "#5c5f77"
red = "#d20f39"
green = "#40a02b"
yellow = "#df8e1d"
blue = "#1e66f5"
magenta = "#ea76cb"
cyan = "#179299"
white = "#acb0be"
"##;
        let t = parse_any("Latte", s).unwrap();
        assert!(t.light);
        assert_eq!(t.ui.err, Rgb::hex(0xd20f39));
    }

    #[test]
    fn iterm() {
        let mut s = String::from("<?xml version=\"1.0\"?><plist><dict>");
        let comp = |k: &str, r: f32, g: f32, b: f32| {
            format!(
                "<key>{k}</key><dict><key>Blue Component</key><real>{b}</real><key>Green Component</key><real>{g}</real><key>Red Component</key><real>{r}</real></dict>"
            )
        };
        for i in 0..16 {
            s.push_str(&comp(&format!("Ansi {i} Color"), 0.5, 0.2, 0.1));
        }
        s.push_str(&comp("Background Color", 0.0, 0.0, 0.0));
        s.push_str(&comp("Foreground Color", 1.0, 1.0, 1.0));
        s.push_str("</dict></plist>");
        let t = parse_any("Imported", &s).unwrap();
        assert_eq!(t.terminal.foreground, Rgb::hex(0xffffff));
        assert_eq!(t.terminal.normal[0].r, 128);
    }

    #[test]
    fn popular_are_complete() {
        let p = popular();
        assert!(p.len() >= 10);
        assert!(p.iter().any(|t| t.light));
    }
}
