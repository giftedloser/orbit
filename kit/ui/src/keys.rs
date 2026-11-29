//! Key bindings shared by the family: each app lists its bindings as
//! (settings name, action, macOS keys, Windows/Linux keys, context), users
//! override any of them by name in `settings.toml`, and the same table
//! answers "what's the shortcut for this?" for menus and tooltips.

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate};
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
                    ("cmd", true) => "⌘",
                    ("ctrl", true) => "⌃",
                    ("alt", true) => "⌥",
                    ("shift", true) => "⇧",
                    ("ctrl", false) => "Ctrl+",
                    ("alt", false) => "Alt+",
                    ("shift", false) => "Shift+",
                    ("cmd", false) => "Win+",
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
