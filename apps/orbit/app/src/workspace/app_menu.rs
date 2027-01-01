//! The app menu (☰) and what right-clicking the title bar offers.
//! Everything here is also a command or a setting; the menu is the place to
//! find it without knowing its name.

use super::{
    context_menu::{item, Entry},
    titlebar, Overlay, SidebarPanel, Workspace,
};
use crate::{actions::*, state::AppState, ui::Icon};
use gpui::{Action, App, Context, Pixels, Point, Window};
use univrs_core::buttons;
use univrs_ui::menu::{self, sub};

const ISSUES: &str = "https://github.com/giftedloser/orbit/issues";

type Make = fn() -> Box<dyn Action>;

/// An item that runs a command on whatever has the keyboard once the menu
/// has given it back.
fn act(label: &'static str, icon: Option<Icon>, binding: &str, cx: &App, make: Make) -> Entry {
    item(label, icon, Some(binding), cx, move |_, window, cx| {
        window.defer(cx, move |w, cx| w.dispatch_action(make(), cx));
    })
}

impl Workspace {
    /// Open the app menu under its button, or close it.
    pub fn toggle_app_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if menu::is_open(self) {
            menu::close(self, window, cx);
            return;
        }
        if self.overlay.is_some() {
            return;
        }
        let at = titlebar::menu_corner(window);
        let entries = self.app_menu(window, cx);
        menu::open_app(self, at, entries, window, cx);
    }

    /// The same from the keyboard, with the first item ready.
    pub fn app_menu_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_app_menu(window, cx);
        menu::select_first(self, cx);
    }

    fn app_menu(&self, window: &Window, cx: &App) -> Vec<Entry> {
        vec![
            act("New tab", Some(Icon::Plus), "new_tab", cx, || {
                Box::new(NewTab)
            }),
            act(
                "New window",
                Some(Icon::AppWindow),
                "new_window",
                cx,
                || Box::new(NewWindow),
            ),
            act(
                "Connect to host…",
                Some(Icon::Plug),
                "quick_connect",
                cx,
                || Box::new(QuickConnect),
            ),
            Entry::Separator,
            sub("Tabs and panes", Some(Icon::Columns), self.panes_menu(cx)),
            sub("Commands", Some(Icon::Terminal), self.commands_menu(cx)),
            sub("Library", Some(Icon::Scripts), self.library_menu(cx)),
            sub("View", Some(Icon::Eye), view_menu(window, cx)),
            sub("Advanced", Some(Icon::Sliders), advanced_menu(cx)),
            Entry::Separator,
            act(
                "Command palette",
                Some(Icon::Command),
                "command_palette",
                cx,
                || Box::new(CommandPalette),
            ),
            act("Themes…", Some(Icon::Palette), "pick_theme", cx, || {
                Box::new(PickTheme)
            }),
            act(
                "Settings",
                Some(Icon::Settings),
                "open_settings",
                cx,
                || Box::new(OpenSettings),
            ),
            Entry::Separator,
            sub("Help", Some(Icon::Mark), help_menu(cx)),
            act("Quit Orbit", Some(Icon::Close), "quit", cx, || {
                Box::new(Quit)
            }),
        ]
    }

    fn panes_menu(&self, cx: &App) -> Vec<Entry> {
        let tab = self.active_tab();
        let open = tab.is_some();
        let split = tab.is_some_and(|t| t.root.leaves().len() > 1);
        let several = self.tabs.len() > 1;
        vec![
            act("Split right", None, "split_right", cx, || {
                Box::new(SplitRight)
            })
            .enabled(open),
            act("Split down", None, "split_down", cx, || Box::new(SplitDown)).enabled(open),
            act("Zoom pane", None, "toggle_zoom_pane", cx, || {
                Box::new(ToggleZoomPane)
            })
            .checked(tab.is_some_and(|t| t.zoomed.is_some()))
            .enabled(split),
            act("Broadcast input", None, "toggle_broadcast", cx, || {
                Box::new(ToggleBroadcast)
            })
            .checked(tab.is_some_and(|t| t.broadcast))
            .enabled(split),
            Entry::Separator,
            act("All tabs", None, "show_overview", cx, || {
                Box::new(ShowOverview)
            })
            .enabled(open),
            act("Next tab", None, "next_tab", cx, || Box::new(NextTab)).enabled(several),
            act("Previous tab", None, "previous_tab", cx, || {
                Box::new(PreviousTab)
            })
            .enabled(several),
            act("Rename tab…", None, "rename_tab", cx, || {
                Box::new(RenameTab)
            })
            .enabled(open),
            Entry::Separator,
            act("Close pane", None, "close_pane", cx, || Box::new(ClosePane)).enabled(open),
            act("Close tab", None, "close_tab", cx, || Box::new(CloseTab)).enabled(open),
        ]
    }

    fn commands_menu(&self, cx: &App) -> Vec<Entry> {
        let open = self.focused_pane().is_some();
        let on = |label, binding, make| act(label, None, binding, cx, make).enabled(open);
        vec![
            on("Find…", "find", || Box::new(Find)),
            on("Pick a link, path or hash", "show_hints", || {
                Box::new(ShowHints)
            }),
            Entry::Separator,
            on("Previous command", "previous_command", || {
                Box::new(PreviousCommand)
            }),
            on("Next command", "next_command", || Box::new(NextCommand)),
            on("Previous failed", "previous_failed_command", || {
                Box::new(PreviousFailedCommand)
            }),
            on("Next failed", "next_failed_command", || {
                Box::new(NextFailedCommand)
            }),
            Entry::Separator,
            on("Run last again", "rerun_command", || Box::new(RerunCommand)),
            on("Copy last output", "copy_command_output", || {
                Box::new(CopyCommandOutput)
            }),
            on("Copy last as image", "copy_command_image", || {
                Box::new(CopyCommandImage)
            }),
            Entry::Separator,
            on("Collapse or expand output", "toggle_fold", || {
                Box::new(ToggleFold)
            }),
            on("Collapse or expand all", "toggle_all_folds", || {
                Box::new(ToggleAllFolds)
            }),
            on("Clear scrollback", "clear_scrollback", || {
                Box::new(ClearScrollback)
            }),
        ]
    }

    fn library_menu(&self, cx: &App) -> Vec<Entry> {
        vec![
            act("Scripts", None, "show_scripts", cx, || {
                Box::new(ShowScripts)
            })
            .checked(self.sidebar == Some(SidebarPanel::Scripts)),
            act("Hosts", None, "show_hosts", cx, || Box::new(ShowHosts))
                .checked(self.sidebar == Some(SidebarPanel::Hosts)),
            Entry::Separator,
            act("New script…", None, "new_script", cx, || {
                Box::new(NewScript)
            }),
            act("New host…", None, "", cx, || Box::new(NewHost)),
        ]
    }

    /// Settings, open at a section.
    fn settings_at(&mut self, section: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
        if let Some(Overlay::Settings(view)) = &self.overlay {
            view.update(cx, |v, cx| v.show_section_named(section, cx));
        }
    }

    /// Right-clicking the title bar: which buttons it shows.
    pub fn titlebar_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let a = &cx.global::<AppState>().settings.appearance;
        let mut entries: Vec<Entry> = titlebar::BUTTONS
            .iter()
            .map(|&(id, label)| {
                item(label, None, None, cx, move |_, _, cx| {
                    AppState::update_settings(cx, |s| {
                        buttons::toggle(&mut s.appearance.hidden_buttons, id)
                    });
                })
                .checked(buttons::shown(&a.hidden_buttons, id))
            })
            .collect();
        if titlebar::herdr_available(cx) {
            entries.insert(
                3,
                item("herdr", None, None, cx, |_, _, cx| {
                    AppState::update_settings(cx, |s| {
                        s.appearance.show_herdr = !s.appearance.show_herdr
                    });
                })
                .checked(a.show_herdr),
            );
        }
        entries.extend([
            Entry::Separator,
            item("Wordmark", None, None, cx, |_, _, cx| {
                AppState::update_settings(cx, |s| {
                    s.appearance.show_wordmark = !s.appearance.show_wordmark
                });
            })
            .checked(a.show_wordmark),
            Entry::Separator,
            item("Layout settings…", None, None, cx, |ws, w, cx| {
                ws.settings_at("layout", w, cx)
            }),
        ]);
        menu::open(self, at, entries, window, cx);
    }
}

