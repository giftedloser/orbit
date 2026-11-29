//! Command palette: one fuzzy list over commands, scripts, hosts and themes.
//! Themes preview live as you move through them.

use super::{OverlayClosed, Workspace};
use crate::{
    actions::*,
    state::{AppState, Palette},
    ui::{
        self, icon,
        input::{InputEvent, TextInput},
        Icon,
    },
};
use gpui::{
    div, prelude::*, px, uniform_list, Action, App, Context, Entity, EventEmitter, FocusHandle,
    Focusable, HighlightStyle, ScrollStrategy, SharedString, StyledText, Subscription,
    UniformListScrollHandle, WeakEntity, Window,
};
use univrs_core::{
    fuzzy,
    hosts::{Host, Protocol},
    scripts::Script,
    theme::Theme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PaletteMode {
    Commands,
    Themes,
    Hosts,
}

#[derive(Clone)]
enum Kind {
    Action(fn() -> Box<dyn Action>),
    Script(Script),
    Host(Host),
    Theme(String),
    Connect(String),
    Folder(std::path::PathBuf),
}

/// Labels of recently run palette items, newest first (this session).
#[derive(Default)]
struct PaletteRecent(Vec<String>);
impl gpui::Global for PaletteRecent {}

impl Kind {
    /// What Enter does to an item of this kind, for the footer.
    fn verb(&self) -> &'static str {
        match self {
            Kind::Action(_) | Kind::Script(_) => "run",
            Kind::Host(_) | Kind::Connect(_) => "connect",
            Kind::Theme(_) => "apply",
            Kind::Folder(_) => "open",
        }
    }
}

#[derive(Clone)]
struct Item {
    kind: Kind,
    label: String,
    detail: String,
    tag: &'static str,
    icon: Icon,
    keys: Option<String>,
    secret: bool,
}

pub struct PaletteView {
    workspace: WeakEntity<Workspace>,
    mode: PaletteMode,
    input: Entity<TextInput>,
    items: Vec<Item>,
    matches: Vec<(usize, Vec<usize>)>,
    selected: usize,
    scroll: UniformListScrollHandle,
    focus_handle: FocusHandle,
    original_theme: Option<(String, Theme, Palette)>,
    committed: bool,
    /// How many rows at the top are recent items (empty query only).
    recent: usize,
    _sub: Subscription,
}

impl EventEmitter<OverlayClosed> for PaletteView {}

impl Focusable for PaletteView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// (label, binding name, icon, action)
type CommandEntry = (&'static str, &'static str, Icon, fn() -> Box<dyn Action>);

