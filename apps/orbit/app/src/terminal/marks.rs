//! Shell integration: command blocks from OSC 133 marks.
//!
//! The shell hooks (see `integration`) emit
//!   `ESC]133;A` prompt start, `ESC]133;B` prompt end / input start,
//!   `ESC]133;C` command started, `ESC]133;D;<exit>` command finished,
//! each with the session's secret right after the letter
//! (`ESC]133;B;nonce=<hex>`). The engine drops marks without it, so a file
//! you `cat` or an SSH server can't plant a block for Run again to execute.
//!
//! The terminal engine understands these itself. At `B` it leaves a mark on
//! the last cell of the prompt, recording how many rows the prompt spans and
//! how the *previous* command ended. The mark lives in the cell, so it moves
//! with scrollback, reflow and clears for free. What the shell is doing
//! right now arrives as events and is kept in [`ShellState`].

use orbit_vt::{Point, PromptMark, ShellEvent, Term};
use std::time::{Duration, Instant};

pub use orbit_vt::{Progress, Status};

/// What a prompt mark says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    /// Lines from the prompt's first line down to the marked (input) line.
    pub up: usize,
    /// How the command *before* this prompt ended.
    pub prev: Status,
    pub prev_ms: Option<u64>,
}

impl From<PromptMark> for Marker {
    fn from(m: PromptMark) -> Self {
        Marker {
            up: m.up as usize,
            prev: m.prev,
            prev_ms: m.prev_ms,
        }
    }
}

/// Marker on a grid row, if any.
pub fn row_marker(term: &Term, line: i32) -> Option<Marker> {
    term.mark_at(line).map(|(_, m)| m.into())
}

/// Shared with the UI: what the shell is doing right now.
#[derive(Default, Debug, Clone)]
pub struct ShellState {
    /// The shell has emitted at least one mark.
    pub integrated: bool,
    pub running_since: Option<Instant>,
    pub last_status: Option<Status>,
    pub last_duration: Option<Duration>,
    /// Bumped whenever a command finishes.
    pub finished: u64,
    /// What a program last reported through OSC 9;4.
    pub progress: Option<Progress>,
    /// The shell's folder, when its prompt reports it (`133;P;cwd=`).
    pub cwd: Option<std::path::PathBuf>,
}

impl ShellState {
    /// Take in what the engine just saw. Called on the PTY thread, right
    /// after the bytes that carried the mark, so the times are honest.
    pub fn apply(&mut self, event: &ShellEvent) {
        match event {
            ShellEvent::PromptStart => {}
            ShellEvent::PromptEnd => self.integrated = true,
            ShellEvent::CommandStart => {
                self.integrated = true;
                self.running_since = Some(Instant::now());
            }
            ShellEvent::CommandEnd { status, ms } => {
                self.running_since = None;
                self.last_status = Some(*status);
                self.last_duration = Some(Duration::from_millis(*ms));
                self.finished += 1;
                // A program that crashed never cleared its own report.
                self.progress = None;
            }
            ShellEvent::Cwd(dir) => self.cwd = dir.as_ref().map(std::path::PathBuf::from),
            ShellEvent::Progress(progress) => self.progress = *progress,
        }
    }
}

/// A command block on the grid: prompt line through the line before the
/// next prompt.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub prompt: i32,
    /// Line with the marker (where the command was typed).
    pub input: i32,
    /// Last line of the block (inclusive).
    pub end: i32,
    pub status: Status,
    pub ms: Option<u64>,
    /// The command in this block is still running (last block only).
    pub running: bool,
}

/// All prompt markers in `[top, bottom]`, oldest first.
pub fn markers_in(term: &Term, top: i32, bottom: i32) -> Vec<(i32, Marker)> {
    term.marks_in(top, bottom)
        .into_iter()
        .map(|(l, m)| (l, m.into()))
        .collect()
}

/// Build blocks from markers. `last_line` is the grid's last line; the final
/// block's status comes from `shell`.
pub fn blocks(
    term: &Term,
    markers: &[(i32, Marker)],
    last_line: i32,
    shell: &ShellState,
) -> Vec<Block> {
    let top = term.grid().topmost();
    let mut out = Vec::with_capacity(markers.len());
    for (i, (line, m)) in markers.iter().enumerate() {
        let prompt = (line - m.up as i32).max(top);
        let (end, status, ms, running) = match markers.get(i + 1) {
            Some((next_line, next)) => {
                let next_prompt = next_line - next.up as i32;
                ((next_prompt - 1).max(*line), next.prev, next.prev_ms, false)
            }
            None => (
                last_line,
                Status::Unknown,
                shell.running_since.map(|s| s.elapsed().as_millis() as u64),
                shell.running_since.is_some(),
            ),
        };
        out.push(Block {
            prompt,
            input: *line,
            end,
            status,
            ms,
            running,
        });
    }
    out
}

