//! Smart output highlighting: colour uncoloured output by meaning. Link
//! states, errors, addresses, durations and timestamps get the theme's
//! terminal colours. Only cells the program left in the default colour are
//! touched, and never inside full-screen apps.

use regex::Regex;
use std::{collections::HashMap, rc::Rc, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// up, established, connected, ok…
    Good,
    /// down, failed, error, refused…
    Bad,
    /// admin down, warning, pending…
    Warn,
    /// IPv4/IPv6 (with prefix/port), MAC addresses.
    Addr,
    /// Durations, percentages, sizes.
    Number,
    /// Timestamps: de-emphasised.
    Dim,
}

fn rules() -> &'static [(Regex, Kind)] {
    static R: OnceLock<Vec<(Regex, Kind)>> = OnceLock::new();
    R.get_or_init(|| {
        let r = |p: &str| Regex::new(p).expect("valid highlight regex");
        vec![
            // Timestamps first so their digits don't read as numbers.
            (
                r(r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:?\d{2})?\b|\b(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) +\d{1,2} +\d{2}:\d{2}:\d{2}(\.\d+)?\b"),
                Kind::Dim,
            ),
            (
                r(r"(?i)\badmin(istratively)?[ -]down\b|\berr-disabled\b|\b(warning|warn|degraded|pending|retrying|deprecated|flapping)\b"),
                Kind::Warn,
            ),
            (
                r(r"(?i)\b(down|failed|failure|fail|error|errors|denied|refused|unreachable|timed out|timeout|offline|fatal|critical|notconnect|disconnected|panic|aborted)\b"),
                Kind::Bad,
            ),
            (
                r(r"(?i)\b(up|connected|established|estab|full|forwarding|running|healthy|online|success|successful|succeeded|passed|ok|active)\b"),
                Kind::Good,
            ),
            // MAC: aa:bb:cc:dd:ee:ff / aa-bb-… / aabb.ccdd.eeff
            (
                r(r"(?i)\b([0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b|\b[0-9a-f]{4}\.[0-9a-f]{4}\.[0-9a-f]{4}\b"),
                Kind::Addr,
            ),
            // IPv4 with optional /prefix or :port.
            (
                r(r"\b(25[0-5]|2[0-4]\d|1?\d?\d)(\.(25[0-5]|2[0-4]\d|1?\d?\d)){3}(/\d{1,2}|:\d{1,5})?\b"),
                Kind::Addr,
            ),
            // IPv6 (filtered below so plain times like 12:34:56 don't match).
            (
                r(r"(?i)\b(?:[0-9a-f]{0,4}:){2,7}[0-9a-f]{0,4}(/\d{1,3})?"),
                Kind::Addr,
            ),
            (
                r(r"\b\d+(\.\d+)?%|\b\d+w\d+d\b|\b\d+d\d+h\b|\b\d+(\.\d+)?(ms|µs|us|ns)\b|\b\d+ (years?|weeks?|days?|hours?|minutes?|mins?|seconds?|secs?)\b|\b\d+(\.\d+)?\s?(KiB|MiB|GiB|TiB|KB|MB|GB|TB)\b"),
                Kind::Number,
            ),
        ]
    })
}

fn plausible_ipv6(s: &str) -> bool {
    let s = s.split('/').next().unwrap_or(s);
    // Needs "::" or a hex letter, and enough groups; rules out 12:34:56.
    (s.contains("::") || s.chars().any(|c| c.is_ascii_alphabetic()))
        && s.matches(':').count() >= 2
        && s.len() >= 6
}

/// Spans (byte ranges) in `line` and what they mean. Earlier rules win
/// where matches overlap.
pub fn classify(line: &str) -> Vec<(usize, usize, Kind)> {
    let mut out: Vec<(usize, usize, Kind)> = Vec::new();
    if line.trim().is_empty() {
        return out;
    }
    for (re, kind) in rules() {
        for m in re.find_iter(line) {
            if *kind == Kind::Addr && m.as_str().contains(':') && !m.as_str().contains('.') {
                let t = m.as_str();
                let is_mac = t.len() == 17 && t.matches(':').count() == 5;
                if !is_mac && !plausible_ipv6(t) {
                    continue;
                }
            }
            let (s, e) = (m.start(), m.end());
            if s == e || out.iter().any(|&(a, b, _)| s < b && a < e) {
                continue;
            }
            out.push((s, e, *kind));
        }
    }
    out
}

/// Per-column kinds for one grid row (0 = none, else `Kind as u8 + 1`).
/// `None` when nothing on the row is highlighted.
pub fn row_kinds(cells: impl Iterator<Item = char>) -> Option<Vec<u8>> {
    let mut text = String::new();
    let mut col_at: Vec<usize> = Vec::new();
    let mut ncols = 0;
    for (c, ch) in cells.enumerate() {
        let ch = if ch == '\0' { ' ' } else { ch };
        let start = text.len();
        text.push(ch);
        col_at.extend(std::iter::repeat_n(c, text.len() - start));
        ncols = c + 1;
    }
    let spans = classify(&text);
    if spans.is_empty() {
        return None;
    }
    let mut kinds = vec![0u8; ncols];
    for (s, e, k) in spans {
        let (c0, c1) = (col_at[s], col_at[e - 1]);
        for slot in &mut kinds[c0..=c1] {
            *slot = k as u8 + 1;
        }
    }
    Some(kinds)
}