const COMMANDS: &[CommandEntry] = &[
    ("New Tab", "new_tab", Icon::Plus, || Box::new(NewTab)),
    ("New Tab in Home", "new_tab_in_home", Icon::Plus, || {
        Box::new(NewTabInHome)
    }),
    ("Split", "split", Icon::SplitRight, || Box::new(Split)),
    ("Take the Tour", "start_tour", Icon::Terminal, || {
        Box::new(StartTour)
    }),
    ("Split Right", "split_right", Icon::SplitRight, || {
        Box::new(SplitRight)
    }),
    ("Split Down", "split_down", Icon::SplitDown, || {
        Box::new(SplitDown)
    }),
    ("Close Pane", "close_pane", Icon::Close, || {
        Box::new(ClosePane)
    }),
    ("Close Tab", "close_tab", Icon::Close, || Box::new(CloseTab)),
    ("Zoom Pane", "toggle_zoom_pane", Icon::Zoom, || {
        Box::new(ToggleZoomPane)
    }),
    (
        "Toggle Broadcast Input",
        "toggle_broadcast",
        Icon::Broadcast,
        || Box::new(ToggleBroadcast),
    ),
    ("Rename Tab", "rename_tab", Icon::Edit, || {
        Box::new(RenameTab)
    }),
    ("Find in Scrollback", "find", Icon::Search, || {
        Box::new(Find)
    }),
    (
        "Jump to Previous Command",
        "previous_command",
        Icon::ArrowUp,
        || Box::new(PreviousCommand),
    ),
    (
        "Jump to Next Command",
        "next_command",
        Icon::ArrowDown,
        || Box::new(NextCommand),
    ),
    (
        "Collapse or Expand Command Output",
        "toggle_fold",
        Icon::ChevronDown,
        || Box::new(ToggleFold),
    ),
    (
        "Collapse or Expand All Output",
        "toggle_all_folds",
        Icon::ChevronDown,
        || Box::new(ToggleAllFolds),
    ),
    (
        "Jump to Previous Failed Command",
        "previous_failed_command",
        Icon::Warning,
        || Box::new(PreviousFailedCommand),
    ),
    (
        "Jump to Next Failed Command",
        "next_failed_command",
        Icon::Warning,
        || Box::new(NextFailedCommand),
    ),
    (
        "Copy Command as Image",
        "copy_command_image",
        Icon::Copy,
        || Box::new(CopyCommandImage),
    ),
    (
        "Run Last Command Again",
        "rerun_command",
        Icon::Terminal,
        || Box::new(RerunCommand),
    ),
    (
        "Copy Last Command Output",
        "copy_command_output",
        Icon::Copy,
        || Box::new(CopyCommandOutput),
    ),
    (
        "Pick Link, Path or Hash on Screen",
        "show_hints",
        Icon::Keyboard,
        || Box::new(ShowHints),
    ),
    ("Clear Scrollback", "clear_scrollback", Icon::Trash, || {
        Box::new(ClearScrollback)
    }),
    ("Select All", "select_all", Icon::Copy, || {
        Box::new(SelectAll)
    }),
    ("Show Scripts", "show_scripts", Icon::Scripts, || {
        Box::new(ShowScripts)
    }),
    ("New Script", "new_script", Icon::Scripts, || {
        Box::new(NewScript)
    }),
    ("Show Hosts", "show_hosts", Icon::Server, || {
        Box::new(ShowHosts)
    }),
    ("New Host", "new_host", Icon::Server, || Box::new(NewHost)),
    ("Connect to Host…", "quick_connect", Icon::Plug, || {
        Box::new(QuickConnect)
    }),
    (
        "Overview: All Tabs",
        "show_overview",
        Icon::Maximize,
        || Box::new(ShowOverview),
    ),
    ("Toggle Sidebar", "toggle_sidebar", Icon::Sidebar, || {
        Box::new(ToggleSidebar)
    }),
    ("Settings", "open_settings", Icon::Settings, || {
        Box::new(OpenSettings)
    }),
    ("Change Theme…", "pick_theme", Icon::Palette, || {
        Box::new(PickTheme)
    }),
    (
        "Export Current Theme for Editing",
        "export_theme",
        Icon::Palette,
        || Box::new(ExportTheme),
    ),
    (
        "Open Config Folder",
        "open_config_folder",
        Icon::Folder,
        || Box::new(OpenConfigFolder),
    ),
    (
        "Reload Configuration",
        "reload_config",
        Icon::Settings,
        || Box::new(ReloadConfig),
    ),
    (
        "Increase Font Size",
        "increase_font_size",
        Icon::Plus,
        || Box::new(IncreaseFontSize),
    ),
    (
        "Decrease Font Size",
        "decrease_font_size",
        Icon::Plus,
        || Box::new(DecreaseFontSize),
    ),
    ("Reset Font Size", "reset_font_size", Icon::Plus, || {
        Box::new(ResetFontSize)
    }),
    ("Next Tab", "next_tab", Icon::ChevronRight, || {
        Box::new(NextTab)
    }),
    ("Previous Tab", "previous_tab", Icon::ChevronRight, || {
        Box::new(PreviousTab)
    }),
    ("New Window", "new_window", Icon::Terminal, || {
        Box::new(NewWindow)
    }),
    (
        "Toggle Full Screen",
        "toggle_full_screen",
        Icon::Maximize,
        || Box::new(ToggleFullScreen),
    ),
    ("Quit Orbit", "quit", Icon::Close, || Box::new(Quit)),
];

