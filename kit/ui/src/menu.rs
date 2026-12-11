//! Menus: one floating component for every app in the family, for right
//! clicks and for the app menu (☰). Keyboard driven (↑↓ ↵ esc, ← → in and
//! out of submenus, or a letter to jump), shows each item's shortcut, stays
//! inside the window, and destructive items ask for a second click.
//!
//! Submenus open beside their row. In a window too narrow for two menus
//! side by side they slide in over it, with a way back on top. A dock can
//! instead give the app menu a window of its own ([`open_app_over`]), which
//! has the room.
//!
//! The menu lives on the view that opened it (`W`), which implements
//! [`MenuHost`] to say where it keeps the menu and where focus goes back to.

use crate::{self as ui, actions::*, icon, Icon};
use gpui::{
    div, prelude::*, px, AnyWindowHandle, App, Context, FocusHandle, MouseButton, Pixels, Point,
    ScrollHandle, SharedString, Window,
};
use std::{rc::Rc, time::Duration};

pub type Run<W> = Rc<dyn Fn(&mut W, &mut Window, &mut Context<W>)>;

pub enum Entry<W> {
    Item {
        label: SharedString,
        icon: Option<Icon>,
        keys: Option<String>,
        enabled: bool,
        /// Red, and needs a second click.
        danger: bool,
        /// A setting that is on or off: a tick, or the space for one.
        checked: Option<bool>,
        run: Run<W>,
    },
    /// A row that opens more rows.
    Sub {
        label: SharedString,
        icon: Option<Icon>,
        entries: Vec<Entry<W>>,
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
        checked: None,
        run: Rc::new(run),
    }
}

/// A row that opens `entries`. With nothing in it that can be chosen, it
/// shows but doesn't open.
pub fn sub<W>(
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    entries: Vec<Entry<W>>,
) -> Entry<W> {
    Entry::Sub {
        label: label.into(),
        icon,
        entries: tidy(entries),
    }
}

/// Drop leading, trailing and double separators left by conditional items.
fn tidy<W>(entries: Vec<Entry<W>>) -> Vec<Entry<W>> {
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
    clean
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
    /// Show a tick when `on`.
    pub fn checked(mut self, on: bool) -> Self {
        if let Entry::Item { checked, .. } = &mut self {
            *checked = Some(on);
        }
        self
    }
    /// Whether the row can be chosen.
    pub fn selectable(&self) -> bool {
        match self {
            Entry::Item { enabled, .. } => *enabled,
            Entry::Sub { entries, .. } => entries.iter().any(Entry::selectable),
            _ => false,
        }
    }
    pub fn label(&self) -> Option<&SharedString> {
        match self {
            Entry::Item { label, .. } | Entry::Sub { label, .. } => Some(label),
            _ => None,
        }
    }
    fn height(&self) -> f32 {
        match self {
            Entry::Separator => SEP_H,
            Entry::Header { .. } => HEAD_H + 2.0,
            _ => ROW_H,
        }
    }
}

/// Which menus are open and what is highlighted in each: `path` is the row
/// opened at each level, so there is always one more level than that.
struct Nav {
    path: Vec<usize>,
    selected: Vec<Option<usize>>,
    /// The level the keyboard moves in.
    active: usize,
    /// A destructive item that has been clicked once.
    armed: Option<(usize, usize)>,
    /// The row the pointer is resting on, waiting to open or to close
    /// what is open beside it.
    pending: Option<(usize, usize)>,
    /// Counts waits, so one that was overtaken does nothing.
    wait: u64,
}

impl Nav {
    fn new() -> Self {
        Nav {
            path: Vec::new(),
            selected: vec![None],
            active: 0,
            armed: None,
            pending: None,
            wait: 0,
        }
    }

