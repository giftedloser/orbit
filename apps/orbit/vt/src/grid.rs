//! The grid: scrollback and screen as one deque of rows.
//!
//! Lines are numbered the way the rest of Orbit thinks about them: `0` is the
//! top row of the screen, `lines - 1` the bottom, and scrollback counts down
//! from `-1` (the row that most recently scrolled off).

use crate::cell::{Cell, Color, Flags};
use std::{
    collections::VecDeque,
    ops::{Deref, DerefMut, Index, IndexMut, Range},
};

#[derive(Clone, Debug)]
pub struct Row {
    cells: Vec<Cell>,
    /// Cells from here on are known to be untouched blanks. Most rows are
    /// mostly empty, and this lets erasing, scrolling and measuring them
    /// skip the empty part.
    occ: usize,
}

impl PartialEq for Row {
    fn eq(&self, other: &Row) -> bool {
        self.cells == other.cells
    }
}

impl Eq for Row {}

impl Row {
    pub fn new(cols: usize) -> Row {
        Row {
            cells: vec![Cell::BLANK; cols],
            occ: 0,
        }
    }

    /// Erase the whole row, leaving `bg` behind.
    #[inline]
    pub fn reset(&mut self, bg: Color) {
        if bg == Color::Default {
            self.cells[..self.occ].fill(Cell::BLANK);
            self.occ = 0;
        } else {
            self.cells.fill(Cell::blank(bg));
            self.occ = self.cells.len();
        }
    }

    /// Cells `range`, to write to. Unlike indexing the row mutably, this
    /// keeps track of how much of the row is in use.
    #[inline]
    pub(crate) fn span_mut(&mut self, range: Range<usize>) -> &mut [Cell] {
        self.occ = self.occ.max(range.end);
        &mut self.cells[range]
    }

    /// The line continues on the next row.
    #[inline]
    pub fn wraps(&self) -> bool {
        self.cells
            .last()
            .is_some_and(|c| c.flags.contains(Flags::WRAPLINE))
    }

    /// Columns in use: up to and including the last cell that isn't empty.
    /// A row that wraps is in use to its end.
    pub fn line_length(&self) -> usize {
        if self.wraps() {
            return self.cells.len();
        }
        self.cells[..self.occ]
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |i| i + 1)
    }

    /// Nothing on it at all.
    pub fn is_clear(&self) -> bool {
        self.cells[..self.occ].iter().all(Cell::is_empty)
    }

    fn set_width(&mut self, cols: usize) {
        self.cells.resize(cols, Cell::BLANK);
        self.occ = self.occ.min(cols);
    }
}

impl Deref for Row {
    type Target = [Cell];
    #[inline]
    fn deref(&self) -> &[Cell] {
        &self.cells
    }
}

impl DerefMut for Row {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Cell] {
        // Anything may be written through this.
        self.occ = self.cells.len();
        &mut self.cells
    }
}

/// How to move the view through scrollback.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scroll {
    /// Positive scrolls back in time.
    Delta(i32),
    PageUp,
    PageDown,
    Top,
    Bottom,
}

/// A cursor position that a resize carries along.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Anchor {
    pub line: usize,
    pub col: usize,
    /// The cursor sits past the last column, waiting to wrap.
    pub pending_wrap: bool,
}

pub struct Grid {
    /// Scrollback first, then the screen: the last `lines` rows.
    rows: VecDeque<Row>,
    cols: usize,
    lines: usize,
    max_history: usize,
    /// Rows the view is scrolled back by.
    display_offset: usize,
}

impl Grid {
    pub fn new(lines: usize, cols: usize, max_history: usize) -> Grid {
        Grid {
            rows: (0..lines).map(|_| Row::new(cols)).collect(),
            cols,
            lines,
            max_history,
            display_offset: 0,
        }
    }

    #[inline]
    pub fn cols(&self) -> usize {
        self.cols
    }

    #[inline]
    pub fn lines(&self) -> usize {
        self.lines
    }

    /// Rows of scrollback.
    #[inline]
    pub fn history(&self) -> usize {
        self.rows.len() - self.lines
    }

    #[inline]
    pub fn max_history(&self) -> usize {
        self.max_history
    }

    #[inline]
    pub fn total_lines(&self) -> usize {
        self.rows.len()
    }

