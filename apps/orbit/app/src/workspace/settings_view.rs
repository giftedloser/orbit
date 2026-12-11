//! Settings: every option applies live and is saved to settings.toml.

use super::{OverlayClosed, Workspace};
use crate::{
    actions::{self, *},
    state::{hsla, AppState},
    ui::{
        self, icon,
        input::{InputEvent, TextInput},
        ButtonKind, Icon,
    },
};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, SharedString, WeakEntity, Window,
};
use univrs_core::{
    settings::{CursorShape, Settings},
    Rgb,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Themes,
    Text,
    Terminal,
    Shell,
    Studio,
    Layout,
    DropDown,
    Keys,
    About,
}

/// Recorder target for the drop-down window's global hotkey.
const DROPDOWN_KEY: &str = "__dropdown";

pub struct SettingsView {
    workspace: WeakEntity<Workspace>,
    /// Shell Studio: where each tool was found (None until scanned).
    studio_found: Option<std::collections::HashMap<&'static str, Option<std::path::PathBuf>>>,
    section: Section,
    focus_handle: FocusHandle,
    font_input: Entity<TextInput>,
    shell_env: Entity<TextInput>,
    key_filter: Entity<TextInput>,
    word_seps: Entity<TextInput>,
    shell_program: Entity<TextInput>,
    shell_args: Entity<TextInput>,
    shell_cwd: Entity<TextInput>,
    recording: Option<&'static str>,
    /// Result of the last theme import, shown under the heading.
    import_note: Option<String>,
    mono_fonts: Vec<String>,
}

impl EventEmitter<OverlayClosed> for SettingsView {}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

const ACCENTS: &[(u32, &str)] = &[
    (0xe7975f, "Copper"),
    (0xff7a45, "Ember"),
    (0xf2c94c, "Gold"),
    (0xb5d36a, "Lime"),
    (0x5eead4, "Mint"),
    (0x7cc4ff, "Sky"),
    (0xa78bfa, "Violet"),
    (0xf472b6, "Rose"),
    (0xf2f2f2, "Chalk"),
];

impl SettingsView {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let s = cx.global::<AppState>().settings.clone();
        let font_input = cx.new(|cx| {
            TextInput::new(cx, "Geist Mono")
                .with_text(s.appearance.terminal_font.clone())
                .boxed()
        });
        cx.subscribe(&font_input, |_, input, _: &InputEvent, cx| {
            let name = input.read(cx).text().trim().to_string();
            if !name.is_empty() {
                AppState::update_settings(cx, |s| s.appearance.terminal_font = name);
            }
        })
        .detach();
        let shell_program = cx.new(|cx| {
            TextInput::new(
                cx,
                if cfg!(windows) {
                    "pwsh.exe (default)"
                } else {
                    "Login shell ($SHELL)"
                },
            )
            .with_text(s.shell.program.clone())
            .mono()
            .boxed()
        });
        let shell_args = cx.new(|cx| {
            TextInput::new(cx, "-l")
                .with_text(s.shell.args.join(" "))
                .mono()
                .boxed()
        });
        let shell_cwd = cx.new(|cx| {
            TextInput::new(cx, "~ (home)")
                .with_text(s.shell.working_directory.clone())
                .mono()
                .boxed()
        });
        let env_text: String = s
            .shell
            .env
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n");
        let shell_env = cx.new(|cx| {
            TextInput::new(cx, "EDITOR=nvim")
                .with_text(env_text)
                .mono()
                .multiline(3)
                .boxed()
        });
        let word_seps = cx.new(|cx| {
            TextInput::new(cx, " ,│`|:\"'()[]{}<>")
                .with_text(s.terminal.word_separators.clone())
                .mono()
                .boxed()
        });
        // Every field saves as you type; the footer promises it.
        for input in [
            &shell_program,
            &shell_args,
            &shell_cwd,
            &shell_env,
            &word_seps,
        ] {
            cx.subscribe(input, |this: &mut Self, _, _: &InputEvent, cx| {
                this.save_text_fields(cx)
            })
            .detach();
        }
        let key_filter = cx.new(|cx| TextInput::new(cx, "Filter shortcuts").boxed());
        cx.subscribe(&key_filter, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        let mut mono_fonts: Vec<String> = window
            .text_system()
            .all_font_names()
            .into_iter()
            .filter(|n| !n.starts_with('.'))
            .filter(|n| {
                let l = n.to_lowercase();
                [
                    "mono", "code", "menlo", "consolas", "courier", "iosevka", "hack", "terminal",
                    "sf mono",
                ]
                .iter()
                .any(|k| l.contains(k))
                    && !l.contains("emoji")
            })
            .collect();
        mono_fonts.sort();
        mono_fonts.dedup();
        Self {
            workspace,
            studio_found: None,
            section: Section::Themes,
            focus_handle,
            font_input,
            shell_env,
            key_filter,
            word_seps,
            shell_program,
            shell_args,
            shell_cwd,
            recording: None,
            import_note: None,
            mono_fonts,
        }
    }

    fn set(cx: &mut App, f: impl FnOnce(&mut Settings)) {
        AppState::update_settings(cx, f);
    }

