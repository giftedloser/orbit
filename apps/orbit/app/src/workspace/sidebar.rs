//! The library: Scripts and Hosts. Opens on demand (⌘⇧S / ⌘⇧H) and is fully
//! keyboard driven. Floating, it is a sheet over the terminal that gets out
//! of the way after you run something, so the window stays clean. Docked, it
//! is a card beside the terminal that stays, framed and sized as Moon's is.

use super::Workspace;
use crate::{
    actions::*,
    state::AppState,
    ui::{self, icon, Icon},
};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Hsla, MouseButton, SharedString, Window,
};
use univrs_core::{
    fuzzy,
    hosts::{Host, Protocol},
    scripts::Script,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidebarPanel {
    Scripts,
    Hosts,
}

const SHEET_W: f32 = 312.0;
/// Docked: Moon's library width, the narrowest it gets, and the width every
/// terminal side by side keeps.
const DOCK_W: f32 = 288.0;
const DOCK_MIN: f32 = 200.0;
const MIN_PANE: f32 = 300.0;

/// How wide the docked library is with `room` for it and the terminals: it
/// narrows before they do, and steps aside rather than crowd them.
fn dock_width(room: f32, cost: f32, columns: usize, divider: f32) -> Option<f32> {
    let panes = columns as f32 * MIN_PANE + columns.saturating_sub(1) as f32 * divider;
    let fit = room - cost - panes;
    (fit >= DOCK_MIN).then_some(DOCK_W.min(fit))
}

/// The docked library's frame: its width, the space round it, and what it
/// takes from the terminals. None when it floats, or there's no room.
#[derive(Clone, Copy)]
pub struct Dock {
    pub width: f32,
    pub margin: f32,
    pub cost: f32,
    pub cards: bool,
}

pub fn dock(ws: &Workspace, window: &Window, cx: &App) -> Option<Dock> {
    let a = &cx.global::<AppState>().settings.appearance;
    if !a.library_docked {
        return None;
    }
    let cards = a.pane_gap >= 0.5;
    let margin = if cards {
        ui::chrome::Spacing::of(a.pane_gap).gap
    } else {
        8.0
    };
    let cost = if cards { margin } else { 2.0 * margin };
    let sides = if cards { margin * 2.0 } else { 0.0 };
    let tabs = if a.tab_position == "left" {
        super::titlebar::TAB_COLUMN_W
    } else {
        0.0
    };
    let room = f32::from(window.viewport_size().width) - sides - tabs;
    let columns = ws
        .tabs
        .get(ws.active)
        .filter(|t| t.zoomed.is_none())
        .map_or(1, |t| t.root.columns());
    let divider = if cards { a.pane_gap } else { 1.0 };
    dock_width(room, cost, columns, divider).map(|width| Dock {
        width,
        margin,
        cost,
        cards,
    })
}

enum Row {
    Header {
        label: String,
        count: usize,
        collapsed: bool,
        key: String,
    },
    Script(Script),
    Host(Host),
}

impl Row {
    fn selectable(&self) -> bool {
        !matches!(self, Row::Header { .. })
    }
}

fn rows(ws: &Workspace, panel: SidebarPanel, filter: &str, cx: &App) -> Vec<Row> {
    let state = cx.global::<AppState>();
    let mut out = Vec::new();
    match panel {
        SidebarPanel::Scripts => {
            let scripts = state.scripts.scripts.clone();
            if !filter.is_empty() {
                let query = fuzzy::Query::new(filter);
                let mut scored: Vec<(i32, Script)> = scripts
                    .into_iter()
                    .filter_map(|s| {
                        let hay = format!("{} {} {} {}", s.name, s.folder, s.description, s.body);
                        query.rank(&hay).map(|sc| (sc, s))
                    })
                    .collect();
                scored.sort_by_key(|x| std::cmp::Reverse(x.0));
                out.extend(scored.into_iter().map(|(_, s)| Row::Script(s)));
                return out;
            }
            let mut folders: Vec<String> = scripts.iter().map(|s| s.folder.clone()).collect();
            folders.sort_by_cached_key(|f| (f.is_empty(), f.to_lowercase(), f.clone()));
            folders.dedup();
            for f in folders {
                let items: Vec<Script> =
                    scripts.iter().filter(|s| s.folder == f).cloned().collect();
                let collapsed = ws.collapsed_folders.contains(&f);
                out.push(Row::Header {
                    label: if f.is_empty() {
                        "Unsorted".into()
                    } else {
                        f.clone()
                    },
                    count: items.len(),
                    collapsed,
                    key: f.clone(),
                });
                if !collapsed {
                    out.extend(items.into_iter().map(Row::Script));
                }
            }
        }
        SidebarPanel::Hosts => {
            let mut hosts: Vec<Host> = state.hosts.hosts.clone();
            hosts.extend(state.ssh_hosts.iter().cloned());
            if !filter.is_empty() {
                let query = fuzzy::Query::new(filter);
                let mut scored: Vec<(i32, Host)> = hosts
                    .into_iter()
                    .filter_map(|h| {
                        let hay = format!("{} {} {} {}", h.name, h.host, h.group, h.user);
                        query.rank(&hay).map(|s| (s, h))
                    })
                    .collect();
                scored.sort_by_key(|x| std::cmp::Reverse(x.0));
                out.extend(scored.into_iter().map(|(_, h)| Row::Host(h)));
                return out;
            }
            let mut groups: Vec<String> = hosts.iter().map(|h| h.group.clone()).collect();
            groups.sort_by_cached_key(|g| {
                (
                    g.starts_with('~'),
                    g.is_empty(),
                    g.to_lowercase(),
                    g.clone(),
                )
            });
            groups.dedup();
            for g in groups {
                let items: Vec<Host> = hosts.iter().filter(|h| h.group == g).cloned().collect();
                let key = format!("host:{g}");
                let collapsed = ws.collapsed_folders.contains(&key);
                out.push(Row::Header {
                    label: if g.is_empty() {
                        "Saved".into()
                    } else {
                        g.clone()
                    },
                    count: items.len(),
                    collapsed,
                    key,
                });
                if !collapsed {
                    out.extend(items.into_iter().map(Row::Host));
                }
            }
        }
    }
    out
}

/// Number of selectable rows (for keyboard navigation bounds).
fn selectable_count(ws: &Workspace, panel: SidebarPanel, cx: &App) -> usize {
    let filter = ws.sidebar_filter.read(cx).text().to_string();
    rows(ws, panel, &filter, cx)
        .iter()
        .filter(|r| r.selectable())
        .count()
}

/// Child index (headers included) of the `sel`-th selectable row.
fn child_index(ws: &Workspace, panel: SidebarPanel, sel: usize, cx: &App) -> Option<usize> {
    let filter = ws.sidebar_filter.read(cx).text().to_string();
    rows(ws, panel, &filter, cx)
        .iter()
        .enumerate()
        .filter(|(_, r)| r.selectable())
        .nth(sel)
        .map(|(i, _)| i)
}

fn move_selection(ws: &mut Workspace, delta: isize, cx: &mut Context<Workspace>) {
    let Some(panel) = ws.sidebar else { return };
    let n = selectable_count(ws, panel, cx);
    if n == 0 {
        return;
    }
    ws.library_sel = (ws.library_sel as isize + delta).rem_euclid(n as isize) as usize;
    if let Some(ix) = child_index(ws, panel, ws.library_sel, cx) {
        // The first row brings its folder's heading back with it.
        let ix = if ws.library_sel == 0 { 0 } else { ix };
        ws.library_scroll.scroll_to_item(ix);
    }
    cx.notify();
}

fn activate_selected(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(panel) = ws.sidebar else { return };
    let filter = ws.sidebar_filter.read(cx).text().to_string();
    let picked = rows(ws, panel, &filter, cx)
        .into_iter()
        .filter(|r| r.selectable())
        .nth(ws.library_sel);
    match picked {
        Some(Row::Script(s)) => {
            ws.close_library(window, cx);
            ws.run_script(s, window, cx);
        }
        Some(Row::Host(h)) => {
            ws.close_library(window, cx);
            ws.open_host(h, window, cx);
        }
        _ => {}
    }
}

/// A stable, theme-derived colour per folder / protocol, for row tiles.
fn protocol_hue(proto: Protocol, cx: &App) -> Hsla {
    let p = ui::palette(cx);
    match proto {
        Protocol::Ssh => p.accent,
        Protocol::Mosh => p.ok,
        Protocol::Telnet => p.warn,
        Protocol::Serial => p.secret,
        Protocol::Command => p.fg_muted,
    }
}

/// The library as it sits now: a card beside the terminal, or a sheet over it.
pub fn render(
    ws: &mut Workspace,
    panel: SidebarPanel,
    docked: Option<Dock>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let p = ui::palette(cx);
    let a = cx.global::<AppState>().settings.appearance.clone();
    let overrides = cx.global::<AppState>().settings.keybindings.clone();
    let margin = if a.pane_gap >= 0.5 {
        ui::chrome::Spacing::of(a.pane_gap).gap
    } else {
        8.0
    };
    let on_right = cx.global::<AppState>().settings.appearance.sidebar_side == "right";
    let filter = ws.sidebar_filter.read(cx).text().to_string();
    let all = rows(ws, panel, &filter, cx);
    let total_items = all.iter().filter(|r| r.selectable()).count();
    ws.library_sel = ws.library_sel.min(total_items.saturating_sub(1));
    // Docked, a row is only marked while the library has the keyboard.
    let marked = docked.is_none()
        || ws
            .sidebar_filter
            .read(cx)
            .focus_handle
            .contains_focused(window, cx);
    let sel = if marked { ws.library_sel } else { usize::MAX };

    let mut list = div()
        .id("library-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&ws.library_scroll)
        .px(px(8.))
        .pb(px(10.))
        .flex()
        .flex_col();
    let empty = all.is_empty();
    let mut k = 0usize;
    for row in all {
        list = list.child(match row {
            Row::Header {
                label,
                count,
                collapsed,
                key,
            } => folder_header(label, count, collapsed, key, cx).into_any_element(),
            Row::Script(s) => {
                let is_sel = k == sel;
                k += 1;
                script_row(s, is_sel, k - 1, cx).into_any_element()
            }
            Row::Host(h) => {
                let is_sel = k == sel;
                k += 1;
                host_row(h, is_sel, k - 1, cx).into_any_element()
            }
        });
    }

    let body: AnyElement = if empty && filter.is_empty() {
        match panel {
            SidebarPanel::Scripts => empty_state(
                "No scripts yet",
                "Save commands you run often. Use {{name}} for values you fill in each time.",
                "New script",
                cx,
                |this, w, cx| this.edit_script(None, w, cx),
            ),
            SidebarPanel::Hosts => empty_state(
                "No hosts yet",
                "Save SSH, Mosh, Telnet or serial connections. Hosts in ~/.ssh/config show up here automatically.",
                "New host",
                cx,
                |this, w, cx| this.edit_host(None, w, cx),
            ),
        }
    } else if empty {
        div()
            .flex_1()
            .pt(px(36.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .font_family(ui::display_font(cx))
                    .text_size(px(17.))
                    .text_color(p.fg_muted)
                    .child("Nothing matches"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.fg_faint)
                    .child(format!(
                        "No {} for “{filter}”",
                        match panel {
                            SidebarPanel::Scripts => "scripts",
                            SidebarPanel::Hosts => "hosts",
                        }
                    )),
            )
            .into_any_element()
    } else {
        list.into_any_element()
    };

    let segment = |id: &'static str,
                   target: SidebarPanel,
                   i: Icon,
                   label: &'static str,
                   binding: &'static str,
                   cx: &mut Context<Workspace>| {
        let active = panel == target;
        let keys = shortcut_for(binding, &overrides);
        div()
            .id(id)
            .flex_1()
            .h(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(12.))
            .when(active, |d| {
                d.bg(p.panel_2)
                    .border_1()
                    .border_color(p.line_strong)
                    .text_color(p.fg)
                    .shadow(vec![gpui::BoxShadow {
                        color: p.shadow.opacity(0.5),
                        offset: gpui::point(px(0.), px(1.)),
                        blur_radius: px(3.),
                        spread_radius: px(0.),
                    }])
            })
            .when(!active, |d| {
                d.text_color(p.fg_dim).hover(|s| s.text_color(p.fg_muted))
            })
            .child(icon(i, 13., if active { p.accent } else { p.fg_dim }))
            .child(label)
            .tooltip(ui::tip(label, keys.clone()))
            .on_click(cx.listener(move |this, _, w, cx| {
                if this.sidebar != Some(target) {
                    this.toggle_library(Some(target), w, cx)
                }
            }))
    };

    let add_label = match panel {
        SidebarPanel::Scripts => "New script",
        SidebarPanel::Hosts => "New host",
    };

    let sheet = ui::panel_card(cx)
        .id("library")
        .key_context("Overlay Library")
        .map(|d| match docked {
            Some(_) => d.w_full().h_full().flex_none(),
            None => d
                .absolute()
                .top(px(2.))
                .when(!on_right, |d| d.left(px(margin)))
                .when(on_right, |d| d.right(px(margin)))
                .bottom(px(margin))
                .w(px(SHEET_W))
                .max_w(gpui::relative(0.9)),
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_action(cx.listener(|this, _: &Dismiss, w, cx| this.close_library(w, cx)))
        .on_action(cx.listener(|this, _: &SelectNext, _, cx| move_selection(this, 1, cx)))
        .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| move_selection(this, -1, cx)))
        .on_action(cx.listener(|this, _: &Confirm, w, cx| activate_selected(this, w, cx)))
        .on_action(cx.listener(|this, _: &SwitchPanel, w, cx| {
            let next = match this.sidebar {
                Some(SidebarPanel::Scripts) => SidebarPanel::Hosts,
                _ => SidebarPanel::Scripts,
            };
            this.toggle_library(Some(next), w, cx)
        }))
        .child(
            div()
                .px(px(12.))
                .pt(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .p(px(3.))
                        .flex()
                        .gap(px(3.))
                        .rounded(px(10.))
                        .bg(p.bg)
                        .child(segment(
                            "lib-scripts",
                            SidebarPanel::Scripts,
                            Icon::Scripts,
                            "Scripts",
                            "show_scripts",
                            cx,
                        ))
                        .child(segment(
                            "lib-hosts",
                            SidebarPanel::Hosts,
                            Icon::Server,
                            "Hosts",
                            "show_hosts",
                            cx,
                        )),
                )
                .child(
                    ui::icon_button("lib-add", Icon::Plus, false, cx)
                        .size(px(30.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(p.line)
                        .tooltip(ui::tip(add_label, None))
                        .on_click(cx.listener(move |this, _, w, cx| match panel {
                            SidebarPanel::Scripts => this.edit_script(None, w, cx),
                            SidebarPanel::Hosts => this.edit_host(None, w, cx),
                        })),
                ),
        )
        .child(
            div().px(px(12.)).pt(px(10.)).pb(px(6.)).child(
                div()
                    .h(px(30.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(9.))
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.line)
                    .text_size(px(12.5))
                    .child(icon(Icon::Search, 13., p.fg_faint))
                    .child(div().flex_1().child(ws.sidebar_filter.clone()))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_family(ui::mono_font(cx))
                            .text_color(p.fg_faint)
                            .child(total_items.to_string()),
                    ),
            ),
        )
        .child(body);

    if let Some(dock) = docked {
        return div()
            .flex_none()
            .w(px(dock.width + dock.cost))
            .h_full()
            .pt(px(2.))
            .pb(px(dock.margin))
            .when(!on_right || !dock.cards, |d| d.pl(px(dock.margin)))
            .when(on_right || !dock.cards, |d| d.pr(px(dock.margin)))
            .child(sheet)
            .into_any_element();
    }
    let sheet = ui::animate_in(sheet, "library-in", 180, move |d, t| {
        let inset = px(margin - 14.0 * (1.0 - t));
        if on_right {
            d.opacity(t).right(inset)
        } else {
            d.opacity(t).left(inset)
        }
    });
    let scrim = p.bg.opacity(0.28);
    // Click anywhere outside the sheet to dismiss it.
    div()
        .id("library-scrim")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, w, cx| this.close_library(w, cx)),
        )
        .child(ui::animate_in(
            div().absolute().inset_0().bg(scrim),
            "library-scrim-in",
            180,
            |d, t| d.opacity(t),
        ))
        .child(sheet)
        .into_any_element()
}

fn folder_header(
    label: String,
    count: usize,
    collapsed: bool,
    key: String,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let p = ui::palette(cx);
    div()
        .id(SharedString::from(format!("folder-{key}")))
        .mt(px(8.))
        .px(px(6.))
        .h(px(24.))
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_color(p.fg_faint)
        .hover(|s| s.text_color(p.fg_muted))
        .child(div().flex_1().text_size(px(11.5)).child(label))
        .child(
            div()
                .text_size(px(10.5))
                .font_family(ui::mono_font(cx))
                .child(count.to_string()),
        )
        .child(icon(
            if collapsed {
                Icon::ChevronRight
            } else {
                Icon::ChevronDown
            },
            12.,
            p.fg_faint,
        ))
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.collapsed_folders.remove(&key) {
                this.collapsed_folders.insert(key.clone());
            }
            cx.notify();
        }))
}

