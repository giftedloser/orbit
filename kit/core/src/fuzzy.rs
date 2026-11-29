//! A small, allocation-light fuzzy matcher tuned for command palettes:
//! subsequence matching with bonuses for word starts, consecutive runs and
//! prefix hits. Fast enough to score thousands of items per keystroke.

/// Returns `(score, matched char indices)` or `None` when `query` is not a
/// subsequence of `text`. Case-insensitive. Higher score is better.
pub fn score(query: &str, text: &str) -> Option<(i32, Vec<usize>)> {
    if query.is_empty() {
        return Some((0, vec![]));
    }
    let q: Vec<char> = query
        .chars()
        .flat_map(|c| c.to_lowercase())
        .filter(|c| !c.is_whitespace())
        .collect();
    if q.is_empty() {
        return Some((0, vec![]));
    }
    let t: Vec<char> = text.chars().collect();
    let tl: Vec<char> = t
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();

    // Greedy forward pass to check feasibility, then a backward pass that
    // tightens the match window (like fzf v1) for better highlights.
    let mut qi = 0;
    let mut end = 0;
    for (i, &c) in tl.iter().enumerate() {
        if c == q[qi] {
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
        if tl[i] == q[qi - 1] {
            qi -= 1;
            if qi == 0 {
                start = i;
                break;
            }
        }
    }

    let mut positions = Vec::with_capacity(q.len());
    let mut score = 0i32;
    let mut qi = 0;
    let mut prev: Option<usize> = None;
    for i in start..=end {
        if qi < q.len() && tl[i] == q[qi] {
            let mut s = 16;
            let boundary = i == 0
                || matches!(t[i - 1], ' ' | '-' | '_' | '/' | '.' | ':' | '@')
                || (t[i - 1].is_lowercase() && t[i].is_uppercase());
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
            positions.push(i);
            prev = Some(i);
            qi += 1;
        }
    }
    // Prefer shorter strings when scores tie.
    score -= (t.len() as i32 / 8).min(10);
    Some((score, positions))
}

#[cfg(test)]
mod tests {
    use super::*;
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
