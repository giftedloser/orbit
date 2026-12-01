//! The interactive terminal pane: keyboard + IME input, mouse selection and
//! reporting, scrolling, links, search and cursor blink.

use super::{
    element::{resolve, smart_rgb, GridLayout, TerminalElement},
    fx::{self, Ease},
    hints, keys,
    marks::{self, Progress, Status},
    minimap::{paint_map, MapData, MapFrame, MapScale, MAP_EDGE, MAP_W},
    session::{Terminal, TerminalEvent},
    share,
};
use crate::{actions::*, state::AppState};
use gpui::{
    div, prelude::*, px, relative, AnyElement, App, Bounds, ClipboardItem, Context, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Modifiers,
    ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, ScrollWheelEvent, Subscription, Task, UTF16Selection, Window,
};
use orbit_vt::{Mode, Point as GridPoint, Scroll, Selection, SelectionType, Side};
use std::{
    cell::RefCell,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

/// Which way to step through search matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Towards older output.
    Left,
    /// Towards newer output.
    Right,
}

pub enum PaneEvent {
    Focused,
    TitleChanged,
    Exited,
    Bell,
    /// Text the user typed (for broadcast mirroring).
    Input(Vec<u8>),
    /// Text the user pasted (for broadcast mirroring).
    Pasted(String),
    /// New output arrived.
    Activity,
    /// Multi-line paste needs confirmation.
    ConfirmPaste(String),
    /// A short message for the user.
    Toast(String),
    /// Right-click (or ⌃-click on macOS): where, any link under the
    /// pointer, and the grid line clicked.
    ContextMenu {
        position: Point<Pixels>,
        link: Option<String>,
        line: i32,
        /// A path, address or hash under the pointer.
        target: Option<hints::Target>,
    },
}

pub struct TerminalView {
    pub terminal: Entity<Terminal>,
    pub focus_handle: FocusHandle,
    pub layout: GridLayout,
    cursor_on: bool,
    blink_epoch: usize,
    preedit: Option<String>,
    selecting: bool,
    scroll_accum: f32,
    pub search_query: Option<String>,
    pub search_matches: Vec<(GridPoint, GridPoint)>,
    pub search_current: Option<usize>,
    hover_link: Option<(usize, usize, usize, String)>,
    /// The OSC 8 link under the pointer: (row, start, end, uri). Its real
    /// target shows in a tooltip, since the text on screen can say anything.
    link_tip: Option<(usize, usize, usize, String)>,
    link_modifier: bool,
    last_mouse: Option<Point<Pixels>>,
    pub custom_title: Option<String>,
    /// Set by the workspace: this pane shares its tab with others.
    pub in_split: bool,
    /// The user has typed or pasted into this pane.
    pub touched: bool,
    /// Command block picked with ⌘↑/⌘↓, by its prompt line. Cleared by new
    /// output or input (line numbers shift as the screen scrolls).
    pub selected_block: Option<i32>,
    /// Last `ShellState::finished` the workspace has seen.
    pub seen_finished: u64,
    /// Last progress report the workspace has seen.
    pub seen_progress: Option<Progress>,
    /// Smooth scrolling: pixels into the line above the viewport, valid
    /// while the display offset is still `smooth_at`.
    smooth_px: f32,
    smooth_at: usize,
    /// Hint mode: labelled targets on screen and the label typed so far.
    pub hints: Option<HintState>,
    /// Output events seen; with the scroll position, keys the sticky cache.
    output_gen: u64,
    /// The last scrollback captured for saving, and what it was taken from.
    saved_text: RefCell<Option<((u64, usize), String)>>,
    /// Smart colours of the rows on screen.
    pub smart_cache: super::highlight::RowCache,
    sticky_cache: Option<((usize, usize, u64), Option<Sticky>)>,
    /// Output arrived while scrolled back (shows the "New output" pill).
    unseen_output: bool,
    /// Scrollbar ticks: failed commands, by grid line; refreshed at most
    /// twice a second.
    fail_marks: (Option<u64>, Vec<i32>),
    /// Cursor glide: where it was drawn last, and the move in progress.
    pub glide: Glide,
    /// This pane's slice of the backdrop scene, and the one being painted.
    backdrop: Option<(
        crate::ui::backdrop::Look,
        crate::ui::backdrop::Slice,
        std::sync::Arc<gpui::RenderImage>,
    )>,
    backdrop_pending: Option<(crate::ui::backdrop::Look, crate::ui::backdrop::Slice)>,
    /// Pictures replaced since the last paint, still held by the GPU atlas
    /// until dropped there (each is a full pane of pixels).
    backdrop_retired: Vec<std::sync::Arc<gpui::RenderImage>>,
    /// The window this pane paints in, so a closed pane's pictures can be
    /// freed from that window's atlas.
    backdrop_window: Option<gpui::WindowId>,
    /// The picture asked for, and since when: a new one waits until the
    /// theme has settled, so arrowing through themes doesn't paint each.
    backdrop_want: Option<(crate::ui::backdrop::Look, Instant)>,
    /// Bumped per request, so renders that were overtaken (arrowing through
    /// themes) skip their work.
    backdrop_gen: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// A change of picture: the old one dims out, the new one rises in.
    backdrop_fade: BackdropFade,
    /// Collapsed blocks, in lines counted from the top of history (those
    /// don't shift as output scrolls); empty and free when nothing's folded.
    folds: Vec<marks::Fold>,
    has_folds: bool,
    fold_gen: u64,
    fold_scan: Option<(u64, usize, usize, u64, std::time::Instant)>,
    /// The grid line on each screen row, from the last paint.
    pub rows: Vec<i32>,
    /// Clickable "48 lines" chips from the last paint: (bounds, input line).
    pub fold_chips: Vec<(Bounds<Pixels>, i32)>,
    /// The scrollback map: how open, under the pointer, being dragged,
    /// and the last sampling (with the output count and height it's for).
    map_open: Ease,
    map_hover: bool,
    map_drag: bool,
    map_data: Option<(u64, f32, Instant, Rc<MapData>)>,
    /// Eases a pane's dimming in and out as focus moves.
    dim_level: Ease,
    /// Where a jump landed: the line glows for a moment.
    landing: Option<(i32, std::time::Instant)>,
    /// The selection flashes as it's copied.
    copy_flash: Option<std::time::Instant>,
    last_key: Option<std::time::Instant>,
    /// A command just ended: the hairline sweeps green or red.
    sweep: Option<(bool, std::time::Instant)>,
    seen_sweep: u64,
    progress_level: Ease,
    /// Grid size last seen, and when it changed (the size HUD).
    hud: ((usize, usize), Option<std::time::Instant>),
    _subs: Vec<Subscription>,
    _blink: Option<Task<()>>,
}

/// The command whose output fills the top of the pane, pinned as a header
/// once its own line has scrolled away.
#[derive(Clone, Debug)]
pub struct Sticky {
    pub prompt: i32,
    pub command: String,
    pub status: Status,
    pub ms: Option<u64>,
    pub running: bool,
}

/// What to copy from a command block.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlockCopy {
    Output,
    Command,
    /// Command and output as a Markdown code block, for issues and chat.
    Markdown,
}

#[derive(Default, Clone, Copy)]
pub struct Glide {
    pub target: Option<Point<Pixels>>,
    pub from: Option<(Point<Pixels>, std::time::Instant)>,
    comet: Option<(Point<Pixels>, std::time::Instant)>,
}

const BELL_MS: u64 = 520;

/// The visual bell: a ring of matrix dots spreads out from the cursor.
/// `left` runs 1 → 0.
fn paint_bell(
    b: Bounds<Pixels>,
    from: Option<Point<Pixels>>,
    left: f32,
    color: gpui::Hsla,
    window: &mut Window,
) {
    const PITCH: f32 = 12.0;
    const BAND: f32 = 54.0;
    let from = from.unwrap_or(b.center());
    let (cx, cy) = (f32::from(from.x), f32::from(from.y));
    let (x0, y0) = (f32::from(b.left()), f32::from(b.top()));
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let reach = w.hypot(h) * 0.8;
    let radius = reach * (1.0 - left.sqrt());
    window.with_content_mask(Some(gpui::ContentMask { bounds: b }), |window| {
        let mut y = y0 + PITCH / 2.0;
        while y < y0 + h {
            let mut x = x0 + PITCH / 2.0;
            while x < x0 + w {
                let off = ((x - cx).hypot(y - cy) - radius).abs() / BAND;
                if off < 1.0 {
                    let mut c = color;
                    c.a *= (1.0 - off) * left.min(0.7);
                    let dot = gpui::Bounds::new(
                        gpui::point(px(x - 1.5), px(y - 1.5)),
                        gpui::size(px(3.), px(3.)),
                    );
                    window.paint_quad(gpui::fill(dot, c).corner_radii(px(1.5)));
                }
                x += PITCH;
            }
            y += PITCH;
        }
    });
}

/// How long the selection takes to flash before it clears.
const COPY_FLASH_MS: u64 = 260;

impl Glide {
    const MS: f32 = 70.0;
    const COMET_MS: u64 = 150;

    /// Where to draw the cursor this frame, and whether it is still moving.
    /// Short moves along a row glide; anything else snaps.
    pub fn step(
        &mut self,
        target: Point<Pixels>,
        cell_w: Pixels,
        line_h: Pixels,
        keyed: bool,
    ) -> (Point<Pixels>, bool) {
        let now = std::time::Instant::now();
        let current = self.position(now);
        if self.target != Some(target) {
            let near = current.is_some_and(|c| {
                (c.y - target.y).abs() < line_h * 0.5 && (c.x - target.x).abs() <= cell_w * 6.0
            });
            self.from = if near {
                current.map(|c| (c, now))
            } else {
                None
            };
            // A long jump you made from the keyboard leaves a tail, so the
            // eye can follow it. Output moving the cursor doesn't.
            if let Some(c) = current.filter(|_| keyed && !near) {
                let dx = f32::from(target.x - c.x) / f32::from(cell_w);
                let dy = f32::from(target.y - c.y) / f32::from(line_h);
                if fx::comet_worthy(dx, dy) {
                    self.comet = Some((c, now));
                }
            }
            self.target = Some(target);
        }
        match self.position(now) {
            Some(p) if p != target => (p, true),
            _ => {
                self.from = None;
                (target, false)
            }
        }
    }

    /// The tail to draw this frame: its polygon and strength.
    pub fn comet_frame(&mut self, w: f32, h: f32) -> Option<([(f32, f32); 4], f32)> {
        let (from, at) = self.comet?;
        let target = self.target?;
        let Some(left) = fx::fade(at, Self::COMET_MS) else {
            self.comet = None;
            return None;
        };
        // The tail catches up with the head as it fades.
        let k = 1.0 - left;
        let tail = (
            f32::from(from.x) + f32::from(target.x - from.x) * k,
            f32::from(from.y) + f32::from(target.y - from.y) * k,
        );
        let head = (f32::from(target.x), f32::from(target.y));
        Some((fx::comet(tail, head, w, h), left))
    }

    fn position(&self, now: std::time::Instant) -> Option<Point<Pixels>> {
        let target = self.target?;
        let Some((from, start)) = self.from else {
            return Some(target);
        };
        let t = (now.duration_since(start).as_secs_f32() * 1000.0 / Self::MS).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        Some(gpui::point(
            from.x + (target.x - from.x) * e,
            from.y + (target.y - from.y) * e,
        ))
    }
}

pub struct HintState {
    pub hints: Vec<hints::Hint>,
    pub typed: String,
}

impl EventEmitter<PaneEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn link_modifier_held(m: &Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        m.platform
    } else {
        m.control
    }
}

