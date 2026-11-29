//! The drop-down window: a global hotkey (default ⌃`) slides a terminal
//! down from the top of the screen over whatever app you're in, and the
//! same key puts it away again. Its shells keep running while hidden.

use crate::{state::AppState, workspace::Workspace};
use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use gpui::BorrowAppContext;
use gpui::{
    point, px, size, AnyWindowHandle, App, AppContext, Bounds, Global, TitlebarOptions,
    WindowBounds, WindowDecorations, WindowHandle, WindowOptions,
};

pub struct Dropdown {
    manager: Option<GlobalHotKeyManager>,
    registered: Option<(String, HotKey)>,
    /// The key last tried, registered or not. A key another app (or another
    /// Orbit) already holds is tried once, not on every state change: the
    /// problem it reports is itself a state change, which looped forever.
    tried: String,
    window: Option<WindowHandle<Workspace>>,
    visible: bool,
    /// The Orbit window that had focus before the drop-down appeared.
    return_to: Option<AnyWindowHandle>,
    /// Bumped on every show; restarts the slide-in animation.
    pub shown: u64,
}

impl Global for Dropdown {}

/// Parse `"ctrl-`"`, `"cmd-shift-t"`, `"alt-space"` into a hotkey.
pub fn parse(spec: &str) -> Option<HotKey> {
    let spec = spec.trim().to_lowercase();
    if spec.is_empty() {
        return None;
    }
    // The key is everything after the last modifier ("ctrl--" = ctrl + minus).
    let mut mods = Modifiers::empty();
    let mut rest = spec.as_str();
    while let Some((head, tail)) = rest.split_once('-') {
        if tail.is_empty() {
            break;
        }
        match head {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" | "opt" | "option" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "cmd" | "super" | "win" | "meta" => mods |= Modifiers::META,
            _ => break,
        }
        rest = tail;
    }
    let code = match rest {
        "`" | "backquote" => Code::Backquote,
        "space" => Code::Space,
        "enter" | "return" => Code::Enter,
        "tab" => Code::Tab,
        "escape" | "esc" => Code::Escape,
        "-" | "minus" => Code::Minus,
        "=" | "equal" => Code::Equal,
        "\\" | "backslash" => Code::Backslash,
        "/" | "slash" => Code::Slash,
        ";" | "semicolon" => Code::Semicolon,
        "'" | "quote" => Code::Quote,
        "," | "comma" => Code::Comma,
        "." | "period" => Code::Period,
        "[" => Code::BracketLeft,
        "]" => Code::BracketRight,
        k if k.len() == 1 => {
            let c = k.chars().next()?;
            match c {
                'a'..='z' => format!("Key{}", c.to_ascii_uppercase()).parse().ok()?,
                '0'..='9' => format!("Digit{c}").parse().ok()?,
                _ => return None,
            }
        }
        k if k.starts_with('f') && k[1..].parse::<u8>().is_ok_and(|n| (1..=20).contains(&n)) => {
            format!("F{}", &k[1..]).parse().ok()?
        }
        _ => return None,
    };
    Some(HotKey::new((!mods.is_empty()).then_some(mods), code))
}

pub fn init(cx: &mut App) {
    let manager = match GlobalHotKeyManager::new() {
        Ok(m) => Some(m),
        Err(e) => {
            log::warn!("global hotkeys unavailable: {e}");
            None
        }
    };
    cx.set_global(Dropdown {
        manager,
        registered: None,
        tried: String::new(),
        window: None,
        visible: false,
        return_to: None,
        shown: 0,
    });
    sync(cx);
    cx.observe_global::<AppState>(sync).detach();

    // Hotkey events arrive on the OS's thread; hop onto the UI thread.
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<u32>();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state() == HotKeyState::Pressed {
            let _ = tx.unbounded_send(e.id());
        }
    }));
    cx.spawn(async move |cx| {
        use futures::StreamExt;
        while let Some(id) = rx.next().await {
            let _ = cx.update(|cx| {
                let ours = cx
                    .global::<Dropdown>()
                    .registered
                    .as_ref()
                    .is_some_and(|(_, h)| h.id() == id);
                if ours {
                    toggle(cx);
                }
            });
        }
    })
    .detach();
}

/// Register / re-register the hotkey to match settings.
fn sync(cx: &mut App) {
    let s = cx.global::<AppState>().settings.dropdown.clone();
    let want = if s.enabled {
        s.hotkey.trim().to_string()
    } else {
        String::new()
    };
    let mut problem = None;
    cx.update_global::<Dropdown, _>(|d, _| {
        if d.tried == want {
            return;
        }
        d.tried = want.clone();
        let Some(m) = &d.manager else { return };
        if let Some((_, old)) = d.registered.take() {
            let _ = m.unregister(old);
        }
        if want.is_empty() {
            return;
        }
        match parse(&want) {
            Some(hk) => match m.register(hk) {
                Ok(()) => d.registered = Some((want.clone(), hk)),
                Err(e) => problem = Some(format!("Drop-down hotkey “{want}” is unavailable: {e}")),
            },
            None => {
                problem = Some(format!(
                    "Drop-down hotkey “{want}” isn't a key Orbit understands."
                ))
            }
        }
    });
    if let Some(p) = problem {
        eprintln!("orbit: {p}");
        cx.global_mut::<AppState>().problems.push(p);
    }
}

