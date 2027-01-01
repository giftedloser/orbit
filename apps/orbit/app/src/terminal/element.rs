//! GPU renderer for the terminal grid.
//!
//! Per frame: lock the grid just long enough to walk visible cells, build
//! merged background rects and word-sized text batches, then shape (GPUI's
//! line cache makes unchanged words free) and paint. Box/block glyphs are
//! drawn as geometry so borders connect at any line height.

use super::{
    boxdraw,
    marks::{self, Status},
    session::Terminal,
    view::TerminalView,
};
use crate::state::{hsla, AppState, Palette};
use gpui::{
    fill, outline, point, px, relative, size, App, Bounds, ElementId, ElementInputHandler, Entity,
    Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, GlobalElementId, Hsla, IntoElement,
    LayoutId, Pixels, Point, ShapedLine, SharedString, Size, Style, TextRun, UnderlineStyle,
    Window,
};
use orbit_vt::{Cell, Color as AnsiColor, CursorShape, Flags, Mode, Point as GridPoint};
use univrs_core::Rgb;

#[derive(Clone, Copy, Debug, Default)]
pub struct GridLayout {
    pub bounds: Bounds<Pixels>,
    /// Top-left of cell (0, 0).
    pub origin: Point<Pixels>,
    pub cell_w: Pixels,
    pub line_h: Pixels,
    pub cols: usize,
    pub lines: usize,
}

impl GridLayout {
    /// Grid cell (row, col) under a window position, clamped to the grid.
    pub fn cell_at(&self, pos: Point<Pixels>) -> (usize, usize, bool) {
        let x = (pos.x - self.origin.x) / self.cell_w;
        let y = (pos.y - self.origin.y) / self.line_h;
        let col = x.floor().clamp(0.0, (self.cols.max(1) - 1) as f32) as usize;
        let row = y.floor().clamp(0.0, (self.lines.max(1) - 1) as f32) as usize;
        let right_half = x.fract() >= 0.5;
        (row, col, right_half)
    }

    /// Lines to scroll at a time with a selection held at `y`: 0 over the
    /// text, positive above it (back in time), negative below.
    pub fn lines_past(&self, y: Pixels) -> i32 {
        let top = self.origin.y;
        let bottom = top + self.line_h * self.lines as f32;
        let step = |out: Pixels| 1 + ((out / self.line_h) as i32).clamp(0, 9);
        if self.lines == 0 || self.line_h <= px(0.) {
            0
        } else if y < top {
            step(top - y)
        } else if y >= bottom {
            -step(y - bottom)
        } else {
            0
        }
    }
}

pub struct TerminalElement {
    pub view: Entity<TerminalView>,
    pub terminal: Entity<Terminal>,
    pub focused: bool,
    pub cursor_on: bool,
    /// The Orbit cursor is chosen (drawn on empty cells; a plain block over
    /// a letter, so the letter stays readable).
    pub orbit_cursor: bool,
    /// How far the pane has faded for losing focus, 0..=1.
    pub dim: f32,
    /// A line a jump landed on, and how strongly it still glows.
    pub landing: Option<(i32, f32)>,
    /// The selection flashes (1 → 0) as it's copied.
    pub sel_flash: f32,
    /// The keyboard moved the cursor just now.
    pub keyed: bool,
    /// Pane corner radius, so overlays stay inside the rounded card.
    pub radius: f32,
    pub preedit: Option<String>,
    pub search: Vec<(GridPoint, GridPoint)>,
    pub search_current: Option<usize>,
    pub hover_link: Option<(usize, usize, usize)>,
    /// Command block picked with ⌘↑/⌘↓ (its prompt line).
    pub selected_block: Option<i32>,
    /// Sub-line scroll offset (pixels) for smooth trackpad scrolling.
    pub smooth_px: f32,
    /// Hint mode targets still in play.
    pub hints: Vec<HintPaint>,
    /// Collapsed blocks: their output lines aren't drawn.
    pub folds: Vec<marks::Fold>,
    /// Scrollbar ticks by grid line: 0 failed command, 1 search match,
    /// 2 current match.
    pub scroll_marks: Vec<(i32, u8)>,
    /// Ease the cursor between cells.
    pub glide: bool,
}

/// A hint target to draw: its cells and its label (`typed` chars of it
/// already entered).
pub struct HintPaint {
    pub spans: Vec<(usize, usize, usize)>,
    pub label: String,
    pub typed: usize,
}

pub struct Frame {
    layout: GridLayout,
    /// Command-block tints and gutter bars, painted under the text.
    block_tints: Vec<(Bounds<Pixels>, Hsla)>,
    block_bars: Vec<(Bounds<Pixels>, Hsla)>,
    /// Exit status / duration pills: (pill, text origin, text).
    block_badges: Vec<(Bounds<Pixels>, Hsla, Point<Pixels>, ShapedLine)>,
    bg_rects: Vec<(Bounds<Pixels>, Hsla)>,
    sel_rects: Vec<Bounds<Pixels>>,
    landing: Option<(Bounds<Pixels>, f32)>,
    comet: Option<([Point<Pixels>; 4], f32, f32)>,
    match_rects: Vec<(Bounds<Pixels>, bool)>,
    texts: Vec<(Point<Pixels>, ShapedLine)>,
    customs: Vec<(char, Bounds<Pixels>, Hsla)>,
    cursor: Option<CursorPaint>,
    preedit: Option<(Point<Pixels>, ShapedLine, Pixels)>,
    scrollbar: Option<Bounds<Pixels>>,
    scroll_ticks: Vec<(Bounds<Pixels>, Hsla)>,
    link_underline: Option<Bounds<Pixels>>,
    hint_spans: Vec<Bounds<Pixels>>,
    hint_labels: Vec<(Bounds<Pixels>, Point<Pixels>, ShapedLine)>,
    /// The grid line on each row, and the clickable fold chips.
    rows: Vec<i32>,
    fold_chips: Vec<(Bounds<Pixels>, i32)>,
    font_size: f32,
}