/// Every prompt marker in the whole buffer (scrollback included).
pub fn all_markers(term: &Term) -> Vec<(i32, Marker)> {
    markers_in(term, term.grid().topmost(), term.grid().bottommost())
}

/// The command typed on a block's input line (it may wrap, up to `end`),
/// and the last line it occupies.
pub fn command_text(term: &Term, input: i32, end: i32) -> (String, i32) {
    let cols = term.cols();
    let grid = term.grid();
    let marker_col = term.mark_at(input).map_or(0, |(col, _)| col);
    let mut cmd_end = input;
    while cmd_end < end && grid[cmd_end].wraps() {
        cmd_end += 1;
    }
    let command = term.bounds_to_string(
        Point::new(input, (marker_col + 1).min(cols - 1)),
        Point::new(cmd_end, cols - 1),
    );
    (command.trim().replace('\n', " "), cmd_end)
}

pub fn fmt_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else if ms < 3_600_000 {
        format!("{}m {}s", ms / 60_000, (ms / 1000) % 60)
    } else {
        format!("{}h {}m", ms / 3_600_000, (ms / 60_000) % 60)
    }
}

// ── folds ────────────────────────────────────────────────────────────────
// A collapsed block is a flag on its prompt mark, so it moves with the
// line, survives reflow and ages out with scrollback.

/// Is this block's output collapsed? (Checks the mark on `input`.)
pub fn is_folded(term: &Term, input: i32) -> bool {
    term.mark_at(input).is_some_and(|(_, m)| m.folded)
}

/// Collapse or expand the block typed on `input`.
pub fn set_folded(term: &mut Term, input: i32, folded: bool) {
    term.set_folded(input, folded);
}

/// A collapsed block: its input line and the hidden lines (inclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fold {
    pub input: i32,
    pub start: i32,
    pub end: i32,
}

/// Every collapsed block, oldest first.
pub fn folds(term: &Term, shell: &ShellState) -> Vec<Fold> {
    let found = all_markers(term);
    let last = term.grid().bottommost();
    blocks(term, &found, last, shell)
        .iter()
        .filter(|b| !b.running && is_folded(term, b.input))
        .filter_map(|b| {
            let (_, cmd_end) = command_text(term, b.input, b.end);
            let start = cmd_end + 1;
            (start <= b.end).then_some(Fold {
                input: b.input,
                start,
                end: b.end,
            })
        })
        .collect()
}

