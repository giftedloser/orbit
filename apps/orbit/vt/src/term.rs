//! The terminal: what every escape sequence does to the screen.

use crate::{
    base64,
    cell::{Cell, Color, Flags, Rgb},
    event::{Event, Progress, ShellEvent},
    extra::{Extra, Extras, Hyperlink, PromptMark, Status},
    grid::{Anchor, Grid, Row, Scroll},
    mode::Mode,
    parser::{Params, Parser, Perform},
    selection::{Point, Selection, SelectionType},
    width::width,
};
use std::{borrow::Cow, ops::Range, sync::Arc};

/// Palette indices for the three colours that aren't in the 256.
pub const COLOR_FOREGROUND: usize = 256;
pub const COLOR_BACKGROUND: usize = 257;
pub const COLOR_CURSOR: usize = 258;
const COLOR_COUNT: usize = 259;

const TITLE_STACK_MAX: usize = 4096;
const KEYBOARD_STACK_MAX: usize = 4096;
/// Combining marks kept per cell. Past this they are dropped: a cell is one
/// glyph, and unbounded stacks are only ever an attack or a bug.
const MAX_ZEROWIDTH: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Beam,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CursorStyle {
    pub shape: CursorShape,
    pub blinking: bool,
}

/// Which way OSC 52 may move the clipboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Osc52 {
    Disabled,
    /// Programs may set the clipboard but never read it.
    #[default]
    OnlyCopy,
    OnlyPaste,
    CopyPaste,
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Rows of scrollback kept.
    pub scrollback: usize,
    pub default_cursor_style: CursorStyle,
    /// Characters that end a word for double-click selection.
    pub word_separators: String,
    /// Answer and track the kitty keyboard protocol.
    pub kitty_keyboard: bool,
    /// Which kitty keyboard flags the host can honour (1 disambiguate,
    /// 2 event types, 4 alternate keys, 8 all keys as escapes,
    /// 16 associated text). A program asking for more gets only these, and
    /// is told so when it asks what is in effect.
    pub kitty_keyboard_flags: u8,
    pub osc52: Osc52,
    /// Behave exactly like `alacritty_terminal` 0.26, known bugs and missing
    /// sequences included. This exists for the differential tests, which
    /// feed both engines unrestricted input and demand identical screens;
    /// every place it is consulted is a documented divergence. Never set it
    /// in an application.
    #[doc(hidden)]
    pub strict_oracle: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            scrollback: 10_000,
            default_cursor_style: CursorStyle::default(),
            word_separators: ",│`|:\"' ()[]{}<>\t".into(),
            kitty_keyboard: false,
            kitty_keyboard_flags: 0x1f,
            osc52: Osc52::default(),
            strict_oracle: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Charset {
    #[default]
    Ascii,
    /// DEC Special Character and Line Drawing.
    SpecialGraphics,
}

