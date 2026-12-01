// Hide the console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod assets;
mod dropdown;
mod git;
mod herdr;
mod notify;
mod secrets;
#[cfg(target_os = "macos")]
mod snapshot;
mod state;
mod studio;
mod terminal;
mod ui;
mod workspace;

use actions::*;
use gpui::{
    point, px, size, App, AppContext, Application, Bounds, Menu, MenuItem, SystemMenuType,
    TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowId,
    WindowOptions,
};
use state::AppState;
use std::{
    borrow::Cow,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};
use workspace::{
    saved::{SavedSession, SavedWindow},
    Workspace,
};

pub fn background_appearance(cx: &App) -> WindowBackgroundAppearance {
    let a = &cx.global::<AppState>().settings.appearance;
    if a.background_opacity >= 0.999 {
        WindowBackgroundAppearance::Opaque
    } else if a.background_blur {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Transparent
    }
}

fn window_options(cx: &mut App) -> WindowOptions {
    window_options_for(cx, None)
}

fn window_options_for(cx: &mut App, saved: Option<&SavedWindow>) -> WindowOptions {
    // ORBIT_WINDOW_SIZE=1440x810 (dev: demo recordings).
    let centered = std::env::var("ORBIT_WINDOW_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .map(|(w, h)| Bounds::centered(None, size(px(w), px(h)), cx))
        .unwrap_or_else(|| univrs_ui::window::default_bounds(cx));
    // Saved bounds, if they still land on a connected display and don't fill
    // it: a window saved at full-screen size (older versions saved the
    // maximized size) restores to the default size instead.
    let bounds = saved
        .and_then(|s| s.bounds)
        .map(|[x, y, w, h]| {
            Bounds::new(point(px(x), px(y)), size(px(w.max(420.)), px(h.max(260.))))
        })
        .filter(|b| {
            cx.displays().iter().any(|d| {
                let db = d.bounds();
                db.contains(&(b.origin + point(px(40.), px(20.))))
                    && !(b.size.width >= db.size.width * 0.97
                        && b.size.height >= db.size.height * 0.9)
            })
        })
        .unwrap_or(centered);
    let window_bounds = if saved.is_some_and(|s| s.maximized) {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    };
    WindowOptions {
        window_bounds: Some(window_bounds),
        titlebar: Some(TitlebarOptions {
            title: Some("Orbit".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.), px(10.))),
        }),
        window_min_size: Some(size(px(420.), px(260.))),
        window_background: background_appearance(cx),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("dev.loserlabs.Orbit".into()),
        focus: true,
        show: true,
        ..Default::default()
    }
}

fn open_window(cx: &mut App) {
    open_window_for(cx, None);
}

fn open_window_for(cx: &mut App, saved: Option<SavedWindow>) {
    let options = window_options_for(cx, saved.as_ref());
    if let Err(e) = cx.open_window(options, move |window, cx| {
        let workspace = cx.new(|cx| Workspace::new_with(saved.as_ref(), window, cx));
        let weak = workspace.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            if let Some(workspace) = weak.upgrade() {
                workspace.update(cx, |ws, cx| save_session_before_close(ws, window, cx));
            }
            true
        });
        workspace
    }) {
        eprintln!("orbit: failed to open window: {e}");
    }
}

/// Session saving is off for snapshot runs unless explicitly tested.
fn session_enabled(cx: &App) -> bool {
    cx.global::<AppState>().settings.terminal.restore_session
        && ((std::env::var_os("ORBIT_SNAPSHOT").is_none()
            && std::env::var_os("ORBIT_RECORD").is_none())
            || std::env::var_os("ORBIT_SESSION_TEST").is_some())
}

fn gather_session(cx: &mut App, closing: Option<WindowId>) -> SavedSession {
    let mut windows = Vec::new();
    for h in cx
        .windows()
        .into_iter()
        .filter(|h| Some(h.window_id()) != closing)
    {
        if let Some(w) = h.downcast::<Workspace>() {
            if let Ok(Some(s)) = w.update(cx, |ws, window, cx| {
                (!ws.dropdown).then(|| ws.snapshot(window, cx))
            }) {
                if !s.tabs.is_empty() {
                    windows.push(s);
                }
            }
        }
    }
    SavedSession {
        version: 1,
        windows,
    }
}

/// Closing one window keeps the survivors. Closing the last window keeps
/// its tabs, unless the user explicitly closed its final tab.
fn save_session_before_close(ws: &Workspace, window: &gpui::Window, cx: &mut App) {
    if ws.dropdown || !session_enabled(cx) {
        return;
    }
    let mut session = gather_session(cx, Some(window.window_handle().window_id()));
    if session.windows.is_empty() && !ws.tabs.is_empty() {
        session.windows.push(ws.snapshot(window, cx));
    }
    save_session_now(&session);
}