    /// Jump to a section (used by the snapshot demo).
    pub fn show_section_named(&mut self, name: &str, cx: &mut Context<Self>) {
        self.section = match name {
            "terminal" => Section::Terminal,
            "text" => Section::Text,
            "dropdown" => Section::DropDown,
            "shell" => Section::Shell,
            "studio" => Section::Studio,
            "layout" => Section::Layout,
            "keys" => Section::Keys,
            "about" => Section::About,
            _ => Section::Themes,
        };
        cx.notify();
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.recording else { return };
        let ks = &ev.keystroke;
        if ks.key == "escape" && !ks.modifiers.modified() {
            self.recording = None;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        // Ignore lone modifier presses.
        if matches!(
            ks.key.as_str(),
            "shift" | "control" | "alt" | "platform" | "function" | ""
        ) {
            return;
        }
        let mut parts = Vec::new();
        if ks.modifiers.control {
            parts.push("ctrl".to_string());
        }
        if ks.modifiers.alt {
            parts.push("alt".into());
        }
        if ks.modifiers.shift {
            parts.push("shift".into());
        }
        if ks.modifiers.platform {
            parts.push(if cfg!(target_os = "macos") {
                "cmd".into()
            } else {
                "win".into()
            });
        }
        parts.push(ks.key.clone());
        let binding = parts.join("-");
        if name == DROPDOWN_KEY {
            Self::set(cx, |s| s.dropdown.hotkey = binding);
            self.recording = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        Self::set(cx, |s| {
            s.keybindings.insert(name.to_string(), binding);
        });
        let kb = cx.global::<AppState>().settings.keybindings.clone();
        actions::bind_keys(cx, &kb);
        self.recording = None;
        cx.stop_propagation();
        cx.notify();
    }

    fn stepper(
        id: &'static str,
        value: String,
        cx: &mut Context<Self>,
        dec: impl Fn(&mut Settings) + 'static,
        inc: impl Fn(&mut Settings) + 'static,
    ) -> impl IntoElement {
        Self::stepper_with(id, value, ("−", "+"), cx, dec, inc)
    }

    /// A stepper with its own arrows, for stepping through a list.
    fn stepper_with(
        id: &'static str,
        value: String,
        glyphs: (&'static str, &'static str),
        cx: &mut Context<Self>,
        dec: impl Fn(&mut Settings) + 'static,
        inc: impl Fn(&mut Settings) + 'static,
    ) -> impl IntoElement {
        ui::form::stepper(
            id,
            value,
            glyphs,
            move |_, cx| Self::set(cx, |s| dec(s)),
            move |_, cx| Self::set(cx, |s| inc(s)),
            cx,
        )
    }

    fn row(
        label: &str,
        hint: Option<&str>,
        control: impl IntoElement,
        cx: &App,
    ) -> impl IntoElement {
        ui::form::row(label, hint, control, cx)
    }

    fn toggle(
        id: &'static str,
        label: &str,
        hint: Option<&str>,
        on: bool,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Settings) + 'static,
    ) -> impl IntoElement {
        let sw = ui::switch(id, on, cx).on_click(move |_, _, cx| Self::set(cx, |s| f(s)));
        Self::row(label, hint, sw, cx)
    }

    fn section_title(title: &str, cx: &App) -> impl IntoElement {
        ui::form::section_title(title.to_string(), cx)
    }

    fn theme_card(t: &univrs_core::theme::Theme, active: bool, cx: &App) -> impl IntoElement {
        let name = t.name.clone();
        let c = |r: Rgb| hsla(r);
        let sample = div()
            .h(px(52.))
            .px(px(8.))
            .py(px(7.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .bg(c(t.terminal.background))
            .font_family(ui::mono_font(cx))
            .text_size(px(10.))
            .child(
                div()
                    .flex()
                    .gap(px(5.))
                    .child(div().text_color(c(t.terminal.normal[2])).child("~/src"))
                    .child(div().text_color(c(t.ui.accent)).child("❯"))
                    .child(div().text_color(c(t.terminal.foreground)).child("ls")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(div().text_color(c(t.terminal.normal[4])).child("app"))
                    .child(div().text_color(c(t.terminal.normal[5])).child("main.rs"))
                    .child(div().text_color(c(t.terminal.normal[1])).child("err")),
            )
            .child(
                div().flex().gap(px(2.)).children(
                    t.terminal
                        .normal
                        .iter()
                        .map(|col| div().w(px(12.)).h(px(4.)).rounded(px(1.)).bg(c(*col))),
                ),
            );
        ui::form::theme_card(
            name.clone(),
            active,
            sample,
            ui::form::CardColors {
                accent: c(t.ui.accent),
                panel: c(t.ui.panel),
                fg: c(t.ui.fg),
            },
            cx,
        )
        .on_click(move |_, _, cx| {
            let n = name.clone();
            Self::set(cx, |s| s.appearance.theme = n)
        })
    }

    /// Copy picked theme files (Orbit, Ghostty, Alacritty, iTerm2) into
    /// the themes folder; they load immediately.
    fn import_themes(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let dir = univrs_core::paths::themes_dir();
            let _ = std::fs::create_dir_all(&dir);
            let mut ok = 0;
            let mut bad = Vec::new();
            for path in paths {
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                match univrs_core::theme_import::parse_any(&name, &text) {
                    Ok(_) => {
                        if let Some(f) = path.file_name() {
                            if std::fs::copy(&path, dir.join(f)).is_ok() {
                                ok += 1;
                            }
                        }
                    }
                    Err(e) => bad.push(format!("{name}: {e}")),
                }
            }
            let _ = this.update(cx, |this, cx| {
                AppState::reload_themes(cx);
                this.import_note = Some(match (ok, bad.is_empty()) {
                    (0, false) => bad.join(" · "),
                    (n, true) => format!("Imported {n} theme{}", if n == 1 { "" } else { "s" }),
                    (n, false) => format!("Imported {n}; skipped {}", bad.join(" · ")),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn themes(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let state = cx.global::<AppState>();
        let s = state.settings.clone();
        let a = &s.appearance;
        let themes = state.themes.themes.clone();
        let current_theme = state.theme.name.clone();

        // Shared originals, community favourites, and your own.
        let originals =
            univrs_core::theme::univrs_themes(&themes, univrs_core::theme::ThemeApp::Orbit);
        let community: Vec<String> = univrs_core::theme_import::popular()
            .into_iter()
            .map(|t| t.name)
            .collect();
        let shelf = |label: &str,
                     hint: Option<&str>,
                     list: Vec<&univrs_core::theme::Theme>,
                     cx: &mut Context<Self>| {
            let mut grid = div().flex().flex_wrap().gap(px(8.)).pt(px(6.));
            for t in list {
                grid = grid.child(Self::theme_card(
                    t,
                    t.name.eq_ignore_ascii_case(&current_theme),
                    cx,
                ));
            }
            div()
                .pt(px(10.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(p.fg_muted)
                                .child(label.to_string()),
                        )
                        .when_some(hint, |d, h| {
                            d.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.fg_faint)
                                    .child(h.to_string()),
                            )
                        }),
                )
                .child(grid)
        };
        let mine: Vec<&univrs_core::theme::Theme> = themes
            .iter()
            .filter(|t| !originals.iter().any(|o| o.name == t.name) && !community.contains(&t.name))
            .collect();
        let grid = div()
            .flex()
            .flex_col()
            .child(shelf("univrs", None, originals, cx))
            .child(shelf(
                "Community",
                None,
                themes
                    .iter()
                    .filter(|t| community.contains(&t.name))
                    .collect(),
                cx,
            ))
            .when(!mine.is_empty(), |d| {
                d.child(shelf("Yours", None, mine.clone(), cx))
            });

        let mut accents = div().flex().items_center().gap(px(6.));
        accents = accents.child(
            div()
                .id("accent-default")
                .px(px(8.))
                .h(px(22.))
                .flex()
                .items_center()
                .rounded(px(11.))
                .border_1()
                .border_color(if a.accent.is_none() { p.accent } else { p.line })
                .text_size(px(11.))
                .text_color(p.fg_muted)
                .cursor_pointer()
                .child("Theme")
                .on_click(|_, _, cx| Self::set(cx, |s| s.appearance.accent = None)),
        );
        for (hex, label) in ACCENTS {
            let rgb = Rgb::hex(*hex);
            let active = a.accent == Some(rgb);
            accents = accents.child(
                div()
                    .id(SharedString::from(format!("accent-{label}")))
                    .size(px(22.))
                    .rounded(px(11.))
                    .border_2()
                    .border_color(if active {
                        p.fg
                    } else {
                        gpui::transparent_black()
                    })
                    .p(px(2.))
                    .cursor_pointer()
                    .child(div().size_full().rounded(px(9.)).bg(hsla(rgb)))
                    .on_click(move |_, _, cx| Self::set(cx, |s| s.appearance.accent = Some(rgb))),
            );
        }

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(Self::section_title("Theme", cx))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .pb(px(4.))
                            .child(
                                ui::button("import-theme", "Import…", ui::ButtonKind::Normal, cx)
                                    .on_click(cx.listener(|this, _, _, cx| this.import_themes(cx))),
                            )
                            .child(
                                ui::button("themes-folder", "Folder", ui::ButtonKind::Ghost, cx).on_click(|_, _, cx| {
                                    let dir = univrs_core::paths::themes_dir();
                                    let _ = std::fs::create_dir_all(&dir);
                                    cx.open_with_system(&dir);
                                }),
                            ),
                    ),
            )
            .when_some(self.import_note.clone(), |d, note| {
                d.child(div().text_size(px(11.)).text_color(p.fg_faint).child(note))
            })
            .child(self.backdrop_rows(cx))
            .child(grid)
            .child(
                div()
                    .pt(px(16.))
                    .pb(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().text_size(px(12.5)).text_color(p.fg).child("Accent"))
                            .child(div().text_size(px(11.)).text_color(p.fg_dim).child("Overrides the theme's accent: focus, selection, cursor, primary buttons.")),
                    )
                    .child(accents.flex_wrap()),
            )
            .into_any_element()
    }
    /// The backdrop: on or off, which scene, and how strongly it shows.
    fn backdrop_rows(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let a = cx.global::<AppState>().settings.appearance.clone();
        let on = a.backdrop != "off";
        let mut rows = div().flex().flex_col().child(Self::toggle(
            "backdrop",
            "Backdrop",
            Some("A dithered scene behind the terminal, painted in the theme's colours."),
            on,
            cx,
            |s| {
                s.appearance.backdrop = if s.appearance.backdrop == "off" {
                    "theme".into()
                } else {
                    "off".into()
                }
            },
        ));
        if on {
            use crate::ui::backdrop::Scene;
            // "theme", then every scene, Moon's last (it isn't in
            // `Scene::ALL`, which also picks imported themes' scenes);
            // the arrows step through them.
            fn step(current: &str, by: isize) -> String {
                let all: Vec<&str> = std::iter::once("theme")
                    .chain(Scene::ALL.iter().map(|sc| sc.name()))
                    .chain(std::iter::once(Scene::Moon.name()))
                    .collect();
                let at = all.iter().position(|n| *n == current).unwrap_or(0) as isize;
                all[(at + by).rem_euclid(all.len() as isize) as usize].to_string()
            }
            let (label, hint) = match Scene::from_name(&a.backdrop) {
                Some(sc) => (sc.label(), None),
                None => {
                    let theme = &cx.global::<AppState>().theme.name;
                    ("Theme", Some(Scene::for_theme(theme).label()))
                }
            };
            rows = rows
                .child(Self::row(
                    "Scene",
                    hint,
                    Self::stepper_with(
                        "backdrop-scene",
                        label.to_string(),
                        ("‹", "›"),
                        cx,
                        |s| s.appearance.backdrop = step(&s.appearance.backdrop, -1),
                        |s| s.appearance.backdrop = step(&s.appearance.backdrop, 1),
                    ),
                    cx,
                ))
                .child(Self::row(
                    "Strength",
                    None,
                    Self::stepper(
                        "backdrop-strength",
                        format!("{:.0}%", a.backdrop_strength * 100.0),
                        cx,
                        |s| {
                            s.appearance.backdrop_strength =
                                ((s.appearance.backdrop_strength - 0.05) * 20.0).round() / 20.0
                        },
                        |s| {
                            s.appearance.backdrop_strength =
                                ((s.appearance.backdrop_strength + 0.05) * 20.0).round() / 20.0
                        },
                    ),
                    cx,
                ));
        }
        rows.pb(px(6.)).into_any_element()
    }

    fn text(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let s = cx.global::<AppState>().settings.clone();
        let a = &s.appearance;
        let mut font_chips = div().flex().flex_wrap().gap(px(5.)).pt(px(6.));
        let mut fonts = vec!["Geist Mono".to_string()];
        fonts.extend(
            self.mono_fonts
                .iter()
                .filter(|f| *f != "Geist Mono")
                .take(9)
                .cloned(),
        );
        for f in fonts {
            let active = a.terminal_font == f;
            let name = f.clone();
            let input = self.font_input.clone();
            font_chips = font_chips.child(
                div()
                    .id(SharedString::from(format!("font-{f}")))
                    .px(px(8.))
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if active { p.accent } else { p.line })
                    .font_family(SharedString::from(f.clone()))
                    .text_size(px(11.5))
                    .text_color(if active { p.fg } else { p.fg_muted })
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .child(f)
                    .on_click(move |_, _, cx| {
                        let n = name.clone();
                        input.update(cx, |i, cx| i.set_text(n, cx));
                    }),
            );
        }

        let display = a.display_font.clone();
        let ui_font = a.ui_font.clone();
        div()
            .flex()
            .flex_col()
            .child(Self::section_title("Terminal text", cx))
            .child(
                div()
                    .py(px(10.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(ui::field(
                        "Terminal font",
                        false,
                        self.font_input.clone(),
                        None,
                        cx,
                    ))
                    .child(font_chips),
            )
            .child(Self::row(
                "Font size",
                None,
                Self::stepper(
                    "font-size",
                    format!("{:.1}", a.terminal_font_size),
                    cx,
                    |s| {
                        s.appearance.terminal_font_size =
                            (s.appearance.terminal_font_size - 0.5).max(7.0)
                    },
                    |s| {
                        s.appearance.terminal_font_size =
                            (s.appearance.terminal_font_size + 0.5).min(48.0)
                    },
                ),
                cx,
            ))
            .child(Self::row(
                "Line height",
                None,
                Self::stepper(
                    "line-height",
                    format!("{:.2}", a.line_height),
                    cx,
                    |s| {
                        s.appearance.line_height =
                            ((s.appearance.line_height - 0.05) * 100.0).round() / 100.0
                    },
                    |s| {
                        s.appearance.line_height =
                            ((s.appearance.line_height + 0.05) * 100.0).round() / 100.0
                    },
                ),
                cx,
            ))
            .child(Self::row(
                "Headings typeface",
                Some("Used for titles, the wordmark and empty states."),
                ui::segmented(
                    "display-font",
                    &[
                        ("Geist Serif".to_string(), "Serif"),
                        ("Geist Serif Square".to_string(), "Serif Square"),
                        ("Geist".to_string(), "Sans"),
                    ],
                    &display,
                    |v, _, cx| Self::set(cx, |s| s.appearance.display_font = v),
                    cx,
                ),
                cx,
            ))
            .child(Self::row(
                "Bold text uses bright colours",
                None,
                ui::switch("bold-bright", a.bold_is_bright, cx).on_click(|_, _, cx| {
                    Self::set(cx, |s| {
                        s.appearance.bold_is_bright = !s.appearance.bold_is_bright
                    })
                }),
                cx,
            ))
            .child(Self::section_title("Cursor", cx))
            .child(Self::row(
                "Shape",
                None,
                ui::segmented(
                    "cursor",
                    &[
                        (CursorShape::Block, "Block"),
                        (CursorShape::Beam, "Beam"),
                        (CursorShape::Underline, "Underline"),
                        (CursorShape::Orbit, "Orbit"),
                    ],
                    &a.cursor_style,
                    |v, _, cx| Self::set(cx, |s| s.appearance.cursor_style = v),
                    cx,
                ),
                cx,
            ))
            .child(Self::toggle(
                "cursor-blink",
                "Blink",
                None,
                a.cursor_blink,
                cx,
                |s| s.appearance.cursor_blink = !s.appearance.cursor_blink,
            ))
            .child(Self::toggle(
                "cursor-glide",
                "Smooth cursor",
                None,
                a.cursor_glide,
                cx,
                |s| s.appearance.cursor_glide = !s.appearance.cursor_glide,
            ))
            .child(Self::section_title("Interface text", cx))
            .child(Self::row(
                "Interface font",
                Some("Menus, dialogs, tabs."),
                ui::segmented(
                    "ui-font",
                    &[
                        ("Geist".to_string(), "Geist"),
                        (".SystemUIFont".to_string(), "System"),
                    ],
                    &ui_font,
                    |v, _, cx| Self::set(cx, |s| s.appearance.ui_font = v),
                    cx,
                ),
                cx,
            ))
            .child(Self::row(
                "Interface size",
                None,
                Self::stepper(
                    "ui-size",
                    format!("{:.1}", a.ui_font_size),
                    cx,
                    |s| s.appearance.ui_font_size = (s.appearance.ui_font_size - 0.5).max(10.0),
                    |s| s.appearance.ui_font_size = (s.appearance.ui_font_size + 0.5).min(18.0),
                ),
                cx,
            ))
            .into_any_element()
    }

    /// A live miniature of the window, redrawn from the current settings.
    fn layout_preview(a: &univrs_core::settings::Appearance, cx: &App) -> impl IntoElement {
        let p = ui::palette(cx);
        let vis = |id: &str| univrs_core::buttons::shown(&a.hidden_buttons, id);
        let gap = (a.pane_gap * 0.6).max(0.0);
        let cards = a.pane_gap >= 0.5;
        let headers = a.pane_headers != "never";
        let btn = |on: bool| div().when(on, |d| d.size(px(7.)).rounded(px(2.)).bg(p.fg_faint));
        let pane = |focused: bool, lines: &[(f32, gpui::Hsla)]| {
            let mut col = div().flex().flex_col().gap(px(3.)).p(px(5.));
            for (w, c) in lines {
                col = col.child(div().h(px(3.)).w(gpui::relative(*w)).rounded(px(1.)).bg(*c));
            }
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .bg(p.terminal)
                .when(cards, |d| {
                    d.rounded(px(4.)).border_1().border_color(if focused {
                        p.accent_line
                    } else {
                        p.line
                    })
                })
                .overflow_hidden()
                .when(headers, |d| {
                    d.child(
                        div()
                            .h(px(8.))
                            .px(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .border_b_1()
                            .border_color(p.line)
                            .child(div().w(px(10.)).h(px(2.)).rounded(px(1.)).bg(if focused {
                                p.fg_dim
                            } else {
                                p.fg_faint
                            })),
                    )
                })
                .child(col)
                .when(a.dim_inactive_panes && !focused, |d| d.opacity(0.6))
        };
        div()
            .w(px(300.))
            .h(px(176.))
            .flex_none()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .overflow_hidden()
            .border_1()
            .border_color(p.line_strong)
            .bg(p.bg)
            // Title bar
            .child(
                div()
                    .h(px(18.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .children(
                        [p.err, p.warn, p.ok]
                            .map(|c| div().size(px(5.)).rounded(px(2.5)).bg(c.opacity(0.8))),
                    )
                    .child(div().w(px(4.)))
                    .child(
                        div()
                            .size(px(6.))
                            .rounded(px(1.5))
                            .border_1()
                            .border_color(p.accent),
                    )
                    .when(a.show_wordmark, |d| {
                        d.child(div().w(px(22.)).h(px(3.)).rounded(px(1.)).bg(p.fg_dim))
                    })
                    .when(a.tab_position != "left", |d| {
                        d.child(
                            div()
                                .ml(px(4.))
                                .w(px(34.))
                                .h(px(10.))
                                .rounded(px(3.))
                                .bg(p.panel_2),
                        )
                    })
                    .child(div().flex_1())
                    .child(btn(vis("scripts")))
                    .child(btn(vis("hosts")))
                    .child(btn(a.show_herdr))
                    .child(div().w(px(2.)))
                    .child(btn(vis("split")))
                    .child(btn(vis("broadcast")))
                    .child(btn(vis("palette")))
                    .child(btn(vis("settings")))
                    .child(btn(vis("menu"))),
            )
            // Panes, with the tab column when tabs are on the left.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(a.sidebar_side == "right", |d| d.flex_row_reverse())
                    .when(a.tab_position == "left", |d| {
                        let right = a.sidebar_side == "right";
                        d.child(
                            div()
                                .w(px(52.))
                                .flex_none()
                                .pl(px(if right { 2. } else { gap + 1. }))
                                .pr(px(if right { gap + 1. } else { 2. }))
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(div().h(px(9.)).rounded(px(2.)).bg(p.panel_2))
                                .child(
                                    div()
                                        .mx(px(3.))
                                        .h(px(3.))
                                        .w(px(28.))
                                        .rounded(px(1.))
                                        .bg(p.fg_faint),
                                )
                                .child(
                                    div()
                                        .mx(px(3.))
                                        .h(px(3.))
                                        .w(px(22.))
                                        .rounded(px(1.))
                                        .bg(p.fg_faint),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .gap(px(gap))
                            .when(cards, |d| d.px(px(gap + 1.)).pb(px(gap + 1.)))
                            .when(!cards, |d| d.border_t_1().border_color(p.line))
                            .child(pane(
                                false,
                                &[
                                    (0.7, p.fg_dim),
                                    (0.5, hsla(p.ansi[2])),
                                    (0.8, p.fg_faint),
                                    (0.4, hsla(p.ansi[4])),
                                ],
                            ))
                            .when(!cards, |d| d.child(div().w(px(1.)).bg(p.line)))
                            .child(pane(
                                true,
                                &[
                                    (0.5, p.fg_dim),
                                    (0.6, p.fg_faint),
                                    (0.3, hsla(p.ansi[1])),
                                    (0.2, p.accent),
                                ],
                            )),
                    ),
            )
            .when(a.show_status_bar, |d| {
                d.child(
                    div()
                        .h(px(9.))
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().w(px(30.)).h(px(2.)).rounded(px(1.)).bg(p.fg_faint))
                        .child(div().flex_1())
                        .child(div().w(px(18.)).h(px(2.)).rounded(px(1.)).bg(p.fg_faint)),
                )
            })
    }

    fn layout(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let a = cx.global::<AppState>().settings.appearance.clone();
        let button_toggle = |elem: &'static str,
                             id: &'static str,
                             label: &'static str,
                             hint: Option<&'static str>,
                             cx: &mut Context<Self>| {
            let on = univrs_core::buttons::shown(&a.hidden_buttons, id);
            Self::toggle(elem, label, hint, on, cx, move |s| {
                univrs_core::buttons::toggle(&mut s.appearance.hidden_buttons, id)
            })
        };
        let headers = ui::segmented(
            "pane-headers",
            &[
                ("splits".to_string(), "In splits"),
                ("always".to_string(), "Always"),
                ("never".to_string(), "Never"),
            ],
            &a.pane_headers,
            |v, _, cx| Self::set(cx, |s| s.appearance.pane_headers = v),
            cx,
        );
        div()
            .flex()
            .flex_col()
            .child(Self::section_title("Layout", cx))
            .child(
                div()
                    .pt(px(6.))
                    .pb(px(8.))
                    .flex()
                    .gap(px(18.))
                    .items_center()
                    .child(Self::layout_preview(&a, cx)),
            )
            .child(Self::section_title("Window", cx))
            .child(Self::row(
                "Background opacity",
                None,
                Self::stepper(
                    "opacity",
                    format!("{:.0}%", a.background_opacity * 100.0),
                    cx,
                    |s| {
                        s.appearance.background_opacity =
                            ((s.appearance.background_opacity - 0.05) * 20.0).round() / 20.0
                    },
                    |s| {
                        s.appearance.background_opacity =
                            ((s.appearance.background_opacity + 0.05) * 20.0).round() / 20.0
                    },
                ),
                cx,
            ))
            .child(Self::toggle(
                "blur",
                "Blur behind window",
                Some("When translucent."),
                a.background_blur,
                cx,
                |s| s.appearance.background_blur = !s.appearance.background_blur,
            ))
            .child(Self::row(
                "Padding",
                None,
                div()
                    .flex()
                    .gap(px(8.))
                    .child(Self::stepper(
                        "pad-x",
                        format!("{:.0} x", a.padding_x),
                        cx,
                        |s| s.appearance.padding_x = (s.appearance.padding_x - 2.0).max(0.0),
                        |s| s.appearance.padding_x = (s.appearance.padding_x + 2.0).min(64.0),
                    ))
                    .child(Self::stepper(
                        "pad-y",
                        format!("{:.0} y", a.padding_y),
                        cx,
                        |s| s.appearance.padding_y = (s.appearance.padding_y - 2.0).max(0.0),
                        |s| s.appearance.padding_y = (s.appearance.padding_y + 2.0).min(64.0),
                    )),
                cx,
            ))
            .child(Self::section_title("Panes", cx))
            .child(Self::row(
                "Pane spacing",
                Some("0 for flush panes."),
                Self::stepper(
                    "gap",
                    if a.pane_gap < 0.5 {
                        "flush".to_string()
                    } else {
                        format!("{:.0}px", a.pane_gap)
                    },
                    cx,
                    |s| s.appearance.pane_gap = (s.appearance.pane_gap - 2.0).max(0.0),
                    |s| s.appearance.pane_gap = (s.appearance.pane_gap + 2.0).min(16.0),
                ),
                cx,
            ))
            .child(Self::row("Pane headers", None, headers, cx))
            .child(Self::toggle(
                "dim",
                "Dim unfocused panes",
                None,
                a.dim_inactive_panes,
                cx,
                |s| s.appearance.dim_inactive_panes = !s.appearance.dim_inactive_panes,
            ))
            .child(Self::toggle(
                "status",
                "Status bar",
                None,
                a.show_status_bar,
                cx,
                |s| s.appearance.show_status_bar = !s.appearance.show_status_bar,
            ))
            .child(Self::section_title("Tabs", cx))
            // One choice for where tabs go. A tab column sits on the side
            // the library opens on, so Left/Right set both.
            .child(Self::row(
                "Tab position",
                None,
                ui::segmented(
                    "tab-pos",
                    &[
                        ("top".to_string(), "Top"),
                        ("left".to_string(), "Left"),
                        ("right".to_string(), "Right"),
                    ],
                    &if a.tab_position == "top" {
                        "top".to_string()
                    } else {
                        a.sidebar_side.clone()
                    },
                    |v, _, cx| {
                        Self::set(cx, |s| {
                            if v == "top" {
                                s.appearance.tab_position = "top".into();
                            } else {
                                s.appearance.tab_position = "left".into();
                                s.appearance.sidebar_side = v;
                            }
                        })
                    },
                    cx,
                ),
                cx,
            ))
            .child(Self::row(
                "Library",
                Some("Scripts and Hosts: over the terminal until you run something, or beside it."),
                ui::segmented(
                    "library-docked",
                    &[(false, "Floating"), (true, "Docked")],
                    &a.library_docked,
                    |v, _, cx| Workspace::set_library_docked(v, cx),
                    cx,
                ),
                cx,
            ))
            .when(a.tab_position == "top", |d| {
                d.child(Self::row(
                    "Library side",
                    Some("Where Scripts and Hosts open."),
                    ui::segmented(
                        "sidebar-side",
                        &[("left".to_string(), "Left"), ("right".to_string(), "Right")],
                        &a.sidebar_side,
                        |v, _, cx| Self::set(cx, |s| s.appearance.sidebar_side = v),
                        cx,
                    ),
                    cx,
                ))
            })
            .child(Self::section_title("Title bar", cx))
            .child(Self::toggle(
                "wordmark",
                "Wordmark",
                None,
                a.show_wordmark,
                cx,
                |s| s.appearance.show_wordmark = !s.appearance.show_wordmark,
            ))
            .child(button_toggle(
                "btn-scripts",
                "scripts",
                "Scripts button",
                None,
                cx,
            ))
            .child(button_toggle(
                "btn-hosts",
                "hosts",
                "Hosts button",
                None,
                cx,
            ))
            .child(Self::toggle(
                "herdr-btn",
                "herdr button",
                None,
                a.show_herdr,
                cx,
                |s| s.appearance.show_herdr = !s.appearance.show_herdr,
            ))
            .child(button_toggle(
                "btn-split",
                "split",
                "Split button",
                None,
                cx,
            ))
            .child(button_toggle(
                "btn-broadcast",
                "broadcast",
                "Broadcast button",
                Some("Shown when a tab is split."),
                cx,
            ))
            .child(button_toggle(
                "btn-palette",
                "palette",
                "Command palette button",
                None,
                cx,
            ))
            .child(button_toggle(
                "btn-settings",
                "settings",
                "Settings button",
                Some("Settings stay on ⌘, either way."),
                cx,
            ))
            .child(button_toggle(
                "btn-menu",
                "menu",
                "Menu button",
                Some("Everything Orbit does. The menu and Settings buttons are never both hidden."),
                cx,
            ))
            .into_any_element()
    }

    fn terminal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let s = cx.global::<AppState>().settings.clone();
        let t = &s.terminal;
        div()
            .flex()
            .flex_col()
            .child(Self::section_title("Behaviour", cx))
            .child(Self::row(
                "Scrollback",
                None,
                Self::stepper(
                    "scrollback",
                    format!("{}", t.scrollback),
                    cx,
                    |s| {
                        s.terminal.scrollback = s.terminal.scrollback.saturating_sub(5000).max(1000)
                    },
                    |s| s.terminal.scrollback = (s.terminal.scrollback + 5000).min(500_000),
                ),
                cx,
            ))
            .child(Self::toggle(
                "copy-select",
                "Copy on select",
                None,
                t.copy_on_select,
                cx,
                |s| s.terminal.copy_on_select = !s.terminal.copy_on_select,
            ))
            .child(Self::row(
                "Word separators",
                Some("Characters that end a word on double-click."),
                div().w(px(180.)).child(self.word_seps.clone()),
                cx,
            ))
            .child(Self::toggle(
                "bell",
                "Visual bell",
                None,
                t.visual_bell,
                cx,
                |s| s.terminal.visual_bell = !s.terminal.visual_bell,
            ))
            .when(cfg!(target_os = "macos"), |d| {
                d.child(Self::toggle(
                    "meta",
                    "Option key is Meta",
                    Some("For Alt-word motions in shells and editors."),
                    t.option_as_meta,
                    cx,
                    |s| s.terminal.option_as_meta = !s.terminal.option_as_meta,
                ))
            })
            .child(Self::section_title("Safety", cx))
            .child(Self::toggle(
                "paste-guard",
                "Confirm multi-line paste",
                None,
                t.confirm_multiline_paste,
                cx,
                |s| s.terminal.confirm_multiline_paste = !s.terminal.confirm_multiline_paste,
            ))
            .child(Self::toggle(
                "close-guard",
                "Confirm closing running programs",
                None,
                t.confirm_close_running,
                cx,
                |s| s.terminal.confirm_close_running = !s.terminal.confirm_close_running,
            ))
            .child(Self::section_title("Smart features", cx))
            .child(Self::toggle(
                "integration",
                "Shell integration",
                Some("Command blocks and exit status. Applies to new tabs."),
                t.shell_integration,
                cx,
                |s| s.terminal.shell_integration = !s.terminal.shell_integration,
            ))
            .child(Self::toggle(
                "sticky",
                "Sticky commands",
                Some("Keeps a command's line in view while you read its output."),
                t.sticky_commands,
                cx,
                |s| s.terminal.sticky_commands = !s.terminal.sticky_commands,
            ))
            .child(Self::toggle(
                "scroll-map",
                "Scrollback map",
                Some("Slides out at a pane's right edge to show and jump through history."),
                t.scroll_map,
                cx,
                |s| s.terminal.scroll_map = !s.terminal.scroll_map,
            ))
            .child(Self::toggle(
                "github-status",
                "Pull request status",
                Some("Asks the gh CLI once a minute. Orbit's only network use."),
                t.github_status,
                cx,
                |s| s.terminal.github_status = !s.terminal.github_status,
            ))
            .child(Self::toggle(
                "notify-finished",
                "Notify when commands finish",
                Some("When a command of 10 s or more ends while you're away."),
                t.notify_finished,
                cx,
                |s| s.terminal.notify_finished = !s.terminal.notify_finished,
            ))
            .child(Self::toggle(
                "smart-hl",
                "Smart highlighting",
                Some("Colours states, errors, addresses and durations in plain output."),
                t.smart_highlight,
                cx,
                |s| s.terminal.smart_highlight = !s.terminal.smart_highlight,
            ))
            .child(Self::toggle(
                "restore",
                "Restore last session",
                None,
                t.restore_session,
                cx,
                |s| s.terminal.restore_session = !s.terminal.restore_session,
            ))
            .into_any_element()
    }

    fn dropdown(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let d = cx.global::<AppState>().settings.dropdown.clone();
        let recording = self.recording == Some(DROPDOWN_KEY);
        let key = div()
            .id("dropdown-key")
            .min_w(px(110.))
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .border_color(if recording { p.accent } else { p.line })
            .bg(if recording { p.accent_soft } else { p.bg })
            .font_family(ui::mono_font(cx))
            .text_size(px(11.5))
            .text_color(if recording { p.accent } else { p.fg })
            .cursor_pointer()
            .child(if recording {
                "Press keys…".to_string()
            } else {
                pretty_keys(&d.hotkey)
            })
            .on_click(cx.listener(|this, _, w, cx| {
                this.recording = Some(DROPDOWN_KEY);
                w.focus(&this.focus_handle);
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .child(Self::section_title("Drop-down terminal", cx))
            .child(Self::toggle(
                "dropdown-on",
                "Enabled",
                Some("A global hotkey slides a terminal over any app."),
                d.enabled,
                cx,
                |s| s.dropdown.enabled = !s.dropdown.enabled,
            ))
            .child(Self::row("Hotkey", None, key, cx))
            .child(Self::row(
                "Height",
                None,
                Self::stepper(
                    "dropdown-h",
                    format!("{:.0}%", d.height * 100.0),
                    cx,
                    |s| s.dropdown.height = (s.dropdown.height - 0.05).max(0.2),
                    |s| s.dropdown.height = (s.dropdown.height + 0.05).min(1.0),
                ),
                cx,
            ))
            .into_any_element()
    }

    /// Where each Studio tool is installed. Just a handful of file checks,
    /// so it runs inline and is cached until "Check again" or an install.
    fn scan_studio(&mut self) {
        self.studio_found = Some(
            crate::studio::TOOLS
                .iter()
                .map(|t| (t.id, crate::studio::detect(t)))
                .collect(),
        );
    }

    fn studio(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use crate::studio::{Group, Hook, TOOLS};
        if self.studio_found.is_none() {
            self.scan_studio();
        }
        let p = ui::palette(cx);
        let st = cx.global::<AppState>().settings.studio.clone();
        let found = self.studio_found.clone().unwrap_or_default();
        let shell_name = std::env::var("SHELL")
            .ok()
            .and_then(|s| s.rsplit('/').next().map(str::to_string))
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "pwsh".into()
                } else {
                    "zsh".into()
                }
            });
        let shell_key = match shell_name.as_str() {
            "bash" | "fish" | "zsh" => shell_name.clone(),
            _ => {
                if cfg!(windows) {
                    "pwsh".into()
                } else {
                    "zsh".into()
                }
            }
        };

        let mut page = div()
            .flex()
            .flex_col()
            .child(Self::section_title("Shell Studio", cx))
            .child(
                div()
                    .pb(px(6.))
                    .text_size(px(11.5))
                    .line_height(px(17.))
                    .text_color(p.fg_dim)
                    .child("Great open-source shell tools, switched on for Orbit's shells only. Your dotfiles are never edited; turn a tool off and it's gone. Applies to new tabs."),
            );
        for group in [Group::Prompt, Group::Navigate, Group::Zsh, Group::Commands] {
            if group == Group::Zsh && shell_key != "zsh" {
                continue;
            }
            page = page.child(
                div()
                    .pt(px(14.))
                    .pb(px(2.))
                    .text_size(px(11.5))
                    .text_color(p.fg_muted)
                    .child(group.title()),
            );
            for tool in TOOLS.iter().filter(|t| t.group == group) {
                let path = found.get(tool.id).cloned().flatten();
                let installed = path.is_some();
                let is_prompt = matches!(tool.hook, Hook::Prompt(_));
                let hookable = !matches!(tool.hook, Hook::None);
                let on = if is_prompt {
                    st.prompt == tool.id
                } else {
                    st.enabled.iter().any(|e| e == tool.id)
                };
                let lines = crate::studio::lines_for(tool, &shell_key);
                let id = tool.id;
                let control: AnyElement = if !installed {
                    match crate::studio::install_command(tool) {
                        Some(cmd) => {
                            let name = tool.name;
                            ui::button(
                                SharedString::from(format!("install-{id}")),
                                "Install",
                                ui::ButtonKind::Normal,
                                cx,
                            )
                            .on_click(cx.listener(move |this, _, w, cx| {
                                // Switch it on so the next tab has it once installed.
                                if hookable {
                                    Self::set(cx, |s| {
                                        if is_prompt {
                                            s.studio.prompt = id.to_string();
                                        } else if !s.studio.enabled.iter().any(|e| e == id) {
                                            s.studio.enabled.push(id.to_string());
                                        }
                                    });
                                }
                                this.studio_found = None;
                                let ws = this.workspace.clone();
                                let cmd = cmd.clone();
                                let _ = ws.update(cx, |ws, cx| {
                                    ws.close_overlay(w, cx);
                                    let host = univrs_core::hosts::Host {
                                        name: format!("Install {name}"),
                                        protocol: univrs_core::hosts::Protocol::Command,
                                        command: cmd,
                                        ..univrs_core::hosts::Host::new()
                                    };
                                    ws.open_host(host, w, cx);
                                });
                            }))
                            .into_any_element()
                        }
                        None => {
                            let url = tool.url;
                            div()
                                .id(SharedString::from(format!("get-{id}")))
                                .text_size(px(11.5))
                                .text_color(p.accent)
                                .cursor_pointer()
                                .child("Get…")
                                .on_click(move |_, _, cx| cx.open_url(url))
                                .into_any_element()
                        }
                    }
                } else if hookable && !lines.is_empty() {
                    ui::switch(SharedString::from(format!("studio-{id}")), on, cx)
                        .on_click(move |_, _, cx| {
                            Self::set(cx, |s| {
                                if is_prompt {
                                    s.studio.prompt = if s.studio.prompt == id {
                                        String::new()
                                    } else {
                                        id.to_string()
                                    };
                                } else if let Some(i) =
                                    s.studio.enabled.iter().position(|e| e == id)
                                {
                                    s.studio.enabled.remove(i);
                                } else {
                                    s.studio.enabled.push(id.to_string());
                                }
                            })
                        })
                        .into_any_element()
                } else if hookable {
                    div()
                        .text_size(px(11.))
                        .text_color(p.fg_faint)
                        .child(format!("not for {shell_key}"))
                        .into_any_element()
                } else {
                    div()
                        .text_size(px(11.))
                        .text_color(p.fg_faint)
                        .child("installed")
                        .into_any_element()
                };
                let url = tool.url;
                page = page.child(
                    div()
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .border_b_1()
                        .border_color(p.line)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("name-{id}")))
                                                .text_size(px(12.5))
                                                .text_color(p.fg)
                                                .cursor_pointer()
                                                .hover(|s| s.text_color(p.accent))
                                                .child(tool.name)
                                                .on_click(move |_, _, cx| cx.open_url(url)),
                                        )
                                        .when(!installed, |d| {
                                            d.child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(p.fg_faint)
                                                    .child("not installed"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(p.fg_dim)
                                        .child(tool.about),
                                )
                                .when(on && installed && !lines.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .pt(px(2.))
                                            .truncate()
                                            .text_size(px(10.5))
                                            .font_family(ui::mono_font(cx))
                                            .text_color(p.fg_faint)
                                            .child(format!("adds  {}", lines.join("; "))),
                                    )
                                }),
                        )
                        .child(div().flex_none().child(control)),
                );
            }
        }
        page = page.child(
            div()
                .pt(px(12.))
                .flex()
                .gap(px(14.))
                .text_size(px(11.5))
                .child(
                    div()
                        .id("studio-open-file")
                        .text_color(p.fg_dim)
                        .cursor_pointer()
                        .hover(|s| s.text_color(p.fg))
                        .child("Show generated file")
                        .on_click(move |_, _, cx| {
                            let file = match shell_key.as_str() {
                                "bash" => "studio.bash",
                                "fish" => "studio.fish",
                                "pwsh" => "studio.ps1",
                                _ => "studio.zsh",
                            };
                            if let Some(dir) = crate::terminal::integration::dir() {
                                cx.open_with_system(&dir.join(file));
                            }
                        }),
                )
                .child(
                    div()
                        .id("studio-rescan")
                        .text_color(p.fg_dim)
                        .cursor_pointer()
                        .hover(|s| s.text_color(p.fg))
                        .child("Check again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.studio_found = None;
                            cx.notify();
                        })),
                ),
        );
        page.into_any_element()
    }

    fn save_text_fields(&mut self, cx: &mut Context<Self>) {
        let program = self.shell_program.read(cx).text().trim().to_string();
        let args = univrs_core::hosts::split_args(self.shell_args.read(cx).text());
        let wd = self.shell_cwd.read(cx).text().trim().to_string();
        let env: std::collections::BTreeMap<String, String> = self
            .shell_env
            .read(cx)
            .text()
            .lines()
            .filter_map(|l| {
                let (k, v) = l.split_once('=')?;
                let k = k.trim();
                (!k.is_empty() && !k.contains(' ')).then(|| (k.to_string(), v.trim().to_string()))
            })
            .collect();
        let seps = self.word_seps.read(cx).text().to_string();
        Self::set(cx, |s| {
            s.shell.program = program;
            s.shell.args = args;
            s.shell.working_directory = wd;
            s.shell.env = env;
            if !seps.is_empty() {
                s.terminal.word_separators = seps;
            }
        });
    }

    /// Plain-text facts for bug reports. No secrets, no hostnames.
    fn diagnostics(cx: &App) -> String {
        let st = cx.global::<AppState>();
        let s = &st.settings;
        let os = cfg!(target_os = "macos")
            .then(|| {
                std::process::Command::new("sw_vers")
                    .arg("-productVersion")
                    .output()
                    .ok()
            })
            .flatten()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|v| !v.is_empty())
            .map(|v| format!("macOS {v}"))
            .unwrap_or_else(|| std::env::consts::OS.to_string());
        let shell = if s.shell.program.is_empty() {
            std::env::var("SHELL").unwrap_or_else(|_| "default".into())
        } else {
            s.shell.program.clone()
        };
        format!(
            "Orbit {} {}\n{} ({})\nShell: {}\nShell integration: {} · Smart highlighting: {} · Restore session: {}\nTheme: {} · Font: {} {:.1}\nTabs: {} · Pane headers: {}\nStudio: prompt={} tools={}\nConfig: {}\nProblems: {}",
            env!("CARGO_PKG_VERSION"),
            crate::STAGE,
            os,
            std::env::consts::ARCH,
            shell,
            s.terminal.shell_integration,
            s.terminal.smart_highlight,
            s.terminal.restore_session,
            st.theme.name,
            s.appearance.terminal_font,
            s.appearance.terminal_font_size,
            s.appearance.tab_position,
            s.appearance.pane_headers,
            if s.studio.prompt.is_empty() { "none" } else { &s.studio.prompt },
            s.studio.enabled.join(","),
            univrs_core::paths::config_dir().display(),
            if st.problems.is_empty() { "none".to_string() } else { st.problems.join(" | ") },
        )
    }

    fn shell(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(Self::section_title("Shell", cx))
            .child(ui::field(
                "Program",
                false,
                self.shell_program.clone(),
                Some("Leave empty for your login shell."),
                cx,
            ))
            .child(ui::field(
                "Arguments",
                false,
                self.shell_args.clone(),
                None,
                cx,
            ))
            .child(ui::field(
                "Start in",
                false,
                self.shell_cwd.clone(),
                Some("Where the first tab opens."),
                cx,
            ))
            .child(ui::field(
                "Environment",
                false,
                self.shell_env.clone(),
                Some("One KEY=value per line, added to every new shell."),
                cx,
            ))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(p.fg_dim)
                    .child("Applies to new tabs and panes."),
            )
            .into_any_element()
    }

