//! Titlebar: brand mark, tabs, actions and (on Windows/Linux) caption
//! buttons. macOS traffic lights sit inside it.

use super::Workspace;
use crate::terminal::marks::Progress;
use crate::{
    actions::*,
    state::AppState,
    terminal::{session::Busy, SessionKind},
    ui::{self, icon, Icon},
};
use gpui::{
    div, prelude::*, px, Context, FontWeight, MouseButton, SharedString, Window, WindowControlArea,
};

pub const TITLEBAR_H: f32 = 34.0;
/// The tab column's width.
pub const TAB_COLUMN_W: f32 = 190.0;
const TAB_MIN_W: f32 = 100.0;

/// The buttons that can be hidden, in the order the bar shows them. herdr's
/// has a setting of its own.
pub const BUTTONS: &[(&str, &str)] = &[
    ("scripts", "Scripts"),
    ("hosts", "Hosts"),
    ("split", "Split"),
    ("broadcast", "Broadcast"),
    ("palette", "Command Palette"),
    ("settings", "Settings"),
    ("menu", "Menu"),
];

/// The space kept after the last button.
const ACTIONS_END: f32 = 8.0;

/// Where the app menu hangs from: the right corner of its button, which is
/// the last one before the caption buttons.
pub fn menu_corner(window: &Window) -> gpui::Point<gpui::Pixels> {
    let caption = if cfg!(target_os = "macos") {
        0.0
    } else {
        ui::chrome::CAPTION_W
    };
    let right = f32::from(window.viewport_size().width) - caption - ACTIONS_END;
    gpui::point(px(right), px(TITLEBAR_H - 2.0))
}

/// On Windows the herdr button only appears once herdr is installed.
pub fn herdr_available(cx: &gpui::App) -> bool {
    !cfg!(windows)
        || cx
            .try_global::<crate::herdr::Herdr>()
            .and_then(|h| h.state.as_ref())
            .is_some_and(|s| s.binary.is_some())
}
const TAB_GAP: f32 = 4.0;

