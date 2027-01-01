//! The window: titlebar with tabs, pane cards, library sheet, status bar
//! and the overlay layer (palette, dialogs, settings).

mod app_menu;
pub mod context_menu;
mod dialog_ui;
mod dialogs;
mod herdr_panel;
pub(crate) mod menus;
mod overview;
mod palette;
pub mod panes;
mod repo;
pub mod saved;
mod settings_view;
mod sidebar;
mod statusbar;
mod titlebar;
mod tour;

use crate::terminal::title::TitleParts;
use crate::terminal::view::Direction;
use crate::{
    actions::*,
    state::AppState,
    terminal::{
        session::{short_path, Dims},
        PaneEvent, SessionKind, Terminal, TerminalView,
    },
    ui::{
        self,
        input::{InputEvent, TextInput},
        Icon,
    },
};
use dialogs::{Dialog, DialogKind};
use gpui::{
    canvas, div, prelude::*, px, relative, AnyElement, App, Context, Entity, EntityId, FocusHandle,
    Focusable, MouseButton, MouseMoveEvent, MouseUpEvent, SharedString, Subscription, Task, Window,
};
use palette::{PaletteMode, PaletteView};
use panes::{Axis, Dir, PaneNode};
use settings_view::SettingsView;
pub use sidebar::SidebarPanel;
use std::{path::PathBuf, time::Duration};
use univrs_core::{hosts::Host, scripts::Script};

pub struct Tab {
    pub id: usize,
    pub root: PaneNode,
    pub focused: EntityId,
    pub zoomed: Option<EntityId>,
    pub broadcast: bool,
    pub title: Option<String>,
    pub activity: bool,
    pub bell: bool,
    /// A command finished while the tab was in the background: Some(ok).
    pub done: Option<bool>,
}

impl Tab {
    pub fn focused_pane(&self) -> Option<Entity<TerminalView>> {
        self.root
            .find(self.focused)
            .or_else(|| self.root.first())
            .cloned()
    }
}

pub enum Overlay {
    Palette(Entity<PaletteView>),
    Dialog(Entity<Dialog>),
    Settings(Entity<SettingsView>),
}

pub struct Toast {
    id: usize,
    message: String,
    error: bool,
    /// How long it shows, for the countdown hairline.
    ttl_ms: u64,
}

/// How panes are framed: floating rounded cards, or flush with hairlines.
#[derive(Clone, Copy)]
struct PaneLook {
    cards: bool,
    gap: f32,
    radius: f32,
}

impl From<&univrs_core::settings::Appearance> for PaneLook {
    fn from(a: &univrs_core::settings::Appearance) -> Self {
        Self {
            cards: a.pane_gap >= 0.5,
            gap: a.pane_gap,
            radius: ui::pane_radius(a),
        }
    }
}

struct Drag {
    tab: usize,
    path: Vec<usize>,
    index: usize,
}

