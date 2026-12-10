//! Themes. A theme covers both the app chrome and the 16-colour terminal
//! palette. Built-ins live here; users can drop `*.toml` files into
//! `~/.config/orbit/themes/` (same shape as `Theme`) and they show up in
//! the picker immediately.
//!
//! Colour semantics are a contract (carried over from the original design):
//! * `accent`  — primary action, focus, active selection, broadcast
//! * `secret`  — credentials / secret script parameters, nothing else
//! * `ok`      — healthy state, never "saved successfully"
//! * `warn`    — degraded / pending
//! * `err`     — broken right now, or destructive

use crate::{Rgb, paths};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Theme {
    pub name: String,
    #[serde(default)]
    pub light: bool,
    pub ui: UiPalette,
    pub terminal: TermPalette,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UiPalette {
    pub bg: Rgb,
    pub panel: Rgb,
    pub panel_2: Rgb,
    pub titlebar: Rgb,
    pub line: Rgb,
    pub line_strong: Rgb,
    pub fg: Rgb,
    pub fg_muted: Rgb,
    pub fg_dim: Rgb,
    pub fg_faint: Rgb,
    pub accent: Rgb,
    /// Text drawn on top of `accent`. Computed for contrast when omitted.
    #[serde(default)]
    pub accent_fg: Option<Rgb>,
    pub ok: Rgb,
    pub warn: Rgb,
    pub err: Rgb,
    pub info: Rgb,
    pub secret: Rgb,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TermPalette {
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    #[serde(default)]
    pub selection: Option<Rgb>,
    /// black, red, green, yellow, blue, magenta, cyan, white
    pub normal: [Rgb; 8],
    pub bright: [Rgb; 8],
}

impl Theme {
    pub fn accent_fg(&self) -> Rgb {
        self.ui.accent_fg.unwrap_or_else(|| {
            if self.ui.accent.luminance() > 0.33 {
                Rgb::hex(0x140b05)
            } else {
                Rgb::hex(0xffffff)
            }
        })
    }

    pub fn selection(&self) -> Rgb {
        self.terminal.selection.unwrap_or_else(|| {
            self.ui
                .accent
                .with_alpha(if self.light { 0x45 } else { 0x4a })
        })
    }

    /// Apply a user accent override to chrome and the cursor.
    pub fn with_accent(mut self, accent: Option<Rgb>) -> Self {
        if let Some(a) = accent {
            self.ui.accent = a;
            self.ui.accent_fg = None;
            self.terminal.cursor = a;
            self.terminal.selection = None;
        }
        self
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct ThemeRegistry {
    pub themes: Vec<Theme>,
    pub errors: Vec<String>,
}

impl ThemeRegistry {
    /// The built-ins plus the themes in Orbit's own themes folder.
    pub fn load() -> Self {
        Self::load_from(&paths::themes_dir())
    }

    /// The built-ins plus the themes in `dir`, so each app keeps its own.
    pub fn load_from(dir: &std::path::Path) -> Self {
        Self::load_with(Vec::new(), dir)
    }

    /// As `load_from`, with `own` after the built-ins: themes only the
    /// calling app offers.
    pub fn load_with(own: Vec<Theme>, dir: &std::path::Path) -> Self {
        let mut themes = builtin();
        themes.extend(own);
        themes.extend(crate::theme_import::popular());
        let mut errors = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            // Orbit TOML, plus Ghostty / Alacritty / iTerm2 schemes as-is.
            let mut files: Vec<_> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && !p
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
                .collect();
            files.sort();
            for path in files {
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|t| crate::theme_import::parse_any(&name, &t))
                {
                    Ok(theme) => {
                        if let Some(existing) = themes.iter_mut().find(|t| t.name == theme.name) {
                            *existing = theme;
                        } else {
                            themes.push(theme);
                        }
                    }
                    Err(e) => errors.push(format!(
                        "{}: {e}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )),
                }
            }
        }
        Self { themes, errors }
    }

    pub fn get(&self, name: &str) -> Theme {
        self.themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .or_else(|| self.themes.first())
            .cloned()
            .expect("at least one built-in theme")
    }

    pub fn names(&self) -> Vec<String> {
        self.themes.iter().map(|t| t.name.clone()).collect()
    }
}

/// A theme from its colours: `ui` in `UiPalette`'s order with `accent_fg`
/// left out and the cursor last, then the terminal's sixteen.
#[allow(clippy::too_many_arguments)]
pub fn theme(
    name: &str,
    light: bool,
    ui: [u32; 17],
    term_bg: u32,
    term_fg: u32,
    normal: [u32; 8],
    bright: [u32; 8],
    accent_fg: Option<u32>,
) -> Theme {
    let c = |i: usize| Rgb::hex(ui[i]);
    Theme {
        name: name.into(),
        light,
        ui: UiPalette {
            bg: c(0),
            panel: c(1),
            panel_2: c(2),
            titlebar: c(3),
            line: c(4),
            line_strong: c(5),
            fg: c(6),
            fg_muted: c(7),
            fg_dim: c(8),
            fg_faint: c(9),
            accent: c(10),
            accent_fg: accent_fg.map(Rgb::hex),
            ok: c(11),
            warn: c(12),
            err: c(13),
            info: c(14),
            secret: c(15),
        },
        terminal: TermPalette {
            background: Rgb::hex(term_bg),
            foreground: Rgb::hex(term_fg),
            cursor: Rgb::hex(ui[16]),
            selection: None,
            normal: normal.map(Rgb::hex),
            bright: bright.map(Rgb::hex),
        },
    }
}

/// Moon's neutral dark and light themes, shared by all apps.
pub fn moon_themes() -> [Theme; 2] {
    [
        theme(
            "Moon",
            false,
            [
                0x0f1013, 0x15171a, 0x1d1f23, 0x0d0e11, 0x25272c, 0x363940, 0xefeff0, 0xb8b8bb,
                0x97979b, 0x828287, 0x8abeb9, 0x84c3a0, 0xe2ba77, 0xf0808b, 0x91b5d8, 0xc5a4dc,
                0x8abeb9,
            ],
            0x090a0d,
            0xe7e7e9,
            [
                0x1d1f23, 0xf0808b, 0x9bcfaa, 0xe6c184, 0x91b5d8, 0xc5a4dc, 0x8acccc, 0xd9d9dc,
            ],
            [
                0x818185, 0xffa0aa, 0xb3e0bf, 0xffd897, 0xabcaff, 0xe0bee9, 0xa3e2e0, 0xf3f3f4,
            ],
            Some(0x101b1a),
        ),
        theme(
            "Moon Light",
            true,
            [
                0xf4f4f4, 0xeeeeee, 0xe6e6e7, 0xf1f1f1, 0xd9d9da, 0xc2c2c4, 0x19191b, 0x505053,
                0x626266, 0x6b6b70, 0x316f69, 0x27784d, 0x865c13, 0xa93743, 0x3c6595, 0x744a86,
                0x316f69,
            ],
            0xfafafa,
            0x202022,
            [
                0x212123, 0xa93743, 0x27784d, 0x865c13, 0x3c6595, 0x744a86, 0x266e73, 0xe6e6e6,
            ],
            [
                0x646468, 0xbb404d, 0x338357, 0x93671a, 0x4b73a4, 0x835895, 0x357c81, 0xf4f4f4,
            ],
            Some(0xffffff),
        ),
    ]
}

/// Reach's built-ins: a neutral near-black, as Orbit and Moon wear, with
/// Starlight for its accent; cool paper with Starlight's deeper ink; and an
/// indigo night. All three are shared by every app.
pub fn reach_themes() -> [Theme; 3] {
    [
        theme(
            "Reach",
            false,
            [
                0x0e0f12, 0x131417, 0x1b1c20, 0x0b0c0f, 0x232428, 0x323339, 0xecedf0, 0xb1b3ba,
                0x92949c, 0x7c7e87, 0xa9b8ff, 0x86c9a4, 0xe6c07c, 0xf08a96, 0x8fb4ee, 0xc6a6e8,
                0xa9b8ff,
            ],
            0x090a0d,
            0xe5e6ea,
            [
                0x1b1c20, 0xf08a96, 0x9bd2b0, 0xe8c787, 0x95b2f0, 0xc8a8ea, 0x8fcfd6, 0xd9dadf,
            ],
            [
                0x7e8089, 0xffa6b2, 0xb6e4c6, 0xffdc9a, 0xb1c8ff, 0xdec2f4, 0xa8e2e6, 0xf4f5f7,
            ],
            Some(0x0d1030),
        ),
        theme(
            "Reach Light",
            true,
            [
                0xf3f4f8, 0xedeef4, 0xe4e6ee, 0xf0f1f6, 0xd8dae4, 0xc0c3d2, 0x17181f, 0x4c4f60,
                0x5f6275, 0x696d82, 0x4655c8, 0x27784d, 0x865c13, 0xa93743, 0x3c6595, 0x744a86,
                0x4655c8,
            ],
            0xf9fafc,
            0x1e1f28,
            [
                0x20212b, 0xa93743, 0x27784d, 0x865c13, 0x3c62a8, 0x744a86, 0x266e73, 0xe4e6ee,
            ],
            [
                0x62657a, 0xbb404d, 0x338357, 0x93671a, 0x4b70b8, 0x835895, 0x357c81, 0xf3f4f8,
            ],
            Some(0xffffff),
        ),
        theme(
            "Reach Blue",
            false,
            [
                0x0c0e19, 0x121524, 0x1a1e32, 0x090b14, 0x23283d, 0x353b58, 0xeaedfb, 0xb1b7d2,
                0x9198b8, 0x7a81a3, 0xa9b8ff, 0x86c9a4, 0xe6c07c, 0xf08a96, 0x8fb4ee, 0xc6a6e8,
                0xa9b8ff,
            ],
            0x070912,
            0xe5e8f6,
            [
                0x1a1e32, 0xf08a96, 0x9bd2b0, 0xe8c787, 0x95b2f0, 0xc8a8ea, 0x8fcfd6, 0xd8dbe8,
            ],
            [
                0x7d8199, 0xffa6b2, 0xb6e4c6, 0xffdc9a, 0xb1c8ff, 0xdec2f4, 0xa8e2e6, 0xf4f5fb,
            ],
            Some(0x0d1030),
        ),
    ]
}

/// Built-in themes. `Orbit` is the original design system, converted from
/// its OKLCH tokens.
pub fn builtin() -> Vec<Theme> {
    orbit_themes()
        .into_iter()
        .chain(shared_themes())
        .chain(moon_themes())
        .chain(reach_themes())
        .collect()
}

pub enum ThemeApp {
    Orbit,
    Moon,
    Reach,
}

/// Order the picker shelf by app while retaining the registry's theme values,
/// including any local overrides of a built-in theme.
pub fn univrs_themes(themes: &[Theme], first: ThemeApp) -> Vec<&Theme> {
    let orbit = orbit_themes();
    let moon = moon_themes();
    let reach = reach_themes();
    let groups: [&[Theme]; 3] = match first {
        ThemeApp::Orbit => [&orbit, &moon, &reach],
        ThemeApp::Moon => [&moon, &orbit, &reach],
        ThemeApp::Reach => [&reach, &orbit, &moon],
    };
    let shared = shared_themes();
    groups
        .into_iter()
        .flatten()
        .chain(&shared)
        .filter_map(|original| themes.iter().find(|t| t.name == original.name))
        .collect()
}

fn orbit_themes() -> [Theme; 2] {
    [
        //            bg        panel     panel2    titlebar  line      lineStr   fg        muted     dim       faint     accent    ok        warn      err       info      secret    cursor
        // Orbit: the app icon's night. Warm near-black, bone text, one copper.
        theme(
            "Orbit",
            false,
            [
                0x0e0f11, 0x131416, 0x1b1c1f, 0x0b0c0e, 0x232427, 0x303135, 0xeceae6, 0x9e9a94,
                0x6f6b66, 0x4a4744, 0xec7a3a, 0x6fc28b, 0xe2b456, 0xee6a5f, 0x7fb2cf, 0xb98bc6,
                0xec7a3a,
            ],
            0x0a0b0d,
            0xe6e2dc,
            [
                0x1b1c1f, 0xf0786c, 0x86cf8e, 0xf0c464, 0x7aaed6, 0xd29be0, 0x7fcfc8, 0xdedad3,
            ],
            [
                0x4e4b47, 0xff9083, 0xa3e3a6, 0xffd884, 0x99c6ec, 0xe6b6f2, 0x9fe3dc, 0xf7f4ef,
            ],
            Some(0x1a0a02),
        ),
        // Orbit Light: the icon's etching. Ink on cream paper, one copper.
        theme(
            "Orbit Light",
            true,
            [
                0xf3efe6, 0xece7dc, 0xe3ddd0, 0xefeadf, 0xd8d1c3, 0xc6bdac, 0x1a1612, 0x5c554c,
                0x857d72, 0xaaa194, 0xd9652a, 0x2f8a4f, 0xa8740e, 0xc4372f, 0x2f6f9e, 0x8b4a9c,
                0x1a1612,
            ],
            0xf6f3ec,
            0x1f1a15,
            [
                0x2a251f, 0xc4372f, 0x2f8a4f, 0xa8740e, 0x2f6f9e, 0x8b4a9c, 0x1f8580, 0xd8d1c5,
            ],
            [
                0x6e655a, 0xe0524a, 0x3fa463, 0xc48b1b, 0x3f88bd, 0xa861ba, 0x2ea19b, 0xf3eee6,
            ],
            Some(0xffffff),
        ),
    ]
}

fn shared_themes() -> [Theme; 9] {
    [
        theme(
            "Copper",
            false,
            [
                0x101214, 0x15181a, 0x1e2123, 0x0e1012, 0x25282b, 0x323639, 0xeaedf0, 0x9c9fa2,
                0x6f7274, 0x4b4d50, 0xe7975f, 0x65c98c, 0xe4b750, 0xef736c, 0x6cb2d3, 0xbd88c9,
                0xe7975f,
            ],
            0x0b0c0e,
            0xdde2e6,
            [
                0x1d1f22, 0xf87e77, 0x79d28d, 0xf8d05c, 0x6bc0e8, 0xd998e8, 0x76d4d9, 0xdde2e6,
            ],
            [
                0x4b4d50, 0xff938a, 0x94e997, 0xffe362, 0x7fd4fc, 0xf0aeff, 0x8ceaef, 0xf9fafc,
            ],
            Some(0x170600),
        ),
        theme(
            "Ember",
            false,
            [
                0x14100e, 0x1a1512, 0x241d19, 0x110d0b, 0x2c2420, 0x3a302a, 0xf1e7df, 0xb0a397,
                0x7f7369, 0x564c45, 0xff7a45, 0x8fcf7a, 0xf2c45a, 0xff6b5e, 0x7fb4d9, 0xc99be0,
                0xff7a45,
            ],
            0x0f0c0a,
            0xe9ddd3,
            [
                0x2a221e, 0xf0715f, 0x9ccf7f, 0xf2c65e, 0x7fa9d9, 0xd394c9, 0x7fc8bd, 0xe6dbd2,
            ],
            [
                0x5a4d45, 0xff8a76, 0xb4e396, 0xffd97a, 0x9cc2ef, 0xe9aee0, 0x9be0d5, 0xfff6ee,
            ],
            Some(0x1a0800),
        ),
        theme(
            "Glacier",
            false,
            [
                0x0e1218, 0x131920, 0x1b222c, 0x0c1015, 0x232c38, 0x2f3a48, 0xe6edf5, 0x9aa7b6,
                0x6a7787, 0x475261, 0x7cc4ff, 0x6fd3a0, 0xe9c46a, 0xf47174, 0x8ab4f8, 0xc3a0f0,
                0x7cc4ff,
            ],
            0x0a0d12,
            0xdbe3ec,
            [
                0x1c232d, 0xf47174, 0x6fd3a0, 0xe9c46a, 0x7cb0ff, 0xc3a0f0, 0x6fd6e0, 0xd8e0ea,
            ],
            [
                0x4a5666, 0xff8f91, 0x8ff0bd, 0xffdb85, 0x9cc7ff, 0xd9bcff, 0x8ff0f8, 0xf5f9fd,
            ],
            Some(0x04131f),
        ),
        theme(
            "Moss",
            false,
            [
                0x101310, 0x151915, 0x1d221d, 0x0e110e, 0x252b25, 0x323a32, 0xe7ece4, 0xa0a99b,
                0x6f786b, 0x4a5247, 0xb5d36a, 0x7fd18b, 0xe6c25c, 0xef766c, 0x79b8c9, 0xc49ad6,
                0xb5d36a,
            ],
            0x0b0d0b,
            0xdde3d9,
            [
                0x1e231e, 0xec7a6e, 0x8fd17f, 0xe6c867, 0x7fa8cf, 0xc79ad0, 0x7cc9b8, 0xdde3d9,
            ],
            [
                0x4e574b, 0xff9488, 0xa9ea98, 0xffe07f, 0x9cc3ea, 0xe0b5ea, 0x98e3d2, 0xf6faf3,
            ],
            Some(0x121a02),
        ),
        theme(
            "Midnight",
            false,
            [
                0x0b0b14, 0x10101b, 0x181827, 0x0a0a12, 0x21213a, 0x2c2c4a, 0xe8e8f6, 0xa1a1c2,
                0x6d6d90, 0x46465f, 0x5eead4, 0x6ee7a0, 0xf5c86b, 0xfb7185, 0x93a5ff, 0xd6a2f2,
                0x5eead4,
            ],
            0x08080f,
            0xdcdcf0,
            [
                0x1a1a2b, 0xfb7185, 0x6ee7a0, 0xf5c86b, 0x8197ff, 0xd6a2f2, 0x5eead4, 0xdcdcf0,
            ],
            [
                0x4a4a6a, 0xff96a8, 0x8ff5bb, 0xffdc8c, 0xa3b4ff, 0xe8c0ff, 0x8af5e3, 0xf7f7ff,
            ],
            Some(0x02201b),
        ),
        theme(
            "Mono",
            false,
            [
                0x0c0c0c, 0x121212, 0x1a1a1a, 0x0a0a0a, 0x232323, 0x303030, 0xf0f0f0, 0xa3a3a3,
                0x737373, 0x4d4d4d, 0xf2f2f2, 0x9ee6a8, 0xe8d38a, 0xf08f8f, 0xa8c8e8, 0xc8b0e0,
                0xf2f2f2,
            ],
            0x080808,
            0xe4e4e4,
            [
                0x1f1f1f, 0xe08a8a, 0x9ed6a3, 0xe2d08f, 0x9fbbe0, 0xc9b0dd, 0x9fd6d6, 0xd9d9d9,
            ],
            [
                0x555555, 0xf2a5a5, 0xb8ecbc, 0xf2e3a8, 0xb9d0f0, 0xdcc7ee, 0xb8eaea, 0xffffff,
            ],
            Some(0x0c0c0c),
        ),
        theme(
            "Paper",
            true,
            [
                0xf6f3ee, 0xefebe4, 0xe6e1d8, 0xf1ede6, 0xddd6cb, 0xcbc2b4, 0x1f1b16, 0x5d554b,
                0x857c70, 0xada395, 0xb8612a, 0x2f8a4f, 0xa8740e, 0xc4372f, 0x2f6f9e, 0x8b4a9c,
                0x1f1b16,
            ],
            0xfbf9f5,
            0x2a251f,
            [
                0x2a251f, 0xc4372f, 0x2f8a4f, 0xa8740e, 0x2f6f9e, 0x8b4a9c, 0x1f8580, 0xd8d1c5,
            ],
            [
                0x6e655a, 0xe0524a, 0x3fa463, 0xc48b1b, 0x3f88bd, 0xa861ba, 0x2ea19b, 0xf3eee6,
            ],
            Some(0xffffff),
        ),
        // Signal: a network-operations room at night. Near-black with a
        // phosphor teal accent; status colours stay unambiguous.
        theme(
            "Signal",
            false,
            [
                0x0c1011, 0x111617, 0x182022, 0x0a0d0e, 0x1f282a, 0x2b3739, 0xdbe5e1, 0x95a5a0,
                0x66746f, 0x45504c, 0x3fd0c9, 0x6bd968, 0xe7c35a, 0xf0716a, 0x6fb3e0, 0xc792ea,
                0x3fd0c9,
            ],
            0x080b0c,
            0xd3ded9,
            [
                0x1a2224, 0xf0716a, 0x6bd968, 0xe7c35a, 0x5fa8e0, 0xc792ea, 0x3fd0c9, 0xd3ded9,
            ],
            [
                0x3f4b4e, 0xff8a82, 0x86ec84, 0xfbd877, 0x7fc0f5, 0xdcabff, 0x62e6df, 0xf2f8f5,
            ],
            Some(0x04201e),
        ),
        // Dusk: deep indigo with a warm amber accent, like the last light.
        theme(
            "Dusk",
            false,
            [
                0x12121c, 0x171724, 0x1f1f30, 0x0f0f18, 0x26263a, 0x33334c, 0xe6e4f0, 0xa19fb8,
                0x706e88, 0x4c4a62, 0xf0a35e, 0x7fd3a0, 0xecc76a, 0xf07a86, 0x8aa8ff, 0xc79bf2,
                0xf0a35e,
            ],
            0x0d0d16,
            0xdddbe9,
            [
                0x232336, 0xf07a86, 0x7fd3a0, 0xecc76a, 0x8aa8ff, 0xc79bf2, 0x7ad0dd, 0xdddbe9,
            ],
            [
                0x4a4a66, 0xff94a0, 0x9be8b8, 0xffd985, 0xa6bdff, 0xdcb5ff, 0x97e6f0, 0xf7f6fc,
            ],
            Some(0x1d0e02),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_registry_contains_the_same_family_themes() {
        let dir =
            std::env::temp_dir().join(format!("univrs-themes-{}-missing", std::process::id()));
        assert!(!dir.exists());
        let registry = ThemeRegistry::load_from(&dir);
        for expected in builtin() {
            assert_eq!(
                registry
                    .themes
                    .iter()
                    .filter(|t| t.name == expected.name)
                    .count(),
                1
            );
            assert_eq!(registry.get(&expected.name), expected);
        }
        for name in [
            "Orbit",
            "Orbit Light",
            "Moon",
            "Moon Light",
            "Reach",
            "Reach Light",
            "Reach Blue",
        ] {
            assert!(registry.themes.iter().any(|t| t.name == name));
        }
    }

    #[test]
    fn univrs_picker_puts_each_apps_themes_first() {
        let mut themes = builtin();
        themes[0].ui.accent = Rgb::hex(0xffffff);
        let orbit = ["Orbit", "Orbit Light"];
        let moon = ["Moon", "Moon Light"];
        let reach = ["Reach", "Reach Light", "Reach Blue"];
        let shared = [
            "Copper", "Ember", "Glacier", "Moss", "Midnight", "Mono", "Paper", "Signal", "Dusk",
        ];
        let orders: [(ThemeApp, [&[&str]; 3]); 3] = [
            (ThemeApp::Orbit, [&orbit, &moon, &reach]),
            (ThemeApp::Moon, [&moon, &orbit, &reach]),
            (ThemeApp::Reach, [&reach, &orbit, &moon]),
        ];
        for (app, groups) in orders {
            let ordered = univrs_themes(&themes, app);
            let names: Vec<_> = ordered.iter().map(|t| t.name.as_str()).collect();
            let expected: Vec<_> = groups
                .into_iter()
                .flatten()
                .copied()
                .chain(shared)
                .collect();
            assert_eq!(names, expected);
            assert_eq!(
                ordered[names.iter().position(|name| *name == "Orbit").unwrap()],
                &themes[0]
            );
        }
    }

    #[test]
    fn builtins_roundtrip_through_toml() {
        for t in builtin() {
            let back: Theme = toml::from_str(&t.to_toml()).unwrap();
            assert_eq!(t, back);
        }
    }

    #[test]
    fn app_themes_read_well_and_roundtrip() {
        let ratio = |a: Rgb, b: Rgb| {
            let (x, y) = (a.luminance() + 0.05, b.luminance() + 0.05);
            x.max(y) / x.min(y)
        };
        for t in reach_themes() {
            let back: Theme = toml::from_str(&t.to_toml()).unwrap();
            assert_eq!(back.name, t.name);
            let bg = t.ui.bg;
            assert!(ratio(t.ui.fg, bg) >= 7.0, "{}: text", t.name);
            assert!(ratio(t.ui.fg_dim, bg) >= 4.5, "{}: dim text", t.name);
            assert!(ratio(t.ui.accent, bg) >= 4.5, "{}: accent", t.name);
            assert!(
                ratio(t.accent_fg(), t.ui.accent) >= 4.5,
                "{}: on accent",
                t.name
            );
        }
    }

    #[test]
    fn fallback_to_first() {
        let r = ThemeRegistry {
            themes: builtin(),
            errors: vec![],
        };
        assert_eq!(r.get("nope").name, "Orbit");
        assert_eq!(r.get("ember").name, "Ember");
    }
}
