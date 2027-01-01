//! Window chrome shared by the family: the Windows/Linux caption buttons.

use crate::{icon, palette, Icon};
use gpui::{div, prelude::*, px, App, Window};

/// The width the three caption buttons take.
pub const CAPTION_W: f32 = 138.0;

/// Minimize, maximize/restore and close, 46px wide each, full bar height.
pub fn caption_buttons(window: &Window, cx: &App) -> impl IntoElement {
    caption_buttons_with_close(window, cx, |w, _| w.remove_window())
}

/// Maximize the window, or restore it if it is maximized. GPUI's zoom only
/// ever maximizes on Windows, so restoring goes to Windows directly.
pub fn toggle_maximize(window: &mut Window) {
    #[cfg(windows)]
    if window.is_maximized() {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_RESTORE};
        if let Ok(handle) = HasWindowHandle::window_handle(&*window) {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                // SAFETY: the handle is this live window's own HWND.
                unsafe { ShowWindowAsync(h.hwnd.get() as _, SW_RESTORE) };
                return;
            }
        }
    }
    window.zoom_window();
}

/// Supply the close action for an app that needs to finish work first.
pub fn caption_buttons_with_close(
    window: &Window,
    cx: &App,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let p = palette(cx);
    let maximized = window.is_maximized();
    let btn = |id: &'static str, i: Icon, danger: bool| {
        div()
            .id(id)
            .occlude()
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| {
                if danger {
                    s.bg(gpui::rgb(0xc42b1c))
                } else {
                    s.bg(p.hover)
                }
            })
            .child(icon(i, 14., p.fg_muted))
    };
    let max_icon = if maximized {
        Icon::WinRestore
    } else {
        Icon::WinMaximize
    };
    // Ordinary buttons, not Windows caption areas: handing them to Windows makes
    // it paint its own caption buttons over these. Place them beside the title
    // bar's drag area, not on it, so a click is never taken for a drag.
    div()
        .h_full()
        .flex()
        .flex_none()
        .child(btn("win-min", Icon::WinMinimize, false).on_click(|_, w, _| w.minimize_window()))
        .child(btn("win-max", max_icon, false).on_click(|_, w, _| toggle_maximize(w)))
        .child(btn("win-close", Icon::WinClose, true).on_click(move |_, w, cx| close(w, cx)))
}

/// Tabs in a title strip are at least this wide.
pub const TAB_MIN_W: f32 = 96.;
/// And at most this wide.
pub const TAB_MAX_W: f32 = 200.;
/// The space between them.
pub const TAB_GAP: f32 = 4.;

/// A title-strip tab: the caller adds its icon, its title and
/// [`tab_close`]. The chosen tab is tinted with the accent.
pub fn tab(id: impl Into<gpui::ElementId>, active: bool, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = palette(cx);
    div()
        .id(id)
        .occlude()
        .group("tab")
        .relative()
        .h(px(24.))
        .min_w(px(TAB_MIN_W))
        .max_w(px(TAB_MAX_W))
        .flex_shrink()
        .pl(px(9.))
        .pr(px(5.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(7.))
        .border_1()
        .text_size(px(12.))
        .cursor_pointer()
        .when(active, |d| {
            d.bg(p.accent.opacity(0.105))
                .border_color(p.accent.opacity(0.34))
                .text_color(p.fg)
                .shadow(vec![gpui::BoxShadow {
                    color: p.shadow.opacity(0.45),
                    offset: gpui::point(px(0.), px(1.)),
                    blur_radius: px(4.),
                    spread_radius: px(0.),
                }])
        })
        .when(!active, |d| {
            d.border_color(gpui::transparent_black())
                .text_color(p.fg_dim)
                .hover(|s| s.bg(p.hover).text_color(p.fg_muted))
        })
}

/// A tab's icon: the accent on the chosen tab.
pub fn tab_icon(i: Icon, active: bool, cx: &App) -> gpui::Svg {
    let p = palette(cx);
    icon(i, 12., if active { p.accent } else { p.fg_faint })
}

/// A tab's close button. It shows on the chosen tab and on hover; an
/// unsaved tab shows a dot in its place until hovered.
pub fn tab_close(
    id: impl Into<gpui::ElementId>,
    active: bool,
    dirty: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = palette(cx);
    div()
        .id(id)
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .hover(|s| s.bg(p.hover))
        .relative()
        .child(
            div()
                .when(dirty || !active, |d| {
                    d.invisible().group_hover("tab", |s| s.visible())
                })
                .child(icon(Icon::Close, 11., p.fg_dim)),
        )
        .when(dirty, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .group_hover("tab", |s| s.invisible())
                    .child(crate::status_dot(p.warn)),
            )
        })
}