fn view_menu(window: &Window, cx: &App) -> Vec<Entry> {
    vec![
        act("Bigger", None, "increase_font_size", cx, || {
            Box::new(IncreaseFontSize)
        }),
        act("Smaller", None, "decrease_font_size", cx, || {
            Box::new(DecreaseFontSize)
        }),
        act("Actual size", None, "reset_font_size", cx, || {
            Box::new(ResetFontSize)
        }),
        Entry::Separator,
        act("Full screen", None, "toggle_full_screen", cx, || {
            Box::new(ToggleFullScreen)
        })
        .checked(window.is_fullscreen()),
        item("Title bar…", None, None, cx, |ws, w, cx| {
            ws.settings_at("layout", w, cx)
        }),
    ]
}

fn advanced_menu(cx: &App) -> Vec<Entry> {
    vec![
        act("Open config folder", None, "", cx, || {
            Box::new(OpenConfigFolder)
        }),
        act("Reload configuration", None, "", cx, || {
            Box::new(ReloadConfig)
        }),
        act("Export theme for editing", None, "", cx, || {
            Box::new(ExportTheme)
        }),
    ]
}

fn help_menu(cx: &App) -> Vec<Entry> {
    vec![
        item("Keyboard shortcuts", None, None, cx, |ws, w, cx| {
            ws.settings_at("keys", w, cx)
        }),
        act("Take the tour", None, "", cx, || Box::new(StartTour)),
        item("Report a problem…", None, None, cx, |_, _, cx| {
            cx.open_url(ISSUES)
        }),
        Entry::Separator,
        item("About Orbit", None, None, cx, |ws, w, cx| {
            ws.settings_at("about", w, cx)
        }),
    ]
}

#[cfg(test)]
mod tests {
    use crate::actions::defaults;

    /// Every shortcut the menu names is a real one, so an item never shows
    /// nothing where a key was meant.
    #[test]
    fn the_menu_names_real_shortcuts() {
        let names: Vec<&str> = defaults().iter().map(|b| b.0).collect();
        let source = include_str!("app_menu.rs");
        let menu = source.split("mod tests").next().unwrap();
        let mut seen = 0;
        for part in menu.split("act(").chain(menu.split("on(")).skip(1) {
            let mut quoted = part.split('"').skip(1).step_by(2);
            let (Some(_), Some(binding)) = (quoted.next(), quoted.next()) else {
                continue;
            };
            if binding.contains('_') && binding.chars().all(|c| c.is_ascii_lowercase() || c == '_')
            {
                assert!(names.contains(&binding), "{binding}");
                seen += 1;
            }
        }
        assert!(seen > 25, "{seen}");
    }
}