fn save_session_now(session: &SavedSession) {
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Ok(json) = serde_json::to_string(session) {
        write_session(seq, json);
    }
}

/// Numbers snapshots as they're taken, so a slow save can't replace a newer one.
static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);
static SESSION_SAVED: Mutex<(u64, String)> = Mutex::new((0, String::new()));

fn write_session(seq: u64, json: String) {
    let Ok(mut saved) = SESSION_SAVED.lock() else {
        return;
    };
    if seq < saved.0 {
        return;
    }
    saved.0 = seq;
    if json == saved.1 {
        return;
    }
    // Recent scrollback from every pane: readable only by you.
    if let Err(e) = univrs_core::paths::write_private(&workspace::saved::path(), &json) {
        log::warn!("saving session: {e}");
    } else {
        saved.1 = json;
    }
}

/// Save every 15 s when something changed, and on quit.
fn start_session_saver(cx: &mut App) {
    cx.on_app_quit(|cx| {
        if session_enabled(cx) {
            let session = gather_session(cx, None);
            // A window close already saved before the last window was removed.
            if !session.windows.is_empty() {
                save_session_now(&session);
            }
        }
        async {}
    })
    .detach();
    cx.spawn(async move |cx| loop {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(15))
            .await;
        let Ok(session) = cx.update(|cx| session_enabled(cx).then(|| gather_session(cx, None)))
        else {
            break;
        };
        let Some(session) = session.filter(|s| !s.windows.is_empty()) else {
            continue;
        };
        let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
        cx.background_executor()
            .spawn(async move {
                if let Ok(json) = serde_json::to_string(&session) {
                    write_session(seq, json);
                }
            })
            .await;
    })
    .detach();
}

/// Windows splits `"C:\"` (Explorer's `%V` on a drive) into `C:"`.
fn clean_arg(a: &str) -> String {
    let a = a.trim_end_matches('"');
    if a.len() == 2 && a.ends_with(':') {
        format!("{a}\\")
    } else {
        a.to_string()
    }
}

/// Process start, for `ORBIT_TRACE_STARTUP=1`.
/// Where Orbit is in its life, shown beside its version.
pub const STAGE: &str = "alpha";