    /// The rows at a level.
    fn rows<'a, W>(&self, root: &'a [Entry<W>], depth: usize) -> &'a [Entry<W>] {
        let mut rows = root;
        for &i in self.path.iter().take(depth) {
            match rows.get(i) {
                Some(Entry::Sub { entries, .. }) => rows = entries,
                _ => return &[],
            }
        }
        rows
    }

    /// Close every level below `depth`.
    fn keep(&mut self, depth: usize) {
        self.path.truncate(depth);
        self.selected.truncate(depth + 1);
        self.active = self.active.min(depth);
        self.armed = None;
        self.pending = None;
        self.wait += 1;
    }

    /// Open the submenu at `ix`; false when that row isn't one.
    fn open<W>(&mut self, root: &[Entry<W>], depth: usize, ix: usize) -> bool {
        match self.rows(root, depth).get(ix) {
            Some(e @ Entry::Sub { .. }) if e.selectable() => {}
            _ => return false,
        }
        if self.path.get(depth) != Some(&ix) {
            self.keep(depth);
            self.path.push(ix);
            self.selected.push(None);
        }
        self.selected[depth] = Some(ix);
        true
    }

    /// Open the highlighted submenu and move into it.
    fn enter<W>(&mut self, root: &[Entry<W>]) -> bool {
        let depth = self.active;
        let Some(ix) = self.selected[depth] else {
            return false;
        };
        if !self.open(root, depth, ix) {
            return false;
        }
        self.keep(depth + 1);
        self.active = depth + 1;
        self.selected[depth + 1] = None;
        self.step(root, 1);
        true
    }

    /// Back out of a submenu; false at the top.
    fn leave(&mut self) -> bool {
        if self.active == 0 {
            return false;
        }
        self.keep(self.active - 1);
        true
    }

    fn step<W>(&mut self, root: &[Entry<W>], delta: isize) {
        let from = self.selected[self.active].map(|s| s as isize);
        let n = self.rows(root, self.active).len() as isize;
        self.seek(root, from.unwrap_or(if delta > 0 { -1 } else { n }), delta);
    }

    /// Highlight the next row that can be chosen after `from`, wrapping.
    fn seek<W>(&mut self, root: &[Entry<W>], from: isize, delta: isize) {
        self.keep(self.active);
        let rows = self.rows(root, self.active);
        let n = rows.len() as isize;
        let mut i = from;
        for _ in 0..n {
            i = (i + delta).rem_euclid(n);
            if rows[i as usize].selectable() {
                self.selected[self.active] = Some(i as usize);
                return;
            }
        }
    }

    /// Type a letter: jump to the next item starting with it.
    fn jump<W>(&mut self, root: &[Entry<W>], key: &str) {
        let rows = self.rows(root, self.active);
        let n = rows.len();
        let start = self.selected[self.active].map_or(0, |s| s + 1);
        let hit = (0..n).map(|k| (start + k) % n).find(|&i| {
            rows[i].selectable()
                && rows[i]
                    .label()
                    .is_some_and(|l| l.to_lowercase().starts_with(key))
        });
        if let Some(i) = hit {
            self.keep(self.active);
            self.selected[self.active] = Some(i);
        }
    }

    /// The pointer is on a row. Moving across other rows on the way into a
    /// submenu must not close it, so what is open beside the row only
    /// changes once the pointer has rested ([`Nav::settle`]).
    fn hover<W>(&mut self, root: &[Entry<W>], depth: usize, ix: usize) -> Hover {
        let rows = self.rows(root, depth);
        if !rows.get(ix).is_some_and(Entry::selectable) {
            return Hover::Nothing;
        }
        let changed = self.active != depth || self.selected[depth] != Some(ix);
        self.active = depth;
        self.selected[depth] = Some(ix);
        // The way here stays lit.
        for (d, &i) in self.path.iter().enumerate().take(depth) {
            self.selected[d] = Some(i);
        }
        if self.armed.is_some_and(|a| a != (depth, ix)) {
            self.armed = None;
        }
        let is_sub = matches!(rows[ix], Entry::Sub { .. });
        let open = self.path.get(depth).copied();
        if open == Some(ix) || (open.is_none() && !is_sub) {
            if self.pending.take().is_some() {
                self.wait += 1;
            }
        } else if self.pending != Some((depth, ix)) {
            self.pending = Some((depth, ix));
            self.wait += 1;
            return Hover::Wait(self.wait, open.is_some());
        }
        if changed {
            Hover::Changed
        } else {
            Hover::Nothing
        }
    }

    /// The pointer stayed on a row: open it, or close what was open.
    fn settle<W>(&mut self, root: &[Entry<W>], wait: u64) -> bool {
        if self.wait != wait {
            return false;
        }
        let Some((depth, ix)) = self.pending.take() else {
            return false;
        };
        if !self.open(root, depth, ix) {
            self.keep(depth);
        }
        true
    }
}

#[derive(Debug, PartialEq)]
enum Hover {
    Nothing,
    Changed,
    /// Wait, then settle; whether something else is open beside it.
    Wait(u64, bool),
}

