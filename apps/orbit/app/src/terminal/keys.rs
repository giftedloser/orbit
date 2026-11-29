//! Keystroke → bytes for the PTY (xterm conventions).
//!
//! Plain printable text is NOT handled here: it arrives through the platform
//! input handler so IME, dead keys and emoji pickers all work.

use gpui::Keystroke;
use orbit_vt::Mode;
use std::borrow::Cow;

fn modifier_code(k: &Keystroke) -> u8 {
    1 + (k.modifiers.shift as u8)
        + ((k.modifiers.alt as u8) << 1)
        + ((k.modifiers.control as u8) << 2)
}

pub fn to_esc(k: &Keystroke, mode: Mode, option_as_meta: bool) -> Option<Cow<'static, [u8]>> {
    let m = &k.modifiers;
    let app_cursor = mode.contains(Mode::APP_CURSOR);
    let any_mod = m.shift || m.alt || m.control;
    let key = k.key.as_str();

    // macOS editing conventions with ⌘.
    if m.platform && !m.control && !m.alt {
        let seq: &'static [u8] = match key {
            "left" => b"\x01",      // beginning of line
            "right" => b"\x05",     // end of line
            "backspace" => b"\x15", // kill to start of line
            "up" | "down" => return None,
            _ => return None,
        };
        return Some(Cow::Borrowed(seq));
    }
    if m.platform {
        return None;
    }

    if mode.contains(Mode::DISAMBIGUATE_ESC_CODES) {
        if let Some(bytes) = kitty(k, option_as_meta) {
            return Some(Cow::Owned(bytes));
        }
    }

    let csi_mod = |final_byte: char, app: bool| -> Cow<'static, [u8]> {
        if any_mod {
            Cow::Owned(format!("\x1b[1;{}{}", modifier_code(k), final_byte).into_bytes())
        } else if app {
            Cow::Owned(format!("\x1bO{final_byte}").into_bytes())
        } else {
            Cow::Owned(format!("\x1b[{final_byte}").into_bytes())
        }
    };
    let tilde = |n: u8| -> Cow<'static, [u8]> {
        if any_mod {
            Cow::Owned(format!("\x1b[{n};{}~", modifier_code(k)).into_bytes())
        } else {
            Cow::Owned(format!("\x1b[{n}~").into_bytes())
        }
    };

    let out: Cow<'static, [u8]> = match key {
        "enter" => {
            if m.alt {
                Cow::Borrowed(b"\x1b\r")
            } else if m.shift && !m.control {
                // Shift+Enter: newline without submit in many TUIs (Claude Code, etc.)
                Cow::Borrowed(b"\x1b\r")
            } else {
                Cow::Borrowed(b"\r")
            }
        }
        "tab" => {
            if m.shift {
                Cow::Borrowed(b"\x1b[Z")
            } else {
                Cow::Borrowed(b"\t")
            }
        }
        "escape" => Cow::Borrowed(b"\x1b"),
        "backspace" => {
            if m.control {
                Cow::Borrowed(b"\x08")
            } else if m.alt {
                Cow::Borrowed(b"\x1b\x7f")
            } else {
                Cow::Borrowed(b"\x7f")
            }
        }
        "space" if m.control => Cow::Borrowed(b"\x00"),
        "up" => csi_mod('A', app_cursor),
        "down" => csi_mod('B', app_cursor),
        "right" if m.alt && !m.shift && !m.control && option_as_meta => Cow::Borrowed(b"\x1bf"),
        "left" if m.alt && !m.shift && !m.control && option_as_meta => Cow::Borrowed(b"\x1bb"),
        "right" => csi_mod('C', app_cursor),
        "left" => csi_mod('D', app_cursor),
        "home" => csi_mod('H', app_cursor),
        "end" => csi_mod('F', app_cursor),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "f1" => csi_mod('P', true),
        "f2" => csi_mod('Q', true),
        "f3" => csi_mod('R', true),
        "f4" => csi_mod('S', true),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        _ => {
            // Ctrl + key → control character.
            if m.control && !m.alt {
                let c = key.chars().next()?;
                if key.chars().count() != 1 {
                    return None;
                }
                let b = match c {
                    'a'..='z' => c as u8 - b'a' + 1,
                    '@' | '2' => 0,
                    '[' | '3' => 0x1b,
                    '\\' | '4' => 0x1c,
                    ']' | '5' => 0x1d,
                    '^' | '6' => 0x1e,
                    '_' | '-' | '/' | '7' => 0x1f,
                    '8' => 0x7f,
                    _ => return None,
                };
                return Some(Cow::Owned(vec![b]));
            }
            if m.control && m.alt {
                let c = key.chars().next()?;
                if key.chars().count() == 1 && c.is_ascii_lowercase() {
                    return Some(Cow::Owned(vec![0x1b, c as u8 - b'a' + 1]));
                }
                return None;
            }
            // Option as Meta: ESC prefix + the base key.
            if m.alt && option_as_meta {
                let base = if key == "space" { " " } else { key };
                if base.chars().count() == 1 {
                    let s = if m.shift {
                        base.to_uppercase()
                    } else {
                        base.to_string()
                    };
                    return Some(Cow::Owned(format!("\x1b{s}").into_bytes()));
                }
            }
            return None;
        }
    };
    Some(out)
}

