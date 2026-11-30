//! Line diff for "expected vs got" output (equals and snapshot assertions).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Same(String),
    Removed(String),
    Added(String),
}

/// Lines of `expected` and `got`, aligned with a longest-common-subsequence
/// diff. Very large inputs fall back to "all removed, all added".
pub fn lines(expected: &str, got: &str) -> Vec<Line> {
    let a: Vec<&str> = expected.lines().collect();
    let b: Vec<&str> = got.lines().collect();
    let (n, m) = (a.len(), b.len());
    if n.saturating_mul(m) > 4_000_000 {
        let mut out: Vec<Line> = a.iter().map(|l| Line::Removed((*l).to_owned())).collect();
        out.extend(b.iter().map(|l| Line::Added((*l).to_owned())));
        return out;
    }
    // lcs[i][j] = LCS length of a[i..] and b[j..].
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(n.max(m));
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(Line::Same(a[i].to_owned()));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(Line::Removed(a[i].to_owned()));
            i += 1;
        } else {
            out.push(Line::Added(b[j].to_owned()));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| Line::Removed((*l).to_owned())));
    out.extend(b[j..].iter().map(|l| Line::Added((*l).to_owned())));
    out
}

/// A diff with unchanged runs collapsed to `context` lines around each
/// change. `None` entries mark omitted lines.
pub fn compact(diff: &[Line], context: usize) -> Vec<Option<&Line>> {
    let changed: Vec<usize> = diff
        .iter()
        .enumerate()
        .filter(|(_, l)| !matches!(l, Line::Same(_)))
        .map(|(i, _)| i)
        .collect();
    let keep = |i: usize| {
        changed
            .iter()
            .any(|&c| i + context >= c && i <= c + context)
    };
    let mut out = Vec::new();
    let mut skipped = false;
    for (i, l) in diff.iter().enumerate() {
        if keep(i) {
            out.push(Some(l));
            skipped = false;
        } else if !skipped {
            out.push(None);
            skipped = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_common_lines() {
        let d = lines("a\nb\nc", "a\nx\nc\nd");
        assert_eq!(
            d,
            vec![
                Line::Same("a".into()),
                Line::Removed("b".into()),
                Line::Added("x".into()),
                Line::Same("c".into()),
                Line::Added("d".into()),
            ]
        );
    }

    #[test]
    fn identical_and_empty_inputs() {
        assert!(lines("same", "same")
            .iter()
            .all(|l| matches!(l, Line::Same(_))));
        assert_eq!(lines("", "x"), vec![Line::Added("x".into())]);
    }

    #[test]
    fn compact_keeps_context_around_changes() {
        let a = (1..=20)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let b = a.replace("\n10\n", "\nten\n");
        let d = lines(&a, &b);
        let c = compact(&d, 1);
        // gap, 9, -10, +ten, 11, gap
        assert_eq!(c.len(), 6);
        assert!(c[0].is_none() && c[5].is_none());
        assert_eq!(c[2], Some(&Line::Removed("10".into())));
    }
}