impl TerminalView {
    pub fn with_terminal(
        terminal: Entity<Terminal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let subs = vec![
            cx.observe(&terminal, |_, _, cx| cx.notify()),
            cx.subscribe(&terminal, |this, _, ev: &TerminalEvent, cx| match ev {
                TerminalEvent::Output => {
                    this.selected_block = None;
                    this.output_gen = this.output_gen.wrapping_add(1);
                    if this.terminal.read(cx).display_offset() > 0 {
                        this.unseen_output = true;
                    } else {
                        // New output at the bottom snaps a half-scrolled line back.
                        this.smooth_px = 0.0;
                    }
                    if this.hints.is_some() {
                        this.refresh_hints(cx);
                    }
                    cx.emit(PaneEvent::Activity)
                }
                TerminalEvent::TitleChanged => cx.emit(PaneEvent::TitleChanged),
                TerminalEvent::Exited => cx.emit(PaneEvent::Exited),
                TerminalEvent::Bell => {
                    cx.emit(PaneEvent::Bell);
                    this.flash_bell(cx);
                }
                TerminalEvent::ClipboardSet(chars) => {
                    cx.emit(PaneEvent::Toast(super::session::clipboard_notice(*chars)))
                }
            }),
            cx.on_focus(&focus_handle, window, |this, _, cx| {
                this.restart_blink(cx);
                cx.emit(PaneEvent::Focused);
                cx.notify();
            }),
            cx.on_blur(&focus_handle, window, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            terminal,
            focus_handle,
            layout: GridLayout::default(),
            cursor_on: true,
            blink_epoch: 0,
            preedit: None,
            selecting: false,
            scroll_accum: 0.0,
            search_query: None,
            search_matches: vec![],
            search_current: None,
            hover_link: None,
            link_tip: None,
            link_modifier: false,
            last_mouse: None,
            custom_title: None,
            backdrop: None,
            backdrop_pending: None,
            backdrop_retired: Vec::new(),
            backdrop_window: None,
            backdrop_want: None,
            backdrop_gen: Default::default(),
            backdrop_fade: BackdropFade::Still,
            in_split: false,
            touched: false,
            selected_block: None,
            seen_finished: 0,
            seen_progress: None,
            smooth_px: 0.0,
            smooth_at: 0,
            hints: None,
            output_gen: 0,
            saved_text: RefCell::new(None),
            smart_cache: Default::default(),
            sticky_cache: None,
            unseen_output: false,
            fail_marks: (None, Vec::new()),
            glide: Glide::default(),
            map_open: Ease::new(0.0),
            map_hover: false,
            map_drag: false,
            map_data: None,
            // A new pane comes up out of the dim.
            dim_level: Ease::new(1.0),
            landing: None,
            copy_flash: None,
            last_key: None,
            sweep: None,
            seen_sweep: 0,
            progress_level: Ease::new(0.0),
            hud: ((0, 0), None),
            folds: Vec::new(),
            has_folds: false,
            fold_gen: 0,
            fold_scan: None,
            rows: Vec::new(),
            fold_chips: Vec::new(),
            _subs: subs,
            _blink: None,
        };
        this.restart_blink(cx);
        this
    }

    // ── cursor blink ─────────────────────────────────────────────────────
    fn restart_blink(&mut self, cx: &mut Context<Self>) {
        self.cursor_on = true;
        self.blink_epoch += 1;
        let epoch = self.blink_epoch;
        if !cx.global::<AppState>().settings.appearance.cursor_blink {
            self._blink = None;
            return;
        }
        self._blink = Some(cx.spawn(async move |this, cx| {
            // Hold solid briefly after input, then blink.
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            loop {
                let alive = this
                    .update(cx, |v, cx| {
                        if v.blink_epoch != epoch {
                            return false;
                        }
                        v.cursor_on = !v.cursor_on;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(530))
                    .await;
            }
        }));
    }

    /// The 2 px line along the top of the pane: a program's own progress
    /// while it runs, then a sweep as a slow command ends.
    fn hairline(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, bool) {
        let t = self.terminal.read(cx);
        let (progress, finished, last_status, last_duration) = t
            .shell
            .lock()
            .map(|s| (s.progress, s.finished, s.last_status, s.last_duration))
            .unwrap_or_default();
        if finished > self.seen_sweep {
            self.seen_sweep = finished;
            let took = last_duration.unwrap_or_default();
            // Ctrl-C isn't news, and quick commands shouldn't flash.
            self.sweep = match last_status {
                Some(Status::Failed(130)) => None,
                Some(Status::Failed(_)) => Some((false, std::time::Instant::now())),
                _ if took >= Duration::from_secs(3) => Some((true, std::time::Instant::now())),
                _ => None,
            };
        }
        let p = cx.global::<AppState>().palette.clone();
        let radius = crate::ui::pane_radius(&cx.global::<AppState>().settings.appearance);
        let frame = || {
            div()
                .absolute()
                .top_0()
                .left(px(radius))
                .right(px(radius))
                .h(px(2.))
                .flex()
        };
        let glowing = |color: gpui::Hsla| {
            div()
                .h_full()
                .rounded(px(1.))
                .bg(gpui::linear_gradient(
                    90.,
                    gpui::linear_color_stop(color.opacity(0.35), 0.),
                    gpui::linear_color_stop(color, 1.),
                ))
                .shadow(vec![gpui::BoxShadow {
                    color: color.opacity(0.45),
                    offset: gpui::point(px(0.), px(0.)),
                    blur_radius: px(6.),
                    spread_radius: px(0.),
                }])
        };
        if let Some(progress) = progress {
            let (pct, color) = match progress {
                Progress::Percent(n) => (Some(n), p.accent),
                Progress::Failing(n) => (Some(n), p.err),
                Progress::Paused(n) => (Some(n), p.warn),
                Progress::Unknown => (None, p.accent),
            };
            self.sweep = None;
            return match pct {
                Some(n) => {
                    let moving = self.progress_level.step(n as f32 / 100.0, 90.0);
                    let bar = glowing(color).w(relative(self.progress_level.value.max(0.01)));
                    (Some(frame().child(bar).into_any_element()), moving)
                }
                None => {
                    // No percentage: a soft comet crosses and comes round.
                    let c = crate::ui::dotmatrix::clock() / 1.4;
                    let x = (c - c.floor()) * 1.3 - 0.3;
                    crate::ui::dotmatrix::next_tick(window, cx);
                    let bar = glowing(color).absolute().left(relative(x)).w(relative(0.3));
                    (Some(frame().child(bar).into_any_element()), false)
                }
            };
        }
        self.progress_level = Ease::new(0.0);
        if let Some((ok, at)) = self.sweep {
            let Some(left) = fx::fade(at, 650) else {
                self.sweep = None;
                return (None, false);
            };
            let color = if ok { p.ok } else { p.err };
            // Opens out from the middle, then fades.
            let open = (1.0 - left).min(0.45) / 0.45;
            let bar = div()
                .h_full()
                .w(relative(open))
                .bg(gpui::linear_gradient(
                    90.,
                    gpui::linear_color_stop(color.opacity(0.0), 0.),
                    gpui::linear_color_stop(color, 0.5),
                ))
                .opacity(left.sqrt())
                .shadow(vec![gpui::BoxShadow {
                    color: color.opacity(0.4),
                    offset: gpui::point(px(0.), px(0.)),
                    blur_radius: px(8.),
                    spread_radius: px(0.),
                }]);
            return (
                Some(frame().justify_center().child(bar).into_any_element()),
                true,
            );
        }
        (None, false)
    }

    /// The backdrop behind this pane's text: its slice of the window-wide
    /// scene, made off the UI thread. The last slice stands in meanwhile.
    fn backdrop_layer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use crate::ui::backdrop::{self, Look, Slice};
        let here = window.window_handle().window_id();
        self.backdrop_window = Some(here);
        for old in self.backdrop_retired.drain(..) {
            let _ = window.drop_image(old);
        }
        // Pictures left by panes that closed in this window.
        if let Ok(mut orphans) = ORPHANED_BACKDROPS.lock() {
            orphans.retain(|(w, img)| {
                if *w == here {
                    let _ = window.drop_image(img.clone());
                    false
                } else {
                    true
                }
            });
        }
        let state = cx.global::<AppState>();
        let Some(look) = Look::new(&state.settings.appearance.backdrop, &state.theme) else {
            // Turned off: let go of the last picture too.
            if let Some((.., old)) = self.backdrop.take() {
                let _ = window.drop_image(old);
            }
            return None;
        };
        let b = self.layout.bounds;
        let s = window.scale_factor();
        let view = window.viewport_size();
        let dev = |v: Pixels| (f32::from(v) * s).round().max(0.0) as u32;
        let slice = Slice {
            window: (dev(view.width), dev(view.height)),
            origin: (dev(b.origin.x), dev(b.origin.y)),
            size: (dev(b.size.width), dev(b.size.height)),
        };
        let fresh = self
            .backdrop
            .as_ref()
            .is_some_and(|(sc, sl, _)| *sc == look && *sl == slice);
        // Bounds come from painting; a pane laid out since its last render
        // looks again on the next frame.
        let painted = self.layout.bounds;
        cx.on_next_frame(window, move |v, _, cx| {
            if v.layout.bounds != painted {
                cx.notify();
            }
        });
        // A different picture (not just a new size) waits to settle.
        const SETTLE: Duration = Duration::from_millis(150);
        let since = match self.backdrop_want {
            Some((l, t)) if l == look => t,
            _ => {
                let now = Instant::now();
                self.backdrop_want = Some((look, now));
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(SETTLE + Duration::from_millis(5))
                        .await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
                now
            }
        };
        let settled =
            since.elapsed() >= SETTLE || self.backdrop.as_ref().is_none_or(|(l, ..)| *l == look);
        if !fresh
            && settled
            && slice.size.0 > 0
            && slice.size.1 > 0
            && self.backdrop_pending != Some((look, slice))
        {
            // Screenshot runs draw it on the spot: their window may not
            // draw again once a background render finishes.
            if std::env::var_os("ORBIT_SNAPSHOT").is_some() {
                if let Some(img) = backdrop::image(look, slice) {
                    if let Some((.., old)) = self.backdrop.replace((look, slice, img)) {
                        self.backdrop_retired.push(old);
                    }
                }
            } else {
                self.backdrop_pending = Some((look, slice));
                use std::sync::atomic::Ordering::Relaxed;
                let gen = self.backdrop_gen.clone();
                let mine = gen.fetch_add(1, Relaxed) + 1;
                cx.spawn(async move |this, cx| {
                    let img = cx
                        .background_executor()
                        .spawn(async move {
                            if gen.load(Relaxed) != mine {
                                return None;
                            }
                            backdrop::image(look, slice)
                        })
                        .await;
                    let _ = this.update(cx, |v, cx| {
                        if v.backdrop_pending == Some((look, slice)) {
                            v.backdrop_pending = None;
                            // A new picture, not just a new size: let it rise in.
                            if v.backdrop.as_ref().is_some_and(|(l, ..)| *l != look) {
                                let from = v.backdrop_fade.level();
                                v.backdrop_fade = BackdropFade::Rising(Instant::now(), from);
                            }
                            if let Some(img) = img {
                                if let Some((.., old)) = v.backdrop.replace((look, slice, img)) {
                                    v.backdrop_retired.push(old);
                                }
                            }
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        // After a theme change the old picture dims out while the new one
        // is made, then the new one rises in.
        if self.backdrop.as_ref().is_some_and(|(l, ..)| *l != look)
            && !matches!(self.backdrop_fade, BackdropFade::Dimming(_))
        {
            self.backdrop_fade = BackdropFade::Dimming(Instant::now());
        }
        let img = self.backdrop.as_ref().map(|(.., i)| i.clone())?;
        let hidden = if fx::still() {
            0.0
        } else {
            self.backdrop_fade.level()
        };
        if self.backdrop_fade.moving() {
            window.request_animation_frame();
        } else if matches!(self.backdrop_fade, BackdropFade::Rising(..)) {
            self.backdrop_fade = BackdropFade::Still;
        }
        let p = &state.palette;
        let strength = state.settings.appearance.backdrop_strength * (1.0 - hidden);
        let cover = p.terminal.alpha(1.0 - strength);
        let radius = px(crate::ui::pane_radius(&state.settings.appearance));
        Some(
            gpui::canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let _ =
                        window.paint_image(b, gpui::Corners::all(radius), img.clone(), 0, false);
                    window.paint_quad(gpui::fill(b, cover).corner_radii(radius));
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .into_any_element(),
        )
    }

    /// The grid size, shown in the middle of the pane as it changes.
    fn size_hud(&mut self, cx: &mut Context<Self>) -> (Option<AnyElement>, bool) {
        let t = self.terminal.read(cx);
        let now = (t.dims.cols, t.dims.lines);
        let settled = t.started.elapsed() > Duration::from_secs(1);
        if now != self.hud.0 {
            let first = self.hud.0 == (0, 0);
            // Screenshot runs resize the window just before capturing.
            let shooting = std::env::var_os("ORBIT_SNAPSHOT").is_some();
            self.hud = (
                now,
                (!first && settled && !shooting).then(std::time::Instant::now),
            );
        }
        let Some(at) = self.hud.1 else {
            return (None, false);
        };
        let Some(left) = fx::fade(at, 900) else {
            self.hud.1 = None;
            return (None, false);
        };
        let p = crate::ui::palette(cx);
        let mono = crate::ui::mono_font(cx);
        let chip = div()
            .px(px(10.))
            .h(px(26.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(px(7.))
            .bg(p.panel_2)
            .border_1()
            .border_color(p.line)
            .font_family(mono)
            .text_size(px(12.))
            .text_color(p.fg)
            .opacity((left * 4.0).min(1.0))
            .child(now.0.to_string())
            .child(div().text_color(p.fg_faint).child("×"))
            .child(now.1.to_string());
        let hud = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(chip);
        (Some(hud.into_any_element()), true)
    }

    fn flash_bell(&mut self, cx: &mut Context<Self>) {
        if !cx.global::<AppState>().settings.terminal.visual_bell {
            return;
        }
        cx.notify();
    }

    /// The scrollback as text, for the saved session. Costly, so a pane
    /// that hasn't printed anything keeps its last copy.
    pub fn saved_scrollback(&self, max_lines: usize, cx: &App) -> String {
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        let key = (self.output_gen, term.grid().history());
        let mut saved = self.saved_text.borrow_mut();
        match saved.as_ref() {
            Some((k, text)) if *k == key => text.clone(),
            _ => {
                let text = super::snapshot_text::capture(&term, max_lines);
                *saved = Some((key, text.clone()));
                text
            }
        }
    }

    pub fn title(&self, cx: &App) -> String {
        self.title_parts(cx).joined()
    }

    pub fn title_parts(&self, cx: &App) -> super::title::TitleParts {
        match &self.custom_title {
            Some(t) => super::title::TitleParts::plain(t.clone()),
            None => self.terminal.read(cx).title_parts(),
        }
    }

    // ── input ─────────────────────────────────────────────────────────────
    pub fn send_input(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        self.touched = true;
        self.last_key = Some(std::time::Instant::now());
        self.selected_block = None;
        self.smooth_px = 0.0;
        self.restart_blink(cx);
        self.terminal.read(cx).input(bytes.clone());
        cx.emit(PaneEvent::Input(bytes));
    }

    /// Input mirrored from another pane during broadcast (not re-emitted).
    pub fn receive_broadcast(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.terminal.read(cx).input(bytes.to_vec());
    }

    pub fn receive_broadcast_paste(&mut self, text: &str, cx: &mut Context<Self>) {
        self.terminal.read(cx).paste(text);
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.hints.is_some() && self.hint_key(ev, cx) {
            cx.stop_propagation();
            return;
        }
        let ks = &ev.keystroke;
        let state = cx.global::<AppState>();
        let option_as_meta = state.settings.terminal.option_as_meta;

        // Windows Terminal conventions: Ctrl+C copies when there's a selection,
        // Ctrl+V pastes.
        #[cfg(not(target_os = "macos"))]
        {
            let m = &ks.modifiers;
            if m.control && !m.shift && !m.alt {
                if ks.key == "c" && self.has_selection(cx) {
                    self.copy_selection(cx);
                    cx.stop_propagation();
                    return;
                }
                if ks.key == "v" {
                    self.paste_text(cx);
                    cx.stop_propagation();
                    return;
                }
            }
        }

        let mode = self.terminal.read(cx).mode();
        if let Some(bytes) = keys::to_esc(ks, mode, option_as_meta) {
            self.send_input(bytes.into_owned(), cx);
            cx.stop_propagation();
        }
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn has_selection(&self, cx: &App) -> bool {
        self.terminal.read(cx).term.lock().selection.is_some()
    }

    fn modifiers_changed(
        &mut self,
        ev: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = link_modifier_held(&ev.modifiers);
        if held != self.link_modifier {
            self.link_modifier = held;
            if let Some(pos) = self.last_mouse {
                self.update_hover_link(pos, cx);
            }
            if !held && self.hover_link.take().is_some() {
                cx.notify();
            }
        }
    }

    // ── clipboard ─────────────────────────────────────────────────────────
    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
    }

    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let text = self.terminal.read(cx).term.lock().selection_to_string();
        let Some(text) = text.filter(|t| !t.is_empty()) else {
            self.terminal.read(cx).term.lock().selection = None;
            cx.notify();
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        // Flash what was taken, then let the selection go.
        let at = std::time::Instant::now();
        self.copy_flash = Some(at);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(COPY_FLASH_MS))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.copy_flash == Some(at) {
                    v.copy_flash = None;
                    v.terminal.read(cx).term.lock().selection = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Make the line a jump landed on glow for a moment.
    fn land(&mut self, line: i32) {
        self.landing = Some((line, std::time::Instant::now()));
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        self.paste_text(cx);
    }

    fn paste_text(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        let confirm = cx
            .global::<AppState>()
            .settings
            .terminal
            .confirm_multiline_paste;
        let bracketed = self
            .terminal
            .read(cx)
            .mode()
            .contains(Mode::BRACKETED_PASTE);
        let multiline = text.trim_end_matches(['\n', '\r']).contains(['\n', '\r']);
        if confirm && multiline && !bracketed {
            cx.emit(PaneEvent::ConfirmPaste(text));
        } else {
            self.paste_now(&text, cx);
        }
    }

    pub fn paste_now(&mut self, text: &str, cx: &mut Context<Self>) {
        self.touched = true;
        self.restart_blink(cx);
        self.terminal.read(cx).paste(text);
        cx.emit(PaneEvent::Pasted(text.to_string()));
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        let t = self.terminal.read(cx);
        let mut term = t.term.lock();
        let top = term.grid().topmost();
        let bottom = term.grid().bottommost();
        let last = term.cols() - 1;
        let mut sel = Selection::new(SelectionType::Simple, GridPoint::new(top, 0), Side::Left);
        sel.update(GridPoint::new(bottom, last), Side::Right);
        term.selection = Some(sel);
        drop(term);
        cx.notify();
    }

    fn clear_scrollback(&mut self, _: &ClearScrollback, _: &mut Window, cx: &mut Context<Self>) {
        let t = self.terminal.read(cx);
        t.clear_scrollback();
        // Ask the shell to redraw its prompt on a clean screen (Ctrl+L).
        if !t.mode().contains(Mode::ALT_SCREEN) {
            t.input(b"\x0c".to_vec());
        }
        cx.notify();
    }

    fn scroll_page_up(&mut self, _: &ScrollPageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.terminal.read(cx).scroll(Scroll::PageUp);
        self.skip_folds(true, cx);
        cx.notify();
    }
    fn scroll_page_down(&mut self, _: &ScrollPageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.terminal.read(cx).scroll(Scroll::PageDown);
        self.skip_folds(false, cx);
        cx.notify();
    }
    fn scroll_to_top(&mut self, _: &ScrollToTop, _: &mut Window, cx: &mut Context<Self>) {
        self.terminal.read(cx).scroll(Scroll::Top);
        self.skip_folds(true, cx);
        cx.notify();
    }
    fn scroll_to_bottom(&mut self, _: &ScrollToBottom, _: &mut Window, cx: &mut Context<Self>) {
        self.terminal.read(cx).scroll(Scroll::Bottom);
        cx.notify();
    }

    // ── command blocks ────────────────────────────────────────────────────
    fn no_blocks_hint(&self, cx: &mut Context<Self>) {
        let integrated = self
            .terminal
            .read(cx)
            .shell
            .lock()
            .map(|s| s.integrated)
            .unwrap_or(false);
        let enabled = cx.global::<AppState>().settings.terminal.shell_integration;
        let msg = if integrated {
            "No commands in this pane yet."
        } else if enabled {
            "Command blocks need zsh, bash, fish or PowerShell started by Orbit."
        } else {
            "Command blocks are off. Turn on Shell integration in Settings → Terminal."
        };
        cx.emit(PaneEvent::Toast(msg.into()));
    }

    /// Select the previous / next command block and bring it into view.
    pub fn jump_command(&mut self, up: bool, cx: &mut Context<Self>) {
        let terminal = self.terminal.read(cx);
        let running = terminal
            .shell
            .lock()
            .map(|s| s.running_since.is_some())
            .unwrap_or(false);
        let term_arc = terminal.term.clone();
        let mut term = term_arc.lock();
        let found = marks::all_markers(&term);
        if found.is_empty() {
            drop(term);
            self.no_blocks_hint(cx);
            return;
        }
        let prompts: Vec<i32> = found.iter().map(|(l, m)| l - m.up as i32).collect();
        let last = *prompts.last().unwrap();
        let off = term.grid().display_offset() as i32;
        let lines = term.lines() as i32;
        // The final prompt is just the idle command line unless something runs.
        let reference = self.selected_block.unwrap_or(if up {
            if running {
                i32::MAX
            } else {
                last
            }
        } else {
            i32::MAX
        });
        let target = if up {
            prompts.iter().rev().find(|&&p| p < reference).copied()
        } else {
            prompts.iter().find(|&&p| p > reference).copied()
        };
        match target {
            Some(p) if !up && p == last && !running => {
                self.selected_block = None;
                term.scroll_display(Scroll::Bottom);
            }
            Some(p) => {
                self.selected_block = Some(p);
                self.land(p);
                let top = -off;
                if p < top || p > top + lines - 1 {
                    scroll_to_prompt(&mut term, p);
                }
            }
            None if !up => {
                self.selected_block = None;
                term.scroll_display(Scroll::Bottom);
            }
            None => {}
        }
        drop(term);
        cx.notify();
    }

    /// Copy the output of the selected block, or of the last command.
    pub fn copy_command_output(&mut self, cx: &mut Context<Self>) {
        self.copy_block(self.selected_block, BlockCopy::Output, cx);
    }

    /// The command block containing grid `line`, if it ran something.
    pub fn block_at(&self, line: i32, cx: &App) -> Option<marks::Block> {
        let terminal = self.terminal.read(cx);
        let shell = terminal.shell.lock().map(|s| s.clone()).unwrap_or_default();
        let term = terminal.term.lock();
        let found = marks::all_markers(&term);
        let last_line = term.lines() as i32 - 1;
        let blocks = marks::blocks(&term, &found, last_line, &shell);
        let n = blocks.len();
        blocks.into_iter().enumerate().find_map(|(i, b)| {
            let idle_prompt = i + 1 == n && !b.running;
            (!idle_prompt && b.prompt <= line && line <= b.end).then_some(b)
        })
    }

    /// A block's command and output lines. `prompt` picks the block;
    /// `None` = the last command.
    pub fn block_parts(
        &self,
        prompt: Option<i32>,
        cx: &App,
    ) -> Option<(marks::Block, String, Vec<String>)> {
        let terminal = self.terminal.read(cx);
        let shell = terminal.shell.lock().map(|s| s.clone()).unwrap_or_default();
        let term = terminal.term.lock();
        let b = find_block(&term, &shell, prompt)?;
        let (command, cmd_end) = marks::command_text(&term, b.input, b.end);
        let cols = term.cols();
        let start = cmd_end + 1;
        let text = if start <= b.end {
            term.bounds_to_string(GridPoint::new(start, 0), GridPoint::new(b.end, cols - 1))
        } else {
            String::new()
        };
        let mut out: Vec<String> = text.lines().map(|l| l.trim_end().to_string()).collect();
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        Some((b, command, out))
    }

    /// Just a block's command, without copying its output out of the grid.
    pub fn block_command(&self, prompt: Option<i32>, cx: &App) -> Option<String> {
        let terminal = self.terminal.read(cx);
        let shell = terminal.shell.lock().map(|s| s.clone()).unwrap_or_default();
        let term = terminal.term.lock();
        let b = find_block(&term, &shell, prompt)?;
        Some(marks::command_text(&term, b.input, b.end).0)
    }

    /// Copy a block's output, command, or both as Markdown.
    pub fn copy_block(&mut self, prompt: Option<i32>, what: BlockCopy, cx: &mut Context<Self>) {
        let Some((b, command, out)) = self.block_parts(prompt, cx) else {
            self.no_blocks_hint(cx);
            return;
        };
        let short: String = command.chars().take(40).collect();
        let short = if command.chars().count() > 40 {
            format!("{short}…")
        } else {
            short
        };
        match what {
            BlockCopy::Command => {
                if command.is_empty() {
                    return;
                }
                cx.write_to_clipboard(ClipboardItem::new_string(command));
                cx.emit(PaneEvent::Toast("Copied command".into()));
            }
            BlockCopy::Markdown => {
                let mut md = format!("```console\n$ {command}\n");
                for l in &out {
                    md.push_str(l);
                    md.push('\n');
                }
                md.push_str("```");
                cx.write_to_clipboard(ClipboardItem::new_string(md));
                cx.emit(PaneEvent::Toast(format!("Copied “{short}” as Markdown")));
            }
            BlockCopy::Output => {
                if out.is_empty() {
                    cx.emit(PaneEvent::Toast(format!("“{short}” printed nothing")));
                    return;
                }
                let n = out.len();
                cx.write_to_clipboard(ClipboardItem::new_string(out.join("\n")));
                let status = match b.status {
                    Status::Failed(c) => format!(" (exit {c})"),
                    _ => String::new(),
                };
                cx.emit(PaneEvent::Toast(format!(
                    "Copied {n} line{} of output from “{short}”{status}",
                    if n == 1 { "" } else { "s" }
                )));
            }
        }
    }

    /// Run a command line at the prompt (only when the shell is idle).
    pub fn run_line(&mut self, line: &str, cx: &mut Context<Self>) {
        let busy = self
            .terminal
            .read(cx)
            .shell
            .lock()
            .map(|s| s.running_since.is_some())
            .unwrap_or(false);
        if busy {
            cx.emit(PaneEvent::Toast(
                "Something is still running here. Try again once it finishes.".into(),
            ));
            return;
        }
        self.terminal.read(cx).scroll(Scroll::Bottom);
        self.send_input(format!("{line}\r").into_bytes(), cx);
    }

    /// A block as a shareable card.
    fn block_card(&self, prompt: Option<i32>, cx: &App) -> Option<share::Card> {
        use orbit_vt::{Color, Flags};
        let state = cx.global::<AppState>();
        let p = state.palette.clone();
        let bright = state.settings.appearance.bold_is_bright;
        let smart = state.settings.terminal.smart_highlight;
        let (b, command, out) = self.block_parts(prompt, cx)?;
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        let (_, cmd_end) = marks::command_text(&term, b.input, b.end);
        let cols = term.cols();
        // Trailing blank lines don't belong on the card.
        let total = out.len().min((b.end - cmd_end).max(0) as usize);
        let shown = total.min(share::MAX_LINES);
        let mut lines = Vec::with_capacity(shown);
        for n in 0..shown {
            let line = cmd_end + 1 + n as i32;
            let row = &term.grid()[line];
            let kinds = if smart {
                super::highlight::row_kinds((0..cols).map(|c| row[c].c))
            } else {
                None
            };
            let mut glyphs = Vec::with_capacity(cols);
            for c in 0..cols.min(share::MAX_COLS) {
                let cell = &row[c];
                let bold = cell.flags.contains(Flags::BOLD);
                let mut fg = resolve(cell.fg, term.colors(), &p, bold && bright);
                if cell.fg == Color::Default {
                    if let Some(&k) = kinds.as_ref().and_then(|v| v.get(c)).filter(|k| **k != 0) {
                        fg = smart_rgb(k, fg, &p);
                    }
                }
                if cell.flags.contains(Flags::DIM) {
                    fg = fg.mix(p.term_bg, 0.4);
                }
                glyphs.push(share::Glyph {
                    ch: cell.c,
                    fg,
                    bold,
                });
            }
            while glyphs.last().is_some_and(|g| g.ch == ' ' || g.ch == '\0') {
                glyphs.pop();
            }
            lines.push(glyphs);
        }
        let duration = b.ms.map(marks::fmt_duration);
        let to_rgb = |c: gpui::Hsla| {
            let c = gpui::Rgba::from(c);
            let v = |x: f32| (x.clamp(0.0, 1.0) * 255.0) as u8;
            univrs_core::Rgb {
                r: v(c.r),
                g: v(c.g),
                b: v(c.b),
                a: 255,
            }
        };
        let status = match b.status {
            Status::Failed(code) => (
                to_rgb(p.err),
                Some(match duration {
                    Some(d) => format!("exit {code} · {d}"),
                    None => format!("exit {code}"),
                }),
            ),
            Status::Ok => (to_rgb(p.ok), duration),
            Status::Unknown => (to_rgb(p.fg_faint), duration),
        };
        Some(share::Card {
            command,
            status,
            lines,
            more: total - shown,
            fg: p.term_fg,
            dim: to_rgb(p.fg_dim),
            accent: to_rgb(p.accent),
            terminal: p.term_bg,
            light: p.light,
        })
    }

    /// Copy a block to the clipboard as an image.
    pub fn copy_block_image(&mut self, prompt: Option<i32>, cx: &mut Context<Self>) {
        let Some(card) = self.block_card(prompt.or(self.selected_block), cx) else {
            self.no_blocks_hint(cx);
            return;
        };
        let short: String = card.command.chars().take(36).collect();
        cx.spawn(async move |this, cx| {
            let png = cx
                .background_executor()
                .spawn(async move { share::render(&card) })
                .await;
            let _ = this.update(cx, |_, cx| match png {
                Ok(bytes) => {
                    if let Ok(path) = std::env::var("ORBIT_SHARE_OUT") {
                        let _ = std::fs::write(path, &bytes);
                    }
                    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes);
                    cx.write_to_clipboard(ClipboardItem::new_image(&image));
                    cx.emit(PaneEvent::Toast(format!("Copied “{short}” as an image")));
                }
                Err(e) => cx.emit(PaneEvent::Toast(format!("Couldn't make the image: {e}"))),
            });
        })
        .detach();
    }

    /// Type a block's command at the prompt again and run it.
    pub fn rerun_block(&mut self, prompt: Option<i32>, cx: &mut Context<Self>) {
        let busy = self
            .terminal
            .read(cx)
            .shell
            .lock()
            .map(|s| s.running_since.is_some())
            .unwrap_or(false);
        if busy {
            cx.emit(PaneEvent::Toast(
                "Something is still running here. Run again once it finishes.".into(),
            ));
            return;
        }
        let Some(command) = self.block_command(prompt, cx) else {
            self.no_blocks_hint(cx);
            return;
        };
        if command.is_empty() {
            return;
        }
        self.selected_block = None;
        self.terminal.read(cx).scroll(Scroll::Bottom);
        self.send_input(format!("{command}\r").into_bytes(), cx);
    }

    /// Select the previous / next command that failed and bring it into view.
    pub fn jump_failed(&mut self, up: bool, cx: &mut Context<Self>) {
        let terminal = self.terminal.read(cx);
        let shell = terminal.shell.lock().map(|s| s.clone()).unwrap_or_default();
        let term_arc = terminal.term.clone();
        let mut term = term_arc.lock();
        let found = marks::all_markers(&term);
        let last_line = term.lines() as i32 - 1;
        let failed: Vec<i32> = marks::blocks(&term, &found, last_line, &shell)
            .iter()
            .filter(|b| matches!(b.status, Status::Failed(_)))
            .map(|b| b.prompt)
            .collect();
        if failed.is_empty() {
            drop(term);
            cx.emit(PaneEvent::Toast("No failed commands in this pane".into()));
            return;
        }
        let reference = self
            .selected_block
            .unwrap_or(if up { i32::MAX } else { i32::MIN });
        let target = if up {
            failed.iter().rev().find(|&&p| p < reference)
        } else {
            failed.iter().find(|&&p| p > reference)
        };
        let Some(&p) = target else {
            drop(term);
            cx.emit(PaneEvent::Toast(
                if up {
                    "No earlier failed commands"
                } else {
                    "No later failed commands"
                }
                .into(),
            ));
            return;
        };
        self.selected_block = Some(p);
        self.land(p);
        let off = term.grid().display_offset() as i32;
        let lines = term.lines() as i32;
        if p < -off || p > -off + lines - 1 {
            scroll_to_prompt(&mut term, p);
        }
        drop(term);
        cx.notify();
    }

    /// Select a block and scroll its prompt into view (the sticky header).
    pub fn reveal_block(&mut self, prompt: i32, cx: &mut Context<Self>) {
        self.cancel_hints(cx);
        self.selected_block = Some(prompt);
        self.land(prompt);
        let term_arc = self.terminal.read(cx).term.clone();
        scroll_to_prompt(&mut term_arc.lock(), prompt);
        self.smooth_px = 0.0;
        cx.notify();
    }

    // ── folds ─────────────────────────────────────────────────────────────
    /// The grid line on a screen row.
    fn line_at(&self, row: usize, cx: &App) -> i32 {
        match self.rows.get(row).or(self.rows.last()) {
            Some(l) if self.has_folds => *l,
            _ => row as i32 - self.terminal.read(cx).display_offset() as i32,
        }
    }

    fn visible_row_count(&self, cx: &App) -> usize {
        if self.has_folds {
            self.rows.len()
        } else {
            self.terminal.read(cx).term.lock().lines()
        }
    }

    /// Collapsed blocks in current grid lines. Rescans the buffer only when
    /// something moved under us; counting from the top of history stays
    /// valid as output arrives, until scrollback starts dropping lines.
    pub fn current_folds(&mut self, cx: &App) -> Vec<marks::Fold> {
        if !self.has_folds {
            return Vec::new();
        }
        let t = self.terminal.read(cx);
        let shell = t.shell.lock().map(|s| s.clone()).unwrap_or_default();
        let term = t.term.lock();
        if term.mode().contains(Mode::ALT_SCREEN) {
            return Vec::new();
        }
        let history = term.grid().history();
        let cols = term.cols();
        let full = history >= cx.global::<AppState>().settings.terminal.scrollback;
        let stale = match self.fold_scan {
            Some((fold_gen, c, h, done, at)) => {
                fold_gen != self.fold_gen
                    || c != cols
                    || history < h
                    // Commands can clear the screen, taking fold marks along.
                    || done != shell.finished
                    || (full && at.elapsed() > Duration::from_millis(500))
            }
            None => true,
        };
        let h = history as i32;
        if stale {
            self.folds = marks::folds(&term, &shell)
                .into_iter()
                .map(|f| marks::Fold {
                    input: f.input + h,
                    start: f.start + h,
                    end: f.end + h,
                })
                .collect();
            self.fold_scan = Some((
                self.fold_gen,
                cols,
                history,
                shell.finished,
                std::time::Instant::now(),
            ));
            self.has_folds = !self.folds.is_empty();
        }
        self.folds
            .iter()
            .map(|f| marks::Fold {
                input: f.input - h,
                start: f.start - h,
                end: f.end - h,
            })
            .collect()
    }

    /// Collapse or expand the block on `input`. The header stays in view:
    /// a fold closing under the bottom row steps down past it.
    fn set_fold(&mut self, input: i32, cx: &mut Context<Self>) {
        {
            let term_arc = self.terminal.read(cx).term.clone();
            let mut term = term_arc.lock();
            let on = !marks::is_folded(&term, input);
            marks::set_folded(&mut term, input, on);
            if on {
                self.has_folds = true;
            }
        }
        self.fold_gen += 1;
        self.sticky_cache = None;
        // Scan now: anything reading rows this frame must agree.
        let _ = self.current_folds(cx);
        self.skip_folds(false, cx);
        cx.notify();
    }

    /// Collapse or expand a block's output: `None` = the selected block,
    /// else the last command.
    pub fn toggle_fold(&mut self, prompt: Option<i32>, cx: &mut Context<Self>) {
        let pick = prompt.or(self.selected_block);
        let Some((b, command, out)) = self.block_parts(pick, cx) else {
            self.no_blocks_hint(cx);
            return;
        };
        if out.is_empty() {
            let short: String = command.chars().take(40).collect();
            cx.emit(PaneEvent::Toast(format!(
                "“{short}” printed nothing to collapse"
            )));
            return;
        }
        self.set_fold(b.input, cx);
    }

    /// Collapse every finished command, or expand all if any are collapsed.
    pub fn toggle_all_folds(&mut self, cx: &mut Context<Self>) {
        let t = self.terminal.read(cx);
        let shell = t.shell.lock().map(|s| s.clone()).unwrap_or_default();
        let term_arc = t.term.clone();
        let mut term = term_arc.lock();
        let found = marks::all_markers(&term);
        let last = term.lines() as i32 - 1;
        let blocks = marks::blocks(&term, &found, last, &shell);
        let any = blocks.iter().any(|b| marks::is_folded(&term, b.input));
        let n = blocks.len();
        let idle_last = !blocks.last().is_some_and(|b| b.running);
        let mut count = 0;
        for (i, b) in blocks.iter().enumerate() {
            if b.running || (idle_last && i + 1 == n) {
                continue;
            }
            let (_, cmd_end) = marks::command_text(&term, b.input, b.end);
            if any || cmd_end < b.end {
                marks::set_folded(&mut term, b.input, !any);
                count += 1;
            }
        }
        drop(term);
        if count == 0 {
            self.no_blocks_hint(cx);
            return;
        }
        self.has_folds = !any;
        self.folds.clear();
        self.fold_gen += 1;
        self.sticky_cache = None;
        let _ = self.current_folds(cx);
        self.skip_folds(false, cx);
        cx.notify();
    }

    /// Is the block on this line collapsed?
    pub fn block_folded(&self, input: i32, cx: &App) -> bool {
        marks::is_folded(&self.terminal.read(cx).term.lock(), input)
    }

    /// After scrolling or folding: step past a fold the bottom row landed
    /// in, so a fold never swallows a scroll, then come down until the
    /// screen is full, since collapsing can leave rows with nothing to show
    /// while there's more below.
    fn skip_folds(&mut self, up: bool, cx: &mut Context<Self>) {
        if !self.has_folds {
            return;
        }
        let folds = self.current_folds(cx);
        let spans: Vec<(i32, i32)> = folds.iter().map(|f| (f.start, f.end)).collect();
        let term_arc = self.terminal.read(cx).term.clone();
        let mut term = term_arc.lock();
        let off = term.grid().display_offset() as i32;
        let screen = term.lines();
        let last = screen as i32 - 1;
        let topmost = term.grid().topmost();
        let mut new_off = off;
        if let Some(f) = folds
            .iter()
            .find(|f| f.start <= last - off && last - off <= f.end)
        {
            let target = if up { f.start - 1 } else { f.end + 1 };
            new_off = (last - target).clamp(0, term.grid().history() as i32);
        }
        while new_off > 0 {
            let shown = marks::row_map(last - new_off, topmost, screen, &spans).len();
            if shown >= screen {
                break;
            }
            new_off = (new_off - (screen - shown) as i32).max(0);
        }
        if new_off != off {
            term.scroll_display(Scroll::Delta(new_off - off));
            self.smooth_px = 0.0;
        }
    }

    /// Bring `rows` up to date before anything reads it this frame (paint
    /// comes after render).
    fn sync_rows(&mut self, folds: &[marks::Fold], cx: &App) {
        if folds.is_empty() {
            return;
        }
        let spans: Vec<(i32, i32)> = folds.iter().map(|f| (f.start, f.end)).collect();
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        let screen = term.lines();
        let bottom = screen as i32 - 1 - term.grid().display_offset() as i32;
        self.rows = marks::row_map(bottom, term.grid().topmost(), screen, &spans);
    }

    /// Grid lines of failed commands' prompts, for scrollbar ticks.
    /// Rescanned only after new output: scrollback can be long.
    fn failed_lines(&mut self, cx: &App) -> Vec<i32> {
        let fresh = self.fail_marks.0 == Some(self.output_gen);
        if !fresh {
            let t = self.terminal.read(cx);
            let shell = t.shell.lock().map(|s| s.clone()).unwrap_or_default();
            let lines = if shell.integrated {
                let term = t.term.lock();
                let found = marks::all_markers(&term);
                let last = term.lines() as i32 - 1;
                marks::blocks(&term, &found, last, &shell)
                    .iter()
                    .filter(|b| matches!(b.status, Status::Failed(_)))
                    .map(|b| b.prompt)
                    .collect()
            } else {
                Vec::new()
            };
            self.fail_marks = (Some(self.output_gen), lines);
        }
        self.fail_marks.1.clone()
    }

    pub fn scroll_to_bottom_now(&mut self, cx: &mut Context<Self>) {
        self.terminal.read(cx).scroll(Scroll::Bottom);
        self.smooth_px = 0.0;
        self.unseen_output = false;
        cx.notify();
    }

    /// The sticky header for the current scroll position (cached).
    pub fn sticky(&mut self, cx: &App) -> Option<Sticky> {
        let t = self.terminal.read(cx);
        let key = {
            let term = t.term.lock();
            (
                term.grid().display_offset(),
                term.grid().history(),
                self.output_gen.wrapping_add(self.fold_gen << 32),
            )
        };
        if let Some((k, v)) = &self.sticky_cache {
            if *k == key {
                return v.clone();
            }
        }
        let v = self.compute_sticky(cx);
        self.sticky_cache = Some((key, v.clone()));
        v
    }

    fn compute_sticky(&self, cx: &App) -> Option<Sticky> {
        let t = self.terminal.read(cx);
        let shell = t.shell.lock().map(|s| s.clone()).unwrap_or_default();
        if !shell.integrated || !cx.global::<AppState>().settings.terminal.sticky_commands {
            return None;
        }
        let term = t.term.lock();
        if term.mode().contains(Mode::ALT_SCREEN) {
            return None;
        }
        let grid = term.grid();
        let top = self
            .rows
            .first()
            .copied()
            .filter(|_| self.has_folds)
            .unwrap_or(-(grid.display_offset() as i32));
        // The next prompt below the top row; if it starts at or above the
        // top row, a prompt is showing there and needs no header.
        let bottom = grid.bottommost();
        let mut next = None;
        let mut l = top;
        let limit = (top + 5000).min(bottom);
        while l <= limit {
            if let Some(m) = marks::row_marker(&term, l) {
                next = Some((l, m));
                break;
            }
            l += 1;
        }
        // A prompt showing at (or just under) the top: the block above has
        // a line or two left at most, not worth a header over them.
        if let Some((nl, nm)) = next {
            if nl - nm.up as i32 <= top + 2 {
                return None;
            }
        }
        // The prompt this output belongs to, above the top row.
        let floor = (top - 3000).max(grid.topmost());
        let mut l = top - 1;
        let mut input = None;
        while l >= floor {
            if let Some(m) = marks::row_marker(&term, l) {
                input = Some((l, m));
                break;
            }
            l -= 1;
        }
        let (input, m) = input?;
        let (command, _) = marks::command_text(&term, input, top.max(input));
        if command.is_empty() {
            return None;
        }
        let (status, ms, running) = match next {
            Some((_, nm)) => (nm.prev, nm.prev_ms, false),
            None if shell.running_since.is_some() => (Status::Unknown, None, true),
            None => (Status::Unknown, None, false),
        };
        Some(Sticky {
            prompt: input - m.up as i32,
            command,
            status,
            ms,
            running,
        })
    }

    // ── mouse ─────────────────────────────────────────────────────────────
    fn grid_point(&self, pos: Point<Pixels>, cx: &App) -> (GridPoint, Side, usize, usize) {
        let (row, col, right) = self.layout.cell_at(pos);
        (
            GridPoint::new(self.line_at(row, cx), col),
            if right { Side::Right } else { Side::Left },
            row,
            col,
        )
    }

    fn mouse_mode(&self, shift: bool, cx: &App) -> Option<Mode> {
        let mode = self.terminal.read(cx).mode();
        (mode.intersects(Mode::MOUSE_MODE) && !shift).then_some(mode)
    }

    #[allow(clippy::too_many_arguments)]
    fn report_mouse(
        &self,
        button: u8,
        pressed: bool,
        motion: bool,
        mods: &Modifiers,
        row: usize,
        col: usize,
        mode: Mode,
        cx: &App,
    ) {
        let mut b = button;
        if mods.shift {
            b += 4;
        }
        if mods.alt {
            b += 8;
        }
        if mods.control {
            b += 16;
        }
        if motion {
            b += 32;
        }
        let (x, y) = (col + 1, row + 1);
        let bytes = if mode.contains(Mode::SGR_MOUSE) {
            format!("\x1b[<{b};{x};{y}{}", if pressed { 'M' } else { 'm' }).into_bytes()
        } else {
            if x > 222 || y > 222 {
                return;
            }
            let code = if pressed { b } else { 3 + (b & !3) };
            vec![0x1b, b'[', b'M', 32 + code, 32 + x as u8, 32 + y as u8]
        };
        self.terminal.read(cx).write(bytes);
    }

    /// Demo: open the map, and select across a few lines.
    pub fn demo_map(&mut self, cx: &mut Context<Self>) {
        self.map_hover = true;
        cx.notify();
    }

    pub fn demo_map_off(&mut self, cx: &mut Context<Self>) {
        if self.map_hover {
            self.map_hover = false;
            cx.notify();
        }
    }

    pub fn demo_select(&mut self, cx: &mut Context<Self>) {
        let t = self.terminal.read(cx);
        let mut term = t.term.lock();
        let (a, b) = (GridPoint::new(1, 12), GridPoint::new(4, 18));
        let mut sel = Selection::new(SelectionType::Simple, a, Side::Left);
        sel.update(b, Side::Right);
        term.selection = Some(sel);
        drop(term);
        cx.notify();
    }

    /// Keep the map's hover state in step with the pointer. True while the
    /// pointer belongs to the map rather than the terminal.
    fn map_pointer(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let b = self.layout.bounds;
        let (history, _) = self.terminal.read(cx).extent();
        let mode = self.terminal.read(cx).mode();
        let zone = if self.map_hover { MAP_W } else { MAP_EDGE };
        let over = history > 0
            && cx.global::<AppState>().settings.terminal.scroll_map
            && !mode.intersects(Mode::ALT_SCREEN | Mode::MOUSE_MODE)
            && b.contains(&pos)
            && pos.x >= b.right() - px(zone);
        if over != self.map_hover {
            self.map_hover = over;
            cx.notify();
        }
        over
    }

    /// Bring the part of history under `y` on the map into view.
    fn map_scrub(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let b = self.layout.bounds;
        let (history, screen) = self.terminal.read(cx).extent();
        let scale = MapScale::new(history + screen, f32::from(b.size.height));
        let want = scale.offset_at(f32::from(y - b.top()).max(0.0), screen);
        let t = self.terminal.read(cx);
        let now = t.display_offset();
        t.scroll(Scroll::Delta(want as i32 - now as i32));
        self.smooth_px = 0.0;
        self.skip_folds(want > now, cx);
        cx.notify();
    }

    /// The map for this frame, once it has started to open.
    fn map_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<MapFrame> {
        let held = self.map_hover || self.map_drag;
        if self.map_open.step(if held { 1.0 } else { 0.0 }, 55.0) {
            window.request_animation_frame();
        }
        if self.map_open.value <= 0.0 {
            self.map_data = None;
            return None;
        }
        let h = f32::from(self.layout.bounds.size.height);
        // Long histories are sampled, so a flood mustn't resample every frame.
        let stale = self.map_data.as_ref().is_none_or(|(g, height, at, _)| {
            (*g != self.output_gen && at.elapsed() > Duration::from_millis(200)) || *height != h
        });
        if stale {
            let palette = cx.global::<AppState>().palette.clone();
            let data = self.terminal.read(cx).map(h, &palette);
            self.map_data = Some((self.output_gen, h, Instant::now(), Rc::new(data)));
        }
        let data = self.map_data.as_ref()?.3.clone();
        let failed = self.failed_lines(cx);
        let t = self.terminal.read(cx);
        let (history, screen) = t.extent();
        let from_top = |line: i32| (line + history as i32) as f32;
        Some(MapFrame {
            data,
            cols: t.dims.cols,
            lens: ((history - t.display_offset()) as f32, screen as f32),
            failed: failed.into_iter().map(from_top).collect(),
            found: self
                .search_matches
                .iter()
                .map(|(s, _)| from_top(s.line))
                .collect(),
            open: self.map_open.value,
        })
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        self.cancel_hints(cx);
        if ev.button == MouseButton::Left && self.map_pointer(ev.position, cx) {
            self.map_drag = true;
            self.map_scrub(ev.position.y, cx);
            return;
        }
        if ev.button == MouseButton::Left {
            let hit = self
                .fold_chips
                .iter()
                .find(|(b, _)| b.contains(&ev.position));
            if let Some(&(_, input)) = hit {
                self.set_fold(input, cx);
                return;
            }
        }
        let (point, side, row, col) = self.grid_point(ev.position, cx);

        if let Some(mode) = self.mouse_mode(ev.modifiers.shift, cx) {
            let button = match ev.button {
                MouseButton::Left => 0,
                MouseButton::Middle => 1,
                MouseButton::Right => 2,
                _ => return,
            };
            self.report_mouse(button, true, false, &ev.modifiers, row, col, mode, cx);
            return;
        }
        let ctrl_click =
            cfg!(target_os = "macos") && ev.button == MouseButton::Left && ev.modifiers.control;
        if ev.button == MouseButton::Right || ctrl_click {
            self.context_click(row, col, point.line, ev.position, cx);
            return;
        }
        if ev.button != MouseButton::Left {
            return;
        }

        // ⌘/Ctrl-click opens links.
        if link_modifier_held(&ev.modifiers) {
            if let Some((_, _, _, url)) = self.link_at(row, col, cx) {
                open_link(&url, cx);
                return;
            }
        }

        let ty = match ev.click_count {
            2 => SelectionType::Semantic,
            3.. => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        {
            let t = self.terminal.read(cx);
            let mut term = t.term.lock();
            if ev.modifiers.shift && term.selection.is_some() {
                if let Some(sel) = term.selection.as_mut() {
                    sel.update(point, side);
                }
            } else {
                term.selection = Some(Selection::new(ty, point, side));
            }
        }
        self.selecting = true;
        cx.notify();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.last_mouse = Some(ev.position);
        if self.map_drag {
            if ev.pressed_button == Some(MouseButton::Left) {
                self.map_scrub(ev.position.y, cx);
            } else {
                self.map_drag = false;
            }
            return;
        }
        // A selection dragged to the edge stays a selection.
        if !self.selecting && self.map_pointer(ev.position, cx) {
            if self.link_tip.take().is_some() {
                cx.notify();
            }
            return;
        }
        self.update_link_tip(ev.position, cx);
        if self.link_modifier != link_modifier_held(&ev.modifiers) {
            self.link_modifier = link_modifier_held(&ev.modifiers);
        }
        if self.link_modifier {
            self.update_hover_link(ev.position, cx);
        } else if self.hover_link.take().is_some() {
            cx.notify();
        }

        let (point, side, row, col) = self.grid_point(ev.position, cx);
        if let Some(mode) = self.mouse_mode(ev.modifiers.shift, cx) {
            if ev.pressed_button.is_some() && mode.intersects(Mode::MOUSE_DRAG | Mode::MOUSE_MOTION)
            {
                let button = match ev.pressed_button {
                    Some(MouseButton::Middle) => 1,
                    Some(MouseButton::Right) => 2,
                    _ => 0,
                };
                self.report_mouse(button, true, true, &ev.modifiers, row, col, mode, cx);
            } else if mode.contains(Mode::MOUSE_MOTION) {
                self.report_mouse(3, true, true, &ev.modifiers, row, col, mode, cx);
            }
            return;
        }
        if self.selecting && ev.pressed_button == Some(MouseButton::Left) {
            // Auto-scroll when dragging past the edges.
            let b = self.layout.bounds;
            let t = self.terminal.read(cx);
            if ev.position.y < b.top() {
                t.scroll(Scroll::Delta(1));
            } else if ev.position.y > b.bottom() {
                t.scroll(Scroll::Delta(-1));
            }
            if let Some(sel) = t.term.lock().selection.as_mut() {
                sel.update(point, side);
            }
            cx.notify();
        }
    }

    fn mouse_up(&mut self, ev: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.map_drag) {
            self.map_pointer(ev.position, cx);
            cx.notify();
            return;
        }
        let (_, _, row, col) = self.grid_point(ev.position, cx);
        if let Some(mode) = self.mouse_mode(ev.modifiers.shift, cx) {
            let button = match ev.button {
                MouseButton::Left => 0,
                MouseButton::Middle => 1,
                MouseButton::Right => 2,
                _ => return,
            };
            self.report_mouse(button, false, false, &ev.modifiers, row, col, mode, cx);
            return;
        }
        if ev.button == MouseButton::Left && self.selecting {
            self.selecting = false;
            let term_arc = self.terminal.read(cx).term.clone();
            let mut term = term_arc.lock();
            // A plain click (no drag) leaves an empty selection: clear it.
            if term.selection.as_ref().is_some_and(|s| s.is_empty()) {
                term.selection = None;
            }
            let copy_on_select = cx.global::<AppState>().settings.terminal.copy_on_select;
            if copy_on_select {
                if let Some(text) = term.selection_to_string().filter(|s| !s.is_empty()) {
                    drop(term);
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            cx.notify();
        }
        if ev.button == MouseButton::Middle {
            self.paste_text(cx);
        }
    }

    /// Scroll history by an exact number of pixels (positive = back in
    /// time). The grid moves continuously; partial lines are drawn.
    pub fn scroll_by_pixels(&mut self, dy: f32, cx: &mut Context<Self>) {
        let lh = f32::from(self.layout.line_h.max(Pixels::from(1.0)));
        let (off, hist) = {
            let t = self.terminal.read(cx);
            let term = t.term.lock();
            (term.grid().display_offset(), term.grid().history())
        };
        let cur = if self.smooth_at == off {
            self.smooth_px
        } else {
            0.0
        };
        let total = (off as f32 * lh + cur + dy).clamp(0.0, hist as f32 * lh);
        let new_off = ((total / lh).floor() as usize).min(hist);
        let rem = if new_off >= hist {
            0.0
        } else {
            total - new_off as f32 * lh
        };
        if new_off != off {
            self.terminal
                .read(cx)
                .scroll(Scroll::Delta(new_off as i32 - off as i32));
        }
        self.smooth_px = rem;
        self.smooth_at = new_off;
        self.scroll_accum = 0.0;
        self.skip_folds(dy > 0.0, cx);
        cx.notify();
    }

    fn scroll_wheel(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.cancel_hints(cx);
        let line_h = self.layout.line_h.max(Pixels::from(1.0));
        let delta = ev.delta.pixel_delta(line_h);
        // Trackpads report pixels: scroll history by exactly that much.
        let precise = matches!(ev.delta, gpui::ScrollDelta::Pixels(_));
        let mode = self.terminal.read(cx).mode();
        let app_wants_wheel = !ev.modifiers.shift
            && (mode.intersects(Mode::MOUSE_MODE)
                || mode.contains(Mode::ALT_SCREEN | Mode::ALTERNATE_SCROLL));
        if precise && !app_wants_wheel && !mode.contains(Mode::ALT_SCREEN) {
            self.scroll_by_pixels(f32::from(delta.y), cx);
            return;
        }
        self.scroll_accum += f32::from(delta.y) / f32::from(line_h);
        let lines = self.scroll_accum.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.scroll_accum -= lines as f32;
        let (_, _, row, col) = self.grid_point(ev.position, cx);
        if mode.intersects(Mode::MOUSE_MODE) && !ev.modifiers.shift {
            let button = if lines > 0 { 64 } else { 65 };
            for _ in 0..lines.unsigned_abs().min(10) {
                self.report_mouse(button, true, false, &ev.modifiers, row, col, mode, cx);
            }
        } else if mode.contains(Mode::ALT_SCREEN | Mode::ALTERNATE_SCROLL) && !ev.modifiers.shift {
            let seq: &[u8] = match (lines > 0, mode.contains(Mode::APP_CURSOR)) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            let mut bytes = Vec::new();
            for _ in 0..lines.unsigned_abs() {
                bytes.extend_from_slice(seq);
            }
            self.terminal.read(cx).write(bytes);
        } else {
            self.terminal.read(cx).scroll(Scroll::Delta(lines));
            self.skip_folds(lines > 0, cx);
            cx.notify();
        }
    }

    // ── links ─────────────────────────────────────────────────────────────
    fn row_text(&self, row: usize, cx: &App) -> String {
        let line = self.line_at(row, cx);
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        if line < term.grid().topmost() || line > term.grid().bottommost() {
            return String::new();
        }
        let r = &term.grid()[line];
        (0..term.cols()).map(|c| r[c].c).collect()
    }

    /// The OSC 8 hyperlink under a cell: (row, start, end, uri).
    fn hyperlink_at(
        &self,
        row: usize,
        col: usize,
        cx: &App,
    ) -> Option<(usize, usize, usize, String)> {
        let line = self.line_at(row, cx);
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        if line < term.grid().topmost() || line > term.grid().bottommost() {
            return None;
        }
        let r = &term.grid()[line];
        let cols = term.cols();
        let uri = term.hyperlink(&r[col.min(cols - 1)])?;
        let same = |c: usize| term.hyperlink(&r[c]) == Some(uri);
        let mut s = col;
        while s > 0 && same(s - 1) {
            s -= 1;
        }
        let mut e = col + 1;
        while e < cols && same(e) {
            e += 1;
        }
        Some((row, s, e, uri.uri.clone()))
    }

    fn link_at(&self, row: usize, col: usize, cx: &App) -> Option<(usize, usize, usize, String)> {
        if let Some(link) = self.hyperlink_at(row, col, cx) {
            return Some(link);
        }
        let text: Vec<char> = self.row_text(row, cx).chars().collect();
        if col >= text.len() {
            return None;
        }
        let is_break =
            |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`' | '│' | '\0');
        if is_break(text[col]) {
            return None;
        }
        let mut s = col;
        while s > 0 && !is_break(text[s - 1]) {
            s -= 1;
        }
        let mut e = col;
        while e + 1 < text.len() && !is_break(text[e + 1]) {
            e += 1;
        }
        let mut token: String = text[s..=e].iter().collect();
        // Find scheme start inside the token (e.g. "(https://…").
        let start_off = ["https://", "http://", "file://", "ssh://", "ftp://"]
            .iter()
            .filter_map(|p| token.find(p))
            .min()?;
        token = token[start_off..].to_string();
        let s = s + token_prefix_chars(&text[s..=e], start_off);
        while token.ends_with(['.', ',', ';', ':', ')', ']', '}', '!', '?']) {
            if token.ends_with(')') && token.matches('(').count() >= token.matches(')').count() {
                break;
            }
            token.pop();
        }
        let e = s + token.chars().count();
        (col >= s && col < e).then_some((row, s, e, token))
    }

    fn update_link_tip(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let l = self.layout;
        let inside = pos.x >= l.origin.x
            && pos.y >= l.origin.y
            && pos.x < l.origin.x + l.cell_w * l.cols as f32
            && pos.y < l.origin.y + l.line_h * l.lines as f32;
        let tip = inside
            .then(|| {
                let (row, col, _) = l.cell_at(pos);
                self.hyperlink_at(row, col, cx)
            })
            .flatten();
        if tip != self.link_tip {
            self.link_tip = tip;
            cx.notify();
        }
    }

    /// A tooltip under (or above) the OSC 8 link the pointer is on, with
    /// the address it really opens.
    fn link_tip_element(&self, cx: &App) -> Option<AnyElement> {
        let (row, start, _, uri) = self.link_tip.as_ref()?;
        let l = self.layout;
        let p = crate::ui::palette(cx);
        let width = f32::from(l.bounds.size.width);
        let x = f32::from(l.origin.x - l.bounds.origin.x + l.cell_w * *start as f32);
        let below = f32::from(l.origin.y - l.bounds.origin.y + l.line_h * (*row + 1) as f32);
        let top = if *row + 2 >= l.lines {
            below - f32::from(l.line_h) - 30.0
        } else {
            below + 4.0
        };
        let max_w = (width - 16.0).clamp(80.0, 520.0);
        let left = x.min(width - max_w - 8.0).max(8.0);
        let label = match hints::link_action(uri) {
            hints::LinkAction::Open(_) => "Opens",
            hints::LinkAction::Reveal(_) => crate::workspace::menus::REVEAL,
            hints::LinkAction::Refuse => "Won't open",
        };
        Some(
            div()
                .absolute()
                .left(px(left))
                .top(px(top.max(4.0)))
                .max_w(px(max_w))
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(24.))
                .px(px(8.))
                .rounded(px(6.))
                .bg(p.panel_2)
                .border_1()
                .border_color(p.line)
                .shadow_sm()
                .text_size(px(11.5))
                .child(
                    div()
                        .flex_none()
                        .font_family(crate::ui::ui_font(cx))
                        .text_color(p.fg_dim)
                        .child(label),
                )
                .child(
                    div()
                        .min_w_0()
                        .font_family(crate::ui::mono_font(cx))
                        .text_color(p.fg)
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .overflow_hidden()
                        .child(hints::visible_uri(uri)),
                )
                .into_any_element(),
        )
    }

    fn update_hover_link(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let (row, col, _) = self.layout.cell_at(pos);
        let link = self.link_at(row, col, cx);
        if link.as_ref().map(|l| (l.0, l.1, l.2))
            != self.hover_link.as_ref().map(|l| (l.0, l.1, l.2))
        {
            self.hover_link = link;
            cx.notify();
        }
    }

    // ── hints ─────────────────────────────────────────────────────────────
    /// Visible rows as the hint scanner sees them.
    fn visible_rows(&self, cx: &App) -> Vec<hints::Row> {
        let lines: Vec<i32> = (0..self.visible_row_count(cx))
            .map(|row| self.line_at(row, cx))
            .collect();
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        let grid = term.grid();
        let cols = term.cols();
        lines
            .into_iter()
            .map(|line| {
                let r = &grid[line];
                let cells = (0..cols).map(|c| &r[c]);
                hints::Row {
                    chars: cells.clone().map(|c| c.c).collect(),
                    wraps: r.wraps(),
                    links: cells
                        .map(|c| term.hyperlink(c).map(|h| h.uri.clone()))
                        .collect(),
                }
            })
            .collect()
    }

    /// A path as printed (maybe `~/…`, relative, or with `:line:col`) to
    /// an absolute path that exists.
    pub fn resolve_path(&self, p: &str, cx: &App) -> Option<std::path::PathBuf> {
        let (file, _) = crate::git::split_line(p);
        let path = if let Some(rest) = file.strip_prefix("~/") {
            dirs::home_dir()?.join(rest)
        } else if std::path::Path::new(file).is_absolute() {
            std::path::PathBuf::from(file)
        } else {
            self.terminal.read(cx).current_dir()?.join(file)
        };
        path.exists().then_some(path)
    }

    fn scan_targets(&self, cx: &App) -> Vec<hints::Target> {
        let rows = self.visible_rows(cx);
        let path_ok = |p: &str| self.resolve_path(p, cx).is_some();
        hints::targets(&rows, &path_ok)
    }

    fn scan_hints(&self, cx: &App) -> Vec<hints::Hint> {
        hints::label(self.scan_targets(cx))
    }

    /// The path, address or hash at a cell, for the right-click menu.
    fn target_at(&self, row: usize, col: usize, cx: &App) -> Option<hints::Target> {
        self.scan_targets(cx).into_iter().find(|t| {
            t.spans
                .iter()
                .any(|&(r, s, e)| r == row && col >= s && col < e)
        })
    }

    /// Right-click at a cell: ask the workspace for the menu, with any
    /// link or path/address/hash under it.
    pub fn context_click(
        &mut self,
        row: usize,
        col: usize,
        line: i32,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let link = self.link_at(row, col, cx).map(|l| l.3);
        let target = if link.is_none() {
            self.target_at(row, col, cx)
        } else {
            None
        };
        cx.emit(PaneEvent::ContextMenu {
            position,
            link,
            line,
            target,
        });
    }

    /// Demo/test: right-click the cell at viewport (row, col).
    pub fn context_click_cell(&mut self, row: usize, col: usize, cx: &mut Context<Self>) {
        let l = self.layout;
        let pos = gpui::point(
            l.origin.x + l.cell_w * (col as f32 + 0.5),
            l.origin.y + l.line_h * (row as f32 + 0.5),
        );
        let line = self.line_at(row, cx);
        self.context_click(row, col, line, pos, cx);
    }

    /// The selected text, if it's a short single line (for "Find …").
    pub fn short_selection(&self, cx: &App) -> Option<String> {
        let s = self.terminal.read(cx).term.lock().selection_to_string()?;
        let s = (s).trim().to_string();
        (!s.is_empty() && !s.contains('\n') && s.chars().count() <= 60).then_some(s)
    }

    /// Label everything worth grabbing on screen; type a label to open a
    /// link or copy the rest, or Shift+label to insert it at the prompt.
    pub fn start_hints(&mut self, cx: &mut Context<Self>) {
        let found = self.scan_hints(cx);
        if found.is_empty() {
            cx.emit(PaneEvent::Toast(
                "Nothing to pick here: no links, paths, addresses or hashes on screen".into(),
            ));
            return;
        }
        self.terminal.read(cx).term.lock().selection = None;
        self.hover_link = None;
        self.hints = Some(HintState {
            hints: found,
            typed: String::new(),
        });
        cx.notify();
    }

    /// New output while hints are up: re-scan, keeping what was typed if it
    /// still leads somewhere.
    fn refresh_hints(&mut self, cx: &mut Context<Self>) {
        let found = self.scan_hints(cx);
        let typed = self
            .hints
            .as_ref()
            .map(|h| h.typed.clone())
            .unwrap_or_default();
        if found.is_empty() {
            self.hints = None;
        } else {
            let keep = found.iter().any(|h| h.label.starts_with(&typed));
            self.hints = Some(HintState {
                hints: found,
                typed: if keep { typed } else { String::new() },
            });
        }
        cx.notify();
    }

    pub fn cancel_hints(&mut self, cx: &mut Context<Self>) {
        if self.hints.take().is_some() {
            cx.notify();
        }
    }

    /// A key while hints are showing. Returns false to let it through
    /// (shortcuts with ⌘/Ctrl end hint mode and run as usual).
    fn hint_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            self.cancel_hints(cx);
            return false;
        }
        self.hint_input(&ks.key, ks.modifiers.shift, cx)
    }

    /// One hint-mode key: a label letter, backspace or escape.
    pub fn hint_input(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.hints.as_mut() else {
            return false;
        };
        match key {
            "escape" => {
                self.cancel_hints(cx);
                return true;
            }
            "backspace" => {
                if state.typed.pop().is_none() {
                    self.cancel_hints(cx);
                }
                cx.notify();
                return true;
            }
            _ => {}
        }
        let key = key.to_ascii_lowercase();
        if key.len() != 1 || !key.as_bytes()[0].is_ascii_lowercase() {
            return true;
        }
        let typed = format!("{}{key}", state.typed);
        if !state.hints.iter().any(|h| h.label.starts_with(&typed)) {
            return true;
        }
        if let Some(hit) = state.hints.iter().find(|h| h.label == typed).cloned() {
            self.hints = None;
            self.use_hint(&hit.target, shift, cx);
        } else {
            state.typed = typed;
        }
        cx.notify();
        true
    }

    fn use_hint(&mut self, t: &hints::Target, insert: bool, cx: &mut Context<Self>) {
        if insert {
            // One line of plain text: type it rather than paste it, so shells
            // don't mark it as a paste.
            self.send_input(t.text.clone().into_bytes(), cx);
            return;
        }
        if t.kind == hints::Kind::Url {
            open_link(&t.text, cx);
            return;
        }
        // In a GitHub repository, a commit or `#123` opens where it lives.
        if let Some(url) = self.github_link(t, cx) {
            cx.emit(PaneEvent::Toast(format!("Opened {} on GitHub", t.text)));
            cx.open_url(&url);
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(t.text.clone()));
        let short: String = t.text.chars().take(48).collect();
        let more = if t.text.chars().count() > 48 {
            "…"
        } else {
            ""
        };
        cx.emit(PaneEvent::Toast(format!(
            "{} “{short}{more}”",
            t.kind.verb()
        )));
    }

    /// Where a commit or issue reference lives, if this is a GitHub repo.
    pub fn github_link(&self, t: &hints::Target, cx: &App) -> Option<String> {
        let dir = self.terminal.read(cx).current_dir()?;
        let gh = crate::git::github_of(&dir)?;
        match t.kind {
            hints::Kind::Hash => Some(gh.commit(&t.text)),
            hints::Kind::Issue => Some(gh.issue(t.text.trim_start_matches('#').parse().ok()?)),
            _ => None,
        }
    }

    // ── search ────────────────────────────────────────────────────────────
    pub fn set_search(&mut self, query: &str, cx: &mut Context<Self>) {
        self.search_query = Some(query.to_string());
        self.search_matches.clear();
        self.search_current = None;
        if query.is_empty() {
            cx.notify();
            return;
        }
        // Literal, case-insensitive unless the query has capitals (smart case).
        let ignore_case = !query.chars().any(|c| c.is_uppercase());
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        let mut matches: Vec<(GridPoint, GridPoint)> = term
            .find_all(query, ignore_case)
            .into_iter()
            .map(|m| (m.start, m.end))
            .collect();
        // Keep the 2000 nearest the prompt.
        if matches.len() > 2000 {
            matches.drain(..matches.len() - 2000);
        }
        drop(term);
        self.search_matches = matches;
        // Start at the last match (closest to the prompt).
        if !self.search_matches.is_empty() {
            self.search_current = Some(self.search_matches.len() - 1);
            self.reveal_current(cx);
        }
        cx.notify();
    }

    pub fn search_step(&mut self, dir: Direction, cx: &mut Context<Self>) {
        let n = self.search_matches.len();
        if n == 0 {
            return;
        }
        let cur = self.search_current.unwrap_or(n - 1);
        self.search_current = Some(match dir {
            Direction::Right => (cur + 1) % n,
            Direction::Left => (cur + n - 1) % n,
        });
        self.reveal_current(cx);
        cx.notify();
    }

    fn reveal_current(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.search_current else { return };
        let (start, _) = self.search_matches[i];
        self.land(start.line);
        // A match inside a collapsed block: open it, or you'd see nothing.
        let hidden = self
            .current_folds(cx)
            .iter()
            .find(|f| f.start <= start.line && start.line <= f.end)
            .map(|f| f.input);
        if let Some(input) = hidden {
            self.set_fold(input, cx);
        }
        let t = self.terminal.read(cx);
        let mut term = t.term.lock();
        let lines = term.lines() as i32;
        let offset = term.grid().display_offset() as i32;
        let visible_row = start.line + offset;
        if visible_row < 0 || visible_row >= lines {
            // Scroll so the match sits a third of the way down.
            let target = (-start.line + lines / 3).max(0);
            term.scroll_display(Scroll::Delta(target - offset));
        }
    }

    pub fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search_query = None;
        self.search_matches.clear();
        self.search_current = None;
        cx.notify();
    }

    pub fn search_status(&self) -> (usize, usize) {
        (
            self.search_current.map(|i| i + 1).unwrap_or(0),
            self.search_matches.len(),
        )
    }
}

/// Number of chars in the first `byte_off` bytes of the token.
fn token_prefix_chars(chars: &[char], byte_off: usize) -> usize {
    let mut bytes = 0;
    for (i, c) in chars.iter().enumerate() {
        if bytes >= byte_off {
            return i;
        }
        bytes += c.len_utf8();
    }
    chars.len()
}

/// Scroll so the prompt at grid line `p` sits just below the top, with one
/// line of context above it.
fn scroll_to_prompt(term: &mut orbit_vt::Term, p: i32) {
    let off = term.grid().display_offset() as i32;
    let hist = term.grid().history() as i32;
    let new_off = (1 - p).clamp(0, hist);
    term.scroll_display(Scroll::Delta(new_off - off));
}

/// "New output" pill: shown when output arrives while you read history.
fn new_output_pill(cx: &mut Context<TerminalView>) -> gpui::AnyElement {
    let p = crate::ui::palette(cx);
    let pill = div()
        .id("new-output")
        .absolute()
        .bottom(px(12.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .id("new-output-pill")
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(24.))
                .pl(px(8.))
                .pr(px(10.))
                .rounded_full()
                .bg(p.panel_2)
                .border_1()
                .border_color(p.accent_line)
                .shadow_md()
                .text_size(px(11.5))
                .font_family(crate::ui::ui_font(cx))
                .text_color(p.fg)
                .cursor_pointer()
                .hover(|d| d.border_color(p.accent))
                .child(crate::ui::icon(crate::ui::Icon::ArrowDown, 12., p.accent))
                .child("New output")
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| this.scroll_to_bottom_now(cx))),
        );
    crate::ui::animate_in(pill, "new-output-in", 180, |d, t| {
        d.opacity(t).bottom(px(6.0 + 6.0 * t))
    })
}

/// The strip along the bottom of a pane in hint mode.
fn hint_bar(cx: &App) -> impl IntoElement {
    let p = crate::ui::palette(cx);
    let key = |k: &'static str| crate::ui::kbd(k, cx);
    let text = |t: &'static str| div().text_color(p.fg_muted).child(t);
    div()
        .absolute()
        .bottom(px(8.))
        .right(px(10.))
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(26.))
        .px(px(8.))
        .rounded(px(6.))
        .bg(p.panel_2)
        .border_1()
        .border_color(p.line)
        .shadow_sm()
        .font_family(crate::ui::ui_font(cx))
        .text_size(px(11.5))
        .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(p.accent))
        .child(text("Type a label to open or copy"))
        .child(key("⇧"))
        .child(text("inserts"))
        .child(key("esc"))
}

/// Follow a link from program output (OSC 8, a hint, the context menu).
/// Local files are shown in Finder or Explorer, never opened: the link's
/// visible text may not be where it points.
pub fn open_link(url: &str, cx: &mut App) {
    match hints::link_action(url) {
        hints::LinkAction::Open(url) => cx.open_url(&url),
        hints::LinkAction::Reveal(path) => cx.reveal_path(&path),
        hints::LinkAction::Refuse => log::warn!("not opening link: {url}"),
    }
}

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.preedit.as_ref().map(|p| 0..p.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.preedit = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preedit = None;
        if !text.is_empty() {
            self.send_input(text.as_bytes().to_vec(), cx);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        new_text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preedit = (!new_text.is_empty()).then(|| new_text.to_string());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // Place the IME candidate window at the cursor.
        let t = self.terminal.read(cx);
        let term = t.term.lock();
        let c = term.cursor_point();
        let offset = term.grid().display_offset() as i32;
        let row = (c.line + offset).max(0) as f32;
        let l = self.layout;
        Some(Bounds::new(
            gpui::point(
                l.origin.x + l.cell_w * c.col as f32,
                l.origin.y + l.line_h * row,
            ),
            gpui::size(l.cell_w, l.line_h),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl TerminalView {
    fn sticky_header(&self, s: Sticky, cx: &mut Context<Self>) -> gpui::AnyElement {
        use crate::ui::{icon_button, Icon};
        let state = cx.global::<AppState>();
        let p = state.palette.clone();
        let a = &state.settings.appearance;
        let radius = crate::ui::pane_radius(a);
        let pad_x = a.padding_x;
        let font_size = (a.terminal_font_size - 0.5).max(9.0);
        let mono = crate::ui::mono_font(cx);
        let prompt = s.prompt;
        let (bar, chip): (gpui::Hsla, Option<(String, gpui::Hsla)>) = match s.status {
            _ if s.running => (p.accent, Some(("running".into(), p.accent))),
            Status::Failed(code) => {
                let mut t = format!("exit {code}");
                if let Some(ms) = s.ms {
                    t = format!("{t} · {}", marks::fmt_duration(ms));
                }
                (p.err, Some((t, p.err)))
            }
            Status::Ok => (
                p.ok,
                s.ms.filter(|ms| *ms >= 1000)
                    .map(|ms| (marks::fmt_duration(ms), p.fg_dim)),
            ),
            Status::Unknown => (p.fg_faint, None),
        };
        // Sits on the block's gutter line so it runs on up into the header.
        let bar_el = div()
            .absolute()
            .left(px(((pad_x - 2.0) / 2.0).max(1.0)))
            .top(px(7.))
            .bottom_0()
            .w(px(2.))
            .rounded_t(px(1.))
            .bg(bar);
        let busy = self.terminal.read(cx).busy();
        let running = s.running;
        let chip = chip.map(|(text, color)| {
            let mut bg = color;
            bg.a = 0.12;
            div()
                .flex_none()
                .px(px(6.))
                .h(px(17.))
                .flex()
                .items_center()
                .gap(px(5.))
                .rounded(px(4.))
                .bg(bg)
                .text_color(color)
                .text_size(px(10.5))
                .font_family(mono.clone())
                .when(running, |d| {
                    d.child(
                        crate::ui::dot_matrix(
                            "sticky-busy",
                            crate::ui::DotPattern::Orbit,
                            3,
                            9.,
                            color,
                        )
                        .active(busy == super::session::Busy::Working),
                    )
                })
                .child(text)
        });
        let copy = icon_button("sticky-copy", Icon::Copy, false, cx)
            .tooltip(crate::ui::tip_for("Copy output", "copy_command_output", cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.copy_block(Some(prompt), BlockCopy::Output, cx);
            }));
        let again = (!s.running).then(|| {
            icon_button("sticky-again", Icon::Refresh, false, cx)
                .tooltip(crate::ui::tip("Run again", None))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.rerun_block(Some(prompt), cx);
                }))
        });
        let collapse = (!s.running).then(|| {
            icon_button("sticky-fold", Icon::ChevronDown, false, cx)
                .tooltip(crate::ui::tip_for("Collapse output", "toggle_fold", cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_fold(Some(prompt), cx);
                }))
        });
        let hover = p.terminal.alpha(1.0).blend(p.hover);
        let el = div()
            .id("sticky")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(28.))
            .pl(px(pad_x.max(8.)))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded_t(px(radius))
            // Opaque even when the window is translucent: no text bleeds through.
            .bg(p.terminal.alpha(1.0))
            .border_b_1()
            .border_color(p.line)
            .shadow_sm()
            .cursor_pointer()
            .hover(move |d| d.bg(hover))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| this.reveal_block(prompt, cx)))
            .child(bar_el)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(mono)
                    .text_size(px(font_size))
                    .text_color(p.fg)
                    .child(
                        div()
                            .flex()
                            .gap(px(7.))
                            .child(div().text_color(p.fg_faint).child("❯"))
                            .child(s.command),
                    ),
            )
            .children(chip)
            .child(
                div()
                    .flex()
                    .items_center()
                    .children(collapse)
                    .child(copy)
                    .children(again),
            );
        crate::ui::animate_in(el, "sticky-in", 160, |d, t| d.opacity(t))
    }
}

/// The block a command acts on: the one at `prompt`, or the latest: the
/// running one, else the last finished (the final block is the idle prompt).
fn find_block(
    term: &orbit_vt::Term,
    shell: &marks::ShellState,
    prompt: Option<i32>,
) -> Option<marks::Block> {
    let found = marks::all_markers(term);
    let last_line = term.lines() as i32 - 1;
    let blocks = marks::blocks(term, &found, last_line, shell);
    match prompt {
        Some(p) => blocks.iter().find(|b| b.prompt == p),
        None => {
            let n = blocks.len();
            match blocks.last() {
                Some(b) if b.running => Some(b),
                _ if n >= 2 => blocks.get(n - 2),
                _ => None,
            }
        }
    }
    .copied()
}

/// How hidden a pane's backdrop is while its picture changes.
#[derive(Clone, Copy)]
enum BackdropFade {
    Still,
    /// The old picture going (since when).
    Dimming(Instant),
    /// The new one arriving (since when, and how hidden it started).
    Rising(Instant, f32),
}

impl BackdropFade {
    const DIM_MS: f32 = 160.0;
    const RISE_MS: f32 = 360.0;

    /// 0 shows the picture fully, 1 hides it.
    fn level(self) -> f32 {
        match self {
            BackdropFade::Still => 0.0,
            BackdropFade::Dimming(at) => {
                (at.elapsed().as_secs_f32() * 1000.0 / Self::DIM_MS).min(1.0)
            }
            BackdropFade::Rising(at, from) => {
                let t = (at.elapsed().as_secs_f32() * 1000.0 / Self::RISE_MS).min(1.0);
                from * (1.0 - t * t * (3.0 - 2.0 * t))
            }
        }
    }

    fn moving(self) -> bool {
        match self {
            BackdropFade::Still => false,
            BackdropFade::Dimming(at) => at.elapsed().as_secs_f32() * 1000.0 < Self::DIM_MS,
            BackdropFade::Rising(at, _) => at.elapsed().as_secs_f32() * 1000.0 < Self::RISE_MS,
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let folds = self.current_folds(cx);
        self.sync_rows(&folds, cx);
        let sticky = self.sticky(cx);
        let scrolled = self.terminal.read(cx).display_offset() > 0;
        if !scrolled {
            self.unseen_output = false;
        }
        let mut scroll_marks: Vec<(i32, u8)> = Vec::new();
        if scrolled {
            scroll_marks.extend(self.failed_lines(cx).into_iter().map(|l| (l, 0u8)));
        }
        for (i, (start, _)) in self.search_matches.iter().enumerate() {
            let current = Some(i) == self.search_current;
            scroll_marks.push((start.line, if current { 2 } else { 1 }));
        }
        // Draw order: matches, then failures, then the current match on top.
        scroll_marks.sort_by_key(|&(_, kind)| match kind {
            1 => 0,
            0 => 1,
            _ => 2,
        });
        let new_output_pill = (scrolled && self.unseen_output).then(|| new_output_pill(cx));
        let header = sticky.map(|s| self.sticky_header(s, cx));
        let link_tip = self.link_tip_element(cx);
        let focused = self.focus_handle.is_focused(window);
        let state = cx.global::<AppState>();
        let p = &state.palette;
        let dim_setting = state.settings.appearance.dim_inactive_panes;
        let radius = crate::ui::pane_radius(&state.settings.appearance);
        let t = self.terminal.read(cx);
        let display_offset = t.display_offset();
        let bell = t
            .last_bell
            .filter(|_| state.settings.terminal.visual_bell)
            .and_then(|at| fx::fade(at, BELL_MS));
        let terminal_bg = p.terminal;
        let accent = p.accent;
        let dim_target = if dim_setting && self.in_split && !focused {
            1.0
        } else {
            0.0
        };
        let mut moving = self.dim_level.step(dim_target, 45.0);
        let landing = self.landing.and_then(|(line, at)| {
            let glow = fx::fade(at, 700);
            moving |= glow.is_some();
            glow.map(|g| (line, g))
        });
        if landing.is_none() {
            self.landing = None;
        }
        let sel_flash = self
            .copy_flash
            .and_then(|at| fx::fade(at, COPY_FLASH_MS))
            .unwrap_or(0.0);
        moving |= sel_flash > 0.0 || bell.is_some();
        let bell_from = self.glide.target;
        let (hairline, hair_moving) = self.hairline(window, cx);
        moving |= hair_moving;
        let map = self.map_frame(window, cx).map(|frame| {
            let palette = cx.global::<AppState>().palette.clone();
            gpui::canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    window.with_content_mask(Some(gpui::ContentMask { bounds: b }), |window| {
                        paint_map(&frame, b, &palette, window)
                    })
                },
            )
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(px(MAP_W))
        });
        let backdrop = self.backdrop_layer(window, cx);
        let map_held = self.map_hover || self.map_drag;
        let (size_hud, hud_moving) = self.size_hud(cx);
        moving |= hud_moving;
        if moving {
            window.request_animation_frame();
        }

        div()
            .id("terminal")
            .key_context("Terminal")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .rounded(px(radius))
            .bg(terminal_bg)
            .cursor(if self.hover_link.is_some() || map_held {
                gpui::CursorStyle::PointingHand
            } else {
                gpui::CursorStyle::IBeam
            })
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::clear_scrollback))
            .on_action(cx.listener(Self::scroll_page_up))
            .on_action(cx.listener(Self::scroll_page_down))
            .on_action(cx.listener(Self::scroll_to_top))
            .on_action(cx.listener(Self::scroll_to_bottom))
            .on_action(cx.listener(|this, _: &PreviousCommand, _, cx| this.jump_command(true, cx)))
            .on_action(cx.listener(|this, _: &NextCommand, _, cx| this.jump_command(false, cx)))
            .on_action(
                cx.listener(|this, _: &CopyCommandOutput, _, cx| this.copy_command_output(cx)),
            )
            .on_action(cx.listener(|this, _: &RerunCommand, _, cx| this.rerun_block(None, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousFailedCommand, _, cx| this.jump_failed(true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NextFailedCommand, _, cx| this.jump_failed(false, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleFold, _, cx| this.toggle_fold(None, cx)))
            .on_action(
                cx.listener(|this, _: &CopyCommandImage, _, cx| this.copy_block_image(None, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleAllFolds, _, cx| this.toggle_all_folds(cx)))
            .on_action(cx.listener(|this, _: &ShowHints, _, cx| {
                if this.hints.is_some() {
                    this.cancel_hints(cx);
                } else {
                    this.start_hints(cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !*over && this.link_tip.take().is_some() {
                    cx.notify();
                }
                if !*over && this.map_hover && !this.map_drag {
                    this.map_hover = false;
                    cx.notify();
                }
            }))
            .on_scroll_wheel(cx.listener(Self::scroll_wheel))
            .children(backdrop)
            .child(TerminalElement {
                view: cx.entity(),
                terminal: self.terminal.clone(),
                focused,
                cursor_on: self.cursor_on,
                orbit_cursor: matches!(
                    cx.global::<AppState>().settings.appearance.cursor_style,
                    univrs_core::settings::CursorShape::Orbit
                ),
                dim: self.dim_level.value,
                landing,
                sel_flash,
                keyed: self
                    .last_key
                    .is_some_and(|k| k.elapsed() < Duration::from_millis(250)),
                radius,
                preedit: self.preedit.clone(),
                search: self.search_matches.clone(),
                search_current: self.search_current,
                hover_link: self.hover_link.as_ref().map(|l| (l.0, l.1, l.2)),
                selected_block: self.selected_block,
                smooth_px: if self.smooth_at == display_offset {
                    self.smooth_px
                } else {
                    0.0
                },
                scroll_marks,
                folds,
                glide: cx.global::<AppState>().settings.appearance.cursor_glide,
                hints: self
                    .hints
                    .as_ref()
                    .map(|st| {
                        st.hints
                            .iter()
                            .filter(|h| h.label.starts_with(&st.typed))
                            .map(|h| super::element::HintPaint {
                                spans: h.target.spans.clone(),
                                label: h.label.clone(),
                                typed: st.typed.len(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .children(header)
            .children(map)
            .children(hairline)
            .children(size_hud)
            .children(new_output_pill)
            .children(link_tip)
            .when(self.hints.is_some(), |d| d.child(hint_bar(cx)))
            .when_some(bell, |d, left| {
                d.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |b, _, window, _| paint_bell(b, bell_from, left, accent, window),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
            })
    }
}

/// Backdrop pictures of panes that closed, waiting for a pane of the same
/// window to free them from the GPU atlas (dropping one doesn't).
static ORPHANED_BACKDROPS: std::sync::Mutex<
    Vec<(gpui::WindowId, std::sync::Arc<gpui::RenderImage>)>,
> = std::sync::Mutex::new(Vec::new());

impl Drop for TerminalView {
    fn drop(&mut self) {
        let Some(w) = self.backdrop_window else {
            return;
        };
        let mut images = std::mem::take(&mut self.backdrop_retired);
        images.extend(self.backdrop.take().map(|(.., i)| i));
        if let Ok(mut orphans) = ORPHANED_BACKDROPS.lock() {
            orphans.extend(images.into_iter().map(|i| (w, i)));
        }
    }
}