/// The kitty keyboard protocol's "disambiguate escape codes" level: keys
/// that the old encoding cannot tell apart (Esc from the start of a
/// sequence, Ctrl+I from Tab, Ctrl+M from Enter, Ctrl+Shift+letter from
/// Ctrl+letter) are sent as `CSI code ; modifiers u`.
///
/// Returns `None` for everything the old encoding already says clearly:
/// plain text, and the arrow and function keys, whose `CSI 1 ; modifiers A`
/// forms the protocol keeps.
fn kitty(k: &Keystroke, option_as_meta: bool) -> Option<Vec<u8>> {
    let m = &k.modifiers;
    // Option is a modifier only when it isn't being used to type symbols.
    let alt = m.alt && option_as_meta;
    let modifiers = 1 + (m.shift as u8) + ((alt as u8) << 1) + ((m.control as u8) << 2);
    let encode = |code: u32| {
        if modifiers == 1 {
            format!("\x1b[{code}u").into_bytes()
        } else {
            format!("\x1b[{code};{modifiers}u").into_bytes()
        }
    };
    match k.key.as_str() {
        "escape" => Some(encode(27)),
        // Unmodified, these three stay as they always were.
        "enter" if modifiers > 1 => Some(encode(13)),
        "tab" if modifiers > 1 => Some(encode(9)),
        "backspace" if modifiers > 1 => Some(encode(127)),
        "space" if m.control || alt => Some(encode(32)),
        key if m.control || alt => {
            let mut chars = key.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                // A named key: the old encoding handles it.
                return None;
            }
            // The key's own code is its unshifted, lowercase character.
            let code = c.to_lowercase().next().unwrap_or(c) as u32;
            Some(encode(code))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ks(s: &str) -> Keystroke {
        Keystroke::parse(s).unwrap()
    }

    #[test]
    fn kitty_disambiguates_what_the_old_encoding_cannot() {
        let on = Mode::DISAMBIGUATE_ESC_CODES;
        let send = |s: &str| to_esc(&ks(s), on, true).map(|b| b.into_owned());
        let text = |s: &str| send(s).map(|b| String::from_utf8(b).unwrap());
        // Esc is no longer the first byte of every other sequence.
        assert_eq!(text("escape").as_deref(), Some("\x1b[27u"));
        // Ctrl+I is not Tab, Ctrl+M is not Enter.
        assert_eq!(text("ctrl-i").as_deref(), Some("\x1b[105;5u"));
        assert_eq!(text("ctrl-m").as_deref(), Some("\x1b[109;5u"));
        assert_eq!(text("ctrl-c").as_deref(), Some("\x1b[99;5u"));
        // Shift is visible alongside Ctrl, and Alt alongside both.
        assert_eq!(text("ctrl-shift-p").as_deref(), Some("\x1b[112;6u"));
        assert_eq!(text("alt-b").as_deref(), Some("\x1b[98;3u"));
        assert_eq!(text("ctrl-alt-x").as_deref(), Some("\x1b[120;7u"));
        // Enter, Tab and Backspace only change when modified.
        assert_eq!(text("enter").as_deref(), Some("\r"));
        assert_eq!(text("shift-enter").as_deref(), Some("\x1b[13;2u"));
        assert_eq!(text("ctrl-enter").as_deref(), Some("\x1b[13;5u"));
        assert_eq!(text("tab").as_deref(), Some("\t"));
        assert_eq!(text("shift-tab").as_deref(), Some("\x1b[9;2u"));
        assert_eq!(text("ctrl-backspace").as_deref(), Some("\x1b[127;5u"));
        assert_eq!(text("ctrl-space").as_deref(), Some("\x1b[32;5u"));
        // Arrows and function keys keep their old, already clear forms.
        assert_eq!(text("up").as_deref(), Some("\x1b[A"));
        assert_eq!(text("ctrl-up").as_deref(), Some("\x1b[1;5A"));
        assert_eq!(text("f5").as_deref(), Some("\x1b[15~"));
        // Plain text still arrives as text, through the input handler.
        assert!(send("a").is_none());
    }

    #[test]
    fn without_the_protocol_nothing_changes() {
        let send = |s: &str| to_esc(&ks(s), Mode::empty(), true).map(|b| b.into_owned());
        assert_eq!(send("escape").unwrap(), b"\x1b");
        assert_eq!(send("ctrl-i").unwrap(), b"\t");
        assert_eq!(send("shift-tab").unwrap(), b"\x1b[Z");
    }
    #[test]
    fn arrows_respect_app_cursor() {
        let normal = Mode::empty();
        assert_eq!(&*to_esc(&ks("up"), normal, true).unwrap(), b"\x1b[A");
        assert_eq!(
            &*to_esc(&ks("up"), Mode::APP_CURSOR, true).unwrap(),
            b"\x1bOA"
        );
        assert_eq!(
            &*to_esc(&ks("ctrl-up"), normal, true).unwrap(),
            b"\x1b[1;5A"
        );
    }
    #[test]
    fn control_chars() {
        assert_eq!(
            &*to_esc(&ks("ctrl-c"), Mode::empty(), true).unwrap(),
            b"\x03"
        );
        assert_eq!(
            &*to_esc(&ks("alt-b"), Mode::empty(), true).unwrap(),
            b"\x1bb"
        );
        assert!(to_esc(&ks("a"), Mode::empty(), true).is_none());
    }
}