struct CursorPaint {
    bounds: Bounds<Pixels>,
    shape: CursorShape,
    color: Hsla,
    glyph: Option<(Point<Pixels>, ShapedLine)>,
    hollow: bool,
    orbit: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Style0 {
    fg: Rgb,
    bold: bool,
    italic: bool,
    underline: u8, // 0 none, 1 single, 2 double, 3 curly, 4 dotted/dashed
    underline_color: Option<Rgb>,
    strike: bool,
}

struct Batch {
    row: usize,
    col: usize,
    /// Cells in `text`.
    cells: usize,
    text: String,
    style: Style0,
    monospace: bool,
}

pub fn term_font(family: &str) -> Font {
    Font {
        family: SharedString::from(family.to_string()),
        features: FontFeatures::disable_ligatures(),
        fallbacks: Some(FontFallbacks::from_fonts(fallback_fonts())),
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    }
}

fn fallback_fonts() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        vec![
            "Menlo".into(),
            "Apple Symbols".into(),
            "Apple Color Emoji".into(),
        ]
    }
    #[cfg(windows)]
    {
        vec![
            "Cascadia Mono".into(),
            "Consolas".into(),
            "Segoe UI Symbol".into(),
            "Segoe UI Emoji".into(),
        ]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec!["DejaVu Sans Mono".into(), "Noto Color Emoji".into()]
    }
}

/// Cell metrics for a font/size/line-height.
pub fn cell_metrics(
    window: &mut Window,
    family: &str,
    font_size: f32,
    line_height: f32,
) -> (Pixels, Pixels) {
    let ts = window.text_system();
    let font_id = ts.resolve_font(&term_font(family));
    let w = ts
        .advance(font_id, px(font_size), 'm')
        .map(|s| s.width)
        .unwrap_or(px(font_size * 0.6));
    // Whole device pixels, so glyph edges, backgrounds and box drawing land
    // on the pixel grid (sharp on 1x displays, no seams between rows).
    let s = window.scale_factor().max(1.0);
    let w = px(((f32::from(w) * s).round() / s).max(1.0));
    let h = px(((font_size * line_height * s).round() / s).max(1.0));
    (w, h)
}

/// Palette entry `i` (256/257/258 are foreground/background/cursor): what
/// the program set with OSC 4/10/11/12, else the theme's.
fn palette_color(i: usize, colors: &[Option<orbit_vt::Rgb>], p: &Palette) -> Rgb {
    match colors.get(i).copied().flatten() {
        Some(c) => Rgb {
            r: c.r,
            g: c.g,
            b: c.b,
            a: 255,
        },
        None => match i {
            0..=255 => p.ansi[i],
            orbit_vt::COLOR_BACKGROUND => p.term_bg,
            orbit_vt::COLOR_CURSOR => p.cursor,
            _ => p.term_fg,
        },
    }
}

/// A cell's foreground colour. `bright`: draw the eight dark ANSI colours
/// as their bright versions (bold text, when that setting is on).
pub(super) fn resolve(
    color: AnsiColor,
    colors: &[Option<orbit_vt::Rgb>],
    p: &Palette,
    bright: bool,
) -> Rgb {
    match color {
        AnsiColor::Default => palette_color(orbit_vt::COLOR_FOREGROUND, colors, p),
        AnsiColor::Indexed(i) => {
            let i = i as usize;
            palette_color(if bright && i < 8 { i + 8 } else { i }, colors, p)
        }
        AnsiColor::Rgb(c) => Rgb {
            r: c.r,
            g: c.g,
            b: c.b,
            a: 255,
        },
    }
}

/// A cell's background colour.
pub(super) fn resolve_bg(color: AnsiColor, colors: &[Option<orbit_vt::Rgb>], p: &Palette) -> Rgb {
    match color {
        AnsiColor::Default => palette_color(orbit_vt::COLOR_BACKGROUND, colors, p),
        other => resolve(other, colors, p, false),
    }
}

/// A cell and where it is.
struct Indexed<'a> {
    point: GridPoint,
    cell: &'a Cell,
}

/// The colour smart highlighting gives a cell (`kind` from `row_kinds`).
pub(super) fn smart_rgb(kind: u8, fg: Rgb, p: &Palette) -> Rgb {
    use super::highlight::Kind;
    const KINDS: [Kind; 6] = [
        Kind::Good,
        Kind::Bad,
        Kind::Warn,
        Kind::Addr,
        Kind::Number,
        Kind::Dim,
    ];
    match KINDS[kind as usize - 1] {
        Kind::Good => p.ansi[2],
        Kind::Bad => p.ansi[1],
        Kind::Warn => p.ansi[3],
        Kind::Addr => p.ansi[4],
        Kind::Number => p.ansi[5],
        Kind::Dim => fg.mix(p.term_bg, 0.45),
    }
}

/// `ORBIT_TRACE_FRAMES=1`: every 120 frames, print how long building a
/// frame took (walking the grid, shaping text, laying out rectangles).
fn trace_frame(took: std::time::Duration, cells: usize) {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("ORBIT_TRACE_FRAMES").is_some()) {
        return;
    }
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    static TOTAL: AtomicU64 = AtomicU64::new(0);
    static WORST: AtomicU64 = AtomicU64::new(0);
    let micros = took.as_micros() as u64;
    TOTAL.fetch_add(micros, Relaxed);
    WORST.fetch_max(micros, Relaxed);
    if FRAMES.fetch_add(1, Relaxed) + 1 >= 120 {
        FRAMES.store(0, Relaxed);
        let (total, worst) = (TOTAL.swap(0, Relaxed), WORST.swap(0, Relaxed));
        eprintln!(
            "frames: {cells} cells, mean {:.2} ms, worst {:.2} ms over 120 frames",
            total as f64 / 120_000.0,
            worst as f64 / 1000.0
        );
    }
}

type BlockPaint = (
    Vec<(Bounds<Pixels>, Hsla)>,
    Vec<(Bounds<Pixels>, Hsla)>,
    Vec<(Bounds<Pixels>, Hsla, Point<Pixels>, ShapedLine)>,
    Vec<(Bounds<Pixels>, i32)>,
);

