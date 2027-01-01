//! A local description of a validated change, never parsed from the
//! provider's diff or from the rendered transcript.
use serde::Serialize;
use std::ops::Range;

// The text transcript and visual review must agree on hunk boundaries,
// including a change to a final newline.
pub(crate) fn ranges<T: PartialEq>(
    before: &[T],
    after: &[T],
) -> Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let mut result = Vec::new();
    let (mut left, mut right) = (0, 0);
    while left < before.len() || right < after.len() {
        if before.get(left) == after.get(right) {
            left += 1;
            right += 1;
            continue;
        }
        let (start, end) = (left, right);
        // Align nearby insertions/deletions without a quadratic diff
        // table for large replies. Always consume at least one line.
        while left < before.len() && right < after.len() && before[left] != after[right] {
            let skip_left = before[left..]
                .iter()
                .take(64)
                .position(|s| s == &after[right]);
            let skip_right = after[right..]
                .iter()
                .take(64)
                .position(|s| s == &before[left]);
            match (skip_left, skip_right) {
                (Some(n), None) => left += n,
                (None, Some(n)) => right += n,
                (Some(a), Some(b)) if a < b => left += a,
                (Some(_), Some(b)) => right += b,
                _ => {
                    left += 1;
                    right += 1;
                }
            }
        }
        if left == before.len() || right == after.len() {
            left = before.len();
            right = after.len();
        }
        // Bound the number of individually selectable fragments for a
        // highly fragmented file. The last hunk still shows every line.
        if result.len() == 255 {
            left = before.len();
            right = after.len();
        }
        result.push((start..left, end..right));
    }
    result
}

#[derive(Serialize)]
pub(crate) struct Part {
    pub id: usize,
    pub path: String,
    pub kind: &'static str,
    pub to: Option<String>,
    pub line: usize,
    pub old: String,
    pub new: String,
    leading: String,
    trailing: String,
    #[serde(skip)]
    pub range: Range<usize>,
}

impl Part {
    pub fn new(
        id: usize,
        path: &str,
        text: &str,
        range: Range<usize>,
        replacement: &str,
        line: usize,
    ) -> Self {
        // Show whole lines even when an exact replacement changes a single
        // token. Context is local to this review, never an additional edit.
        let before = &text[..range.start];
        let after = &text[range.end..];
        let prefix = before.rsplit('\n').next().unwrap_or("");
        let suffix = if range.end == 0 && replacement.ends_with('\n')
            || text[..range.end].ends_with('\n')
                && (replacement.ends_with('\n') || replacement.is_empty())
        {
            ""
        } else {
            after.split_inclusive('\n').next().unwrap_or("")
        };
        let left = &before[..before.len() - prefix.len()];
        let right = &after[suffix.len()..];
        let start = left
            .rmatch_indices('\n')
            .nth(2)
            .map_or(0, |(pos, _)| pos + 1);
        let leading = left[start..].to_owned();
        let trailing = right.split_inclusive('\n').take(2).collect::<String>();
        Self {
            id,
            path: path.into(),
            kind: "edit",
            to: None,
            line,
            old: format!("{prefix}{}{suffix}", &text[range.clone()]),
            new: format!("{prefix}{replacement}{suffix}"),
            leading: if leading.len() <= 1024 {
                leading
            } else {
                String::new()
            },
            trailing: if trailing.len() <= 1024 {
                trailing
            } else {
                String::new()
            },
            range,
        }
    }
}
