//! Throughput of orbit-vt beside alacritty_terminal, on the same bytes.
//!
//!   cargo run -p orbit-vt --release --example bench
//!
//! Each workload is generated in memory, fed to both engines in 64 KiB reads
//! (what a PTY loop does), and timed over several runs; the best run counts.
//! No rendering and no PTY: this measures the engine alone.

use alacritty_terminal::{
    event::VoidListener,
    term::{test::TermSize, Config as AConfig, Term as ATerm},
    vte::ansi,
};
use orbit_vt::{Config, Term};
use std::{fmt::Write as _, time::Instant};

const LINES: usize = 50;
const COLS: usize = 160;
const SCROLLBACK: usize = 10_000;
const READ: usize = 64 << 10;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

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

fn fill(target: usize, mut line: impl FnMut(&mut String, &mut Rng)) -> Vec<u8> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut out = String::with_capacity(target + 4096);
    while out.len() < target {
        line(&mut out, &mut rng);
    }
    out.into_bytes()
}

/// `cat` of a source file or a log: words, spaces, newlines.
fn plain_text(target: usize) -> Vec<u8> {
    fill(target, |out, rng| {
        for _ in 0..(4 + rng.below(18)) {
            out.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
            out.push(' ');
        }
        out.push_str("\r\n");
    })
}

/// Lines longer than the screen is wide: every one soft-wraps.
fn long_lines(target: usize) -> Vec<u8> {
    fill(target, |out, rng| {
        for _ in 0..(60 + rng.below(60)) {
            out.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
            out.push(' ');
        }
        out.push_str("\r\n");
    })
}

/// Compiler or `ls --color` output: a colour change every word or two.
fn colored(target: usize) -> Vec<u8> {
    fill(target, |out, rng| {
        for _ in 0..(4 + rng.below(14)) {
            match rng.below(5) {
                0 => write!(out, "\x1b[1;{}m", 31 + rng.below(6)).unwrap(),
                1 => write!(out, "\x1b[38;5;{}m", rng.below(256)).unwrap(),
                2 => write!(
                    out,
                    "\x1b[38;2;{};{};{}m",
                    rng.below(256),
                    rng.below(256),
                    rng.below(256)
                )
                .unwrap(),
                3 => out.push_str("\x1b[0m"),
                _ => {}
            }
            out.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
            out.push(' ');
        }
        out.push_str("\x1b[0m\r\n");
    })
}

/// Text that is mostly not ASCII: CJK, accents, emoji.
fn unicode(target: usize) -> Vec<u8> {
    const BITS: &[&str] = &[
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
    fill(target, |out, rng| {
        for _ in 0..(4 + rng.below(14)) {
            out.push_str(BITS[rng.below(BITS.len() as u64) as usize]);
            out.push(' ');
        }
        out.push_str("\r\n");
    })
}

/// A full-screen program repainting: cursor addressing, colours, erases.
fn tui(target: usize) -> Vec<u8> {
    let mut out = String::from("\x1b[?1049h");
    let mut rng = Rng(0x1234_5678_9abc_def1);
    while out.len() < target {
        out.push_str("\x1b[H");
        for row in 1..=LINES {
            write!(out, "\x1b[{row};1H\x1b[48;5;{}m", 232 + rng.below(8)).unwrap();
            let mut col = 0;
            while col < COLS - 12 {
                let w = WORDS[rng.below(WORDS.len() as u64) as usize];
                write!(out, "\x1b[38;5;{}m{w} ", rng.below(256)).unwrap();
                col += w.len() + 1;
            }
            out.push_str("\x1b[K");
        }
    }
    out.push_str("\x1b[?1049l");
    out.into_bytes()
}

/// An editor scrolling inside a region with a status line under it.
fn scroll_region(target: usize) -> Vec<u8> {
    let mut out = format!("\x1b[1;{}r", LINES - 1);
    let mut rng = Rng(0x0fed_cba9_8765_4321);
    while out.len() < target {
        write!(out, "\x1b[{};1H\r\n", LINES - 1).unwrap();
        for _ in 0..(3 + rng.below(10)) {
            out.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
            out.push(' ');
        }
    }
    out.push_str("\x1b[r");
    out.into_bytes()
}

fn best<F: FnMut()>(mut f: F) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..7 {
        let t = Instant::now();
        f();
        best = best.min(t.elapsed().as_secs_f64());
    }
    best
}

fn run_orbit(data: &[u8]) -> f64 {
    best(|| {
        let config = Config {
            scrollback: SCROLLBACK,
            ..Config::default()
        };
        let mut term = Term::new(config, LINES, COLS);
        for chunk in data.chunks(READ) {
            term.advance(chunk);
        }
        std::hint::black_box(term.cursor());
    })
}

fn run_alacritty(data: &[u8]) -> f64 {
    best(|| {
        let config = AConfig {
            scrolling_history: SCROLLBACK,
            ..AConfig::default()
        };
        let mut term = ATerm::new(config, &TermSize::new(COLS, LINES), VoidListener);
        let mut parser: ansi::Processor = ansi::Processor::new();
        for chunk in data.chunks(READ) {
            parser.advance(&mut term, chunk);
        }
        std::hint::black_box(term.grid().cursor.point);
    })
}

fn main() {
    let size: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(64)
        << 20;
    type Workload = (&'static str, fn(usize) -> Vec<u8>);
    let workloads: [Workload; 6] = [
        ("plain text", plain_text),
        ("long lines (wrapping)", long_lines),
        ("coloured output", colored),
        ("unicode text", unicode),
        ("full-screen repaint", tui),
        ("scrolling region", scroll_region),
    ];

    println!(
        "{} MiB per workload, {LINES}x{COLS}, {SCROLLBACK} rows of scrollback, best of 7\n",
        size >> 20
    );
    println!("| workload | orbit-vt | alacritty_terminal | ratio |");
    println!("|---|---:|---:|---:|");
    for (name, make) in workloads {
        let data = make(size);
        let mib = data.len() as f64 / (1 << 20) as f64;
        let orbit = mib / run_orbit(&data);
        let alacritty = mib / run_alacritty(&data);
        println!(
            "| {name} | {orbit:.0} MiB/s | {alacritty:.0} MiB/s | {:.2}x |",
            orbit / alacritty
        );
    }

    println!(
        "\ncell: {} bytes (alacritty_terminal: {})",
        std::mem::size_of::<orbit_vt::Cell>(),
        std::mem::size_of::<alacritty_terminal::term::cell::Cell>()
    );
}
