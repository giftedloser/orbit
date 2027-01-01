use crate::Rgb;
use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Everything a user can customise. Stored as TOML at
/// `~/.config/orbit/settings.toml`, hot-reloaded on save.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[derive(Default)]
pub struct Settings {
    pub appearance: Appearance,
    pub terminal: TerminalSettings,
    pub shell: ShellSettings,
    pub dropdown: DropdownSettings,
    pub studio: StudioSettings,
    /// Override any keybinding: `"new_tab" = "cmd-t"`. See `Settings → Keys`.
    pub keybindings: BTreeMap<String, String>,
}

/// Shell Studio: tools loaded into Orbit's shells (never your dotfiles).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct StudioSettings {
    /// "", "starship" or "oh-my-posh".
    pub prompt: String,
    /// Enabled tool ids (zoxide, fzf, atuin, eza, …).
    pub enabled: Vec<String>,
}

/// The drop-down window: a terminal that slides down from the top of the
/// screen on a global hotkey, over any app.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DropdownSettings {
    pub enabled: bool,
    /// Global hotkey, e.g. `"ctrl-`"`, `"alt-space"`, `"cmd-shift-t"`.
    pub hotkey: String,
    /// Height as a fraction of the screen.
    pub height: f32,
}

impl Default for DropdownSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: "ctrl-`".into(),
            height: 0.45,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Appearance {
    pub theme: String,
    /// Follow the system's light or dark appearance with the two themes
    /// below. Picking a theme turns it off.
    pub follow_system: bool,
    pub light_theme: String,
    pub dark_theme: String,
    /// Optional accent override, e.g. `"#7aa2f7"`. Empty = theme accent.
    pub accent: Option<Rgb>,
    pub terminal_font: String,
    pub terminal_font_size: f32,
    pub line_height: f32,
    pub ui_font: String,
    pub ui_font_size: f32,
    /// The display face used for headings, the wordmark and empty states.
    pub display_font: String,
    pub padding_x: f32,
    pub padding_y: f32,
    /// 0.3..=1.0. Below 1.0 the window becomes translucent.
    pub background_opacity: f32,
    /// Blur what's behind a translucent window (macOS / Windows 11).
    pub background_blur: bool,
    pub cursor_style: CursorShape,
    pub cursor_blink: bool,
    /// Ease the cursor to its new cell while typing instead of jumping.
    pub cursor_glide: bool,
    /// Fade panes that do not have focus.
    pub dim_inactive_panes: bool,
    pub show_status_bar: bool,
    /// The herdr button in the title bar.
    pub show_herdr: bool,
    /// Slim header on each pane: "splits" (only when a tab is split),
    /// "always" or "never".
    pub pane_headers: String,
    /// The serif "Orbit" next to the mark in the title bar.
    pub show_wordmark: bool,
    /// Where tabs live: "top" (title bar) or "left" (a column).
    pub tab_position: String,
    /// Which edge the library sheet and tab column sit on: "left" or "right".
    pub sidebar_side: String,
    /// Whether the library sits beside the terminal and stays, as Moon's
    /// does, or floats over it and closes once something runs.
    pub library_docked: bool,
    /// What the docked library shows: "scripts", "hosts", or "" when hidden.
    pub library_open: String,
    /// A dithered scene behind the terminal's text: "off", "theme" (each
    /// theme's own, in its colours), or "horizon", "dusk", "aurora", "drift".
    pub backdrop: String,
    /// How much of the backdrop shows through, 0.05 to 0.8.
    pub backdrop_strength: f32,
    /// Sparse animated details above the cached scene, only while active.
    #[serde(default)]
    pub backdrop_motion: bool,
    /// Title-bar buttons to hide: scripts, hosts, split, broadcast,
    /// palette, settings.
    pub hidden_buttons: Vec<String>,
    pub bold_is_bright: bool,
    /// Space around and between panes. Above 0 panes float as rounded cards;
    /// 0 gives flush panes with hairline dividers.
    pub pane_gap: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CursorShape {
    Block,
    Beam,
    Underline,
    /// A block with the orbit cut through it; blinks to the orbit alone.
    Orbit,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TerminalSettings {
    pub scrollback: usize,
    pub copy_on_select: bool,
    pub confirm_multiline_paste: bool,
    /// Treat ⌥ as Meta (macOS). Needed for emacs / readline word motions.
    pub option_as_meta: bool,
    pub visual_bell: bool,
    pub confirm_close_running: bool,
    pub word_separators: String,
    /// Load Orbit's prompt hooks (command blocks, exit status) into
    /// zsh, bash, fish and PowerShell. Your dotfiles are not modified.
    pub shell_integration: bool,
    /// Reopen windows, tabs, splits and scrollback from the last session.
    pub restore_session: bool,
    /// Colour plain output by meaning: up/down, errors, addresses, durations.
    pub smart_highlight: bool,
    /// Pin a command at the top of the pane while its output fills it.
    pub sticky_commands: bool,
    /// Slide out a map of the scrollback at the pane's right edge.
    pub scroll_map: bool,
    /// A system notification when a long command finishes while Orbit
    /// isn't the active app.
    pub notify_finished: bool,
    /// Ask GitHub (through `gh`) about the current branch's pull request.
    pub github_status: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ShellSettings {
    /// Empty = your login shell ($SHELL on macOS, PowerShell 7 / Windows PowerShell on Windows).
    pub program: String,
    pub args: Vec<String>,
    /// Empty = home directory.
    pub working_directory: String,
    pub env: BTreeMap<String, String>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "Orbit".into(),
            follow_system: false,
            light_theme: "Orbit Light".into(),
            dark_theme: "Orbit".into(),
            accent: None,
            terminal_font: "Geist Mono".into(),
            terminal_font_size: 12.5,
            line_height: 1.35,
            ui_font: "Geist".into(),
            ui_font_size: 12.5,
            display_font: "Geist Serif".into(),
            padding_x: 10.0,
            padding_y: 6.0,
            background_opacity: 1.0,
            background_blur: true,
            cursor_style: CursorShape::Block,
            cursor_blink: true,
            cursor_glide: true,
            dim_inactive_panes: true,
            show_status_bar: false,
            show_herdr: true,
            pane_headers: "splits".into(),
            show_wordmark: true,
            tab_position: "top".into(),
            sidebar_side: "left".into(),
            library_docked: false,
            library_open: String::new(),
            backdrop: "theme".into(),
            backdrop_strength: 0.25,
            backdrop_motion: false,
            hidden_buttons: Vec::new(),
            bold_is_bright: false,
            pane_gap: 6.0,
        }
    }
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            scrollback: 20_000,
            copy_on_select: false,
            confirm_multiline_paste: true,
            option_as_meta: true,
            visual_bell: true,
            confirm_close_running: true,
            shell_integration: true,
            restore_session: true,
            smart_highlight: true,
            sticky_commands: true,
            scroll_map: true,
            notify_finished: true,
            github_status: true,
            word_separators: " ,│`|:\"'()[]{}<>\t".into(),
        }
    }
}