pub struct ContextMenu<W> {
    position: Point<Pixels>,
    entries: Vec<Entry<W>>,
    /// The app menu, whose button stays lit while it's open. It hangs from
    /// the right end of the title bar: `position` is its top right corner.
    app: bool,
    nav: Nav,
    /// The window the menu belongs to, when it is drawn in one of its own.
    over: Option<AnyWindowHandle>,
    /// Submenus slide in over the menu: no room for them beside it.
    slide: bool,
    /// The last move went back, so the menu slides in from the left.
    back: bool,
    scroll: Vec<ScrollHandle>,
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
const MAX_W: f32 = 420.0;
const ROW_H: f32 = 26.0;
const SEP_H: f32 = 9.0;
const HEAD_H: f32 = 30.0;
/// Above the first row and below the last: padding and border.
const EDGE: f32 = 5.0;
/// The space kept between a menu and the window's edge.
const GAP: f32 = 6.0;

/// Open the app menu (☰) with its top right corner at `position` (window
/// coordinates), under a button at the right end of the title bar.
pub fn open_app<W: MenuHost>(
    this: &mut W,
    position: Point<Pixels>,
    entries: Vec<Entry<W>>,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    open(this, position, entries, window, cx);
    if let Some(m) = this.menu_slot() {
        m.app = true;
    }
}

/// The same, to be drawn in another window with [`render_over`]. What you
/// pick still runs in this one. Returns the focus the other window needs.
pub fn open_app_over<W: MenuHost>(
    this: &mut W,
    position: Point<Pixels>,
    entries: Vec<Entry<W>>,
    window: &mut Window,
    cx: &mut Context<W>,
) -> FocusHandle {
    let mut m = ContextMenu::new(position, entries, cx);
    m.app = true;
    m.over = Some(window.window_handle());
    let focus = m.focus.clone();
    *this.menu_slot() = Some(m);
    cx.notify();
    focus
}

/// The most room submenus can need beside the first menu.
pub fn beside<W>(entries: &[Entry<W>]) -> f32 {
    entries
        .iter()
        .filter_map(|e| match e {
            Entry::Sub { entries, .. } => Some(width_of(entries) + beside(entries)),
            _ => None,
        })
        .fold(0.0, f32::max)
}

/// Open a menu at `position` (window coordinates).
pub fn open<W: MenuHost>(
    this: &mut W,
    position: Point<Pixels>,
    entries: Vec<Entry<W>>,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    let mut m = ContextMenu::new(position, entries, cx);
    m.slide = f32::from(window.viewport_size().width) < WIDTH * 2.0;
    window.focus(&m.focus);
    *this.menu_slot() = Some(m);
    cx.notify();
}

/// Run `f` in the window the menu belongs to: at once, or, for a menu drawn
/// in another window, as soon as this one is done.
fn at_home<W: MenuHost>(
    over: Option<AnyWindowHandle>,
    this: &mut W,
    window: &mut Window,
    cx: &mut Context<W>,
    f: impl FnOnce(&mut W, &mut Window, &mut Context<W>) + 'static,
) {
    let Some(home) = over else {
        return f(this, window, cx);
    };
    let host = cx.entity();
    cx.defer(move |cx| {
        let _ = home.update(cx, |_, window, cx| {
            host.update(cx, |this, cx| f(this, window, cx))
        });
    });
}

pub fn close<W: MenuHost>(this: &mut W, window: &mut Window, cx: &mut Context<W>) {
    if let Some(m) = this.menu_slot().take() {
        at_home(m.over, this, window, cx, |this, window, cx| {
            this.menu_closed(window, cx)
        });
        cx.notify();
    }
}

pub fn is_open<W: MenuHost>(this: &W) -> bool {
    this.menu_ref().is_some()
}

/// Whether the open menu is the app menu.
pub fn is_app_open<W: MenuHost>(this: &W) -> bool {
    this.menu_ref().is_some_and(|m| m.app)
}

/// Whether a menu is open in a window of its own.
pub fn is_over<W: MenuHost>(this: &W) -> bool {
    this.menu_ref().is_some_and(|m| m.over.is_some())
}

/// Highlight the first item: a menu opened from the keyboard starts there.
pub fn select_first<W: MenuHost>(this: &mut W, cx: &mut Context<W>) {
    nav(this, cx, |n, root| n.step(root, 1));
}

/// Demo/test helper: activate the highlighted item.
pub fn confirm_selected<W: MenuHost>(this: &mut W, window: &mut Window, cx: &mut Context<W>) {
    confirm(this, window, cx);
}

/// Demo/test helper: open the submenus named, one inside the other.
pub fn open_path<W: MenuHost>(this: &mut W, labels: &[&str], cx: &mut Context<W>) {
    for label in labels {
        nav(this, cx, |n, root| {
            let at = n
                .rows(root, n.active)
                .iter()
                .position(|e| e.label().is_some_and(|l| l.as_ref() == *label));
            if let Some(i) = at {
                n.selected[n.active] = Some(i);
                n.enter(root);
            }
        });
    }
}

/// Move through the menu, keeping the highlighted row in view.
fn nav<W: MenuHost>(this: &mut W, cx: &mut Context<W>, f: impl FnOnce(&mut Nav, &[Entry<W>])) {
    let Some(m) = this.menu_slot() else {
        return;
    };
    let before = m.nav.path.len();
    f(&mut m.nav, &m.entries);
    let now = m.nav.path.len();
    if now != before {
        m.back = now < before;
    }
    m.sync_scroll();
    for (level, row) in m.nav.selected.iter().enumerate() {
        if let Some(i) = row {
            m.scroll[level].scroll_to_item(*i);
        }
    }
    cx.notify();
}

impl<W: 'static> ContextMenu<W> {
    fn new(position: Point<Pixels>, entries: Vec<Entry<W>>, cx: &mut Context<W>) -> Self {
        ContextMenu {
            position,
            entries: tidy(entries),
            app: false,
            nav: Nav::new(),
            over: None,
            slide: false,
            back: false,
            scroll: vec![ScrollHandle::new()],
            focus: cx.focus_handle(),
        }
    }
    /// One scroll position for each open level.
    fn sync_scroll(&mut self) {
        self.scroll.truncate(self.nav.path.len() + 1);
        while self.scroll.len() <= self.nav.path.len() {
            self.scroll.push(ScrollHandle::new());
        }
    }
}

