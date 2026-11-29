//! Text selection: by cell, by word, by line, or as a rectangle.
//!
//! A selection is two anchors. Each remembers which half of its cell the
//! pointer was on, so dragging from the right half of one cell to the left
//! half of the next selects nothing, as it should.

use crate::{cell::Flags, term::Term};
use std::ops::Range;

/// A cell position. `line` 0 is the top of the screen; scrollback is
/// negative.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Point {
    pub line: i32,
    pub col: usize,
}

impl Point {
    pub const fn new(line: i32, col: usize) -> Point {
        Point { line, col }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectionType {
    /// Cell by cell.
    Simple,
    /// Whole words (double click).
    Semantic,
    /// Whole lines, following soft wraps (triple click).
    Lines,
    /// A rectangle.
    Block,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Anchor {
    point: Point,
    side: Side,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Selection {
    pub ty: SelectionType,
    start: Anchor,
    end: Anchor,
}

/// A resolved selection: every cell from `start` through `end`, inclusive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SelectionRange {
    pub start: Point,
    pub end: Point,
    pub is_block: bool,
}

impl SelectionRange {
    pub fn contains(&self, point: Point) -> bool {
        if self.is_block {
            return (self.start.line..=self.end.line).contains(&point.line)
                && (self.start.col..=self.end.col).contains(&point.col);
        }
        self.start <= point && point <= self.end
    }
}

impl Selection {
    pub fn new(ty: SelectionType, point: Point, side: Side) -> Selection {
        let anchor = Anchor { point, side };
        Selection {
            ty,
            start: anchor,
            end: anchor,
        }
    }

    /// Move the end that follows the pointer.
    pub fn update(&mut self, point: Point, side: Side) {
        self.end = Anchor { point, side };
    }

    /// Nothing would be selected (a click without a drag).
    pub fn is_empty(&self) -> bool {
        match self.ty {
            SelectionType::Simple => {
                let (start, end) = self.ordered();
                start == end
                    || (start.side == Side::Right
                        && end.side == Side::Left
                        && start.point.line == end.point.line
                        && start.point.col + 1 == end.point.col)
            }
            SelectionType::Block => {
                let (start, end) = self.ordered();
                (start.point.col == end.point.col && start.side == end.side)
                    || (start.side == Side::Right
                        && end.side == Side::Left
                        && start.point.col + 1 == end.point.col)
            }
            SelectionType::Semantic | SelectionType::Lines => false,
        }
    }

    fn ordered(&self) -> (Anchor, Anchor) {
        if self.ty == SelectionType::Block {
            let (mut a, mut b) = (self.start, self.end);
            if a.point.line > b.point.line {
                std::mem::swap(&mut a.point.line, &mut b.point.line);
            }
            if (a.point.col, a.side == Side::Right) > (b.point.col, b.side == Side::Right) {
                std::mem::swap(&mut a.point.col, &mut b.point.col);
                std::mem::swap(&mut a.side, &mut b.side);
            }
            return (a, b);
        }
        let key = |a: &Anchor| (a.point, a.side == Side::Right);
        if key(&self.start) <= key(&self.end) {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        }
    }

    /// Does the selection touch any of these lines?
    pub fn intersects_lines(&self, lines: Range<i32>) -> bool {
        let (start, end) = self.ordered();
        start.point.line < lines.end && end.point.line >= lines.start
    }

    /// Follow text that scrolled: the lines in `region` moved up by `delta`
    /// (down when negative). When the region starts at the top of the
    /// screen and `into_history` is set, text scrolls on into scrollback
    /// rather than vanishing. Returns `None` when the selected text is gone.
    pub fn rotate(
        mut self,
        region: Range<i32>,
        delta: i32,
        into_history: bool,
        topmost: i32,
        cols: usize,
    ) -> Option<Selection> {
        let top = if into_history && region.start == 0 {
            topmost
        } else {
            region.start
        };
        let (mut start, mut end) = self.ordered();
        let inside = |l: i32| l >= top && l < region.end;
        if !inside(start.point.line) && !inside(end.point.line) {
            return Some(self);
        }
        if inside(start.point.line) {
            start.point.line -= delta;
        }
        if inside(end.point.line) {
            end.point.line -= delta;
        }
        if delta > 0 {
            if end.point.line < top {
                return None;
            }
            if start.point.line < top {
                start = Anchor {
                    point: Point::new(top, 0),
                    side: Side::Left,
                };
            }
        } else {
            if start.point.line >= region.end {
                return None;
            }
            if end.point.line >= region.end {
                end = Anchor {
                    point: Point::new(region.end - 1, cols.saturating_sub(1)),
                    side: Side::Right,
                };
            }
        }
        self.start = start;
        self.end = end;
        Some(self)
    }

    /// The cells this selects on `term` right now.
    pub fn to_range(&self, term: &Term) -> Option<SelectionRange> {
        let grid = term.grid();
        let (top, bottom, last) = (grid.topmost(), grid.bottommost(), grid.cols() - 1);
        let clamp = |mut a: Anchor| {
            if a.point.line < top {
                a.point = Point::new(top, 0);
                a.side = Side::Left;
            } else if a.point.line > bottom {
                a.point = Point::new(bottom, last);
                a.side = Side::Right;
            }
            a.point.col = a.point.col.min(last);
            a
        };
        let (start, end) = self.ordered();
        let (mut start, mut end) = (clamp(start), clamp(end));

        let (mut s, mut e) = match self.ty {
            SelectionType::Simple => {
                if self.is_empty() {
                    return None;
                }
                // Half a cell at either edge doesn't count.
                if end.side == Side::Left && start.point != end.point {
                    if end.point.col == 0 {
                        end.point = Point::new(end.point.line - 1, last);
                    } else {
                        end.point.col -= 1;
                    }
                }
                if start.side == Side::Right && start.point != end.point {
                    if start.point.col == last {
                        start.point = Point::new(start.point.line + 1, 0);
                    } else {
                        start.point.col += 1;
                    }
                }
                if start.point > end.point || end.point.line < top || start.point.line > bottom {
                    return None;
                }
                (start.point, end.point)
            }
            SelectionType::Block => {
                if self.is_empty() {
                    return None;
                }
                if end.side == Side::Left && start.point.col != end.point.col {
                    end.point.col -= 1;
                }
                if start.side == Side::Right && start.point.col != end.point.col {
                    start.point.col += 1;
                }
                return Some(SelectionRange {
                    start: start.point,
                    end: end.point,
                    is_block: true,
                });
            }
            SelectionType::Semantic => (term.word_start(start.point), term.word_end(end.point)),
            SelectionType::Lines => (
                Point::new(term.line_start(start.point.line), 0),
                Point::new(term.line_end(end.point.line), last),
            ),
        };

        // Take both halves of a wide character.
        if grid[s.line][s.col].flags.contains(Flags::WIDE_SPACER) && s.col > 0 {
            s.col -= 1;
        }
        if grid[e.line][e.col].flags.contains(Flags::WIDE) && e.col < last {
            e.col += 1;
        }
        Some(SelectionRange {
            start: s,
            end: e,
            is_block: false,
        })
    }
}
