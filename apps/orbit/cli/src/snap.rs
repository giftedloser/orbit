//! `orbit snap -- <command>`: run a command and save what it printed as a
//! picture.
//!
//! The command runs on a real pseudoterminal (orbit-pty), so it colours its
//! output as it would for a person. Its output goes through Orbit's terminal
//! engine (orbit-vt), and the resulting grid is written out as an SVG: text
//! you can select and search, sharp at any size, with no screenshot tool and
//! no window involved.

use orbit_pty::{Command, Size};
use orbit_vt::{Cell, Color, Config, Event, Flags, Term};
use std::{
    fmt::Write as _,
    io::{Read, Write},
    sync::mpsc,
    time::{Duration, Instant},
};

/// The Orbit theme.
const BG: &str = "#0a0b0d";
const FG: &str = "#e6e2dc";
const BAR: &str = "#131416";
const LINE: &str = "#232427";
const MUTED: &str = "#6f6b66";
const OK: &str = "#6fc28b";
const ERR: &str = "#ee6a5f";
const ANSI: [&str; 16] = [
    "#1b1c1f", "#f0786c", "#86cf8e", "#f0c464", "#7aaed6", "#d29be0", "#7fcfc8", "#dedad3",
    "#4e4b47", "#ff9083", "#a3e3a6", "#ffd884", "#99c6ec", "#e6b6f2", "#9fe3dc", "#f7f4ef",
];

const FONT_SIZE: f32 = 14.0;
const CELL_W: f32 = 8.4;
const CELL_H: f32 = 20.0;
const PAD: f32 = 16.0;
const BAR_H: f32 = 36.0;

pub struct Options {
    pub cols: usize,
    pub out: String,
    pub title: Option<String>,
    pub timeout: Duration,
    pub command: Vec<String>,
}

const USAGE: &str = "usage: orbit snap [--cols N] [--out file.svg] [--title text] [--timeout seconds] -- <command> [args]";

pub fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        cols: 100,
        out: "orbit-snap.svg".into(),
        title: None,
        timeout: Duration::from_secs(120),
        command: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--" => {
                options.command = it.cloned().collect();
                break;
            }
            "--cols" => {
                options.cols = value("--cols")?
                    .parse()
                    .ok()
                    .filter(|n| (20..=400).contains(n))
                    .ok_or("--cols takes a number from 20 to 400")?;
            }
            "--out" | "-o" => options.out = value("--out")?,
            "--title" => options.title = Some(value("--title")?),
            "--timeout" => {
                let seconds: u64 = value("--timeout")?
                    .parse()
                    .map_err(|_| "--timeout takes a number of seconds")?;
                options.timeout = Duration::from_secs(seconds);
            }
            // No `--`: everything from the first plain word is the command.
            _ if !arg.starts_with('-') => {
                options.command = std::iter::once(arg.clone()).chain(it.cloned()).collect();
                break;
            }
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    if options.command.is_empty() {
        return Err(USAGE.into());
    }
    Ok(options)
}

pub fn run(args: &[String]) -> bool {
    let options = match parse(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return false;
        }
    };
    let (term, code) = match capture(&options) {
        Ok(done) => done,
        Err(e) => {
            eprintln!("orbit snap: couldn't run {}: {e}", options.command[0]);
            return false;
        }
    };
    let title = options
        .title
        .clone()
        .unwrap_or_else(|| options.command.join(" "));
    let svg = render(&term, &title, code);
    if let Err(e) = std::fs::write(&options.out, svg) {
        eprintln!("orbit snap: couldn't write {}: {e}", options.out);
        return false;
    }
    println!("{}", options.out);
    true
}