impl TerminalElement {
    /// Command blocks in view: a slim status bar in the left padding per
    /// block, a tint on the selected block, and a pill on the last line of
    /// blocks that failed or ran long.
    fn command_blocks(
        &self,
        layout: &GridLayout,
        rows: &[i32],
        p: &Palette,
        ts: &gpui::WindowTextSystem,
        font_size: f32,
        cx: &App,
    ) -> BlockPaint {
        let mut tints = Vec::new();
        let mut bars = Vec::new();
        let mut badges = Vec::new();
        let mut chips = Vec::new();
        let terminal = self.terminal.read(cx);
        let mut shell = terminal.shell.lock().map(|s| s.clone()).unwrap_or_default();
        let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
            return (tints, bars, badges, chips);
        };
        if !shell.integrated {
            return (tints, bars, badges, chips);
        }
        let term = terminal.term.lock();
        let (top, bottom) = (top, bottom);
        let last_line = term.lines() as i32 - 1;
        let mut found = marks::markers_in(&term, top, bottom);
        // When scrolled back, the block crossing the bottom edge gets its
        // status from the next prompt below.
        if bottom < last_line {
            let limit = (bottom + 2000).min(last_line);
            let mut l = bottom + 1;
            let mut hit = false;
            while l <= limit {
                if let Some(m) = marks::row_marker(&term, l) {
                    found.push((l, m));
                    hit = true;
                    break;
                }
                l += 1;
            }
            if !hit && limit < last_line {
                shell.running_since = None;
            }
        }
        if found.is_empty() {
            return (tints, bars, badges, chips);
        }
        let mut blocks = marks::blocks(&term, &found, last_line, &shell);
        // The block coming in from above the viewport ends where the first
        // visible prompt begins.
        let first = blocks[0];
        if first.prompt > top {
            blocks.insert(
                0,
                marks::Block {
                    prompt: top - 1,
                    input: top - 1,
                    end: first.prompt - 1,
                    status: found[0].1.prev,
                    ms: found[0].1.prev_ms,
                    running: false,
                },
            );
        }

        let pad_x = f32::from(layout.origin.x - layout.bounds.origin.x);
        let bar_w = 2.0;
        let bar_x = layout.bounds.origin.x + px(((pad_x - bar_w) / 2.0).max(1.0));
        let show_bars = pad_x >= 5.0;
        let row_y = |row: i32| layout.origin.y + layout.line_h * row as f32;
        let badge_size = (font_size * 0.8).max(9.0);
        let mono = term_font(&cx.global::<AppState>().settings.appearance.terminal_font);

        for b in &blocks {
            let first_row = rows.partition_point(|l| *l < b.prompt) as i32;
            let last_row = rows.partition_point(|l| *l <= b.end) as i32 - 1;
            if last_row < first_row {
                continue;
            }
            let selected = self.selected_block == Some(b.prompt);
            let color = if selected {
                Some(p.accent)
            } else if b.running {
                Some(p.accent.opacity(0.8))
            } else {
                match b.status {
                    Status::Ok => Some(p.ok.opacity(0.45)),
                    Status::Failed(_) => Some(p.err.opacity(0.85)),
                    Status::Unknown => None,
                }
            };
            let starts_here = b.prompt >= top;
            let y0 = row_y(first_row) + px(if starts_here { 2.0 } else { 0.0 });
            let y1 = row_y(last_row + 1) - px(2.0);
            if selected {
                tints.push((
                    Bounds::new(
                        point(layout.bounds.origin.x, row_y(first_row)),
                        size(
                            layout.bounds.size.width,
                            row_y(last_row + 1) - row_y(first_row),
                        ),
                    ),
                    p.accent_soft,
                ));
            }
            if let (true, Some(c)) = (show_bars, color) {
                if y1 > y0 {
                    bars.push((Bounds::new(point(bar_x, y0), size(px(bar_w), y1 - y0)), c));
                }
            }

            // Badge on the block's last line for failures and slow commands.
            let label = match (b.status, b.ms) {
                _ if b.running => None,
                (Status::Failed(code), Some(ms)) if ms >= 1000 => {
                    Some(format!("exit {code} · {}", marks::fmt_duration(ms)))
                }
                (Status::Failed(code), _) => Some(format!("exit {code}")),
                (Status::Ok, Some(ms)) if ms >= 3000 => Some(marks::fmt_duration(ms)),
                _ => None,
            };
            // A collapsed block shows what's hidden, on its command line.
            let fold = self.folds.iter().find(|f| f.input == b.input);
            let label = match (fold, label) {
                (Some(f), status) => {
                    let n = f.end - f.start + 1;
                    let what = format!("▸ {n} line{}", if n == 1 { "" } else { "s" });
                    Some(match status {
                        Some(s) => format!("{what} · {s}"),
                        None => what,
                    })
                }
                (None, status) => status,
            };
            let Some(label) = label else { continue };
            let badge_line = fold.map_or(b.end, |f| f.input);
            let Ok(end_row) = rows.binary_search(&badge_line) else {
                continue;
            };
            let end_row = end_row as i32;
            // Only where the line is empty on the right, never over output
            // (a fold's chip is the only way back, so it always shows).
            let need = label.chars().count() + 4;
            let cols = layout.cols;
            if need >= cols {
                continue;
            }
            let row = &term.grid()[badge_line];
            if fold.is_none() && (cols - need..cols).any(|c| !matches!(row[c].c, ' ' | '\0')) {
                continue;
            }
            let failed = matches!(b.status, Status::Failed(_));
            let fg = if failed { p.err } else { p.fg_dim };
            let run = TextRun {
                len: label.len(),
                font: mono.clone(),
                color: fg,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = ts.shape_line(SharedString::from(label), px(badge_size), &[run], None);
            let w = shaped.width + px(10.0);
            let h = (layout.line_h - px(4.0)).max(px(badge_size + 2.0));
            let right = layout.origin.x + layout.cell_w * cols as f32;
            let y = row_y(end_row) + (layout.line_h - h) / 2.0;
            let pill = Bounds::new(point(right - w, y), size(w, h));
            let bg = if fold.is_some() {
                p.panel_2
            } else if failed {
                p.err.opacity(0.12)
            } else {
                p.fg.opacity(0.06)
            };
            if let Some(f) = fold {
                chips.push((pill, f.input));
            }
            badges.push((pill, bg, point(pill.origin.x + px(5.0), y), shaped));
        }
        (tints, bars, badges, chips)
    }
}

