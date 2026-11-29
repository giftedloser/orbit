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
        .pb(px(2.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.fg_muted)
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
                            .text_size(px(11.))
                            .text_color(p.fg_dim)
                            .child(h.to_string()),
                    )
                }),
        )
        // Controls keep their size; long hints wrap instead.
        .child(div().flex_none().child(control))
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
        .when(active, |d| d.bg(p.accent_soft))
        .hover(|s| s.bg(p.hover))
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
        .hover(|s| s.border_color(p.line_strong))
        .child(sample)
        .child(
            div()
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .bg(colors.panel)
                .child(div().size(px(7.)).rounded(px(3.5)).bg(colors.accent))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(colors.fg)
                        .child(name),
                )
                .when(active, |d| d.child(icon(Icon::Check, 11., colors.accent))),
        )
}

/// A labelled shelf of theme cards ("Orbit", "Community", "Yours").
pub fn shelf(label: &str, cards: Vec<gpui::AnyElement>, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .pt(px(10.))
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(11.5))
                .text_color(p.fg_muted)
                .child(label.to_string()),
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
        .child(if recording {
            "Press keys…".to_string()
        } else {
            keys
        })
}