/// Run the command to its end on a pseudoterminal and return the terminal
/// it drew on, with its exit code.
fn capture(options: &Options) -> std::io::Result<(Term, Option<i32>)> {
    // Tall, so nothing a short command prints is lost to scrolling, and a
    // deep scrollback for the ones that print a lot.
    let lines = 50;
    let size = Size {
        rows: lines as u16,
        cols: options.cols as u16,
        cell_width: CELL_W as u16,
        cell_height: CELL_H as u16,
    };
    let command = Command {
        program: Some(options.command[0].clone()),
        args: options.command[1..].to_vec(),
        env: vec![
            ("TERM".into(), "xterm-256color".into()),
            ("COLORTERM".into(), "truecolor".into()),
            ("TERM_PROGRAM".into(), "Orbit".into()),
        ],
        ..Default::default()
    };
    let mut pty = orbit_pty::spawn(&command, size)?;
    let mut term = Term::new(
        Config {
            scrollback: 2000,
            ..Config::default()
        },
        lines,
        options.cols,
    );

    let (bytes, received) = mpsc::channel::<Vec<u8>>();
    let mut reader = pty.reader;
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 64 << 10];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || bytes.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let (exit, exited) = mpsc::channel();
    let child = pty.child.clone();
    std::thread::spawn(move || {
        let _ = exit.send(child.wait());
    });

    let deadline = Instant::now() + options.timeout;
    let mut code = None;
    let mut finished: Option<Instant> = None;
    loop {
        match received.recv_timeout(Duration::from_millis(40)) {
            Ok(chunk) => {
                term.advance(&chunk);
                // A program that asks the terminal something (its size, the
                // cursor's position) waits for the answer.
                for event in term.take_events() {
                    if let Event::PtyWrite(reply) = event {
                        let _ = pty.writer.write_all(reply.as_bytes());
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if finished.is_none() {
            if let Ok(status) = exited.try_recv() {
                code = status;
                finished = Some(Instant::now());
            }
        }
        // After the program exits, give its last output a moment to arrive.
        if finished.is_some_and(|at| at.elapsed() > Duration::from_millis(400)) {
            break;
        }
        if Instant::now() > deadline {
            eprintln!("orbit snap: still running after the timeout; showing what there is");
            pty.child.kill();
            break;
        }
    }
    // The output can end before the exit status is in (on Unix the terminal
    // closes the moment the program does).
    if finished.is_none() {
        if let Ok(status) = exited.recv_timeout(Duration::from_secs(2)) {
            code = status;
        }
    }
    Ok((term, code))
}

fn palette(index: u8) -> String {
    match index {
        0..=15 => ANSI[index as usize].to_string(),
        16..=231 => {
            let i = index - 16;
            let step = |v: u8| if v == 0 { 0 } else { 55 + 40 * v as u32 };
            format!(
                "#{:02x}{:02x}{:02x}",
                step(i / 36),
                step(i / 6 % 6),
                step(i % 6)
            )
        }
        _ => {
            let v = 8 + 10 * (index as u32 - 232);
            format!("#{v:02x}{v:02x}{v:02x}")
        }
    }
}

fn css(color: Color, default: &str) -> String {
    match color {
        Color::Default => default.to_string(),
        Color::Indexed(i) => palette(i),
        Color::Rgb(c) => format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b),
    }
}

/// How a cell is drawn: foreground, background (if any), and decorations.
#[derive(Clone, PartialEq)]
struct Style {
    fg: String,
    bg: Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    dim: bool,
}

fn style_of(cell: &Cell) -> Style {
    let inverse = cell.flags.contains(Flags::INVERSE);
    let mut fg = css(cell.fg, FG);
    let mut bg = (cell.bg != Color::Default).then(|| css(cell.bg, BG));
    if inverse {
        let old_fg = std::mem::replace(&mut fg, bg.take().unwrap_or_else(|| BG.to_string()));
        bg = Some(old_fg);
    }
    Style {
        fg,
        bg,
        bold: cell.flags.contains(Flags::BOLD),
        italic: cell.flags.contains(Flags::ITALIC),
        underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
        strike: cell.flags.contains(Flags::STRIKEOUT),
        dim: cell.flags.contains(Flags::DIM),
    }
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Not allowed in XML at all.
            c if (c as u32) < 0x20 && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
}

/// The terminal as an SVG: a window with a title bar, then every row of
/// scrollback and screen, blank tail trimmed.
pub fn render(term: &Term, title: &str, code: Option<i32>) -> String {
    let grid = term.grid();
    let cols = term.cols();
    let mut last = grid.bottommost();
    while last > grid.topmost() && grid[last].is_clear() {
        last -= 1;
    }
    // A program that cleared the screen leaves blank rows on top too.
    let mut first = grid.topmost();
    while first < last && grid[first].is_clear() {
        first += 1;
    }
    let rows = (last - first + 1) as usize;

    let width = PAD * 2.0 + cols as f32 * CELL_W;
    let height = BAR_H + PAD * 1.5 + rows as f32 * CELL_H;
    let mut svg = String::with_capacity(rows * cols * 8);
    let _ = write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img">"#
    );
    svg.push_str("<title>");
    escape(title, &mut svg);
    svg.push_str("</title>");
    let _ = write!(
        svg,
        r#"<style>text{{font-family:"Geist Mono",ui-monospace,"SF Mono",Menlo,Consolas,"DejaVu Sans Mono",monospace;font-size:{FONT_SIZE}px;white-space:pre}}.b{{font-weight:700}}.i{{font-style:italic}}.d{{opacity:.6}}</style>"#
    );
    let _ = write!(
        svg,
        r#"<rect width="{width}" height="{height}" rx="10" fill="{BG}" stroke="{LINE}"/><path d="M0 {BAR_H}H{width}" stroke="{LINE}"/><rect x="1" y="1" width="{}" height="{}" rx="9" fill="{BAR}"/><rect x="1" y="18" width="{}" height="{}" fill="{BAR}"/>"#,
        width - 2.0,
        BAR_H - 1.0,
        width - 2.0,
        BAR_H - 18.5,
    );
    for i in 0..3 {
        let _ = write!(
            svg,
            r##"<circle cx="{}" cy="{}" r="4.5" fill="#303135"/>"##,
            PAD + 4.0 + i as f32 * 15.0,
            BAR_H / 2.0
        );
    }
    // The title, shortened to what fits between the dots and the status.
    let room = ((width - 220.0) / 7.4).max(8.0) as usize;
    let shown: String = if title.chars().count() > room {
        title.chars().take(room - 1).chain(['…']).collect()
    } else {
        title.to_string()
    };
    let _ = write!(
        svg,
        r#"<text x="{}" y="{}" fill="{MUTED}" text-anchor="middle" font-size="12.5">"#,
        width / 2.0,
        BAR_H / 2.0 + 4.5
    );
    escape(&shown, &mut svg);
    svg.push_str("</text>");
    if let Some(code) = code {
        let (text, color) = if code == 0 {
            ("exit 0".to_string(), OK)
        } else {
            (format!("exit {code}"), ERR)
        };
        let _ = write!(
            svg,
            r#"<text x="{}" y="{}" fill="{color}" text-anchor="end" font-size="12.5">{text}</text>"#,
            width - PAD,
            BAR_H / 2.0 + 4.5
        );
    }

    let top = BAR_H + PAD * 0.75;
    let mut text = String::new();
    for (row, line) in (first..=last).enumerate() {
        let cells = &grid[line];
        let y = top + row as f32 * CELL_H;
        let mut col = 0;
        while col < cols {
            let cell = &cells[col];
            if cell.flags.intersects(Flags::SPACERS) {
                col += 1;
                continue;
            }
            let style = style_of(cell);
            let wide = cell.flags.contains(Flags::WIDE);
            // A run: neighbours drawn the same way. Wide characters stand
            // alone so each lands exactly on its two cells.
            let start = col;
            text.clear();
            loop {
                let c = &cells[col];
                text.push(if c.flags.contains(Flags::HIDDEN) || c.c == '\t' {
                    ' '
                } else {
                    c.c
                });
                text.extend(term.zerowidth(c));
                col += if c.flags.contains(Flags::WIDE) { 2 } else { 1 };
                if wide || col >= cols {
                    break;
                }
                let next = &cells[col];
                if next.flags.intersects(Flags::SPACERS | Flags::WIDE) || style_of(next) != style {
                    break;
                }
            }
            let x = PAD + start as f32 * CELL_W;
            let span = (col.min(cols) - start) as f32 * CELL_W;
            if let Some(bg) = &style.bg {
                let _ = write!(
                    svg,
                    r#"<rect x="{x:.1}" y="{y:.1}" width="{:.1}" height="{CELL_H}" fill="{bg}"/>"#,
                    span + 0.3
                );
            }
            if text.trim().is_empty() && !style.underline && !style.strike {
                continue;
            }
            let mut classes = String::new();
            for (on, class) in [(style.bold, "b"), (style.italic, "i"), (style.dim, "d")] {
                if on {
                    if !classes.is_empty() {
                        classes.push(' ');
                    }
                    classes.push_str(class);
                }
            }
            let decoration = match (style.underline, style.strike) {
                (true, true) => r#" text-decoration="underline line-through""#,
                (true, false) => r#" text-decoration="underline""#,
                (false, true) => r#" text-decoration="line-through""#,
                _ => "",
            };
            // `textLength` pins the run to its cells whatever font the
            // viewer has.
            let _ = write!(
                svg,
                r#"<text x="{x:.1}" y="{:.1}" fill="{}" textLength="{span:.1}" lengthAdjust="spacingAndGlyphs"{decoration}"#,
                y + CELL_H * 0.72,
                style.fg
            );
            if !classes.is_empty() {
                let _ = write!(svg, r#" class="{classes}""#);
            }
            svg.push('>');
            escape(&text, &mut svg);
            svg.push_str("</text>");
        }
    }
    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(input: &str) -> Term {
        let mut t = Term::new(Config::default(), 10, 40);
        t.advance(input.as_bytes());
        t
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn options() {
        let o = parse(&strings(&[
            "--cols",
            "80",
            "-o",
            "x.svg",
            "--",
            "git",
            "log",
            "--oneline",
        ]))
        .unwrap();
        assert_eq!((o.cols, o.out.as_str()), (80, "x.svg"));
        assert_eq!(o.command, ["git", "log", "--oneline"]);
        // The `--` is optional when the command doesn't start with a dash.
        let o = parse(&strings(&["cargo", "test", "--release"])).unwrap();
        assert_eq!(o.command, ["cargo", "test", "--release"]);
        assert!(parse(&strings(&["--cols", "5", "ls"])).is_err());
        assert!(parse(&strings(&["--cols", "80"])).is_err());
        assert!(parse(&strings(&["--nope", "ls"])).is_err());
    }

    #[test]
    fn text_colours_and_the_exit_code_are_drawn() {
        let t = term("plain \x1b[1;31mred & <bold>\x1b[0m\r\n\x1b[42m ok \x1b[0m\r\n\r\n\r\n");
        let svg = render(&t, "make \"all\"", Some(2));
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains(">plain </text>"));
        // Escaped, bold, and in the theme's red.
        assert!(svg.contains(r##"fill="#f0786c""##));
        assert!(svg.contains(r#"class="b">red &amp; &lt;bold&gt;</text>"#));
        // A background is a rectangle under the text.
        assert!(svg.contains(r##"fill="#86cf8e"/>"##));
        assert!(svg.contains("<title>make &quot;all&quot;</title>"));
        assert!(svg.contains(">exit 2</text>"));
        // Two rows of output: the blank tail is not part of the picture.
        let height: f32 = svg
            .split("height=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(height, BAR_H + PAD * 1.5 + 2.0 * CELL_H);
    }

    #[test]
    fn wide_characters_are_pinned_to_two_cells() {
        let svg = render(&term("a世b"), "t", None);
        let wide = format!(
            r#"textLength="{:.1}" lengthAdjust="spacingAndGlyphs">世</text>"#,
            CELL_W * 2.0
        );
        assert!(svg.contains(&wide), "{svg}");
    }

    #[test]
    fn the_256_colour_palette() {
        assert_eq!(palette(1), "#f0786c");
        assert_eq!(palette(16), "#000000");
        assert_eq!(palette(231), "#ffffff");
        assert_eq!(palette(196), "#ff0000");
        assert_eq!(palette(232), "#080808");
        assert_eq!(palette(255), "#eeeeee");
    }

    #[test]
    fn a_real_command_is_captured() {
        let command = if cfg!(windows) {
            strings(&["cmd.exe", "/d", "/c", "echo snap-works&& exit 3"])
        } else {
            strings(&[
                "/bin/sh",
                "-c",
                "printf '\\033[32msnap-works\\033[0m\\n'; exit 3",
            ])
        };
        let options = Options {
            cols: 60,
            out: String::new(),
            title: None,
            timeout: Duration::from_secs(30),
            command,
        };
        let (term, code) = capture(&options).unwrap();
        assert_eq!(code, Some(3));
        let svg = render(&term, "test", code);
        assert!(svg.contains("snap-works"), "{svg}");
        assert!(svg.contains(">exit 3</text>"));
    }
}