pub fn render(
    ws: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let p = ui::palette(cx);
    let mac = cfg!(target_os = "macos");
    let width = f32::from(window.viewport_size().width);
    let compact = !ws.dropdown && width < 520.0;
    let display = ui::display_font(cx);
    let overrides = cx.global::<AppState>().settings.keybindings.clone();
    let multi = ws.active_tab().is_some_and(|t| t.root.leaves().len() > 1);
    let broadcast = ws.active_tab().is_some_and(|t| t.broadcast);
    let scripts_open = ws.sidebar == Some(super::SidebarPanel::Scripts);
    let herdr = cx.try_global::<crate::herdr::Herdr>();
    let herdr_running = herdr
        .and_then(|h| h.state.as_ref())
        .is_some_and(|s| s.server_running);
    let show_herdr = cx.global::<AppState>().settings.appearance.show_herdr && herdr_available(cx);
    let vertical_tabs = cx.global::<AppState>().settings.appearance.tab_position == "left";
    let show_wordmark = cx.global::<AppState>().settings.appearance.show_wordmark
        && (vertical_tabs || ws.tabs.len() <= 1 || !mac)
        && width >= 720.0;
    let hosts_open = ws.sidebar == Some(super::SidebarPanel::Hosts);

    let hidden = &cx.global::<AppState>().settings.appearance.hidden_buttons;
    let vis = |id: &str| univrs_core::buttons::shown(hidden, id);
    let menu_button = vis("menu");
    // No tip over an open menu.
    let tips = !univrs_ui::menu::is_open(ws);
    let leading = if mac && !window.is_fullscreen() {
        80.0
    } else {
        10.0
    };
    let scripts = !compact && vis("scripts");
    let hosts = !compact && vis("hosts");
    let split = (!compact || !show_herdr) && vis("split");
    let broadcast_button = !compact && multi && vis("broadcast");
    let palette_button = vis("palette");
    let settings = vis("settings");
    let left_any = scripts || hosts || show_herdr;
    let right_any = split || broadcast_button || palette_button || settings || menu_button;
    let divider = left_any && right_any;
    let button_count = [
        scripts,
        hosts,
        show_herdr,
        split,
        broadcast_button,
        palette_button,
        settings,
        menu_button,
    ]
    .into_iter()
    .filter(|visible| *visible)
    .count();
    // Reserve the leading inset, brand, add button, action group and caption.
    let reserved = leading
        + if show_wordmark { 70.0 } else { 23.0 }
        + 26.0
        + 8.0
        + button_count as f32 * 26.0
        + if divider { 15.0 } else { 0.0 }
        + if mac { 0.0 } else { 138.0 };
    let overflow = !vertical_tabs
        && ws.tabs.len() > 1
        && ws.tabs.len() as f32 * (TAB_MIN_W + TAB_GAP) - TAB_GAP > width - reserved;
    let mut tabs = div()
        .flex()
        .items_center()
        .h_full()
        .min_w_0()
        .overflow_hidden()
        .gap(px(TAB_GAP));
    if overflow {
        tabs = tabs.child(tab_element(ws, ws.active, false, cx));
    } else if !vertical_tabs {
        for i in 0..ws.tabs.len() {
            tabs = tabs.child(tab_element(ws, i, false, cx));
        }
    }
    let new_tab = div()
        .id("new-tab")
        .occlude()
        .size(px(22.))
        .ml(px(4.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|s| s.bg(p.hover))
        .child(icon(Icon::Plus, 14., p.fg_dim))
        .tooltip(ui::tip_for("New tab here", "new_tab", cx))
        .on_click(cx.listener(|this, _, w, cx| {
            let cwd = this
                .focused_pane()
                .and_then(|p| p.read(cx).terminal.read(cx).current_dir());
            this.new_tab(SessionKind::Local, cwd, w, cx)
        }));

    let actions = div()
        .occlude()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|ws, ev: &gpui::MouseDownEvent, w, cx| {
                ws.titlebar_menu(ev.position, w, cx);
                cx.stop_propagation();
            }),
        )
        .flex_none()
        .flex()
        .items_center()
        .gap(px(2.))
        .pr(px(ACTIONS_END))
        .when(scripts, |d| {
            d.child(
                ui::icon_button("tb-scripts", Icon::Scripts, scripts_open, cx)
                    .when(tips, |d| {
                        d.tooltip(tip("Scripts", "show_scripts", &overrides))
                    })
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(ShowScripts), cx)),
            )
        })
        .when(hosts, |d| {
            d.child(
                ui::icon_button("tb-hosts", Icon::Server, hosts_open, cx)
                    .when(tips, |d| d.tooltip(tip("Hosts", "show_hosts", &overrides)))
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(ShowHosts), cx)),
            )
        })
        .when(show_herdr, |d| {
            let lit = herdr_running;
            d.child(
                div()
                    .id("tb-herdr")
                    .size(px(24.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    // Lit while the server runs: copper with a soft glow.
                    .when(lit, |d| {
                        d.shadow(vec![gpui::BoxShadow {
                            color: p.accent.opacity(0.35),
                            offset: gpui::point(px(0.), px(0.)),
                            blur_radius: px(8.),
                            spread_radius: px(-2.),
                        }])
                    })
                    .child(icon(
                        Icon::Herd,
                        14.,
                        if lit { p.accent } else { p.fg_faint },
                    ))
                    .when(tips, |d| {
                        d.tooltip(
                            ui::Tip::new("herdr")
                                .line(if lit {
                                    "Server running · click for agents and sessions"
                                } else {
                                    "Server stopped · click to start it"
                                })
                                .build(),
                        )
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_herdr(cx))),
            )
        })
        .when(divider, |d| {
            d.child(div().w(px(1.)).h(px(14.)).mx(px(6.)).bg(p.line_strong))
        })
        .when(split, |d| {
            d.child(
                ui::icon_button("tb-split", Icon::SplitRight, false, cx)
                    .when(tips, |d| d.tooltip(tip("Split", "split", &overrides)))
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(Split), cx)),
            )
        })
        .when(broadcast_button, |d| {
            d.child(
                ui::icon_button("tb-broadcast", Icon::Broadcast, broadcast, cx)
                    .when(tips, |d| {
                        d.tooltip(tip(
                            "Broadcast input to all panes",
                            "toggle_broadcast",
                            &overrides,
                        ))
                    })
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleBroadcast), cx)),
            )
        })
        .when(palette_button, |d| {
            d.child(
                ui::icon_button("tb-palette", Icon::Command, false, cx)
                    .when(tips, |d| {
                        d.tooltip(tip("Command palette", "command_palette", &overrides))
                    })
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(CommandPalette), cx)),
            )
        })
        .when(settings, |d| {
            d.child(
                ui::icon_button("tb-settings", Icon::Settings, false, cx)
                    .when(tips, |d| {
                        d.tooltip(tip("Settings", "open_settings", &overrides))
                    })
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(OpenSettings), cx)),
            )
        })
        .when(menu_button, |d| {
            let open = univrs_ui::menu::is_app_open(ws);
            d.child(
                ui::icon_button("tb-menu", Icon::Menu, open, cx)
                    .when(!open, |b| b.tooltip(tip("Menu", "app_menu", &overrides)))
                    .on_click(cx.listener(|ws, _, w, cx| ws.toggle_app_menu(w, cx))),
            )
        });

    let bar = div()
        .id("titlebar")
        .h(px(TITLEBAR_H))
        .flex_none()
        .flex()
        .items_center()
        .bg(p.bg)
        .window_control_area(WindowControlArea::Drag)
        // Windows handles a double-click on the caption itself.
        .when(!cfg!(windows), |d| {
            d.on_click(|ev, w, _| {
                if ev.click_count() == 2 {
                    w.titlebar_double_click();
                }
            })
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|ws, ev: &gpui::MouseDownEvent, w, cx| {
                ws.titlebar_menu(ev.position, w, cx);
                cx.stop_propagation();
            }),
        )
        .child(div().w(px(leading)).flex_none())
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .pr(px(10.))
                .flex_none()
                .child(icon(Icon::Mark, 13., p.accent))
                .when(show_wordmark, |d| {
                    d.child(
                        div()
                            .font_family(display)
                            .text_size(px(14.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.fg_muted)
                            .child("Orbit"),
                    )
                }),
        )
        .child(tabs)
        .when(overflow, |d| {
            d.child(
                ui::icon_button("tab-overflow", Icon::ChevronDown, false, cx)
                    .occlude()
                    .tooltip(tip("All tabs", "show_overview", &overrides))
                    .on_click(cx.listener(|ws, _, w, cx| ws.toggle_overview(w, cx))),
            )
        })
        .when(!vertical_tabs, |d| d.child(new_tab))
        .child(div().flex_1().h_full())
        .child(div().h_full().flex().items_center().child(actions));

    if mac {
        return bar.into_any_element();
    }
    // The caption buttons sit beside the drag area, not inside it.
    let ws = cx.entity();
    div()
        .h(px(TITLEBAR_H))
        .flex_none()
        .flex()
        .bg(p.bg)
        .child(bar.flex_1().min_w(px(0.)))
        .child(ui::chrome::caption_buttons_with_close(
            window,
            cx,
            move |w, cx| ws.update(cx, |ws, cx| ws.close_window(w, cx)),
        ))
        .into_any_element()
}