    /// The oldest line: `-(history)`.
    #[inline]
    pub fn topmost(&self) -> i32 {
        -(self.history() as i32)
    }

    #[inline]
    pub fn bottommost(&self) -> i32 {
        self.lines as i32 - 1
    }

    #[inline]
    pub fn display_offset(&self) -> usize {
        self.display_offset
    }

    #[inline]
    fn idx(&self, line: i32) -> usize {
        (self.history() as i32 + line) as usize
    }

    /// The row at `line`, or `None` outside the buffer.
    #[inline]
    pub fn get(&self, line: i32) -> Option<&Row> {
        if line < self.topmost() {
            return None;
        }
        self.rows.get(self.idx(line))
    }

    /// A screen row, by its index from the top of the screen.
    #[inline]
    pub(crate) fn screen(&self, line: usize) -> &Row {
        &self.rows[self.rows.len() - self.lines + line]
    }

    #[inline]
    pub(crate) fn screen_mut(&mut self, line: usize) -> &mut Row {
        let i = self.rows.len() - self.lines + line;
        &mut self.rows[i]
    }

    /// Every row, oldest first.
    pub fn rows(&self) -> impl DoubleEndedIterator<Item = &Row> + ExactSizeIterator {
        self.rows.iter()
    }

    pub(crate) fn rows_mut(&mut self) -> impl Iterator<Item = &mut Row> {
        self.rows.iter_mut()
    }

    pub fn set_max_history(&mut self, max: usize) {
        self.max_history = max;
        let extra = self.history().saturating_sub(max);
        self.rows.drain(..extra);
        self.display_offset = self.display_offset.min(self.history());
    }

    pub fn scroll_display(&mut self, scroll: Scroll) {
        let history = self.history();
        self.display_offset = match scroll {
            Scroll::Delta(n) => {
                (self.display_offset as i64 + n as i64).clamp(0, history as i64) as usize
            }
            Scroll::PageUp => (self.display_offset + self.lines).min(history),
            Scroll::PageDown => self.display_offset.saturating_sub(self.lines),
            Scroll::Top => history,
            Scroll::Bottom => 0,
        };
    }

    pub fn clear_history(&mut self) {
        let history = self.history();
        self.rows.drain(..history);
        self.display_offset = 0;
    }

    /// Erase screen rows `range`.
    pub fn reset_rows(&mut self, range: Range<usize>, bg: Color) {
        for line in range {
            self.screen_mut(line).reset(bg);
        }
    }

    /// Move the rows of `region` (screen rows, end exclusive) up by `n`,
    /// leaving `n` erased rows at its bottom. When the region starts at the
    /// top of a grid that keeps history, the rows that leave go to
    /// scrollback. Returns how many did.
    pub fn scroll_up(&mut self, region: Range<usize>, n: usize, bg: Color) -> usize {
        let len = region.end - region.start;
        let n = n.min(len);
        if n == 0 {
            return 0;
        }

        if region.start == 0 && self.max_history > 0 {
            for _ in 0..n {
                // Reuse the oldest row once scrollback is full.
                let mut row = if self.history() >= self.max_history {
                    self.rows.pop_front().unwrap()
                } else {
                    Row::new(self.cols)
                };
                row.reset(bg);
                if region.end == self.lines {
                    self.rows.push_back(row);
                } else {
                    // Rows below the region stay where they are on screen.
                    let at = self.rows.len() - (self.lines - region.end);
                    self.rows.insert(at, row);
                }
            }
            // A view scrolled into history keeps showing the same rows.
            if self.display_offset != 0 {
                self.display_offset = (self.display_offset + n).min(self.history());
            }
            return n;
        }

        let base = self.rows.len() - self.lines;
        for i in region.start..region.end - n {
            self.rows.swap(base + i, base + i + n);
        }
        self.reset_rows(region.end - n..region.end, bg);
        0
    }

    /// Move the rows of `region` down by `n`, leaving `n` erased rows at its
    /// top.
    pub fn scroll_down(&mut self, region: Range<usize>, n: usize, bg: Color) {
        let len = region.end - region.start;
        let n = n.min(len);
        if n == 0 {
            return;
        }
        let base = self.rows.len() - self.lines;
        for i in (region.start + n..region.end).rev() {
            self.rows.swap(base + i, base + i - n);
        }
        self.reset_rows(region.start..region.start + n, bg);
    }

