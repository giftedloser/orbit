//! Key bindings shared by the family: each app lists its bindings as
//! (settings name, action, macOS keys, Windows/Linux keys, context), users
//! override any of them by name in `settings.toml`, and the same table
//! answers "what's the shortcut for this?" for menus and tooltips.

use gpui::{
    Action, App, Context, KeyBinding, KeyBindingContextPredicate, Keystroke, Subscription, Window,
};
use std::{collections::BTreeMap, rc::Rc};

/// (name used in settings, action, mac default, windows/linux default, context)
pub type Binding = (
    &'static str,
    fn() -> Box<dyn Action>,
    &'static str,
    &'static str,
    Option<&'static str>,
);

/// Replace the app's key bindings with `defaults` plus `overrides`.
pub fn bind(cx: &mut App, defaults: &[Binding], overrides: &BTreeMap<String, String>) {
    cx.clear_key_bindings();
    let mac = cfg!(target_os = "macos");
    let mut bindings = Vec::new();
    for (name, make, m, w, ctx) in defaults {
        let keys = overrides
            .get(*name)
            .map(|s| s.as_str())
            .unwrap_or(if mac { m } else { w });
        for ks in keys.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let predicate = ctx
                .and_then(|c| KeyBindingContextPredicate::parse(c).ok())
                .map(Rc::new);
            match KeyBinding::load(
                ks,
                make(),
                predicate,
                false,
                None,
                &gpui::DummyKeyboardMapper,
            ) {
                Ok(b) => bindings.push(b),
                Err(e) => log::warn!("bad keybinding `{ks}` for {name}: {e}"),
            }
        }
    }
    cx.bind_keys(bindings);
}

/// Hear every key pressed in this window before its shortcuts do, so that a
/// settings page can record keys that already run something. `f` says
/// whether it used the key; a used key goes no further. It lasts as long as
/// the subscription.
pub fn intercept<V: 'static>(
    window: &Window,
    cx: &mut Context<V>,
    f: impl Fn(&mut V, &Keystroke, &mut Window, &mut Context<V>) -> bool + 'static,
) -> Subscription {
    let view = cx.entity().downgrade();
    let home = window.window_handle();
    cx.intercept_keystrokes(move |ev, window, cx| {
        if window.window_handle() != home {
            return;
        }
        let used = view.update(cx, |v, cx| f(v, &ev.keystroke, window, cx));
        if used.unwrap_or(false) {
            cx.stop_propagation();
        }
    })
}

/// Human label for a keystroke string ("cmd-shift-p" → "⌘⇧P").
pub fn pretty_keys(ks: &str) -> String {
    let mac = cfg!(target_os = "macos");
    ks.split(' ')
        .map(|chord| {
            let parts: Vec<&str> = chord.split('-').collect();
            let mut out = String::new();
            let (mods, key) = if chord.ends_with("--") {
                (&parts[..parts.len().saturating_sub(2)], "-")
            } else {
                (&parts[..parts.len() - 1], *parts.last().unwrap_or(&""))
            };
            for m in mods {
                let s = match (*m, mac) {
                    ("cmd" | "win" | "super", true) => "⌘",
                    ("ctrl", true) => "⌃",
                    ("alt", true) => "⌥",
                    ("shift", true) => "⇧",
                    ("ctrl", false) => "Ctrl+",
                    ("alt", false) => "Alt+",
                    ("shift", false) => "Shift+",
                    ("cmd" | "win" | "super", false) => "Win+",
                    _ => "",
                };
                out.push_str(s);
            }
            let k = match key {
                "enter" => "↵".to_string(),
                "escape" => "Esc".into(),
                "backspace" => "⌫".into(),
                "tab" => "Tab".into(),
                "left" => "←".into(),
                "right" => "→".into(),
                "up" => "↑".into(),
                "down" => "↓".into(),
                "pageup" => "PgUp".into(),
                "pagedown" => "PgDn".into(),
                "space" => "Space".into(),
                "home" => "Home".into(),
                "end" => "End".into(),
                k if k.len() == 1 => k.to_uppercase(),
                k => {
                    let mut c = k.chars();
                    c.next()
                        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                        .unwrap_or_default()
                }
            };
            out.push_str(&k);
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Shortcut label for a named binding, respecting overrides.
pub fn shortcut_for(
    defaults: &[Binding],
    name: &str,
    overrides: &BTreeMap<String, String>,
) -> Option<String> {
    let mac = cfg!(target_os = "macos");
    if let Some(o) = overrides.get(name) {
        return o
            .split(',')
            .next()
            .filter(|s| !s.trim().is_empty())
            .map(|s| pretty_keys(s.trim()));
    }
    defaults
        .iter()
        .find(|b| b.0 == name)
        .map(|b| pretty_keys(if mac { b.2 } else { b.3 }))
}

/// The keys every family app gives the same job, so a close, a save or a
/// new tab is the same press in each of them. Each app's key list
/// takes its keys from here rather than typing them again.
pub mod family {
    /// One job's keys: on macOS, on Windows and Linux, and in a terminal on
    /// Windows and Linux, where plain Ctrl belongs to the shell and the
    /// family adds Shift (as Windows Terminal does). Empty where a terminal
    /// has no such job.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Keys {
        pub mac: &'static str,
        pub win: &'static str,
        pub term: &'static str,
    }

    const fn keys(mac: &'static str, win: &'static str, term: &'static str) -> Keys {
        Keys { mac, win, term }
    }

    pub const NEW_TAB: Keys = keys("cmd-t", "ctrl-t", "ctrl-shift-t");
    pub const NEW_WINDOW: Keys = keys("cmd-shift-n", "ctrl-shift-n", "ctrl-shift-n");
    pub const SPLIT: Keys = keys("cmd-d", "ctrl-shift-d", "ctrl-shift-d");
    pub const SAVE: Keys = keys("cmd-s", "ctrl-s", "");
    pub const CLOSE_TAB: Keys = keys("cmd-w", "ctrl-w", "ctrl-shift-w");
    pub const COPY: Keys = keys("cmd-c", "ctrl-c", "ctrl-shift-c");
    pub const PASTE: Keys = keys("cmd-v", "ctrl-v", "ctrl-shift-v");
    pub const ZOOM_IN: Keys = keys("cmd-=", "ctrl-=", "ctrl-=");
    pub const ZOOM_OUT: Keys = keys("cmd--", "ctrl--", "ctrl--");
    pub const ZOOM_RESET: Keys = keys("cmd-0", "ctrl-0", "ctrl-0");
    pub const QUIT: Keys = keys("cmd-q", "ctrl-q", "ctrl-shift-q");

    pub const ALL: &[Keys] = &[
        NEW_TAB, NEW_WINDOW, SPLIT, SAVE, CLOSE_TAB, COPY, PASTE, ZOOM_IN, ZOOM_OUT, ZOOM_RESET,
        QUIT,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_keys_parse() {
        for k in family::ALL {
            for s in [k.mac, k.win, k.term].into_iter().filter(|s| !s.is_empty()) {
                assert!(gpui::Keystroke::parse(s).is_ok(), "{s}");
            }
        }
    }

    #[test]
    fn a_terminal_only_adds_shift() {
        for k in family::ALL.iter().filter(|k| !k.term.is_empty()) {
            let plain = k.term.replace("shift-", "");
            assert_eq!(plain, k.win.replace("shift-", ""), "{k:?}");
        }
    }
}