impl PaletteView {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        mode: PaletteMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = match mode {
            PaletteMode::Commands => "Run a command, script, host or theme…",
            PaletteMode::Themes => "Pick a theme",
            PaletteMode::Hosts => "Connect: pick a host or type user@host:port",
        };
        let input = cx.new(|cx| TextInput::new(cx, placeholder));
        let sub = cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if let InputEvent::Changed = ev {
                this.refilter(cx);
            }
        });
        window.focus(&input.focus_handle(cx));
        let state = cx.global::<AppState>();
        let original_theme = (mode == PaletteMode::Themes).then(|| {
            (
                state.settings.appearance.theme.clone(),
                state.theme.clone(),
                state.palette.clone(),
            )
        });
        let mut this = Self {
            workspace,
            mode,
            input,
            items: Vec::new(),
            matches: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            original_theme,
            committed: false,
            recent: 0,
            _sub: sub,
        };
        this.items = this.build_items(cx);
        this.refilter(cx);
        this
    }

    fn build_items(&self, cx: &App) -> Vec<Item> {
        let state = cx.global::<AppState>();
        let overrides = &state.settings.keybindings;
        let mut items = Vec::new();
        let theme_items = || {
            state.themes.themes.iter().map(|t| Item {
                kind: Kind::Theme(t.name.clone()),
                label: t.name.clone(),
                detail: String::new(),
                tag: "Theme",
                icon: Icon::Palette,
                keys: None,
                secret: false,
            })
        };
        let host_items = || {
            state
                .hosts
                .hosts
                .iter()
                .chain(state.ssh_hosts.iter())
                .map(|h| Item {
                    kind: Kind::Host(h.clone()),
                    label: h.name.clone(),
                    detail: h.subtitle(),
                    tag: "Host",
                    icon: Icon::Server,
                    keys: None,
                    secret: false,
                })
        };
        match self.mode {
            PaletteMode::Themes => items.extend(theme_items()),
            PaletteMode::Hosts => items.extend(host_items()),
            PaletteMode::Commands => {
                for (label, name, icon, make) in COMMANDS {
                    items.push(Item {
                        kind: Kind::Action(*make),
                        label: label.to_string(),
                        detail: String::new(),
                        tag: "Command",
                        icon: *icon,
                        keys: shortcut_for(name, overrides),
                        secret: false,
                    });
                }
                let mut scripts = state.scripts.scripts.clone();
                scripts.sort_by_key(|s| std::cmp::Reverse(s.uses));
                for s in scripts {
                    items.push(Item {
                        label: s.name.clone(),
                        detail: s.body.lines().next().unwrap_or("").to_string(),
                        tag: "Script",
                        icon: Icon::Scripts,
                        keys: None,
                        secret: s.has_secret(),
                        kind: Kind::Script(s),
                    });
                }
                // Recent folders: open one in a new tab.
                for d in state.recent_dirs.iter().take(25) {
                    items.push(Item {
                        label: crate::terminal::session::short_path(d),
                        detail: String::new(),
                        tag: "Folder",
                        icon: Icon::Folder,
                        keys: None,
                        secret: false,
                        kind: Kind::Folder(d.clone()),
                    });
                }
                items.extend(host_items());
                items.extend(theme_items());
            }
        }
        items
    }

    pub fn set_query(&mut self, q: &str, cx: &mut Context<Self>) {
        let q = q.to_string();
        self.input.update(cx, |i, cx| i.set_text(q, cx));
        self.refilter(cx);
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let q = self.input.read(cx).text().trim().to_string();
        // Quick-connect entry for anything that looks like a host.
        self.items.retain(|i| !matches!(i.kind, Kind::Connect(_)));
        if matches!(self.mode, PaletteMode::Hosts | PaletteMode::Commands) && looks_like_target(&q)
        {
            self.items.insert(
                0,
                Item {
                    kind: Kind::Connect(q.clone()),
                    label: format!("ssh {q}"),
                    detail: String::new(),
                    tag: "Connect",
                    icon: Icon::Plug,
                    keys: None,
                    secret: false,
                },
            );
        }
        self.recent = 0;
        let mut scored: Vec<(i32, usize, Vec<usize>)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, it)| {
                if matches!(it.kind, Kind::Connect(_)) {
                    return Some((i32::MAX, i, vec![]));
                }
                fuzzy::score(&q, &it.label)
                    .map(|(s, pos)| (s, i, pos))
                    .or_else(|| {
                        // Fall back to a plain substring hit in the detail line
                        // (e.g. find a script by its command), ranked lower.
                        (q.len() >= 2 && it.detail.to_lowercase().contains(&q.to_lowercase()))
                            .then(|| (-50, i, vec![]))
                    })
            })
            .collect();
        if !q.is_empty() {
            scored.sort_by_key(|x| (std::cmp::Reverse(x.0), x.1));
        } else if self.mode == PaletteMode::Commands {
            // Nothing typed: what you ran lately comes first.
            let recent = cx
                .try_global::<PaletteRecent>()
                .map(|r| r.0.clone())
                .unwrap_or_default();
            scored.sort_by_key(|x| {
                let label = &self.items[x.1].label;
                (
                    recent.iter().position(|l| l == label).unwrap_or(usize::MAX),
                    x.1,
                )
            });
            self.recent = scored
                .iter()
                .filter(|x| recent.contains(&self.items[x.1].label))
                .count();
        }
        self.matches = scored.into_iter().map(|(_, i, p)| (i, p)).collect();
        self.selected = 0;
        // The theme picker opens on the theme in use, not the first one.
        if q.is_empty() {
            if let Some((name, _, _)) = &self.original_theme {
                if let Some(i) = self
                    .matches
                    .iter()
                    .position(|(ix, _)| self.items[*ix].label.eq_ignore_ascii_case(name))
                {
                    self.selected = i;
                }
            }
        }
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Center);
        self.preview(cx);
        cx.notify();
    }

    fn preview(&mut self, cx: &mut Context<Self>) {
        if self.mode != PaletteMode::Themes {
            return;
        }
        if let Some(Kind::Theme(name)) = self.current().map(|i| i.kind.clone()) {
            let state = cx.global_mut::<AppState>();
            let theme = state
                .themes
                .get(&name)
                .with_accent(state.settings.appearance.accent);
            let target = Palette::from_theme(&theme, state.settings.appearance.background_opacity);
            state.morph_to(target);
            state.theme = theme;
            cx.refresh_windows();
            AppState::drive_morph(cx);
        }
    }

    fn current(&self) -> Option<&Item> {
        self.matches
            .get(self.selected)
            .map(|(i, _)| &self.items[*i])
    }

    pub(super) fn move_sel(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = self.matches.len();
        if n == 0 {
            return;
        }
        self.selected = ((self.selected as isize + delta).rem_euclid(n as isize)) as usize;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Center);
        self.preview(cx);
        cx.notify();
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        self.restore_theme(cx);
        cx.emit(OverlayClosed);
    }

    pub fn restore_theme(&mut self, cx: &mut Context<Self>) {
        if self.committed {
            return;
        }
        if let Some((_, theme, palette)) = self.original_theme.take() {
            let state = cx.global_mut::<AppState>();
            state.theme = theme;
            state.morph_to(palette);
            cx.refresh_windows();
            AppState::drive_morph(cx);
        }
    }

    /// Demo/test: press Enter.
    pub fn confirm_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(&Confirm, window, cx);
    }

    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.current().cloned() else {
            return;
        };
        self.activate(item, window, cx);
    }

    fn activate(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        self.committed = true;
        if self.mode == PaletteMode::Commands && !matches!(item.kind, Kind::Connect(_)) {
            let r = &mut cx.default_global::<PaletteRecent>().0;
            r.retain(|l| l != &item.label);
            r.insert(0, item.label.clone());
            r.truncate(5);
        }
        cx.emit(OverlayClosed);
        let ws = self.workspace.clone();
        match item.kind {
            Kind::Action(make) => {
                // Dispatch after the palette closes so focus is back on the pane.
                let action = make();
                window.defer(cx, move |w, cx| w.dispatch_action(action, cx));
            }
            Kind::Script(s) => {
                let _ = ws.update(cx, |w, cx| w.run_script(s, window, cx));
            }
            Kind::Host(h) => {
                let _ = ws.update(cx, |w, cx| w.open_host(h, window, cx));
            }
            Kind::Connect(target) => {
                let host = parse_target(&target);
                let _ = ws.update(cx, |w, cx| w.open_host(host, window, cx));
            }
            Kind::Theme(name) => {
                AppState::update_settings(cx, |s| s.appearance.theme = name);
            }
            Kind::Folder(dir) => {
                let _ = ws.update(cx, |w, cx| {
                    if dir.is_dir() {
                        w.new_tab(crate::terminal::SessionKind::Local, Some(dir), window, cx)
                    } else {
                        w.toast("That folder no longer exists", true, cx)
                    }
                });
            }
        }
    }

    fn render_row(&self, ix: usize, me: Entity<Self>, cx: &App) -> impl IntoElement {
        let p = ui::palette(cx);
        let (item_ix, positions) = &self.matches[ix];
        let item = &self.items[*item_ix];
        let selected = ix == self.selected;
        let label_color = if item.secret { p.secret } else { p.fg };
        let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = positions
            .iter()
            .filter_map(|&ci| {
                let (b, ch) = item.label.char_indices().nth(ci)?;
                Some((
                    b..b + ch.len_utf8(),
                    HighlightStyle {
                        color: Some(p.accent),
                        ..Default::default()
                    },
                ))
            })
            .collect();
        let theme_swatch = if let Kind::Theme(name) = &item.kind {
            let t = cx.global::<AppState>().themes.get(name);
            Some(swatch(&t))
        } else {
            None
        };
        div()
            .id(("palette-row", ix))
            .w_full()
            .h(px(30.))
            .mx(px(6.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(selected, |d| d.bg(p.accent_soft))
            .when(!selected, |d| d.hover(|s| s.bg(p.hover)))
            .on_click(move |_, w, cx| {
                me.update(cx, |pal, cx| {
                    pal.selected = ix;
                    pal.confirm(&Confirm, w, cx);
                })
            })
            .child(icon(
                item.icon,
                14.,
                if selected { p.accent } else { p.fg_dim },
            ))
            .child(
                div()
                    .flex_none()
                    .max_w(px(260.))
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(label_color)
                    .child(
                        StyledText::new(SharedString::from(item.label.clone()))
                            .with_highlights(highlights),
                    ),
            )
            .when(item.secret, |d| d.child(icon(Icon::Lock, 12., p.secret)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.5))
                    .font_family(ui::mono_font(cx))
                    .text_color(p.fg_faint)
                    .child(item.detail.clone()),
            )
            .when_some(theme_swatch, |d, s| d.child(s))
            .when_some(item.keys.clone(), |d, k| d.child(ui::kbd(k, cx)))
            // In the mixed list, say what each row is, except commands: most
            // of the list. Single-kind modes don't need it.
            .when(self.mode == PaletteMode::Commands, |d| {
                let recent = ix < self.recent;
                if !recent && item.tag == "Command" {
                    return d;
                }
                d.child(
                    div()
                        .flex_none()
                        .w(px(54.))
                        .text_right()
                        .text_size(px(11.))
                        .text_color(if recent { p.accent } else { p.fg_faint })
                        .child(if recent { "Recent" } else { item.tag }),
                )
            })
    }
}