/// Enter: run the highlighted item, or go into its submenu.
fn confirm<W: MenuHost>(this: &mut W, window: &mut Window, cx: &mut Context<W>) {
    let Some(m) = this.menu_ref() else { return };
    let depth = m.nav.active;
    let Some(ix) = m.nav.selected[depth] else {
        return;
    };
    let is_sub = matches!(
        m.nav.rows(&m.entries, depth).get(ix),
        Some(Entry::Sub { .. })
    );
    if is_sub {
        nav(this, cx, |n, root| {
            n.enter(root);
        });
    } else {
        activate(this, depth, ix, window, cx);
    }
}

/// Back out of a submenu, or close the menu from the top.
fn back<W: MenuHost>(this: &mut W, window: &mut Window, cx: &mut Context<W>) {
    if this.menu_ref().is_some_and(|m| m.nav.active == 0) {
        close(this, window, cx);
    } else {
        nav(this, cx, |n, _| {
            n.leave();
        });
    }
}

/// A row was clicked.
fn activate<W: MenuHost>(
    this: &mut W,
    depth: usize,
    ix: usize,
    window: &mut Window,
    cx: &mut Context<W>,
) {
    let Some(m) = this.menu_slot() else {
        return;
    };
    match m.nav.rows(&m.entries, depth).get(ix) {
        Some(Entry::Sub { .. }) => {
            let slide = m.slide;
            nav(this, cx, |n, root| {
                if n.open(root, depth, ix) {
                    n.pending = None;
                    n.active = if slide { depth + 1 } else { depth };
                }
            });
        }
        Some(Entry::Item {
            enabled: true,
            danger,
            run,
            ..
        }) => {
            if *danger && m.nav.armed != Some((depth, ix)) {
                m.nav.armed = Some((depth, ix));
                m.nav.selected[depth] = Some(ix);
                cx.notify();
                return;
            }
            let (run, over) = (run.clone(), m.over);
            close(this, window, cx);
            at_home(over, this, window, cx, move |this, window, cx| {
                run(this, window, cx)
            });
        }
        _ => {}
    }
}

/// The pointer moved onto a row.
fn hover<W: MenuHost>(this: &mut W, depth: usize, ix: usize, cx: &mut Context<W>) {
    let Some(m) = this.menu_slot() else {
        return;
    };
    let (slide, seen) = (m.slide, m.nav.hover(&m.entries, depth, ix));
    if seen == Hover::Nothing {
        return;
    }
    cx.notify();
    let Hover::Wait(wait, other_open) = seen else {
        return;
    };
    if slide {
        // Nothing opens by itself here: it would move the rows from under
        // the pointer.
        return;
    }
    let ms = if other_open { 220 } else { 110 };
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(Duration::from_millis(ms))
            .await;
        let _ = this.update(cx, |this, cx| {
            if let Some(m) = this.menu_slot() {
                if m.nav.settle(&m.entries, wait) {
                    m.sync_scroll();
                    cx.notify();
                }
            }
        });
    })
    .detach();
}

