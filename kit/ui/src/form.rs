//! Settings-page pieces the family shares: the nav rail item, section
//! titles, hairline rows, steppers and the theme preview card. Each app
//! wires its own settings into them through closures.

use crate::{icon, mono_font, palette, Icon, CTRL_H, RADIUS};
use gpui::{
    div, prelude::*, px, App, Div, ElementId, FontWeight, Hsla, SharedString, Stateful, Window,
};

/// A section heading inside a settings page.
pub fn section_title(title: impl Into<SharedString>, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .pt(px(20.))
        .pb(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.fg)
        .child(
            div()
                .flex_none()
                .w(px(3.))
                .h(px(13.))
                .rounded(px(1.5))
                .bg(p.accent),
        )
        .child(title.into())
}

/// A setting: label and hint on the left, its control on the right, a
/// hairline under it.
pub fn row(label: &str, hint: Option<&str>, control: impl IntoElement, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .py(px(10.))
        .flex()
        .items_center()
        .gap(px(16.))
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
                        .text_size(px(12.5))
                        .text_color(p.fg)
                        .child(label.to_string()),
                )
                .when_some(hint, |d, h| {
                    d.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(p.fg_muted)
                            .child(h.to_string()),
                    )
                }),
        )
        // Controls keep their size; long hints wrap instead.
        .child(div().flex_none().child(control))
}

/// Give simple toggles a single click target, including the label and hint.
/// The switch is visual only here, so clicking it cannot toggle twice.
pub fn toggle_row(
    id: &'static str,
    label: &str,
    hint: Option<&str>,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    row(label, hint, crate::switch("indicator", on, cx), cx)
        .id(id)
        .cursor_pointer()
        .hover(|s| s.bg(p.hover))
}