pub static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn main() {
    STARTED.get_or_init(std::time::Instant::now);
    let app = Application::new().with_assets(assets::Assets);
    // ssh:// and telnet:// links, folders and .command files opened with Orbit.
    let (url_tx, mut url_rx) = futures::channel::mpsc::unbounded::<Vec<String>>();
    // Folders passed on the command line (Explorer's "Open in Orbit",
    // `orbit .`) take the same path as files opened from Finder.
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| clean_arg(&a))
        .collect();
    if !args.is_empty() {
        let _ = url_tx.unbounded_send(args);
    }
    app.on_open_urls(move |urls| {
        let _ = url_tx.unbounded_send(urls);
    });
    app.on_reopen(|cx| {
        if cx.windows().is_empty() {
            open_window(cx);
        }
    });
    app.run(|cx: &mut App| {
        let trace = std::env::var_os("ORBIT_TRACE_STARTUP").is_some();
        let mark = |label: &str| {
            if trace {
                eprintln!(
                    "startup: {label} at {:.1} ms",
                    STARTED.get().unwrap().elapsed().as_secs_f64() * 1000.0
                );
            }
        };
        mark("app running");
        let fonts: Vec<Cow<'static, [u8]>> =
            assets::FONTS.iter().map(|f| Cow::Borrowed(*f)).collect();
        if let Err(e) = cx.text_system().add_fonts(fonts) {
            eprintln!("orbit: failed to load bundled fonts: {e}");
        }

        mark("fonts registered");
        cx.set_global(AppState::load());
        ui::install_host(cx);
        studio::write(&cx.global::<AppState>().settings.studio);
        mark("state loaded");
        let overrides = cx.global::<AppState>().settings.keybindings.clone();
        bind_keys(cx, &overrides);
        mark("keys bound");

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &NewWindow, cx| open_window(cx));
        cx.on_action(|_: &About, cx| {
            // About lives in Settings; open a window if none exist.
            if cx.windows().is_empty() {
                open_window(cx);
            }
        });

        cx.set_menus(vec![
            Menu {
                name: "Orbit".into(),
                items: vec![
                    MenuItem::action("About Orbit", OpenSettings),
                    MenuItem::action("Take the Tour", StartTour),
                    MenuItem::separator(),
                    MenuItem::action("Settings…", OpenSettings),
                    MenuItem::action("Themes…", PickTheme),
                    MenuItem::separator(),
                    MenuItem::os_submenu("Services", SystemMenuType::Services),
                    MenuItem::separator(),
                    MenuItem::action("Quit Orbit", Quit),
                ],
            },
            Menu {
                name: "Shell".into(),
                items: vec![
                    MenuItem::action("New Tab", NewTab),
                    MenuItem::action("New Window", NewWindow),
                    MenuItem::separator(),
                    MenuItem::action("Split", Split),
                    MenuItem::action("Split Right", SplitRight),
                    MenuItem::action("Split Down", SplitDown),
                    MenuItem::separator(),
                    MenuItem::action("Connect to Host…", QuickConnect),
                    MenuItem::action("Rename Tab…", RenameTab),
                    MenuItem::separator(),
                    MenuItem::action("Close Pane", ClosePane),
                    MenuItem::action("Close Tab", CloseTab),
                ],
            },
            Menu {
                name: "Edit".into(),
                items: vec![
                    MenuItem::action("Copy", Copy),
                    MenuItem::action("Paste", Paste),
                    MenuItem::action("Select All", SelectAll),
                    MenuItem::separator(),
                    MenuItem::action("Find…", Find),
                    MenuItem::action("Find Next", FindNext),
                    MenuItem::action("Find Previous", FindPrevious),
                    MenuItem::separator(),
                    MenuItem::action("Clear Scrollback", ClearScrollback),
                ],
            },
            Menu {
                name: "View".into(),
                items: vec![
                    MenuItem::action("Command Palette", CommandPalette),
                    MenuItem::action("Scripts", ShowScripts),
                    MenuItem::action("Hosts", ShowHosts),
                    MenuItem::action("Toggle Sidebar", ToggleSidebar),
                    MenuItem::separator(),
                    MenuItem::action("Bigger", IncreaseFontSize),
                    MenuItem::action("Smaller", DecreaseFontSize),
                    MenuItem::action("Actual Size", ResetFontSize),
                    MenuItem::separator(),
                    MenuItem::action("Zoom Pane", ToggleZoomPane),
                    MenuItem::action("Broadcast Input", ToggleBroadcast),
                    MenuItem::action("Enter Full Screen", ToggleFullScreen),
                ],
            },
            Menu {
                name: "Window".into(),
                items: vec![
                    MenuItem::action("Minimize", Minimize),
                    MenuItem::separator(),
                    MenuItem::action("Next Tab", NextTab),
                    MenuItem::action("Previous Tab", PreviousTab),
                ],
            },
        ]);

        mark("menus set");
        let saved = session_enabled(cx)
            .then(workspace::saved::load)
            .flatten()
            .map(|s| s.windows)
            .unwrap_or_default();
        if saved.is_empty() {
            open_window(cx);
        } else {
            for w in saved {
                open_window_for(cx, Some(w));
            }
        }
        mark("windows created");
        start_session_saver(cx);
        dropdown::init(cx);
        mark("hotkey registered");
        herdr::init(cx);
        mark("window opened");
        cx.spawn(async move |cx| {
            use futures::StreamExt;
            while let Some(urls) = url_rx.next().await {
                let _ = cx.update(|cx| {
                    if cx.windows().is_empty() {
                        open_window(cx);
                    }
                    if let Some(w) = cx.windows().first().and_then(|w| w.downcast::<Workspace>()) {
                        let _ = w.update(cx, |ws, window, cx| {
                            for url in &urls {
                                ws.open_url(url, window, cx);
                            }
                            // Bring it forward once this update is over: on
                            // Windows, activating sends window messages straight
                            // back into the app, which mid-update froze Orbit when
                            // Explorer's "Open in Orbit" launched it.
                            window.defer(cx, |window, _| window.activate_window());
                        });
                    }
                });
            }
        })
        .detach();
        cx.activate(true);
        run_snapshot_demo(cx);
    });
}

