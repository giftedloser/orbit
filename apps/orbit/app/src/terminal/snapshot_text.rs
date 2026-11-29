//! Serialize a terminal's scrollback to text with SGR colour codes, so a
//! restored session looks like it did (colours, bold, wrapped lines that
//! reflow at the new width).

use orbit_vt::{Cell, Color, Flags, Term};
use std::fmt::Write;

fn color_sgr(c: Color, fg: bool, out: &mut String) {
    let base = if fg { 30 } else { 40 };
    match c {
        Color::Default => {}
        // The sixteen ANSI colours have short codes of their own.
        Color::Indexed(i @ 0..=7) => {
            let _ = write!(out, ";{}", base + i as usize);
        }
        Color::Indexed(i @ 8..=15) => {
            let _ = write!(out, ";{}", base + 60 + (i as usize - 8));
        }
        Color::Indexed(i) => {
            let _ = write!(out, ";{};5;{i}", base + 8);
        }
        Color::Rgb(rgb) => {
            let _ = write!(out, ";{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b);
        }
    }
}

/// The flags `sgr` writes out.
const SGR_FLAGS: Flags = Flags::from_bits(
    Flags::BOLD.bits()
        | Flags::DIM.bits()
        | Flags::ITALIC.bits()
        | Flags::UNDERLINE.bits()
        | Flags::INVERSE.bits()
        | Flags::STRIKEOUT.bits(),
);

fn sgr(cell: &Cell) -> String {
    let mut s = String::from("\x1b[0");
    let f = cell.flags;
    for (flag, code) in [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::UNDERLINE, "4"),
        (Flags::INVERSE, "7"),
        (Flags::STRIKEOUT, "9"),
    ] {
        if f.contains(flag) {
            s.push(';');
            s.push_str(code);
        }
    }
    color_sgr(cell.fg, true, &mut s);
    color_sgr(cell.bg, false, &mut s);
    s.push('m');
    s
}

fn is_blank(cell: &Cell) -> bool {
    (cell.c == ' ' || cell.c == '\0')
        && cell.bg == Color::Default
        && !cell.flags.intersects(Flags::INVERSE | Flags::UNDERLINE)
}

/// Up to `max_lines` lines ending just above the cursor's line (the idle
/// prompt is left out; the new shell draws a fresh one).
pub fn capture(term: &Term, max_lines: usize) -> String {
    let grid = term.grid();
    let cols = term.cols();
    let top = -(grid.history() as i32);
    let cursor_line = term.cursor_point().line;
    let end = cursor_line - 1;
    if end < top {
        return String::new();
    }
    let start = (end - max_lines as i32 + 1).max(top);

    let mut out = String::new();
    let mut lines: Vec<String> = Vec::new();
    let mut pending = String::new();
    for l in start..=end {
        let row = &grid[l];
        let wraps = row.wraps();
        let used = if wraps {
            cols
        } else {
            (0..cols)
                .rev()
                .find(|&c| !is_blank(&row[c]))
                .map(|c| c + 1)
                .unwrap_or(0)
        };
        let mut last_sgr = String::new();
        let mut last_style = None;
        for c in 0..used {
            let cell = &row[c];
            if cell
                .flags
                .intersects(Flags::WIDE_SPACER | Flags::LEADING_SPACER)
            {
                continue;
            }
            let style = (cell.flags & SGR_FLAGS, cell.fg, cell.bg);
            if last_style != Some(style) {
                last_style = Some(style);
                let s = sgr(cell);
                if s != last_sgr {
                    pending.push_str(&s);
                    last_sgr = s;
                }
            }
            pending.push(if cell.c == '\0' { ' ' } else { cell.c });
            pending.extend(term.zerowidth(cell));
        }
        if !last_sgr.is_empty() {
            pending.push_str("\x1b[0m");
        }
        if !wraps {
            lines.push(std::mem::take(&mut pending));
        }
    }
    if !pending.is_empty() {
        lines.push(pending);
    }
    // Drop blank lines at both ends.
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let first = lines
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(lines.len());
    for l in &lines[first..] {
        out.push_str(l);
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::capture;
    use orbit_vt::{Config, Term};

    #[test]
    fn capture_writes_each_colour_change_once() {
        let mut term = Term::new(Config::default(), 6, 40);
        term.advance(b"\x1b[32mok ok\x1b[0m plain\r\n\x1b[1mbold\x1b[0m\r\n");
        assert_eq!(
            capture(&term, 10),
            "\x1b[0;32mok ok\x1b[0m plain\x1b[0m\r\n\x1b[0;1mbold\x1b[0m\r\n"
        );
    }
}
