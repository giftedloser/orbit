//! orbit-vt for the browser.
//!
//! A plain C interface over the engine, compiled to WebAssembly with no
//! bindings generator and no JavaScript glue beyond what `site/` writes by
//! hand. The page writes bytes into the terminal, asks for a frame (a flat
//! buffer it reads straight out of wasm memory), and draws it on a canvas.
//!
//! The same generator the test suite fuzzes with is linked in, so the page
//! can run the fuzzer on the visitor's machine.

use orbit_vt::{Color, Config, CursorShape, Event, Flags, Mode, Point, Scroll, Status, Term};

#[path = "../../vt/tests/common/mod.rs"]
mod generator;

#[cfg(target_family = "wasm")]
#[link(wasm_import_module = "host")]
extern "C" {
    /// `performance.now()`.
    fn now_ms() -> f64;
}

#[cfg(target_family = "wasm")]
fn clock() -> u64 {
    unsafe { now_ms() as u64 }
}

/// Bytes per cell in a frame: code point, foreground, background (u32
/// each), flags (u16), colour kinds and markers (u8), spare (u8).
const CELL: usize = 16;
/// u32 fields before the cells: columns, lines, cursor row, cursor column,
/// cursor shape, mode bits, history rows, rows scrolled back.
const HEADER: usize = 8;

pub struct Web {
    term: Term,
    input: Vec<u8>,
    frame: Vec<u8>,
    replies: Vec<u8>,
    title: Vec<u8>,
    text: Vec<u8>,
    bells: u32,
}

impl Web {
    fn new(lines: usize, cols: usize, scrollback: usize) -> Web {
        #[allow(unused_mut)]
        let mut term = Term::new(
            Config {
                scrollback,
                ..Config::default()
            },
            lines,
            cols,
        );
        #[cfg(target_family = "wasm")]
        term.set_clock(clock);
        Web {
            term,
            input: Vec::new(),
            frame: Vec::new(),
            replies: Vec::new(),
            title: Vec::new(),
            text: Vec::new(),
            bells: 0,
        }
    }

    fn advance(&mut self, len: usize) {
        let len = len.min(self.input.len());
        self.term.advance(&self.input[..len]);
        for event in self.term.take_events() {
            match event {
                Event::PtyWrite(reply) => self.replies.extend_from_slice(reply.as_bytes()),
                Event::Title(title) => self.title = title.into_bytes(),
                Event::ResetTitle => self.title.clear(),
                Event::Bell => self.bells += 1,
                _ => {}
            }
        }
    }

    /// The status of the command block each visible row belongs to:
    /// 0 none, 1 unknown or still running, 2 succeeded, 3 failed. Bit 4 is
    /// set on a block's first row.
    fn block_rows(&self, top: i32, rows: usize) -> Vec<u8> {
        let grid = self.term.grid();
        let marks = self.term.marks_in(grid.topmost(), grid.bottommost());
        let mut out = vec![0u8; rows];
        for (i, (line, mark)) in marks.iter().enumerate() {
            let start = line - mark.up as i32;
            let (end, status) = match marks.get(i + 1) {
                Some((next_line, next)) => (next_line - next.up as i32 - 1, next.prev),
                None => (grid.bottommost(), Status::Unknown),
            };
            let code = match status {
                Status::Unknown => 1,
                Status::Ok => 2,
                Status::Failed(_) => 3,
            };
            for l in start.max(top)..=end.min(top + rows as i32 - 1) {
                let row = (l - top) as usize;
                out[row] = code | if l == start { 16 } else { 0 };
            }
        }
        out
    }