pub struct Workspace {
    backdrop: crate::terminal::backdrop::WindowBackdrop,
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_tab_id: usize,
    pub sidebar: Option<SidebarPanel>,
    pub sidebar_filter: Entity<TextInput>,
    /// Whether the library was docked when last drawn.
    library_docked: bool,
    /// Selected row in the library sheet (index among selectable rows).
    pub library_sel: usize,
    pub library_scroll: gpui::ScrollHandle,
    /// This is the drop-down window (not saved with the session).
    pub dropdown: bool,
    context_menu: Option<context_menu::ContextMenu>,
    /// The herdr panel is showing in this window.
    pub herdr_open: bool,
    pub collapsed_folders: std::collections::HashSet<String>,
    overlay: Option<Overlay>,
    find: Option<Entity<TextInput>>,
    focus_handle: FocusHandle,
    toasts: Vec<Toast>,
    /// The guided tour, while it runs.
    tour: Option<tour::TourTask>,
    next_toast: usize,
    /// The toast under the pointer stays until the pointer leaves.
    hovered_toast: Option<usize>,
    drag: Option<Drag>,
    subs: Vec<(EntityId, Vec<Subscription>)>,
    _overlay_sub: Option<Subscription>,
    _find_sub: Option<Subscription>,
    last_labels: u64,
    _poll: Task<()>,
    last_generation: u64,
    /// The focused pane's git repository, and when it was last looked at.
    repo: Option<repo::Repo>,
    repo_scan: repo::RepoScan,
    overview: Option<overview::Overview>,
    /// Where the panes sit in the window, for the Overview's zoom.
    pane_area: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Workspace {
    /// A window, restored from `saved` when given.
    pub fn new_with(
        saved: Option<&saved::SavedWindow>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sidebar_filter = cx.new(|cx| TextInput::new(cx, "Filter"));
        cx.subscribe(&sidebar_filter, |this, _, _: &InputEvent, cx| {
            this.library_sel = 0;
            cx.notify()
        })
        .detach();
        let poll = cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(900))
                .await;
            let ok = this
                .update(cx, |w, cx| {
                    AppState::poll_external_changes(cx);
                    w.sync_settings(cx);
                    w.refresh_repo(cx);
                    if let Some(dir) = w.focused_pane().and_then(|p| {
                        let t = p.read(cx).terminal.read(cx);
                        matches!(t.kind, SessionKind::Local)
                            .then(|| t.current_dir())
                            .flatten()
                    }) {
                        AppState::note_dir(cx, dir);
                    }
                    // Refresh tab labels (process names change without
                    // output), but only repaint when one actually changed.
                    let sig = w.label_signature(cx);
                    if sig != w.last_labels {
                        w.last_labels = sig;
                        cx.notify();
                    }
                })
                .is_ok();
            if !ok {
                break;
            }
        });
        cx.observe_window_activation(window, |this, _, cx| {
            this.backdrop.pause();
            cx.notify();
        })
        .detach();
        AppState::system_appearance(window, cx);
        cx.observe_window_appearance(window, |_, w, cx| AppState::system_appearance(w, cx))
            .detach();
        let mut this = Self {
            backdrop: Default::default(),
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            sidebar: None,
            library_docked: Self::library_docks(cx),
            sidebar_filter,
            library_sel: 0,
            library_scroll: gpui::ScrollHandle::new(),
            dropdown: false,
            context_menu: None,
            herdr_open: false,
            collapsed_folders: Default::default(),
            overlay: None,
            repo: None,
            repo_scan: Default::default(),
            overview: None,
            pane_area: Default::default(),
            find: None,
            focus_handle: cx.focus_handle(),
            toasts: Vec::new(),
            tour: None,
            next_toast: 1,
            hovered_toast: None,
            drag: None,
            subs: Vec::new(),
            _overlay_sub: None,
            _find_sub: None,
            _poll: poll,
            last_labels: 0,
            last_generation: cx.global::<AppState>().generation,
        };
        let problems = cx.global::<AppState>().problems.clone();
        for p in problems {
            this.toast(p, true, cx);
        }
        this.sidebar = this.docked_panel(cx);
        let restored = saved.is_some_and(|s| this.restore(s, window, cx));
        if !restored {
            this.new_tab(SessionKind::Local, None, window, cx);
        }
        this
    }

    /// Push changed settings (cursor style, scrollback…) into live terminals.
    fn sync_settings(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<AppState>();
        if state.generation == self.last_generation {
            return;
        }
        self.last_generation = state.generation;
        let settings = state.settings.clone();
        crate::studio::write(&settings.studio);
        crate::actions::bind_keys(cx, &settings.keybindings);
        for tab in &self.tabs {
            for pane in tab.root.leaves() {
                pane.read(cx).terminal.read(cx).apply_settings(&settings);
            }
        }
        cx.notify();
    }

    pub fn toast(&mut self, message: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        let message = message.into();
        let id = self.next_toast;
        self.next_toast += 1;
        // The same message again replaces the old one; three at most.
        self.toasts.retain(|t| t.message != message);
        while self.toasts.len() >= 3 {
            self.toasts.remove(0);
        }
        let ttl = if error { 7000 } else { 2600 };
        self.toasts.push(Toast {
            id,
            message,
            error,
            ttl_ms: ttl,
        });
        self.expire_toast(id, ttl, cx);
        cx.notify();
    }

    /// Drop a toast after `ms`, unless the pointer is resting on it.
    fn expire_toast(&mut self, id: usize, ms: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            let _ = this.update(cx, |w, cx| {
                if w.hovered_toast == Some(id) {
                    w.expire_toast(id, 1200, cx);
                    return;
                }
                w.toasts.retain(|t| t.id != id);
                cx.notify();
            });
        })
        .detach();
    }

    // ── panes & tabs ──────────────────────────────────────────────────────
    fn spawn_pane(
        &mut self,
        kind: SessionKind,
        cwd: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalView>> {
        self.spawn_pane_with(kind, cwd, None, window, cx)
    }

    fn spawn_pane_with(
        &mut self,
        kind: SessionKind,
        cwd: Option<PathBuf>,
        restore: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalView>> {
        let settings = cx.global::<AppState>().settings.clone();
        // Start with the current pane's size so the shell's first prompt is laid
        // out for the real width (no reflow flash).
        let dims = self
            .focused_pane()
            .map(|p| p.read(cx).terminal.read(cx).dims)
            .unwrap_or(Dims {
                cols: 120,
                lines: 34,
                cell_w: 8.0,
                cell_h: 19.0,
            });
        let label = match &kind {
            SessionKind::Local => "shell".to_string(),
            SessionKind::Host(h) => h.name.clone(),
        };
        let spawned = match Terminal::spawn(kind, cwd, dims, &settings, restore) {
            Ok(s) => s,
            Err(e) => {
                self.toast(format!("Could not start {label}: {e}"), true, cx);
                return None;
            }
        };
        let terminal = cx.new(|cx| Terminal::attach(spawned, cx));
        let view =
            cx.new(|cx| TerminalView::with_terminal(self.backdrop.clone(), terminal, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, pane, ev: &PaneEvent, window, cx| {
            this.on_pane_event(pane.clone(), ev, window, cx)
        });
        self.subs.push((view.entity_id(), vec![sub]));
        Some(view)
    }

    pub fn focus_active_pane(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() && !self.library_floats(cx) {
            if let Some(p) = self.focused_pane() {
                window.focus(&p.focus_handle(cx));
            }
        }
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn focused_pane(&self) -> Option<Entity<TerminalView>> {
        self.active_tab().and_then(|t| t.focused_pane())
    }

    fn focused_cwd(&self, cx: &App) -> Option<PathBuf> {
        self.focused_pane()
            .and_then(|p| p.read(cx).terminal.read(cx).current_dir())
    }

    pub fn new_tab(
        &mut self,
        kind: SessionKind,
        cwd: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pane) = self.spawn_pane(kind, cwd, window, cx) else {
            return;
        };
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let focused = pane.entity_id();
        let insert_at = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.tabs.insert(
            insert_at,
            Tab {
                id,
                root: PaneNode::Leaf(pane.clone()),
                focused,
                zoomed: None,
                broadcast: false,
                title: None,
                activity: false,
                bell: false,
                done: None,
            },
        );
        self.activate_tab(insert_at, window, cx);
    }

    pub fn open_host(&mut self, host: Host, window: &mut Window, cx: &mut Context<Self>) {
        self.new_tab(SessionKind::Host(host.clone()), None, window, cx);
        if let Some(pane) = self.focused_pane() {
            login_flow(pane, host, cx);
        }
    }

    pub fn activate_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        self.active = ix;
        let tab = &mut self.tabs[ix];
        tab.activity = false;
        tab.bell = false;
        tab.done = None;
        self.close_find(window, cx);
        // A palette, dialog or Settings keeps the keyboard until it closes.
        if self.overlay.is_none() {
            if let Some(p) = self.focused_pane() {
                window.focus(&p.focus_handle(cx));
            }
        }
        self.update_window_title(window, cx);
        cx.notify();
    }

    fn update_window_title(&self, window: &mut Window, cx: &App) {
        let title = self
            .active_tab()
            .map(|t| self.tab_title(t, cx))
            .unwrap_or_else(|| "Orbit".into());
        window.set_window_title(&title);
    }

    /// Hash of every tab's visible label.
    fn label_signature(&self, cx: &App) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for title in self.tab_labels(cx) {
            title.primary.hash(&mut h);
            title.secondary.hash(&mut h);
        }
        h.finish()
    }

    pub fn tab_title(&self, tab: &Tab, cx: &App) -> String {
        self.tab_title_parts(tab, cx).joined()
    }

    // Sample each shell once for the whole strip, even with duplicate folder names.
    fn tab_labels(&self, cx: &App) -> Vec<TitleParts> {
        let mut labels: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| {
                if let Some(name) = &tab.title {
                    return TitleParts::plain(name.clone());
                }
                tab.focused_pane()
                    .map(|p| p.read(cx).title_parts(cx))
                    .unwrap_or_else(|| TitleParts::plain("shell"))
            })
            .collect();
        crate::terminal::title::disambiguate(&mut labels);
        labels
    }

    pub fn tab_title_parts(&self, tab: &Tab, cx: &App) -> TitleParts {
        let Some(i) = self.tabs.iter().position(|t| t.id == tab.id) else {
            return TitleParts::plain("shell");
        };
        self.tab_labels(cx).swap_remove(i)
    }

    fn on_pane_event(
        &mut self,
        pane: Entity<TerminalView>,
        ev: &PaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pid = pane.entity_id();
        let Some(tab_ix) = self.tabs.iter().position(|t| t.root.contains(pid)) else {
            return;
        };
        match ev {
            PaneEvent::Focused => {
                let tab = &mut self.tabs[tab_ix];
                tab.focused = pid;
                if tab.zoomed.is_some() {
                    tab.zoomed = Some(pid);
                }
                if tab_ix != self.active {
                    self.active = tab_ix;
                }
                self.update_window_title(window, cx);
                cx.notify();
            }
            PaneEvent::TitleChanged => {
                if tab_ix == self.active {
                    self.update_window_title(window, cx);
                }
                cx.notify();
            }
            PaneEvent::Activity => {
                let background = tab_ix != self.active;
                // A new shell's startup chatter isn't "activity".
                let settled =
                    pane.read(cx).terminal.read(cx).started.elapsed() > Duration::from_millis(1500);
                if background && settled && !self.tabs[tab_ix].activity {
                    self.tabs[tab_ix].activity = true;
                    cx.notify();
                }
                // A command finished? Flag background tabs; announce long ones.
                let shell = pane
                    .read(cx)
                    .terminal
                    .read(cx)
                    .shell
                    .lock()
                    .map(|s| s.clone())
                    .unwrap_or_default();
                if pane.read(cx).seen_progress != shell.progress {
                    pane.update(cx, |v, _| v.seen_progress = shell.progress);
                    cx.notify();
                }
                let seen = pane.read(cx).seen_finished;
                if shell.finished > seen {
                    pane.update(cx, |v, _| v.seen_finished = shell.finished);
                    let ok = !matches!(
                        shell.last_status,
                        Some(crate::terminal::marks::Status::Failed(_))
                    );
                    let long = shell
                        .last_duration
                        .is_some_and(|d| d >= Duration::from_secs(10));
                    if background {
                        self.tabs[tab_ix].done = Some(ok);
                    }
                    // Away in another app: say so where you'll see it.
                    let notify = cx.global::<AppState>().settings.terminal.notify_finished;
                    if notify && long && !window.is_window_active() {
                        let t = pane.read(cx).terminal.read(cx);
                        let command = t
                            .last_command()
                            .map(|c| crate::terminal::title::condense(&c))
                            .filter(|c| !c.is_empty())
                            .unwrap_or_else(|| "Command".into());
                        let took = crate::terminal::marks::fmt_duration(
                            shell.last_duration.unwrap_or_default().as_millis() as u64,
                        );
                        let folder = t
                            .current_dir()
                            .map(|d| crate::terminal::title::folder_name(&d))
                            .unwrap_or_default();
                        let (title, detail) = match shell.last_status {
                            Some(crate::terminal::marks::Status::Failed(code)) => (
                                format!("{command} failed"),
                                format!("exit {code} after {took}"),
                            ),
                            _ => (format!("{command} finished"), format!("in {took}")),
                        };
                        let body = if folder.is_empty() {
                            detail
                        } else {
                            format!("{detail} · {folder}")
                        };
                        crate::notify::send(&title, &body);
                    }
                    if background && long {
                        let took = crate::terminal::marks::fmt_duration(
                            shell.last_duration.unwrap_or_default().as_millis() as u64,
                        );
                        let name = self.tab_title(&self.tabs[tab_ix], cx);
                        let msg = if ok {
                            format!("✓ Finished in {took} · tab {} “{name}”", tab_ix + 1)
                        } else {
                            format!("✕ Failed after {took} · tab {} “{name}”", tab_ix + 1)
                        };
                        self.toast(msg, !ok, cx);
                    }
                    cx.notify();
                }
            }
            PaneEvent::ContextMenu {
                position,
                link,
                line,
                target,
            } => {
                let click = menus::PaneClick {
                    position: *position,
                    link: link.clone(),
                    line: *line,
                    target: target.clone(),
                };
                self.terminal_menu(pane.clone(), click, window, cx);
            }
            PaneEvent::Toast(msg) => {
                let msg = msg.clone();
                self.toast(msg, false, cx);
            }
            PaneEvent::Bell => {
                if tab_ix != self.active {
                    self.tabs[tab_ix].bell = true;
                    cx.notify();
                }
            }
            PaneEvent::Exited => {
                let host = matches!(pane.read(cx).terminal.read(cx).kind, SessionKind::Host(_));
                let code = pane.read(cx).terminal.read(cx).exit_code;
                // Hosts stay open on failure so the error is readable.
                if host && code.is_some_and(|c| c != 0) {
                    cx.notify();
                    return;
                }
                self.remove_pane(pid, window, cx);
            }
            PaneEvent::Input(bytes) => {
                let tab = &self.tabs[tab_ix];
                if tab.broadcast && !bytes.is_empty() {
                    for other in tab
                        .root
                        .leaves()
                        .into_iter()
                        .filter(|l| l.entity_id() != pid)
                    {
                        other.update(cx, |v, cx| v.receive_broadcast(bytes, cx));
                    }
                }
            }
            PaneEvent::Pasted(text) => {
                let tab = &self.tabs[tab_ix];
                if tab.broadcast {
                    for other in tab
                        .root
                        .leaves()
                        .into_iter()
                        .filter(|l| l.entity_id() != pid)
                    {
                        other.update(cx, |v, cx| v.receive_broadcast_paste(text, cx));
                    }
                }
            }
            PaneEvent::ConfirmPaste(text) => {
                self.open_dialog(
                    DialogKind::ConfirmPaste {
                        pane: pane.downgrade(),
                        text: text.clone(),
                    },
                    window,
                    cx,
                );
            }
        }
    }

    /// The focused pane's longer side: split across it so both halves stay
    /// well shaped.
    fn longer_axis(&self, window: &Window) -> Axis {
        let view = window.viewport_size();
        let (w, h) = self
            .active_tab()
            .and_then(|t| t.root.share(t.focused))
            .unwrap_or((1.0, 1.0));
        if f32::from(view.width) * w >= f32::from(view.height) * h {
            Axis::Horizontal
        } else {
            Axis::Vertical
        }
    }

    fn split(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        // Splitting an SSH pane opens a local shell; reconnecting is one click away.
        self.split_with(axis, SessionKind::Local, window, cx);
    }

    pub fn open_host_in_split(&mut self, host: Host, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return self.open_host(host, window, cx);
        }
        self.split_with(
            Axis::Horizontal,
            SessionKind::Host(host.clone()),
            window,
            cx,
        );
        if let Some(pane) = self.focused_pane() {
            login_flow(pane, host, cx);
        }
    }

    fn split_with(
        &mut self,
        axis: Axis,
        kind: SessionKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let target = tab.focused;
        let cwd = self.focused_cwd(cx);
        let Some(pane) = self.spawn_pane(kind, cwd, window, cx) else {
            return;
        };
        let tab = &mut self.tabs[self.active];
        tab.zoomed = None;
        tab.root.split(target, axis, pane.clone());
        tab.focused = pane.entity_id();
        tab.sync_split_flags(cx);
        window.focus(&pane.focus_handle(cx));
        cx.notify();
    }

    fn remove_pane(&mut self, pid: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab_ix) = self.tabs.iter().position(|t| t.root.contains(pid)) else {
            return;
        };
        self.subs.retain(|(id, _)| *id != pid);
        let tab = &mut self.tabs[tab_ix];
        let lost_focus = tab.focused == pid;
        if tab.zoomed == Some(pid) {
            tab.zoomed = None;
        }
        // Pick the neighbour to focus before removing.
        let leaves = tab.root.leaves();
        let idx = leaves
            .iter()
            .position(|l| l.entity_id() == pid)
            .unwrap_or(0);
        if !tab.root.remove(pid) {
            self.close_tab_at(tab_ix, window, cx);
            return;
        }
        tab.sync_split_flags(cx);
        let leaves = tab.root.leaves();
        // Closing a background shell must not steal keyboard focus.
        let next = leaves
            .iter()
            .find(|p| p.entity_id() == tab.focused)
            .or_else(|| leaves.get(idx.saturating_sub(1)))
            .or(leaves.first())
            .cloned();
        if let Some(n) = next {
            tab.focused = n.entity_id();
            if leaves.len() == 1 {
                tab.zoomed = None;
                tab.broadcast = false;
            }
            if lost_focus && tab_ix == self.active && self.overlay.is_none() {
                window.focus(&n.focus_handle(cx));
            }
        }
        cx.notify();
    }

    fn close_window(&self, window: &mut Window, cx: &mut Context<Self>) {
        crate::save_session_before_close(self, window, cx);
        window.remove_window();
    }

    fn close_tab_at(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(ix);
        let ids: Vec<EntityId> = tab.root.leaves().iter().map(|l| l.entity_id()).collect();
        self.subs.retain(|(id, _)| !ids.contains(id));
        if self.tabs.is_empty() {
            self.close_window(window, cx);
            return;
        }
        // A tab closing in the background leaves the keyboard, and an open
        // search, where they are.
        if ix != self.active {
            if ix < self.active {
                self.active -= 1;
            }
            cx.notify();
            return;
        }
        self.active = self.active.saturating_sub(1);
        self.activate_tab(self.active, window, cx);
    }

    fn running_in(&self, panes: &[Entity<TerminalView>], cx: &App) -> Vec<String> {
        panes
            .iter()
            .filter_map(|p| {
                let t = p.read(cx).terminal.read(cx);
                t.has_running_process().then(|| t.label().to_string())
            })
            .collect()
    }

    pub fn request_close_pane(
        &mut self,
        pid: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pane) = self
            .tabs
            .iter()
            .flat_map(|t| t.root.leaves())
            .find(|l| l.entity_id() == pid)
        else {
            return;
        };
        let confirm = cx
            .global::<AppState>()
            .settings
            .terminal
            .confirm_close_running;
        let running = self.running_in(&[pane], cx);
        if confirm && !running.is_empty() {
            self.open_dialog(
                DialogKind::ConfirmClosePane { pane: pid, running },
                window,
                cx,
            );
        } else {
            self.remove_pane(pid, window, cx);
        }
    }

    pub fn request_close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(ix) else { return };
        let confirm = cx
            .global::<AppState>()
            .settings
            .terminal
            .confirm_close_running;
        let running = self.running_in(&tab.root.leaves(), cx);
        if confirm && !running.is_empty() {
            let id = tab.id;
            self.open_dialog(
                DialogKind::ConfirmCloseTab {
                    tab_id: id,
                    running,
                },
                window,
                cx,
            );
        } else {
            self.close_tab_at(ix, window, cx);
        }
    }

    pub fn close_tab_by_id(&mut self, tab_id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|t| t.id == tab_id) {
            self.close_tab_at(ix, window, cx);
        }
    }

    pub fn force_close_pane(&mut self, pid: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        self.remove_pane(pid, window, cx);
    }

    /// Keyboard resize: 5% of the split per press.
    fn resize_pane(&mut self, axis: Axis, dir: f32, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let target = tab.focused;
        if tab.root.nudge(target, axis, dir, 0.05) {
            cx.notify();
        }
    }

    fn focus_dir(&mut self, dir: Dir, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        // A zoomed terminal's bounds cover its neighbours. Use the real
        // split proportions until the whole tree is laid out again.
        let mut rects = Vec::new();
        if tab.zoomed.is_some() {
            overview::pane_rects(&tab.root, [0., 0., 1., 1.], &mut rects);
        }
        let bounds_of = |p: &Entity<TerminalView>| {
            if let Some((_, [x, y, w, h])) = rects.iter().find(|(id, _)| *id == p.entity_id()) {
                let size = window.viewport_size();
                gpui::Bounds::new(
                    gpui::point(size.width * *x, size.height * *y),
                    gpui::size(size.width * *w, size.height * *h),
                )
            } else {
                p.read(cx).layout.bounds
            }
        };
        if let Some(n) = tab.root.neighbor(tab.focused, dir, &bounds_of) {
            self.select_pane(&n, window, cx);
        }
    }

    fn select_pane(
        &mut self,
        pane: &Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = &mut self.tabs[self.active];
        tab.focused = pane.entity_id();
        if tab.zoomed.is_some() {
            tab.zoomed = Some(tab.focused);
        }
        window.focus(&pane.focus_handle(cx));
        self.update_window_title(window, cx);
        cx.notify();
    }

    fn focus_cycle(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let leaves = tab.root.leaves();
        if leaves.len() < 2 {
            return;
        }
        let i = leaves
            .iter()
            .position(|l| l.entity_id() == tab.focused)
            .unwrap_or(0);
        let n = leaves.len();
        let next = if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        };
        self.select_pane(&leaves[next], window, cx);
    }

    // ── overlays ──────────────────────────────────────────────────────────
    /// Whether the library sits beside the terminal, rather than over it.
    fn library_docks(cx: &gpui::App) -> bool {
        cx.global::<AppState>().settings.appearance.library_docked
    }

    /// The library is up and has the keyboard to itself.
    pub fn library_floats(&self, cx: &gpui::App) -> bool {
        self.sidebar.is_some() && !Self::library_docks(cx)
    }

    /// What the docked library was left showing.
    fn docked_panel(&self, cx: &gpui::App) -> Option<SidebarPanel> {
        let a = &cx.global::<AppState>().settings.appearance;
        match a.library_open.as_str() {
            _ if !a.library_docked => None,
            "scripts" => Some(SidebarPanel::Scripts),
            "hosts" => Some(SidebarPanel::Hosts),
            _ => None,
        }
    }

    /// Docked, what it shows is remembered, as Moon's is.
    fn remember_library(&self, cx: &mut Context<Self>) {
        if !Self::library_docks(cx) || self.dropdown {
            return;
        }
        let open = match self.sidebar {
            Some(SidebarPanel::Scripts) => "scripts",
            Some(SidebarPanel::Hosts) => "hosts",
            None => "",
        };
        if cx.global::<AppState>().settings.appearance.library_open != open {
            AppState::update_settings(cx, |s| s.appearance.library_open = open.into());
        }
    }

    /// Dock the library beside the terminal, or float it over.
    pub fn set_library_docked(docked: bool, cx: &mut gpui::App) {
        AppState::update_settings(cx, |s| {
            let a = &mut s.appearance;
            a.library_docked = docked;
            // Docking shows it, so the choice can be seen.
            if docked && a.library_open.is_empty() {
                a.library_open = "scripts".into();
            }
        });
    }

    /// The setting changed (here or in another window): a docked library
    /// comes up as it was left, and a floating one waits to be asked for.
    fn sync_library(&mut self, cx: &gpui::App) {
        let docked = Self::library_docks(cx);
        if self.library_docked != docked {
            self.library_docked = docked;
            self.sidebar = self.docked_panel(cx);
        }
    }

    /// Show the library on `panel`, or hide it if it's already showing.
    pub fn toggle_library(
        &mut self,
        panel: Option<SidebarPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Docked with no room for it: the palette lists the same things.
        if Self::library_docks(cx) && sidebar::dock(self, window, cx).is_none() {
            let mode = match panel {
                Some(SidebarPanel::Hosts) => PaletteMode::Hosts,
                _ => PaletteMode::Commands,
            };
            self.open_palette(mode, window, cx);
            return;
        }
        match (self.sidebar, panel) {
            (Some(open), Some(want)) if open != want => {
                self.open_library(want, window, cx);
            }
            (Some(_), _) => self.hide_library(window, cx),
            (None, want) => self.open_library(want.unwrap_or(SidebarPanel::Scripts), window, cx),
        }
    }

    pub fn open_library(
        &mut self,
        panel: SidebarPanel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar = Some(panel);
        self.library_sel = 0;
        self.sidebar_filter.update(cx, |f, cx| f.set_text("", cx));
        window.focus(&self.sidebar_filter.focus_handle(cx));
        self.remember_library(cx);
        cx.notify();
    }

    /// Done with the library: floating, it closes; docked, it stays and the
    /// terminal gets the keyboard back.
    pub fn close_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.library_floats(cx) {
            self.sidebar = None;
        }
        if self.overlay.is_none() {
            if let Some(p) = self.focused_pane() {
                window.focus(&p.focus_handle(cx));
            }
        }
        cx.notify();
    }

    /// Put the library away, docked or floating.
    pub fn hide_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar = None;
        self.remember_library(cx);
        self.close_library(window, cx);
    }

    /// Something else takes the window over: a floating library goes.
    pub fn stow_library(&mut self, cx: &gpui::App) {
        if self.library_floats(cx) {
            self.sidebar = None;
        }
    }

    pub fn open_palette(&mut self, mode: PaletteMode, window: &mut Window, cx: &mut Context<Self>) {
        self.stow_library(cx);
        let weak = cx.entity().downgrade();
        let palette = cx.new(|cx| PaletteView::new(weak, mode, window, cx));
        self._overlay_sub = Some(cx.subscribe_in(
            &palette,
            window,
            |this, _, _: &OverlayClosed, window, cx| {
                this.close_overlay(window, cx);
            },
        ));
        self.overlay = Some(Overlay::Palette(palette));
        cx.notify();
    }

    pub fn open_dialog(&mut self, kind: DialogKind, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let dialog = cx.new(|cx| Dialog::new(weak, kind, window, cx));
        self._overlay_sub =
            Some(
                cx.subscribe_in(&dialog, window, |this, _, _: &OverlayClosed, window, cx| {
                    this.close_overlay(window, cx);
                }),
            );
        self.overlay = Some(Overlay::Dialog(dialog));
        cx.notify();
    }

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stow_library(cx);
        let weak = cx.entity().downgrade();
        let view = cx.new(|cx| SettingsView::new(weak, window, cx));
        self._overlay_sub =
            Some(
                cx.subscribe_in(&view, window, |this, _, _: &OverlayClosed, window, cx| {
                    this.close_overlay(window, cx);
                }),
            );
        self.overlay = Some(Overlay::Settings(view));
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Overlay::Palette(p)) = &self.overlay {
            p.update(cx, |p, cx| p.restore_theme(cx));
        }
        self.overlay = None;
        self._overlay_sub = None;
        if let Some(o) = &self.overview {
            window.focus(&o.focus);
        } else if self.library_floats(cx) {
            // Back to the library after editing one of its items.
            window.focus(&self.sidebar_filter.focus_handle(cx));
        } else if let Some(p) = self.focused_pane() {
            window.focus(&p.focus_handle(cx));
        }
        cx.notify();
    }

    // ── scripts & hosts ───────────────────────────────────────────────────
    pub fn run_script(&mut self, script: Script, window: &mut Window, cx: &mut Context<Self>) {
        if !script.params().is_empty() || script.confirm {
            self.open_dialog(DialogKind::RunScript(script), window, cx);
        } else {
            let body = script.body.clone();
            self.execute_script_text(&script, body, window, cx);
        }
    }

    /// Send rendered script text to the focused pane (or every pane when
    /// broadcasting).
    pub fn execute_script_text(
        &mut self,
        script: &Script,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let targets: Vec<_> = if tab.broadcast {
            tab.root.leaves()
        } else {
            tab.focused_pane().into_iter().collect()
        };
        let text = text.trim_end_matches(['\n', '\r']).to_string();
        for pane in &targets {
            pane.update(cx, |v, cx| {
                let t = v.terminal.read(cx);
                if text.contains('\n') {
                    if script.run {
                        // Send line by line so each command executes in order.
                        let mut bytes = text.replace("\r\n", "\n").replace('\n', "\r").into_bytes();
                        bytes.push(b'\r');
                        t.input(bytes);
                    } else {
                        t.paste(&text);
                    }
                } else {
                    let mut bytes = text.clone().into_bytes();
                    if script.run {
                        bytes.push(b'\r');
                    }
                    t.input(bytes);
                }
                cx.notify();
            });
        }
        cx.global_mut::<AppState>().scripts.bump(&script.id);
        AppState::save_scripts(cx);
        if let Some(p) = self.focused_pane() {
            window.focus(&p.focus_handle(cx));
        }
    }

    pub fn edit_script(
        &mut self,
        script: Option<Script>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_dialog(DialogKind::EditScript(script), window, cx);
    }

    pub fn edit_host(&mut self, host: Option<Host>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dialog(DialogKind::EditHost(host), window, cx);
    }

    // ── find ──────────────────────────────────────────────────────────────
    /// Open find with `text` as the query.
    pub fn find_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_find(window, cx);
        if let Some(f) = self.find.clone() {
            f.update(cx, |i, cx| i.set_text(text, cx));
        }
    }

    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = &self.find {
            f.update(cx, |i, cx| i.select_all_text(cx));
            window.focus(&f.focus_handle(cx));
            return;
        }
        let prev = self
            .focused_pane()
            .and_then(|p| p.read(cx).search_query.clone())
            .unwrap_or_default();
        let input = cx.new(|cx| {
            let mut i = TextInput::new(cx, "Find in scrollback").with_text(prev);
            i.select_all_text(cx);
            i
        });
        self._find_sub =
            Some(
                cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, _w, cx| {
                    let q = input.read(cx).text().to_string();
                    if let Some(p) = this.focused_pane() {
                        match ev {
                            InputEvent::Changed => p.update(cx, |v, cx| v.set_search(&q, cx)),
                            InputEvent::Submit => {
                                p.update(cx, |v, cx| v.search_step(Direction::Left, cx))
                            }
                        }
                    }
                    cx.notify();
                }),
            );
        window.focus(&input.focus_handle(cx));
        self.find = Some(input);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            self._find_sub = None;
            for tab in &self.tabs {
                for p in tab.root.leaves() {
                    p.update(cx, |v, cx| v.clear_search(cx));
                }
            }
            if let Some(p) = self.focused_pane().filter(|_| self.overlay.is_none()) {
                window.focus(&p.focus_handle(cx));
            }
            cx.notify();
        }
    }

    // ── rendering ─────────────────────────────────────────────────────────
    #[allow(clippy::too_many_arguments)]
    fn render_node(
        &self,
        node: &PaneNode,
        path: Vec<usize>,
        tab_ix: usize,
        multi: bool,
        broadcast: bool,
        look: PaneLook,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = ui::palette(cx);
        match node {
            PaneNode::Leaf(view) => {
                let focused = self.tabs[tab_ix].focused == view.entity_id();
                let ring = if broadcast {
                    Some(p.accent)
                } else if multi && focused {
                    Some(p.accent_line)
                } else {
                    None
                };
                let r = px(look.radius);
                let headers = cx
                    .global::<AppState>()
                    .settings
                    .appearance
                    .pane_headers
                    .clone();
                let show_header = self.tabs[tab_ix].zoomed.is_some()
                    || match headers.as_str() {
                        "always" => true,
                        "never" => false,
                        _ => multi,
                    };
                div()
                    .size_full()
                    .relative()
                    .rounded(r)
                    .when(show_header, |d| {
                        d.flex()
                            .flex_col()
                            .bg(p.terminal)
                            .overflow_hidden()
                            .child(self.pane_header(view, tab_ix, focused, broadcast, multi, cx))
                    })
                    .when(look.cards && ring.is_some(), |d| {
                        // Soft accent glow around the pane that has the keyboard.
                        d.shadow(vec![gpui::BoxShadow {
                            color: p.accent.opacity(if broadcast { 0.22 } else { 0.14 }),
                            offset: gpui::point(px(0.), px(0.)),
                            blur_radius: px(14.),
                            spread_radius: px(0.),
                        }])
                    })
                    .child(div().flex_1().min_h_0().size_full().child(view.clone()))
                    .when(look.cards || ring.is_some(), |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(r)
                                .border_1()
                                .border_color(ring.unwrap_or(p.line)),
                        )
                    })
                    .into_any_element()
            }
            PaneNode::Split {
                axis,
                children,
                ratios,
                bounds,
            } => {
                let horizontal = *axis == Axis::Horizontal;
                let cell = bounds.clone();
                let mut container = div()
                    .size_full()
                    .relative()
                    .flex()
                    .when(!horizontal, |d| d.flex_col())
                    .child(
                        canvas(move |b, _, _| cell.set(b), |_, _, _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    );
                let n = children.len();
                for (i, child) in children.iter().enumerate() {
                    let mut child_path = path.clone();
                    child_path.push(i);
                    let ratio = ratios.get(i).copied().unwrap_or(1.0 / n as f32);
                    container = container.child(
                        div()
                            .flex_basis(relative(ratio))
                            .flex_grow()
                            .flex_shrink()
                            .min_w(px(40.))
                            .min_h(px(30.))
                            .when(!look.cards, |d| d.overflow_hidden())
                            .child(self.render_node(
                                child, child_path, tab_ix, multi, broadcast, look, cx,
                            )),
                    );
                    if i + 1 < n {
                        let drag_path = path.clone();
                        let dragging = self
                            .drag
                            .as_ref()
                            .is_some_and(|d| d.tab == tab_ix && d.path == path && d.index == i);
                        let group = SharedString::from(format!("divider-{tab_ix}-{path:?}-{i}"));
                        let size = if look.cards { look.gap } else { 1.0 };
                        container = container.child(
                            div()
                                .id(group.clone())
                                .group(group.clone())
                                .flex_none()
                                .relative()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(horizontal, |d| d.w(px(size)).h_full().cursor_col_resize())
                                .when(!horizontal, |d| d.h(px(size)).w_full().cursor_row_resize())
                                .when(!look.cards, |d| {
                                    d.bg(if dragging { p.accent_line } else { p.line })
                                        .hover(|s| s.bg(p.accent_line))
                                })
                                // Cards: a short grip that lights up on hover / drag.
                                .when(look.cards, |d| {
                                    d.child(
                                        div()
                                            .rounded(px(1.5))
                                            .when(horizontal, |d| d.w(px(3.)).h(px(36.)))
                                            .when(!horizontal, |d| d.h(px(3.)).w(px(36.)))
                                            .bg(if dragging {
                                                p.accent
                                            } else {
                                                gpui::transparent_black()
                                            })
                                            .group_hover(group.clone(), |s| s.bg(p.accent_line)),
                                    )
                                })
                                .when(broadcast && !dragging, |d| {
                                    let accent = p.accent;
                                    d.child(
                                        canvas(
                                            |_, _, _| (),
                                            move |b, _, window, cx| {
                                                ui::dotmatrix::paint_signal(
                                                    b, horizontal, accent, window, cx,
                                                )
                                            },
                                        )
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .size_full(),
                                    )
                                })
                                // Wider invisible grab area.
                                .child(
                                    div()
                                        .absolute()
                                        .when(horizontal, |d| {
                                            d.top_0().bottom_0().left(px(-3.)).right(px(-3.))
                                        })
                                        .when(!horizontal, |d| {
                                            d.left_0().right_0().top(px(-3.)).bottom(px(-3.))
                                        }),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                                        if ev.click_count >= 2 {
                                            if let Some(t) = this.tabs.get_mut(tab_ix) {
                                                t.root.equalize();
                                            }
                                        } else {
                                            this.drag = Some(Drag {
                                                tab: tab_ix,
                                                path: drag_path.clone(),
                                                index: i,
                                            });
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        );
                    }
                }
                container.into_any_element()
            }
        }
    }

    /// A pane's slim header: state dot, name, where it is, and hover actions.
    fn pane_header(
        &self,
        view: &Entity<TerminalView>,
        tab_ix: usize,
        focused: bool,
        broadcast: bool,
        multi: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = ui::palette(cx);
        let pid = view.entity_id();
        let v = view.read(cx);
        let t = v.terminal.read(cx);
        let running = t
            .shell
            .lock()
            .map(|s| s.running_since.is_some())
            .unwrap_or(false);
        let (dot, place) = match &t.kind {
            SessionKind::Host(h) => (
                Some(if t.exited { p.err } else { p.ok }),
                format!("{} · {}", h.subtitle(), h.protocol.label().to_lowercase()),
            ),
            SessionKind::Local => (
                if t.exited {
                    Some(p.err)
                } else if running {
                    Some(p.accent)
                } else {
                    None
                },
                t.current_dir().map(|d| short_path(&d)).unwrap_or_default(),
            ),
        };
        let title = v.title(cx);
        let zoomed = self.tabs[tab_ix].zoomed == Some(pid);
        let place = if place == title {
            String::new()
        } else {
            compact_path(&place)
        };
        let number = multi
            .then(|| {
                self.tabs
                    .get(tab_ix)
                    .and_then(|t| t.root.leaves().iter().position(|l| l.entity_id() == pid))
                    .map(|i| i + 1)
            })
            .flatten();
        let group = SharedString::from(format!("pane-head-{pid:?}"));
        let act = |id: String, i: Icon, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(id))
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|s| s.bg(p.hover))
                .child(ui::icon(i, 11., p.fg_dim))
                .tooltip(match i {
                    Icon::SplitRight => ui::tip_for("Split right", "split_right", cx),
                    Icon::SplitDown => ui::tip_for("Split down", "split_down", cx),
                    Icon::Zoom => ui::tip_for("Zoom pane", "toggle_zoom_pane", cx),
                    _ => ui::tip_for("Close pane", "close_pane", cx),
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, w, cx| {
                    // Closing a neighbour shouldn't change the input target.
                    if !matches!(i, Icon::Close) {
                        if let Some(tab) = this.tabs.get_mut(tab_ix) {
                            tab.focused = pid;
                            if let Some(target) = tab.focused_pane() {
                                w.focus(&target.focus_handle(cx));
                            }
                        }
                    }
                    match i {
                        Icon::SplitRight => this.split(Axis::Horizontal, w, cx),
                        Icon::SplitDown => this.split(Axis::Vertical, w, cx),
                        Icon::Zoom => w.dispatch_action(Box::new(ToggleZoomPane), cx),
                        _ => this.request_close_pane(pid, w, cx),
                    }
                }))
        };
        let busy = t.busy();
        let dot_el = dot.map(|c| {
            if running && matches!(t.kind, SessionKind::Local) {
                ui::dot_matrix(
                    SharedString::from(format!("pane-busy-{pid:?}")),
                    ui::DotPattern::Orbit,
                    3,
                    10.,
                    c,
                )
                .active(busy == crate::terminal::session::Busy::Working)
                .into_any_element()
            } else {
                div().size(px(6.)).rounded(px(3.)).bg(c).into_any_element()
            }
        });
        div()
            .id(SharedString::from(format!("pane-header-{pid:?}")))
            .group(group.clone())
            .h(px(26.))
            .when(focused, |d| d.bg(p.accent.opacity(0.055)))
            .flex_none()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(7.))
            .border_b_1()
            .border_color(if focused {
                p.accent.opacity(0.20)
            } else {
                p.line.opacity(0.7)
            })
            .text_size(px(11.5))
            .when_some(number, |d, n| {
                d.child(
                    div()
                        .flex_none()
                        .min_w(px(16.))
                        .h(px(16.))
                        .rounded(px(4.))
                        .flex()
                        .px(px(3.))
                        .items_center()
                        .justify_center()
                        .bg(if focused {
                            p.accent.opacity(0.16)
                        } else {
                            p.hover
                        })
                        .font_family(ui::mono_font(cx))
                        .text_size(px(10.5))
                        .text_color(if focused { p.accent } else { p.fg_dim })
                        .child(n.to_string()),
                )
            })
            .children(dot_el)
            .child(
                div()
                    .min_w_0()
                    .flex_shrink()
                    .max_w(px(200.))
                    .truncate()
                    .text_color(if focused { p.fg } else { p.fg_dim })
                    .child(title),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(p.fg_faint)
                    .child(place),
            )
            .when(zoomed, |d| {
                d.child(
                    div()
                        .id("restore-panes")
                        .occlude()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .h(px(19.))
                        .px(px(7.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .bg(p.accent.opacity(0.11))
                        .text_color(p.accent)
                        .hover(|s| s.bg(p.accent.opacity(0.2)))
                        .child(ui::icon(Icon::Zoom, 11., p.accent))
                        .child(format!(
                            "Zoomed · {} of {}",
                            number.unwrap_or(1),
                            self.tabs[tab_ix].leaves_count()
                        ))
                        .tooltip(ui::tip_for("Restore panes", "toggle_zoom_pane", cx))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleZoomPane), cx)),
                )
            })
            .when(broadcast, |d| {
                d.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(10.5))
                        .text_color(p.accent)
                        .child(ui::icon(Icon::Broadcast, 10., p.accent))
                        .child("broadcast"),
                )
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(1.))
                    .invisible()
                    .group_hover(group, |s| s.visible())
                    .child(act(format!("ph-sr-{pid:?}"), Icon::SplitRight, cx))
                    .child(act(format!("ph-sd-{pid:?}"), Icon::SplitDown, cx))
                    .when(multi && !zoomed, |d| {
                        d.child(act(format!("ph-zoom-{pid:?}"), Icon::Zoom, cx))
                    })
                    .child(act(format!("ph-close-{pid:?}"), Icon::Close, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, w, cx| {
                    if let Some(tab) = this.tabs.get_mut(tab_ix) {
                        tab.focused = pid;
                    }
                    if let Some(p) = this.focused_pane() {
                        w.focus(&p.focus_handle(cx));
                    }
                    if multi && ev.click_count == 2 {
                        w.dispatch_action(Box::new(ToggleZoomPane), cx);
                    }
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    fn on_drag_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else { return };
        if ev.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let Some(tab) = self.tabs.get_mut(drag.tab) else {
            return;
        };
        let Some(PaneNode::Split {
            axis,
            ratios,
            bounds,
            ..
        }) = tab.root.split_at_path(&drag.path)
        else {
            return;
        };
        let b = bounds.get();
        let (pos, start, len) = match axis {
            Axis::Horizontal => (ev.position.x, b.left(), b.size.width),
            Axis::Vertical => (ev.position.y, b.top(), b.size.height),
        };
        if len <= px(1.) {
            return;
        }
        let frac = (pos - start) / len;
        let i = drag.index;
        if i + 1 >= ratios.len() {
            return;
        }
        let before: f32 = ratios[..i].iter().sum();
        let pair = ratios[i] + ratios[i + 1];
        let new_i = panes::clamp_split(frac - before, pair);
        ratios[i] = new_i;
        ratios[i + 1] = pair - new_i;
        cx.notify();
    }

    fn on_drag_end(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    fn render_panes(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = self.tabs.get(self.active) else {
            return div().into_any_element();
        };
        let look = PaneLook::from(&cx.global::<AppState>().settings.appearance);
        let leaves = tab.root.leaves();
        let multi = leaves.len() > 1;
        let broadcast = tab.broadcast && multi;
        let body = if let Some(z) = tab.zoomed.and_then(|id| tab.root.find(id)) {
            // Use the regular pane header for restore, outside the terminal grid.
            self.render_node(
                &PaneNode::Leaf(z.clone()),
                vec![],
                self.active,
                multi,
                broadcast,
                look,
                cx,
            )
        } else {
            self.render_node(&tab.root, vec![], self.active, multi, broadcast, look, cx)
        };
        // Flush, or `gap` round the cards and `top` under the title bar.
        let spacing = ui::chrome::Spacing::of(look.gap);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .relative()
            .px(px(spacing.gap))
            .pb(px(spacing.gap))
            .pt(px(spacing.top))
            .when(look.cards, |d| d.gap(px(look.gap)))
            .when(broadcast, |d| {
                let names: Vec<String> = leaves
                    .iter()
                    .enumerate()
                    .map(|(i, l)| format!("{} · {}", i + 1, l.read(cx).title(cx)))
                    .collect();
                d.child(statusbar::broadcast_banner(names, look.cards, cx))
            })
            .child(div().flex_1().min_h_0().relative().child(body).when_some(
                self.find.clone(),
                |d, f| {
                    let (cur, total) = self
                        .focused_pane()
                        .map(|p| p.read(cx).search_status())
                        .unwrap_or((0, 0));
                    d.child(self.render_find_bar(f, cur, total, window, cx))
                },
            ))
            .into_any_element()
    }

    fn render_find_bar(
        &self,
        input: Entity<TextInput>,
        cur: usize,
        total: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = ui::palette(cx);
        let empty = input.read(cx).text().is_empty();
        div()
            .absolute()
            .top(px(10.))
            .right(px(14.))
            .w(px(340.))
            .h(px(34.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(10.))
            .bg(p.panel)
            .border_1()
            .border_color(p.line_strong)
            .shadow(vec![gpui::BoxShadow {
                color: p.shadow,
                offset: gpui::point(px(0.), px(6.)),
                blur_radius: px(18.),
                spread_radius: px(0.),
            }])
            .key_context("Overlay FindBar")
            .on_action(cx.listener(|this, _: &Dismiss, w, cx| this.close_find(w, cx)))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                if let Some(p) = this.focused_pane() {
                    p.update(cx, |v, cx| v.search_step(Direction::Left, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                if let Some(p) = this.focused_pane() {
                    p.update(cx, |v, cx| v.search_step(Direction::Right, cx));
                }
            }))
            .child(ui::icon(Icon::Search, 14., p.fg_dim))
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.5))
                    .text_color(p.fg)
                    .child(input),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_family(ui::mono_font(cx))
                    .text_color(if total == 0 && !empty {
                        p.err
                    } else {
                        p.fg_dim
                    })
                    .child(if empty {
                        String::new()
                    } else if total == 0 {
                        "no results".into()
                    } else {
                        format!("{cur}/{total}")
                    }),
            )
            .child(
                ui::icon_button("find-prev", Icon::ArrowUp, false, cx)
                    .tooltip(ui::tip_for("Previous match", "find_previous", cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.focused_pane() {
                            p.update(cx, |v, cx| v.search_step(Direction::Left, cx));
                        }
                    })),
            )
            .child(
                ui::icon_button("find-next", Icon::ArrowDown, false, cx)
                    .tooltip(ui::tip_for("Next match", "find_next", cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.focused_pane() {
                            p.update(cx, |v, cx| v.search_step(Direction::Right, cx));
                        }
                    })),
            )
            .child(
                ui::icon_button("find-close", Icon::Close, false, cx)
                    .tooltip(ui::tip("Close", Some("Esc".into())))
                    .on_click(cx.listener(|this, _, w, cx| this.close_find(w, cx))),
            )
    }

    fn render_toasts(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = ui::palette(cx);
        let max_width = px((f32::from(window.viewport_size().width) - 40.0).clamp(0.0, 420.0));
        div()
            .absolute()
            .bottom(px(22.))
            .right(px(20.))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(8.))
            .children(self.toasts.iter().map(|t| {
                let id = t.id;
                let hovered = self.hovered_toast == Some(id);
                let done = ["Copied", "Opened", "Added", "Saved", "Deleted", "Installed"]
                    .iter()
                    .any(|w| t.message.starts_with(w));
                let tone = if t.error { p.err } else { p.accent };
                // Countdown: a hairline that drains; hidden while hovered
                // (the toast waits for you then).
                let countdown = (!hovered).then(|| {
                    use gpui::AnimationExt;
                    div()
                        .absolute()
                        .bottom_0()
                        .left(px(10.))
                        .right(px(10.))
                        .h(px(1.5))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(tone.opacity(0.55))
                                .with_animation(
                                    SharedString::from(format!("toast-life-{id}")),
                                    gpui::Animation::new(Duration::from_millis(t.ttl_ms)),
                                    |d, t| d.w(gpui::relative(1.0 - t)),
                                ),
                        )
                });
                let toast = div()
                    .id(SharedString::from(format!("toast-{id}")))
                    .relative()
                    .overflow_hidden()
                    .max_w(max_width)
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(10.))
                    .bg(p.panel_2)
                    .border_1()
                    .border_color(if t.error {
                        p.err.opacity(0.5)
                    } else {
                        p.line_strong
                    })
                    .text_size(px(12.))
                    .text_color(p.fg)
                    .shadow(vec![gpui::BoxShadow {
                        color: p.shadow,
                        offset: gpui::point(px(0.), px(6.)),
                        blur_radius: px(18.),
                        spread_radius: px(0.),
                    }])
                    .when(t.error, |d| {
                        d.child(ui::icon(Icon::Warning, 14., p.err).flex_none())
                    })
                    .when(done && !t.error, |d| {
                        d.child(ui::icon(Icon::Check, 13., p.ok).flex_none())
                    })
                    .child(
                        div()
                            .flex_initial()
                            .min_w_0()
                            .whitespace_normal()
                            .child(t.message.clone()),
                    )
                    .children(countdown)
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        let now = if *over { Some(id) } else { None };
                        if this.hovered_toast != now && (*over || this.hovered_toast == Some(id)) {
                            this.hovered_toast = now;
                            if !*over {
                                // About this long is left once the pointer goes.
                                if let Some(t) = this.toasts.iter_mut().find(|t| t.id == id) {
                                    t.ttl_ms = 1200;
                                }
                            }
                            cx.notify();
                        }
                    }))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toasts.retain(|t| t.id != id);
                        cx.notify();
                    }));
                ui::animate_in(
                    toast,
                    SharedString::from(format!("toast-in-{id}")),
                    220,
                    |d, t| d.opacity(t).mr(px(-16.0 * (1.0 - t))),
                )
            }))
    }
}