/// Wide enough for the longest label beside its shortcut (a chord like
/// Ctrl+K Ctrl+Shift+U needs more than the usual width).
fn width_of<W>(rows: &[Entry<W>]) -> f32 {
    rows.iter()
        .map(|e| match e {
            Entry::Item { label, keys, .. } => {
                let k = keys
                    .as_ref()
                    .map_or(0.0, |k| k.chars().count() as f32 * 6.8 + 12.0);
                47.0 + label.chars().count() as f32 * 7.2 + k
            }
            Entry::Sub { label, .. } => 68.0 + label.chars().count() as f32 * 7.2,
            _ => 0.0,
        })
        .fold(WIDTH, f32::max)
        .min(MAX_W)
}

/// Where a level is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// The first menu: under the pointer, or above it when there's no room
/// below, always inside the window. With `from_right`, `at` is its right
/// corner instead of its left.
fn place_root(at: (f32, f32), from_right: bool, w: f32, h: f32, window: (f32, f32)) -> Place {
    let (vw, vh) = window;
    let w = w.min(vw - GAP * 2.0);
    let h = h.min(vh - GAP * 2.0);
    let x = if from_right { at.0 - w } else { at.0 };
    let x = x.min(vw - w - GAP).max(GAP);
    let y = if at.1 + h <= vh - GAP {
        at.1
    } else if at.1 - h >= GAP {
        at.1 - h
    } else {
        (vh - GAP - h).max(GAP)
    };
    Place { x, y, w, h }
}

/// A submenu: beside its row, on the side with room. `leftward` once the
/// menus run to the left, so the next one doesn't turn back over the first.
fn place_sub(parent: Place, leftward: bool, row: f32, w: f32, h: f32, window: (f32, f32)) -> Place {
    let (vw, vh) = window;
    let h = h.min(vh - GAP * 2.0);
    let right = parent.x + parent.w - 3.0;
    let left = parent.x - w + 3.0;
    let fits_left = left >= GAP;
    let x = if right + w <= vw - GAP && !(leftward && fits_left) {
        right
    } else if fits_left {
        left
    } else {
        (vw - w - GAP).max(GAP)
    };
    let y = (parent.y + row - EDGE).min(vh - GAP - h).max(GAP);
    Place { x, y, w, h }
}

/// The open menu, drawn over everything, or None.
pub fn render<W: MenuHost>(
    this: &W,
    window: &mut Window,
    cx: &mut Context<W>,
) -> Option<gpui::AnyElement> {
    if is_over(this) {
        return None;
    }
    draw(this, 0.0, window, cx)
}

/// A menu from [`open_app_over`], for the window it is drawn in. `shift` is
/// how far right of that window's left edge the menu's own window starts.
pub fn render_over<W: MenuHost>(
    this: &W,
    shift: f32,
    window: &mut Window,
    cx: &mut Context<W>,
) -> Option<gpui::AnyElement> {
    if !is_over(this) {
        return None;
    }
    draw(this, shift, window, cx)
}

fn draw<W: MenuHost>(
    this: &W,
    shift: f32,
    window: &mut Window,
    cx: &mut Context<W>,
) -> Option<gpui::AnyElement> {
    let m = this.menu_ref()?;
    let vp = window.viewport_size();
    let vp = (f32::from(vp.width), f32::from(vp.height));
    let at = (f32::from(m.position.x) + shift, f32::from(m.position.y));
    let tall = |rows: &[Entry<W>]| EDGE * 2.0 + rows.iter().map(Entry::height).sum::<f32>();

    let mut panels = Vec::new();
    if m.slide {
        let depth = m.nav.path.len();
        let rows = m.nav.rows(&m.entries, depth);
        let head = if depth > 0 { ROW_H + SEP_H } else { 0.0 };
        // The first menu's width and place are kept, so going in and out
        // only changes the rows.
        let place = place_root(at, m.app, width_of(&m.entries), tall(rows) + head, vp);
        panels.push(panel(m, depth, rows, place, false, at, cx));
    } else {
        let mut place = place_root(at, m.app, width_of(&m.entries), tall(&m.entries), vp);
        let mut leftward = false;
        panels.push(panel(m, 0, &m.entries, place, false, at, cx));
        for depth in 1..=m.nav.path.len() {
            let above = m.nav.rows(&m.entries, depth - 1);
            let ix = m.nav.path[depth - 1];
            let row = EDGE
                + above[..ix].iter().map(Entry::height).sum::<f32>()
                + m.scroll
                    .get(depth - 1)
                    .map_or(0.0, |s| f32::from(s.offset().y));
            let rows = m.nav.rows(&m.entries, depth);
            let from = place;
            place = place_sub(from, leftward, row, width_of(rows), tall(rows), vp);
            leftward = place.x < from.x;
            panels.push(panel(m, depth, rows, place, leftward, at, cx));
        }
    }

    // The keyboard goes to an empty element of its own, so a click on the
    // menus never moves it.
    let keys = div()
        .absolute()
        .size_0()
        .key_context("Overlay ContextMenu")
        .track_focus(&m.focus)
        .on_action(cx.listener(|this: &mut W, _: &Dismiss, w, cx| back(this, w, cx)))
        .on_action(cx.listener(|this: &mut W, _: &SelectNext, _, cx| {
            nav(this, cx, |n, root| n.step(root, 1));
        }))
        .on_action(cx.listener(|this: &mut W, _: &SelectPrevious, _, cx| {
            nav(this, cx, |n, root| n.step(root, -1));
        }))
        .on_action(cx.listener(|this: &mut W, _: &Confirm, w, cx| confirm(this, w, cx)))
        .on_key_down(cx.listener(|this: &mut W, ev: &gpui::KeyDownEvent, _, cx| {
            let k = &ev.keystroke;
            let mods = k.modifiers;
            if mods.platform || mods.control || mods.alt {
                return;
            }
            match k.key.as_str() {
                "right" => nav(this, cx, |n, root| {
                    n.enter(root);
                }),
                "left" => nav(this, cx, |n, _| {
                    n.leave();
                }),
                "home" => nav(this, cx, |n, root| n.seek(root, -1, 1)),
                "end" => nav(this, cx, |n, root| {
                    let rows = n.rows(root, n.active).len() as isize;
                    n.seek(root, rows, -1)
                }),
                key if key.chars().count() == 1 && key.chars().all(char::is_alphanumeric) => {
                    let key = key.to_lowercase();
                    nav(this, cx, |n, root| n.jump(root, &key));
                }
                _ => return,
            }
            cx.stop_propagation();
        }));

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
            .child(keys)
            .children(panels)
            .into_any_element(),
    )
}

