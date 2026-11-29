//! How the shared interface reaches the app it is drawn in.
//!
//! `univrs-ui` never names an app's state. Each app installs one `UiHost`
//! at startup: plain functions that read the app's own state. Reading
//! through functions (rather than a copy kept in sync) means an app can
//! change its palette every frame, as Orbit's theme morph does, and every
//! shared control follows with no extra bookkeeping.

use crate::theme::Palette;
use gpui::{App, Global, SharedString};
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub struct UiHost {
    /// The palette to paint with right now.
    pub palette: fn(&App) -> Palette,
    /// The interface face.
    pub ui_font: fn(&App) -> SharedString,
    /// The monospace face (code, keys, aligned numbers).
    pub mono_font: fn(&App) -> SharedString,
    /// The display face (large titles).
    pub display_font: fn(&App) -> SharedString,
    /// The shortcut text for a named binding ("Ctrl+Shift+P"), honouring
    /// the user's overrides; None when unbound.
    pub shortcut: fn(&App, &str) -> Option<String>,
    /// A still run (snapshots, recordings): draw end states, never animate.
    pub still: fn() -> bool,
}

impl Global for UiHost {}

static STILL: OnceLock<fn() -> bool> = OnceLock::new();

/// Install the host. Call once, before the first window opens.
pub fn install(cx: &mut App, host: UiHost) {
    let _ = STILL.set(host.still);
    cx.set_global(host);
}

pub(crate) fn host(cx: &App) -> &UiHost {
    cx.global::<UiHost>()
}

/// Whether this is a still run. False until a host is installed.
pub fn still() -> bool {
    STILL.get().is_some_and(|f| f())
}

/// The shortcut text for a named binding.
pub fn shortcut(cx: &App, binding: &str) -> Option<String> {
    (host(cx).shortcut)(cx, binding)
}