fn row_shell(
    id: SharedString,
    selected: bool,
    index: usize,
    cx: &mut Context<Workspace>,
) -> gpui::Stateful<gpui::Div> {
    let p = ui::palette(cx);
    div()
        .id(id.clone())
        .group(id)
        .relative()
        .px(px(6.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded(px(6.))
        .cursor_pointer()
        .when(selected, |d| d.bg(p.accent_soft))
        .when(!selected, |d| d.hover(|s| s.bg(p.hover)))
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            if this.library_sel != index {
                this.library_sel = index;
                cx.notify();
            }
        }))
}

fn edit_button(
    id: SharedString,
    group: SharedString,
    i: Icon,
    cx: &mut Context<Workspace>,
) -> gpui::Stateful<gpui::Div> {
    let p = ui::palette(cx);
    div()
        .id(id)
        .size(px(24.))
        .flex_none()
        .flex()
        // Keep the button in layout so its children are prepainted before it appears.
        .invisible()
        .group_hover(group, |st| st.visible())
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .hover(|st| st.bg(p.hover))
        .child(icon(i, 13., p.fg_dim))
}

fn run_hint(selected: bool, label: &'static str, cx: &App) -> impl IntoElement {
    let p = ui::palette(cx);
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(10.5))
        .text_color(p.fg_dim)
        .child(label)
        .child(ui::kbd("↵", cx))
        .when(!selected, |d| d.hidden())
}