/// `row_kinds` remembered by a row's text: frames mostly redraw the rows of
/// the frame before, and scrolling only moves them. Holds what's on screen
/// and no more.
#[derive(Default)]
pub struct RowCache {
    last: HashMap<u64, Option<Rc<[u8]>>>,
    now: HashMap<u64, Option<Rc<[u8]>>>,
}

impl RowCache {
    /// Call once per frame, before the first `row`.
    pub fn start_frame(&mut self) {
        std::mem::swap(&mut self.last, &mut self.now);
        self.now.clear();
    }

    pub fn row(&mut self, cells: impl Iterator<Item = char> + Clone) -> Option<Rc<[u8]>> {
        let key = cells.clone().fold(0xcbf2_9ce4_8422_2325, |h: u64, c| {
            (h.rotate_left(5) ^ c as u64).wrapping_mul(0x517c_c1b7_2722_0a95)
        });
        if let Some(kinds) = self.now.get(&key) {
            return kinds.clone();
        }
        let kinds = match self.last.remove(&key) {
            Some(kinds) => kinds,
            None => row_kinds(cells).map(Rc::from),
        };
        self.now.insert(key, kinds.clone());
        kinds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<(&str, Kind)> {
        classify(line)
            .into_iter()
            .map(|(s, e, k)| (&line[s..e], k))
            .collect()
    }

    #[test]
    fn network_output() {
        let k = kinds("GigabitEthernet1/0/5   unassigned  YES unset  administratively down down");
        assert!(k.contains(&("administratively down", Kind::Warn)));
        assert!(k.contains(&("down", Kind::Bad)));
        let k = kinds("Vlan10   10.10.0.1   YES manual up   up");
        assert!(k.contains(&("10.10.0.1", Kind::Addr)));
        assert_eq!(k.iter().filter(|x| x.1 == Kind::Good).count(), 2);
        let k = kinds("10.255.0.1  4 65000  82144 82131 0 0 20w2d  421");
        assert!(k.contains(&("20w2d", Kind::Number)));
        assert!(kinds("route 192.168.0.0/24 via fe80::1%en0")
            .iter()
            .any(|x| x.0 == "192.168.0.0/24"));
        assert!(kinds("addr fe80::1c2:3ff:fe4d:5e6f")
            .iter()
            .any(|x| x.1 == Kind::Addr));
        assert!(kinds("mac 00:1a:2b:3c:4d:5e")
            .iter()
            .any(|x| x.0 == "00:1a:2b:3c:4d:5e"));
    }

    #[test]
    fn leaves_plain_text_alone() {
        assert!(kinds("compiling orbit v0.1.0").is_empty());
        // Times are not IPv6.
        assert!(!kinds("took 12:34:56 total")
            .iter()
            .any(|x| x.1 == Kind::Addr));
        // "shutdown" is not "down".
        assert!(kinds("shutdown").is_empty());
    }

    #[test]
    fn row_kinds_cover_whole_span() {
        let row = "at Nov  1 18:56:00 x";
        let k = row_kinds(row.chars()).unwrap();
        let dim = Kind::Dim as u8 + 1;
        assert!(k[3..18].iter().all(|x| *x == dim), "{k:?}");
        assert_eq!(k[0], 0);
        assert_eq!(k[19], 0);
    }

    #[test]
    fn login_banner_timestamp() {
        let line = "Last login: Sun Nov  1 18:56:00 on ttys000";
        let k = kinds(line);
        assert_eq!(k, vec![("Nov  1 18:56:00", Kind::Dim)], "{k:?}");
    }

    #[test]
    fn timestamps_dim() {
        let k = kinds(
            "May  9 04:11:22.041 UTC: %LINK-3-UPDOWN: Interface Gi1/0/3, changed state to down",
        );
        assert_eq!(k[0].1, Kind::Dim);
        assert!(k.contains(&("down", Kind::Bad)));
    }

    #[test]
    fn row_cache_matches_and_keeps_only_whats_on_screen() {
        let mut cache = RowCache::default();
        let line = "link up, 10.0.0.1 failed in 12ms";
        cache.start_frame();
        let first = cache.row(line.chars());
        assert_eq!(first.as_deref(), row_kinds(line.chars()).as_deref());
        assert!(cache.row("nothing to see".chars()).is_none());

        // The next frame reuses the row, wherever it moved to.
        cache.start_frame();
        let again = cache.row(line.chars()).unwrap();
        assert!(Rc::ptr_eq(&again, first.as_ref().unwrap()));

        // Rows that left the screen are forgotten.
        cache.start_frame();
        cache.start_frame();
        assert!(cache.last.is_empty() && cache.now.is_empty());
    }
}