    fn build_frame(&mut self) {
        let term = &self.term;
        let grid = term.grid();
        let (lines, cols) = (term.lines(), term.cols());
        let offset = grid.display_offset();
        let top = -(offset as i32);

        let cursor = term.cursor_point();
        let cursor_row = cursor.line + offset as i32;
        let visible = term.mode().contains(Mode::SHOW_CURSOR) && cursor_row < lines as i32;
        let shape = match term.cursor_style().shape {
            CursorShape::Block => 0,
            CursorShape::Underline => 1,
            CursorShape::Beam => 2,
        };

        let frame = &mut self.frame;
        frame.clear();
        frame.reserve(HEADER * 4 + lines * cols * CELL + lines);
        let mut put = |v: u32| frame.extend_from_slice(&v.to_le_bytes());
        put(cols as u32);
        put(lines as u32);
        put(if visible { cursor_row as u32 } else { u32::MAX });
        put(cursor.col as u32);
        put(shape);
        put(term.mode().bits());
        put(grid.history() as u32);
        put(offset as u32);

        let pack = |c: Color| -> (u32, u8) {
            match c {
                Color::Default => (0, 0),
                Color::Indexed(i) => (i as u32, 1),
                Color::Rgb(rgb) => ((rgb.r as u32) << 16 | (rgb.g as u32) << 8 | rgb.b as u32, 2),
            }
        };
        for line in top..top + lines as i32 {
            for cell in grid[line].iter() {
                let spacer = cell.flags.intersects(Flags::SPACERS);
                let (fg, fg_kind) = pack(cell.fg);
                let (bg, bg_kind) = pack(cell.bg);
                let mut kinds = fg_kind | bg_kind << 2;
                if term.hyperlink(cell).is_some() {
                    kinds |= 1 << 4;
                }
                frame.extend_from_slice(&(if spacer { 0 } else { cell.c as u32 }).to_le_bytes());
                frame.extend_from_slice(&fg.to_le_bytes());
                frame.extend_from_slice(&bg.to_le_bytes());
                frame.extend_from_slice(&cell.flags.bits().to_le_bytes());
                frame.push(kinds);
                // The first combining mark, if it fits in a byte's worth of
                // the combining block; enough for accents on a canvas.
                let mark = term.zerowidth(cell).first().map_or(0, |&z| z as u32);
                frame.push(if (0x300..0x370).contains(&mark) {
                    (mark - 0x300 + 1) as u8
                } else {
                    0
                });
            }
        }
        let blocks = self.block_rows(top, lines);
        self.frame.extend_from_slice(&blocks);
    }
}

fn web<'a>(ptr: *mut Web) -> &'a mut Web {
    unsafe { &mut *ptr }
}

#[no_mangle]
pub extern "C" fn orbit_new(lines: u32, cols: u32, scrollback: u32) -> *mut Web {
    Box::into_raw(Box::new(Web::new(
        lines as usize,
        cols as usize,
        scrollback as usize,
    )))
}

/// # Safety
/// `ptr` came from `orbit_new` and is not used again.
#[no_mangle]
pub unsafe extern "C" fn orbit_drop(ptr: *mut Web) {
    drop(Box::from_raw(ptr));
}