fn script_row(
    s: Script,
    selected: bool,
    index: usize,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let p = ui::palette(cx);
    let secret = s.has_secret();
    let params = s.params();
    let id = s.id.clone();
    let run_script = s.clone();
    let edit_script = s.clone();
    let menu_script = s.clone();
    let preview = s
        .body
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string();
    let group = SharedString::from(format!("script-{id}"));
    row_shell(group.clone(), selected, index, cx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(if secret { p.secret } else { p.fg })
                                .child(s.name.clone()),
                        )
                        .when(secret, |d| d.child(icon(Icon::Lock, 11., p.secret)))
                        .when(s.confirm, |d| d.child(icon(Icon::Warning, 12., p.warn)))
                        .when(!params.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_size(px(10.5))
                                    .text_color(p.fg_faint)
                                    .child(format!(
                                        "{} param{}",
                                        params.len(),
                                        if params.len() == 1 { "" } else { "s" }
                                    )),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(10.5))
                        .font_family(ui::mono_font(cx))
                        .text_color(p.fg_faint)
                        .child(preview),
                ),
        )
        .child(run_hint(selected, "Run", cx))
        .child(
            edit_button(
                SharedString::from(format!("edit-{id}")),
                group,
                Icon::Edit,
                cx,
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                cx.stop_propagation();
                this.edit_script(Some(edit_script.clone()), w, cx)
            })),
        )
        .on_click(cx.listener(move |this, _, w, cx| {
            this.close_library(w, cx);
            this.run_script(run_script.clone(), w, cx)
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &gpui::MouseDownEvent, w, cx| {
                this.script_menu(menu_script.clone(), ev.position, w, cx)
            }),
        )
}

