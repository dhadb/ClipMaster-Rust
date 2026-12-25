use crate::models::{DiffLine, TextDiffResult};

const MAX_DIFF_LINES: usize = 2500;

/// Compute a line-level LCS diff between two clipboard items.
/// Caps inputs at `MAX_DIFF_LINES` per side so huge logs never exhaust memory.
pub fn diff_texts(left_title: &str, left: &str, right_title: &str, right: &str) -> TextDiffResult {
    let mut left_lines: Vec<&str> = left.lines().collect();
    let mut right_lines: Vec<&str> = right.lines().collect();
    let mut truncated = false;
    if left_lines.len() > MAX_DIFF_LINES {
        left_lines.truncate(MAX_DIFF_LINES);
        truncated = true;
    }
    if right_lines.len() > MAX_DIFF_LINES {
        right_lines.truncate(MAX_DIFF_LINES);
        truncated = true;
    }

    // Trim shared prefix and suffix to keep DP matrix tiny on realistic edits.
    let mut prefix = 0usize;
    let min_len = left_lines.len().min(right_lines.len());
    while prefix < min_len && left_lines[prefix] == right_lines[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < min_len - prefix
        && left_lines[left_lines.len() - 1 - suffix] == right_lines[right_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let l_mid = &left_lines[prefix..left_lines.len() - suffix];
    let r_mid = &right_lines[prefix..right_lines.len() - suffix];

    let mut lines = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut unchanged = 0usize;

    for (idx, line) in left_lines[..prefix].iter().enumerate() {
        unchanged += 1;
        lines.push(DiffLine {
            kind: "equal".to_string(),
            left_no: Some(idx + 1),
            right_no: Some(idx + 1),
            text: (*line).to_string(),
        });
    }

    let m = l_mid.len();
    let n = r_mid.len();
    if m * n <= 1_200_000 {
        // Standard LCS DP on the differing middle slice.
        let mut dp = vec![0u32; (m + 1) * (n + 1)];
        let stride = n + 1;
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * stride + j] = if l_mid[i] == r_mid[j] {
                    dp[(i + 1) * stride + (j + 1)] + 1
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < m && j < n {
            if l_mid[i] == r_mid[j] {
                unchanged += 1;
                lines.push(DiffLine {
                    kind: "equal".to_string(),
                    left_no: Some(prefix + i + 1),
                    right_no: Some(prefix + j + 1),
                    text: l_mid[i].to_string(),
                });
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                removed += 1;
                lines.push(DiffLine {
                    kind: "remove".to_string(),
                    left_no: Some(prefix + i + 1),
                    right_no: None,
                    text: l_mid[i].to_string(),
                });
                i += 1;
            } else {
                added += 1;
                lines.push(DiffLine {
                    kind: "add".to_string(),
                    left_no: None,
                    right_no: Some(prefix + j + 1),
                    text: r_mid[j].to_string(),
                });
                j += 1;
            }
        }
        while i < m {
            removed += 1;
            lines.push(DiffLine {
                kind: "remove".to_string(),
                left_no: Some(prefix + i + 1),
                right_no: None,
                text: l_mid[i].to_string(),
            });
            i += 1;
        }
        while j < n {
            added += 1;
            lines.push(DiffLine {
                kind: "add".to_string(),
                left_no: None,
                right_no: Some(prefix + j + 1),
                text: r_mid[j].to_string(),
            });
            j += 1;
        }
    } else {
        // Fallback for giant dissimilar diffs to cap memory/CPU strictly.
        truncated = true;
        for (i, line) in l_mid.iter().enumerate() {
            removed += 1;
            lines.push(DiffLine {
                kind: "remove".to_string(),
                left_no: Some(prefix + i + 1),
                right_no: None,
                text: (*line).to_string(),
            });
        }
        for (j, line) in r_mid.iter().enumerate() {
            added += 1;
            lines.push(DiffLine {
                kind: "add".to_string(),
                left_no: None,
                right_no: Some(prefix + j + 1),
                text: (*line).to_string(),
            });
        }
    }

    let l_suf_start = left_lines.len() - suffix;
    let r_suf_start = right_lines.len() - suffix;
    for k in 0..suffix {
        unchanged += 1;
        lines.push(DiffLine {
            kind: "equal".to_string(),
            left_no: Some(l_suf_start + k + 1),
            right_no: Some(r_suf_start + k + 1),
            text: left_lines[l_suf_start + k].to_string(),
        });
    }

    TextDiffResult {
        left_title: left_title.to_string(),
        right_title: right_title.to_string(),
        added,
        removed,
        unchanged,
        truncated,
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_line_diff_counts_and_numbers() {
        let res = diff_texts(
            "A",
            "line1\nold\nline3\n",
            "B",
            "line1\nnew1\nnew2\nline3\n",
        );
        assert_eq!(res.unchanged, 2);
        assert_eq!(res.removed, 1);
        assert_eq!(res.added, 2);
        assert!(!res.truncated);
    }
}
