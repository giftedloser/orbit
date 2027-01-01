//! Global app state: settings, the active theme (as ready-to-paint colours),
//! the scripts library and saved hosts. Views read it through
//! `cx.global::<AppState>()`; any change calls `refresh_windows`.

use gpui::{App, Global, Window};
use std::time::{Duration, Instant, SystemTime};
use univrs_core::{
    hosts::{self, Host, HostBook},
    scripts::ScriptLibrary,
    settings::Settings,
    theme::{Theme, ThemeRegistry},
};
pub use univrs_ui::theme::{hsla, mix, Palette};

/// A theme change on its way: every colour eases from one palette to the
/// next, so the whole window (terminal text included) morphs in place.
struct Morph {
    from: Palette,
    to: Palette,
    start: Instant,
}

const MORPH: Duration = Duration::from_millis(240);

pub struct AppState {
    pub settings: Settings,
    pub themes: ThemeRegistry,
    pub theme: Theme,
    pub palette: Palette,
    pub scripts: ScriptLibrary,
    pub hosts: HostBook,
    pub ssh_hosts: Vec<Host>,
    /// Config problems to show the user (bad TOML etc.).
    pub problems: Vec<String>,
    pub settings_mtime: Option<SystemTime>,
    /// The themes folder's newest change and file count, to see edits,
    /// additions and removals.
    pub themes_stamp: (Option<SystemTime>, usize),
    /// Bumped whenever terminal-affecting settings change.
    pub generation: u64,
    /// Folders you've worked in, most recent first (for the palette).
    pub recent_dirs: Vec<std::path::PathBuf>,
    morph: Option<Morph>,
    morph_running: bool,
    /// Whether Windows is in dark mode, for Follow Windows. Until a window
    /// reports it, assume the saved theme already matches.
    dark: bool,
}

impl Global for AppState {}

fn mtime(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn themes_stamp() -> (Option<SystemTime>, usize) {
    let dir = univrs_core::paths::themes_dir();
    let mut newest = mtime(&dir);
    let mut count = 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            count += 1;
            newest = newest.max(e.metadata().and_then(|m| m.modified()).ok());
        }
    }
    (newest, count)
}

impl AppState {
    pub fn load() -> Self {
        let (settings, e1) = Settings::load();
        let themes = ThemeRegistry::load();
        let (scripts, e2) = ScriptLibrary::load();
        let (hosts, e3) = HostBook::load();
        let mut problems: Vec<String> = [e1, e2, e3].into_iter().flatten().collect();
        problems.extend(themes.errors.iter().cloned());
        let theme = themes
            .get(&settings.appearance.theme)
            .with_accent(settings.appearance.accent);
        let palette = Palette::from_theme(&theme, settings.appearance.background_opacity);
        crate::terminal::session::note_accent(theme.ui.accent);
        let dark = !theme.light;
        Self {
            settings,
            themes,
            theme,
            palette,
            scripts,
            hosts,
            ssh_hosts: hosts::ssh_config_hosts(),
            problems,
            settings_mtime: mtime(&univrs_core::paths::settings_file()),
            themes_stamp: themes_stamp(),
            generation: 0,
            recent_dirs: load_recent(),
            morph: None,
            morph_running: false,
            dark,
        }
    }

    /// Follow Windows: the light or dark theme for the system's mode.
    fn follow_system(settings: &mut Settings, dark: bool) {
        let a = &mut settings.appearance;
        if a.follow_system {
            a.theme = if dark { &a.dark_theme } else { &a.light_theme }.clone();
        }
    }