impl IntoElement for TerminalElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let frame_started = std::time::Instant::now();
        let state = cx.global::<AppState>();
        let a = &state.settings.appearance;
        let p = state.palette.clone();
        let family = a.terminal_font.clone();
        let font_size = a.terminal_font_size;
        let bold_bright = a.bold_is_bright;
        let smart_highlight = state.settings.terminal.smart_highlight;
        let (cell_w, line_h) = cell_metrics(window, &family, font_size, a.line_height);
        let pad = Size {
            width: px(a.padding_x),
            height: px(a.padding_y),
        };

        let inner_w = (bounds.size.width - pad.width * 2.0).max(cell_w);
        let inner_h = (bounds.size.height - pad.height * 2.0).max(line_h);
        let cols = ((inner_w / cell_w).floor() as usize).max(2);
        let lines = ((inner_h / line_h).floor() as usize).max(1);
        let scale = window.scale_factor().max(1.0);
        let snap = |v: Pixels| px((f32::from(v) * scale).round() / scale);
        // Smooth scrolling: the whole grid slides down by a fraction of a line
        // and the next line of history is drawn (partly) above it.
        let smooth = snap(px(self.smooth_px.clamp(0.0, f32::from(line_h) - 0.01)));
        let shift: usize = (smooth > px(0.0)) as usize;
        let origin = point(
            snap(bounds.origin.x + pad.width),
            snap(bounds.origin.y + pad.height) + smooth,
        );
        let draw_origin = point(origin.x, origin.y - line_h * shift as f32);
        let layout = GridLayout {
            bounds,
            origin,
            cell_w,
            line_h,
            cols,
            lines,
        };

        let resized = self.terminal.update(cx, |t, _| {
            let before = t.dims;
            t.resize(super::session::Dims {
                cols,
                lines,
                cell_w: f32::from(cell_w),
                cell_h: f32::from(line_h),
            });
            before != t.dims
        });
        if resized {
            // Chrome (status bar, tab labels) rendered before this layout pass.
            window.refresh();
        }

        let base_font = term_font(&family);
        let cell_rect = |row: usize, col: usize, n: usize| {
            Bounds::new(
                point(
                    draw_origin.x + cell_w * col as f32,
                    draw_origin.y + line_h * row as f32,
                ),
                size(cell_w * n as f32, line_h),
            )
        };

        let term_bg = p.term_bg;
        let mut bg_rects: Vec<(Bounds<Pixels>, Hsla)> = Vec::new();
        let mut sel_rects: Vec<Bounds<Pixels>> = Vec::new();
        let mut batches: Vec<Batch> = Vec::with_capacity(lines * 8);
        let mut customs: Vec<(char, Bounds<Pixels>, Hsla)> = Vec::new();
        let mut cursor_info: Option<(usize, usize, CursorShape, char, Rgb, bool, Style0)> = None;
        let display_offset: usize;
        let hidden: Vec<(i32, i32)> = self.folds.iter().map(|f| (f.start, f.end)).collect();
        let row_lookup: Option<std::collections::HashMap<i32, i32>>;
        let visible: Vec<i32>;
        let history: usize;
        let mut link_line: Option<(usize, usize, usize)> = None;
        let mut smart_cache = self
            .view
            .update(cx, |v, _| std::mem::take(&mut v.smart_cache));

        {
            let terminal = self.terminal.read(cx);
            let term = terminal.term.lock();
            display_offset = term.grid().display_offset();
            let term_mode = term.mode();
            history = term.grid().history();
            let offset = display_offset as i32 + shift as i32;
            // Collapsed blocks: rows no longer line up with grid lines, so
            // walk the visible lines. Without folds this stays arithmetic.
            let bottom_line = lines as i32 - 1 - display_offset as i32;
            let map = (!hidden.is_empty()).then(|| {
                marks::row_map(bottom_line, term.grid().topmost(), lines + shift, &hidden)
            });
            row_lookup = map.as_ref().map(|m| {
                m.iter()
                    .enumerate()
                    .map(|(r, l)| (*l, r as i32))
                    .collect::<std::collections::HashMap<i32, i32>>()
            });
            let row_of = |line: i32| match &row_lookup {
                Some(m) => m.get(&line).copied().unwrap_or(-1),
                None => line + offset,
            };
            visible = match &map {
                Some(m) => m[shift.min(m.len())..].to_vec(),
                None => (0..lines as i32)
                    .map(|r| r - display_offset as i32)
                    .collect(),
            };
            // The history line peeking in above the viewport.
            let extra_line = -(display_offset as i32) - 1;
            let extra: Vec<Indexed> = if let Some(m) = &map {
                let n = cols.min(term.cols());
                m.iter()
                    .flat_map(|l| {
                        let row = &term.grid()[*l];
                        (0..n).map(move |c| Indexed {
                            point: GridPoint::new(*l, c),
                            cell: &row[c],
                        })
                    })
                    .collect()
            } else if shift == 1 && extra_line >= term.grid().topmost() {
                let row = &term.grid()[extra_line];
                (0..cols.min(term.cols()))
                    .map(|c| Indexed {
                        point: GridPoint::new(extra_line, c),
                        cell: &row[c],
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let rows_drawn = lines + shift;

            // Smart highlighting: classify each visible line once per frame.
            // Full-screen apps manage their own colours, so skip them.
            let mut smart: Vec<Option<std::rc::Rc<[u8]>>> = vec![None; rows_drawn];
            if smart_highlight && !term_mode.contains(Mode::ALT_SCREEN) {
                let grid = term.grid();
                let ncols = cols.min(term.cols());
                let first = (-(display_offset as i32) - shift as i32).max(grid.topmost());
                let last = (-(display_offset as i32) + lines as i32 - 1).min(grid.bottommost());
                let scan: Vec<i32> = match &map {
                    Some(m) => m.clone(),
                    None => (first..=last).collect(),
                };
                smart_cache.start_frame();
                for l in scan {
                    let Some(slot) = smart.get_mut(row_of(l) as usize) else {
                        continue;
                    };
                    let row = &grid[l];
                    *slot = smart_cache.row((0..ncols).map(|c| row[c].c));
                }
            }
            let smart_color = |kind: u8, fg: Rgb| smart_rgb(kind, fg, &p);
            let selection = term.selection_range();
            let colors = term.colors();
            let mode = term_mode;
            let cursor_shape = term.cursor_style().shape;
            // On the second half of a wide character the cursor covers the
            // character.
            let mut cursor_point = term.cursor_point();
            if cursor_point.col > 0
                && term.grid()[cursor_point.line][cursor_point.col]
                    .flags
                    .contains(Flags::WIDE_SPACER)
            {
                cursor_point.col -= 1;
            }
            let cursor_row = row_of(cursor_point.line);
            let cursor_col = cursor_point.col;
            // The rows in view, top to bottom.
            let view_top = -(display_offset as i32);
            let display_iter = (view_top..view_top + term.lines() as i32).flat_map(|line| {
                term.grid()[line]
                    .iter()
                    .enumerate()
                    .map(move |(col, cell)| Indexed {
                        point: GridPoint::new(line, col),
                        cell,
                    })
            });

            // Running background rect for the current row.
            let mut run_bg: Option<(usize, usize, usize, Rgb)> = None; // row, start, end, colour
            let mut run_sel: Option<(usize, usize, usize)> = None;
            let mut sel_runs: Vec<(usize, usize, usize)> = Vec::new();
            // Where each row's text ends, so a selection hugs it.
            let mut ink_end = vec![0usize; rows_drawn];
            let mut current: Option<Batch> = None;

            let flush_bg = |run: &mut Option<(usize, usize, usize, Rgb)>,
                            out: &mut Vec<(Bounds<Pixels>, Hsla)>| {
                if let Some((row, s, e, c)) = run.take() {
                    out.push((cell_rect(row, s, e - s), hsla(c)));
                }
            };
            let flush_sel = |run: &mut Option<(usize, usize, usize)>,
                             out: &mut Vec<(usize, usize, usize)>| {
                if let Some(r) = run.take() {
                    out.push(r);
                }
            };

            let live = if map.is_some() { 0 } else { usize::MAX };
            for indexed in extra.into_iter().chain(display_iter.take(live)) {
                let row_i = row_of(indexed.point.line);
                if row_i < 0 || row_i as usize >= rows_drawn {
                    continue;
                }
                let row = row_i as usize;
                let col = indexed.point.col;
                if col >= cols {
                    continue;
                }
                let cell = indexed.cell;
                let flags = cell.flags;

                if flags.contains(Flags::WIDE_SPACER) || flags.contains(Flags::LEADING_SPACER) {
                    // Background is covered by the wide char's own rect.
                    continue;
                }
                let width = if flags.contains(Flags::WIDE) { 2 } else { 1 };

                let bold = flags.contains(Flags::BOLD);
                let mut fg = resolve(cell.fg, colors, &p, bold && bold_bright);
                if cell.fg == AnsiColor::Default && !flags.contains(Flags::INVERSE) {
                    if let Some(&k) = smart[row]
                        .as_ref()
                        .and_then(|v| v.get(col))
                        .filter(|k| **k != 0)
                    {
                        fg = smart_color(k, fg);
                    }
                }
                let mut bg = resolve_bg(cell.bg, colors, &p);
                let bg_is_default = cell.bg == AnsiColor::Default;
                let mut paint_bg = !bg_is_default;
                if flags.contains(Flags::INVERSE) {
                    std::mem::swap(&mut fg, &mut bg);
                    paint_bg = true;
                }
                if flags.contains(Flags::DIM) {
                    fg = fg.mix(term_bg, 0.4);
                }

                // Backgrounds: merge contiguous same-colour cells.
                if paint_bg && bg != term_bg {
                    match &mut run_bg {
                        Some((r, _, e, c)) if *r == row && *e == col && *c == bg => {
                            *e = col + width
                        }
                        _ => {
                            flush_bg(&mut run_bg, &mut bg_rects);
                            run_bg = Some((row, col, col + width, bg));
                        }
                    }
                } else if run_bg.is_some_and(|(r, _, e, _)| r != row || e != col)
                    || run_bg.is_some()
                {
                    flush_bg(&mut run_bg, &mut bg_rects);
                }

                // Selection
                let point_g = GridPoint::new(indexed.point.line, col);
                if let Some(sel) = &selection {
                    if sel.contains(point_g) {
                        match &mut run_sel {
                            Some((r, _, e)) if *r == row && *e == col => *e = col + width,
                            _ => {
                                flush_sel(&mut run_sel, &mut sel_runs);
                                run_sel = Some((row, col, col + width));
                            }
                        }
                    } else {
                        flush_sel(&mut run_sel, &mut sel_runs);
                    }
                }

                let c = cell.c;
                let underline = if flags.contains(Flags::UNDERCURL) {
                    3
                } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
                    2
                } else if flags.intersects(Flags::DOTTED_UNDERLINE | Flags::DASHED_UNDERLINE) {
                    4
                } else if flags.contains(Flags::UNDERLINE) {
                    1
                } else {
                    0
                };
                let style = Style0 {
                    fg,
                    bold,
                    italic: flags.contains(Flags::ITALIC),
                    underline,
                    underline_color: term
                        .underline_color(cell)
                        .map(|uc| resolve(uc, colors, &p, false)),
                    strike: flags.contains(Flags::STRIKEOUT),
                };

                if row_i == cursor_row && col == cursor_col {
                    cursor_info = Some((row, col, cursor_shape, c, bg, width == 2, style));
                }

                let hidden = flags.contains(Flags::HIDDEN);
                let blank = c == ' ' || c == '\0' || hidden;
                if !blank {
                    ink_end[row] = ink_end[row].max(col + width);
                }
                let zerowidth: Option<&[char]> =
                    Some(term.zerowidth(cell)).filter(|z| !z.is_empty());

                if blank && underline == 0 && !style.strike {
                    if let Some(b) = current.take() {
                        batches.push(b);
                    }
                    continue;
                }

                if !hidden && boxdraw::is_custom(c) {
                    if let Some(b) = current.take() {
                        batches.push(b);
                    }
                    customs.push((c, cell_rect(row, col, width), hsla(fg)));
                    continue;
                }

                let ch = if blank { ' ' } else { c };
                let simple = width == 1 && zerowidth.is_none();
                let extend = current.as_ref().is_some_and(|b| {
                    b.monospace
                        && simple
                        && b.row == row
                        && b.style == style
                        && b.col + b.cells == col
                });
                if extend {
                    let b = current.as_mut().unwrap();
                    b.text.push(ch);
                    b.cells += 1;
                } else {
                    if let Some(b) = current.take() {
                        batches.push(b);
                    }
                    let mut text = String::new();
                    text.push(ch);
                    if let Some(z) = &zerowidth {
                        text.extend(z.iter());
                    }
                    current = Some(Batch {
                        row,
                        col,
                        cells: 1,
                        text,
                        style,
                        monospace: simple,
                    });
                    if !simple {
                        batches.push(current.take().unwrap());
                    }
                }
            }
            if let Some(b) = current.take() {
                batches.push(b);
            }
            flush_bg(&mut run_bg, &mut bg_rects);
            flush_sel(&mut run_sel, &mut sel_runs);
            sel_rects.extend(sel_runs.into_iter().map(|(row, start, end)| {
                let end = end.min(ink_end[row].max(start + 1));
                cell_rect(row, start, end - start)
            }));

            if mode.contains(Mode::SHOW_CURSOR) {
                // Cursor on an empty cell past the end of output still needs drawing.
                if cursor_info.is_none()
                    && cursor_row >= 0
                    && (cursor_row as usize) < rows_drawn
                    && cursor_col < cols
                {
                    cursor_info = Some((
                        cursor_row as usize,
                        cursor_col,
                        cursor_shape,
                        ' ',
                        term_bg,
                        false,
                        Style0 {
                            fg: p.term_fg,
                            bold: false,
                            italic: false,
                            underline: 0,
                            underline_color: None,
                            strike: false,
                        },
                    ));
                }
            } else {
                cursor_info = None;
            }

            if let Some((row, start, end)) = self.hover_link {
                if row < lines {
                    link_line = Some((row + shift, start, end));
                }
            }
        }

        self.view.update(cx, |v, _| v.smart_cache = smart_cache);

        // Shape text batches.
        let ts = window.text_system().clone();
        let fs = px(font_size);
        let make_font = |s: &Style0| {
            let mut f = base_font.clone();
            if s.bold {
                f.weight = FontWeight::BOLD;
            }
            if s.italic {
                f.style = FontStyle::Italic;
            }
            f
        };
        let make_run = |len: usize, s: &Style0, color: Hsla| TextRun {
            len,
            font: make_font(s),
            color,
            background_color: None,
            underline: (s.underline != 0).then(|| UnderlineStyle {
                color: Some(hsla(s.underline_color.unwrap_or(s.fg))),
                thickness: px(if s.underline == 2 { 2.0 } else { 1.0 }),
                wavy: s.underline == 3,
            }),
            strikethrough: s.strike.then(|| gpui::StrikethroughStyle {
                color: Some(color),
                thickness: px(1.0),
            }),
        };
        let mut texts = Vec::with_capacity(batches.len());
        for b in batches {
            let color = hsla(b.style.fg);
            let run = make_run(b.text.len(), &b.style, color);
            let force = b.monospace.then_some(cell_w);
            let shaped = ts.shape_line(SharedString::from(b.text), fs, &[run], force);
            texts.push((cell_rect(b.row, b.col, 1).origin, shaped));
        }

        // Cursor
        let cursor = cursor_info.map(|(row, col, shape, ch, under_bg, wide, style)| {
            let cell = cell_rect(row, col, if wide { 2 } else { 1 });
            let color = hsla(p.cursor);
            let hollow = !self.focused;
            let glyph =
                (shape == CursorShape::Block && !hollow && ch != ' ' && !boxdraw::is_custom(ch))
                    .then(|| {
                        // Text under a block cursor uses the cell background for contrast.
                        let text_color = if under_bg == term_bg {
                            hsla(term_bg)
                        } else {
                            hsla(under_bg)
                        };
                        let run = make_run(ch.len_utf8(), &style, text_color);
                        let mut s = String::new();
                        s.push(ch);
                        (
                            cell.origin,
                            ts.shape_line(SharedString::from(s), fs, &[run], Some(cell_w)),
                        )
                    });
            CursorPaint {
                bounds: cell,
                shape,
                color,
                glyph,
                hollow,
                orbit: self.orbit_cursor && shape == CursorShape::Block && matches!(ch, ' ' | '\0'),
            }
        });
        let cursor = cursor.map(|mut c| {
            if self.glide && self.focused && display_offset == 0 {
                let (pos, moving) = self.view.update(cx, |v, _| {
                    v.glide.step(c.bounds.origin, cell_w, line_h, self.keyed)
                });
                if moving {
                    c.bounds.origin = pos;
                    // The glyph belongs to the cell; show it once the cursor lands.
                    c.glyph = None;
                    window.request_animation_frame();
                }
            }
            c
        });

        let comet = self
            .view
            .update(cx, |v, _| {
                v.glide.comet_frame(f32::from(cell_w), f32::from(line_h))
            })
            .map(|(shape, strength)| {
                window.request_animation_frame();
                let [a, b, c, d] = shape.map(|(x, y)| point(px(x), px(y)));
                // CSS angle of travel: 0 is up, 90 is right.
                let angle = f32::from(b.y - a.y)
                    .atan2(f32::from(b.x - a.x))
                    .to_degrees()
                    + 90.0;
                ([a, b, c, d], strength, angle)
            });

        // IME pre-edit text, drawn over the cursor.
        let preedit = self
            .preedit
            .as_ref()
            .filter(|s| !s.is_empty())
            .and_then(|text| {
                let c = cursor.as_ref()?;
                let run = TextRun {
                    len: text.len(),
                    font: base_font.clone(),
                    color: p.fg,
                    background_color: None,
                    underline: Some(UnderlineStyle {
                        color: Some(p.accent),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    strikethrough: None,
                };
                let shaped = ts.shape_line(SharedString::from(text.clone()), fs, &[run], None);
                let w = shaped.width;
                Some((c.bounds.origin, shaped, w))
            });

        // Search matches (only those inside the viewport).
        let mut match_rects = Vec::new();
        for (i, (start, end)) in self.search.iter().enumerate() {
            let base = display_offset as i32 + shift as i32;
            let (s_row, e_row) = match &row_lookup {
                // Hidden in a collapsed block: nothing to highlight.
                Some(m) => match (m.get(&start.line), m.get(&end.line)) {
                    (Some(s), Some(e)) => (*s, *e),
                    _ => continue,
                },
                None => (start.line + base, end.line + base),
            };
            if e_row < 0 || s_row >= (lines + shift) as i32 {
                continue;
            }
            for r in s_row.max(0)..=e_row.min((lines + shift) as i32 - 1) {
                let c0 = if r == s_row { start.col } else { 0 };
                let c1 = if r == e_row { end.col + 1 } else { cols };
                if c1 > c0 {
                    match_rects.push((
                        cell_rect(r as usize, c0, c1 - c0),
                        Some(i) == self.search_current,
                    ));
                }
            }
        }

        let inset = 4.0 + self.radius * 0.6;
        let track_h = f32::from(bounds.size.height) - inset * 2.0;
        // Ticks along the track: where failures and matches sit in history.
        let mut scroll_ticks = Vec::new();
        if history > 0 && (display_offset > 0 || !self.search.is_empty()) {
            let total = (history + lines) as f32;
            let mut seen = std::collections::HashSet::new();
            for &(line, kind) in &self.scroll_marks {
                let frac = ((line + history as i32) as f32 / total).clamp(0.0, 1.0);
                let y = (frac * (track_h - 2.0)).round();
                // One tick per pixel row; the most important kind wins.
                if !seen.insert((y as i32, kind)) {
                    continue;
                }
                let color = match kind {
                    0 => p.err,
                    2 => p.accent,
                    _ => p.warn,
                };
                scroll_ticks.push((
                    Bounds::new(
                        point(bounds.right() - px(8.0), bounds.origin.y + px(inset + y)),
                        size(px(5.0), px(2.0)),
                    ),
                    color,
                ));
            }
        }
        let scrollbar = (display_offset > 0 && history > 0).then(|| {
            let total = (history + lines) as f32;
            let thumb_h = (lines as f32 / total * track_h).max(24.0);
            let pos = 1.0 - (display_offset as f32 / history as f32);
            let y = bounds.origin.y + px(inset) + px((track_h - thumb_h) * pos);
            Bounds::new(
                point(bounds.right() - px(6.0), y),
                size(px(3.0), px(thumb_h)),
            )
        });

        let (block_tints, block_bars, block_badges, fold_chips) =
            self.command_blocks(&layout, &visible, &p, &ts, font_size, cx);

        // Hint mode: tint each target, and a copper label over its start.
        let mut hint_spans = Vec::new();
        let mut hint_labels = Vec::new();
        for h in &self.hints {
            for &(row, s, e) in &h.spans {
                if row < lines && e > s {
                    hint_spans.push(cell_rect(row + shift, s, e - s));
                }
            }
            let Some(&(row, s, _)) = h.spans.first() else {
                continue;
            };
            if row >= lines {
                continue;
            }
            let mut font = base_font.clone();
            font.weight = FontWeight::BOLD;
            let typed = h.typed.min(h.label.len());
            let mut done = p.accent_fg;
            done.a = 0.4;
            let runs: Vec<TextRun> = [(typed, done), (h.label.len() - typed, p.accent_fg)]
                .into_iter()
                .filter(|(len, _)| *len > 0)
                .map(|(len, color)| TextRun {
                    len,
                    font: font.clone(),
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                })
                .collect();
            let shaped = ts.shape_line(SharedString::from(h.label.clone()), fs, &runs, None);
            // Cover whole cells so no stray glyph peeks out; centre the label.
            let n = h.label.chars().count().max(1);
            let cells = cell_rect(row + shift, s, n);
            let pill = Bounds::new(
                point(cells.origin.x, cells.origin.y + px(1.0)),
                size(cells.size.width, line_h - px(2.0)),
            );
            let x = cells.origin.x + (cells.size.width - shaped.width) / 2.0;
            hint_labels.push((pill, point(x, cells.origin.y), shaped));
        }

        let link_underline = link_line.map(|(row, s, e)| {
            let r = cell_rect(row, s, e - s);
            Bounds::new(
                point(r.origin.x, r.bottom() - px(2.0)),
                size(r.size.width, px(1.0)),
            )
        });

        let landing = self.landing.and_then(|(line, glow)| {
            let row = visible.iter().position(|l| *l == line)?;
            let r = cell_rect(row + shift, 0, cols);
            Some((r, glow))
        });

        trace_frame(frame_started.elapsed(), cols * lines);
        Frame {
            layout,
            landing,
            comet,
            block_tints,
            block_bars,
            block_badges,
            bg_rects,
            sel_rects,
            match_rects,
            texts,
            customs,
            cursor,
            preedit,
            scrollbar,
            scroll_ticks,
            link_underline,
            hint_spans,
            hint_labels,
            rows: visible,
            fold_chips,
            font_size,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let p = cx.global::<AppState>().palette.clone();
        let focus = self.view.read(cx).focus_handle.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );

        // Drags carry on outside the pane, where its own handlers go quiet.
        self.view
            .update(cx, |v, _| v.painted = std::time::Instant::now());
        let view = self.view.downgrade();
        window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, _, cx| {
            if phase == gpui::DispatchPhase::Capture {
                let _ = view.update(cx, |v, cx| v.drag_move(ev, cx));
            }
        });

        let line_h = frame.layout.line_h;
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for (b, c) in frame.bg_rects.drain(..) {
                window.paint_quad(fill(b, c));
            }
            for (b, c) in frame.block_tints.drain(..) {
                window.paint_quad(fill(b, c));
            }
            for (b, c) in frame.block_bars.drain(..) {
                window.paint_quad(fill(b, c).corner_radii(px(1.)));
            }
            if let Some((b, glow)) = frame.landing.take() {
                window.paint_quad(fill(
                    b,
                    gpui::linear_gradient(
                        90.,
                        gpui::linear_color_stop(p.accent.opacity(0.42 * glow), 0.),
                        gpui::linear_color_stop(p.accent.opacity(0.0), 0.75),
                    ),
                ));
            }
            let sel = hsla(p.selection);
            let sel = if self.sel_flash > 0.0 {
                crate::state::mix(sel, p.accent.opacity(0.75), self.sel_flash)
            } else {
                sel
            };
            let rows: Vec<(i32, f32, f32)> = frame
                .sel_rects
                .iter()
                .map(|b| {
                    (
                        (f32::from(b.origin.y) / f32::from(line_h)).round() as i32,
                        f32::from(b.left()),
                        f32::from(b.right()),
                    )
                })
                .collect();
            let shape = super::fx::ribbon(&rows);
            let round = |on: bool| px(if on { 3.5 } else { 0.0 });
            for (b, c) in frame.sel_rects.drain(..).zip(shape) {
                window.paint_quad(fill(b, sel).corner_radii(gpui::Corners {
                    top_left: round(c[0]),
                    top_right: round(c[1]),
                    bottom_right: round(c[2]),
                    bottom_left: round(c[3]),
                }));
            }
            let mut tint = p.accent;
            tint.a = 0.16;
            for b in &frame.hint_spans {
                window.paint_quad(fill(*b, tint));
            }
            for (b, current) in frame.match_rects.drain(..) {
                let c = if current { p.accent } else { p.warn };
                let mut bgc = c;
                bgc.a = if current { 0.45 } else { 0.22 };
                window.paint_quad(fill(b, bgc));
            }
            for (origin, line) in frame.texts.drain(..) {
                let _ = line.paint(origin, line_h, window, cx);
            }
            for (c, b, color) in frame.customs.drain(..) {
                if c == boxdraw::MARK {
                    boxdraw::paint_mark(b, color, window, cx);
                } else {
                    boxdraw::paint(c, b, color, frame.font_size, window);
                }
            }
            if let Some(b) = frame.link_underline {
                window.paint_quad(fill(b, p.accent));
            }
            for b in frame.hint_spans.drain(..) {
                let line = Bounds::new(
                    point(b.origin.x, b.bottom() - px(1.5)),
                    size(b.size.width, px(1.0)),
                );
                window.paint_quad(fill(line, p.accent));
            }

            if let Some((shape, strength, angle)) = frame.comet.take() {
                let mut path = gpui::PathBuilder::fill();
                path.move_to(shape[0]);
                path.line_to(shape[1]);
                path.line_to(shape[2]);
                path.line_to(shape[3]);
                path.close();
                if let Ok(path) = path.build() {
                    let color = hsla(p.cursor);
                    window.paint_path(
                        path,
                        gpui::linear_gradient(
                            angle,
                            gpui::linear_color_stop(color.opacity(0.0), 0.),
                            gpui::linear_color_stop(color.opacity(0.6 * strength), 1.),
                        ),
                    );
                }
            }

            if let Some(c) = frame.cursor.take() {
                if c.orbit {
                    // Never vanishes: the blink swaps to the orbit alone.
                    let icon = if c.hollow {
                        crate::ui::icons::Icon::CursorUnfocused
                    } else if self.cursor_on {
                        crate::ui::icons::Icon::CursorOn
                    } else {
                        crate::ui::icons::Icon::CursorOff
                    };
                    let _ = window.paint_svg(
                        c.bounds,
                        icon.path().into(),
                        gpui::TransformationMatrix::unit(),
                        c.color,
                        cx,
                    );
                } else if self.cursor_on || c.hollow {
                    let b = c.bounds;
                    match (c.shape, c.hollow) {
                        (_, true) => {
                            window.paint_quad(outline(b, c.color, gpui::BorderStyle::Solid))
                        }
                        (CursorShape::Beam, _) => window.paint_quad(fill(
                            Bounds::new(b.origin, size(px(2.0), b.size.height)),
                            c.color,
                        )),
                        (CursorShape::Underline, _) => window.paint_quad(fill(
                            Bounds::new(
                                point(b.origin.x, b.bottom() - px(2.0)),
                                size(b.size.width, px(2.0)),
                            ),
                            c.color,
                        )),
                        _ => {
                            window.paint_quad(fill(b, c.color));
                            if let Some((origin, glyph)) = c.glyph {
                                let _ = glyph.paint(origin, line_h, window, cx);
                            }
                        }
                    }
                }
            }

            if let Some((origin, shaped, w)) = frame.preedit.take() {
                window.paint_quad(fill(Bounds::new(origin, size(w, line_h)), p.panel_2));
                let _ = shaped.paint(origin, line_h, window, cx);
            }

            for (b, c) in frame.scroll_ticks.drain(..) {
                window.paint_quad(fill(b, c).corner_radii(px(1.)));
            }
            if let Some(b) = frame.scrollbar {
                window.paint_quad(fill(b, p.fg_faint).corner_radii(px(1.5)));
            }

            for (pill, color, origin, text) in frame.block_badges.drain(..) {
                window.paint_quad(fill(pill, color).corner_radii(px(4.)));
                let _ = text.paint(origin, pill.size.height, window, cx);
            }
            for (pill, origin, text) in frame.hint_labels.drain(..) {
                window.paint_quad(fill(pill, p.accent).corner_radii(px(3.)));
                let _ = text.paint(origin, line_h, window, cx);
            }

            if self.dim > 0.0 {
                let mut c = p.terminal;
                c.a = self.dim * if p.light { 0.28 } else { 0.38 };
                window.paint_quad(fill(bounds, c).corner_radii(px(self.radius)));
            }
        });

        let layout = frame.layout;
        let rows = std::mem::take(&mut frame.rows);
        let chips = std::mem::take(&mut frame.fold_chips);
        self.view.update(cx, |v, _| {
            v.layout = layout;
            v.rows = rows;
            v.fold_chips = chips;
        });

        static TRACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !TRACED.swap(true, std::sync::atomic::Ordering::Relaxed)
            && std::env::var_os("ORBIT_TRACE_STARTUP").is_some()
        {
            if let Some(t) = crate::STARTED.get() {
                eprintln!(
                    "startup: first terminal frame painted after {:.1} ms",
                    t.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
    }
}