    /// Clear the screen the way `clear` should: its first `used` rows move
    /// into scrollback instead of being destroyed. Returns the rows that
    /// moved.
    pub fn clear_viewport(&mut self, used: usize, bg: Color) -> usize {
        let moved = self.scroll_up(0..self.lines, used, bg);
        self.reset_rows(0..self.lines, bg);
        moved
    }

    /// Back to an empty screen with no history.
    pub fn reset(&mut self) {
        self.rows.clear();
        self.rows
            .extend((0..self.lines).map(|_| Row::new(self.cols)));
        self.display_offset = 0;
    }

    /// Change size. With `reflow`, lines are re-wrapped to the new width;
    /// without (the alternate screen, where the program redraws anyway) rows
    /// are cut or padded. `cursor` is moved with the text it sat on.
    pub fn resize(&mut self, lines: usize, cols: usize, reflow: bool, cursor: &mut Anchor) {
        if lines == self.lines && cols == self.cols {
            return;
        }
        let old_line = cursor.line.min(self.lines - 1);
        // The first row of the screen, and the cursor's row, as indices into
        // the whole buffer. Both are followed through the re-wrap.
        let mut top_row = self.history();
        let mut cursor_row = top_row + old_line;

        if cols != self.cols {
            if reflow {
                (cursor_row, top_row) = self.rewrap(cols, cursor_row, top_row, cursor);
            } else {
                for row in self.rows.iter_mut() {
                    // Rows are cut or padded, not re-wrapped, so none of
                    // them continues onto the next any more.
                    for cell in row.cells.iter_mut() {
                        cell.flags.remove(Flags::WRAPLINE | Flags::LEADING_SPACER);
                    }
                    row.set_width(cols);
                    row.occ = cols;
                    // A cut can split a wide character.
                    if let Some(last) = row.cells.last_mut() {
                        if last.flags.contains(Flags::WIDE) {
                            *last = Cell::blank(last.bg);
                        }
                    }
                }
                cursor.col = cursor.col.min(cols - 1);
                cursor.pending_wrap = false;
            }
            self.cols = cols;
        }

        // Decide which rows make up the new screen. The row that was at the
        // top stays at the top when it can, so text doesn't jump: blank rows
        // under the cursor are used up first, then history is pulled back
        // in, and only then are blank rows added.
        let want_line = (cursor_row - top_row.min(cursor_row)).min(lines - 1);
        let mut keep_below = lines - 1 - want_line;
        while self.rows.len() - 1 - cursor_row > keep_below
            && self.rows.back().is_some_and(Row::is_clear)
        {
            self.rows.pop_back();
        }
        let below = self.rows.len() - 1 - cursor_row;
        let pull = keep_below.saturating_sub(below).min(cursor_row - want_line);
        keep_below -= pull;
        for _ in below..keep_below {
            self.rows.push_back(Row::new(cols));
        }

        self.lines = lines;
        let extra = self.history().saturating_sub(self.max_history);
        self.rows.drain(..extra);
        let cursor_row = cursor_row.saturating_sub(extra);
        cursor.line = cursor_row.saturating_sub(self.history()).min(lines - 1);
        self.display_offset = self.display_offset.min(self.history());
    }

