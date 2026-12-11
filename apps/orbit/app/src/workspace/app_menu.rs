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
            act("New Tab", Some(Icon::Plus), "new_tab", cx, || {
                Box::new(NewTab)
            }),
            act(
                "New Window",
                Some(Icon::AppWindow),
                "new_window",
                cx,
                || Box::new(NewWindow),
            ),
            act(
                "Connect to Host…",
                Some(Icon::Plug),
                "quick_connect",
                cx,
                || Box::new(QuickConnect),
            ),
            Entry::Separator,
            sub("Tabs and Panes", Some(Icon::Columns), self.panes_menu(cx)),
            sub("Commands", Some(Icon::Terminal), self.commands_menu(cx)),
            sub("Library", Some(Icon::Scripts), self.library_menu(cx)),
            sub("View", Some(Icon::Eye), view_menu(window, cx)),
            Entry::Separator,
            act(
                "Command Palette",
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
            sub("Advanced", Some(Icon::Sliders), advanced_menu(cx)),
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
            act("Split Right", None, "split_right", cx, || {
                Box::new(SplitRight)
            })
            .enabled(open),
            act("Split Down", None, "split_down", cx, || Box::new(SplitDown)).enabled(open),
            act("Zoom Pane", None, "toggle_zoom_pane", cx, || {
                Box::new(ToggleZoomPane)
            })
            .checked(tab.is_some_and(|t| t.zoomed.is_some()))
            .enabled(split),
            act("Broadcast Input", None, "toggle_broadcast", cx, || {
                Box::new(ToggleBroadcast)
            })
            .checked(tab.is_some_and(|t| t.broadcast))
            .enabled(split),
            Entry::Separator,
            act("All Tabs", None, "show_overview", cx, || {
                Box::new(ShowOverview)
            })
            .enabled(open),
            act("Next Tab", None, "next_tab", cx, || Box::new(NextTab)).enabled(several),
            act("Previous Tab", None, "previous_tab", cx, || {
                Box::new(PreviousTab)
            })
            .enabled(several),
            act("Rename Tab…", None, "rename_tab", cx, || {
                Box::new(RenameTab)
            })
            .enabled(open),
            Entry::Separator,
            act("Close Pane", None, "close_pane", cx, || Box::new(ClosePane)).enabled(open),
            act("Close Tab", None, "close_tab", cx, || Box::new(CloseTab)).enabled(open),
        ]
    }

    fn commands_menu(&self, cx: &App) -> Vec<Entry> {
        let open = self.focused_pane().is_some();
        let on = |label, binding, make| act(label, None, binding, cx, make).enabled(open);
        vec![
            on("Find…", "find", || Box::new(Find)),
            on("Pick a Link, Path or Hash", "show_hints", || {
                Box::new(ShowHints)
            }),
            Entry::Separator,
            on("Previous Command", "previous_command", || {
                Box::new(PreviousCommand)
            }),
            on("Next Command", "next_command", || Box::new(NextCommand)),
            on("Previous Failed", "previous_failed_command", || {
                Box::new(PreviousFailedCommand)
            }),
            on("Next Failed", "next_failed_command", || {
                Box::new(NextFailedCommand)
            }),
            Entry::Separator,
            on("Run Last Again", "rerun_command", || Box::new(RerunCommand)),
            on("Copy Last Output", "copy_command_output", || {
                Box::new(CopyCommandOutput)
            }),
            on("Copy Last as Image", "copy_command_image", || {
                Box::new(CopyCommandImage)
            }),
            Entry::Separator,
            on("Collapse or Expand Output", "toggle_fold", || {
                Box::new(ToggleFold)
            }),
            on("Collapse or Expand All", "toggle_all_folds", || {
                Box::new(ToggleAllFolds)
            }),
            on("Clear Scrollback", "clear_scrollback", || {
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
            act("New Script…", None, "new_script", cx, || {
                Box::new(NewScript)
            }),
            act("New Host…", None, "", cx, || Box::new(NewHost)),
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
            item("Layout Settings…", None, None, cx, |ws, w, cx| {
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
        act("Actual Size", None, "reset_font_size", cx, || {
            Box::new(ResetFontSize)
        }),
        Entry::Separator,
        act("Full Screen", None, "toggle_full_screen", cx, || {
            Box::new(ToggleFullScreen)
        })
        .checked(window.is_fullscreen()),
        item("Title Bar…", None, None, cx, |ws, w, cx| {
            ws.settings_at("layout", w, cx)
        }),
    ]
}

fn advanced_menu(cx: &App) -> Vec<Entry> {
    vec![
        act("Open Config Folder", None, "", cx, || {
            Box::new(OpenConfigFolder)
        }),
        act("Reload Configuration", None, "", cx, || {
            Box::new(ReloadConfig)
        }),
        act("Export Theme for Editing", None, "", cx, || {
            Box::new(ExportTheme)
        }),
    ]
}

fn help_menu(cx: &App) -> Vec<Entry> {
    vec![
        item("Keyboard Shortcuts", None, None, cx, |ws, w, cx| {
            ws.settings_at("keys", w, cx)
        }),
        act("Take the Tour", None, "", cx, || Box::new(StartTour)),
        item("Report a Problem…", None, None, cx, |_, _, cx| {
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