fn tip(
    label: &'static str,
    binding: &'static str,
    overrides: &std::collections::BTreeMap<String, String>,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    ui::tip(label, shortcut_for(binding, overrides))
}

/// One tab: status dot / badge, name, pane count, activity, close. Used by
/// the title bar and by the vertical tab list.
pub fn tab_element(
    ws: &Workspace,
    i: usize,
    vertical: bool,
    cx: &mut Context<Workspace>,
) -> gpui::AnyElement {
    let p = ui::palette(cx);
    let tab = &ws.tabs[i];
    let active = i == ws.active;
    let parts = ws.tab_title_parts(tab, cx);
    let pane = tab.focused_pane();
    // Hover card: the full picture behind a short title.
    let tip = pane.as_ref().map(|pv| {
        let t = pv.read(cx).terminal.read(cx);
        let mut tip = ui::Tip::new(parts.primary.clone());
        if let SessionKind::Host(h) = &t.kind {
            tip = tip.line(format!("{} · {}", h.protocol.label(), h.subtitle()));
        } else {
            if let Some(cmd) = t.running_command() {
                let secs = t
                    .shell
                    .lock()
                    .ok()
                    .and_then(|s| s.running_since)
                    .map(|s| s.elapsed().as_secs())
                    .unwrap_or(0);
                tip = tip.code(cmd).line(format!(
                    "Running for {}",
                    crate::terminal::marks::fmt_duration(secs * 1000)
                ));
            }
            if let Some(d) = parts.dir.as_deref().or(t.current_dir().as_deref()) {
                tip = tip.code(crate::terminal::session::short_path(d));
            }
            if let Some(b) = parts
                .dir
                .as_deref()
                .and_then(crate::terminal::title::git_branch)
            {
                tip = tip.line(format!("On branch {b}"));
            }
        }
        tip
    });
    let (badge, dot) = match pane.as_ref().map(|p| p.read(cx).terminal.read(cx)) {
        Some(t) => match &t.kind {
            SessionKind::Host(h) => (
                Some(h.protocol.label()),
                Some(if t.exited { p.err } else { p.ok }),
            ),
            SessionKind::Local => (None, t.exited.then_some(p.err)),
        },
        None => (None, None),
    };
    let panes = tab.root.leaves().len();
    // Busiest pane wins: a command printing beats one running quietly.
    let busy = tab
        .root
        .leaves()
        .iter()
        .map(|p| p.read(cx).terminal.read(cx).busy())
        .max_by_key(|b| match b {
            Busy::Working => 2,
            Busy::Quiet => 1,
            Busy::Idle => 0,
        })
        .unwrap_or(Busy::Idle);
    // What's in the tab, at a glance: the program, or a repository.
    let glyph = {
        use crate::terminal::title::{glyph_for, TitleKind};
        match parts.kind {
            TitleKind::Command => glyph_for(&parts.primary).unwrap_or(Icon::Terminal),
            TitleKind::Folder if parts.secondary.is_some() => Icon::Branch,
            _ => Icon::Terminal,
        }
    };
    // The furthest-behind report: the tab fills when everything's done.
    let progress = tab
        .root
        .leaves()
        .iter()
        .filter_map(|p| {
            let t = p.read(cx).terminal.read(cx);
            t.shell.lock().ok().and_then(|s| s.progress)
        })
        .min_by_key(|r| match r {
            Progress::Percent(n) | Progress::Failing(n) | Progress::Paused(n) => *n,
            Progress::Unknown => 0,
        });
    let tab_id = tab.id;
    let activity = tab.activity || tab.bell;
    let done = tab.done;
    let tab_bc = tab.broadcast && panes > 1;
    div()
        .id(SharedString::from(format!("tab-{tab_id}")))
        .occlude()
        .group("tab")
        .relative()
        .when(!vertical, |d| {
            d.h(px(24.))
                .min_w(px(TAB_MIN_W))
                .max_w(px(200.))
                .flex_shrink()
        })
        .when(vertical, |d| d.h(px(28.)).w_full())
        .pl(px(10.))
        .pr(px(6.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(7.))
        .border_1()
        .text_size(px(12.))
        .cursor_pointer()
        .when(active, |d| {
            d.bg(p.panel_2)
                .border_color(p.line_strong)
                .text_color(p.fg)
                .shadow(vec![gpui::BoxShadow {
                    color: p.shadow.opacity(0.45),
                    offset: gpui::point(px(0.), px(1.)),
                    blur_radius: px(4.),
                    spread_radius: px(0.),
                }])
        })
        .when(!active, |d| {
            d.border_color(gpui::transparent_black())
                .text_color(p.fg_dim)
                .hover(|s| s.bg(p.hover).text_color(p.fg_muted))
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, w, cx| {
                if let Some(ix) = this.tabs.iter().position(|t| t.id == tab_id) {
                    this.activate_tab(ix, w, cx);
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &gpui::MouseDownEvent, w, cx| {
                this.tab_menu(tab_id, ev.position, w, cx)
            }),
        )
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |this, _, w, cx| {
                if let Some(ix) = this.tabs.iter().position(|t| t.id == tab_id) {
                    this.request_close_tab(ix, w, cx);
                }
            }),
        )
        .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, w, cx| {
            if ev.click_count() == 2 {
                if let Some(t) = this.tabs.iter().find(|t| t.id == tab_id) {
                    let current = this.tab_title(t, cx);
                    this.open_dialog(super::DialogKind::RenameTab { tab_id, current }, w, cx);
                }
            }
        }))
        .when_some(dot, |d, c| d.child(ui::status_dot(c)))
        .when(
            dot.is_none() && badge.is_none() && busy != Busy::Idle,
            |d| {
                d.child(
                    ui::dot_matrix(
                        SharedString::from(format!("tab-busy-{tab_id}")),
                        ui::DotPattern::Orbit,
                        3,
                        11.,
                        if active { p.accent } else { p.fg_muted },
                    )
                    .active(busy == Busy::Working),
                )
            },
        )
        .when(
            dot.is_none() && badge.is_none() && busy == Busy::Idle,
            |d| d.child(icon(glyph, 12., if active { p.accent } else { p.fg_faint })),
        )
        .when_some(badge, |d, b| d.child(ui::protocol_badge(b, cx)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap(px(6.))
                .overflow_hidden()
                .child(
                    div()
                        .min_w_0()
                        .flex_shrink()
                        .truncate()
                        .child(parts.primary.clone()),
                )
                .when_some(parts.secondary.clone(), |d, s| {
                    d.child(
                        div()
                            .min_w_0()
                            .flex_shrink()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(if active { p.fg_dim } else { p.fg_faint })
                            .child(s),
                    )
                }),
        )
        .when(tab_bc, |d| d.child(icon(Icon::Broadcast, 12., p.accent)))
        .when_some(progress, |d, r| {
            let (share, color) = match r {
                Progress::Percent(n) => (n as f32 / 100.0, p.accent),
                Progress::Failing(n) => (n as f32 / 100.0, p.err),
                Progress::Paused(n) => (n as f32 / 100.0, p.warn),
                Progress::Unknown => (1.0, p.accent.opacity(0.4)),
            };
            d.child(
                div()
                    .absolute()
                    .left(px(8.))
                    .right(px(8.))
                    .bottom(px(1.))
                    .h(px(2.))
                    .rounded(px(1.))
                    .bg(p.hover)
                    .child(
                        div()
                            .h_full()
                            .rounded(px(1.))
                            .bg(color)
                            .w(gpui::relative(share.max(0.02))),
                    ),
            )
        })
        .when(panes > 1 && !tab_bc, |d| {
            d.child(
                div()
                    .text_size(px(10.5))
                    .font_family(ui::mono_font(cx))
                    .text_color(p.fg_faint)
                    .child(format!("{panes}")),
            )
        })
        .when_some(done.filter(|_| !active), |d, ok| {
            d.child(
                div()
                    .size(px(6.))
                    .rounded(px(3.))
                    .bg(if ok { p.ok } else { p.err }),
            )
        })
        .when(activity && !active && done.is_none(), |d| {
            d.child(div().size(px(6.)).rounded(px(3.)).bg(p.accent))
        })
        .child(
            div()
                .id(SharedString::from(format!("tab-close-{tab_id}")))
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .invisible()
                .when(active, |d| d.visible())
                .group_hover("tab", |s| s.visible())
                .hover(|s| s.bg(p.hover))
                .child(icon(Icon::Close, 12., p.fg_dim))
                .tooltip(ui::tip_for("Close tab", "close_tab", cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, w, cx| {
                    if let Some(ix) = this.tabs.iter().position(|t| t.id == tab_id) {
                        this.request_close_tab(ix, w, cx);
                    }
                })),
        )
        // No tip over an open menu.
        .when_some(tip.filter(|_| !univrs_ui::menu::is_open(ws)), |d, tip| {
            d.tooltip(tip.build())
        })
        .into_any_element()
}

