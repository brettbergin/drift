//! A file's changes drawn as the Mac's diff view draws them: each line in
//! its language's colors, and the characters that changed in a line
//! paired with one on the other side marked behind (the engine's
//! `within`). A port of the colors part of the Mac's `DiffSheet`
//! (Sources/DriftCore/GitViews.swift) and of how `GitRowsView` draws a
//! line.
//!
//! Each side of the changes is colored as a text of its own (the lines it
//! has, one after another), so a line is colored by the lines around it
//! that the view shows, not by the whole file. A line that did not change
//! is colored as the new side has it.

use crate::git::{Diff, LineKind};
use crate::theme::{Rgb, ThemeColors};

/// A stretch of a line, from character to character, and its role.
pub type Stretch = (usize, usize, String);

/// Which side of the changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The file as it was: context and removed lines.
    Old,
    /// As it is: context and added lines.
    New,
}

/// One side of `diffs` as one text, a line to each of its lines, and
/// where each line came from: which diff, hunk and line.
#[must_use]
pub fn side_text(diffs: &[Diff], side: Side) -> (String, Vec<(usize, usize, usize)>) {
    let absent = match side {
        Side::Old => LineKind::Added,
        Side::New => LineKind::Removed,
    };
    let mut lines = Vec::new();
    let mut from = Vec::new();
    for (d, diff) in diffs.iter().enumerate() {
        for (h, hunk) in diff.hunks.iter().enumerate() {
            for (l, line) in hunk.lines.iter().enumerate() {
                if line.kind != absent {
                    lines.push(line.text.as_str());
                    from.push((d, h, l));
                }
            }
        }
    }
    (lines.join("\n"), from)
}

/// Colors the lines of `diffs`: `roles` says what each stretch of a text
/// is, a list of stretches for each of its lines, and is asked once for
/// the old side's text and once for the new's.
pub fn color(diffs: &mut [Diff], mut roles: impl FnMut(&str) -> Vec<Vec<Stretch>>) {
    for diff in diffs.iter_mut() {
        for hunk in &mut diff.hunks {
            for line in &mut hunk.lines {
                line.colors.clear();
            }
        }
    }
    for side in [Side::Old, Side::New] {
        let (text, from) = side_text(diffs, side);
        if text.is_empty() {
            continue;
        }
        let colored = roles(&text);
        for ((d, h, l), stretches) in from.into_iter().zip(colored) {
            let line = &mut diffs[d].hunks[h].lines[l];
            // Context takes the new side's colors.
            if side == Side::Old && line.kind != LineKind::Removed {
                continue;
            }
            line.colors = stretches;
        }
    }
}

/// Text escaped for Pango markup.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("&#39;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn hex(color: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