/// `− value +` (or `‹ value ›` for stepping through a list).
pub fn stepper(
    id: &str,
    value: impl Into<SharedString>,
    glyphs: (&'static str, &'static str),
    dec: impl Fn(&mut Window, &mut App) + 'static,
    inc: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let p = palette(cx);
    let btn = |id: SharedString, label: &'static str| {
        div()
            .id(id)
            .w(px(26.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(p.fg_muted)
            .hover(|s| s.bg(p.hover).text_color(p.fg))
            .child(label)
    };
    div()
        .h(px(CTRL_H))
        .flex()
        .items_center()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(p.line)
        .bg(p.bg)
        .overflow_hidden()
        .child(
            btn(SharedString::from(format!("{id}-dec")), glyphs.0)
                .on_click(move |_, w, cx| dec(w, cx)),
        )
        .child(
            div()
                .min_w(px(64.))
                .px(px(6.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .border_l_1()
                .border_r_1()
                .border_color(p.line)
                .font_family(mono_font(cx))
                .text_size(px(12.))
                .child(value.into()),
        )
        .child(
            btn(SharedString::from(format!("{id}-inc")), glyphs.1)
                .on_click(move |_, w, cx| inc(w, cx)),
        )
}

/// One entry in a settings page's left rail.
pub fn nav_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    i: Icon,
    active: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    div()
        .id(id.into())
        .relative()
        .flex_none()
        .h(px(30.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded(px(5.))
        .text_size(px(12.5))
        .cursor_pointer()
        .text_color(if active { p.fg } else { p.fg_muted })
        .when(active, |d| {
            d.bg(p.accent_soft).font_weight(FontWeight::SEMIBOLD).child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(7.))
                    .w(px(3.))
                    .h(px(16.))
                    .rounded(px(1.5))
                    .bg(p.accent),
            )
        })
        .when(!active, |d| d.hover(|s| s.bg(p.hover)))
        .child(icon(i, 14., if active { p.accent } else { p.fg_dim }))
        .child(label.into())
}

/// The colours a theme card shows in its name strip.
pub struct CardColors {
    pub accent: Hsla,
    pub panel: Hsla,
    pub fg: Hsla,
}

/// A theme as a little card: a sample drawn in its colours over a strip
/// with its name. The caller adds the click.
pub fn theme_card(
    name: impl Into<SharedString>,
    active: bool,
    sample: impl IntoElement,
    colors: CardColors,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    let name: SharedString = name.into();
    div()
        .id(SharedString::from(format!("theme-card-{name}")))
        .w(px(164.))
        .rounded(px(7.))
        .overflow_hidden()
        .border_1()
        .border_color(if active { p.accent } else { p.line })
        .cursor_pointer()
        .when(!active, |d| d.hover(|s| s.border_color(p.line_strong)))
        .child(sample)
        .child(
            div()
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .bg(colors.panel)
                .child(
                    div()
                        .flex_none()
                        .size(px(7.))
                        .rounded(px(3.5))
                        .bg(colors.accent),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(colors.fg)
                        .child(name),
                )
                .when(active, |d| d.child(icon(Icon::Check, 13., colors.fg))),
        )
}

/// The family's theme card: the app's mark and name drawn in the theme's
/// own colours, over its eight terminal colours. The caller adds the click.
pub fn brand_card(
    theme: &univrs_core::theme::Theme,
    active: bool,
    mark: Icon,
    app: &'static str,
    cx: &App,
) -> Stateful<Div> {
    use crate::hsla;
    let u = &theme.ui;
    let sample = div()
        .bg(hsla(u.bg))
        .h(px(52.))
        .flex()
        .flex_col()
        .justify_center()
        .px(px(10.))
        .gap(px(7.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(icon(mark, 16., hsla(u.accent)))
                .child(
                    div()
                        .font_family(crate::display_font(cx))
                        .text_color(hsla(u.fg))
                        .text_size(px(15.))
                        .child(app),
                ),
        )
        .child(
            div().flex().gap(px(3.)).children(
                theme
                    .terminal
                    .normal
                    .iter()
                    .map(|c| div().rounded(px(1.)).w(px(15.)).h(px(4.)).bg(hsla(*c))),
            ),
        );
    theme_card(
        theme.name.clone(),
        active,
        sample,
        CardColors {
            panel: hsla(u.panel),
            fg: hsla(u.fg),
            accent: hsla(u.accent),
        },
        cx,
    )
}

/// The Accent block: the "Theme" pill, then a swatch per colour. `current`
/// is the chosen override (`None` for the theme's own accent) and `ink`
/// turns a swatch into the colour the current theme shows it as.
pub fn accent_row(
    hint: &str,
    current: Option<u32>,
    swatches: &[(u32, &'static str)],
    ink: impl Fn(u32) -> Hsla,
    pick: impl Fn(Option<u32>, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let p = palette(cx);
    let pill = {
        let pick = pick.clone();
        div()
            .id("accent-default")
            .px(px(8.))
            .h(px(22.))
            .flex()
            .items_center()
            .rounded(px(11.))
            .border_1()
            .border_color(if current.is_none() { p.accent } else { p.line })
            .text_size(px(11.))
            .text_color(p.fg_muted)
            .cursor_pointer()
            .child("Theme")
            .on_click(move |_, w, cx| pick(None, w, cx))
    };
    let mut chips = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .child(pill);
    for &(colour, label) in swatches {
        let on = current == Some(colour);
        let pick = pick.clone();
        chips = chips.child(
            div()
                .id(SharedString::from(format!("accent-{label}")))
                .size(px(22.))
                .rounded(px(11.))
                .border_2()
                .border_color(match (on, p.light) {
                    (true, true) => p.accent,
                    (true, false) => p.fg,
                    _ => gpui::transparent_black(),
                })
                .p(px(2.))
                .cursor_pointer()
                .tooltip(crate::tip(label, None))
                .child(div().size_full().rounded(px(9.)).bg(ink(colour)))
                .on_click(move |_, w, cx| pick(Some(colour), w, cx)),
        );
    }
    div()
        .pt(px(10.))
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
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.fg_dim)
                        .child(hint.to_string()),
                ),
        )
        .child(chips)
}

/// The theme page's heading: "Theme", with Import… and Folder beside it.
pub fn theme_heading(
    import: impl Fn(&mut Window, &mut App) + 'static,
    folder: std::path::PathBuf,
    cx: &App,
) -> Div {
    div()
        .flex()
        .items_end()
        .justify_between()
        .child(section_title("Theme", cx))
        .child(
            div()
                .flex()
                .gap(px(6.))
                .pb(px(4.))
                .child(
                    crate::button("import-theme", "Import…", crate::ButtonKind::Normal, cx)
                        .on_click(move |_, w, cx| import(w, cx)),
                )
                .child(
                    crate::button("themes-folder", "Folder", crate::ButtonKind::Ghost, cx)
                        .on_click(move |_, _, cx| {
                            let _ = std::fs::create_dir_all(&folder);
                            cx.open_with_system(&folder);
                        }),
                ),
        )
}

/// Every app's About page: the mark and name, the version, one line on what
/// it is, where its settings live, the app's buttons, then the credits.
pub fn about(
    mark: Icon,
    name: &'static str,
    version: String,
    blurb: &'static str,
    config: String,
    buttons: Vec<gpui::AnyElement>,
    cx: &App,
) -> Div {
    let p = palette(cx);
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
                .child(icon(mark, 28., p.accent))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_family(crate::display_font(cx))
                                .text_size(px(30.))
                                .text_color(p.fg)
                                .child(name),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_family(mono_font(cx))
                                .text_color(p.fg_dim)
                                .child(version),
                        ),
                ),
        )
        .child(
            div()
                .text_size(px(12.5))
                .text_color(p.fg_muted)
                .child(format!(
                    "{blurb}, from Loser Labs. GPU-rendered, written in Rust. No telemetry."
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(crate::eyebrow("Config", cx))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_family(mono_font(cx))
                        .text_color(p.fg)
                        .child(config),
                ),
        )
        .child(div().flex().flex_wrap().gap(px(8.)).children(buttons))
        .child(div().text_size(px(11.)).text_color(p.fg_faint).child(
            "Fonts: Geist, Geist Mono and Geist Serif by Vercel (SIL Open Font License). \
             Icons from Phosphor (MIT).",
        ))
}

/// A labelled shelf of theme cards ("Orbit", "Community", "Yours").
pub fn shelf(label: &str, cards: Vec<gpui::AnyElement>, cx: &App) -> Div {
    shelf_with_hint(label, None, cards, cx)
}

pub fn shelf_with_hint(
    label: &str,
    hint: Option<&str>,
    cards: Vec<gpui::AnyElement>,
    cx: &App,
) -> Div {
    let p = palette(cx);
    div()
        .pt(px(12.))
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
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.fg_muted)
                        .child(label.to_string()),
                )
                .when_some(hint, |d, h| {
                    d.child(
                        div()
                            .text_size(px(11.))
                            .text_color(p.fg_dim)
                            .child(h.to_string()),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .pt(px(6.))
                .children(cards),
        )
}

/// A shortcut cell: shows the keys, or "Press keys…" while recording.
pub fn key_cell(
    id: impl Into<ElementId>,
    keys: String,
    recording: bool,
    custom: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    div()
        .id(id.into())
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
        .font_family(mono_font(cx))
        .text_size(px(11.5))
        .text_color(if recording {
            p.accent
        } else if custom {
            p.fg
        } else {
            p.fg_muted
        })
        .cursor_pointer()
        .when(!recording, |d| {
            d.hover(|s| s.border_color(p.line_strong).bg(p.panel_2))
        })
        .child(if recording {
            "Press keys…".to_string()
        } else {
            keys
        })
}