pub fn is_dropdown(handle: AnyWindowHandle, cx: &App) -> bool {
    cx.try_global::<Dropdown>()
        .and_then(|d| d.window)
        .is_some_and(|w| AnyWindowHandle::from(w) == handle)
}

pub fn toggle(cx: &mut App) {
    let (window, visible) = {
        let d = cx.global::<Dropdown>();
        (d.window, d.visible)
    };
    let Some(window) = window.filter(|w| w.update(cx, |_, _, _| ()).is_ok()) else {
        open(cx);
        return;
    };
    let focused = window
        .update(cx, |_, w, _| w.is_window_active())
        .unwrap_or(false);
    if visible && focused {
        hide(window, cx);
    } else {
        show(window, cx);
    }
}

fn remember_focus(cx: &mut App) {
    let prev = cx.active_window().filter(|w| !is_dropdown(*w, cx));
    cx.global_mut::<Dropdown>().return_to = prev;
}

fn open(cx: &mut App) {
    remember_focus(cx);
    let frac = cx.global::<AppState>().settings.dropdown.height;
    let Some(display) = cx.primary_display() else {
        return;
    };
    let screen = display.bounds();
    let h = (f32::from(screen.size.height) * frac).round();
    let bounds = Bounds::new(screen.origin, size(screen.size.width, px(h)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Orbit".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.), px(10.))),
        }),
        window_background: crate::background_appearance(cx),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("dev.loserlabs.Orbit".into()),
        focus: true,
        show: true,
        ..Default::default()
    };
    match cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let mut ws = Workspace::new_with(None, window, cx);
            ws.dropdown = true;
            ws
        })
    }) {
        Ok(handle) => {
            let d = cx.global_mut::<Dropdown>();
            d.window = Some(handle);
            d.visible = true;
            d.shown += 1;
            cx.activate(true);
        }
        Err(e) => log::warn!("drop-down window: {e}"),
    }
}

fn show(window: WindowHandle<Workspace>, cx: &mut App) {
    remember_focus(cx);
    {
        let d = cx.global_mut::<Dropdown>();
        d.visible = true;
        d.shown += 1;
    }
    cx.activate(true);
    let _ = window.update(cx, |ws, w, cx| {
        native::set_visible(w, true);
        w.activate_window();
        ws.focus_active_pane(w, cx);
        cx.notify();
    });
}

fn hide(window: WindowHandle<Workspace>, cx: &mut App) {
    let back = {
        let d = cx.global_mut::<Dropdown>();
        d.visible = false;
        d.return_to.take()
    };
    let _ = window.update(cx, |_, w, _| native::set_visible(w, false));
    match back.filter(|h| h.update(cx, |_, _, _| ()).is_ok()) {
        // Came from another Orbit window: go back to it.
        Some(h) => {
            let _ = h.update(cx, |_, w, _| w.activate_window());
        }
        // Came from another app: hand focus back to it.
        None => cx.hide(),
    }
}

mod native {
    use gpui::Window;

    #[cfg(target_os = "macos")]
    pub fn set_visible(window: &Window, visible: bool) {
        use objc2_app_kit::NSView;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(h) = handle.as_raw() else {
            return;
        };
        // SAFETY: GPUI hands out its live NSView; we're on the main thread.
        let view: &NSView = unsafe { h.ns_view.cast().as_ref() };
        let Some(w) = view.window() else { return };
        if visible {
            w.makeKeyAndOrderFront(None);
        } else {
            w.orderOut(None);
        }
    }

    #[cfg(windows)]
    pub fn set_visible(window: &Window, visible: bool) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetForegroundWindow, ShowWindow, SW_HIDE, SW_SHOW,
        };
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::Win32(h) = handle.as_raw() else {
            return;
        };
        let hwnd = h.hwnd.get() as windows_sys::Win32::Foundation::HWND;
        // SAFETY: a live top-level window owned by this process.
        unsafe {
            ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            if visible {
                SetForegroundWindow(hwnd);
            }
        }
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn set_visible(_: &Window, _: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hotkeys() {
        assert_eq!(
            parse("ctrl-`"),
            Some(HotKey::new(Some(Modifiers::CONTROL), Code::Backquote))
        );
        assert_eq!(
            parse("cmd-shift-t"),
            Some(HotKey::new(
                Some(Modifiers::META | Modifiers::SHIFT),
                Code::KeyT
            ))
        );
        assert_eq!(
            parse("alt-space"),
            Some(HotKey::new(Some(Modifiers::ALT), Code::Space))
        );
        assert_eq!(parse("f12"), Some(HotKey::new(None, Code::F12)));
        assert_eq!(
            parse("ctrl--"),
            Some(HotKey::new(Some(Modifiers::CONTROL), Code::Minus))
        );
        assert_eq!(parse("ctrl-nope"), None);
        assert_eq!(parse(""), None);
    }
}