/// The small square button beside the tabs: new tab, every tab.
pub fn strip_button(
    id: impl Into<gpui::ElementId>,
    i: Icon,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = palette(cx);
    div()
        .id(id)
        .occlude()
        .size(px(22.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|s| s.bg(p.hover))
        .child(icon(i, 14., p.fg_dim))
}

/// The hairline between groups of title-bar buttons.
pub fn strip_divider(cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .w(px(1.))
        .h(px(14.))
        .mx(px(6.))
        .bg(palette(cx).line_strong)
}

/// The space around the cards and between them, and their corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spacing {
    /// Around and between the cards; 0 is flush.
    pub gap: f32,
    /// Under the title bar.
    pub top: f32,
    pub radius: f32,
}

impl Spacing {
    pub fn of(gap: f32) -> Spacing {
        let gap = if gap < 0.5 { 0. } else { gap };
        Spacing {
            gap,
            top: gap.min(2.),
            // Grows with the space, so nothing jumps on the way to flush.
            radius: 10. * (gap / 6.).min(1.),
        }
    }

    /// The card spacing stepper's value.
    pub fn label(gap: f32) -> String {
        if gap < 0.5 {
            "Flush".into()
        } else {
            format!("{gap:.0}px")
        }
    }
}

/// Keep neighbours within reach when the strip also needs the overview button.
pub fn visible_tabs(
    total: usize,
    active: usize,
    space: f32,
    min_width: f32,
    gap: f32,
) -> std::ops::Range<usize> {
    let pitch = min_width + gap;
    if total <= 1 || total as f32 * pitch - gap <= space {
        return 0..total;
    }
    let count = (((space - 26. + gap) / pitch).floor() as usize).clamp(1, total);
    let first = active.saturating_sub(count / 2).min(total - count);
    first..first + count
}

#[test]
fn spacing_rounds_up_to_ten_and_goes_flush() {
    assert_eq!(Spacing::of(0.).radius, 0.);
    assert_eq!(Spacing::of(0.4).gap, 0.);
    assert_eq!(Spacing::of(3.).radius, 5.);
    assert_eq!(
        Spacing::of(6.),
        Spacing {
            gap: 6.,
            top: 2.,
            radius: 10.
        }
    );
    assert_eq!(Spacing::of(16.).radius, 10.);
    assert_eq!(Spacing::label(0.), "Flush");
    assert_eq!(Spacing::label(8.), "8px");
}

#[test]
fn overflow_keeps_active_and_neighbours() {
    let visible_tabs = |n, a, w| visible_tabs(n, a, w, 100., 4.);
    assert_eq!(visible_tabs(0, 0, 12.), 0..0);
    assert_eq!(visible_tabs(5, 4, 516.), 0..5);
    assert_eq!(visible_tabs(9, 4, 540.), 2..6);
    for w in [-1., 1., 190., 400., 650., 1200.] {
        for active in 0..12 {
            let shown = visible_tabs(12, active, w);
            assert!(shown.contains(&active) && shown.end <= 12);
            if w >= 250. {
                assert!(shown.len() >= 2);
            }
        }
    }
}