impl Tab {
    fn leaves_count(&self) -> usize {
        self.root.leaves().len()
    }

    /// Tell panes whether they share the tab (for unfocused dimming).
    fn sync_split_flags(&self, cx: &mut App) {
        let leaves = self.root.leaves();
        let split = leaves.len() > 1;
        for l in leaves {
            l.update(cx, |v, cx| {
                if v.in_split != split {
                    v.in_split = split;
                    cx.notify();
                }
            });
        }
    }
}

impl Workspace {
    /// Open something handed to Orbit by the OS: `ssh://user@host:port`,
    /// `telnet://host:port`, a folder (new tab there) or a script file.
    pub fn open_url(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        // When Orbit was launched *by* this open, replace the untouched
        // startup tab instead of leaving it behind.
        let pristine = (self.tabs.len() == 1)
            .then(|| self.tabs[0].root.leaves())
            .filter(|l| l.len() == 1)
            .and_then(|l| l.into_iter().next())
            .filter(|p| {
                let v = p.read(cx);
                !v.touched && v.terminal.read(cx).started.elapsed() < Duration::from_secs(5)
            })
            .map(|_| self.tabs[0].id);
        let before = self.tabs.len();
        self.open_url_inner(url, window, cx);
        if let Some(id) = pristine.filter(|_| self.tabs.len() > before) {
            self.close_tab_by_id(id, window, cx);
        }
    }

