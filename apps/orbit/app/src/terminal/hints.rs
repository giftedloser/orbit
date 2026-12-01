//! Hint mode: find the things worth grabbing on screen (links, file paths,
//! addresses, git hashes) and give each a short label to type.
//!
//! Scanning works on logical lines: rows joined where the terminal soft-
//! wrapped them, so a long URL that wraps is still one target.

use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Url,
    Path,
    Addr,
    Hash,
    /// `#123`: an issue or pull request.
    Issue,
}

impl Kind {
    /// What the plain label key does with it.
    pub fn verb(self) -> &'static str {
        match self {
            Kind::Url => "Opened",
            _ => "Copied",
        }
    }
}

/// One thing on screen, possibly spanning several rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub text: String,
    pub kind: Kind,
    /// (viewport row, start col, end col exclusive)
    pub spans: Vec<(usize, usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct Hint {
    pub target: Target,
    pub label: String,
}

/// Can this link be handed to the OS? Programs can print a hyperlink to any
/// scheme, and custom ones launch apps, so only the ordinary ones open.
pub fn openable(url: &str) -> bool {
    const SCHEMES: &[&str] = &[
        "http", "https", "ftp", "sftp", "ssh", "telnet", "mailto", "file",
    ];
    url.split_once(':')
        .is_some_and(|(s, _)| SCHEMES.contains(&s.to_ascii_lowercase().as_str()))
}

/// What following a link does.
#[derive(Debug, PartialEq, Eq)]
pub enum LinkAction {
    /// Hand it to the browser or the scheme's own app.
    Open(String),
    /// A local file: show it in Finder or Explorer, never run or open it.
    /// A program can print an OSC 8 link whose text reads like a web page
    /// while it points at a downloaded `.command`, `.app` or `.exe`.
    Reveal(std::path::PathBuf),
    /// An unknown scheme, or a `file:` URL with no path.
    Refuse,
}

pub fn link_action(url: &str) -> LinkAction {
    if !openable(url) {
        return LinkAction::Refuse;
    }
    let is_file = url
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("file:"));
    if !is_file {
        return LinkAction::Open(url.to_string());
    }
    let normalized = format!("file:{}", &url[5..]);
    match file_url_path(&normalized) {
        Some(path) => LinkAction::Reveal(path),
        None => LinkAction::Refuse,
    }
}

/// A link's target as it may be shown: controls and the characters that
/// reorder text (bidi overrides and isolates) spelled out as `\u{…}`, so
/// the address can't disguise itself, and cut at 300 characters.
pub fn visible_uri(uri: &str) -> String {
    let mut out = String::new();
    for (i, c) in uri.chars().enumerate() {
        if i == 300 {
            out.push('…');
            break;
        }
        let hidden = c.is_control()
            || matches!(
                c,
                '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            );
        if hidden {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// The local path in a `file:` URL. Tools like `ls --hyperlink` write
/// `file://hostname/path%20here`: the host is skipped, escapes decoded.
pub fn file_url_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| path.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    let text = String::from_utf8_lossy(&out).into_owned();
    // Windows: /C:/Users/x is C:/Users/x.
    let is_drive = text.as_bytes().get(2) == Some(&b':');
    Some(if cfg!(windows) && is_drive {
        std::path::PathBuf::from(&text[1..])
    } else {
        std::path::PathBuf::from(text)
    })
}

/// A visible row: its cells as chars (one per column) and whether it
/// soft-wraps into the next row.
pub struct Row {
    pub chars: Vec<char>,
    pub wraps: bool,
    /// OSC 8 hyperlink per column, if any.
    pub links: Vec<Option<String>>,
}

fn url_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?:https?|file|ssh|ftp|sftp)://[^\s"'<>`│{}|\\^]+"#).expect("url regex")
    })
}

fn path_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // Paths with a slash (absolute, ~/, ./, ../ or relative a/b), or a bare
    // file name with a :line suffix (main.rs:12:5). Optional :line[:col].
    R.get_or_init(|| {
        let unix = r"(?:(?:~|\.{1,2})?/)?[\w.@%+~-]+(?:/[\w.@%+~-]+)+/?(?::\d+(?::\d+)?)?|[\w.-]+\.[A-Za-z][A-Za-z0-9]{0,9}:\d+(?::\d+)?|(?:~|\.{1,2})?/[\w.@%+~-]+/?";
        // Drive paths only on Windows, where `x:/y` isn't a word and a path.
        let pattern = if cfg!(windows) {
            format!(r"[A-Za-z]:[\\/][\w.@%+~\\/-]+(?::\d+(?::\d+)?)?|{unix}")
        } else {
            unix.to_string()
        };
        Regex::new(&pattern).expect("path regex")
    })
}

