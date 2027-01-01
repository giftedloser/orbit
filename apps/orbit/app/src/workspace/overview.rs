//! Overview: every tab as a live miniature, laid out on a dotted bench.
//! The current tab shrinks out of the window into its place, and the one
//! you pick grows back into the window.

use super::{panes::PaneNode, Tab, Workspace};
use crate::{
    state::AppState,
    terminal::{
        fx,
        minimap::{self, Thumb},
        session::Busy,
    },
    ui::{self, Icon},
};
use gpui::{
    canvas, div, fill, point, prelude::*, px, size, AnyElement, Bounds, Context, FocusHandle,
    KeyDownEvent, Pixels, SharedString, Task, Window,
};
use std::time::{Duration, Instant};

const ZOOM_MS: f32 = 260.0;
const GAP: f32 = 18.0;
const LABEL_H: f32 = 28.0;
const MARGIN_X: f32 = 44.0;
const MARGIN_Y: f32 = 56.0;
const MAX_W: f32 = 520.0;

pub struct Overview {
    sel: usize,
    opened: Instant,
    /// Going back into this tab.
    closing: Option<(usize, Instant)>,
    /// The tab that shrank away on opening.
    origin: usize,
    pub focus: FocusHandle,
    _tick: Task<()>,
}

/// The tile size and column count that show `n` tiles largest.
pub fn arrange(n: usize, w: f32, h: f32, aspect: f32) -> (usize, f32, f32) {
    let mut best = (1, 0.0, 0.0);
    for cols in 1..=n.max(1) {
        let rows = n.max(1).div_ceil(cols);
        let by_w = (w - GAP * (cols - 1) as f32) / cols as f32;
        let by_h = ((h - (GAP + LABEL_H) * (rows - 1) as f32) / rows as f32 - LABEL_H) * aspect;
        let tile = by_w.min(by_h).min(MAX_W);
        if tile > best.1 {
            best = (cols, tile, tile / aspect);
        }
    }
    best
}

/// Top-left of each tile, rows centred, within `w`×`h`.
pub fn slots(n: usize, w: f32, h: f32, aspect: f32) -> (f32, f32, Vec<(f32, f32)>) {
    let (cols, tw, th) = arrange(n, w, h, aspect);
    let rows = n.max(1).div_ceil(cols);
    let block_h = rows as f32 * (th + LABEL_H) + (rows - 1) as f32 * GAP;
    let mut out = Vec::with_capacity(n);
    for r in 0..rows {
        let in_row = (n - (r * cols).min(n)).min(cols);
        let row_w = in_row as f32 * tw + in_row.saturating_sub(1) as f32 * GAP;
        let x0 = (w - row_w) / 2.0;
        let y = (h - block_h) / 2.0 + r as f32 * (th + LABEL_H + GAP);
        for c in 0..in_row {
            out.push((x0 + c as f32 * (tw + GAP), y));
        }
    }
    (tw, th, out)
}

/// Where `dir` takes the selection: arrows wrap along rows, stop at edges.
pub fn step(sel: usize, n: usize, cols: usize, dir: &str) -> usize {
    match dir {
        "left" => (sel + n - 1) % n,
        "right" | "tab" => (sel + 1) % n,
        "up" if sel >= cols => sel - cols,
        "down" if sel + cols < n => sel + cols,
        // The last row can be short: down from above it lands on its end.
        "down" if sel / cols + 1 < n.div_ceil(cols) => n - 1,
        _ => sel,
    }
}

/// Each pane of a tab, as a fraction of the tile.
pub(super) fn pane_rects(node: &PaneNode, r: [f32; 4], out: &mut Vec<(gpui::EntityId, [f32; 4])>) {
    match node {
        PaneNode::Leaf(v) => out.push((v.entity_id(), r)),
        PaneNode::Split {
            axis,
            children,
            ratios,
            ..
        } => {
            let mut at = 0.0;
            for (c, ratio) in children.iter().zip(ratios) {
                let part = match axis {
                    super::panes::Axis::Horizontal => [r[0] + at * r[2], r[1], r[2] * ratio, r[3]],
                    super::panes::Axis::Vertical => [r[0], r[1] + at * r[3], r[2], r[3] * ratio],
                };
                pane_rects(c, part, out);
                at += ratio;
            }
        }
    }
}