    fn open_url_inner(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let decode = |s: &str| -> String {
            let mut out = Vec::new();
            let b = s.as_bytes();
            let mut i = 0;
            while i < b.len() {
                if b[i] == b'%' {
                    // `get`: what follows may not be whole characters.
                    let hex = s.get(i + 1..i + 3);
                    if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                }
                out.push(b[i]);
                i += 1;
            }
            String::from_utf8_lossy(&out).into_owned()
        };
        let link_host = |rest: &str, protocol| {
            univrs_core::hosts::parse_target(rest.trim_end_matches('/')).map(|mut h| {
                h.protocol = protocol;
                h
            })
        };
        let host = if let Some(rest) = url.strip_prefix("ssh://") {
            Some(link_host(rest, univrs_core::hosts::Protocol::Ssh))
        } else {
            url.strip_prefix("telnet://")
                .map(|rest| link_host(rest, univrs_core::hosts::Protocol::Telnet))
        };
        if let Some(host) = host {
            match host {
                Ok(host) => self.open_host(host, window, cx),
                Err(e) => self.toast(e, true, cx),
            }
        } else {
            // file:// URLs (Finder) or plain paths (command line, Explorer).
            let path = match url.strip_prefix("file://") {
                Some(p) => PathBuf::from(decode(p.trim_start_matches("localhost"))),
                None => {
                    let p = PathBuf::from(url);
                    std::fs::canonicalize(&p)
                        .map(|c| {
                            // Strip the \\?\ prefix Windows adds.
                            let s = c.to_string_lossy().into_owned();
                            PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
                        })
                        .unwrap_or(p)
                }
            };
            if path.is_dir() {
                self.new_tab(SessionKind::Local, Some(path), window, cx);
            } else if path.is_file() {
                let dir = path.parent().map(|p| p.to_path_buf());
                self.new_tab(SessionKind::Local, dir, window, cx);
                if let Some(p) = self.focused_pane() {
                    let quoted = format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
                    send_when_quiet(p, quoted, cx);
                }
            }
        }
    }