/// A line's text in Pango markup: each stretch in its role's color (and
/// slanted where the look slants the role), and each changed stretch
/// (`marks`) on `tint` at 40%, as the Mac draws a mark. Stretches are by
/// characters; those past the text, or overlapping one before, are left
/// out.
#[must_use]
pub fn markup(
    text: &str,
    colors: &[Stretch],
    marks: &[(usize, usize)],
    theme: &ThemeColors,
    tint: Rgb,
) -> String {
    let chars: Vec<char> = text.chars().collect();
    let count = chars.len();
    // What each character is: its role, and whether it is marked.
    let mut role: Vec<Option<&str>> = vec![None; count];
    let mut at = 0;
    let mut sorted: Vec<&Stretch> = colors.iter().collect();
    sorted.sort_by_key(|stretch| stretch.0);
    for (start, end, name) in sorted {
        if *start < at || *start >= count {
            continue;
        }
        let end = (*end).min(count);
        for each in &mut role[*start..end] {
            *each = Some(name.as_str());
        }
        at = end;
    }
    let mut marked = vec![false; count];
    for &(start, end) in marks {
        for each in marked.iter_mut().take(end.min(count)).skip(start) {
            *each = true;
        }
    }
    let mut out = String::new();
    let mut index = 0;
    while index < count {
        let (here, mark) = (role[index], marked[index]);
        let mut end = index + 1;
        while end < count && role[end] == here && marked[end] == mark {
            end += 1;
        }
        let piece: String = chars[index..end].iter().collect();
        let mut attributes = String::new();
        if let Some(name) = here {
            attributes.push_str(&format!(" foreground=\"{}\"", hex(theme.role_color(name))));
            if theme.role_is_italic(name) {
                attributes.push_str(" style=\"italic\"");
            }
        }
        if mark {
            attributes.push_str(&format!(" background=\"{}\" bgalpha=\"40%\"", hex(tint)));
        }
        if attributes.is_empty() {
            out.push_str(&escaped(&piece));
        } else {
            out.push_str(&format!("<span{attributes}>{}</span>", escaped(&piece)));
        }
        index = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{DiffLine, Hunk};
    use crate::theme;

    fn line(kind: LineKind, text: &str) -> DiffLine {
        DiffLine {
            kind,
            text: text.to_owned(),
            old: None,
            new: None,
            within: Vec::new(),
            colors: Vec::new(),
        }
    }

    fn diff() -> Diff {
        Diff {
            review: None,
            path: "a.rs".to_owned(),
            hunks: vec![Hunk {
                header: "@@".to_owned(),
                lines: vec![
                    line(LineKind::Context, "fn a() {"),
                    line(LineKind::Removed, "  old"),
                    line(LineKind::Added, "  new"),
                    line(LineKind::Context, "}"),
                ],
                new_start: 1,
            }],
            binary: false,
            untracked: false,
        }
    }

    #[test]
    fn each_side_is_one_text() {
        let diffs = [diff()];
        let (old, from) = side_text(&diffs, Side::Old);
        assert_eq!(old, "fn a() {\n  old\n}");
        assert_eq!(from, vec![(0, 0, 0), (0, 0, 1), (0, 0, 3)]);
        let (new, _) = side_text(&diffs, Side::New);
        assert_eq!(new, "fn a() {\n  new\n}");
    }

    #[test]
    fn removed_lines_take_the_old_sides_colors_and_the_rest_the_new() {
        let mut diffs = [diff()];
        let mut asked = Vec::new();
        color(&mut diffs, |text| {
            asked.push(text.to_owned());
            let side = if text.contains("old") { "old" } else { "new" };
            text.lines()
                .map(|_| vec![(0, 1, side.to_owned())])
                .collect()
        });
        assert_eq!(asked.len(), 2);
        let lines = &diffs[0].hunks[0].lines;
        assert_eq!(lines[0].colors, vec![(0, 1, "new".to_owned())]);
        assert_eq!(lines[1].colors, vec![(0, 1, "old".to_owned())]);
        assert_eq!(lines[2].colors, vec![(0, 1, "new".to_owned())]);
        assert_eq!(lines[3].colors, vec![(0, 1, "new".to_owned())]);
    }

    #[test]
    fn markup_colors_marks_and_escapes() {
        let theme = theme::named("Drift Dark").unwrap();
        let tint = Rgb { r: 0, g: 255, b: 0 };
        let keyword = hex(theme.role_color("keyword"));
        let made = markup(
            "fn <a>",
            &[(0, 2, "keyword".to_owned())],
            &[(4, 5)],
            &theme,
            tint,
        );
        assert_eq!(
            made,
            format!(
                "<span foreground=\"{keyword}\">fn</span> &lt;\
                 <span background=\"#00ff00\" bgalpha=\"40%\">a</span>&gt;"
            )
        );
        // Plain text is only escaped; stretches past the end are cut.
        assert_eq!(
            markup("a&b", &[], &[(2, 9)], &theme, tint)
                .matches("span")
                .count(),
            2
        );
        assert_eq!(markup("a&b", &[], &[], &theme, tint), "a&amp;b");
    }
}
