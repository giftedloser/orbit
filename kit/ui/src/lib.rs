//! The Univrs kit interface, shared by Orbit, Moon and Reach. Primitives that implement the
//! design contract (24px controls, 5px radius, copper primary with dark
//! text, plum for secrets, hover is a background change only), plus the
//! palette, icons, text input, tooltips, menus, dialog pieces, dot-matrix
//! loaders and the dithered backdrops. Apps reach it through [`UiHost`].

pub mod actions;
pub mod backdrop;
pub mod chrome;
pub mod dialog;
pub mod dotmatrix;
pub mod form;
pub mod host;
pub mod icons;
pub mod input;
pub mod keys;
pub mod menu;
pub mod theme;
pub mod tip;
pub mod window;

pub use dotmatrix::{dot_matrix, Pattern as DotPattern};
use gpui::{
    div, prelude::*, px, App, ClickEvent, Div, ElementId, FontWeight, Hsla, SharedString, Stateful,
    Window,
};
pub use host::{install, still, UiHost};
pub use icons::{icon, Icon};
pub use theme::{hsla, mix, Palette};
pub use tip::{tip, tip_for, Tip, TipSide, Tipped};

pub const CTRL_H: f32 = 24.0;
pub const RADIUS: f32 = 5.0;

/// Fade/slide an element in when it first appears. Snapshot runs (which
/// can't advance frames while the window is covered) render the end state.
pub fn animate_in<E: IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    ms: u64,
    f: impl Fn(E, f32) -> E + 'static,
) -> gpui::AnyElement {
    if still() {
        return f(el, 1.0).into_any_element();
    }
    use gpui::AnimationExt;
    el.with_animation(
        id,
        gpui::Animation::new(std::time::Duration::from_millis(ms))
            .with_easing(gpui::ease_out_quint()),
        f,
    )
    .into_any_element()
}

/// Corner radius of a pane card. Kept within the terminal padding so cell
/// backgrounds never poke past the rounded corners; 0 when panes are flush.
pub fn pane_radius(a: &univrs_core::settings::Appearance) -> f32 {
    if a.pane_gap < 0.5 {
        0.0
    } else {
        10f32.min(a.padding_x.max(a.padding_y))
    }
}

pub fn palette(cx: &App) -> Palette {
    (host::host(cx).palette)(cx)
}

pub fn ui_font(cx: &App) -> SharedString {
    (host::host(cx).ui_font)(cx)
}

pub fn mono_font(cx: &App) -> SharedString {
    (host::host(cx).mono_font)(cx)
}

pub fn display_font(cx: &App) -> SharedString {
    (host::host(cx).display_font)(cx)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Normal,
    Primary,
    Ghost,
    Danger,
}

