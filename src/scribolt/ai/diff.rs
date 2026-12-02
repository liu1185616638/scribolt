//! Pure-Rust line-level LCS diff engine used to render clear `+` / `-` edit
//! previews before the user accepts an AI edit.

/// Classification of a single line in a unified diff preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Context,
    Removed,
    Added,
}

/// A single line in a computed diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub text: String,
}

/// Summary statistics for a computed diff.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffSummary {
    pub added: usize,
    pub removed: usize,
    pub unchanged: usize,
}

/// Compute a line-level diff between `original` and `proposed`.
///
/// Uses an exact LCS table for typical edit sizes (up to ~600 lines) and falls
/// back to a linear prefix/suffix diff for very large buffers so rendering stays
/// instantaneous.
#[must_use]
pub fn compute_line_diff(original: &str, proposed: &str) -> (Vec<DiffLine>, DiffSummary) {
    let old_lines: Vec<&str> = split_lines(original);
    let new_lines: Vec<&str> = split_lines(proposed);

    if old_lines == new_lines {
        let lines: Vec<DiffLine> = old_lines
            .iter()
            .enumerate()
            .map(|(i, line)| DiffLine {
                kind: DiffKind::Context,
                old_line: Some(i + 1),
                new_line: Some(i + 1),
                text: (*line).to_string(),
            })
            .collect();
        let summary = DiffSummary {
            added: 0,
            removed: 0,
            unchanged: lines.len(),
        };
        return (lines, summary);
    }

    // Trim common prefix and suffix to shrink the DP window.
    let mut prefix = 0;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }

    let mut suffix = 0;
    while suffix < (old_lines.len() - prefix)
        && suffix < (new_lines.len() - prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let mid_old = &old_lines[prefix..old_lines.len() - suffix];
    let mid_new = &new_lines[prefix..new_lines.len() - suffix];

    let mut result = Vec::with_capacity(old_lines.len().max(new_lines.len()) + 16);
    let mut summary = DiffSummary::default();

    for (i, line) in old_lines[..prefix].iter().enumerate() {
        result.push(DiffLine {
            kind: DiffKind::Context,
            old_line: Some(i + 1),
            new_line: Some(i + 1),
            text: (*line).to_string(),
        });
        summary.unchanged += 1;
    }

    // Guard DP memory: up to 600x600 cells is ~1.4 MB and < 2 ms.
    if mid_old.len() * mid_new.len() <= 360_000 {
        let m = mid_old.len();
        let n = mid_new.len();
        let cols = n + 1;
        let mut dp = vec![0u32; (m + 1) * cols];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * cols + j] = if mid_old[i] == mid_new[j] {
                    dp[(i + 1) * cols + (j + 1)] + 1
                } else {
                    dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
                };
            }
        }

        let (mut i, mut j) = (0, 0);
        while i < m && j < n {
            if mid_old[i] == mid_new[j] {
                result.push(DiffLine {
                    kind: DiffKind::Context,
                    old_line: Some(prefix + i + 1),
                    new_line: Some(prefix + j + 1),
                    text: mid_old[i].to_string(),
                });
                summary.unchanged += 1;
                i += 1;
                j += 1;
            } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
                result.push(DiffLine {
                    kind: DiffKind::Removed,
                    old_line: Some(prefix + i + 1),
                    new_line: None,
                    text: mid_old[i].to_string(),
                });
                summary.removed += 1;
                i += 1;
            } else {
                result.push(DiffLine {
                    kind: DiffKind::Added,
                    old_line: None,
                    new_line: Some(prefix + j + 1),
                    text: mid_new[j].to_string(),
                });
                summary.added += 1;
                j += 1;
            }
        }
        while i < m {
            result.push(DiffLine {
                kind: DiffKind::Removed,
                old_line: Some(prefix + i + 1),
                new_line: None,
                text: mid_old[i].to_string(),
            });
            summary.removed += 1;
            i += 1;
        }
        while j < n {
            result.push(DiffLine {
                kind: DiffKind::Added,
                old_line: None,
                new_line: Some(prefix + j + 1),
                text: mid_new[j].to_string(),
            });
            summary.added += 1;
            j += 1;
        }
    } else {
        for (i, line) in mid_old.iter().enumerate() {
            result.push(DiffLine {
                kind: DiffKind::Removed,
                old_line: Some(prefix + i + 1),
                new_line: None,
                text: (*line).to_string(),
            });
            summary.removed += 1;
        }
        for (j, line) in mid_new.iter().enumerate() {
            result.push(DiffLine {
                kind: DiffKind::Added,
                old_line: None,
                new_line: Some(prefix + j + 1),
                text: (*line).to_string(),
            });
            summary.added += 1;
        }
    }

    let old_suffix_start = old_lines.len() - suffix;
    let new_suffix_start = new_lines.len() - suffix;
    for k in 0..suffix {
        result.push(DiffLine {
            kind: DiffKind::Context,
            old_line: Some(old_suffix_start + k + 1),
            new_line: Some(new_suffix_start + k + 1),
            text: old_lines[old_suffix_start + k].to_string(),
        });
        summary.unchanged += 1;
    }

    (result, summary)
}

fn split_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.lines().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_added_removed_and_context() {
        let old = "fn main() {\n    println!(\"old\");\n}\n";
        let new = "fn main() {\n    println!(\"new\");\n    println!(\"extra\");\n}\n";
        let (lines, summary) = compute_line_diff(old, new);
        assert_eq!(summary.unchanged, 2);
        assert_eq!(summary.removed, 1);
        assert_eq!(summary.added, 2);
        assert!(lines.iter().any(|l| l.kind == DiffKind::Removed && l.text.contains("old")));
        assert!(lines.iter().any(|l| l.kind == DiffKind::Added && l.text.contains("extra")));
    }
}