impl Settings {
    /// Load settings, falling back to defaults (and reporting why) when the
    /// file is missing or invalid. A broken file never stops the app.
    pub fn load() -> (Self, Option<String>) {
        let path = paths::settings_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Settings>(&text) {
                Ok(s) => (s.sanitized(), None),
                Err(e) => (
                    Settings::default(),
                    Some(format!("settings.toml: {}", e.message())),
                ),
            },
            Err(_) => {
                let s = Settings::default();
                let _ = s.save();
                (s, None)
            }
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let body = toml::to_string_pretty(self)?;
        let text = format!("{HEADER}\n{body}");
        paths::write_atomic(&paths::settings_file(), &text)?;
        Ok(())
    }

    /// Clamp values into ranges that render correctly.
    pub fn sanitized(mut self) -> Self {
        self.dropdown.height = self.dropdown.height.clamp(0.2, 1.0);
        let a = &mut self.appearance;
        a.terminal_font_size = a.terminal_font_size.clamp(7.0, 48.0);
        a.ui_font_size = a.ui_font_size.clamp(10.0, 16.0);
        a.line_height = a.line_height.clamp(1.0, 2.2);
        a.padding_x = a.padding_x.clamp(0.0, 64.0);
        a.padding_y = a.padding_y.clamp(0.0, 64.0);
        a.background_opacity = a.background_opacity.clamp(0.3, 1.0);
        a.pane_gap = a.pane_gap.clamp(0.0, 16.0);
        a.backdrop_strength = a.backdrop_strength.clamp(0.05, 0.8);
        crate::buttons::keep_a_way_in(&mut a.hidden_buttons);
        self.terminal.scrollback = self.terminal.scrollback.min(500_000);
        self
    }
}

const HEADER: &str = "# Orbit settings. Saved changes apply instantly.\n# Open from the app with ⌘, (Ctrl+, on Windows) or edit this file directly.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_partial() {
        let s = Settings::default();
        let text = toml::to_string_pretty(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(s, back);
        let partial: Settings = toml::from_str("[appearance]\ntheme = \"Ember\"\n").unwrap();
        assert_eq!(partial.appearance.theme, "Ember");
        assert_eq!(partial.appearance.terminal_font, "Geist Mono");
    }
}