fn issue_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:^|[\s(\[,:])(#[0-9]{1,6})(?:$|[\s)\],.:;])").unwrap())
}

fn hash_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\b[0-9a-f]{7,40}\b").expect("hash regex"))
}

/// Trim punctuation that ends a sentence rather than the link, keeping a
/// closing bracket that pairs with one inside.
fn trim_url(s: &str) -> &str {
    let mut s = s;
    while let Some(c) = s.chars().last() {
        let close = match c {
            ')' => Some('('),
            ']' => Some('['),
            _ => None,
        };
        let drop = match close {
            Some(open) => s.matches(open).count() < s.matches(c).count(),
            None => matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '>'),
        };
        if !drop {
            break;
        }
        s = &s[..s.len() - c.len_utf8()];
    }
    s
}

/// Candidate spans (byte ranges) in one logical line, best kind first; no
/// two overlap. `path_ok` vets file paths (e.g. that they exist).
pub fn scan(line: &str, path_ok: &dyn Fn(&str) -> bool) -> Vec<(usize, usize, Kind)> {
    let mut out: Vec<(usize, usize, Kind)> = Vec::new();
    let free = |out: &Vec<(usize, usize, Kind)>, s: usize, e: usize| {
        out.iter().all(|&(a, b, _)| e <= a || s >= b)
    };
    for m in url_re().find_iter(line) {
        let t = trim_url(m.as_str());
        if t.len() > m.as_str().find("://").unwrap_or(0) + 3 {
            out.push((m.start(), m.start() + t.len(), Kind::Url));
        }
    }
    for m in path_re().find_iter(line) {
        let t = m.as_str().trim_end_matches(['.', ',', ';', ':']);
        let (s, e) = (m.start(), m.start() + t.len());
        // Skip lone "/" and things like 1/2 or 12/03/2026.
        let file = t.split(':').next().unwrap_or(t);
        if file.len() < 2 || file.chars().all(|c| c.is_ascii_digit() || c == '/') {
            continue;
        }
        if free(&out, s, e) && path_ok(file) {
            out.push((s, e, Kind::Path));
        }
    }
    for (s, e, k) in super::highlight::classify(line) {
        if k == super::highlight::Kind::Addr && free(&out, s, e) {
            out.push((s, e, Kind::Addr));
        }
    }
    for m in hash_re().find_iter(line) {
        let t = m.as_str();
        let has_digit = t.chars().any(|c| c.is_ascii_digit());
        let has_alpha = t.chars().any(|c| c.is_ascii_alphabetic());
        if has_digit && has_alpha && free(&out, m.start(), m.end()) {
            out.push((m.start(), m.end(), Kind::Hash));
        }
    }
    for c in issue_re().captures_iter(line) {
        if let Some(m) = c.get(1) {
            if free(&out, m.start(), m.end()) {
                out.push((m.start(), m.end(), Kind::Issue));
            }
        }
    }
    out.sort_by_key(|t| t.0);
    out
}

/// Every target on the visible rows, top to bottom. OSC 8 hyperlinks come
/// first (their text can be anything); then text patterns.
pub fn targets(rows: &[Row], path_ok: &dyn Fn(&str) -> bool) -> Vec<Target> {
    let mut found: Vec<Target> = Vec::new();

    // OSC 8: runs of cells sharing one URI.
    for (r, row) in rows.iter().enumerate() {
        let mut c = 0;
        while c < row.links.len() {
            if let Some(uri) = &row.links[c] {
                let s = c;
                while c < row.links.len() && row.links[c].as_ref() == Some(uri) {
                    c += 1;
                }
                // Continue a link that wrapped from the row above.
                if s == 0 && r > 0 && rows[r - 1].wraps {
                    if let Some(prev) = found.last_mut().filter(|t| &t.text == uri) {
                        if prev.spans.last().is_some_and(|sp| sp.0 + 1 == r) {
                            prev.spans.push((r, s, c));
                            continue;
                        }
                    }
                }
                found.push(Target {
                    text: uri.clone(),
                    kind: Kind::Url,
                    spans: vec![(r, s, c)],
                });
            } else {
                c += 1;
            }
        }
    }

    // Text patterns over logical lines.
    let mut r = 0;
    while r < rows.len() {
        let mut line = String::new();
        // byte offset -> (row, col)
        let mut at: Vec<(usize, usize)> = Vec::new();
        loop {
            for (c, ch) in rows[r].chars.iter().enumerate() {
                let ch = if *ch == '\0' { ' ' } else { *ch };
                for _ in 0..ch.len_utf8() {
                    at.push((r, c));
                }
                line.push(ch);
            }
            if !(rows[r].wraps && r + 1 < rows.len()) {
                break;
            }
            r += 1;
        }
        r += 1;
        for (s, e, kind) in scan(&line, path_ok) {
            let (sr, sc) = at[s];
            let (er, ec) = at[e - 1];
            // Already covered by an OSC 8 link?
            if found.iter().any(|t| {
                t.spans
                    .iter()
                    .any(|&(row, a, b)| row == sr && sc < b && ec >= a)
            }) {
                continue;
            }
            let mut spans = Vec::new();
            for (row, cells) in rows.iter().enumerate().take(er + 1).skip(sr) {
                let a = if row == sr { sc } else { 0 };
                let b = if row == er { ec + 1 } else { cells.chars.len() };
                spans.push((row, a, b));
            }
            found.push(Target {
                text: line[s..e].to_string(),
                kind,
                spans,
            });
        }
    }
    found.sort_by_key(|t| (t.spans[0].0, t.spans[0].1));
    // The same text twice keeps the lowest (most recent) occurrence only.
    let mut seen = std::collections::HashSet::new();
    let mut unique: Vec<Target> = Vec::new();
    for t in found.into_iter().rev() {
        if seen.insert(t.text.clone()) {
            unique.push(t);
        }
    }
    unique.reverse();
    unique
}