/// Tabs down the left side (Layout → Tabs: Left).
pub fn tab_column(ws: &Workspace, cx: &mut Context<Workspace>) -> gpui::AnyElement {
    let p = ui::palette(cx);
    let a = cx.global::<AppState>().settings.appearance.clone();
    let margin = if a.pane_gap >= 0.5 {
        a.pane_gap + 2.0
    } else {
        0.0
    };
    let on_right = a.sidebar_side == "right";
    let mut list = div().flex().flex_col().gap(px(2.));
    for i in 0..ws.tabs.len() {
        list = list.child(tab_element(ws, i, true, cx));
    }
    div()
        .id("tab-column")
        .w(px(TAB_COLUMN_W))
        .flex_none()
        .h_full()
        .pl(px(if on_right && margin > 0.0 {
            0.0
        } else if on_right {
            6.0
        } else {
            margin.max(6.)
        }))
        .pr(px(if on_right {
            margin.max(6.)
        } else if margin > 0.0 {
            0.0
        } else {
            6.0
        }))
        .pt(px(2.))
        .pb(px(margin.max(6.)))
        .flex()
        .flex_col()
        .gap(px(4.))
        .when(margin <= 0.0 && !on_right, |d| {
            d.border_r_1().border_color(p.line)
        })
        .when(margin <= 0.0 && on_right, |d| {
            d.border_l_1().border_color(p.line)
        })
        .child(
            div()
                .id("tab-column-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(list),
        )
        .child(
            div()
                .id("tab-column-new")
                .h(px(28.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(7.))
                .text_size(px(12.))
                .text_color(p.fg_dim)
                .cursor_pointer()
                .hover(|s| s.bg(p.hover).text_color(p.fg))
                .child(icon(Icon::Plus, 12., p.fg_dim))
                .child("New tab")
                .on_click(cx.listener(|this, _, w, cx| {
                    let cwd = this
                        .focused_pane()
                        .and_then(|p| p.read(cx).terminal.read(cx).current_dir());
                    this.new_tab(SessionKind::Local, cwd, w, cx)
                })),
        )
        .into_any_element()
}