/// Room for `len` bytes of input. Write them there, then call
/// `orbit_advance` with how many were written.
#[no_mangle]
pub extern "C" fn orbit_input(ptr: *mut Web, len: u32) -> *mut u8 {
    let w = web(ptr);
    if w.input.len() < len as usize {
        w.input.resize(len as usize, 0);
    }
    w.input.as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn orbit_advance(ptr: *mut Web, len: u32) {
    web(ptr).advance(len as usize);
}

#[no_mangle]
pub extern "C" fn orbit_resize(ptr: *mut Web, lines: u32, cols: u32) {
    web(ptr).term.resize(lines as usize, cols as usize);
}

/// Scroll the view: positive goes back in time. `i32::MIN` jumps to the
/// bottom.
#[no_mangle]
pub extern "C" fn orbit_scroll(ptr: *mut Web, delta: i32) {
    let term = &mut web(ptr).term;
    if delta == i32::MIN {
        term.scroll_display(Scroll::Bottom);
    } else {
        term.scroll_display(Scroll::Delta(delta));
    }
}

/// Build a frame of what is in view and return where it is. Its length is
/// `orbit_frame_len`.
#[no_mangle]
pub extern "C" fn orbit_frame(ptr: *mut Web) -> *const u8 {
    let w = web(ptr);
    w.build_frame();
    w.frame.as_ptr()
}

#[no_mangle]
pub extern "C" fn orbit_frame_len(ptr: *mut Web) -> u32 {
    web(ptr).frame.len() as u32
}

/// What the terminal answered to queries since the last call.
#[no_mangle]
pub extern "C" fn orbit_replies(ptr: *mut Web) -> *const u8 {
    web(ptr).replies.as_ptr()
}

/// Length of the pending replies; reading it clears them for the next call.
#[no_mangle]
pub extern "C" fn orbit_replies_len(ptr: *mut Web) -> u32 {
    let w = web(ptr);
    let len = w.replies.len() as u32;
    // Kept in place until the next reply overwrites them.
    w.text = std::mem::take(&mut w.replies);
    len
}

#[no_mangle]
pub extern "C" fn orbit_title(ptr: *mut Web) -> *const u8 {
    web(ptr).title.as_ptr()
}

#[no_mangle]
pub extern "C" fn orbit_title_len(ptr: *mut Web) -> u32 {
    web(ptr).title.len() as u32
}

/// Bells rung since the last call.
#[no_mangle]
pub extern "C" fn orbit_bells(ptr: *mut Web) -> u32 {
    std::mem::take(&mut web(ptr).bells)
}

/// Everything in the terminal, scrollback included, as text.
#[no_mangle]
pub extern "C" fn orbit_text(ptr: *mut Web) -> *const u8 {
    let w = web(ptr);
    let grid = w.term.grid();
    let text = w.term.bounds_to_string(
        Point::new(grid.topmost(), 0),
        Point::new(grid.bottommost(), w.term.cols() - 1),
    );
    w.text = text.trim_end_matches('\n').as_bytes().to_vec();
    w.text.as_ptr()
}

#[no_mangle]
pub extern "C" fn orbit_text_len(ptr: *mut Web) -> u32 {
    web(ptr).text.len() as u32
}

/// Entries in the table of rare cell data (links, combining marks, marks).
#[no_mangle]
pub extern "C" fn orbit_extras(ptr: *mut Web) -> u32 {
    web(ptr).term.extras().len() as u32
}

/// Is the terminal sound right now? 1 if every invariant holds.
#[no_mangle]
pub extern "C" fn orbit_validate(ptr: *mut Web) -> u32 {
    web(ptr).term.validate().is_ok() as u32
}

/// Run `cases` fuzz cases starting at `seed`: a generated stream each, with
/// resizes mixed in, checked against the engine's invariants. Returns how
/// many passed (all of them, or the page shows the number that didn't).
#[no_mangle]
pub extern "C" fn orbit_fuzz(seed: u32, cases: u32) -> u32 {
    let mut passed = 0;
    for seed in seed as u64..seed as u64 + cases as u64 {
        let (lines, cols, tokens) = generator::case(seed);
        let mut rng = generator::Rng::new(seed ^ 0x5eed);
        let mut term = Term::new(
            Config {
                scrollback: 60,
                kitty_keyboard: true,
                ..Config::default()
            },
            lines,
            cols,
        );
        let mut sound = true;
        for token in &tokens {
            term.advance(token);
            if rng.below(40) == 0 {
                term.resize(rng.range(1, 30) as usize, rng.range(1, 90) as usize);
                sound &= term.validate().is_ok();
            }
        }
        term.take_events();
        passed += (sound && term.validate().is_ok()) as u32;
    }
    passed
}

/// Bytes of fuzz input `orbit_fuzz` generates for those cases, for showing a
/// rate.
#[no_mangle]
pub extern "C" fn orbit_fuzz_bytes(seed: u32, cases: u32) -> u32 {
    (seed as u64..seed as u64 + cases as u64)
        .map(|s| generator::case(s).2.iter().map(Vec::len).sum::<usize>() as u32)
        .sum()
}

/// Parse `mib` MiB of a generated workload through a fresh 50x160 terminal
/// and return the bytes parsed. The page times the call.
/// Workloads: 0 plain text, 1 coloured output, 2 unicode, 3 full-screen
/// repaint.
#[no_mangle]
pub extern "C" fn orbit_bench(workload: u32, mib: u32) -> u32 {
    let target = (mib as usize) << 20;
    let data = workload_bytes(workload, target.min(4 << 20));
    let mut term = Term::new(
        Config {
            scrollback: 10_000,
            ..Config::default()
        },
        50,
        160,
    );
    let mut done = 0;
    while done < target {
        for chunk in data.chunks(64 << 10) {
            term.advance(chunk);
        }
        done += data.len();
    }
    done as u32
}

fn workload_bytes(workload: u32, target: usize) -> Vec<u8> {
    const WORDS: &[&str] = &[
        "the",
        "quick",
        "brown",
        "fox",
        "jumps",
        "over",
        "lazy",
        "dog",
        "fn",
        "let",
        "mut",
        "impl",
        "struct",
        "return",
        "error",
        "warning",
        "note",
        "src/main.rs",
        "Compiling",
        "Finished",
        "0x7ffd",
        "127.0.0.1",
        "=>",
        "::",
        "{",
        "}",
        "(",
        ")",
        "//",
    ];
    const UNICODE: &[&str] = &[
        "日本語",
        "のテキスト",
        "한국어",
        "中文字符",
        "naïve",
        "café",
        "Ünïcödé",
        "🚀",
        "✓",
        "→",
        "│",
        "──",
        "Ελληνικά",
        "русский",
    ];
    let mut rng = generator::Rng::new(0x0b17);
    let mut out = String::with_capacity(target + 4096);
    if workload == 3 {
        out.push_str("\x1b[?1049h");
    }
    while out.len() < target {
        match workload {
            1 => {
                for _ in 0..rng.range(4, 18) {
                    match rng.below(5) {
                        0 => out.push_str(&format!("\x1b[1;{}m", rng.range(31, 36))),
                        1 => out.push_str(&format!("\x1b[38;5;{}m", rng.below(256))),
                        2 => out.push_str(&format!(
                            "\x1b[38;2;{};{};{}m",
                            rng.below(256),
                            rng.below(256),
                            rng.below(256)
                        )),
                        3 => out.push_str("\x1b[0m"),
                        _ => {}
                    }
                    out.push_str(rng.pick(WORDS));
                    out.push(' ');
                }
                out.push_str("\x1b[0m\r\n");
            }
            2 => {
                for _ in 0..rng.range(4, 18) {
                    out.push_str(rng.pick(UNICODE));
                    out.push(' ');
                }
                out.push_str("\r\n");
            }
            3 => {
                for row in 1..=50 {
                    out.push_str(&format!("\x1b[{row};1H\x1b[48;5;{}m", rng.range(232, 239)));
                    let mut col = 0;
                    while col < 148 {
                        let w = rng.pick(WORDS);
                        out.push_str(&format!("\x1b[38;5;{}m{w} ", rng.below(256)));
                        col += w.len() + 1;
                    }
                    out.push_str("\x1b[K");
                }
            }
            _ => {
                for _ in 0..rng.range(4, 22) {
                    out.push_str(rng.pick(WORDS));
                    out.push(' ');
                }
                out.push_str("\r\n");
            }
        }
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(w: &mut Web, bytes: &[u8]) {
        let ptr = orbit_input(w, bytes.len() as u32);
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len()) };
        orbit_advance(w, bytes.len() as u32);
    }

    fn u32_at(frame: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(frame[i * 4..i * 4 + 4].try_into().unwrap())
    }

    #[test]
    fn a_frame_carries_the_grid_the_cursor_and_the_blocks() {
        let mut w = Web::new(4, 10, 100);
        feed(
            &mut w,
            b"$ \x1b]133;B\x07ok\r\n\x1b]133;C\x07\x1b[31mA\x1b[0m\xe4\xb8\x96\r\n\x1b]133;D;1\x07$ \x1b]133;B\x07",
        );
        w.build_frame();
        let f = &w.frame;
        assert_eq!(f.len(), HEADER * 4 + 4 * 10 * CELL + 4);
        assert_eq!((u32_at(f, 0), u32_at(f, 1)), (10, 4));
        // The cursor sits after the second prompt.
        assert_eq!((u32_at(f, 2), u32_at(f, 3)), (2, 2));

        let cell = |row: usize, col: usize| &f[HEADER * 4 + (row * 10 + col) * CELL..][..CELL];
        // A red 'A', then a wide character and its (empty) second half.
        let a = cell(1, 0);
        assert_eq!(u32::from_le_bytes(a[0..4].try_into().unwrap()), 'A' as u32);
        assert_eq!(
            (u32::from_le_bytes(a[4..8].try_into().unwrap()), a[14] & 3),
            (1, 1)
        );
        assert_eq!(
            u32::from_le_bytes(cell(1, 1)[0..4].try_into().unwrap()),
            '世' as u32
        );
        assert_eq!(u32::from_le_bytes(cell(1, 2)[0..4].try_into().unwrap()), 0);

        // The first command failed; its block is rows 0..=1.
        let blocks = &f[f.len() - 4..];
        assert_eq!(blocks, [3 | 16, 3, 1 | 16, 1]);
    }

    #[test]
    fn replies_and_titles_come_back() {
        let mut w = Web::new(4, 10, 0);
        feed(&mut w, b"\x1b]0;hello\x07\x1b[6n\x07");
        assert_eq!(w.title, b"hello");
        assert_eq!(w.replies, b"\x1b[1;1R");
        assert_eq!(orbit_bells(&mut w), 1);
    }

    #[test]
    fn the_fuzzer_and_the_benchmark_run() {
        assert_eq!(orbit_fuzz(0, 200), 200);
        assert!(orbit_fuzz_bytes(0, 200) > 1000);
        for workload in 0..4 {
            assert!(orbit_bench(workload, 1) >= 1 << 20);
        }
    }
}