struct TileData {
    /// (x, y, w, h) as fractions of the tile, and what the pane shows.
    panes: Vec<([f32; 4], Thumb, bool)>,
    title: String,
    detail: Option<String>,
    busy: Busy,
    done: Option<bool>,
    attention: bool,
    id: usize,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

impl Workspace {
    pub fn toggle_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overview.is_some() {
            let sel = self.overview.as_ref().map_or(self.active, |o| o.sel);
            self.close_overview(sel, window, cx);
            return;
        }
        self.stow_library(cx);
        self.close_find(window, cx);
        let focus = cx.focus_handle();
        window.focus(&focus);
        // Miniatures stay live; nobody needs more than a few frames a second.
        let tick = cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(125))
                .await;
            let open = this.update(cx, |w, cx| {
                cx.notify();
                w.overview.is_some()
            });
            if !matches!(open, Ok(true)) {
                break;
            }
        });
        let now = Instant::now();
        self.overview = Some(Overview {
            sel: self.active,
            opened: if fx::still() {
                now - Duration::from_secs(5)
            } else {
                now
            },
            closing: None,
            origin: self.active,
            focus,
            _tick: tick,
        });
        cx.notify();
    }

    /// Grow back into tab `ix`.
    pub fn close_overview(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(o) = &mut self.overview else { return };
        if o.closing.is_some() {
            return;
        }
        if fx::still() {
            self.overview = None;
            self.activate_tab(ix, window, cx);
            return;
        }
        o.closing = Some((ix, Instant::now()));
        self.activate_tab(ix, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ZOOM_MS as u64))
                .await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.overview = None;
                w.focus_active_pane(window, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn overview_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(o) = &self.overview else { return };
        let n = self.tabs.len();
        let pane = self.pane_area.get();
        let area_w = f32::from(window.viewport_size().width) - MARGIN_X * 2.0;
        let area_h = f32::from(window.viewport_size().height) - MARGIN_Y * 2.0;
        let (cols, ..) = arrange(n, area_w, area_h, aspect(pane));
        let key = ev.keystroke.key.as_str();
        let sel = o.sel;
        match key {
            "escape" => {
                let origin = o.origin.min(n.saturating_sub(1));
                self.close_overview(origin, window, cx);
            }
            "enter" | "space" => self.close_overview(sel, window, cx),
            "left" | "right" | "up" | "down" | "tab" => {
                let next = step(sel, n, cols, key);
                if let Some(o) = &mut self.overview {
                    o.sel = next;
                }
                cx.notify();
            }
            _ => {
                if let Some(d) = key.parse::<usize>().ok().filter(|d| (1..=n).contains(d)) {
                    self.close_overview(d - 1, window, cx);
                }
            }
        }
        cx.stop_propagation();
    }

    fn tile_data(
        &self,
        ix: usize,
        tab: &Tab,
        parts: super::TitleParts,
        cx: &Context<Self>,
    ) -> TileData {
        let palette = cx.global::<AppState>().palette.clone();
        let mut rects = Vec::new();
        match tab.zoomed {
            Some(z) => rects.push((z, [0.0, 0.0, 1.0, 1.0])),
            None => pane_rects(&tab.root, [0.0, 0.0, 1.0, 1.0], &mut rects),
        }
        let leaves = tab.root.leaves();
        let multi = rects.len() > 1;
        let panes = rects
            .into_iter()
            .filter_map(|(id, r)| {
                let v = leaves.iter().find(|l| l.entity_id() == id)?;
                let thumb = v.read(cx).terminal.read(cx).thumb(&palette);
                Some((r, thumb, multi && id == tab.focused))
            })
            .collect();
        let busy = leaves
            .iter()
            .map(|l| l.read(cx).terminal.read(cx).busy())
            .fold(Busy::Idle, |a, b| match (a, b) {
                (Busy::Working, _) | (_, Busy::Working) => Busy::Working,
                (Busy::Quiet, _) | (_, Busy::Quiet) => Busy::Quiet,
                _ => Busy::Idle,
            });
        TileData {
            panes,
            title: parts.primary,
            detail: parts.secondary,
            busy,
            done: tab.done,
            attention: tab.bell || (tab.activity && ix != self.active),
            id: tab.id,
        }
    }

    pub fn render_overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let n = self.tabs.len();
        let o = self.overview.as_mut()?;
        o.sel = o.sel.min(n.saturating_sub(1));
        o.origin = o.origin.min(n.saturating_sub(1));
        // Something took the keyboard away (a new tab, say): step aside.
        if o.closing.is_none() && self.overlay.is_none() && !o.focus.is_focused(window) {
            cx.defer_in(window, |w, window, cx| {
                w.close_overview(w.active, window, cx)
            });
        }
        let o = self.overview.as_ref()?;
        let p = ui::palette(cx);
        let vp = window.viewport_size();
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
        let area = self.pane_area.get();
        // 0 is the bench, 1 is the tab filling its place in the window.
        let (zoom, hero) = match o.closing {
            Some((ix, at)) => (smooth(at.elapsed().as_secs_f32() * 1000.0 / ZOOM_MS), ix),
            None => (
                1.0 - smooth(o.opened.elapsed().as_secs_f32() * 1000.0 / ZOOM_MS),
                o.origin,
            ),
        };
        if zoom > 0.0 {
            window.request_animation_frame();
        }
        let bench = 1.0 - zoom;
        // The tile hands over to the real terminal in the last stretch.
        let hand_over = ((1.0 - zoom) / 0.14).clamp(0.0, 1.0);

        let (tw, th, spots) = slots(n, vw - MARGIN_X * 2.0, vh - MARGIN_Y * 2.0, aspect(area));
        let sel = o.sel;
        let focus = o.focus.clone();
        let tiles: Vec<TileData> = self
            .tabs
            .iter()
            .enumerate()
            .zip(self.tab_labels(cx))
            .map(|((i, t), parts)| self.tile_data(i, t, parts, cx))
            .collect();

        let (ax, ay) = (f32::from(area.origin.x), f32::from(area.origin.y));
        let (aw, ah) = (f32::from(area.size.width), f32::from(area.size.height));
        let mut layer = div()
            .id("overview")
            .key_context("Overview")
            .track_focus(&focus)
            .absolute()
            .inset_0()
            .occlude()
            .on_key_down(cx.listener(Self::overview_key))
            .child({
                // A faint dot grid: the bench the miniatures sit on.
                let (bg, dot) = (p.bg, p.fg.opacity(0.11));
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        let mut solid = bg;
                        solid.a = (solid.a.max(0.92)) * bench;
                        window.paint_quad(fill(b, solid));
                        let mut d = dot;
                        d.a *= bench;
                        let pitch = 22.0;
                        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                        let mut y = 11.0;
                        while y < h {
                            let mut x = 11.0;
                            while x < w {
                                window.paint_quad(
                                    fill(
                                        Bounds::new(point(px(x), px(y)), size(px(1.5), px(1.5))),
                                        d,
                                    )
                                    .corner_radii(px(0.75)),
                                );
                                x += pitch;
                            }
                            y += pitch;
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full()
            });

        for (i, data) in tiles.into_iter().enumerate() {
            let Some(&(sx, sy)) = spots.get(i) else {
                continue;
            };
            let (sx, sy) = (sx + MARGIN_X, sy + MARGIN_Y);
            let selected = i == sel;
            let is_hero = i == hero;
            let lerp = |a: f32, b: f32| a + (b - a) * if is_hero { zoom } else { 0.0 };
            let rect = (lerp(sx, ax), lerp(sy, ay), lerp(tw, aw), lerp(th, ah));
            let alpha = if is_hero { hand_over } else { bench };
            let rise = if is_hero { 0.0 } else { 14.0 * zoom };
            let glow = p.accent.opacity(0.28 * bench);
            let terminal = p.terminal;
            let palette = p.clone();
            let panes = data.panes;
            let tile = div()
                .id(("overview-tile", data.id))
                .absolute()
                .left(px(rect.0))
                .top(px(rect.1 + rise))
                .w(px(rect.2))
                .h(px(rect.3))
                .rounded(px(8. + 2. * bench))
                .overflow_hidden()
                .opacity(alpha)
                .bg(terminal)
                .border_1()
                .border_color(if selected { p.accent } else { p.line })
                .when(selected, |d| {
                    d.shadow(vec![gpui::BoxShadow {
                        color: glow,
                        offset: gpui::point(px(0.), px(0.)),
                        blur_radius: px(22.),
                        spread_radius: px(1.),
                    }])
                })
                .cursor_pointer()
                .on_mouse_move(cx.listener(move |w, _, _, cx| {
                    if let Some(o) = &mut w.overview {
                        if o.sel != i {
                            o.sel = i;
                            cx.notify();
                        }
                    }
                }))
                .on_click(cx.listener(move |w, _, window, cx| {
                    w.close_overview(i, window, cx);
                }))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, window, _| {
                            let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
                            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                            for (r, thumb, focused) in &panes {
                                let pane = Bounds::new(
                                    point(px(x + r[0] * w), px(y + r[1] * h)),
                                    size(px(r[2] * w), px(r[3] * h)),
                                );
                                minimap::paint_thumb(thumb, pane, 1.0, &palette, window);
                                // Hairlines between panes; the focused one is lit.
                                let tint = if *focused {
                                    palette.accent
                                } else {
                                    palette.line_strong
                                };
                                if r[0] > 0.0 {
                                    let edge = size(px(1.), pane.size.height);
                                    window.paint_quad(fill(Bounds::new(pane.origin, edge), tint));
                                }
                                if r[1] > 0.0 {
                                    let edge = size(pane.size.width, px(1.));
                                    window.paint_quad(fill(Bounds::new(pane.origin, edge), tint));
                                }
                            }
                        },
                    )
                    .size_full(),
                );
            layer = layer.child(tile);

            let number = i + 1;
            let label_color = if selected { p.fg } else { p.fg_muted };
            let status: AnyElement = match (data.busy, data.done) {
                (Busy::Idle, Some(true)) => ui::icon(Icon::Check, 12., p.ok).into_any_element(),
                (Busy::Idle, Some(false)) => ui::icon(Icon::Close, 12., p.err).into_any_element(),
                (Busy::Idle, None) if data.attention => ui::status_dot(p.accent).into_any_element(),
                (Busy::Idle, None) => div().into_any_element(),
                (busy, _) => ui::dot_matrix(
                    SharedString::from(format!("overview-busy-{}", data.id)),
                    ui::DotPattern::Orbit,
                    3,
                    11.,
                    p.accent,
                )
                .active(busy == Busy::Working)
                .into_any_element(),
            };
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(sx))
                    .top(px(sy + th + 7.))
                    .w(px(tw))
                    .h(px(LABEL_H - 8.))
                    .opacity(bench)
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(16.))
                            .h(px(16.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .bg(if selected { p.accent } else { p.hover })
                            .text_color(if selected { p.accent_fg } else { p.fg_dim })
                            .text_size(px(10.5))
                            .font_family(ui::mono_font(cx))
                            .child(if number < 10 {
                                number.to_string()
                            } else {
                                "·".to_string()
                            }),
                    )
                    .child(div().truncate().text_color(label_color).child(data.title))
                    .children(data.detail.map(|d| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(p.fg_faint)
                            .child(d)
                    }))
                    .child(div().flex_1())
                    .child(status),
            );
        }

        layer = layer.child(
            div()
                .absolute()
                .bottom(px(16.))
                .left_0()
                .right_0()
                .opacity(bench)
                .flex()
                .justify_center()
                .gap(px(14.))
                .text_size(px(11.))
                .font_family(ui::mono_font(cx))
                .text_color(p.fg_faint)
                .child("arrows move")
                .child("enter open")
                .child("1-9 jump")
                .child("esc back"),
        );
        Some(layer.into_any_element())
    }
}