fn host_row(
    h: Host,
    selected: bool,
    index: usize,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let p = ui::palette(cx);
    let id = h.id.clone();
    let open = h.clone();
    let edit = h.clone();
    let menu_host = h.clone();
    let editable = !h.from_ssh_config;
    let color = protocol_hue(h.protocol, cx);
    let group = SharedString::from(format!("host-{id}"));
    row_shell(group.clone(), selected, index, cx)
        .child(
            div()
                .w(px(34.))
                .flex_none()
                .text_size(px(10.5))
                .font_family(ui::mono_font(cx))
                .text_color(color)
                .child(h.protocol.label().to_lowercase()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(p.fg)
                        .child(h.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(10.5))
                        .font_family(ui::mono_font(cx))
                        .text_color(p.fg_faint)
                        .child(h.subtitle()),
                ),
        )
        .child(run_hint(selected, "Connect", cx))
        .child(
            edit_button(
                SharedString::from(format!("hedit-{id}")),
                group,
                if editable { Icon::Edit } else { Icon::Copy },
                cx,
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                cx.stop_propagation();
                let mut host = edit.clone();
                if host.from_ssh_config {
                    // Copy into saved hosts so it can be customised.
                    host.id = univrs_core::scripts::new_id();
                    host.from_ssh_config = false;
                    host.group = String::new();
                    if host.host.is_empty() {
                        host.host = host.name.clone();
                    }
                }
                this.edit_host(Some(host), w, cx)
            })),
        )
        .on_click(cx.listener(move |this, _, w, cx| {
            this.close_library(w, cx);
            this.open_host(open.clone(), w, cx)
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &gpui::MouseDownEvent, w, cx| {
                this.host_menu(menu_host.clone(), ev.position, w, cx)
            }),
        )
}

