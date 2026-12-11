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