    fn keys(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let overrides = cx.global::<AppState>().settings.keybindings.clone();
        let mac = cfg!(target_os = "macos");
        let mut list = div().flex().flex_col();
        for (name, _, m, w, ctx) in actions::defaults() {
            // Hide internal text-editing and overlay bindings.
            if matches!(
                ctx,
                Some("TextInput")
                    | Some("MultilineInput")
                    | Some("Overlay")
                    | Some("Palette")
                    | Some("Dialog")
            ) || name.ends_with("_alt")
            {
                continue;
            }
            let current = overrides
                .get(name)
                .cloned()
                .unwrap_or_else(|| (if mac { m } else { w }).to_string());
            let custom = overrides.contains_key(name);
            let recording = self.recording == Some(name);
            let label = name.replace('_', " ");
            let label = label[..1].to_uppercase() + &label[1..];
            let q = self.key_filter.read(cx).text().to_lowercase();
            if !q.is_empty()
                && !label.to_lowercase().contains(&q)
                && !pretty_keys(&current).to_lowercase().contains(&q)
            {
                continue;
            }
            list = list.child(
                div()
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.5))
                            .text_color(p.fg)
                            .child(label),
                    )
                    .when(custom && !recording, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("reset-{name}")))
                                .text_size(px(11.))
                                .text_color(p.fg_dim)
                                .cursor_pointer()
                                .hover(|s| s.text_color(p.fg))
                                .child("Reset")
                                .on_click(move |_, _, cx| {
                                    Self::set(cx, |s| {
                                        s.keybindings.remove(name);
                                    });
                                }),
                        )
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("key-{name}")))
                            .min_w(px(110.))
                            .h(px(24.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(if recording { p.accent } else { p.line })
                            .bg(if recording { p.accent_soft } else { p.bg })
                            .font_family(ui::mono_font(cx))
                            .text_size(px(11.5))
                            .text_color(if recording {
                                p.accent
                            } else if custom {
                                p.fg
                            } else {
                                p.fg_muted
                            })
                            .cursor_pointer()
                            .child(if recording {
                                "Press keys…".to_string()
                            } else {
                                pretty_keys(&current)
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.recording = Some(name);
                                w.focus(&this.focus_handle);
                                cx.notify();
                            })),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .child(Self::section_title("Keyboard shortcuts", cx))
            .child(
                div()
                    .pb(px(8.))
                    .text_size(px(11.5))
                    .text_color(p.fg_dim)
                    .child("Click a shortcut, then press the new keys. Esc cancels."),
            )
            .child(div().pb(px(6.)).child(self.key_filter.clone()))
            .child(list)
            .into_any_element()
    }

    fn about(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let dir = univrs_core::paths::config_dir();
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .pt(px(22.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon(Icon::Mark, 28., p.accent))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_family(ui::display_font(cx))
                                    .text_size(px(30.))
                                    .text_color(p.fg)
                                    .child("Orbit"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_family(ui::mono_font(cx))
                                    .text_color(p.fg_dim)
                                    .child(format!(
                                        "v{} {}",
                                        env!("CARGO_PKG_VERSION"),
                                        crate::STAGE
                                    )),
                            ),
                    ),
            )
            .child(div().text_size(px(12.5)).text_color(p.fg_muted).child(
                "A fast, local-first terminal. GPU-rendered, written in Rust. No telemetry.",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(ui::eyebrow("Config", cx))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_family(ui::mono_font(cx))
                            .text_color(p.fg)
                            .child(crate::terminal::session::short_path(&dir)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        ui::button("open-config", "Open config folder", ButtonKind::Normal, cx)
                            .on_click(|_, w, cx| w.dispatch_action(Box::new(OpenConfigFolder), cx)),
                    )
                    .child(
                        ui::button(
                            "edit-settings",
                            "Edit settings.toml",
                            ButtonKind::Normal,
                            cx,
                        )
                        .on_click(|_, _, cx| {
                            cx.open_with_system(&univrs_core::paths::settings_file())
                        }),
                    )
                    .child(
                        ui::button(
                            "export-theme",
                            "Export theme for editing",
                            ButtonKind::Normal,
                            cx,
                        )
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(ExportTheme), cx)),
                    )
                    .child(
                        ui::button("copy-diag", "Copy diagnostics", ButtonKind::Normal, cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                    Self::diagnostics(cx),
                                ));
                                this.import_note = Some("Diagnostics copied.".into());
                                cx.notify();
                            })),
                    ),
            )
            .when_some(
                self.import_note
                    .clone()
                    .filter(|n| n.starts_with("Diagnostics")),
                |d, n| {
                    d.child(
                        div()
                            .pt(px(6.))
                            .text_size(px(11.5))
                            .text_color(ui::palette(cx).ok)
                            .child(n),
                    )
                },
            )
            .child(
                div().text_size(px(11.)).text_color(p.fg_faint).child(
                    "Fonts: Geist, Geist Mono, Geist Serif by Vercel (SIL Open Font License).",
                ),
            )
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Sized in pixels from the window: percentages would resolve against
        // the unsized overlay wrapper and push the card off-centre.
        let vp = window.viewport_size();
        let width = f32::from(vp.width);
        let height = f32::from(vp.height);
        let card_w = (width - 48.0).clamp(420.0, 860.0).min(width - 16.0);
        let card_h = (height - 72.0).clamp(300.0, 620.0).min(height - 16.0);
        let compact = card_w < 500.0;
        let nav_w = if compact {
            116.0
        } else {
            (card_w * 0.38).min(190.0)
        };
        let p = ui::palette(cx);
        let content = match self.section {
            Section::Themes => self.themes(cx),
            Section::Text => self.text(cx),
            Section::Terminal => self.terminal(cx),
            Section::DropDown => self.dropdown(cx),
            Section::Shell => self.shell(cx),
            Section::Studio => self.studio(cx),
            Section::Layout => self.layout(cx),
            Section::Keys => self.keys(cx),
            Section::About => self.about(cx),
        };
        let nav_item = |id: &'static str,
                        label: &'static str,
                        i: Icon,
                        section: Section,
                        current: Section,
                        cx: &mut Context<Self>| {
            ui::form::nav_item(id, label, i, section == current, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.section = section;
                    cx.notify();
                },
            ))
        };
        let current = self.section;
        ui::modal_card(card_w, cx)
            .h(px(card_h))
            .track_focus(&self.focus_handle)
            .key_context("Overlay Settings")
            .on_key_down(cx.listener(Self::key_down))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                if this.recording.take().is_none() {
                    cx.emit(OverlayClosed);
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(20.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .font_family(ui::display_font(cx))
                            .text_size(px(16.))
                            .text_color(p.fg)
                            .child("Settings"),
                    )
                    .child(
                        ui::icon_button("settings-close", Icon::Close, false, cx)
                            .tooltip(ui::tip("Close settings", Some("Esc".into())))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverlayClosed))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("settings-nav")
                            .w(px(nav_w))
                            .flex_none()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p(px(10.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .bg(p.bg)
                            .border_r_1()
                            .border_color(p.line)
                            .child(nav_item(
                                "nav-themes",
                                "Themes",
                                Icon::Palette,
                                Section::Themes,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-text",
                                "Text",
                                Icon::Keyboard,
                                Section::Text,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-layout",
                                "Layout",
                                Icon::Sidebar,
                                Section::Layout,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-terminal",
                                "Terminal",
                                Icon::Settings,
                                Section::Terminal,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-dropdown",
                                "Drop-down",
                                Icon::ArrowDown,
                                Section::DropDown,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-shell",
                                "Shell",
                                Icon::Terminal,
                                Section::Shell,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-studio",
                                "Studio",
                                Icon::Plug,
                                Section::Studio,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-keys",
                                "Keys",
                                Icon::Command,
                                Section::Keys,
                                current,
                                cx,
                            ))
                            .child(nav_item(
                                "nav-about",
                                "About",
                                Icon::Mark,
                                Section::About,
                                current,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .id("settings-scroll")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(if compact { 14.0 } else { 24.0 }))
                            .pb(px(28.))
                            .child(content),
                    ),
            )
    }
}
