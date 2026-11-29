//! Find text in the screen and scrollback.
//!
//! Matching runs over logical lines, so a word that was soft-wrapped across
//! two rows is still found, and a match is reported as the cells it covers.

use crate::{cell::Flags, selection::Point, term::Term};

/// The first and last cell of one match.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Match {
    pub start: Point,
    pub end: Point,
}

fn fold(c: char, ignore_case: bool) -> char {
    if ignore_case {
        c.to_lowercase().next().unwrap_or(c)
    } else {
        c
    }
}

impl Term {
    /// Every occurrence of `needle`, oldest first. Matches do not overlap.
    pub fn find_all(&self, needle: &str, ignore_case: bool) -> Vec<Match> {
        let needle: Vec<char> = needle.chars().map(|c| fold(c, ignore_case)).collect();
        let mut out = Vec::new();
        if needle.is_empty() {
            return out;
        }

        let grid = self.grid();
        let mut text: Vec<char> = Vec::new();
        let mut at: Vec<Point> = Vec::new();
        let mut line = grid.topmost();
        let bottom = grid.bottommost();
        while line <= bottom {
            // Gather one logical line.
            text.clear();
            at.clear();
            loop {
                let row = &grid[line];
                let wraps = row.wraps();
                let len = row.line_length();
                for (col, cell) in row[..len].iter().enumerate() {
                    if cell.flags.intersects(Flags::SPACERS) {
                        continue;
                    }
                    // A stored tab reads as the blank it is drawn as.
                    let c = if cell.c == '\t' { ' ' } else { cell.c };
                    text.push(fold(c, ignore_case));
                    at.push(Point::new(line, col));
                    for &mark in self.zerowidth(cell) {
                        text.push(fold(mark, ignore_case));
                        at.push(Point::new(line, col));
                    }
                }
                line += 1;
                if !wraps || line > bottom {
                    break;
                }
            }

            let mut i = 0;
            while i + needle.len() <= text.len() {
                if text[i] == needle[0] && text[i..i + needle.len()] == needle[..] {
                    let mut end = at[i + needle.len() - 1];
                    // Cover both halves of a wide last character.
                    if grid[end.line][end.col].flags.contains(Flags::WIDE) {
                        end.col += 1;
                    }
                    out.push(Match { start: at[i], end });
                    i += needle.len();
                } else {
                    i += 1;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::Config;

    fn term(lines: usize, cols: usize, input: &str) -> Term {
        let mut t = Term::new(Config::default(), lines, cols);
        t.advance(input.as_bytes());
        t
    }

    fn spans(t: &Term, needle: &str, ignore_case: bool) -> Vec<((i32, usize), (i32, usize))> {
        t.find_all(needle, ignore_case)
            .iter()
            .map(|m| ((m.start.line, m.start.col), (m.end.line, m.end.col)))
            .collect()
    }

    #[test]
    fn finds_every_occurrence() {
        let t = term(4, 20, "foo bar foo\r\nbarfoo");
        assert_eq!(
            spans(&t, "foo", false),
            [((0, 0), (0, 2)), ((0, 8), (0, 10)), ((1, 3), (1, 5))]
        );
    }

    #[test]
    fn case_can_be_ignored() {
        let t = term(2, 20, "Error ERROR error");
        assert_eq!(spans(&t, "error", false).len(), 1);
        assert_eq!(spans(&t, "error", true).len(), 3);
        assert_eq!(spans(&t, "ERROR", true).len(), 3);
    }

    #[test]
    fn a_match_can_span_a_soft_wrap() {
        let t = term(3, 5, "abcdefgh");
        assert_eq!(spans(&t, "defg", false), [((0, 3), (1, 1))]);
    }

    #[test]
    fn but_not_a_hard_line_break() {
        let t = term(3, 5, "abc\r\ndef");
        assert!(spans(&t, "cd", false).is_empty());
    }

    #[test]
    fn scrollback_is_searched_too() {
        let t = term(2, 10, "needle\r\n1\r\n2\r\n3");
        assert_eq!(spans(&t, "needle", false), [((-2, 0), (-2, 5))]);
    }

    #[test]
    fn wide_characters_match_and_cover_both_cells() {
        let t = term(2, 10, "a世界b");
        assert_eq!(spans(&t, "世界", false), [((0, 1), (0, 4))]);
        assert_eq!(spans(&t, "界b", false), [((0, 3), (0, 5))]);
    }

    #[test]
    fn combining_marks_are_searched_at_their_base_cell() {
        let t = term(2, 10, "cafe\u{301} a世\u{301}");
        assert_eq!(spans(&t, "cafe\u{301}", false), [((0, 0), (0, 3))]);
        assert_eq!(spans(&t, "e\u{301} a", false), [((0, 3), (0, 5))]);
        assert_eq!(spans(&t, "世\u{301}", false), [((0, 6), (0, 7))]);
    }

    #[test]
    fn matches_do_not_overlap() {
        let t = term(2, 10, "aaaaa");
        assert_eq!(spans(&t, "aa", false), [((0, 0), (0, 1)), ((0, 2), (0, 3))]);
    }
}
