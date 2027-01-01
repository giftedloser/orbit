//! A small, allocation-light fuzzy matcher tuned for command palettes:
//! subsequence matching with bonuses for word starts, consecutive runs and
//! prefix hits. Fast enough to score thousands of items per keystroke.

/// Returns `(score, matched char indices)` or `None` when `query` is not a
/// subsequence of `text`. Case-insensitive. Higher score is better.
pub fn score(query: &str, text: &str) -> Option<(i32, Vec<usize>)> {
    Query::new(query).score(text)
}

/// Prepare once per keystroke and reuse for the entire list.
pub struct Query(Vec<char>);

impl Query {
    pub fn new(query: &str) -> Self {
        Self(
            query
                .chars()
                .flat_map(char::to_lowercase)
                .filter(|c| !c.is_whitespace())
                .collect(),
        )
    }

    pub fn score(&self, text: &str) -> Option<(i32, Vec<usize>)> {
        self.evaluate::<true>(text)
    }

    /// For result lists that don't highlight individual characters.
    pub fn rank(&self, text: &str) -> Option<i32> {
        self.evaluate::<false>(text).map(|hit| hit.0)
    }

    fn evaluate<const HIGHLIGHT: bool>(&self, text: &str) -> Option<(i32, Vec<usize>)> {
        if self.0.is_empty() {
            return Some((0, vec![]));
        }
        if self.0.len() > text.len() {
            return None;
        }
        // ASCII byte offsets are already character indices. Only materialize
        // characters when random access needs to cross UTF-8 boundaries.
        if text.is_ascii() {
            self.match_chars::<HIGHLIGHT>(text.len(), |i| text.as_bytes()[i] as char)
        } else {
            let chars: Vec<_> = text.chars().collect();
            self.match_chars::<HIGHLIGHT>(chars.len(), |i| chars[i])
        }
    }

    fn match_chars<const HIGHLIGHT: bool>(
        &self,
        len: usize,
        at: impl Fn(usize) -> char,
    ) -> Option<(i32, Vec<usize>)> {
        let q = &self.0;
        let lower = |i| {
            let c = at(i);
            if c.is_ascii() {
                c.to_ascii_lowercase()
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        };
        // Greedy forward pass to check feasibility, then a backward pass that
        // tightens the match window (like fzf v1) for better highlights.
        let mut qi = 0;
        let mut end = 0;
        for i in 0..len {
            if lower(i) == q[qi] {
                qi += 1;
                if qi == q.len() {
                    end = i;
                    break;
                }
            }
        }
        if qi < q.len() {
            return None;
        }
        let mut qi = q.len();
        let mut start = end;
        for i in (0..=end).rev() {
            if lower(i) == q[qi - 1] {
                qi -= 1;
                if qi == 0 {
                    start = i;
                    break;
                }
            }
        }

        let mut positions = Vec::with_capacity(if HIGHLIGHT { q.len() } else { 0 });
        let mut score = 0i32;
        let mut qi = 0;
        let mut prev: Option<usize> = None;
        for i in start..=end {
            if qi < q.len() && lower(i) == q[qi] {
                let mut s = 16;
                let boundary = i == 0
                    || matches!(at(i - 1), ' ' | '-' | '_' | '/' | '.' | ':' | '@')
                    || (at(i - 1).is_lowercase() && at(i).is_uppercase());
                if boundary {
                    s += 24;
                }
                if let Some(p) = prev {
                    if p + 1 == i {
                        s += 20;
                    } else {
                        s -= ((i - p - 1) as i32).min(12);
                    }
                }
                if i == 0 {
                    s += 16;
                }
                score += s;
                if HIGHLIGHT {
                    positions.push(i);
                }
                prev = Some(i);
                qi += 1;
            }
        }
        // Prefer shorter strings when scores tie.
        score -= (len as i32 / 8).min(10);
        Some((score, positions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prepared_queries_preserve_character_offsets() {
        let query = Query::new(" é T ");
        let hit = query.score("🚀Étoile Tab").unwrap();
        assert_eq!(hit.1, [1, 2]);
        assert_eq!(query.rank("🚀Étoile Tab"), Some(hit.0));
        assert_eq!(query.rank("Tab"), None);
        assert_eq!(Query::new("  ").rank("any"), Some(0));
    }

    #[test]
    fn basics() {
        assert!(score("nt", "New Tab").is_some());
        assert!(score("xyz", "New Tab").is_none());
        let (a, _) = score("nt", "New Tab").unwrap();
        let (b, _) = score("nt", "Mountain").unwrap();
        assert!(a > b, "word starts should win");
        let (_, pos) = score("ntab", "New Tab").unwrap();
        assert_eq!(pos, vec![0, 4, 5, 6]);
    }
}