    /// Re-wrap every line to `cols`. Returns the rows the cursor and the
    /// old top of the screen end up on.
    fn rewrap(
        &mut self,
        cols: usize,
        cursor_row: usize,
        top_row: usize,
        cursor: &mut Anchor,
    ) -> (usize, usize) {
        let old_cols = self.cols;
        let old: Vec<Row> = std::mem::take(&mut self.rows).into();
        let mut out: VecDeque<Row> = VecDeque::with_capacity(old.len());
        let mut new_cursor_row = 0;
        let mut new_top_row = 0;
        let mut line: Vec<Cell> = Vec::new();

        let mut rows = old.into_iter().enumerate().peekable();
        while let Some((i, mut row)) = rows.next() {
            let has_cursor = i == cursor_row;

            // By far the common case: a line that is one row before and
            // after. Keep its allocation.
            if !row.wraps() && !has_cursor && row.line_length() <= cols {
                if i == top_row {
                    new_top_row = out.len();
                }
                row.set_width(cols);
                out.push_back(row);
                continue;
            }

            // Gather the logical line this row starts.
            line.clear();
            let mut cursor_at: Option<usize> = None;
            let mut top_at: Option<usize> = None;
            let mut current = (i, row);
            loop {
                let (idx, r) = &mut current;
                let wraps = r.wraps();
                let mut len = if wraps { old_cols } else { r.line_length() };
                if wraps {
                    r.cells[old_cols - 1].flags.remove(Flags::WRAPLINE);
                    // The pad before a wide character that didn't fit is not
                    // text.
                    if r.cells[old_cols - 1].flags.contains(Flags::LEADING_SPACER) {
                        len -= 1;
                    }
                }
                if *idx == top_row {
                    top_at = Some(line.len());
                }
                if *idx == cursor_row {
                    let col = cursor.col.min(old_cols - 1) + cursor.pending_wrap as usize;
                    // Keep blanks between the text and a cursor parked past
                    // it.
                    if !wraps {
                        len = len.max(col.min(old_cols));
                    }
                    cursor_at = Some(line.len() + col.min(len));
                }
                line.extend_from_slice(&r.cells[..len]);
                if !wraps {
                    break;
                }
                match rows.next() {
                    Some(next) => current = next,
                    None => break,
                }
            }

            // Lay it out again.
            let first = out.len();
            let mut row = Row::new(cols);
            let mut col = 0;
            let mut cursor_pos: Option<(usize, usize)> = None;
            for (n, cell) in line.iter().enumerate() {
                let wide = cell.flags.contains(Flags::WIDE);
                if col == cols || (wide && col + 1 == cols) {
                    if col < cols {
                        row.cells[col].flags.insert(Flags::LEADING_SPACER);
                    }
                    row.cells[cols - 1].flags.insert(Flags::WRAPLINE);
                    row.occ = cols;
                    out.push_back(std::mem::replace(&mut row, Row::new(cols)));
                    col = 0;
                }
                if top_at == Some(n) {
                    new_top_row = out.len();
                    top_at = None;
                }
                if cursor_at == Some(n) {
                    cursor_pos = Some((out.len(), col));
                }
                row.cells[col] = *cell;
                col += 1;
            }
            row.occ = col;
            out.push_back(row);
            if top_at.is_some() {
                new_top_row = out.len() - 1;
            }

            if let Some(at) = cursor_at {
                let (r, c, pending) = match cursor_pos {
                    Some((r, c)) => (r, c, false),
                    // Past the last cell of the line.
                    None if at >= line.len() && col == cols => (out.len() - 1, cols - 1, true),
                    None => (out.len() - 1, col.min(cols - 1), false),
                };
                new_cursor_row = r.max(first);
                cursor.col = c;
                cursor.pending_wrap = pending;
            }
        }

        if out.is_empty() {
            out.push_back(Row::new(cols));
        }
        self.rows = out;
        (new_cursor_row, new_top_row.min(new_cursor_row))
    }
}

impl Index<i32> for Grid {
    type Output = Row;
    #[inline]
    fn index(&self, line: i32) -> &Row {
        &self.rows[self.idx(line)]
    }
}