/// Dev hook: `ORBIT_DEMO="split;type:ls -la\n;palette"` drives the UI,
/// `ORBIT_SNAPSHOT=/path.png` captures the window afterwards and quits.
fn run_snapshot_demo(cx: &mut App) {
    // A window behind another isn't drawn; scripts/bench needs it drawn.
    #[cfg(target_os = "macos")]
    if std::env::var_os("ORBIT_FLOAT").is_some() {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1200))
                .await;
            let _ = cx.update(|cx| {
                for w in cx.windows() {
                    let _ = w.update(cx, |_, window, _| snapshot::float_window(window));
                }
            });
        })
        .detach();
    }
    let snapshot = std::env::var("ORBIT_SNAPSHOT").ok();
    // ORBIT_RECORD=/path.mov records the window while the demo runs.
    let record = std::env::var("ORBIT_RECORD").ok();
    if snapshot.is_none() && record.is_none() {
        return;
    }
    let out = snapshot.unwrap_or_default();
    let demo = std::env::var("ORBIT_DEMO").unwrap_or_default();
    cx.spawn(async move |cx| {
        let ex = cx.background_executor().clone();
        let t = move |ms| ex.timer(std::time::Duration::from_millis(ms));
        t(1800).await;
        // Float the window for recordings and screenshots alike: GPUI stops
        // drawing a covered window, and a screenshot would show stale frames
        // (a split's new backdrop never arriving, say).
        #[cfg(target_os = "macos")]
        {
            let _ = cx.update(|cx| {
                for w in cx.windows() {
                    let _ = w.update(cx, |_, window, _| snapshot::float_window(window));
                }
            });
            t(400).await;
        }
        let rec_start = std::time::Instant::now();
        #[cfg(target_os = "macos")]
        let recorder = record
            .as_ref()
            .map(|r| snapshot::Recorder::start(r.into(), 30));
        #[cfg(not(target_os = "macos"))]
        let _ = &record;
        let step_on = |cx: &mut gpui::AsyncApp, step: String| {
            let _ = cx.update(|cx| {
                let target = cx
                    .active_window()
                    .or_else(|| cx.windows().first().copied())
                    .and_then(|w| w.downcast::<Workspace>());
                if let Some(w) = target {
                    let _ = w.update(cx, |ws, window, cx| ws.demo_step(&step, window, cx));
                }
            });
        };
        for step in demo
            .split("@@")
            .map(|s| s.trim_start())
            .filter(|s| !s.trim().is_empty())
        {
            let step = step.replace("\\n", "\n");
            if step == "dropdown!" {
                let _ = cx.update(dropdown::toggle);
                t(700).await;
                continue;
            }
            // Human-paced typing: `typeslow:text`, and `slow:<step>:text`
            // for growing queries (`slow:query:theme`, `slow:libq:deploy`).
            if let Some(text) = step.strip_prefix("typeslow:") {
                for (i, ch) in text.chars().enumerate() {
                    step_on(cx, format!("type:{ch}"));
                    let jitter = (i as u64 * 37 + 11) % 45;
                    t(match ch {
                        '\n' => 300,
                        ' ' => 70 + jitter,
                        _ => 32 + jitter,
                    })
                    .await;
                }
                continue;
            }
            if let Some(rest) = step.strip_prefix("slow:") {
                if let Some((kind, text)) = rest.split_once(':') {
                    let mut acc = String::new();
                    for ch in text.chars() {
                        acc.push(ch);
                        step_on(cx, format!("{kind}:{acc}"));
                        t(85).await;
                    }
                    t(250).await;
                }
                continue;
            }
            // `mark:label` logs the recording time, for captions.
            if let Some(label) = step.strip_prefix("mark:") {
                eprintln!("mark {:.3} {label}", rec_start.elapsed().as_secs_f64());
                continue;
            }
            step_on(cx, step.clone());
            if let Some(ms) = step.strip_prefix("wait:").and_then(|m| m.parse().ok()) {
                t(ms).await;
                continue;
            }
            t(if step.starts_with("type:") { 900 } else { 450 }).await;
        }
        t(300).await;
        #[cfg(target_os = "macos")]
        if let Some(rec) = recorder {
            let done = cx
                .background_executor()
                .spawn(async move { rec.finish() })
                .await;
            match done {
                Ok(n) => eprintln!("recorded {n} frames to {}", record.unwrap_or_default()),
                Err(e) => eprintln!("recording failed: {e}"),
            }
            let _ = cx.update(|cx| cx.quit());
            return;
        }
        // GPUI pauses drawing while a window is occluded; re-host the same
        // workspace in a fresh window so its first frame shows current state.
        let _ = cx.update(|cx| {
            let Some(old) = cx.windows().first().and_then(|w| w.downcast::<Workspace>()) else {
                return;
            };
            let Ok(ws) = old.update(cx, |_, _, cx| cx.entity()) else {
                return;
            };
            let _ = old.update(cx, |_, w, _| w.remove_window());
            let opts = window_options(cx);
            let _ = cx.open_window(opts, move |_, _| ws);
            cx.activate(true);
        });
        t(1500).await;
        #[cfg(not(target_os = "macos"))]
        let _ = &out;
        #[cfg(target_os = "macos")]
        match snapshot::capture_own_window(std::path::Path::new(&out)) {
            Ok(()) => eprintln!("snapshot: {out}"),
            Err(e) => eprintln!("snapshot failed: {e}"),
        }
        let _ = cx.update(|cx| cx.quit());
    })
    .detach();
}