/// Home row first, then the rest: easy keys for the likeliest targets.
const ALPHABET: &[u8] = b"fjdkslaghrueiwoqptyvmcxbnz";

/// Labels for `n` targets, prefix-free: as many single letters as possible,
/// the remaining letters used as prefixes for two-letter labels.
pub fn labels(n: usize) -> Vec<String> {
    let a = ALPHABET.len();
    if n <= a {
        return ALPHABET[..n]
            .iter()
            .map(|&c| (c as char).to_string())
            .collect();
    }
    let mut prefixes = 1;
    while (a - prefixes) + prefixes * a < n && prefixes < a {
        prefixes += 1;
    }
    let singles = a - prefixes;
    let mut out: Vec<String> = ALPHABET[..singles]
        .iter()
        .map(|&c| (c as char).to_string())
        .collect();
    'outer: for &p in &ALPHABET[singles..] {
        for &c in ALPHABET {
            if out.len() >= n {
                break 'outer;
            }
            out.push(format!("{}{}", p as char, c as char));
        }
    }
    out.truncate(n);
    out
}

/// Targets with labels; the bottom of the screen (newest output) gets the
/// easiest keys.
pub fn label(targets: Vec<Target>) -> Vec<Hint> {
    let n = targets.len();
    let names = labels(n);
    targets
        .into_iter()
        .rev()
        .zip(names)
        .map(|(target, label)| Hint { target, label })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<(&str, Kind)> {
        scan(line, &|_| true)
            .into_iter()
            .map(|(s, e, k)| (&line[s..e], k))
            .collect()
    }

    fn row(s: &str, wraps: bool) -> Row {
        Row {
            chars: s.chars().collect(),
            wraps,
            links: vec![None; s.chars().count()],
        }
    }

    #[test]
    fn file_links_are_revealed_never_opened() {
        let reveal = |u: &str| match link_action(u) {
            LinkAction::Reveal(p) => p.to_string_lossy().replace('\\', "/"),
            other => panic!("{u}: {other:?}"),
        };
        assert!(reveal("file:///Users/x/Downloads/docs.command").ends_with("docs.command"));
        assert!(reveal("file://host/tmp/a%20b.app").ends_with("/tmp/a b.app"));
        // The scheme in any case is still a file.
        assert!(reveal("FILE:///tmp/x.exe").ends_with("/tmp/x.exe"));
        assert!(reveal("File://h/tmp/y.bat").ends_with("/tmp/y.bat"));
        // No path to reveal: nothing happens.
        assert_eq!(link_action("file:"), LinkAction::Refuse);
        assert_eq!(link_action("file:relative.exe"), LinkAction::Refuse);
        assert_eq!(link_action("vscode://x"), LinkAction::Refuse);
        assert_eq!(
            link_action("https://example.com"),
            LinkAction::Open("https://example.com".into())
        );
    }

    #[test]
    fn link_targets_show_what_they_hide() {
        assert_eq!(visible_uri("https://a.dev/x"), "https://a.dev/x");
        assert_eq!(
            visible_uri("file:///tmp/\u{202e}fdp.exe"),
            "file:///tmp/\\u{202e}fdp.exe"
        );
        assert_eq!(visible_uri("a\u{7}b"), "a\\u{7}b");
        assert_eq!(visible_uri(&"x".repeat(400)).chars().count(), 301);
    }

    #[test]
    fn finds_each_kind() {
        let k = kinds(
            "see https://example.com/a?b=1. in src/main.rs:12:5 from 192.0.2.21:22 at 1dab0ff",
        );
        assert_eq!(
            k,
            vec![
                ("https://example.com/a?b=1", Kind::Url),
                ("src/main.rs:12:5", Kind::Path),
                ("192.0.2.21:22", Kind::Addr),
                ("1dab0ff", Kind::Hash),
            ]
        );
    }

    #[test]
    fn url_brackets_and_markdown() {
        assert_eq!(
            kinds("(https://en.wikipedia.org/wiki/Rust_(language))")[0].0,
            "https://en.wikipedia.org/wiki/Rust_(language)"
        );
        assert_eq!(kinds("[x](https://a.dev/x)")[0].0, "https://a.dev/x");
    }

    #[test]
    fn paths() {
        assert_eq!(kinds("~/src/orbit")[0], ("~/src/orbit", Kind::Path));
        assert_eq!(kinds("./scripts/check.sh")[0].0, "./scripts/check.sh");
        assert_eq!(kinds("/etc/hosts")[0].0, "/etc/hosts");
        assert_eq!(
            kinds("error at queue.rs:88")[0],
            ("queue.rs:88", Kind::Path)
        );
        // Not paths: fractions, dates, lone slashes.
        assert!(kinds("3/4 done on 12/03/2026 / ok").is_empty());
    }

    #[test]
    fn paths_must_pass_the_check() {
        let none = scan("open src/missing.rs now", &|_| false);
        assert!(none.is_empty());
    }

    #[test]
    fn hashes_need_letters_and_digits() {
        assert!(kinds("deadbeef 12345678").is_empty());
        assert_eq!(kinds("commit 988b80a")[0], ("988b80a", Kind::Hash));
    }

    #[test]
    fn issue_references() {
        assert_eq!(kinds("fixes #128 today")[0], ("#128", Kind::Issue));
        assert_eq!(kinds("(#7)")[0], ("#7", Kind::Issue));
        // Colours, headings and anchors aren't issues.
        assert!(kinds("color: #fff123").is_empty());
        assert!(kinds("page#128").is_empty());
        assert!(kinds("# 12").is_empty());
    }

    #[test]
    fn wrapped_url_is_one_target() {
        let rows = vec![
            row("go to https://exam", true),
            row("ple.com/docs now", false),
        ];
        let t = targets(&rows, &|_| true);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].text, "https://example.com/docs");
        assert_eq!(t[0].spans, vec![(0, 6, 18), (1, 0, 12)]);
    }

    #[test]
    fn osc8_links_win() {
        let mut r = row("docs here", false);
        for link in &mut r.links[..4] {
            *link = Some("https://orbit.dev/docs".into());
        }
        let t = targets(&[r], &|_| true);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].text, "https://orbit.dev/docs");
        assert_eq!(t[0].spans, vec![(0, 0, 4)]);
    }

    #[test]
    fn duplicates_keep_the_newest() {
        let rows = vec![
            row("1dab0ff", false),
            row("x", false),
            row("1dab0ff", false),
        ];
        let t = targets(&rows, &|_| true);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].spans[0].0, 2);
    }

    #[test]
    fn file_urls() {
        use std::path::PathBuf;
        // What `ls --hyperlink` prints: a host and percent escapes.
        assert_eq!(
            file_url_path("file://mac.local/Users/me/My%20Folder/a%20b.txt"),
            Some(PathBuf::from("/Users/me/My Folder/a b.txt"))
        );
        assert_eq!(
            file_url_path("file:///etc/hosts"),
            Some(PathBuf::from("/etc/hosts"))
        );
        assert_eq!(
            file_url_path("file:///caf%C3%A9/50%.txt"),
            Some(PathBuf::from("/café/50%.txt"))
        );
        assert_eq!(file_url_path("https://a.dev/x"), None);
    }

    #[test]
    fn only_ordinary_schemes_open() {
        assert!(openable("https://example.com"));
        assert!(openable("HTTP://example.com"));
        assert!(openable("file:///etc/hosts"));
        assert!(openable("mailto:me@example.com"));
        assert!(!openable("x-evil://launch"));
        assert!(!openable("javascript:alert(1)"));
        assert!(!openable("no-scheme-here"));
    }

    #[test]
    fn labels_are_prefix_free() {
        for n in [1, 5, 26, 27, 60, 200] {
            let l = labels(n);
            assert_eq!(l.len(), n);
            for a in &l {
                for b in &l {
                    if a != b {
                        assert!(!b.starts_with(a.as_str()), "{a} prefixes {b} (n={n})");
                    }
                }
            }
        }
        assert_eq!(labels(3), vec!["f", "j", "d"]);
    }

    #[test]
    fn newest_gets_easiest_label() {
        let rows = vec![row("1dab0ff", false), row("988b80a", false)];
        let h = label(targets(&rows, &|_| true));
        let bottom = h.iter().find(|h| h.target.text == "988b80a").unwrap();
        assert_eq!(bottom.label, "f");
    }
}