fn swatch(t: &Theme) -> impl IntoElement {
    let c = |r: univrs_core::Rgb| crate::state::hsla(r);
    div()
        .flex()
        .flex_none()
        .h(px(14.))
        .rounded(px(3.))
        .overflow_hidden()
        .border_1()
        .border_color(c(t.ui.line_strong))
        .child(div().w(px(12.)).h_full().bg(c(t.terminal.background)))
        .child(div().w(px(8.)).h_full().bg(c(t.ui.accent)))
        .children(
            t.terminal.normal[1..7]
                .iter()
                .map(|col| div().w(px(5.)).h_full().bg(c(*col))),
        )
}

pub fn looks_like_target(q: &str) -> bool {
    if q.contains(' ') || q.len() < 3 {
        return false;
    }
    let host = q.rsplit('@').next().unwrap_or(q);
    let host = host.split(':').next().unwrap_or(host);
    q.contains('@') || host.contains('.') || host.parse::<std::net::IpAddr>().is_ok()
}

pub fn parse_target(q: &str) -> Host {
    let (user, rest) = match q.rsplit_once('@') {
        Some((u, r)) => (u.to_string(), r),
        None => (String::new(), q),
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().ok()),
        _ => (rest.to_string(), None),
    };
    Host {
        name: if user.is_empty() {
            host.clone()
        } else {
            format!("{user}@{host}")
        },
        host,
        user,
        port,
        protocol: Protocol::Ssh,
        ..Host::new()
    }
}