    /// Note the window's light or dark mode, and switch themes when
    /// following it.
    pub fn system_appearance(window: &Window, cx: &mut App) {
        let dark = matches!(
            window.appearance(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
        );
        let state = cx.global_mut::<AppState>();
        state.dark = dark;
        let mut settings = state.settings.clone();
        Self::follow_system(&mut settings, dark);
        if settings.appearance.theme != state.settings.appearance.theme {
            Self::apply_settings(cx, settings);
        }
    }

    /// Remember a folder you're working in. Saved off the UI thread.
    pub fn note_dir(cx: &mut gpui::App, dir: std::path::PathBuf) {
        let home = dirs::home_dir();
        if home.as_ref() == Some(&dir) || dir.as_os_str().len() <= 1 {
            return;
        }
        let st = cx.global_mut::<AppState>();
        if st.recent_dirs.first() == Some(&dir) {
            return;
        }
        st.recent_dirs.retain(|d| d != &dir);
        st.recent_dirs.insert(0, dir);
        st.recent_dirs.truncate(40);
        let list = st.recent_dirs.clone();
        cx.background_executor()
            .spawn(async move {
                if let Ok(json) = serde_json::to_string(&list) {
                    let _ = univrs_core::paths::write_atomic(&recent_path(), &json);
                }
            })
            .detach();
    }

    fn rebuild_theme(&mut self) {
        self.theme = self
            .themes
            .get(&self.settings.appearance.theme)
            .with_accent(self.settings.appearance.accent);
        crate::terminal::session::note_accent(self.theme.ui.accent);
        let target = Palette::from_theme(&self.theme, self.settings.appearance.background_opacity);
        self.morph_to(target);
        self.generation += 1;
    }

    /// Ease to `target` from whatever is on screen now, even mid-morph.
    pub fn morph_to(&mut self, target: Palette) {
        if crate::terminal::fx::still() {
            self.palette = target;
            return;
        }
        if self.palette == target {
            self.morph = None;
            return;
        }
        self.morph = Some(Morph {
            from: self.palette.clone(),
            to: target,
            start: Instant::now(),
        });
    }

    /// Run a pending morph to its end, repainting every window.
    pub fn drive_morph(cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        if state.morph.is_none() || state.morph_running {
            return;
        }
        state.morph_running = true;
        cx.spawn(async move |cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(1000 / 60))
                .await;
            let more = cx.update(|cx| {
                let state = cx.global_mut::<AppState>();
                let more = match &state.morph {
                    Some(m) => {
                        let t = (m.start.elapsed().as_secs_f32() / MORPH.as_secs_f32()).min(1.0);
                        let eased = t * t * (3.0 - 2.0 * t);
                        state.palette = m.from.lerp(&m.to, eased);
                        if t >= 1.0 {
                            state.palette = m.to.clone();
                            state.morph = None;
                            false
                        } else {
                            true
                        }
                    }
                    None => false,
                };
                state.morph_running = more;
                cx.refresh_windows();
                more
            });
            if !matches!(more, Ok(true)) {
                break;
            }
        })
        .detach();
    }

    /// Replace settings (from the settings UI), persist and repaint.
    pub fn apply_settings(cx: &mut App, settings: Settings) {
        let mut settings = settings.sanitized();
        let state = cx.global_mut::<AppState>();
        Self::follow_system(&mut settings, state.dark);
        state.settings = settings;
        state.rebuild_theme();
        if let Err(e) = state.settings.save() {
            state.problems.push(format!("Could not save settings: {e}"));
        }
        state.settings_mtime = mtime(&univrs_core::paths::settings_file());
        cx.refresh_windows();
        Self::drive_morph(cx);
    }

    pub fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
        let mut s = cx.global::<AppState>().settings.clone();
        f(&mut s);
        Self::apply_settings(cx, s);
    }

    /// Called on a timer: pick up edits made to settings.toml / themes in an
    /// external editor.
    pub fn poll_external_changes(cx: &mut App) {
        let stamp = themes_stamp();
        if stamp != cx.global::<AppState>().themes_stamp {
            cx.global_mut::<AppState>().themes_stamp = stamp;
            Self::reload_themes(cx);
        }
        let path = univrs_core::paths::settings_file();
        let now = mtime(&path);
        if now != cx.global::<AppState>().settings_mtime {
            let (settings, err) = Settings::load();
            let state = cx.global_mut::<AppState>();
            state.settings_mtime = now;
            state.problems.retain(|p| !p.starts_with("settings.toml"));
            if let Some(e) = err {
                state.problems.push(e);
            } else {
                let mut settings = settings;
                Self::follow_system(&mut settings, state.dark);
                state.settings = settings;
            }
            state.themes = ThemeRegistry::load();
            state.rebuild_theme();
            cx.refresh_windows();
            Self::drive_morph(cx);
        }
    }

    pub fn reload_themes(cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        state.themes = ThemeRegistry::load();
        state.rebuild_theme();
        cx.refresh_windows();
        Self::drive_morph(cx);
    }

    pub fn save_scripts(cx: &mut App) -> bool {
        let state = cx.global_mut::<AppState>();
        let saved = match state.scripts.save() {
            Ok(()) => true,
            Err(e) => {
                state.problems.push(format!("Could not save scripts: {e}"));
                false
            }
        };
        cx.refresh_windows();
        saved
    }

    pub fn save_hosts(cx: &mut App) -> bool {
        let state = cx.global_mut::<AppState>();
        let saved = match state.hosts.save() {
            Ok(()) => true,
            Err(e) => {
                state.problems.push(format!("Could not save hosts: {e}"));
                false
            }
        };
        cx.refresh_windows();
        saved
    }
}

fn recent_path() -> std::path::PathBuf {
    univrs_core::paths::config_dir().join("recent.json")
}

fn load_recent() -> Vec<std::path::PathBuf> {
    std::fs::read_to_string(recent_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<std::path::PathBuf>>(&t).ok())
        .map(|v| v.into_iter().filter(|d| d.is_dir()).collect())
        .unwrap_or_default()
}