/// A text button. `on_click` receives the window and app.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    let (bg, fg, hover, border) = match kind {
        ButtonKind::Primary => (p.accent, p.accent_fg, p.accent_hover, p.accent),
        ButtonKind::Danger => (p.err, gpui::white(), p.err.opacity(0.85), p.err),
        ButtonKind::Ghost => (
            gpui::transparent_black(),
            p.fg_muted,
            p.hover,
            gpui::transparent_black(),
        ),
        ButtonKind::Normal => (p.panel_2, p.fg, p.panel_2.blend(p.hover), p.line),
    };
    div()
        .id(id.into())
        .h(px(CTRL_H))
        .px(px(10.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .text_size(px(12.5))
        .font_weight(if kind == ButtonKind::Primary {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(label.into())
}

/// Square icon-only button for toolbars. One that's on takes the theme's
/// accent, with nothing shaded behind it.
pub fn icon_button(id: impl Into<ElementId>, i: Icon, active: bool, cx: &App) -> Stateful<Div> {
    let p = palette(cx);
    let color = if active { p.accent } else { p.fg_dim };
    let hover_fg = if active { p.accent } else { p.fg };
    div()
        .id(id.into())
        .size(px(24.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.hover).text_color(hover_fg))
        .child(icon(i, 13., color))
}

/// A keyboard shortcut chip.
pub fn kbd(text: impl Into<SharedString>, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .flex_none()
        .px(px(5.))
        .h(px(18.))
        .flex()
        .items_center()
        .rounded(px(4.))
        // Fill only: a keycap needs no outline on top of its surface.
        .bg(p.fg.opacity(0.07))
        .text_color(p.fg_dim)
        .text_size(px(10.5))
        .font_family(mono_font(cx))
        .child(text.into())
}

/// A small group label ("Parameters", "Config"): sentence case in the
/// interface face. Mono stays for code, keys and aligned numbers.
pub fn eyebrow(text: impl Into<SharedString>, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .text_size(px(11.5))
        .text_color(p.fg_dim)
        .child(text.into())
}

/// A labelled form field. The input draws its own box and focus ring.
pub fn field(
    label: &str,
    secret: bool,
    child: impl IntoElement,
    hint: Option<&str>,
    cx: &App,
) -> Div {
    let p = palette(cx);
    div()
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(11.5))
                .text_color(p.fg_muted)
                .when(secret, |d| d.child(icon(Icon::Lock, 12., p.secret)))
                .child(label.to_string()),
        )
        .child(child)
        .when_some(hint, |d, h| {
            d.child(
                div()
                    .text_size(px(11.))
                    .text_color(p.fg_dim)
                    .child(h.to_string()),
            )
        })
}

/// Shortcut chip inside a primary (accent) button: tinted, dark text.
pub fn kbd_on_primary(text: impl Into<SharedString>, cx: &App) -> Div {
    let p = palette(cx);
    let mut bg = p.accent_fg;
    bg.a = 0.14;
    div()
        .flex_none()
        .px(px(5.))
        .h(px(17.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .bg(bg)
        .text_color(p.accent_fg)
        .text_size(px(10.5))
        .font_family(mono_font(cx))
        .child(text.into())
}

/// Toggle switch.
pub fn switch(id: impl Into<ElementId>, on: bool, cx: &App) -> Stateful<Div> {
    let p = palette(cx);
    div()
        .id(id.into())
        .w(px(30.))
        .h(px(18.))
        .flex_none()
        .rounded(px(9.))
        .p(px(2.))
        .flex()
        .when(on, |d| d.justify_end())
        .bg(if on { p.accent } else { p.panel_2 })
        .border_1()
        .border_color(if on { p.accent } else { p.line_strong })
        .hover(|s| {
            if on {
                s.bg(p.accent_hover).border_color(p.accent_hover)
            } else {
                s.border_color(p.fg_dim)
            }
        })
        .cursor_pointer()
        .child(
            div()
                .size(px(12.))
                .rounded(px(6.))
                .bg(if on { p.accent_fg } else { p.fg_dim }),
        )
}

/// Segmented control.
pub fn segmented<T: Clone + PartialEq + 'static>(
    id: &str,
    options: &[(T, &str)],
    current: &T,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static + Clone,
    cx: &App,
) -> Div {
    let p = palette(cx);
    let mut row = div()
        .flex()
        .h(px(CTRL_H))
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(RADIUS))
        .bg(p.bg)
        .border_1()
        .border_color(p.line);
    for (i, (value, label)) in options.iter().enumerate() {
        let active = value == current;
        let v = value.clone();
        let f = on_pick.clone();
        row = row.child(
            div()
                .id(SharedString::from(format!("{id}-{i}")))
                .px(px(9.))
                .flex()
                .items_center()
                .rounded(px(3.5))
                .text_size(px(12.))
                .cursor_pointer()
                .text_color(if active { p.fg } else { p.fg_dim })
                .when(active, |d| d.bg(p.panel_2))
                .hover(|s| s.text_color(p.fg))
                .on_click(move |_: &ClickEvent, w, cx| f(v.clone(), w, cx))
                .child(label.to_string()),
        );
    }
    row
}

/// The dimmed backdrop + centred card used by every modal.
pub fn modal_card(width: f32, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .rounded(px(12.))
        .border_1()
        .border_color(p.line_strong)
        .bg(p.panel)
        .shadow(vec![
            gpui::BoxShadow {
                color: p.shadow,
                offset: gpui::point(px(0.), px(16.)),
                blur_radius: px(40.),
                spread_radius: px(0.),
            },
            gpui::BoxShadow {
                color: p.shadow.opacity(0.5),
                offset: gpui::point(px(0.), px(2.)),
                blur_radius: px(6.),
                spread_radius: px(0.),
            },
        ])
        .overflow_hidden()
}

/// A floating panel (Orbit's library sheet): rounded, raised, on the
/// panel colour.
pub fn panel_card(cx: &App) -> Div {
    let p = palette(cx);
    div()
        .flex()
        .flex_col()
        .rounded(px(12.))
        .bg(p.panel)
        .border_1()
        .border_color(p.line_strong)
        .shadow(vec![
            gpui::BoxShadow {
                color: p.shadow,
                offset: gpui::point(px(0.), px(18.)),
                blur_radius: px(44.),
                spread_radius: px(0.),
            },
            gpui::BoxShadow {
                color: p.shadow.opacity(0.5),
                offset: gpui::point(px(0.), px(2.)),
                blur_radius: px(6.),
                spread_radius: px(0.),
            },
        ])
        .overflow_hidden()
}

/// A section label in a panel list: name, count and a chevron on the right
/// (Orbit's library folders). The caller adds the click.
pub fn panel_section(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    count: Option<usize>,
    collapsed: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    div()
        .id(id.into())
        .mt(px(8.))
        .px(px(6.))
        .h(px(24.))
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_color(p.fg_faint)
        .hover(|s| s.text_color(p.fg_muted))
        .child(div().flex_1().text_size(px(11.5)).child(label.into()))
        .when_some(count, |d, n| {
            d.child(
                div()
                    .text_size(px(10.5))
                    .font_family(mono_font(cx))
                    .child(n.to_string()),
            )
        })
        .child(icon(
            if collapsed {
                Icon::ChevronRight
            } else {
                Icon::ChevronDown
            },
            12.,
            p.fg_faint,
        ))
}

pub fn status_dot(color: Hsla) -> Div {
    div().size(px(7.)).flex_none().rounded(px(3.5)).bg(color)
}

pub fn protocol_badge(label: &str, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .flex_none()
        .px(px(4.))
        .h(px(15.))
        .flex()
        .items_center()
        .rounded(px(3.))
        .border_1()
        .border_color(p.line_strong)
        .text_size(px(9.5))
        .font_family(mono_font(cx))
        .text_color(p.fg_dim)
        .child(label.to_uppercase())
}
