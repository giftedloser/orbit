//! Right-click menus: one floating component for every app in the family.
//! Keyboard driven (↑↓ ↵ esc, or a letter to jump), shows each item's
//! shortcut, stays inside the window, and destructive items ask for a
//! second click.
//!
//! The menu lives on the view that opened it (`W`), which implements
//! [`MenuHost`] to say where it keeps the menu and where focus goes back to.

use crate::{self as ui, actions::*, icon, Icon};
use gpui::{
    div, prelude::*, px, App, Context, FocusHandle, MouseButton, Pixels, Point, SharedString,
    Window,
};
use std::rc::Rc;

pub type Run<W> = Rc<dyn Fn(&mut W, &mut Window, &mut Context<W>)>;

pub enum Entry<W> {
    Item {
        label: SharedString,
        icon: Option<Icon>,
        keys: Option<String>,
        enabled: bool,
        /// Red, and needs a second click.
        danger: bool,
        run: Run<W>,
    },
    Separator,
    /// What the menu acts on, as its first row: a title with a status chip.
    Header {
        title: SharedString,
        chip: Option<(SharedString, gpui::Hsla)>,
    },
}

/// An item showing the current shortcut of a named binding.
pub fn item<W: 'static>(
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    binding: Option<&str>,
    cx: &App,
    run: impl Fn(&mut W, &mut Window, &mut Context<W>) + 'static,
) -> Entry<W> {
    Entry::Item {
        label: label.into(),
        icon,
        keys: binding.and_then(|b| ui::host::shortcut(cx, b)),
        enabled: true,
        danger: false,
        run: Rc::new(run),
    }
}

impl<W> Entry<W> {
    pub fn enabled(mut self, on: bool) -> Self {
        if let Entry::Item { enabled, .. } = &mut self {
            *enabled = on;
        }
        self
    }
    pub fn danger(mut self) -> Self {
        if let Entry::Item { danger, .. } = &mut self {
            *danger = true;
        }
        self
    }
    fn selectable(&self) -> bool {
        matches!(self, Entry::Item { enabled: true, .. })
    }
}

pub struct ContextMenu<W> {
    position: Point<Pixels>,
    entries: Vec<Entry<W>>,
    selected: Option<usize>,
    /// Index of a destructive item that has been clicked once.
    armed: Option<usize>,
    focus: FocusHandle,
}