    /// Drive the UI for snapshots / smoke tests (see main.rs).
    pub fn demo_step(&mut self, step: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = step.strip_prefix("type:") {
            if let Some(p) = self.focused_pane() {
                let text = text.replace('\n', "\r");
                p.update(cx, |v, cx| v.send_input(text.into_bytes(), cx));
            }
            return;
        }
        if let Some(name) = step.strip_prefix("theme:") {
            let name = name.to_string();
            AppState::update_settings(cx, |s| {
                s.appearance.theme = name;
                s.appearance.follow_system = false;
            });
            return;
        }
        // "menu:Commands" opens the app menu, with that submenu open.
        if let Some(path) = step.strip_prefix("menu:") {
            self.toggle_app_menu(window, cx);
            let path: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
            univrs_ui::menu::open_path(self, &path, cx);
            return;
        }
        if let Some(q) = step.strip_prefix("query:") {
            if let Some(Overlay::Palette(p)) = &self.overlay {
                let q = q.to_string();
                p.update(cx, |p, cx| p.set_query(&q, cx));
            }
            return;
        }
        if let Some(name) = step.strip_prefix("script:") {
            let s = cx
                .global::<AppState>()
                .scripts
                .scripts
                .iter()
                .find(|s| s.name == name)
                .cloned();
            if let Some(s) = s {
                self.run_script(s, window, cx);
            }
            return;
        }
        if step == "dump" {
            eprintln!(
                "tabs={} active={} sidebar={:?} overlay={}",
                self.tabs.len(),
                self.active,
                self.sidebar,
                self.overlay.is_some()
            );
            for (i, t) in self.tabs.iter().enumerate() {
                for p in t.root.leaves() {
                    let v = p.read(cx);
                    let term = v.terminal.read(cx);
                    let g = term.term.lock();
                    let lines: Vec<String> = (0..g.lines())
                        .map(|l| {
                            g.grid()[l as i32]
                                .iter()
                                .map(|cell| cell.c)
                                .collect::<String>()
                                .trim_end()
                                .to_string()
                        })
                        .filter(|l: &String| !l.is_empty())
                        .collect();
                    let tail: Vec<&String> = lines.iter().rev().take(8).rev().collect();
                    eprintln!(
                        "tab {i} pane dims={:?} exited={} last lines={:#?}",
                        term.dims, term.exited, tail
                    );
                    let shell = term.shell.lock().map(|s| s.clone()).unwrap_or_default();
                    let marks = crate::terminal::marks::all_markers(&g);
                    let last = g.lines() as i32 - 1;
                    for b in crate::terminal::marks::blocks(&g, &marks, last, &shell) {
                        eprintln!(
                            "  block prompt={} input={} end={} status={:?} ms={:?} running={}",
                            b.prompt, b.input, b.end, b.status, b.ms, b.running
                        );
                    }
                    eprintln!("  shell={shell:?}");
                }
            }
            return;
        }
        match step {
            "closewindow!" => {
                self.close_window(window, cx);
                return;
            }
            "broadcast!" => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.broadcast = true;
                }
                cx.notify();
                return;
            }
            "find!" => {
                self.open_find(window, cx);
                return;
            }
            "split!" => {
                self.split(Axis::Horizontal, window, cx);
                return;
            }
            "splitdown!" => {
                self.split(Axis::Vertical, window, cx);
                return;
            }
            "hints!" => {
                if let Some(p) = self.focused_pane() {
                    p.update(cx, |v, cx| v.start_hints(cx));
                }
                return;
            }
            _ if step.starts_with("scroll:") => {
                // scroll:N lines back into history (negative = forward).
                if let (Some(p), Ok(n)) = (self.focused_pane(), step[7..].parse::<i32>()) {
                    p.update(cx, |v, cx| {
                        v.terminal.read(cx).scroll(orbit_vt::Scroll::Delta(n));
                        cx.notify();
                    });
                }
                return;
            }
            _ if step.starts_with("rclick:") => {
                let mut it = step[7..].split(':').filter_map(|n| n.parse::<usize>().ok());
                if let (Some(p), Some(r), Some(c)) = (self.focused_pane(), it.next(), it.next()) {
                    p.update(cx, |v, cx| v.context_click_cell(r, c, cx));
                }
                return;
            }
            _ if step.starts_with("hintkey:") => {
                let key = step["hintkey:".len()..].to_string();
                if let Some(p) = self.focused_pane() {
                    let shift = key.chars().all(|c| c.is_ascii_uppercase());
                    p.update(cx, |v, cx| v.hint_input(&key, shift, cx));
                }
                return;
            }
            "shareimg!" => {
                if let Some(p) = self.focused_pane() {
                    p.update(cx, |v, cx| v.copy_block_image(None, cx));
                }
                return;
            }
            "fold!" | "foldall!" => {
                if let Some(p) = self.focused_pane() {
                    p.update(cx, |v, cx| {
                        if step == "fold!" {
                            v.toggle_fold(None, cx)
                        } else {
                            v.toggle_all_folds(cx)
                        }
                    });
                }
                return;
            }
            "prevfail!" | "nextfail!" | "rerun!" => {
                if let Some(p) = self.focused_pane() {
                    p.update(cx, |v, cx| match step {
                        "prevfail!" => v.jump_failed(true, cx),
                        "nextfail!" => v.jump_failed(false, cx),
                        _ => v.rerun_block(v.selected_block, cx),
                    });
                }
                return;
            }
            "prevcmd!" | "nextcmd!" | "copyout!" => {
                if let Some(p) = self.focused_pane() {
                    p.update(cx, |v, cx| match step {
                        "prevcmd!" => v.jump_command(true, cx),
                        "nextcmd!" => v.jump_command(false, cx),
                        _ => v.copy_command_output(cx),
                    });
                }
                return;
            }
            "menu!" => {
                if let Some(p) = self.focused_pane() {
                    // Right-click on the first command's output line.
                    let line = p.read(cx).block_at(1, cx).map(|b| b.input + 1).unwrap_or(0);
                    let pos = gpui::point(px(260.), px(150.));
                    let click = menus::PaneClick {
                        position: pos,
                        link: None,
                        line,
                        target: None,
                    };
                    self.terminal_menu(p, click, window, cx);
                    self.menu_select_first(cx);
                }
                return;
            }
            _ if step.starts_with("notify:") => {
                crate::notify::send("Orbit", &step[7..]);
                return;
            }
            "palenter!" => {
                if let Some(Overlay::Palette(p)) = &self.overlay {
                    let p = p.clone();
                    p.update(cx, |p, cx| p.confirm_selected(window, cx));
                }
                return;
            }
            "menuenter!" => {
                self.menu_confirm_selected(window, cx);
                return;
            }
            "tabmenu!" => {
                if let Some(id) = self.active_tab().map(|t| t.id) {
                    self.tab_menu(id, gpui::point(px(150.), px(30.)), window, cx);
                }
                return;
            }
            "herdrserver!" => {
                self.herdr_toggle_server(cx);
                return;
            }
            "herdr!" => {
                self.toggle_herdr(cx);
                return;
            }
            "close!" => {
                self.close_overlay(window, cx);
                self.hide_library(window, cx);
                if self.herdr_open {
                    self.toggle_herdr(cx);
                }
                self.context_menu = None;
                if let Some(t) = self.active_tab() {
                    for p in t.root.leaves() {
                        p.update(cx, |v, cx| v.demo_map_off(cx));
                    }
                }
                cx.notify();
                return;
            }
            "broadcastoff!" => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.broadcast = false;
                }
                cx.notify();
                return;
            }
            "hostsq!" => {
                self.open_palette(PaletteMode::Hosts, window, cx);
                return;
            }
            "closeconfirm!" => {
                if let Some(t) = self.active_tab() {
                    let tab_id = t.id;
                    self.open_dialog(
                        DialogKind::ConfirmCloseTab {
                            tab_id,
                            running: vec!["vim".into(), "ssh core-sw01".into()],
                        },
                        window,
                        cx,
                    );
                }
                return;
            }
            "toast!" => {
                self.toast("Copied 12 lines of output from “git status”", false, cx);
                self.toast("herdr: server isn't running", true, cx);
                return;
            }
            "editscript!" => {
                let s = cx
                    .global::<AppState>()
                    .scripts
                    .scripts
                    .iter()
                    .find(|s| s.name == "Ping sweep")
                    .cloned();
                self.edit_script(s, window, cx);
                return;
            }
            "palette!" => {
                self.open_palette(PaletteMode::Commands, window, cx);
                return;
            }
            "themes!" => {
                self.open_palette(PaletteMode::Themes, window, cx);
                return;
            }
            // Move through the open palette (themes preview as they go).
            "palnext!" => {
                if let Some(Overlay::Palette(p)) = &self.overlay {
                    p.update(cx, |p, cx| p.move_sel(1, cx));
                }
                return;
            }
            // Close the palette without choosing (a theme preview reverts).
            "palclose!" => {
                if let Some(Overlay::Palette(p)) = &self.overlay {
                    p.clone().update(cx, |p, cx| p.restore_theme(cx));
                    self.close_overlay(window, cx);
                }
                return;
            }
            "smartsplit!" => {
                let axis = self.longer_axis(window);
                self.split(axis, window, cx);
                return;
            }
            "newscript!" => {
                self.edit_script(None, window, cx);
                return;
            }
            "newhost!" => {
                self.edit_host(None, window, cx);
                return;
            }
            "rename!" => {
                if let Some(t) = self.active_tab() {
                    let (tab_id, current) = (t.id, self.tab_title(t, cx));
                    self.open_dialog(DialogKind::RenameTab { tab_id, current }, window, cx);
                }
                return;
            }
            "paste!" => {
                if let Some(p) = self.focused_pane() {
                    let text =
                        "sudo systemctl restart nginx\nrm -rf ./build\nmake deploy".to_string();
                    self.open_dialog(
                        DialogKind::ConfirmPaste {
                            pane: p.downgrade(),
                            text,
                        },
                        window,
                        cx,
                    );
                }
                return;
            }
            "settings-terminal!" => {
                self.open_settings(window, cx);
                if let Some(Overlay::Settings(v)) = &self.overlay {
                    v.update(cx, |v, cx| v.show_section_named("terminal", cx));
                }
                return;
            }
            "settings!" => {
                self.open_settings(window, cx);
                return;
            }
            "scripts!" => {
                self.open_library(SidebarPanel::Scripts, window, cx);
                return;
            }
            "hosts!" => {
                self.open_library(SidebarPanel::Hosts, window, cx);
                return;
            }
            "libdown!" => {
                self.library_sel += 1;
                cx.notify();
                return;
            }
            _ => {}
        }
        if let Some(shape) = step.strip_prefix("cursor:") {
            use univrs_core::settings::CursorShape;
            let shape = match shape {
                "beam" => CursorShape::Beam,
                "underline" => CursorShape::Underline,
                "orbit" => CursorShape::Orbit,
                _ => CursorShape::Block,
            };
            AppState::update_settings(cx, |s| s.appearance.cursor_style = shape);
            return;
        }
        if let Some(dir) = step.strip_prefix("newtab:") {
            let dir = std::path::PathBuf::from(dir);
            self.new_tab(SessionKind::Local, Some(dir), window, cx);
            return;
        }
        if let Some(n) = step
            .strip_prefix("tab:")
            .and_then(|n| n.parse::<usize>().ok())
        {
            self.activate_tab(n.saturating_sub(1), window, cx);
            return;
        }
        if let Some(dy) = step
            .strip_prefix("scrollpx:")
            .and_then(|n| n.parse::<f32>().ok())
        {
            if let Some(p) = self.focused_pane() {
                p.update(cx, |v, cx| v.scroll_by_pixels(dy, cx));
            }
            return;
        }
        if let Some(id) = step.strip_prefix("forgetpw:") {
            crate::secrets::forget(id);
            return;
        }
        if let Some(rest) = step.strip_prefix("savepw:") {
            if let Some((id, pw)) = rest.split_once(':') {
                if let Err(e) = crate::secrets::set(id, pw) {
                    eprintln!("savepw failed: {e}");
                }
            }
            return;
        }
        if let Some(sec) = step.strip_prefix("settings:") {
            self.open_settings(window, cx);
            if let Some(Overlay::Settings(v)) = &self.overlay {
                let sec = sec.to_string();
                v.update(cx, |v, cx| v.show_section_named(&sec, cx));
            }
            return;
        }
        if let Some(name) = step.strip_prefix("host:") {
            let h = cx
                .global::<AppState>()
                .hosts
                .hosts
                .iter()
                .find(|h| h.name == name)
                .cloned();
            if let Some(h) = h {
                self.open_host(h, window, cx);
            }
            return;
        }
        if let Some(q) = step.strip_prefix("libq:") {
            let q = q.to_string();
            self.sidebar_filter.update(cx, |i, cx| i.set_text(q, cx));
            return;
        }
        if let Some(q) = step.strip_prefix("findq:") {
            if let Some(f) = self.find.clone() {
                let q = q.to_string();
                f.update(cx, |i, cx| i.set_text(q, cx));
            }
            return;
        }
        if step == "repomenu" {
            self.repo_menu(gpui::point(px(330.), px(420.)), window, cx);
            return;
        }
        if let Some(dir) = step.strip_prefix("crumbmenu:") {
            self.crumb_menu(dir.into(), gpui::point(px(120.), px(420.)), window, cx);
            return;
        }
        if step == "map" {
            // The pane with the most history makes the best map.
            let pane = self.active_tab().and_then(|t| {
                t.root
                    .leaves()
                    .into_iter()
                    .rev()
                    .max_by_key(|p| p.read(cx).terminal.read(cx).extent().0)
            });
            if let Some(p) = pane {
                p.update(cx, |v, cx| v.demo_map(cx));
            }
            return;
        }
        if matches!(step, "map" | "ribbon") {
            if let Some(p) = self.focused_pane() {
                p.update(cx, |v, cx| match step {
                    "map" => v.demo_map(cx),
                    _ => v.demo_select(cx),
                });
            }
            return;
        }
        let action: Option<Box<dyn gpui::Action>> = match step {
            "palette" => Some(Box::new(CommandPalette)),
            "themes" => Some(Box::new(PickTheme)),
            "settings" => Some(Box::new(OpenSettings)),
            "split" => Some(Box::new(SplitRight)),
            "splitdown" => Some(Box::new(SplitDown)),
            "scripts" => Some(Box::new(ShowScripts)),
            "hosts" => Some(Box::new(ShowHosts)),
            "zoom" => Some(Box::new(ToggleZoomPane)),
            "nextpane" => Some(Box::new(FocusNextPane)),
            "newtab" => Some(Box::new(NewTab)),
            "overview" => Some(Box::new(ShowOverview)),
            "broadcast" => Some(Box::new(ToggleBroadcast)),
            "find" => Some(Box::new(Find)),
            "newscript" => Some(Box::new(NewScript)),
            "newhost" => Some(Box::new(NewHost)),
            "down" => Some(Box::new(SelectNext)),
            "tour" => Some(Box::new(StartTour)),
            _ => None,
        };
        if let Some(a) = action {
            window.dispatch_action(a, cx);
        }
    }
}