impl IndexMut<i32> for Grid {
    #[inline]
    fn index_mut(&mut self, line: i32) -> &mut Row {
        let i = self.idx(line);
        &mut self.rows[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(grid: &mut Grid, line: usize, text: &str) {
        for (i, c) in text.chars().enumerate() {
            grid.screen_mut(line)[i].c = c;
        }
    }

    fn text(grid: &Grid, line: i32) -> String {
        grid[line]
            .iter()
            .map(|c| c.c)
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    fn dump(grid: &Grid) -> Vec<String> {
        (grid.topmost()..=grid.bottommost())
            .map(|l| text(grid, l))
            .collect()
    }

    #[test]
    fn scrolling_the_whole_screen_fills_history() {
        let mut g = Grid::new(3, 4, 10);
        put(&mut g, 0, "a");
        put(&mut g, 1, "b");
        put(&mut g, 2, "c");
        assert_eq!(g.scroll_up(0..3, 1, Color::Default), 1);
        assert_eq!(dump(&g), ["a", "b", "c", ""]);
        assert_eq!(g.history(), 1);
        assert_eq!(text(&g, -1), "a");
    }

    #[test]
    fn history_is_capped_and_rows_are_reused() {
        let mut g = Grid::new(2, 4, 3);
        for i in 0..10 {
            put(&mut g, 1, &i.to_string());
            g.scroll_up(0..2, 1, Color::Default);
        }
        assert_eq!(g.history(), 3);
        assert_eq!(dump(&g), ["6", "7", "8", "9", ""]);
    }

    #[test]
    fn a_region_from_the_top_keeps_rows_below_it() {
        let mut g = Grid::new(4, 4, 10);
        for (i, s) in ["a", "b", "c", "status"].iter().enumerate() {
            put(&mut g, i, &s[..s.len().min(4)]);
        }
        g.scroll_up(0..3, 1, Color::Default);
        assert_eq!(dump(&g), ["a", "b", "c", "", "stat"]);
    }

    #[test]
    fn a_region_below_the_top_keeps_no_history() {
        let mut g = Grid::new(4, 4, 10);
        for (i, s) in ["a", "b", "c", "d"].iter().enumerate() {
            put(&mut g, i, s);
        }
        assert_eq!(g.scroll_up(1..4, 1, Color::Default), 0);
        assert_eq!(dump(&g), ["a", "c", "d", ""]);
        g.scroll_down(1..4, 2, Color::Default);
        assert_eq!(dump(&g), ["a", "", "", "c"]);
    }

    #[test]
    fn the_view_stays_put_while_output_arrives() {
        let mut g = Grid::new(2, 4, 100);
        for _ in 0..5 {
            g.scroll_up(0..2, 1, Color::Default);
        }
        g.scroll_display(Scroll::Delta(2));
        g.scroll_up(0..2, 2, Color::Default);
        assert_eq!(g.display_offset(), 4);
        g.scroll_display(Scroll::Bottom);
        g.scroll_up(0..2, 1, Color::Default);
        assert_eq!(g.display_offset(), 0);
    }

    /// Type `s` as a terminal would: wrapping at the right edge.
    fn type_text(g: &mut Grid, cursor: &mut Anchor, s: &str) {
        for c in s.chars() {
            if c == '\n' {
                cursor.col = 0;
                cursor.pending_wrap = false;
                newline(g, cursor);
                continue;
            }
            if cursor.pending_wrap {
                let cols = g.cols();
                g.screen_mut(cursor.line)[cols - 1]
                    .flags
                    .insert(Flags::WRAPLINE);
                cursor.col = 0;
                cursor.pending_wrap = false;
                newline(g, cursor);
            }
            g.screen_mut(cursor.line)[cursor.col].c = c;
            if cursor.col + 1 < g.cols() {
                cursor.col += 1;
            } else {
                cursor.pending_wrap = true;
            }
        }
    }

    fn newline(g: &mut Grid, cursor: &mut Anchor) {
        if cursor.line + 1 == g.lines() {
            g.scroll_up(0..g.lines(), 1, Color::Default);
        } else {
            cursor.line += 1;
        }
    }

    /// Logical lines: rows joined across soft wraps.
    fn logical(g: &Grid) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        for l in g.topmost()..=g.bottommost() {
            let row = &g[l];
            let s: String = row.iter().map(|c| c.c).collect();
            if row.wraps() {
                cur.push_str(&s);
            } else {
                cur.push_str(s.trim_end());
                out.push(std::mem::take(&mut cur));
            }
        }
        while out.last().is_some_and(|s| s.is_empty()) {
            out.pop();
        }
        out
    }

    #[test]
    fn narrowing_wraps_and_widening_unwraps() {
        let mut g = Grid::new(4, 10, 100);
        let mut c = Anchor::default();
        type_text(&mut g, &mut c, "0123456789abcdef\nshort\n$ ");
        let before = logical(&g);
        assert_eq!(before, ["0123456789abcdef", "short", "$"]);

        g.resize(4, 4, true, &mut c);
        assert_eq!(logical(&g), before);
        assert_eq!(text(&g, g.topmost()), "0123");
        // The cursor is still just after the prompt.
        assert_eq!((text(&g, c.line as i32).as_str(), c.col), ("$", 2));

        g.resize(4, 40, true, &mut c);
        assert_eq!(logical(&g), before);
        assert_eq!(text(&g, c.line as i32 - 2), "0123456789abcdef");
        assert_eq!(c.col, 2);
    }

    #[test]
    fn reflow_round_trips_through_many_widths() {
        let mut g = Grid::new(6, 20, 1000);
        let mut c = Anchor::default();
        let mut s = String::new();
        for i in 0..60 {
            s.push_str(&"x".repeat((i * 7) % 53));
            s.push_str(&format!("<{i}>\n"));
        }
        s.push_str("prompt> ");
        type_text(&mut g, &mut c, &s);
        let before = logical(&g);
        for cols in [7, 3, 80, 2, 19, 20, 200, 5, 20] {
            g.resize(6, cols, true, &mut c);
            assert_eq!(logical(&g), before, "at {cols} columns");
            assert!(
                "prompt>".ends_with(text(&g, c.line as i32).as_str()),
                "at {cols} columns"
            );
            assert!(c.line < g.lines() && c.col < cols);
        }
    }

    #[test]
    fn a_wide_character_never_splits() {
        let mut g = Grid::new(3, 6, 100);
        let mut c = Anchor::default();
        // "ab世界": two wide characters at columns 2 and 4.
        put(&mut g, 0, "ab");
        for (col, ch) in [(2, '世'), (4, '界')] {
            g.screen_mut(0)[col].c = ch;
            g.screen_mut(0)[col].flags.insert(Flags::WIDE);
            g.screen_mut(0)[col + 1].flags.insert(Flags::WIDE_SPACER);
        }
        g.resize(3, 3, true, &mut c);
        // Row 0: a b [pad]; row 1: 世 +spacer [pad]; row 2: 界 +spacer.
        let top = g.topmost();
        assert!(g[top][2].flags.contains(Flags::LEADING_SPACER));
        assert!(g[top].wraps());
        assert_eq!(g[top + 1][0].c, '世');
        assert!(g[top + 1][2].flags.contains(Flags::LEADING_SPACER));
        assert_eq!(g[top + 2][0].c, '界');
        // And back again, with the pads gone.
        g.resize(3, 6, true, &mut c);
        let top = g.topmost();
        assert_eq!(g[top][2].c, '世');
        assert_eq!(g[top][4].c, '界');
        assert!(!g[top]
            .iter()
            .any(|c| c.flags.contains(Flags::LEADING_SPACER)));
    }

    #[test]
    fn growing_taller_pulls_history_back() {
        let mut g = Grid::new(3, 10, 100);
        let mut c = Anchor::default();
        type_text(&mut g, &mut c, "1\n2\n3\n4\n5");
        assert_eq!(g.history(), 2);
        g.resize(5, 10, true, &mut c);
        assert_eq!(g.history(), 0);
        assert_eq!(dump(&g), ["1", "2", "3", "4", "5"]);
        assert_eq!(c.line, 4);
    }

    #[test]
    fn growing_taller_without_history_adds_room_below() {
        let mut g = Grid::new(3, 10, 100);
        let mut c = Anchor::default();
        type_text(&mut g, &mut c, "$ ");
        g.resize(6, 10, true, &mut c);
        assert_eq!(c.line, 0);
        assert_eq!(g.history(), 0);
        assert_eq!(g.total_lines(), 6);
    }

    #[test]
    fn shrinking_eats_blank_rows_before_pushing_text_away() {
        let mut g = Grid::new(6, 10, 100);
        let mut c = Anchor::default();
        type_text(&mut g, &mut c, "a\nb\n$ ");
        g.resize(3, 10, true, &mut c);
        assert_eq!(g.history(), 0);
        assert_eq!(c.line, 2);
        g.resize(2, 10, true, &mut c);
        assert_eq!(g.history(), 1);
        assert_eq!(text(&g, -1), "a");
        assert_eq!(c.line, 1);
    }

    #[test]
    fn the_alternate_screen_is_cut_not_wrapped() {
        let mut g = Grid::new(2, 6, 0);
        let mut c = Anchor {
            line: 0,
            col: 5,
            pending_wrap: false,
        };
        put(&mut g, 0, "abcdef");
        g.resize(2, 3, false, &mut c);
        assert_eq!(dump(&g), ["abc", ""]);
        assert_eq!(c.col, 2);
    }
}