/// A view that can show a context menu.
pub trait MenuHost: Sized + 'static {
    fn menu_slot(&mut self) -> &mut Option<ContextMenu<Self>>;
    fn menu_ref(&self) -> Option<&ContextMenu<Self>>;
    /// The menu just closed: put focus back where it belongs.
    fn menu_closed(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

const WIDTH: f32 = 232.0;
const ROW_H: f32 = 26.0;
const SEP_H: f32 = 9.0;
const HEAD_H: f32 = 30.0;

/// Open a menu at `position` (window coordinates).
pub fn open<W: MenuHost>(
    this: &mut W,
    position: Point<Pixels>,
    entries: Vec<Entry<W>>,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    // Drop leading/trailing/double separators left by conditional items.
    let mut clean: Vec<Entry<W>> = Vec::with_capacity(entries.len());
    for e in entries {
        if matches!(e, Entry::Separator) && matches!(clean.last(), None | Some(Entry::Separator)) {
            continue;
        }
        clean.push(e);
    }
    while matches!(clean.last(), Some(Entry::Separator)) {
        clean.pop();
    }
    let focus = cx.focus_handle();
    window.focus(&focus);
    *this.menu_slot() = Some(ContextMenu {
        position,
        entries: clean,
        selected: None,
        armed: None,
        focus,
    });
    cx.notify();
}

pub fn close<W: MenuHost>(this: &mut W, window: &mut Window, cx: &mut Context<W>) {
    if this.menu_slot().take().is_some() {
        this.menu_closed(window, cx);
        cx.notify();
    }
}

pub fn is_open<W: MenuHost>(this: &W) -> bool {
    this.menu_ref().is_some()
}

/// Type a letter: jump to the next item starting with it.
fn jump<W: MenuHost>(this: &mut W, key: &str, cx: &mut Context<W>) {
    let Some(m) = this.menu_slot() else {
        return;
    };
    let n = m.entries.len();
    let start = m.selected.map(|s| s + 1).unwrap_or(0);
    for k in 0..n {
        let i = (start + k) % n;
        if let Entry::Item {
            label,
            enabled: true,
            ..
        } = &m.entries[i]
        {
            if label.to_lowercase().starts_with(key) {
                m.selected = Some(i);
                cx.notify();
                return;
            }
        }
    }
}

/// Demo/test helper: highlight the first item.
pub fn select_first<W: MenuHost>(this: &mut W, cx: &mut Context<W>) {
    step(this, 1, cx);
}

/// Demo/test helper: activate the highlighted item.
pub fn confirm_selected<W: MenuHost>(this: &mut W, window: &mut Window, cx: &mut Context<W>) {
    if let Some(i) = this.menu_ref().and_then(|m| m.selected) {
        activate(this, i, window, cx);
    }
}

fn step<W: MenuHost>(this: &mut W, delta: isize, cx: &mut Context<W>) {
    let Some(m) = this.menu_slot() else {
        return;
    };
    let n = m.entries.len() as isize;
    if n == 0 {
        return;
    }
    let mut i = m
        .selected
        .map(|s| s as isize)
        .unwrap_or(if delta > 0 { -1 } else { n });
    for _ in 0..n {
        i = (i + delta).rem_euclid(n);
        if m.entries[i as usize].selectable() {
            m.selected = Some(i as usize);
            break;
        }
    }
    cx.notify();
}

fn activate<W: MenuHost>(this: &mut W, ix: usize, window: &mut Window, cx: &mut Context<W>) {
    let Some(m) = this.menu_slot() else {
        return;
    };
    let Some(Entry::Item {
        enabled: true,
        danger,
        run,
        ..
    }) = m.entries.get(ix)
    else {
        return;
    };
    if *danger && m.armed != Some(ix) {
        m.armed = Some(ix);
        m.selected = Some(ix);
        cx.notify();
        return;
    }
    let run = run.clone();
    close(this, window, cx);
    run(this, window, cx);
}

/// The open menu, drawn over everything, or None.
pub fn render<W: MenuHost>(
    this: &W,
    window: &mut Window,
    cx: &mut Context<W>,
) -> Option<gpui::AnyElement> {
    let m = this.menu_ref()?;
    let p = ui::palette(cx);
    let height: f32 = 8.0
        + m.entries
            .iter()
            .map(|e| match e {
                Entry::Separator => SEP_H,
                Entry::Header { .. } => HEAD_H,
                _ => ROW_H,
            })
            .sum::<f32>();
    // Wide enough for the longest label beside its shortcut (a chord like
    // Ctrl+K Ctrl+Shift+U needs more than the usual width).
    let width = m
        .entries
        .iter()
        .map(|e| match e {
            Entry::Item { label, keys, .. } => {
                let k = keys
                    .as_ref()
                    .map_or(0.0, |k| k.chars().count() as f32 * 6.8 + 12.0);
                47.0 + label.chars().count() as f32 * 7.2 + k
            }
            _ => 0.0,
        })
        .fold(WIDTH, f32::max)
        .min(420.0);
    let vp = window.viewport_size();
    let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
    let x = f32::from(m.position.x).min(vw - width - 6.0).max(6.0);
    let mut y = f32::from(m.position.y);
    // Opening upward when there's no room below; the menu slides in
    // from the pointer's side either way.
    let mut rise = -4.0;
    if y + height > vh - 6.0 {
        y = (y - height).max(6.0);
        rise = 4.0;
    }

    let mut list = div().flex().flex_col();
    for (i, e) in m.entries.iter().enumerate() {
        list = list.child(match e {
            Entry::Separator => div()
                .h(px(SEP_H))
                .flex()
                .items_center()
                .px(px(6.))
                .child(div().h(px(1.)).w_full().bg(p.line))
                .into_any_element(),
            Entry::Header { title, chip } => div()
                .h(px(HEAD_H))
                .px(px(8.))
                .mb(px(2.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(p.line)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(ui::mono_font(cx))
                        .text_size(px(11.5))
                        .text_color(p.fg_muted)
                        .child(title.clone()),
                )
                .when_some(chip.clone(), |d, (text, color)| {
                    d.child(
                        div()
                            .flex_none()
                            .px(px(5.))
                            .h(px(16.))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .bg(color.opacity(0.13))
                            .text_color(color)
                            .font_family(ui::mono_font(cx))
                            .text_size(px(10.))
                            .child(text),
                    )
                })
                .into_any_element(),
            Entry::Item {
                label,
                icon: ic,
                keys,
                enabled,
                danger,
                ..
            } => {
                let selected = m.selected == Some(i) && *enabled;
                let armed = m.armed == Some(i);
                let fg = if !enabled {
                    p.fg_faint
                } else if *danger {
                    p.err
                } else {
                    p.fg
                };
                let label: SharedString = if armed {
                    "Click again to confirm".into()
                } else {
                    label.clone()
                };
                div()
                    .id(SharedString::from(format!("cm-{i}")))
                    .h(px(ROW_H))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .rounded(px(6.))
                    .text_size(px(12.5))
                    .text_color(fg)
                    .when(selected && !*danger, |d| d.bg(p.accent_soft))
                    .when(selected && *danger, |d| d.bg(p.err.opacity(0.14)))
                    .when(*enabled, |d| d.cursor_pointer())
                    .on_mouse_move(cx.listener(move |this: &mut W, _, _, cx| {
                        if let Some(m) = this.menu_slot() {
                            if m.selected != Some(i) && m.entries[i].selectable() {
                                m.selected = Some(i);
                                cx.notify();
                            }
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this: &mut W, _, w, cx| activate(this, i, w, cx)))
                    .child(
                        div()
                            .w(px(14.))
                            .flex_none()
                            .flex()
                            .justify_center()
                            .when_some(*ic, |d, ic| {
                                d.child(icon(
                                    ic,
                                    13.,
                                    if *enabled {
                                        if *danger {
                                            p.err
                                        } else if selected {
                                            p.accent
                                        } else {
                                            p.fg_dim
                                        }
                                    } else {
                                        p.fg_faint
                                    },
                                ))
                            }),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .when_some(keys.clone(), |d, k| {
                        d.child(
                            div()
                                .flex_none()
                                .text_size(px(11.))
                                .font_family(ui::mono_font(cx))
                                .text_color(p.fg_faint)
                                .child(k),
                        )
                    })
                    .into_any_element()
            }
        });
    }

    let menu = div()
        .id("context-menu")
        .key_context("Overlay ContextMenu")
        .track_focus(&m.focus)
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .p(px(4.))
        .rounded(px(10.))
        .bg(p.panel)
        .border_1()
        .border_color(p.line_strong)
        .shadow(vec![
            gpui::BoxShadow {
                color: p.shadow,
                offset: gpui::point(px(0.), px(10.)),
                blur_radius: px(28.),
                spread_radius: px(0.),
            },
            gpui::BoxShadow {
                color: p.shadow.opacity(0.5),
                offset: gpui::point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
            },
        ])
        .on_action(cx.listener(|this: &mut W, _: &Dismiss, w, cx| close(this, w, cx)))
        .on_action(cx.listener(|this: &mut W, _: &SelectNext, _, cx| step(this, 1, cx)))
        .on_action(cx.listener(|this: &mut W, _: &SelectPrevious, _, cx| step(this, -1, cx)))
        .on_action(cx.listener(|this: &mut W, _: &Confirm, w, cx| {
            if let Some(i) = this.menu_ref().and_then(|m| m.selected) {
                activate(this, i, w, cx);
            }
        }))
        .on_key_down(cx.listener(|this: &mut W, ev: &gpui::KeyDownEvent, _, cx| {
            let k = &ev.keystroke;
            let plain = !(k.modifiers.platform || k.modifiers.control || k.modifiers.alt);
            if plain && k.key.chars().count() == 1 && k.key.chars().all(char::is_alphanumeric) {
                jump(this, &k.key.to_lowercase(), cx);
                cx.stop_propagation();
            }
        }))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .child(list);

    Some(
        div()
            .id("context-menu-catcher")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this: &mut W, _, w, cx| close(this, w, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this: &mut W, _, w, cx| close(this, w, cx)),
            )
            .child(ui::animate_in(menu, "context-menu-in", 140, move |d, t| {
                d.opacity(t).top(px(y + rise * (1.0 - t)))
            }))
            .into_any_element(),
    )
}