fn empty_state(
    title: &'static str,
    body: &'static str,
    action: &'static str,
    cx: &mut Context<Workspace>,
    on_click: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> AnyElement {
    let p = ui::palette(cx);
    div()
        .flex_1()
        .px(px(22.))
        .pt(px(36.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(div().pb(px(8.)).child(ui::dot_matrix(
            SharedString::from(format!("empty-art-{title}")),
            ui::DotPattern::Ripple,
            9,
            54.,
            p.accent,
        )))
        .child(
            div()
                .pt(px(4.))
                .font_family(ui::display_font(cx))
                .text_size(px(20.))
                .text_color(p.fg)
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(p.fg_dim)
                .text_center()
                .line_height(px(18.))
                .child(body),
        )
        .child(
            div().pt(px(6.)).child(
                ui::button(
                    SharedString::from(format!("empty-{title}")),
                    action,
                    ui::ButtonKind::Primary,
                    cx,
                )
                .on_click(cx.listener(move |this, _, w, cx| on_click(this, w, cx))),
            ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_docked_library_narrows_then_steps_aside() {
        // Room for both at Moon's width.
        assert_eq!(dock_width(1240.0, 8.0, 1, 6.0), Some(DOCK_W));
        // The terminal keeps its width; the library gives way first.
        assert_eq!(dock_width(558.0, 8.0, 1, 6.0), Some(250.0));
        assert_eq!(dock_width(508.0, 8.0, 1, 6.0), Some(DOCK_MIN));
        assert_eq!(dock_width(507.0, 8.0, 1, 6.0), None);
        // Every column side by side counts, and what divides them.
        assert_eq!(dock_width(900.0, 8.0, 2, 6.0), Some(286.0));
        assert_eq!(dock_width(900.0, 8.0, 3, 6.0), None);
    }
}
