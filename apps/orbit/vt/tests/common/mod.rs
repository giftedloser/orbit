//! The input generator the fuzz tests share: text in several scripts, every
//! escape sequence the engine understands, and plain garbage.

#![allow(dead_code)]

pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.below(hi - lo + 1)
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

const WORDS: &[&str] = &[
    "ls",
    "-la",
    "cargo",
    "build",
    "error:",
    "warning",
    "ok",
    "the",
    "quick",
    "brown",
    "fox",
    "0.1.14",
    "~/src/orbit",
    "$",
    "#",
    "=>",
    "{}",
    "[]",
    "│",
    "─",
    "└",
    "héllo",
    "naïve",
    "über",
];
const WIDE: &[&str] = &["世", "界", "日本語", "한글", "🚀", "🎉", "ｆｕｌｌ", "你好"];
const COMBINING: &[&str] = &[
    "\u{301}", "\u{308}", "\u{20d7}", "\u{200d}", "\u{fe0f}", "\u{200b}",
];

/// A parameter value: usually small enough to land on screen, sometimes
/// zero, missing, or absurd.
fn param(rng: &mut Rng, lines: usize, cols: usize) -> String {
    match rng.below(20) {
        0 => String::new(),
        1 => "0".into(),
        2 => rng.range(0, 70000).to_string(),
        3..=10 => rng.range(1, lines as u64 + 2).to_string(),
        _ => rng.range(1, cols as u64 + 2).to_string(),
    }
}

fn sgr(rng: &mut Rng) -> String {
    let mut parts = Vec::new();
    for _ in 0..rng.range(1, 4) {
        parts.push(match rng.below(16) {
            0 => "0".to_string(),
            1 => String::new(),
            2 => rng
                .pick(&["1", "2", "3", "4", "7", "8", "9", "5", "6"])
                .to_string(),
            3 => rng
                .pick(&["21", "22", "23", "24", "25", "27", "28", "29"])
                .to_string(),
            4 => rng.range(30, 49).to_string(),
            5 => rng.range(90, 107).to_string(),
            6 => format!("{}:{}", 4, rng.below(7)),
            7 => format!("38;5;{}", rng.below(300)),
            8 => format!("48;5;{}", rng.below(256)),
            9 => format!(
                "38;2;{};{};{}",
                rng.below(256),
                rng.below(256),
                rng.below(300)
            ),
            10 => format!(
                "48:2:{}:{}:{}",
                rng.below(256),
                rng.below(256),
                rng.below(256)
            ),
            11 => format!(
                "38:2::{}:{}:{}",
                rng.below(256),
                rng.below(256),
                rng.below(256)
            ),
            12 => format!("58:5:{}", rng.below(256)),
            13 => format!(
                "58;2;{};{};{}",
                rng.below(256),
                rng.below(256),
                rng.below(256)
            ),
            14 => "59".to_string(),
            _ => rng.below(120).to_string(),
        });
    }
    format!("\x1b[{}m", parts.join(";"))
}

fn private_mode(rng: &mut Rng) -> String {
    let mode = *rng.pick(&[
        1, 3, 6, 7, 12, 25, 47, 1000, 1002, 1003, 1004, 1005, 1006, 1007, 1042, 1047, 1049, 2004,
        2026, 9999,
    ]);
    let action = *rng.pick(&["h", "l", "h", "l", "$p"]);
    // Leaving the alternate screen and wrapping are the interesting states;
    // don't sit in the others for long.
    format!("\x1b[?{mode}{action}")
}

fn csi(rng: &mut Rng, lines: usize, cols: usize) -> String {
    let finals = [
        "@", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "P", "S", "T", "X",
        "Z", "`", "a", "b", "d", "e", "f", "g", "n", "r", "s", "u", "c", "t",
    ];
    let f = *rng.pick(&finals);
    let p1 = param(rng, lines, cols);
    match f {
        "H" | "f" | "r" => format!("\x1b[{};{}{}", p1, param(rng, lines, cols), f),
        "J" | "K" | "g" => format!("\x1b[{}{}", rng.pick(&["", "0", "1", "2", "3", "4"]), f),
        "n" => format!("\x1b[{}n", rng.pick(&["5", "6", "7"])),
        "c" => format!("\x1b[{}c", rng.pick(&["", ">", "0", ">0", "1"])),
        "t" => format!("\x1b[{}t", rng.pick(&["14", "18", "22", "23", "22;0", "5"])),
        "s" | "u" => format!("\x1b[{f}"),
        _ => format!("\x1b[{p1}{f}"),
    }
}

fn esc(rng: &mut Rng) -> String {
    rng.pick(&[
        "\x1b7", "\x1b8", "\x1bD", "\x1bE", "\x1bH", "\x1bM", "\x1bM", "\x1bZ", "\x1b=", "\x1b>",
        "\x1b(0", "\x1b(B", "\x1b)0", "\x1b)B", "\x1b*0", "\x1b+B", "\x1b#8", "\x1b\\", "\x1bN",
        "\x1b(A", "\x1b#3",
    ])
    .to_string()
}