/// Emitted by overlays when they want to close.
pub struct OverlayClosed;

/// Send text once a freshly connected session has gone quiet (prompt shown).
/// Type `text` + Enter once the pane's output has settled (for scripts
/// opened from Finder).
fn send_when_quiet(pane: Entity<TerminalView>, text: String, cx: &mut Context<Workspace>) {
    let weak = pane.downgrade();
    cx.spawn(async move |_, cx| {
        let start = std::time::Instant::now();
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let Some(pane) = weak.upgrade() else { return };
            let ready = pane
                .update(cx, |v, cx| {
                    v.terminal
                        .read(cx)
                        .last_output
                        .is_some_and(|o| o.elapsed() > Duration::from_millis(450))
                })
                .unwrap_or(false);
            if ready || start.elapsed() > Duration::from_secs(20) {
                let _ = pane.update(cx, |v, cx| {
                    let mut bytes = text.trim_end().replace('\n', "\r").into_bytes();
                    bytes.push(b'\r');
                    v.send_input(bytes, cx);
                });
                return;
            }
        }
    })
    .detach();
}

fn is_password_prompt(line: &str) -> bool {
    let l = line.trim_end().to_lowercase();
    l.ends_with(':') && l.contains("password") && !l.contains("passphrase")
}

/// The `user@host` in OpenSSH's own password prompts, and nothing else
/// (not `sudo`'s, not text a server prints): `user@host's password:` for
/// password sign-in, and `(user@host) Password:` for keyboard-interactive
/// (PAM) sign-in.
fn ssh_prompt_who(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let who = match line.strip_suffix("'s password:") {
        Some(who) => who,
        None => line
            .strip_prefix('(')
            .and_then(|l| l.strip_suffix(") Password:"))?,
    };
    let (user, host) = who.rsplit_once('@')?;
    let plain = |s: &str| !s.is_empty() && !s.chars().any(|c| c.is_whitespace() || c.is_control());
    (plain(user) && plain(host)).then_some((user, host))
}

/// Who a saved password belongs to: the connection's protocol, and for
/// SSH and mosh the user and host OpenSSH names in its prompt.
#[derive(Clone, Debug)]
struct PasswordFor {
    protocol: univrs_core::hosts::Protocol,
    user: String,
    host: String,
}

impl PasswordFor {
    fn of(host: &Host) -> Self {
        let name = if host.host.trim().is_empty() {
            &host.name
        } else {
            &host.host
        };
        // With no user set, ssh signs in as the local account.
        let user = match host.user.trim() {
            "" => std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_default(),
            u => u.to_string(),
        };
        Self {
            protocol: host.protocol,
            user,
            host: name
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_string(),
        }
    }

    /// The prompt a saved password is typed at. For SSH and mosh, only
    /// OpenSSH's prompt naming this connection's own user and host: a
    /// program can print `someone@elsewhere's password:` too. ssh
    /// lowercases the host it prints; the user must match as given
    /// (ignoring case on Windows, whose account names do).
    fn wants(&self, line: &str) -> bool {
        use univrs_core::hosts::Protocol;
        match self.protocol {
            Protocol::Ssh | Protocol::Mosh => {
                let Some((user, host)) = ssh_prompt_who(line) else {
                    return false;
                };
                let same_user =
                    user == self.user || (cfg!(windows) && user.eq_ignore_ascii_case(&self.user));
                !self.user.is_empty()
                    && !self.host.is_empty()
                    && same_user
                    && host.eq_ignore_ascii_case(&self.host)
            }
            _ => is_password_prompt(line),
        }
    }
}

/// What the saved password does at one look at the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PasswordStep {
    /// Not at this connection's password prompt.
    NotAsked,
    /// At the prompt, nothing to do (already typed, waiting to see).
    Hold,
    /// Type the saved password now.
    Type,
    /// Asked again after typing: the password was refused. Hand over.
    Rejected,
}

/// The saved-password half of the login flow, apart from the terminal so
/// it can be tested: typed once, only at this connection's own prompt,
/// and never after a shell prompt mark has appeared (by then you are
/// signed in, and a `password:` is `sudo`'s or a program's).
#[derive(Debug)]
struct PasswordAutotype {
    target: PasswordFor,
    prompts_at_start: u64,
    signed_in: bool,
    sent: Option<std::time::Instant>,
}

impl PasswordAutotype {
    fn new(target: PasswordFor, prompts_at_start: u64) -> Self {
        Self {
            target,
            prompts_at_start,
            signed_in: false,
            sent: None,
        }
    }