fn aspect(area: Bounds<Pixels>) -> f32 {
    let (w, h) = (f32::from(area.size.width), f32::from(area.size.height));
    if h > 1.0 {
        (w / h).clamp(1.2, 2.4)
    } else {
        1.6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_tab_is_large_and_centred() {
        let (tw, th, s) = slots(1, 1200.0, 700.0, 1.6);
        assert_eq!(tw, MAX_W);
        assert!((th - MAX_W / 1.6).abs() < 0.01);
        assert!((s[0].0 - (1200.0 - tw) / 2.0).abs() < 0.01);
    }

    #[test]
    fn tiles_always_fit() {
        for n in 1..=24 {
            let (w, h) = (1100.0, 640.0);
            let (tw, th, s) = slots(n, w, h, 1.7);
            assert_eq!(s.len(), n, "{n} tabs");
            for (x, y) in s {
                assert!(x >= -0.01 && x + tw <= w + 0.01, "{n} tabs: x {x}");
                assert!(
                    y >= -0.01 && y + th + LABEL_H <= h + 0.01,
                    "{n} tabs: y {y}"
                );
            }
        }
    }

    #[test]
    fn a_short_last_row_is_centred() {
        let (tw, _, s) = slots(5, 1200.0, 700.0, 1.6);
        assert_eq!(s[3].1, s[4].1);
        let mid = (s[3].0 + s[4].0 + tw) / 2.0;
        assert!((mid - 600.0).abs() < 0.01);
    }

    #[test]
    fn arrows_walk_the_grid() {
        // 3 columns, 5 tiles.
        assert_eq!(step(0, 5, 3, "left"), 4, "wraps");
        assert_eq!(step(4, 5, 3, "right"), 0, "wraps");
        assert_eq!(step(1, 5, 3, "down"), 4);
        assert_eq!(step(2, 5, 3, "down"), 4, "the short row's end");
        assert_eq!(step(4, 5, 3, "up"), 1);
        assert_eq!(step(0, 5, 3, "up"), 0);
        assert_eq!(step(4, 5, 3, "down"), 4);
    }
}