fn osc(rng: &mut Rng) -> String {
    let end = *rng.pick(&["\x07", "\x1b\\"]);
    let body = match rng.below(16) {
        0 => format!("0;title {}", rng.below(100)),
        1 => "2;  spaced; with ; semis ".to_string(),
        2 => format!("8;;https://example.com/{}", rng.below(4)),
        3 => "8;id=x:foo=bar;file:///tmp/a;b".to_string(),
        4 => "8;;".to_string(),
        5 => format!("4;{};#{:06x}", rng.below(300), rng.below(1 << 24)),
        6 => format!("4;{};?", rng.below(256)),
        7 => format!(
            "4;{};rgb:{:x}/{:x}/{:x}",
            rng.below(16),
            rng.below(65536),
            rng.below(256),
            rng.below(16)
        ),
        8 => format!("{};?", rng.range(10, 12)),
        9 => format!("{};#{:03x}", rng.range(10, 12), rng.below(4096)),
        10 => "10;?;?;?;?".to_string(),
        11 => format!("104;{}", rng.below(300)),
        12 => rng.pick(&["104", "110", "111", "112"]).to_string(),
        13 => "52;c;aGVsbG8gd29ybGQ=".to_string(),
        14 => "52;c;?".to_string(),
        _ => format!("{};whatever", rng.below(200)),
    };
    format!("\x1b]{body}{end}")
}

fn kitty(rng: &mut Rng) -> String {
    match rng.below(4) {
        0 => "\x1b[?u".to_string(),
        1 => format!("\x1b[>{}u", rng.below(40)),
        2 => format!("\x1b[<{}u", rng.below(3)),
        _ => format!("\x1b[={};{}u", rng.below(40), rng.below(5)),
    }
}

pub fn token(rng: &mut Rng, lines: usize, cols: usize) -> Vec<u8> {
    match rng.below(100) {
        0..=27 => {
            let mut s = String::new();
            for _ in 0..rng.range(1, 6) {
                s.push_str(rng.pick(WORDS));
                s.push(' ');
            }
            s.into_bytes()
        }
        28..=33 => rng.pick(WIDE).as_bytes().to_vec(),
        34..=37 => {
            let mut s = rng.pick(WORDS).to_string();
            for _ in 0..rng.range(1, 3) {
                s.push_str(rng.pick(COMBINING));
            }
            s.into_bytes()
        }
        38..=47 => rng
            .pick(&["\r\n", "\n", "\r", "\r\n", "\n"])
            .as_bytes()
            .to_vec(),
        48..=53 => vec![*rng.pick(&[0x08, 0x09, 0x09, 0x07, 0x0b, 0x0c, 0x0e, 0x0f, 0x00, 0x7f])],
        54..=73 => csi(rng, lines, cols).into_bytes(),
        74..=81 => sgr(rng).into_bytes(),
        82..=86 => private_mode(rng).into_bytes(),
        87..=89 => esc(rng).into_bytes(),
        90..=92 => osc(rng).into_bytes(),
        93 => kitty(rng).into_bytes(),
        94 => format!(
            "\x1b[{}{}",
            rng.pick(&["4", "20", "4;20", "2"]),
            rng.pick(&["h", "l", "$p"])
        )
        .into_bytes(),
        95 => {
            // A long run, to cross the right edge and the bottom.
            let n = rng.range(1, cols as u64 * 3) as usize;
            "abcdefghijklmnopqrstuvwxyz0123456789"
                .bytes()
                .cycle()
                .take(n)
                .collect()
        }
        96 => rng
            .pick(&[
                "\x1b[2J",
                "\x1b[H",
                "\x1b[?1049l",
                "\x1b[?7h",
                "\x1b[4l",
                "\x1bc",
                "\x1b[r",
            ])
            .as_bytes()
            .to_vec(),
        97 => {
            // Garbage that looks like the start of something.
            let mut v = rng
                .pick(&[
                    "\x1b[", "\x1b]", "\x1bP", "\x1b_", "\x1b[?", "\x1b[1;", "\x1b(", "\x1b",
                ])
                .as_bytes()
                .to_vec();
            for _ in 0..rng.below(6) {
                v.push(rng.range(0x20, 0x7e) as u8);
            }
            v
        }
        _ => {
            // Pure noise, invalid UTF-8 included.
            (0..rng.range(1, 12))
                .map(|_| rng.below(256) as u8)
                .collect()
        }
    }
}

/// One generated test case: a screen size and a stream cut into tokens.
pub fn case(seed: u64) -> (usize, usize, Vec<Vec<u8>>) {
    let mut rng = Rng::new(seed);
    let (lines, cols) = match rng.below(10) {
        0 => (24, 80),
        1 => (2, 2),
        2 => (rng.range(2, 6) as usize, rng.range(2, 6) as usize),
        _ => (rng.range(2, 14) as usize, rng.range(2, 40) as usize),
    };
    let n = match rng.below(10) {
        0 => rng.range(200, 600),
        _ => rng.range(1, 120),
    };
    let tokens = (0..n).map(|_| token(&mut rng, lines, cols)).collect();
    (lines, cols, tokens)
}