    fn look(
        &mut self,
        line: &str,
        prompts: u64,
        quiet: bool,
        now: std::time::Instant,
    ) -> PasswordStep {
        self.signed_in |= prompts > self.prompts_at_start;
        if self.signed_in || !self.target.wants(line) {
            return PasswordStep::NotAsked;
        }
        match self.sent {
            None => PasswordStep::Type,
            Some(at)
                if quiet && now.saturating_duration_since(at) > Duration::from_millis(1500) =>
            {
                // Never again for this connection.
                self.sent = Some(now + Duration::from_secs(3600));
                PasswordStep::Rejected
            }
            Some(_) => PasswordStep::Hold,
        }
    }

    /// The password was typed (or found missing, which was said): once.
    fn typed(&mut self, now: std::time::Instant) {
        self.sent = Some(now);
    }

    /// Nothing more for the password to do.
    fn finished(&self) -> bool {
        self.signed_in || self.sent.is_some()
    }
}

fn is_username_prompt(line: &str) -> bool {
    let l = line.trim_end().to_lowercase();
    l.ends_with("login:") || l.ends_with("username:") || l.ends_with("user name:")
}

/// After connecting to a host: type the username and saved password at
/// their prompts (once each; `PasswordAutotype` says when for the
/// password), then run the host's "after connecting" snippet once the
/// session is past any login prompt and quiet.
fn login_flow(pane: Entity<TerminalView>, host: Host, cx: &mut Context<Workspace>) {
    let on_connect = host.on_connect.trim().to_string();
    let user = matches!(
        host.protocol,
        univrs_core::hosts::Protocol::Telnet | univrs_core::hosts::Protocol::Serial
    )
    .then(|| host.user.clone())
    .filter(|u| !u.is_empty());
    let password_id = (host.has_password && host.protocol != univrs_core::hosts::Protocol::Command)
        .then(|| host.id.clone());
    if on_connect.is_empty() && user.is_none() && password_id.is_none() {
        return;
    }
    let weak = pane.downgrade();
    let prompts_at_start = pane.read(cx).terminal.read(cx).term.lock().prompts_seen();
    let mut pw = PasswordAutotype::new(PasswordFor::of(&host), prompts_at_start);
    cx.spawn(async move |this, cx| {
        let start = std::time::Instant::now();
        let mut user_sent = user.is_none();
        let mut snippet_sent = on_connect.is_empty();
        let mut password = None;
        while start.elapsed() < Duration::from_secs(90) {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let Some(pane) = weak.upgrade() else { return };
            let Ok((line, last_output, exited, prompts)) = pane.update(cx, |v, cx| {
                let t = v.terminal.read(cx);
                let prompts = t.term.lock().prompts_seen();
                (t.cursor_line(), t.last_output, t.exited, prompts)
            }) else {
                return;
            };
            if exited {
                return;
            }
            let quiet = last_output.is_some_and(|o| o.elapsed() > Duration::from_millis(450));
            let write = |cx: &mut gpui::AsyncApp, text: &str| {
                let bytes = format!("{text}\r").into_bytes();
                let _ = pane.update(cx, |v, cx| v.terminal.read(cx).write(bytes));
            };
            if !user_sent && is_username_prompt(&line) {
                if let Some(u) = &user {
                    write(cx, u);
                }
                user_sent = true;
                continue;
            }
            match pw.look(&line, prompts, quiet, std::time::Instant::now()) {
                PasswordStep::NotAsked => {}
                PasswordStep::Hold => continue,
                PasswordStep::Type => {
                    let Some(id) = &password_id else { continue };
                    if password.is_none() {
                        // Keychain reads can wait on a system prompt: never
                        // on the UI thread.
                        let id = id.clone();
                        password = cx
                            .background_executor()
                            .spawn(async move { crate::secrets::get(&id) })
                            .await;
                        // The pane may have moved on while the credential
                        // store was open, or drawn a shell prompt.
                        if !pane
                            .read_with(cx, |v, cx| {
                                let terminal = v.terminal.read(cx);
                                !terminal.exited
                                    && terminal.last_output == last_output
                                    && terminal.cursor_line() == line
                                    && terminal.term.lock().prompts_seen() == prompts
                            })
                            .unwrap_or(false)
                        {
                            continue;
                        }
                    }
                    match &password {
                        Some(pw) => write(cx, pw),
                        None => {
                            let _ = this.update(cx, |w, cx| {
                                w.toast(
                                    "No saved password found for this host. Type it in, or save it again in Edit Host.",
                                    true,
                                    cx,
                                )
                            });
                        }
                    }
                    pw.typed(std::time::Instant::now());
                    continue;
                }
                PasswordStep::Rejected => {
                    if password_id.is_some() {
                        let _ = this.update(cx, |w, cx| {
                            w.toast(
                                "The saved password was rejected. Type it in, then update it in Edit Host.",
                                true,
                                cx,
                            )
                        });
                    }
                    password = None;
                    continue;
                }
            }
            if !snippet_sent && quiet && !is_username_prompt(&line) {
                let _ = pane.update(cx, |v, cx| {
                    let mut bytes = on_connect.replace('\n', "\r").into_bytes();
                    bytes.push(b'\r');
                    // This host's own commands, not typing to broadcast.
                    v.receive_broadcast(&bytes, cx);
                });
                snippet_sent = true;
            }
            if snippet_sent && (password_id.is_none() || pw.finished()) && user_sent {
                return;
            }
        }
    })
    .detach();
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.backdrop.prepare(window, cx);
        let state = cx.global::<AppState>();
        let p = state.palette.clone();
        let a = state.settings.appearance.clone();
        let ui_font = a.ui_font.clone();

        self.sync_library(cx);
        let docked = sidebar::dock(self, window, cx);
        // Docked with no room, it steps aside; widen the window and it's back.
        let shown = self
            .sidebar
            .filter(|_| docked.is_some() || !a.library_docked);
        let library = shown.map(|panel| sidebar::render(self, panel, docked, window, cx));
        let (beside, over) = if docked.is_some() {
            (library, None)
        } else {
            (None, library)
        };
        let vertical_tabs = a.tab_position == "left";
        let tab_column = vertical_tabs.then(|| titlebar::tab_column(self, cx));
        let tabs_right = a.sidebar_side == "right";
        let (beside_left, beside_right) = if tabs_right {
            (None, beside)
        } else {
            (beside, None)
        };
        let (tab_column_left, tab_column_right) = if tabs_right {
            (None, tab_column)
        } else {
            (tab_column, None)
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .relative()
            .when(!tabs_right, |d| d.children(tab_column_left))
            .children(beside_left)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .relative()
                    .child({
                        let area = self.pane_area.clone();
                        canvas(move |b, _, _| area.set(b), |_, _, _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                    })
                    .child(self.render_panes(window, cx)),
            )
            .children(beside_right)
            .when(tabs_right, |d| d.children(tab_column_right))
            .children(over)
            .children(self.render_herdr_panel(cx));

        let overlay: Option<AnyElement> = self.overlay.as_ref().map(|o| {
            let content: AnyElement = match o {
                Overlay::Palette(v) => v.clone().into_any_element(),
                Overlay::Dialog(v) => v.clone().into_any_element(),
                Overlay::Settings(v) => v.clone().into_any_element(),
            };
            let top_aligned = matches!(o, Overlay::Palette(_));
            div()
                .id("overlay-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .when(top_aligned, |d| d.pt(px(60.)))
                .when(!top_aligned, |d| d.items_center())
                .bg(p.backdrop)
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, w, cx| this.close_overlay(w, cx)),
                )
                .child(ui::animate_in(
                    div()
                        .id("overlay-content")
                        .relative()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(content),
                    "overlay-in",
                    160,
                    |d, t| d.opacity(t).top(px(10.0 * (1.0 - t))),
                ))
                .into_any_element()
        });

        let root = div()
            .id("workspace")
            .key_context("Workspace")
            .capture_key_down(cx.listener(|this, _: &gpui::KeyDownEvent, _, cx| this.stop_tour(cx)))
            .on_action(cx.listener(|this, _: &StartTour, w, cx| this.start_tour(w, cx)))
            // The workspace's own focus lives on an empty child: on the root
            // it would claim every click on the title bar, which stops
            // Windows from dragging the window.
            .child(div().absolute().size_0().track_focus(&self.focus_handle))
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .bg(p.bg)
            .text_color(p.fg)
            .font_family(ui_font)
            .text_size(px(a.ui_font_size))
            .on_mouse_move(cx.listener(Self::on_drag_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_drag_end))
            .on_action(cx.listener(|this, _: &NewTab, w, cx| {
                let cwd = this.focused_cwd(cx);
                this.new_tab(SessionKind::Local, cwd, w, cx)
            }))
            .on_action(cx.listener(|this, _: &NewTabInHome, w, cx| {
                this.new_tab(SessionKind::Local, None, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ClosePane, w, cx| {
                if let Some(p) = this.focused_pane() {
                    this.request_close_pane(p.entity_id(), w, cx)
                }
            }))
            .on_action(
                cx.listener(|this, _: &CloseTab, w, cx| this.request_close_tab(this.active, w, cx)),
            )
            .on_action(cx.listener(|this, _: &NextTab, w, cx| {
                let n = this.tabs.len();
                if n > 0 {
                    this.activate_tab((this.active + 1) % n, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousTab, w, cx| {
                let n = this.tabs.len();
                if n > 0 {
                    this.activate_tab((this.active + n - 1) % n, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab1, w, cx| this.activate_tab(0, w, cx)))
            .on_action(cx.listener(|this, _: &SelectTab2, w, cx| this.activate_tab(1, w, cx)))
            .on_action(cx.listener(|this, _: &SelectTab3, w, cx| this.activate_tab(2, w, cx)))
            .on_action(cx.listener(|this, _: &SelectTab4, w, cx| this.activate_tab(3, w, cx)))
            .on_action(cx.listener(|this, _: &SelectTab5, w, cx| this.activate_tab(4, w, cx)))
            .on_action(cx.listener(|this, _: &SelectTab6, w, cx| this.activate_tab(5, w, cx)))
            .on_action(cx.listener(|this, _: &SelectTab7, w, cx| this.activate_tab(6, w, cx)))
            .on_action(cx.listener(|this, _: &SelectTab8, w, cx| this.activate_tab(7, w, cx)))
            .on_action(cx.listener(|this, _: &SelectLastTab, w, cx| {
                let n = this.tabs.len();
                this.activate_tab(n.saturating_sub(1), w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SplitRight, w, cx| this.split(Axis::Horizontal, w, cx)),
            )
            .on_action(cx.listener(|this, _: &Split, w, cx| {
                let axis = this.longer_axis(w);
                this.split(axis, w, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitDown, w, cx| this.split(Axis::Vertical, w, cx)))
            .on_action(cx.listener(|this, _: &ResizeLeft, _, cx| {
                this.resize_pane(Axis::Horizontal, -1.0, cx)
            }))
            .on_action(cx.listener(|this, _: &ResizeRight, _, cx| {
                this.resize_pane(Axis::Horizontal, 1.0, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ResizeUp, _, cx| this.resize_pane(Axis::Vertical, -1.0, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ResizeDown, _, cx| {
                    this.resize_pane(Axis::Vertical, 1.0, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &FocusLeft, w, cx| this.focus_dir(Dir::Left, w, cx)))
            .on_action(cx.listener(|this, _: &FocusRight, w, cx| this.focus_dir(Dir::Right, w, cx)))
            .on_action(cx.listener(|this, _: &FocusUp, w, cx| this.focus_dir(Dir::Up, w, cx)))
            .on_action(cx.listener(|this, _: &FocusDown, w, cx| this.focus_dir(Dir::Down, w, cx)))
            .on_action(cx.listener(|this, _: &FocusNextPane, w, cx| this.focus_cycle(true, w, cx)))
            .on_action(
                cx.listener(|this, _: &FocusPreviousPane, w, cx| this.focus_cycle(false, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleZoomPane, _, cx| {
                if let Some(tab) = this.tabs.get_mut(this.active) {
                    if tab.root.leaves().len() > 1 {
                        tab.zoomed = if tab.zoomed.is_some() {
                            None
                        } else {
                            Some(tab.focused)
                        };
                    }
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleBroadcast, _, cx| {
                let mut msg = None;
                if let Some(tab) = this.tabs.get_mut(this.active) {
                    if tab.root.leaves().len() > 1 {
                        tab.broadcast = !tab.broadcast;
                    } else {
                        msg = Some("Broadcast needs at least two panes. Split first.");
                    }
                }
                if let Some(m) = msg {
                    this.toast(m, false, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CommandPalette, w, cx| {
                this.open_palette(PaletteMode::Commands, w, cx)
            }))
            .on_action(cx.listener(|this, _: &QuickConnect, w, cx| {
                this.open_palette(PaletteMode::Hosts, w, cx)
            }))
            .on_action(cx.listener(|this, _: &PickTheme, w, cx| {
                this.open_palette(PaletteMode::Themes, w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleSidebar, w, cx| this.toggle_library(None, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowScripts, w, cx| {
                this.toggle_library(Some(SidebarPanel::Scripts), w, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowHosts, w, cx| {
                this.toggle_library(Some(SidebarPanel::Hosts), w, cx)
            }))
            .on_action(cx.listener(|this, _: &NewScript, w, cx| this.edit_script(None, w, cx)))
            .on_action(cx.listener(|this, _: &NewHost, w, cx| this.edit_host(None, w, cx)))
            .on_action(cx.listener(|this, _: &RenameTab, w, cx| {
                let current = this
                    .active_tab()
                    .map(|t| this.tab_title(t, cx))
                    .unwrap_or_default();
                if let Some(id) = this.active_tab().map(|t| t.id) {
                    this.open_dialog(
                        DialogKind::RenameTab {
                            tab_id: id,
                            current,
                        },
                        w,
                        cx,
                    );
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, w, cx| this.open_settings(w, cx)))
            .on_action(cx.listener(|this, _: &AppMenu, w, cx| this.app_menu_key(w, cx)))
            .on_action(cx.listener(|this, _: &Find, w, cx| this.open_find(w, cx)))
            .on_action(cx.listener(|this, _: &FindNext, _, cx| {
                if let Some(p) = this.focused_pane() {
                    p.update(cx, |v, cx| v.search_step(Direction::Right, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, _, cx| {
                if let Some(p) = this.focused_pane() {
                    p.update(cx, |v, cx| v.search_step(Direction::Left, cx));
                }
            }))
            .on_action(cx.listener(|_, _: &IncreaseFontSize, _, cx| {
                AppState::update_settings(cx, |s| {
                    s.appearance.terminal_font_size =
                        (s.appearance.terminal_font_size + 1.0).min(48.0)
                });
            }))
            .on_action(cx.listener(|_, _: &DecreaseFontSize, _, cx| {
                AppState::update_settings(cx, |s| {
                    s.appearance.terminal_font_size =
                        (s.appearance.terminal_font_size - 1.0).max(7.0)
                });
            }))
            .on_action(cx.listener(|_, _: &ResetFontSize, _, cx| {
                let d = univrs_core::settings::Appearance::default().terminal_font_size;
                AppState::update_settings(cx, |s| s.appearance.terminal_font_size = d);
            }))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, w, _| w.toggle_fullscreen()))
            .on_action(cx.listener(|_, _: &Minimize, w, _| w.minimize_window()))
            .on_action(cx.listener(|this, _: &CloseWindow, w, cx| this.close_window(w, cx)))
            .on_action(cx.listener(|this, _: &ReloadConfig, _, cx| {
                AppState::reload_themes(cx);
                let (scripts, _) = univrs_core::scripts::ScriptLibrary::load();
                let (hosts, _) = univrs_core::hosts::HostBook::load();
                let st = cx.global_mut::<AppState>();
                st.scripts = scripts;
                st.hosts = hosts;
                st.ssh_hosts = univrs_core::hosts::ssh_config_hosts();
                this.toast("Configuration reloaded", false, cx);
            }))
            .on_action(cx.listener(|this, _: &ExportTheme, _, cx| {
                let theme = cx.global::<AppState>().theme.clone();
                let dir = univrs_core::paths::themes_dir();
                let file = dir.join(format!(
                    "{}-custom.toml",
                    theme.name.to_lowercase().replace(' ', "-")
                ));
                let mut t = theme.clone();
                t.name = format!("{} Custom", theme.name);
                match univrs_core::paths::write_atomic(&file, &t.to_toml()) {
                    Ok(()) => {
                        AppState::reload_themes(cx);
                        this.toast(
                            format!(
                                "Exported to {}. Edit it and save to see changes live.",
                                short_path(&file)
                            ),
                            false,
                            cx,
                        );
                        cx.open_with_system(&file);
                    }
                    Err(e) => this.toast(format!("Export failed: {e}"), true, cx),
                }
            }))
            .on_action(cx.listener(|this, _: &ShowOverview, w, cx| this.toggle_overview(w, cx)))
            .on_action(cx.listener(|_, _: &OpenConfigFolder, _, cx| {
                let dir = univrs_core::paths::config_dir();
                let _ = std::fs::create_dir_all(&dir);
                cx.open_with_system(&dir);
            }))
            .child(titlebar::render(self, window, cx))
            .child(body)
            .when(a.show_status_bar, |d| {
                d.child(statusbar::render(self, window, cx))
            })
            .children(self.render_overview(window, cx))
            .children(overlay)
            .child(self.render_toasts(window, cx))
            .children(self.render_context_menu(window, cx));
        if self.dropdown {
            // Slide down from the top edge each time it's summoned.
            let shown = cx
                .try_global::<crate::dropdown::Dropdown>()
                .map(|d| d.shown)
                .unwrap_or(0);
            ui::animate_in(
                root,
                SharedString::from(format!("dropdown-in-{shown}")),
                200,
                |d, t| d.top(px(-36.0 * (1.0 - t))).opacity(0.4 + 0.6 * t),
            )
        } else {
            root.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use univrs_core::hosts::Protocol;

    fn ssh(user: &str, host: &str) -> PasswordFor {
        PasswordFor {
            protocol: Protocol::Ssh,
            user: user.into(),
            host: host.into(),
        }
    }

    #[test]
    fn login_prompts() {
        assert!(is_password_prompt("admin@10.0.4.21's password:"));
        assert!(is_password_prompt("Password: "));
        assert!(!is_password_prompt(
            "Enter passphrase for key '/Users/x/.ssh/id':"
        ));
        assert!(!is_password_prompt("password reset complete"));
        // SSH: only OpenSSH's own prompt, for this connection.
        assert!(ssh("admin", "10.0.4.21").wants("admin@10.0.4.21's password: "));
        let mosh = PasswordFor {
            protocol: Protocol::Mosh,
            ..ssh("me", "my.host")
        };
        assert!(mosh.wants("me@my.host's password:"));
        assert!(ssh("a@corp.example", "host").wants("a@corp.example@host's password:"));
        // ssh prints the host lowercased.
        assert!(ssh("admin", "Core-SW01.Example").wants("admin@core-sw01.example's password:"));
        // Keyboard-interactive (PAM), as OpenSSH labels it.
        assert!(ssh("admin", "10.0.4.21").wants("(admin@10.0.4.21) Password: "));
        let any = ssh("admin", "host");
        assert!(!any.wants("(admin) Password:"));
        assert!(!any.wants("(admin@host) Verification code:"));
        assert!(!any.wants("note (admin@host) Password:"));
        for not_ssh in [
            "[sudo] password for admin:",
            "Password:",
            "Enter password:",
            "Please re-enter your password:",
            "note: admin@host's password: is what ssh asks",
            "@host's password:",
            "admin@'s password:",
            "admin@host's Password:",
        ] {
            assert!(!any.wants(not_ssh), "{not_ssh}");
        }
        // Nothing to compare with: never typed.
        assert!(!ssh("", "host").wants("admin@host's password:"));
        assert!(!ssh("admin", "").wants("admin@host's password:"));
        // Telnet and serial log in at the device's own prompt.
        let telnet = PasswordFor {
            protocol: Protocol::Telnet,
            ..ssh("", "")
        };
        assert!(telnet.wants("Password:"));
        assert!(is_username_prompt("Username:"));
        assert!(is_username_prompt("core-sw01 login:"));
        assert!(!is_username_prompt("last login: Sun Nov 1"));
    }

    #[test]
    fn the_password_goes_to_the_configured_user_and_host() {
        let host = Host {
            protocol: Protocol::Ssh,
            name: "Core switch".into(),
            host: "10.0.4.21".into(),
            user: "admin".into(),
            ..Default::default()
        };
        let p = PasswordFor::of(&host);
        assert_eq!((p.user.as_str(), p.host.as_str()), ("admin", "10.0.4.21"));
        // No address: ssh is given the name.
        let p = PasswordFor::of(&Host {
            host: String::new(),
            name: "jump.example".into(),
            ..host.clone()
        });
        assert_eq!(p.host, "jump.example");
        // An IPv6 address in brackets is printed without them.
        let p = PasswordFor::of(&Host {
            host: "[fe80::1]".into(),
            ..host
        });
        assert_eq!(p.host, "fe80::1");
    }

    #[test]
    fn a_spoofed_prompt_for_another_user_or_host_gets_nothing() {
        let mut pw = PasswordAutotype::new(ssh("admin", "10.0.4.21"), 0);
        let now = Instant::now();
        for spoof in [
            "root@10.0.4.21's password:",
            "admin@10.0.4.22's password:",
            "admin@attacker.example's password:",
            "(root@10.0.4.21) Password:",
            "(admin@evil) Password:",
            "Admin@10.0.4.21's password:",
            "admin@10.0.4.21.evil's password:",
        ] {
            if cfg!(windows) && spoof.starts_with("Admin@") {
                continue;
            }
            assert_eq!(
                pw.look(spoof, 0, true, now),
                PasswordStep::NotAsked,
                "{spoof}"
            );
        }
        assert!(!pw.finished());
        // The real prompt still works afterwards.
        assert_eq!(
            pw.look("admin@10.0.4.21's password: ", 0, true, now),
            PasswordStep::Type
        );
    }

    #[test]
    fn a_matching_prompt_after_the_first_prompt_mark_gets_nothing() {
        // Signed in with a key: the shell drew its prompt before any
        // password prompt. A program then prints the exact prompt.
        let mut pw = PasswordAutotype::new(ssh("admin", "10.0.4.21"), 3);
        let now = Instant::now();
        assert_eq!(
            pw.look("Last login: today", 3, false, now),
            PasswordStep::NotAsked
        );
        assert_eq!(
            pw.look("admin@host:~$ ", 4, true, now),
            PasswordStep::NotAsked
        );
        assert!(pw.finished());
        for _ in 0..3 {
            assert_eq!(
                pw.look(
                    "admin@10.0.4.21's password:",
                    4,
                    true,
                    now + Duration::from_secs(5)
                ),
                PasswordStep::NotAsked
            );
        }
    }

    #[test]
    fn the_password_is_typed_once_then_stops_at_the_prompt_mark() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let prompt = "admin@10.0.4.21's password: ";
        let mut pw = PasswordAutotype::new(ssh("admin", "10.0.4.21"), 0);
        // Connect: banner text, no prompt yet.
        assert_eq!(pw.look("", 0, false, at(0)), PasswordStep::NotAsked);
        assert_eq!(
            pw.look("Connecting...", 0, true, at(120)),
            PasswordStep::NotAsked
        );
        assert!(!pw.finished());
        // Prompt: type it.
        assert_eq!(pw.look(prompt, 0, false, at(240)), PasswordStep::Type);
        pw.typed(at(250));
        assert!(pw.finished());
        // Still on the same line while the server checks it: once only.
        assert_eq!(pw.look(prompt, 0, false, at(360)), PasswordStep::Hold);
        assert_eq!(pw.look(prompt, 0, true, at(1200)), PasswordStep::Hold);
        // Prompt mark: signed in.
        assert_eq!(
            pw.look("admin@sw01:~$ ", 1, true, at(1300)),
            PasswordStep::NotAsked
        );
        // Stopped: the same prompt printed later is never answered.
        assert_eq!(pw.look(prompt, 1, true, at(9000)), PasswordStep::NotAsked);
        assert_eq!(pw.look(prompt, 2, true, at(20000)), PasswordStep::NotAsked);
    }

    #[test]
    fn a_refused_password_is_not_typed_again() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let prompt = "admin@10.0.4.21's password: ";
        let mut pw = PasswordAutotype::new(ssh("admin", "10.0.4.21"), 0);
        assert_eq!(pw.look(prompt, 0, false, at(0)), PasswordStep::Type);
        pw.typed(at(0));
        // Asked again, quiet, after the wait: refused, said once.
        assert_eq!(pw.look(prompt, 0, true, at(2000)), PasswordStep::Rejected);
        for ms in [2200, 5000, 60_000] {
            assert_eq!(pw.look(prompt, 0, true, at(ms)), PasswordStep::Hold);
        }
    }
}

/// Keep the end of a long working directory visible in a narrow pane.
fn compact_path(path: &str) -> String {
    if path.chars().count() <= 36 {
        return path.to_owned();
    }
    let start = path.char_indices().rev().nth(31).map_or(0, |(i, _)| i);
    let tail = &path[start..];
    let cut = tail
        .find(['/', '\\'])
        .filter(|i| tail.len() - *i > 12)
        .unwrap_or(0);
    format!("…{}", &tail[cut..])
}

#[test]
fn pane_paths_keep_the_working_folder() {
    assert_eq!(compact_path("~/app"), "~/app");
    assert!(
        compact_path("~/projects/a-very-long-path/to/workspace/日本語/api")
            .ends_with("/日本語/api")
    );
}