impl Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = ui::palette(cx);
        let count = self.matches.len();
        let width = (f32::from(window.viewport_size().width) - 24.0).min(560.0);
        // As many rows as fit under the palette's place 60px from the top,
        // above its 44px search field and 28px footer, so the footer and
        // the selected row never fall off a short window.
        let fit = ((f32::from(window.viewport_size().height) - 60.0 - 44.0 - 28.0 - 8.0 - 24.0)
            / 30.0)
            .floor()
            .max(1.0) as usize;
        let this = cx.entity();
        let list = uniform_list("palette-list", count, move |range, _w, cx| {
            let view = this.read(cx);
            range
                .map(|ix| view.render_row(ix, this.clone(), cx).into_any_element())
                .collect()
        })
        .track_scroll(self.scroll.clone())
        .w_full()
        .h(px((count.min(12).min(fit) as f32) * 30.0 + 8.0))
        .py(px(4.));

        let title = match self.mode {
            PaletteMode::Commands => None,
            PaletteMode::Themes => Some("Themes"),
            PaletteMode::Hosts => Some("Connect"),
        };

        ui::modal_card(width, cx)
            .track_focus(&self.focus_handle)
            .key_context("Overlay Palette")
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.move_sel(1, cx)))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.move_sel(-1, cx)))
            .child(
                div()
                    .h(px(44.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(p.line)
                    // The palette search icon is the largest icon in the app.
                    .child(icon(Icon::Search, 16., p.fg_dim))
                    .when_some(title, |d, t| {
                        d.child(
                            div()
                                .font_family(ui::display_font(cx))
                                .text_size(px(17.))
                                .text_color(p.fg_muted)
                                .child(t),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(px(13.5))
                            .child(self.input.clone()),
                    ),
            )
            .child(if count == 0 {
                let q = self.input.read(cx).text().trim().to_string();
                let tip = match self.mode {
                    PaletteMode::Themes => {
                        "Import Ghostty, iTerm2 or Alacritty themes into the themes folder."
                    }
                    _ => "Type user@host to connect, or a folder you've worked in.",
                };
                div()
                    .h(px(118.))
                    .px(px(14.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .child(
                        ui::dot_matrix("palette-empty", ui::DotPattern::Ripple, 5, 22., p.fg_faint)
                            .active(false),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_center()
                            .text_size(px(12.5))
                            .text_color(p.fg_muted)
                            .child(format!("Nothing matches “{q}”")),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_size(px(11.5))
                            .text_color(p.fg_faint)
                            .child(tip),
                    )
                    .into_any_element()
            } else {
                list.into_any_element()
            })
            .child(
                div()
                    .h(px(28.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .border_t_1()
                    .border_color(p.line)
                    .bg(p.bg)
                    .text_size(px(11.))
                    .text_color(p.fg_faint)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(ui::kbd("↑↓", cx))
                            .child("navigate"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(ui::kbd("↵", cx))
                            .child(self.current().map(|i| i.kind.verb()).unwrap_or("run")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(ui::kbd("esc", cx))
                            .child("close"),
                    )
                    .child(div().flex_1())
                    .child(format!(
                        "{count} result{}",
                        if count == 1 { "" } else { "s" }
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn targets() {
        assert!(looks_like_target("root@10.0.0.1"));
        assert!(looks_like_target("example.com"));
        assert!(looks_like_target("10.0.0.1:2222"));
        assert!(!looks_like_target("new tab"));
        assert!(!looks_like_target("split"));
        let h = parse_target("admin@core:2222");
        assert_eq!(h.user, "admin");
        assert_eq!(h.host, "core");
        assert_eq!(h.port, Some(2222));
    }
}