/// One level: its rows in a card, scrolling when the window is shorter.
fn panel<W: MenuHost>(
    m: &ContextMenu<W>,
    depth: usize,
    rows: &[Entry<W>],
    place: Place,
    leftward: bool,
    at: (f32, f32),
    cx: &mut Context<W>,
) -> gpui::AnyElement {
    let p = ui::palette(cx);
    let Place { x, y, w, h } = place;
    let mut list = div()
        .id("context-menu-rows")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .when_some(m.scroll.get(depth), |d, s| d.track_scroll(s));
    for (i, e) in rows.iter().enumerate() {
        list = list.child(row(m, depth, i, e, cx));
    }

    // The way back, where a submenu has taken the menu's place.
    let parent = (m.slide && depth > 0)
        .then(|| {
            m.nav
                .rows(&m.entries, depth - 1)
                .get(m.nav.path[depth - 1])?
                .label()
                .cloned()
        })
        .flatten();
    let way_back = parent.map(|label| {
        div()
            .flex_none()
            .child(
                div()
                    .id("context-menu-back")
                    .h(px(ROW_H))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(p.fg_muted)
                    .hover(|s| s.bg(p.hover).text_color(p.fg))
                    .on_click(cx.listener(|this: &mut W, _, w, cx| back(this, w, cx)))
                    .child(
                        div()
                            .w(px(14.))
                            .flex_none()
                            .flex()
                            .justify_center()
                            .child(icon(Icon::ChevronLeft, 11., p.fg_dim)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(label)),
            )
            .child(separator(p.line))
    });

    let card = div()
        .id(("context-menu", depth))
        .absolute()
        .occlude()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .p(px(4.))
        .flex()
        .flex_col()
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
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .children(way_back)
        .child(list);

    let path = &m.nav.path[..depth];
    if m.slide && (depth > 0 || m.back) {
        let from = if m.back { -14.0 } else { 14.0 };
        let id = SharedString::from(format!("context-menu-slide-{path:?}-{}", m.back));
        ui::animate_in(card, id, 130, move |d, t| {
            d.opacity(0.4 + 0.6 * t).left(px(x + from * (1.0 - t)))
        })
    } else if depth == 0 {
        // The first menu slides in from the pointer's side.
        let rise = if y < at.1 - 1.0 { 4.0 } else { -4.0 };
        ui::animate_in(card, "context-menu-in", 140, move |d, t| {
            d.opacity(t).top(px(y + rise * (1.0 - t)))
        })
    } else {
        let id = SharedString::from(format!("context-menu-sub-{path:?}"));
        let from = if leftward { 4.0 } else { -4.0 };
        ui::animate_in(card, id, 110, move |d, t| {
            d.opacity(t).left(px(x + from * (1.0 - t)))
        })
    }
}

fn separator(line: gpui::Hsla) -> gpui::AnyElement {
    div()
        .h(px(SEP_H))
        .flex_none()
        .flex()
        .items_center()
        .px(px(6.))
        .child(div().h(px(1.)).w_full().bg(line))
        .into_any_element()
}

fn row<W: MenuHost>(
    m: &ContextMenu<W>,
    depth: usize,
    i: usize,
    e: &Entry<W>,
    cx: &mut Context<W>,
) -> gpui::AnyElement {
    let p = ui::palette(cx);
    let (label, ic, keys, danger, checked, is_sub) = match e {
        Entry::Separator => return separator(p.line),
        Entry::Header { title, chip } => {
            return div()
                .h(px(HEAD_H))
                .flex_none()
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
                .into_any_element()
        }
        Entry::Item {
            label,
            icon,
            keys,
            danger,
            checked,
            ..
        } => (label, *icon, keys.clone(), *danger, *checked, false),
        Entry::Sub { label, icon, .. } => (label, *icon, None, false, None, true),
    };
    let enabled = e.selectable();
    let selected = enabled && m.nav.selected.get(depth).copied().flatten() == Some(i);
    let armed = m.nav.armed == Some((depth, i));
    let fg = if !enabled {
        p.fg_faint
    } else if danger {
        p.err
    } else {
        p.fg
    };
    let ic = match checked {
        Some(true) => Some(Icon::Check),
        Some(false) => None,
        None => ic,
    };
    let ic_color = if !enabled {
        p.fg_faint
    } else if danger {
        p.err
    } else if selected || checked == Some(true) {
        p.accent
    } else {
        p.fg_dim
    };
    let label: SharedString = if armed {
        "Click again to confirm".into()
    } else {
        label.clone()
    };
    div()
        .id(SharedString::from(format!("cm-{depth}-{i}")))
        .h(px(ROW_H))
        .flex_none()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded(px(6.))
        .text_size(px(12.5))
        .text_color(fg)
        .when(selected && !danger, |d| d.bg(p.accent_soft))
        .when(selected && danger, |d| d.bg(p.err.opacity(0.14)))
        .when(enabled, |d| d.cursor_pointer())
        .on_mouse_move(cx.listener(move |this: &mut W, _, _, cx| hover(this, depth, i, cx)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this: &mut W, _, w, cx| activate(this, depth, i, w, cx)))
        .child(
            div()
                .w(px(14.))
                .flex_none()
                .flex()
                .justify_center()
                .when_some(ic, |d, ic| d.child(icon(ic, 13., ic_color))),
        )
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when_some(keys, |d, k| {
            d.child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .font_family(ui::mono_font(cx))
                    .text_color(p.fg_faint)
                    .child(k),
            )
        })
        .when(is_sub, |d| {
            d.child(div().flex_none().child(icon(
                Icon::ChevronRight,
                10.,
                if enabled { p.fg_dim } else { p.fg_faint },
            )))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(label: &'static str) -> Entry<()> {
        Entry::Item {
            label: label.into(),
            icon: None,
            keys: None,
            enabled: true,
            danger: false,
            checked: None,
            run: Rc::new(|_, _, _| {}),
        }
    }

    /// Open, File (New, Recent (a, b), Save), Off, Empty, a line, Quit.
    fn menu() -> Vec<Entry<()>> {
        tidy(vec![
            Entry::Separator,
            it("Open"),
            sub(
                "File",
                None,
                vec![
                    it("New"),
                    sub("Recent", None, vec![it("a"), it("b")]),
                    Entry::Separator,
                    it("Save"),
                    Entry::Separator,
                ],
            ),
            it("Off").enabled(false),
            sub("Empty", None, vec![]),
            Entry::Separator,
            Entry::Separator,
            it("Quit"),
            Entry::Separator,
        ])
    }

    #[test]
    fn separators_are_tidied_at_every_level() {
        let m = menu();
        assert_eq!(m.len(), 6);
        let Entry::Sub { entries, .. } = &m[1] else {
            panic!("File is a submenu");
        };
        assert_eq!(entries.len(), 4);
    }

    #[test]
    fn arrows_skip_what_cant_be_chosen_and_wrap() {
        let (m, mut n) = (menu(), Nav::new());
        let mut seen = Vec::new();
        for _ in 0..4 {
            n.step(&m, 1);
            seen.push(n.selected[0]);
        }
        assert_eq!(seen, [Some(0), Some(1), Some(5), Some(0)]);
        n.step(&m, -1);
        assert_eq!(n.selected[0], Some(5));
    }

    #[test]
    fn right_goes_in_and_left_comes_back_to_the_same_row() {
        let (m, mut n) = (menu(), Nav::new());
        n.step(&m, 1);
        assert!(!n.enter(&m), "Open is not a submenu");
        n.step(&m, 1);
        assert!(n.enter(&m));
        assert_eq!((n.active, n.selected[1]), (1, Some(0)));
        n.step(&m, 1);
        assert!(n.enter(&m));
        assert_eq!(n.path, [1, 1]);
        assert_eq!(n.selected, [Some(1), Some(1), Some(0)]);
        assert!(n.leave());
        assert_eq!((n.active, n.selected[1]), (1, Some(1)));
        assert!(n.leave());
        assert_eq!((n.active, n.selected[0]), (0, Some(1)));
        assert!(!n.leave(), "Esc closes the menu from here");
    }

    #[test]
    fn letters_jump_in_the_open_level() {
        let (m, mut n) = (menu(), Nav::new());
        n.jump(&m, "q");
        assert_eq!(n.selected[0], Some(5));
        // Off is greyed out, so only Open answers to it.
        n.jump(&m, "o");
        assert_eq!(n.selected[0], Some(0));
        n.jump(&m, "f");
        n.enter(&m);
        n.jump(&m, "s");
        assert_eq!(n.selected, [Some(1), Some(3)]);
        n.jump(&m, "z");
        assert_eq!(n.selected[1], Some(3));
    }

    #[test]
    fn resting_on_a_row_opens_it_and_passing_over_one_does_not() {
        let (m, mut n) = (menu(), Nav::new());
        let Hover::Wait(wait, false) = n.hover(&m, 0, 1) else {
            panic!("waits before opening");
        };
        assert_eq!(n.hover(&m, 0, 1), Hover::Nothing);
        assert!(n.settle(&m, wait));
        assert_eq!((n.path.as_slice(), n.active), ([1].as_slice(), 0));

        // On the way into the submenu the pointer crosses Quit.
        let Hover::Wait(wait, true) = n.hover(&m, 0, 5) else {
            panic!("waits before closing");
        };
        assert_eq!(n.hover(&m, 1, 3), Hover::Changed);
        assert!(!n.settle(&m, wait), "overtaken");
        assert_eq!(n.path, [1]);
        assert_eq!(n.selected, [Some(1), Some(3)]);

        // Resting on Quit closes it.
        let Hover::Wait(wait, true) = n.hover(&m, 0, 5) else {
            panic!("waits before closing");
        };
        assert!(n.settle(&m, wait));
        assert!(n.path.is_empty());
        assert_eq!(n.selected, [Some(5)]);
        assert_eq!(n.hover(&m, 0, 2), Hover::Nothing, "greyed out");
    }

    #[test]
    fn menus_stay_inside_the_window() {
        let win = (800.0, 600.0);
        let root = place_root((8.0, 34.0), false, 232.0, 300.0, win);
        assert_eq!((root.x, root.y), (8.0, 34.0));
        let up = place_root((790.0, 590.0), false, 232.0, 300.0, win);
        assert_eq!((up.x, up.y), (562.0, 290.0));
        // Too tall for either side: as much as fits.
        let tall = place_root((8.0, 34.0), false, 232.0, 900.0, win);
        assert_eq!((tall.y, tall.h), (6.0, 588.0));

        let beside = place_sub(root, false, 100.0, 232.0, 200.0, win);
        assert_eq!((beside.x, beside.y), (237.0, 129.0));
        let flipped = place_sub(up, false, 100.0, 232.0, 200.0, win);
        assert_eq!(flipped.x, 333.0);
        let low = place_sub(root, false, 280.0, 232.0, 400.0, win);
        assert_eq!(low.y + low.h, 594.0);
    }

    #[test]
    fn a_menu_at_the_right_end_runs_to_the_left() {
        let win = (1200.0, 700.0);
        let root = place_root((1054.0, 32.0), true, 232.0, 300.0, win);
        assert_eq!(root.x + root.w, 1054.0);
        let one = place_sub(root, false, 10.0, 300.0, 200.0, win);
        assert_eq!(one.x + one.w, root.x + 3.0);
        // There is room on the right again, but that is over the first menu.
        let two = place_sub(one, true, 10.0, 232.0, 200.0, win);
        assert_eq!(two.x + two.w, one.x + 3.0);
        // No room left: on the other side after all, inside the window.
        let three = place_sub(two, true, 10.0, 420.0, 200.0, win);
        assert!(three.x >= GAP && three.x + three.w <= win.0 - GAP);
        // A narrow window keeps the menu inside.
        let dock = place_root((235.0, 32.0), true, 240.0, 300.0, (312.0, 900.0));
        assert_eq!(dock.x, GAP);
    }
}