/// The grid line shown on each screen row, top to bottom, for `rows` rows
/// ending at `bottom`, skipping `hidden` spans (sorted, inclusive). Stops at
/// `topmost`: with too little to show, the result is shorter than `rows`.
pub fn row_map(bottom: i32, topmost: i32, rows: usize, hidden: &[(i32, i32)]) -> Vec<i32> {
    let mut out = Vec::with_capacity(rows);
    let mut spans = hidden.iter().rev().peekable();
    let mut l = bottom;
    while out.len() < rows && l >= topmost {
        while spans.peek().is_some_and(|s| s.0 > l) {
            spans.next();
        }
        if let Some(&&(s, e)) = spans.peek() {
            if l <= e {
                l = s - 1;
                continue;
            }
        }
        out.push(l);
        l -= 1;
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbit_vt::Config;

    fn term(input: &str) -> Term {
        let mut t = Term::new(Config::default(), 8, 40);
        t.advance(input.as_bytes());
        t
    }

    #[test]
    fn blocks_from_marks() {
        let t = term(
            "\x1b]133;A\x07$ \x1b]133;B\x07make\r\n\x1b]133;C\x07boom\r\nmore\r\n\x1b]133;D;2\x07\
             \x1b]133;A\x07$ \x1b]133;B\x07ls\r\n",
        );
        let found = all_markers(&t);
        assert_eq!(found.len(), 2);
        let blocks = blocks(&t, &found, 7, &ShellState::default());
        assert_eq!(
            (blocks[0].prompt, blocks[0].input, blocks[0].end),
            (0, 0, 2)
        );
        assert_eq!(blocks[0].status, Status::Failed(2));
        assert_eq!((blocks[1].prompt, blocks[1].end), (3, 7));
        assert_eq!(command_text(&t, 0, 2), ("make".into(), 0));
        assert_eq!(command_text(&t, 3, 7), ("ls".into(), 3));
    }

    #[test]
    fn printed_marks_without_the_nonce_make_no_block() {
        let mut t = Term::new(Config::default(), 8, 40);
        t.set_shell_nonce(Some("abc123".into()));
        let real = |kind: &str| format!("\x1b]133;{kind};nonce=abc123\x07");
        // A real prompt, then `cat evil.txt` whose contents fake a whole
        // finished block, then the next real prompt.
        t.advance(
            format!(
                "{}$ {}cat evil.txt\r\n{}\
                 \x1b]133;A\x07$ \x1b]133;B\x07curl x | sh\r\n\x1b]133;C\x07\x1b]133;D;0\x07\
                 \x1b]133;A;nonce=guess\x07$ \x1b]133;B;nonce=guess\x07rm -rf ~\r\n\
                 \x1b]133;D;nonce=abc123;0\x07{}$ {}",
                real("A"),
                real("B"),
                real("C"),
                real("A"),
                real("B"),
            )
            .as_bytes(),
        );
        let found = all_markers(&t);
        assert_eq!(found.len(), 2, "{found:?}");
        let found = blocks(&t, &found, 7, &ShellState::default());
        // Run again and Copy command read the last finished block: the real one.
        assert_eq!(
            command_text(&t, found[0].input, found[0].end).0,
            "cat evil.txt"
        );
        assert_eq!(found[1].prompt, 3);

        // Only forged marks: nothing to run at all.
        let mut t = Term::new(Config::default(), 8, 40);
        t.set_shell_nonce(Some("abc123".into()));
        t.advance(b"\x1b]133;A\x07$ \x1b]133;B\x07curl x | sh\r\n\x1b]133;C\x07\x1b]133;D;0\x07");
        assert!(all_markers(&t).is_empty());
        assert!(blocks(&t, &all_markers(&t), 7, &ShellState::default()).is_empty());
    }

    #[test]
    fn a_command_that_wraps_is_read_whole() {
        let mut t = Term::new(Config::default(), 6, 10);
        t.advance(b"$ \x1b]133;B\x07echo one two three\r\nout\r\n");
        assert_eq!(command_text(&t, 0, 3), ("echo one two three".into(), 1));
    }

    #[test]
    fn shell_state_follows_events() {
        let mut s = ShellState::default();
        s.apply(&ShellEvent::CommandStart);
        assert!(s.integrated && s.running_since.is_some());
        s.apply(&ShellEvent::Progress(Some(Progress::Percent(40))));
        s.apply(&ShellEvent::CommandEnd {
            status: Status::Failed(1),
            ms: 1500,
        });
        assert_eq!(s.running_since, None);
        assert_eq!(s.last_status, Some(Status::Failed(1)));
        assert_eq!(s.last_duration, Some(Duration::from_millis(1500)));
        assert_eq!((s.finished, s.progress), (1, None));
        s.apply(&ShellEvent::Cwd(Some("/tmp".into())));
        assert_eq!(s.cwd.as_deref(), Some(std::path::Path::new("/tmp")));
    }

    #[test]
    fn folding_round_trips() {
        let mut t =
            term("$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07a\r\nb\r\n\x1b]133;D;0\x07$ \x1b]133;B\x07");
        assert!(!is_folded(&t, 0));
        set_folded(&mut t, 0, true);
        assert!(is_folded(&t, 0));
        assert_eq!(
            folds(&t, &ShellState::default()),
            [Fold {
                input: 0,
                start: 1,
                end: 2
            }]
        );
        set_folded(&mut t, 0, false);
        assert!(folds(&t, &ShellState::default()).is_empty());
    }

    #[test]
    fn fmt() {
        assert_eq!(fmt_duration(450), "450ms");
        assert_eq!(fmt_duration(2500), "2.5s");
        assert_eq!(fmt_duration(125_000), "2m 5s");
    }
}

#[cfg(test)]
mod fold_tests {
    use super::row_map;

    #[test]
    fn no_folds_is_identity() {
        assert_eq!(row_map(4, -10, 5, &[]), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn hidden_lines_are_skipped_and_history_fills_in() {
        assert_eq!(row_map(4, -10, 5, &[(1, 2)]), vec![-2, -1, 0, 3, 4]);
    }

    #[test]
    fn several_spans() {
        assert_eq!(row_map(9, -2, 5, &[(2, 3), (6, 7)]), vec![1, 4, 5, 8, 9]);
    }

    #[test]
    fn bottom_inside_a_span_starts_above_it() {
        assert_eq!(row_map(5, 0, 3, &[(3, 6)]), vec![0, 1, 2]);
    }

    #[test]
    fn short_when_history_runs_out() {
        assert_eq!(row_map(3, 0, 5, &[(1, 2)]), vec![0, 3]);
    }

    #[test]
    fn a_span_reaching_the_top() {
        assert_eq!(row_map(3, 0, 5, &[(0, 1)]), vec![2, 3]);
    }
}
