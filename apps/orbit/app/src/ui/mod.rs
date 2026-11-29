//! Orbit's interface primitives live in `univrs-ui`, the kit shared with
//! Moon and Reach. This module installs Orbit as their host and re-exports them
//! so the rest of the app keeps writing `crate::ui::…`.

pub use univrs_ui::*;

use crate::state::AppState;
use gpui::{App, SharedString};

/// Install Orbit as the shared interface's host: palette, fonts and
/// shortcuts read straight from `AppState`, so nothing has to be kept in
/// sync (the theme morph changes the palette every frame).
pub fn install_host(cx: &mut App) {
    univrs_ui::install(
        cx,
        UiHost {
            palette: |cx| cx.global::<AppState>().palette.clone(),
            ui_font: |cx| font(cx, |a| &a.ui_font),
            mono_font: |cx| font(cx, |a| &a.terminal_font),
            display_font: |cx| font(cx, |a| &a.display_font),
            shortcut: |cx, binding| {
                let overrides = &cx.global::<AppState>().settings.keybindings;
                crate::actions::shortcut_for(binding, overrides)
            },
            still: crate::terminal::fx::still,
        },
    );
}

fn font(cx: &App, pick: fn(&univrs_core::settings::Appearance) -> &String) -> SharedString {
    pick(&cx.global::<AppState>().settings.appearance)
        .clone()
        .into()
}