impl Charset {
    #[inline]
    fn map(self, c: char) -> char {
        match self {
            Charset::Ascii => c,
            Charset::SpecialGraphics => match c {
                '_' => ' ',
                '`' => '◆',
                'a' => '▒',
                'b' => '\u{2409}',
                'c' => '\u{240c}',
                'd' => '\u{240d}',
                'e' => '\u{240a}',
                'f' => '°',
                'g' => '±',
                'h' => '\u{2424}',
                'i' => '\u{240b}',
                'j' => '┘',
                'k' => '┐',
                'l' => '┌',
                'm' => '└',
                'n' => '┼',
                'o' => '⎺',
                'p' => '⎻',
                'q' => '─',
                'r' => '⎼',
                's' => '⎽',
                't' => '├',
                'u' => '┤',
                'v' => '┴',
                'w' => '┬',
                'x' => '│',
                'y' => '≤',
                'z' => '≥',
                '{' => 'π',
                '|' => '≠',
                '}' => '£',
                '~' => '·',
                _ => c,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cursor {
    /// Screen row, from the top.
    pub line: usize,
    pub col: usize,
    /// Colours and attributes the next character is written with.
    pub template: Cell,
    /// The last column was written; the next character wraps first.
    pub pending_wrap: bool,
    pub charsets: [Charset; 4],
}

impl Default for Cursor {
    fn default() -> Self {
        Cursor {
            line: 0,
            col: 0,
            template: Cell::BLANK,
            pending_wrap: false,
            charsets: [Charset::Ascii; 4],
        }
    }
}

/// One of the two screens (primary, alternate) with everything that is
/// swapped along with it.
struct Screen {
    grid: Grid,
    cursor: Cursor,
    saved: Cursor,
    keyboard_stack: Vec<u8>,
}

impl Screen {
    fn new(lines: usize, cols: usize, history: usize) -> Screen {
        Screen {
            grid: Grid::new(lines, cols, history),
            cursor: Cursor::default(),
            saved: Cursor::default(),
            keyboard_stack: Vec::new(),
        }
    }
}

/// What the shell integration marks have told us so far.
#[derive(Default)]
struct ShellTracker {
    /// Where the prompt began: screen row, and rows scrolled off by then.
    prompt_start: Option<(usize, u64)>,
    /// How the last command ended; goes into the next prompt's mark.
    last_done: Option<(Status, u64)>,
    /// When the running command started, in the clock's milliseconds.
    running_since: Option<u64>,
}

pub struct Term {
    parser: Parser,
    screen: Screen,
    inactive: Screen,
    mode: Mode,
    /// Scrolling region: screen rows, end exclusive.
    region: Range<usize>,
    tabs: Vec<bool>,
    active_charset: usize,
    /// The last character printed, for REP.
    last_char: Option<char>,
    title: Option<String>,
    title_stack: Vec<Option<String>>,
    colors: [Option<Rgb>; COLOR_COUNT],
    cursor_style: Option<CursorStyle>,
    extras: Extras,
    events: Vec<Event>,
    pub selection: Option<Selection>,
    config: Config,
    /// Cell size in pixels, for programs that ask.
    cell_px: (u16, u16),
    shell: ShellTracker,
    /// The secret Orbit's own shell hooks put in every OSC 133 mark. When
    /// set, marks without it are ignored, so output (a file you `cat`, an
    /// SSH server) cannot plant command blocks.
    shell_nonce: Option<String>,
    /// OSC 133 prompt marks (`A` or `B`) seen so far, with the nonce or
    /// without: enough to know a shell prompt has been drawn, never to act
    /// on what it says.
    prompts_seen: u64,
    /// Rows that have ever scrolled off the top of the primary screen. Never
    /// goes down, so `scrolled + line` names a row for as long as it lives.
    scrolled: u64,
    /// Milliseconds from some fixed point; times how long commands run.
    clock: fn() -> u64,
}

/// The default clock: time since the first call. Where there is no clock to
/// read (WebAssembly without a host), every command takes no time until the
/// host supplies one with [`Term::set_clock`].
fn monotonic_ms() -> u64 {
    #[cfg(not(target_family = "wasm"))]
    {
        use std::{sync::OnceLock, time::Instant};
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_millis() as u64
    }
    #[cfg(target_family = "wasm")]
    {
        0
    }
}

impl Term {
    pub fn new(config: Config, lines: usize, cols: usize) -> Term {
        let (lines, cols) = (lines.max(1), cols.max(2));
        let mut parser = Parser::new();
        parser.set_strict_oracle(config.strict_oracle);
        Term {
            parser,
            screen: Screen::new(lines, cols, config.scrollback),
            inactive: Screen::new(lines, cols, 0),
            mode: Mode::DEFAULT,
            region: 0..lines,
            tabs: default_tabs(cols),
            active_charset: 0,
            last_char: None,
            title: None,
            title_stack: Vec::new(),
            colors: [None; COLOR_COUNT],
            cursor_style: None,
            extras: Extras::default(),
            events: Vec::new(),
            selection: None,
            config,
            cell_px: (0, 0),
            shell: ShellTracker::default(),
            shell_nonce: None,
            prompts_seen: 0,
            scrolled: 0,
            clock: monotonic_ms,
        }
    }

    /// Accept OSC 133 marks only when they carry `nonce` (as
    /// `133;<kind>;nonce=<nonce>[;…]`). `None` or an empty string accepts
    /// every mark.
    pub fn set_shell_nonce(&mut self, nonce: Option<String>) {
        self.shell_nonce = nonce.filter(|n| !n.is_empty());
    }

    /// How many OSC 133 prompt marks (`A` or `B`) have arrived, counting
    /// ones without the nonce. Something that should stop once a shell
    /// prompt appears (typing a saved password) can watch this; a forged
    /// mark can only make it stop early.
    pub fn prompts_seen(&self) -> u64 {
        self.prompts_seen
    }

    /// Use `clock` (milliseconds, never going backwards) to time commands.
    pub fn set_clock(&mut self, clock: fn() -> u64) {
        self.clock = clock;
    }

    /// Feed output from the program.
    pub fn advance(&mut self, bytes: &[u8]) {
        let mut parser = std::mem::take(&mut self.parser);
        parser.advance(self, bytes);
        self.parser = parser;
        if self.extras.wants_gc() {
            self.collect_extras();
        }
    }

    /// Everything queued for the host since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    // ── reading the terminal ─────────────────────────────────────────────

    /// The grid on screen now (the alternate one while a full-screen program
    /// runs).
    #[inline]
    pub fn grid(&self) -> &Grid {
        &self.screen.grid
    }

    #[inline]
    pub fn cols(&self) -> usize {
        self.screen.grid.cols()
    }

    #[inline]
    pub fn lines(&self) -> usize {
        self.screen.grid.lines()
    }

    #[inline]
    pub fn history(&self) -> usize {
        self.screen.grid.history()
    }

    #[inline]
    pub fn cursor(&self) -> &Cursor {
        &self.screen.cursor
    }

    /// Where the cursor is, as a grid point.
    #[inline]
    pub fn cursor_point(&self) -> Point {
        Point::new(self.screen.cursor.line as i32, self.screen.cursor.col)
    }

    #[inline]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Colours the program overrode (OSC 4, 10, 11, 12). `None` entries use
    /// the theme.
    pub fn colors(&self) -> &[Option<Rgb>] {
        &self.colors
    }

    pub fn cursor_style(&self) -> CursorStyle {
        self.cursor_style
            .unwrap_or(self.config.default_cursor_style)
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn scroll_region(&self) -> Range<usize> {
        self.region.clone()
    }

    pub fn is_tabstop(&self, col: usize) -> bool {
        self.tabs.get(col).copied().unwrap_or(false)
    }

    /// Rows that have scrolled off the top of the primary screen, ever.
    pub fn scrolled(&self) -> u64 {
        self.scrolled
    }

    pub fn extras(&self) -> &Extras {
        &self.extras
    }

    /// The rare parts of `cell`, if it has any.
    #[inline]
    pub fn extra(&self, cell: &Cell) -> Option<&Extra> {
        cell.extra.is_some().then(|| self.extras.get(cell.extra))
    }

    /// Combining marks stacked on `cell`.
    #[inline]
    pub fn zerowidth(&self, cell: &Cell) -> &[char] {
        match self.extra(cell) {
            Some(e) => &e.zerowidth,
            None => &[],
        }
    }

    #[inline]
    pub fn hyperlink(&self, cell: &Cell) -> Option<&Arc<Hyperlink>> {
        self.extra(cell)?.hyperlink.as_ref()
    }

    #[inline]
    pub fn underline_color(&self, cell: &Cell) -> Option<Color> {
        self.extra(cell)?.underline_color
    }

    // ── driving the terminal from the host ───────────────────────────────

    pub fn set_config(&mut self, config: Config) {
        let primary = if self.mode.contains(Mode::ALT_SCREEN) {
            &mut self.inactive
        } else {
            &mut self.screen
        };
        primary.grid.set_max_history(config.scrollback);
        if !config.kitty_keyboard {
            self.screen.keyboard_stack.clear();
            self.inactive.keyboard_stack.clear();
            self.mode.remove(Mode::KITTY_KEYBOARD);
        }
        self.config = config;
    }

    /// Cell size in pixels, reported to programs that ask (`CSI 14 t`).
    pub fn set_cell_pixels(&mut self, width: u16, height: u16) {
        self.cell_px = (width, height);
    }

    pub fn scroll_display(&mut self, scroll: Scroll) {
        self.screen.grid.scroll_display(scroll);
    }

    pub fn clear_history(&mut self) {
        self.screen.grid.clear_history();
        self.selection = self
            .selection
            .take()
            .filter(|s| !s.intersects_lines(i32::MIN..0));
    }

    pub fn resize(&mut self, lines: usize, cols: usize) {
        let (lines, cols) = (lines.max(1), cols.max(2));
        let (old_lines, old_cols) = (self.lines(), self.cols());
        if lines == old_lines && cols == old_cols {
            return;
        }
        let alt = self.mode.contains(Mode::ALT_SCREEN);
        let old_history = self.history();
        for (screen, reflow) in [(&mut self.screen, !alt), (&mut self.inactive, alt)] {
            let mut anchor = Anchor {
                line: screen.cursor.line,
                col: screen.cursor.col,
                pending_wrap: screen.cursor.pending_wrap,
            };
            screen.grid.resize(lines, cols, reflow, &mut anchor);
            screen.cursor.line = anchor.line;
            screen.cursor.col = anchor.col;
            screen.cursor.pending_wrap = anchor.pending_wrap;
            screen.saved.line = screen.saved.line.min(lines - 1);
            screen.saved.col = screen.saved.col.min(cols - 1);
        }

        if cols != old_cols {
            self.selection = None;
            self.tabs.resize_with(cols, || false);
            for (col, tab) in self.tabs.iter_mut().enumerate().skip(old_cols) {
                *tab = col % 8 == 0;
            }
            // Prompt positions measured before the reflow no longer hold.
            self.shell.prompt_start = None;
        } else if let Some(sel) = self.selection.take() {
            let shift = self.history() as i32 - old_history as i32;
            let top = self.grid().topmost();
            self.selection = sel.rotate(i32::MIN / 2..i32::MAX / 2, shift, false, top, cols);
        }
        self.region = 0..lines;
    }

    // ── shell integration marks ──────────────────────────────────────────

    /// The prompt mark on `line`, with its column.
    pub fn mark_at(&self, line: i32) -> Option<(usize, PromptMark)> {
        let row = self.grid().get(line)?;
        row.iter().enumerate().find_map(|(col, cell)| {
            let mark = self.extra(cell)?.mark?;
            Some((col, mark))
        })
    }

    /// Every prompt mark in `lines` (inclusive), oldest first.
    pub fn marks_in(&self, top: i32, bottom: i32) -> Vec<(i32, PromptMark)> {
        (top.max(self.grid().topmost())..=bottom.min(self.grid().bottommost()))
            .filter_map(|l| self.mark_at(l).map(|(_, m)| (l, m)))
            .collect()
    }

    /// Collapse or expand the command block whose prompt mark is on `line`.
    pub fn set_folded(&mut self, line: i32, folded: bool) {
        let Some((col, _)) = self.mark_at(line) else {
            return;
        };
        let id = self.screen.grid[line][col].extra;
        let id = self.extras.update(id, |e| {
            if let Some(m) = e.mark.as_mut() {
                m.folded = folded;
            }
        });
        self.screen.grid[line][col].extra = id;
    }

    // ── text out ─────────────────────────────────────────────────────────

    pub fn selection_range(&self) -> Option<crate::selection::SelectionRange> {
        self.selection.as_ref()?.to_range(self)
    }

    pub fn selection_to_string(&self) -> Option<String> {
        let sel = self.selection.as_ref()?;
        let range = sel.to_range(self)?;
        let (start, end) = (range.start, range.end);
        Some(match sel.ty {
            SelectionType::Block => {
                let mut out = String::new();
                for line in start.line..end.line {
                    out += self
                        .line_to_string(line, start.col..end.col, start.col != 0)
                        .trim_end();
                    out.push('\n');
                }
                out += self
                    .line_to_string(end.line, start.col..end.col, true)
                    .trim_end();
                out
            }
            SelectionType::Lines => self.bounds_to_string(start, end) + "\n",
            _ => self.bounds_to_string(start, end),
        })
    }

    /// The text from `start` through `end`, with soft-wrapped rows joined
    /// and trailing blanks dropped.
    pub fn bounds_to_string(&self, start: Point, end: Point) -> String {
        let last = self.cols() - 1;
        let mut out = String::new();
        for line in start.line..=end.line {
            let from = if line == start.line { start.col } else { 0 };
            let to = if line == end.line { end.col } else { last };
            out += &self.line_to_string(line, from..to, line == end.line);
        }
        if out.ends_with('\n') {
            out.pop();
        }
        out
    }

    /// One row's text between two columns (`cols.end` inclusive).
    fn line_to_string(
        &self,
        line: i32,
        mut cols: Range<usize>,
        include_wrapped_wide: bool,
    ) -> String {
        let mut text = String::new();
        let Some(row) = self.grid().get(line) else {
            return text;
        };
        let width = self.cols();
        cols.start = cols.start.min(width - 1);
        let length = row.line_length().min(cols.end + 1);

        // A selection that starts on the second half of a wide character
        // takes the character.
        if row[cols.start].flags.contains(Flags::WIDE_SPACER) && cols.start > 0 {
            cols.start -= 1;
        }

        let mut tab_mode = false;
        for col in cols.start..length {
            let cell = &row[col];
            // A tab is stored once; the blanks it skipped are not text.
            if tab_mode {
                if self.tabs[col] || cell.c != ' ' {
                    tab_mode = false;
                } else {
                    continue;
                }
            }
            if cell.c == '\t' {
                tab_mode = true;
            }
            if !cell.flags.intersects(Flags::SPACERS) {
                text.push(cell.c);
                text.extend(self.zerowidth(cell));
            }
        }

        if cols.end >= width - 1
            && (length == 0 || !row[length - 1].flags.contains(Flags::WRAPLINE))
        {
            text.push('\n');
        }

        // The wide character that wrapped to the next row belongs with the
        // pad it left behind.
        if length == width
            && length >= 2
            && row[length - 1].flags.contains(Flags::LEADING_SPACER)
            && include_wrapped_wide
        {
            if let Some(next) = self.grid().get(line + 1) {
                text.push(next[0].c);
            }
        }
        text
    }

    fn is_word_separator(&self, cell: &Cell) -> bool {
        !cell.flags.intersects(Flags::WIDE | Flags::SPACERS)
            && self.config.word_separators.contains(cell.c)
    }

    /// Start of the word at `point`, following soft wraps backwards.
    pub fn word_start(&self, mut point: Point) -> Point {
        let grid = self.grid();
        let last = grid.cols() - 1;
        if self.is_word_separator(&grid[point.line][point.col]) {
            return point;
        }
        loop {
            let prev = if point.col > 0 {
                Point::new(point.line, point.col - 1)
            } else if point.line > grid.topmost() && grid[point.line - 1].wraps() {
                Point::new(point.line - 1, last)
            } else {
                return point;
            };
            if self.is_word_separator(&grid[prev.line][prev.col]) {
                return point;
            }
            point = prev;
        }
    }

    /// End of the word at `point`, following soft wraps forwards.
    pub fn word_end(&self, mut point: Point) -> Point {
        let grid = self.grid();
        let last = grid.cols() - 1;
        if self.is_word_separator(&grid[point.line][point.col]) {
            return point;
        }
        loop {
            let next = if point.col < last {
                Point::new(point.line, point.col + 1)
            } else if point.line < grid.bottommost() && grid[point.line].wraps() {
                Point::new(point.line + 1, 0)
            } else {
                return point;
            };
            if self.is_word_separator(&grid[next.line][next.col]) {
                return point;
            }
            point = next;
        }
    }

    /// First row of the logical line that `line` is part of.
    pub fn line_start(&self, mut line: i32) -> i32 {
        let grid = self.grid();
        while line > grid.topmost() && grid[line - 1].wraps() {
            line -= 1;
        }
        line
    }

    /// Last row of the logical line that `line` is part of.
    pub fn line_end(&self, mut line: i32) -> i32 {
        let grid = self.grid();
        while line < grid.bottommost() && grid[line].wraps() {
            line += 1;
        }
        line
    }

    // ── internals ────────────────────────────────────────────────────────

    #[inline]
    fn strict(&self) -> bool {
        self.config.strict_oracle
    }

    #[inline]
    fn bg(&self) -> Color {
        self.screen.cursor.template.bg
    }

    #[inline]
    fn cursor_row(&mut self) -> &mut Row {
        let line = self.screen.cursor.line;
        self.screen.grid.screen_mut(line)
    }

    fn reply(&mut self, text: String) {
        self.events.push(Event::PtyWrite(text));
    }

    /// Drop extras that no cell points at any more.
    fn collect_extras(&mut self) {
        let mut live = vec![false; self.extras.len()];
        let screens = [&self.screen, &self.inactive];
        for screen in screens {
            for row in screen.grid.rows() {
                for cell in row.iter() {
                    live[cell.extra.0 as usize] = true;
                }
            }
            live[screen.cursor.template.extra.0 as usize] = true;
            live[screen.saved.template.extra.0 as usize] = true;
        }
        let remap = self.extras.compact(&live);
        for screen in [&mut self.screen, &mut self.inactive] {
            for row in screen.grid.rows_mut() {
                for cell in row.iter_mut() {
                    if cell.extra.is_some() {
                        cell.extra = remap[cell.extra.0 as usize];
                    }
                }
            }
            for t in [&mut screen.cursor.template, &mut screen.saved.template] {
                t.extra = remap[t.extra.0 as usize];
            }
        }
    }

    /// One printable character, at the cursor.
    fn input(&mut self, c: char) {
        let Some(w) = width(c) else {
            return;
        };

        if w == 0 {
            // Stack it on the character before the cursor.
            let cursor = &self.screen.cursor;
            let mut col = cursor.col;
            if !cursor.pending_wrap {
                col = col.saturating_sub(1);
            }
            let line = cursor.line;
            let row = self.screen.grid.screen_mut(line);
            if row[col].flags.contains(Flags::WIDE_SPACER) {
                col = col.saturating_sub(1);
            }
            let id = row[col].extra;
            if self.extras.get(id).zerowidth.len() < MAX_ZEROWIDTH {
                let id = self.extras.update(id, |e| e.zerowidth.push(c));
                self.screen.grid.screen_mut(line)[col].extra = id;
                // Each mark leaves the shorter stack behind as garbage.
                if self.extras.wants_gc() {
                    self.collect_extras();
                }
            }
            return;
        }

        if self.screen.cursor.pending_wrap {
            self.wrapline();
        }

        let cols = self.cols();
        if self.mode.contains(Mode::INSERT) && self.screen.cursor.col + w < cols {
            let col = self.screen.cursor.col;
            let strict = self.strict();
            let row = self.cursor_row();
            for i in (col..cols - w).rev() {
                row.swap(i + w, i);
            }
            if !strict {
                unwrap_cells(&mut row[col..]);
            }
        }

        if w == 1 {
            self.write_at_cursor(c, Flags::empty());
        } else {
            if self.screen.cursor.col + 1 >= cols {
                if self.mode.contains(Mode::LINE_WRAP) {
                    // No room for both halves: pad, and take the next row.
                    self.write_at_cursor(' ', Flags::LEADING_SPACER);
                    self.wrapline();
                } else {
                    self.screen.cursor.pending_wrap = true;
                    return;
                }
            }
            self.write_at_cursor(c, Flags::WIDE);
            self.screen.cursor.col += 1;
            self.write_at_cursor(' ', Flags::WIDE_SPACER);
        }

        if self.screen.cursor.col + 1 < cols {
            self.screen.cursor.col += 1;
        } else {
            self.screen.cursor.pending_wrap = true;
        }
    }

    /// Put `c` in the cursor's cell with the current attributes plus
    /// `structural`, tidying up any wide character it lands on.
    #[inline]
    fn write_at_cursor(&mut self, c: char, structural: Flags) {
        let cursor = &self.screen.cursor;
        let c = cursor.charsets[self.active_charset].map(c);
        let (line, col) = (cursor.line, cursor.col);
        let mut cell = cursor.template;
        cell.c = c;
        cell.flags |= structural;

        let last = self.screen.grid.cols() - 1;
        let old = self.screen.grid.screen(line)[col].flags;
        if old.intersects(Flags::WIDE | Flags::WIDE_SPACER) {
            if old.contains(Flags::WIDE) && col < last {
                self.screen.grid.screen_mut(line)[col + 1]
                    .flags
                    .remove(Flags::WIDE_SPACER);
            } else if col > 0 {
                self.clear_wide(line, col - 1);
            }
            // The pad a wrapped wide character left on the row above.
            if col <= 1 && (line > 0 || self.screen.grid.history() > 0) {
                self.screen.grid[line as i32 - 1][last]
                    .flags
                    .remove(Flags::LEADING_SPACER);
            }
        }
        // A prompt mark stays when its character is written again unchanged.
        // That is what a repaint is: the same text, sent a second time.
        let was = self.screen.grid.screen(line)[col];
        if was.extra.is_some() && was.c == cell.c {
            if let Some(mark) = self.extras.get(was.extra).mark {
                cell.extra = self.extras.update(cell.extra, |e| e.mark = Some(mark));
            }
        }
        self.screen.grid.screen_mut(line).span_mut(col..col + 1)[0] = cell;
    }

    /// Turn the first half of a wide character back into a plain blank.
    fn clear_wide(&mut self, line: usize, col: usize) {
        let cell = &mut self.screen.grid.screen_mut(line)[col];
        cell.flags.remove(Flags::WIDE);
        cell.c = ' ';
        if cell.extra.is_some() {
            let id = cell.extra;
            let id = self.extras.update(id, |e| e.zerowidth.clear());
            self.screen.grid.screen_mut(line)[col].extra = id;
        }
    }

    /// Soft-wrap: mark the row as continuing and move to the next one.
    fn wrapline(&mut self) {
        if !self.mode.contains(Mode::LINE_WRAP) {
            return;
        }
        // The mark belongs on the row's last cell. A cursor that still
        // "needs to wrap" after being moved off it (the oracle allows this
        // after a tab or a restored cursor) starts a new line without one.
        let col = self.screen.cursor.col;
        if col + 1 == self.cols() || self.strict() {
            self.cursor_row().span_mut(col..col + 1)[0]
                .flags
                .insert(Flags::WRAPLINE);
        }
        if self.screen.cursor.line + 1 >= self.region.end {
            self.linefeed();
        } else {
            self.screen.cursor.line += 1;
        }
        self.screen.cursor.col = 0;
        self.screen.cursor.pending_wrap = false;
    }

    fn linefeed(&mut self) {
        let next = self.screen.cursor.line + 1;
        if next == self.region.end {
            self.scroll_up_from(self.region.start, 1);
        } else if next < self.lines() {
            self.screen.cursor.line += 1;
        }
    }

    fn reverse_index(&mut self) {
        if self.screen.cursor.line == self.region.start {
            self.scroll_down_from(self.region.start, 1);
        } else {
            self.screen.cursor.line = self.screen.cursor.line.saturating_sub(1);
        }
    }

    /// Scroll the rows from `origin` to the bottom of the scrolling region
    /// up by `n`.
    fn scroll_up_from(&mut self, origin: usize, n: usize) {
        let n = n.min(self.region.end.saturating_sub(self.region.start));
        if origin >= self.region.end || n == 0 {
            return;
        }
        let region = origin..self.region.end;
        let alt = self.mode.contains(Mode::ALT_SCREEN);
        if let Some(sel) = self.selection.take() {
            let grid = &self.screen.grid;
            let keeps = !alt && grid.max_history() > 0;
            // Scrollback that is already full loses its oldest rows.
            let top = grid.topmost() - if keeps { n as i32 } else { 0 };
            let top = top.max(-(grid.max_history() as i32));
            self.selection = sel.rotate(
                region.start as i32..region.end as i32,
                n as i32,
                keeps,
                top,
                grid.cols(),
            );
        }
        let bg = self.bg();
        let moved = self.screen.grid.scroll_up(region, n, bg);
        if !alt {
            self.scrolled += moved as u64;
        }
    }

    fn scroll_down_from(&mut self, origin: usize, n: usize) {
        if origin >= self.region.end {
            return;
        }
        let n = n
            .min(self.region.end - self.region.start)
            .min(self.region.end - origin);
        let region = origin..self.region.end;
        if let Some(sel) = self.selection.take() {
            let grid = &self.screen.grid;
            self.selection = sel.rotate(
                region.start as i32..region.end as i32,
                -(n as i32),
                false,
                grid.topmost(),
                grid.cols(),
            );
        }
        let bg = self.bg();
        self.screen.grid.scroll_down(region, n, bg);
    }

    /// Cursor addressing (CUP, VPA): rows count from the top of the
    /// scrolling region in origin mode.
    fn goto(&mut self, line: i32, col: usize) {
        let (offset, max) = if self.mode.contains(Mode::ORIGIN) {
            (self.region.start as i32, self.region.end as i32 - 1)
        } else {
            (0, self.lines() as i32 - 1)
        };
        let cursor = &mut self.screen.cursor;
        cursor.line = (line.saturating_add(offset)).min(max).max(0) as usize;
        cursor.col = col.min(self.screen.grid.cols() - 1);
        cursor.pending_wrap = false;
    }

    /// Move to an absolute screen row, staying inside the scrolling region
    /// if the cursor started in it (CUU, CUD, CNL, CPL).
    fn move_to_line(&mut self, line: i32, col: usize) {
        if self.strict() {
            // The oracle sends relative moves through `goto`, which adds the
            // origin offset a second time.
            return self.goto(line, col);
        }
        let cur = self.screen.cursor.line;
        let (top, bottom) = if self.region.contains(&cur) {
            (self.region.start as i32, self.region.end as i32 - 1)
        } else {
            (0, self.lines() as i32 - 1)
        };
        let cursor = &mut self.screen.cursor;
        cursor.line = line.clamp(top, bottom) as usize;
        cursor.col = col.min(self.screen.grid.cols() - 1);
        cursor.pending_wrap = false;
    }

    fn put_tab(&mut self, mut count: u16) {
        if self.screen.cursor.pending_wrap {
            self.wrapline();
            return;
        }
        let cols = self.cols();
        while self.screen.cursor.col < cols && count != 0 {
            count -= 1;
            // Remember the tab itself, so copying gives a tab back.
            let col = self.screen.cursor.col;
            let cell = &mut self.cursor_row().span_mut(col..col + 1)[0];
            if cell.c == ' ' {
                cell.c = '\t';
            }
            loop {
                if self.screen.cursor.col + 1 == cols {
                    break;
                }
                self.screen.cursor.col += 1;
                if self.tabs[self.screen.cursor.col] {
                    break;
                }
            }
        }
    }

    fn save_cursor(&mut self) {
        self.screen.saved = self.screen.cursor.clone();
    }

    fn restore_cursor(&mut self) {
        self.screen.cursor = self.screen.saved.clone();
        let (lines, cols) = (self.lines(), self.cols());
        let cursor = &mut self.screen.cursor;
        cursor.line = cursor.line.min(lines - 1);
        cursor.col = cursor.col.min(cols - 1);
    }

    fn swap_alt(&mut self) {
        if !self.mode.contains(Mode::ALT_SCREEN) {
            // The alternate screen starts where the primary's cursor is, and
            // empty.
            self.inactive.cursor = self.screen.cursor.clone();
            self.screen.saved = self.screen.cursor.clone();
            let lines = self.lines();
            let bg = self.bg();
            self.inactive.grid.reset_rows(0..lines, bg);
        }
        std::mem::swap(&mut self.screen, &mut self.inactive);
        self.mode ^= Mode::ALT_SCREEN;
        let flags = self.screen.keyboard_stack.last().copied().unwrap_or(0);
        self.mode.remove(Mode::KITTY_KEYBOARD);
        self.mode.insert(Mode::from_kitty_flags(flags));
        self.selection = None;
    }

    fn reset_state(&mut self) {
        if self.mode.contains(Mode::ALT_SCREEN) {
            std::mem::swap(&mut self.screen, &mut self.inactive);
        }
        self.active_charset = 0;
        self.cursor_style = None;
        for screen in [&mut self.screen, &mut self.inactive] {
            screen.grid.reset();
            screen.cursor = Cursor::default();
            screen.saved = Cursor::default();
            screen.keyboard_stack.clear();
        }
        self.region = 0..self.lines();
        self.tabs = default_tabs(self.cols());
        self.title_stack.clear();
        if self.title.take().is_some() && !self.strict() {
            self.events.push(Event::ResetTitle);
        }
        self.selection = None;
        self.mode = Mode::DEFAULT;
        self.shell = ShellTracker::default();
        self.events.push(Event::CursorStyleChanged);
    }

    /// DECSTR: back to defaults without touching the screen.
    fn soft_reset(&mut self) {
        self.mode
            .remove(Mode::INSERT | Mode::ORIGIN | Mode::APP_CURSOR | Mode::APP_KEYPAD);
        self.mode.insert(Mode::LINE_WRAP | Mode::SHOW_CURSOR);
        self.region = 0..self.lines();
        self.active_charset = 0;
        let cursor = &mut self.screen.cursor;
        cursor.template = Cell::BLANK;
        cursor.charsets = [Charset::Ascii; 4];
        cursor.pending_wrap = false;
        self.screen.saved = Cursor::default();
        self.cursor_style = None;
        self.events.push(Event::CursorStyleChanged);
    }

    fn set_region(&mut self, top: usize, bottom: Option<usize>) {
        let lines = self.lines();
        let bottom = bottom.unwrap_or(lines);
        if top >= bottom {
            return;
        }
        let start = (top - 1).min(lines);
        let end = bottom.min(lines);
        if start >= end && !self.strict() {
            return;
        }
        self.region = start..end;
        self.goto(0, 0);
    }

    fn set_title(&mut self, title: Option<String>) {
        self.title.clone_from(&title);
        self.events.push(match title {
            Some(t) => Event::Title(t),
            None => Event::ResetTitle,
        });
    }

    fn set_kitty(&mut self, flags: u8, how: u16) {
        let now = self.mode.kitty_flags();
        let new = match how {
            2 => now | flags,
            3 => now & !flags,
            _ => flags,
        };
        self.mode.remove(Mode::KITTY_KEYBOARD);
        self.mode.insert(Mode::from_kitty_flags(new));
        if !self.strict() {
            // `CSI =` changes the current stack entry. Keeping the mode only
            // in `self.mode` loses it after a nested push/pop or screen swap.
            match self.screen.keyboard_stack.last_mut() {
                Some(current) => *current = new,
                None => self.screen.keyboard_stack.push(new),
            }
        }
    }

    fn apply_kitty(&mut self, flags: u8) {
        self.mode.remove(Mode::KITTY_KEYBOARD);
        self.mode.insert(Mode::from_kitty_flags(flags));
    }

    // ── erasing and editing ──────────────────────────────────────────────

    fn erase_cells(&mut self, cols: Range<usize>) {
        let bg = self.bg();
        self.cursor_row()[cols].fill(Cell::blank(bg));
    }

    fn insert_blank(&mut self, count: usize) {
        let cols = self.cols();
        let col = self.screen.cursor.col;
        let count = count.min(cols - col);
        let bg = self.bg();
        let strict = self.strict();
        let row = self.cursor_row();
        row.copy_within(col..cols - count, col + count);
        row[col..col + count].fill(Cell::blank(bg));
        if !strict {
            unwrap_cells(&mut row[col..]);
        }
    }

    fn delete_chars(&mut self, count: usize) {
        let cols = self.cols();
        let col = self.screen.cursor.col;
        let bg = self.bg();
        if self.strict() {
            // The oracle clamps to the row's width, not to what is right of
            // the cursor, and so can erase cells to the cursor's left.
            let count = count.min(cols);
            let end = (col + count).min(cols - 1);
            let row = self.cursor_row();
            for offset in 0..cols - end {
                row.swap(col + offset, end + offset);
            }
            row[cols - count..].fill(Cell::blank(bg));
            return;
        }
        let count = count.min(cols - col);
        let row = self.cursor_row();
        row.copy_within(col + count.., col);
        row[cols - count..].fill(Cell::blank(bg));
        unwrap_cells(&mut row[col..]);
    }

    fn clear_line(&mut self, mode: u16) {
        let cols = self.cols();
        let cursor = &self.screen.cursor;
        let range = match mode {
            0 if cursor.pending_wrap => return,
            0 => cursor.col..cols,
            1 => 0..cursor.col + 1,
            2 => 0..cols,
            _ => return,
        };
        self.erase_cells(range);
        let line = self.screen.cursor.line as i32;
        self.drop_selection_on(line..line + 1);
    }

    fn clear_screen(&mut self, mode: u16) {
        let lines = self.lines();
        let cols = self.cols();
        let bg = self.bg();
        let (line, col) = (self.screen.cursor.line, self.screen.cursor.col);
        match mode {
            0 => {
                self.erase_cells(col..cols);
                self.screen.grid.reset_rows(line + 1..lines, bg);
                self.drop_selection_on(line as i32..lines as i32);
            }
            1 => {
                // The oracle forgets the first row when the cursor is on the
                // second.
                if line > 1 || (line == 1 && !self.strict()) {
                    self.screen.grid.reset_rows(0..line, bg);
                }
                self.erase_cells(0..(col + 1).min(cols));
                self.drop_selection_on(0..line as i32 + 1);
            }
            2 => {
                if self.mode.contains(Mode::ALT_SCREEN) {
                    self.screen.grid.reset_rows(0..lines, bg);
                } else {
                    // What is on screen moves into scrollback rather than
                    // being destroyed.
                    let used = (0..lines)
                        .rev()
                        .find(|&l| !self.row_is_clear(l))
                        .map_or(0, |l| l + 1);
                    // The oracle scrolls one row even when there is nothing
                    // on screen and nothing above it.
                    let used = if used == 0 && self.strict() && self.history() == 0 {
                        1
                    } else {
                        used
                    };
                    let moved = self.screen.grid.clear_viewport(used, bg);
                    self.scrolled += moved as u64;
                }
                self.selection = None;
            }
            3 if self.history() > 0 => {
                self.screen.grid.clear_history();
                self.drop_selection_on(i32::MIN..0);
            }
            _ => {}
        }
    }

    /// Is there nothing to keep on screen row `line`?
    fn row_is_clear(&self, line: usize) -> bool {
        let row = self.screen.grid.screen(line);
        if !self.strict() {
            return row.is_clear();
        }
        // The oracle only counts combining marks as content, so a blank
        // under a hyperlink or with an underline colour is empty to it.
        row.iter().all(|cell| {
            let plain = Cell {
                extra: crate::cell::ExtraId::NONE,
                ..*cell
            };
            plain.is_empty() && self.zerowidth(cell).is_empty()
        })
    }

    fn drop_selection_on(&mut self, lines: Range<i32>) {
        self.selection = self.selection.take().filter(|s| !s.intersects_lines(lines));
    }

    fn decaln(&mut self) {
        for line in 0..self.lines() {
            self.screen.grid.screen_mut(line).fill(Cell {
                c: 'E',
                ..Cell::BLANK
            });
        }
    }

    // ── modes ────────────────────────────────────────────────────────────

    fn set_private_mode(&mut self, mode: u16, on: bool) {
        match mode {
            1 => self.mode.set(Mode::APP_CURSOR, on),
            3 => {
                // 132-column mode: no resize, but its side effects happen.
                self.set_region(1, None);
                let (lines, bg) = (self.lines(), self.bg());
                self.screen.grid.reset_rows(0..lines, bg);
            }
            6 => {
                self.mode.set(Mode::ORIGIN, on);
                if on {
                    self.goto(0, 0);
                }
            }
            7 => self.mode.set(Mode::LINE_WRAP, on),
            12 => {
                let mut style = self.cursor_style();
                style.blinking = on;
                self.cursor_style = Some(style);
                self.events.push(Event::CursorStyleChanged);
            }
            25 => self.mode.set(Mode::SHOW_CURSOR, on),
            1000 | 1002 | 1003 => {
                let bit = match mode {
                    1000 => Mode::MOUSE_REPORT_CLICK,
                    1002 => Mode::MOUSE_DRAG,
                    _ => Mode::MOUSE_MOTION,
                };
                if on {
                    // Mouse protocols replace each other.
                    self.mode.remove(Mode::MOUSE_MODE);
                    self.mode.insert(bit);
                } else {
                    self.mode.remove(bit);
                }
                self.events.push(Event::MouseModeChanged);
            }
            1004 => self.mode.set(Mode::FOCUS_IN_OUT, on),
            1005 => {
                if on {
                    self.mode.remove(Mode::SGR_MOUSE);
                }
                self.mode.set(Mode::UTF8_MOUSE, on);
            }
            1006 => {
                if on {
                    self.mode.remove(Mode::UTF8_MOUSE);
                }
                self.mode.set(Mode::SGR_MOUSE, on);
            }
            1007 => self.mode.set(Mode::ALTERNATE_SCROLL, on),
            1042 => self.mode.set(Mode::URGENCY_HINTS, on),
            47 | 1047 if self.strict() => {}
            47 | 1047 | 1049 => {
                if on != self.mode.contains(Mode::ALT_SCREEN) {
                    self.swap_alt();
                }
            }
            2004 => self.mode.set(Mode::BRACKETED_PASTE, on),
            2026 => self.mode.set(Mode::SYNC_UPDATE, on),
            _ => {}
        }
    }

    fn report_private_mode(&mut self, mode: u16) {
        let flag = |m: Mode| if self.mode.contains(m) { 1 } else { 2 };
        let state = match mode {
            1 => flag(Mode::APP_CURSOR),
            6 => flag(Mode::ORIGIN),
            7 => flag(Mode::LINE_WRAP),
            12 => {
                if self.cursor_style().blinking {
                    1
                } else {
                    2
                }
            }
            25 => flag(Mode::SHOW_CURSOR),
            1000 => flag(Mode::MOUSE_REPORT_CLICK),
            1002 => flag(Mode::MOUSE_DRAG),
            1003 => flag(Mode::MOUSE_MOTION),
            1004 => flag(Mode::FOCUS_IN_OUT),
            1005 => flag(Mode::UTF8_MOUSE),
            1006 => flag(Mode::SGR_MOUSE),
            1007 => flag(Mode::ALTERNATE_SCROLL),
            1042 => flag(Mode::URGENCY_HINTS),
            1049 => flag(Mode::ALT_SCREEN),
            47 | 1047 if !self.strict() => flag(Mode::ALT_SCREEN),
            2004 => flag(Mode::BRACKETED_PASTE),
            2026 if self.strict() => 2,
            2026 => flag(Mode::SYNC_UPDATE),
            _ => 0,
        };
        if mode == 12 && self.strict() {
            // Asking pins the style, as the oracle does.
            self.cursor_style = Some(self.cursor_style());
        }
        self.reply(format!("\x1b[?{mode};{state}$y"));
    }

    fn report_mode(&mut self, mode: u16) {
        let state = match mode {
            4 => 2 - self.mode.contains(Mode::INSERT) as u8,
            20 => 2 - self.mode.contains(Mode::LINE_FEED_NEW_LINE) as u8,
            _ => 0,
        };
        self.reply(format!("\x1b[{mode};{state}$y"));
    }

    // ── SGR ──────────────────────────────────────────────────────────────

    fn sgr(&mut self, params: &Params) {
        let mut i = 0;
        while let Some(group) = params.group(i) {
            i += 1;
            let t = &mut self.screen.cursor.template;
            match group {
                [0] => {
                    t.fg = Color::Default;
                    t.bg = Color::Default;
                    t.flags = Flags::empty();
                    self.set_underline_color(None);
                }
                [1] => t.flags.insert(Flags::BOLD),
                [2] => t.flags.insert(Flags::DIM),
                [3] => t.flags.insert(Flags::ITALIC),
                [4, 0] => t.flags.remove(Flags::ALL_UNDERLINES),
                [4, kind @ 2..=5] => {
                    t.flags.remove(Flags::ALL_UNDERLINES);
                    t.flags.insert(match kind {
                        2 => Flags::DOUBLE_UNDERLINE,
                        3 => Flags::UNDERCURL,
                        4 => Flags::DOTTED_UNDERLINE,
                        _ => Flags::DASHED_UNDERLINE,
                    });
                }
                [4, ..] => {
                    t.flags.remove(Flags::ALL_UNDERLINES);
                    t.flags.insert(Flags::UNDERLINE);
                }
                [7] => t.flags.insert(Flags::INVERSE),
                [8] => t.flags.insert(Flags::HIDDEN),
                [9] => t.flags.insert(Flags::STRIKEOUT),
                [21] => t.flags.remove(Flags::BOLD),
                [22] => t.flags.remove(Flags::DIM_BOLD),
                [23] => t.flags.remove(Flags::ITALIC),
                [24] => t.flags.remove(Flags::ALL_UNDERLINES),
                [27] => t.flags.remove(Flags::INVERSE),
                [28] => t.flags.remove(Flags::HIDDEN),
                [29] => t.flags.remove(Flags::STRIKEOUT),
                [n @ 30..=37] => t.fg = Color::Indexed((n - 30) as u8),
                [39] => t.fg = Color::Default,
                [n @ 40..=47] => t.bg = Color::Indexed((n - 40) as u8),
                [49] => t.bg = Color::Default,
                [59] => self.set_underline_color(None),
                [n @ 90..=97] => t.fg = Color::Indexed((n - 90 + 8) as u8),
                [n @ 100..=107] => t.bg = Color::Indexed((n - 100 + 8) as u8),
                [which @ (38 | 48 | 58), rest @ ..] => {
                    let which = *which;
                    let color = if rest.is_empty() {
                        // `38;2;r;g;b`: the colour is in the parameters that
                        // follow, which are used up whether or not they
                        // made a colour.
                        let mut values = std::iter::from_fn(|| {
                            let v = params.raw(i);
                            if v.is_some() {
                                i += 1;
                            }
                            v
                        });
                        parse_sgr_color(&mut values)
                    } else {
                        // `38:2:r:g:b`, or with a colour space id before r.
                        let skip = if rest.len() > 4 { 2 } else { 1 };
                        let mut values =
                            std::iter::once(rest[0]).chain(rest[skip..].iter().copied());
                        parse_sgr_color(&mut values)
                    };
                    if let Some(color) = color {
                        match which {
                            38 => self.screen.cursor.template.fg = color,
                            48 => self.screen.cursor.template.bg = color,
                            _ => self.set_underline_color(Some(color)),
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn set_underline_color(&mut self, color: Option<Color>) {
        let id = self.screen.cursor.template.extra;
        if color.is_none() && id.is_none() {
            return;
        }
        self.screen.cursor.template.extra = self.extras.update(id, |e| e.underline_color = color);
    }

    fn set_hyperlink(&mut self, link: Option<Hyperlink>) {
        let id = self.screen.cursor.template.extra;
        if link.is_none() && id.is_none() {
            return;
        }
        self.screen.cursor.template.extra =
            self.extras.update(id, |e| e.hyperlink = link.map(Arc::new));
    }

    // ── OSC ──────────────────────────────────────────────────────────────

    fn set_color(&mut self, index: usize, color: Option<Rgb>) {
        if let Some(slot) = self.colors.get_mut(index) {
            *slot = color;
        }
    }

    fn osc_color(&mut self, prefix: String, index: usize, spec: &[u8], terminator: &'static str) {
        if let Some(color) = parse_color(spec) {
            self.set_color(index, Some(color));
        } else if spec == b"?" {
            self.events.push(Event::ColorRequest {
                index,
                prefix,
                terminator,
            });
        }
    }

    fn osc52(&mut self, params: &[&[u8]], terminator: &'static str) {
        if params.len() < 3 {
            return;
        }
        let clipboard = *params[1].first().unwrap_or(&b'c');
        if !matches!(clipboard, b'c' | b'p' | b's') {
            return;
        }
        if params[2] == b"?" {
            if matches!(self.config.osc52, Osc52::OnlyPaste | Osc52::CopyPaste) {
                self.events.push(Event::ClipboardLoad {
                    clipboard,
                    terminator,
                });
            }
        } else if matches!(self.config.osc52, Osc52::OnlyCopy | Osc52::CopyPaste) {
            if let Some(text) = base64::decode(params[2]).and_then(|b| String::from_utf8(b).ok()) {
                self.events.push(Event::ClipboardStore(text));
            }
        }
    }

    /// OSC 133: the shell tells us where prompts and commands begin and end.
    fn osc133(&mut self, payload: &str) {
        if let Some(dir) = payload.strip_prefix("P;cwd=") {
            let dir = (!dir.is_empty()).then(|| dir.to_string());
            self.events.push(Event::Shell(ShellEvent::Cwd(dir)));
            return;
        }
        let mut parts = payload.split(';');
        match parts.next().unwrap_or("") {
            "A" => {
                self.shell.prompt_start = Some((self.screen.cursor.line, self.scrolled));
                self.events.push(Event::Shell(ShellEvent::PromptStart));
            }
            "B" => {
                let up = self.shell.prompt_start.map_or(0, |(line, scrolled)| {
                    let moved = (self.scrolled - scrolled) as i64;
                    (self.screen.cursor.line as i64 - line as i64 + moved).max(0) as u32
                });
                let (prev, prev_ms) = match self.shell.last_done {
                    Some((status, ms)) => (status, Some(ms)),
                    None => (Status::Unknown, None),
                };
                self.place_mark(PromptMark {
                    up,
                    prev,
                    prev_ms,
                    folded: false,
                });
                self.events.push(Event::Shell(ShellEvent::PromptEnd));
            }
            "C" => {
                self.shell.running_since = Some((self.clock)());
                self.shell.last_done = None;
                self.events.push(Event::Shell(ShellEvent::CommandStart));
            }
            "D" => {
                // `D` with no `C` before it is the first prompt, or an empty
                // command line: nothing ran.
                let Some(start) = self.shell.running_since.take() else {
                    return;
                };
                let status = match parts.next().and_then(|c| c.trim().parse::<i32>().ok()) {
                    Some(0) | None => Status::Ok,
                    Some(code) => Status::Failed(code),
                };
                let ms = (self.clock)().saturating_sub(start);
                self.shell.last_done = Some((status, ms));
                self.events
                    .push(Event::Shell(ShellEvent::CommandEnd { status, ms }));
            }
            _ => {}
        }
    }

    /// Leave a prompt mark on the last cell the prompt wrote.
    fn place_mark(&mut self, mark: PromptMark) {
        let cursor = &self.screen.cursor;
        let line = cursor.line;
        let before = if !cursor.pending_wrap && cursor.col > 0 {
            cursor.col - 1
        } else {
            cursor.col
        };
        // The prompt's last visible character, not the space after it: a
        // blank is the first thing an "erase to end of line" takes, and
        // console hosts that repaint the screen (Windows, on every resize)
        // erase the ends of lines freely.
        let row = self.screen.grid.screen(line);
        let col = (0..=before)
            .rev()
            .find(|&c| {
                !matches!(row[c].c, ' ' | '\t') || row[c].flags.intersects(Flags::WIDE_SPACER)
            })
            .unwrap_or(before);
        // One mark per row: a prompt drawn again replaces the old one.
        for c in 0..row.len() {
            let id = self.screen.grid.screen(line)[c].extra;
            if id.is_some() && self.extras.get(id).mark.is_some() {
                let id = self.extras.update(id, |e| e.mark = None);
                self.screen.grid.screen_mut(line)[c].extra = id;
            }
        }
        let id = self.screen.grid.screen(line)[col].extra;
        let id = self.extras.update(id, |e| e.mark = Some(mark));
        self.screen.grid.screen_mut(line)[col].extra = id;
    }
}

impl Term {
    /// Check everything that must be true of a terminal no matter what it
    /// was fed: sizes agree, the cursor and scrolling region are on screen,
    /// every cell's handle resolves, and marks that belong on a row's last
    /// cell are nowhere else. The fuzz tests call this after every case.
    pub fn validate(&self) -> Result<(), String> {
        let grid = self.grid();
        let (lines, cols) = (self.lines(), self.cols());
        let fail = |what: String| Err(what);
        if lines < 1 || cols < 2 {
            return fail(format!("size {lines}x{cols}"));
        }
        if grid.total_lines() != grid.history() + lines {
            return fail("row count and history disagree".into());
        }
        if grid.display_offset() > grid.history() {
            return fail(format!(
                "scrolled back {} of {}",
                grid.display_offset(),
                grid.history()
            ));
        }
        let cursor = self.cursor();
        if cursor.line >= lines || cursor.col >= cols {
            return fail(format!(
                "cursor at ({}, {}) on {lines}x{cols}",
                cursor.line, cursor.col
            ));
        }
        if self.region.start >= self.region.end || self.region.end > lines {
            return fail(format!(
                "scrolling region {:?} on {lines} lines",
                self.region
            ));
        }
        if self.tabs.len() != cols {
            return fail(format!("{} tab stops for {cols} columns", self.tabs.len()));
        }
        let extras = self.extras.len();
        for line in grid.topmost()..=grid.bottommost() {
            let row = &grid[line];
            if row.len() != cols {
                return fail(format!("row {line} is {} wide, not {cols}", row.len()));
            }
            for (col, cell) in row.iter().enumerate() {
                if cell.extra.0 as usize >= extras {
                    return fail(format!(
                        "row {line} col {col}: dangling extra {}",
                        cell.extra.0
                    ));
                }
                if col + 1 < cols
                    && cell
                        .flags
                        .intersects(Flags::WRAPLINE | Flags::LEADING_SPACER)
                {
                    return fail(format!("row {line} col {col} has {:?} mid-row", cell.flags));
                }
            }
        }
        Ok(())
    }
}

impl Perform for Term {
    #[inline]
    fn print(&mut self, c: char) {
        self.input(c);
        self.last_char = Some(c);
    }

    fn print_ascii(&mut self, run: &[u8]) {
        self.last_char = Some(run[run.len() - 1] as char);
        let cols = self.cols();
        let mut rest = run;
        while !rest.is_empty() {
            let cursor = &self.screen.cursor;
            // Anything unusual goes one character at a time.
            if self.mode.contains(Mode::INSERT)
                || cursor.charsets[self.active_charset] != Charset::Ascii
                || (cursor.pending_wrap && !self.mode.contains(Mode::LINE_WRAP))
            {
                for &b in rest {
                    self.input(b as char);
                }
                return;
            }
            if cursor.pending_wrap {
                self.wrapline();
            }

            let cursor = &mut self.screen.cursor;
            let col = cursor.col;
            let n = rest.len().min(cols - col);
            let template = cursor.template;
            let cells = self
                .screen
                .grid
                .screen_mut(cursor.line)
                .span_mut(col..col + n);
            if cells
                .iter()
                .any(|c| c.flags.intersects(Flags::WIDE | Flags::WIDE_SPACER) || c.extra.is_some())
            {
                // Overwriting half a wide character, or a cell that carries
                // something extra, needs the careful path.
                for &b in &rest[..n] {
                    self.input(b as char);
                }
            } else {
                for (cell, &b) in cells.iter_mut().zip(rest) {
                    *cell = Cell {
                        c: b as char,
                        ..template
                    };
                }
                if col + n < cols {
                    cursor.col = col + n;
                } else {
                    cursor.col = cols - 1;
                    cursor.pending_wrap = true;
                }
            }
            rest = &rest[n..];
        }
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x07 => self.events.push(Event::Bell),
            0x08 => {
                let cursor = &mut self.screen.cursor;
                if cursor.col > 0 {
                    cursor.col -= 1;
                    cursor.pending_wrap = false;
                }
            }
            0x09 => self.put_tab(1),
            0x0a..=0x0c => {
                self.linefeed();
                if self.mode.contains(Mode::LINE_FEED_NEW_LINE) && !self.strict() {
                    self.screen.cursor.col = 0;
                    self.screen.cursor.pending_wrap = false;
                }
            }
            0x0d => {
                self.screen.cursor.col = 0;
                self.screen.cursor.pending_wrap = false;
            }
            0x0e => self.active_charset = 1,
            0x0f => self.active_charset = 0,
            // The oracle counts DEL as the last character printed, so a
            // REP after it repeats nothing.
            0x7f if self.strict() => self.last_char = Some('\x7f'),
            _ => {}
        }
    }

    fn csi(&mut self, params: &Params, intermediates: &[u8], final_byte: u8) {
        let p = |n: usize, default: u16| params.get_or(n, default);
        let (line, col) = (self.screen.cursor.line as i32, self.screen.cursor.col);
        match (final_byte, intermediates) {
            (b'@', []) => self.insert_blank(p(0, 1) as usize),
            (b'A', []) => self.move_to_line(line - p(0, 1) as i32, col),
            (b'B' | b'e', []) => self.move_to_line(line + p(0, 1) as i32, col),
            (b'b', []) => {
                if let Some(c) = self.last_char {
                    for _ in 0..p(0, 1) {
                        self.input(c);
                    }
                }
            }
            (b'C' | b'a', []) => {
                let cursor = &mut self.screen.cursor;
                cursor.col = (col + p(0, 1) as usize).min(self.screen.grid.cols() - 1);
                cursor.pending_wrap = false;
            }
            (b'c', _) if p(0, 0) == 0 => match intermediates.first() {
                None => self.reply("\x1b[?6c".into()),
                Some(b'>') => {
                    let version = version_number(env!("CARGO_PKG_VERSION"));
                    self.reply(format!("\x1b[>0;{version};1c"));
                }
                _ => {}
            },
            (b'D', []) => {
                let cursor = &mut self.screen.cursor;
                cursor.col = col.saturating_sub(p(0, 1) as usize);
                cursor.pending_wrap = false;
            }
            (b'd', []) => self.goto(p(0, 1) as i32 - 1, col),
            (b'E', []) => self.move_to_line(line + p(0, 1) as i32, 0),
            (b'F', []) => self.move_to_line(line - p(0, 1) as i32, 0),
            (b'G' | b'`', []) => {
                if self.strict() {
                    // The oracle re-applies the origin offset to the row.
                    self.goto(line, p(0, 1) as usize - 1);
                } else {
                    let cursor = &mut self.screen.cursor;
                    cursor.col = (p(0, 1) as usize - 1).min(self.screen.grid.cols() - 1);
                    cursor.pending_wrap = false;
                }
            }
            (b'W', [b'?']) if p(0, 0) == 5 && !self.strict() => {
                self.tabs = default_tabs(self.cols())
            }
            (b'g', []) => match p(0, 0) {
                0 => self.tabs[col] = false,
                3 => self.tabs.fill(false),
                _ => {}
            },
            (b'H' | b'f', []) => self.goto(p(0, 1) as i32 - 1, p(1, 1) as usize - 1),
            (b'h' | b'l', []) => {
                let on = final_byte == b'h';
                for group in params.iter() {
                    match group[0] {
                        4 => self.mode.set(Mode::INSERT, on),
                        20 => self.mode.set(Mode::LINE_FEED_NEW_LINE, on),
                        _ => {}
                    }
                }
            }
            (b'h' | b'l', [b'?']) => {
                let on = final_byte == b'h';
                for group in params.iter() {
                    self.set_private_mode(group[0], on);
                }
            }
            (b'I', []) => {
                let cols = self.cols();
                for _ in 0..p(0, 1) {
                    let cursor = &mut self.screen.cursor;
                    if cursor.col == cols - 1 {
                        break;
                    }
                    cursor.col = (cursor.col + 1..cols)
                        .find(|&c| self.tabs[c])
                        .unwrap_or(cols - 1);
                }
            }
            (b'J', []) => self.clear_screen(p(0, 0)),
            (b'K', []) => self.clear_line(p(0, 0)),
            (b'L', []) => {
                if self.region.contains(&self.screen.cursor.line) {
                    self.scroll_down_from(self.screen.cursor.line, p(0, 1) as usize);
                }
            }
            (b'M', []) => {
                let origin = self.screen.cursor.line;
                let n = (p(0, 1) as usize).min(self.lines() - origin);
                if n > 0 && self.region.contains(&origin) {
                    self.scroll_up_from(origin, n);
                }
            }
            (b'm', []) => self.sgr(params),
            (b'n', []) => match p(0, 0) {
                5 => self.reply("\x1b[0n".into()),
                6 => {
                    let cursor = &self.screen.cursor;
                    let mut row = cursor.line + 1;
                    if self.mode.contains(Mode::ORIGIN) && !self.strict() {
                        row = row.saturating_sub(self.region.start).max(1);
                    }
                    self.reply(format!("\x1b[{};{}R", row, cursor.col + 1));
                }
                _ => {}
            },
            (b'P', []) => self.delete_chars(p(0, 1) as usize),
            (b'p', [b'$']) => self.report_mode(p(0, 0)),
            (b'p', [b'?', b'$']) => self.report_private_mode(p(0, 0)),
            (b'p', [b'!']) if !self.strict() => self.soft_reset(),
            (b'q', [b' ']) => {
                let id = p(0, 0);
                let shape = match id {
                    0 => None,
                    1 | 2 => Some(CursorShape::Block),
                    3 | 4 => Some(CursorShape::Underline),
                    5 | 6 => Some(CursorShape::Beam),
                    _ => return,
                };
                self.cursor_style = shape.map(|shape| CursorStyle {
                    shape,
                    blinking: id % 2 == 1,
                });
                self.events.push(Event::CursorStyleChanged);
            }
            (b'r', []) => {
                let bottom = params.raw(1).map(usize::from).filter(|&b| b != 0);
                self.set_region(p(0, 1) as usize, bottom);
            }
            (b'S', []) => self.scroll_up_from(self.region.start, p(0, 1) as usize),
            (b's', []) => self.save_cursor(),
            (b'T', []) => self.scroll_down_from(self.region.start, p(0, 1) as usize),
            (b't', []) => match p(0, 1) {
                14 => {
                    let (w, h) = self.cell_px;
                    let height = self.lines() * h as usize;
                    let width = self.cols() * w as usize;
                    self.reply(format!("\x1b[4;{height};{width}t"));
                }
                18 => self.reply(format!("\x1b[8;{};{}t", self.lines(), self.cols())),
                22 => {
                    if self.title_stack.len() >= TITLE_STACK_MAX {
                        self.title_stack.remove(0);
                    }
                    self.title_stack.push(self.title.clone());
                }
                23 => {
                    if let Some(title) = self.title_stack.pop() {
                        self.set_title(title);
                    }
                }
                _ => {}
            },
            (b'u', []) => self.restore_cursor(),
            (b'u', [marker]) if self.config.kitty_keyboard => match marker {
                b'?' => {
                    // The oracle answers with the top of the stack, which
                    // `CSI = flags u` does not touch.
                    let flags = if self.strict() {
                        self.screen.keyboard_stack.last().copied().unwrap_or(0)
                    } else {
                        self.mode.kitty_flags()
                    };
                    self.reply(format!("\x1b[?{flags}u"));
                }
                b'=' => self.set_kitty(p(0, 0) as u8 & self.config.kitty_keyboard_flags, p(1, 1)),
                b'>' => {
                    let stack = &mut self.screen.keyboard_stack;
                    if stack.len() >= KEYBOARD_STACK_MAX {
                        stack.remove(0);
                    }
                    let flags = p(0, 0) as u8 & self.config.kitty_keyboard_flags;
                    stack.push(flags);
                    self.apply_kitty(flags);
                }
                b'<' => {
                    let stack = &mut self.screen.keyboard_stack;
                    let len = stack.len().saturating_sub(p(0, 1) as usize);
                    stack.truncate(len);
                    let flags = stack.last().copied().unwrap_or(0);
                    self.apply_kitty(flags);
                }
                _ => {}
            },
            (b'X', []) => {
                let end = (col + p(0, 1) as usize).min(self.cols());
                self.erase_cells(col..end);
            }
            (b'Z', []) => {
                for _ in 0..p(0, 1) {
                    let cursor = &mut self.screen.cursor;
                    if cursor.col == 0 {
                        break;
                    }
                    match (0..cursor.col).rev().find(|&c| self.tabs[c]) {
                        Some(c) => cursor.col = c,
                        // With no stop to the left the oracle stays put.
                        None if self.config.strict_oracle => {}
                        None => cursor.col = 0,
                    }
                }
            }
            _ => {}
        }
    }

    fn esc(&mut self, intermediates: &[u8], final_byte: u8) {
        match (final_byte, intermediates) {
            (b'B' | b'0', [slot @ (b'(' | b')' | b'*' | b'+')]) => {
                let index = (slot - b'(') as usize;
                self.screen.cursor.charsets[index] = if final_byte == b'0' {
                    Charset::SpecialGraphics
                } else {
                    Charset::Ascii
                };
            }
            (b'D', []) => self.linefeed(),
            (b'E', []) => {
                self.linefeed();
                self.screen.cursor.col = 0;
                self.screen.cursor.pending_wrap = false;
            }
            (b'H', []) => {
                let col = self.screen.cursor.col;
                self.tabs[col] = true;
            }
            (b'M', []) => self.reverse_index(),
            (b'Z', []) => self.reply("\x1b[?6c".into()),
            (b'c', []) => self.reset_state(),
            (b'7', []) => self.save_cursor(),
            (b'8', [b'#']) => self.decaln(),
            (b'8', []) => self.restore_cursor(),
            (b'=', []) => self.mode.insert(Mode::APP_KEYPAD),
            (b'>', []) => self.mode.remove(Mode::APP_KEYPAD),
            _ => {}
        }
    }

    fn osc(&mut self, payload: &[u8], bell_terminated: bool) {
        let terminator = if bell_terminated { "\x07" } else { "\x1b\\" };
        let (code, rest) = match payload.iter().position(|&b| b == b';') {
            Some(i) => (&payload[..i], Some(&payload[i + 1..])),
            None => (payload, None),
        };
        let params = || -> Vec<&[u8]> { payload.split(|&b| b == b';').collect() };

        match code {
            b"0" | b"2" => {
                if let Some(title) = rest {
                    let title = if self.strict() {
                        // The oracle drops every `;`-separated piece that
                        // isn't valid UTF-8.
                        title
                            .split(|&b| b == b';')
                            .flat_map(std::str::from_utf8)
                            .collect::<Vec<_>>()
                            .join(";")
                            .trim()
                            .to_string()
                    } else {
                        String::from_utf8_lossy(title).trim().to_string()
                    };
                    self.set_title(Some(title));
                }
            }
            b"4" => {
                let params = params();
                if params.len() <= 1 || params.len() % 2 == 0 {
                    return;
                }
                for pair in params[1..].chunks(2) {
                    let Some(index) = parse_u8(pair[0]) else {
                        continue;
                    };
                    self.osc_color(format!("4;{index}"), index as usize, pair[1], terminator);
                }
            }
            b"7" if !self.strict() => {
                if let Some(url) = rest {
                    let dir = file_url_path(&String::from_utf8_lossy(url));
                    self.events.push(Event::Shell(ShellEvent::Cwd(dir)));
                }
            }
            b"8" => {
                let params = params();
                if params.len() <= 2 {
                    return;
                }
                // A URI may contain `;`: everything after the second one is
                // the URI.
                let skip = code.len() + 1 + params[1].len() + 1;
                let uri = String::from_utf8_lossy(&payload[skip..]).into_owned();
                if uri.is_empty() {
                    self.set_hyperlink(None);
                    return;
                }
                let id = params[1]
                    .split(|&b| b == b':')
                    .find_map(|kv| kv.strip_prefix(b"id="))
                    .and_then(|id| std::str::from_utf8(id).ok())
                    .map(str::to_owned);
                self.set_hyperlink(Some(Hyperlink { id, uri }));
            }
            b"9" if !self.strict() => {
                if let Some(report) = rest.and_then(|r| r.strip_prefix(b"4;")) {
                    let progress = Progress::parse(&String::from_utf8_lossy(report));
                    self.events
                        .push(Event::Shell(ShellEvent::Progress(progress)));
                }
            }
            b"10" | b"11" | b"12" => {
                let params = params();
                if params.len() < 2 {
                    return;
                }
                // `10;a;b;c` sets 10, 11 and 12 in turn.
                let first = parse_u8(code).unwrap_or(10) as usize;
                for (code, spec) in (first..).zip(&params[1..]) {
                    let index = COLOR_FOREGROUND + code - 10;
                    if index > COLOR_CURSOR {
                        break;
                    }
                    self.osc_color(code.to_string(), index, spec, terminator);
                }
            }
            b"50" => {
                // `CursorShape=N`, the iTerm way of choosing a cursor.
                let shape = match rest.and_then(|r| r.strip_prefix(b"CursorShape=")) {
                    Some([b'0', ..]) => CursorShape::Block,
                    Some([b'1', ..]) => CursorShape::Beam,
                    Some([b'2', ..]) => CursorShape::Underline,
                    _ => return,
                };
                let mut style = self.cursor_style();
                style.shape = shape;
                self.cursor_style = Some(style);
            }
            b"52" => self.osc52(&params(), terminator),
            b"104" => {
                let params = params();
                if params.len() == 1 || params[1].is_empty() {
                    self.colors[..256].fill(None);
                    return;
                }
                for param in &params[1..] {
                    if let Some(index) = parse_u8(param) {
                        self.set_color(index as usize, None);
                    }
                }
            }
            b"110" => self.set_color(COLOR_FOREGROUND, None),
            b"111" => self.set_color(COLOR_BACKGROUND, None),
            b"112" => self.set_color(COLOR_CURSOR, None),
            b"133" if !self.strict() => {
                if let Some(mark) = rest {
                    let mark = String::from_utf8_lossy(mark);
                    if matches!(mark.split(';').next(), Some("A" | "B")) {
                        self.prompts_seen += 1;
                    }
                    if let Some(mark) = authenticate_mark(&mark, self.shell_nonce.as_deref()) {
                        self.osc133(&mark);
                    }
                }
            }
            _ => {}
        }
    }

    fn dcs(&mut self, _params: &Params, intermediates: &[u8], final_byte: u8, data: &[u8]) {
        if self.strict() {
            return;
        }
        // DECRQSS: a program asks for a setting in the form it would set it.
        if let (b'q', [b'$']) = (final_byte, intermediates) {
            let answer = match data {
                b"m" => Some("0m".to_string()),
                b"r" => Some(format!("{};{}r", self.region.start + 1, self.region.end)),
                b" q" => {
                    let style = self.cursor_style();
                    let n = match style.shape {
                        CursorShape::Block => 2,
                        CursorShape::Underline => 4,
                        CursorShape::Beam => 6,
                    } - style.blinking as u8;
                    Some(format!("{n} q"))
                }
                _ => None,
            };
            self.reply(match answer {
                Some(a) => format!("\x1bP1$r{a}\x1b\\"),
                None => "\x1bP0$r\x1b\\".to_string(),
            });
        }
    }
}

/// Cells that were shifted along a row are no longer where their row ends:
/// the marks that say "this row wraps" and "a wide character was pushed off
/// this edge" must not travel with them. (The oracle lets them.)
fn unwrap_cells(cells: &mut [Cell]) {
    for cell in cells {
        cell.flags.remove(Flags::WRAPLINE | Flags::LEADING_SPACER);
    }
}

fn default_tabs(cols: usize) -> Vec<bool> {
    (0..cols).map(|i| i % 8 == 0).collect()
}

/// `2;r;g;b` or `5;n`.
fn parse_sgr_color(values: &mut dyn Iterator<Item = u16>) -> Option<Color> {
    match values.next()? {
        2 => {
            let r = u8::try_from(values.next()?).ok()?;
            let g = u8::try_from(values.next()?).ok()?;
            let b = u8::try_from(values.next()?).ok()?;
            Some(Color::Rgb(Rgb { r, g, b }))
        }
        5 => Some(Color::Indexed(u8::try_from(values.next()?).ok()?)),
        _ => None,
    }
}

fn parse_u8(input: &[u8]) -> Option<u8> {
    if input.is_empty() {
        return None;
    }
    let mut n: u8 = 0;
    for &c in input {
        let digit = (c as char).to_digit(10)? as u8;
        n = n.checked_mul(10)?.checked_add(digit)?;
    }
    Some(n)
}

/// An X11 colour spec: `rgb:r/g/b` with one to four hex digits a channel, or
/// the older `#rgb`, `#rrggbb`, `#rrrgggbbb`, `#rrrrggggbbbb`.
fn parse_color(spec: &[u8]) -> Option<Rgb> {
    let spec = std::str::from_utf8(spec).ok()?;
    if let Some(hex) = spec.strip_prefix('#') {
        if !matches!(hex.len(), 3 | 6 | 9 | 12) || !hex.is_ascii() {
            return None;
        }
        let n = hex.len() / 3;
        let channel = |i: usize| {
            let s = &hex[i * n..(i + 1) * n];
            let v = usize::from_str_radix(s, 16).ok()? << 4;
            Some((v >> (4 * s.len().saturating_sub(1))) as u8)
        };
        Some(Rgb::new(channel(0)?, channel(1)?, channel(2)?))
    } else if let Some(rgb) = spec.strip_prefix("rgb:") {
        let mut parts = rgb.split('/');
        let mut channel = || {
            let s = parts.next()?;
            if s.is_empty() || s.len() > 4 {
                return None;
            }
            let max = 16u32.pow(s.len() as u32) - 1;
            let v = u32::from_str_radix(s, 16).ok()?;
            Some((255 * v / max) as u8)
        };
        let color = Rgb::new(channel()?, channel()?, channel()?);
        parts.next().is_none().then_some(color)
    } else {
        None
    }
}

/// An OSC 133 mark with its `nonce=` parameter checked and removed:
/// `A;nonce=k` → `A`, `D;nonce=k;2` → `D;2`. With `want` set, a mark whose
/// second parameter isn't exactly `nonce=<want>` is refused (`None`).
fn authenticate_mark<'a>(payload: &'a str, want: Option<&str>) -> Option<Cow<'a, str>> {
    let mut parts = payload.splitn(3, ';');
    let kind = parts.next().unwrap_or("");
    let given = parts.next().and_then(|p| p.strip_prefix("nonce="));
    if let Some(want) = want {
        if given != Some(want) {
            return None;
        }
    }
    if given.is_none() {
        return Some(Cow::Borrowed(payload));
    }
    Some(match parts.next() {
        Some(rest) => Cow::Owned(format!("{kind};{rest}")),
        None => Cow::Borrowed(kind),
    })
}

/// The path of an OSC 7 `file://host/path` URL, percent-decoded.
fn file_url_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let mut out = Vec::with_capacity(path.len());
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && path.is_char_boundary(i + 1)
            && path.is_char_boundary(i + 3)
        {
            if let Ok(v) = u8::from_str_radix(&path[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let path = String::from_utf8_lossy(&out).into_owned();
    (!path.is_empty()).then_some(path)
}

/// `0.1.14` → 114: a version as one number, for secondary device attributes.
fn version_number(version: &str) -> usize {
    let version = version.split('-').next().unwrap_or(version);
    version
        .split('.')
        .rev()
        .enumerate()
        .map(|(i, part)| 100usize.pow(i as u32) * part.parse::<usize>().unwrap_or(0))
        .sum()
}
