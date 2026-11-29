//! How orbit looks. Colours come from the terminal's own palette, so output
//! follows the theme; Braille gives bars and graphs, which Orbit draws as
//! round dots. Piped output is plain text with no escapes.

use std::{
    env,
    io::{IsTerminal, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub struct Ui {
    color: bool,
    pub live: bool,
    orbit: bool,
    accent: String,
}

impl Ui {
    pub fn new() -> Self {
        let live = std::io::stdout().is_terminal();
        let accent = env::var("ORBIT_ACCENT")
            .ok()
            .filter(|a| !a.is_empty())
            .map(|a| format!("38;2;{a}"))
            .unwrap_or_else(|| "33".into());
        Ui {
            color: live && env::var_os("NO_COLOR").is_none(),
            live,
            orbit: live && env::var("TERM_PROGRAM").is_ok_and(|t| t == "Orbit"),
            accent,
        }
    }

    fn paint(&self, code: &str, s: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub fn accent(&self, s: &str) -> String {
        self.paint(&self.accent, s)
    }
    pub fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }
    pub fn ok(&self, s: &str) -> String {
        self.paint("32", s)
    }
    pub fn warn(&self, s: &str) -> String {
        self.paint("33", s)
    }
    pub fn err(&self, s: &str) -> String {
        self.paint("31", s)
    }

    /// The title line: the mark (in Orbit), the command, what it's about.
    pub fn head(&self, title: &str, detail: &str) {
        let mark = if self.orbit {
            format!("{} ", self.accent("\u{10C0DE}"))
        } else {
            String::new()
        };
        println!("{mark}{}  {}", self.bold(title), self.dim(detail));
        println!();
    }

    pub fn field(&self, label: &str, value: &str) {
        println!("  {}{value}", self.dim(&format!("{label:<10}")));
    }

    /// Report progress to the terminal: the hairline along the pane.
    pub fn progress(&self, percent: Option<u8>) {
        if self.orbit {
            match percent {
                Some(p) => print!("\x1b]9;4;1;{p}\x1b\\"),
                None => print!("\x1b]9;4;0;\x1b\\"),
            }
            let _ = std::io::stdout().flush();
        }
    }

    /// Dots turning beside `label` until the guard drops.
    pub fn spin(&self, label: &str) -> Spinner {
        let stop = Arc::new(AtomicBool::new(false));
        if !self.live {
            return Spinner { stop, thread: None };
        }
        let flag = stop.clone();
        let (accent, dim) = (self.accent.clone(), self.dim(label));
        let color = self.color;
        let thread = thread::spawn(move || {
            const FRAMES: [char; 8] = ['⣾', '⣽', '⣻', '⢿', '⡿', '⣟', '⣯', '⣷'];
            let mut i = 0;
            while !flag.load(Ordering::Relaxed) {
                let f = FRAMES[i % FRAMES.len()];
                if color {
                    print!("\r\x1b[K\x1b[{accent}m{f}\x1b[0m {dim}");
                } else {
                    print!("\r{f} {dim}");
                }
                let _ = std::io::stdout().flush();
                i += 1;
                thread::sleep(Duration::from_millis(80));
            }
            print!("\r\x1b[K");
            let _ = std::io::stdout().flush();
        });
        Spinner {
            stop,
            thread: Some(thread),
        }
    }
}

pub struct Spinner {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A Braille column pair: each side filled from the bottom, 0..=4 dots.
fn braille(left: u8, right: u8) -> char {
    const L: [u32; 4] = [0x40, 0x04, 0x02, 0x01];
    const R: [u32; 4] = [0x80, 0x20, 0x10, 0x08];
    let mut v = 0;
    for (i, (l, r)) in L.iter().zip(R).enumerate() {
        if (left as usize) > i {
            v |= l;
        }
        if (right as usize) > i {
            v |= r;
        }
    }
    char::from_u32(0x2800 + v).unwrap_or(' ')
}

/// The newest samples as a dot graph, two to a cell, scaled to `max`.
/// `None` is a lost sample: an empty column.
pub fn sparkline(samples: &[Option<f32>], width: usize, max: f32) -> String {
    let take = samples.len().min(width * 2);
    let tail = &samples[samples.len() - take..];
    let level = |s: Option<f32>| match s {
        Some(v) if max > 0.0 => (1.0 + (v / max).clamp(0.0, 1.0) * 3.0).round() as u8,
        Some(_) => 1,
        None => 0,
    };
    let mut out: String = tail
        .chunks(2)
        .map(|c| braille(level(c[0]), c.get(1).copied().map_or(0, level)))
        .collect();
    while out.chars().count() < width {
        out.push('⠀');
    }
    out
}

/// A dot bar `width` cells long.
pub fn bar(share: f32, width: usize) -> (String, String) {
    let filled = (share.clamp(0.0, 1.0) * width as f32).round() as usize;
    ("⣿".repeat(filled), "⣀".repeat(width - filled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn braille_fills_from_the_bottom() {
        assert_eq!(braille(0, 0), '\u{2800}');
        assert_eq!(braille(1, 0), '⡀');
        assert_eq!(braille(0, 1), '⢀');
        assert_eq!(braille(4, 4), '⣿');
    }

    #[test]
    fn sparkline_scales_and_pads() {
        let s = sparkline(&[Some(10.0), Some(10.0)], 3, 10.0);
        assert_eq!(s.chars().count(), 3);
        assert_eq!(s.chars().next(), Some('⣿'));
    }

    #[test]
    fn sparkline_keeps_the_newest() {
        let samples: Vec<_> = (0..100).map(|_| Some(1.0)).collect();
        assert_eq!(sparkline(&samples, 10, 1.0), "⣿".repeat(10));
    }

    #[test]
    fn lost_samples_are_gaps() {
        let s = sparkline(&[None, Some(1.0)], 1, 1.0);
        assert_eq!(s, braille(0, 4).to_string());
    }

    #[test]
    fn bars_add_up() {
        let (a, b) = bar(0.5, 10);
        assert_eq!((a.chars().count(), b.chars().count()), (5, 5));
        assert_eq!(bar(2.0, 4).1, "");
    }
}
