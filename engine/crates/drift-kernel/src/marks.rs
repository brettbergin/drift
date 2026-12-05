//! Marks: lines a program outside the engine has marked, each with a
//! note and a colour, for a window to draw in its margin.
//!
//! A mark is its owner's: whoever set it, by a name. Setting an
//! owner's marks replaces that owner's and nobody else's. Where each
//! is, is the buffer's to keep, as a tracked range over its line's
//! text, so a mark stays on its text through every edit.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::document::Document;
use crate::{CommandError, CommandSpec, Engine};

/// The layer of a buffer's tracked ranges that holds where each mark
/// is.
pub(crate) const LAYER_MARKS: u32 = 3;

/// The colours a mark can be. What each looks like is the window's to
/// say.
pub(crate) const COLORS: &[&str] = &["blue", "green", "yellow", "orange", "red", "purple", "gray"];

/// A mark: whose it is, what it says, and its colour. Where it is, is
/// the buffer's tracked range of the same place in the list.
#[derive(Clone, Debug)]
pub struct Mark {
    owner: String,
    note: String,
    color: &'static str,
}

#[derive(Deserialize)]
struct MarkArgs {
    line: u64,
    #[serde(default)]
    note: String,
    color: Option<String>,
}

#[derive(Deserialize)]
struct SetArgs {
    doc: u64,
    owner: String,
    marks: Vec<MarkArgs>,
}

#[derive(Deserialize)]
struct ListArgs {
    doc: u64,
    /// The revision the asker last listed: when it is still the one,
    /// the answer lists nothing.
    since: Option<u64>,
}

/// The bytes of line `line` of `text`, without what ends it: where a
/// mark on that line is tracked, so that what is typed above it, or at
/// its start, takes the mark along.
pub(crate) fn line_text(text: &drift_rope::Rope, line: usize) -> std::ops::Range<usize> {
    let lines = text.len_lines();
    let start = text.line_to_byte(line);
    let end = if line + 1 < lines {
        text.line_to_byte(line + 1)
    } else {
        text.len_bytes()
    };
    let whole = text.slice_to_string(start..end);
    start..start + whole.trim_end_matches(['\n', '\r']).len()
}

impl Document {
    /// Each mark with where its text is now. None, if the buffer no
    /// longer holds a place for each.
    fn marks_here(&self) -> Vec<(std::ops::Range<usize>, Mark)> {
        let tracked = self.buffer.tracked(LAYER_MARKS);
        if tracked.len() != self.marks.len() {
            return Vec::new();
        }
        tracked
            .iter()
            .cloned()
            .zip(self.marks.iter().cloned())
            .collect()
    }

    /// The revision of the marks as `marks.list` would list them now:
    /// moved on when a mark's line is not the one it was when last
    /// worked out. Cheap: one line lookup for each mark.
    pub(crate) fn marks_revision(&mut self) -> u64 {
        let at = self.buffer.revision();
        if (self.marks.is_empty() && self.marks_lines.is_empty()) || self.marks_seen_at == Some(at)
        {
            return self.marks_revision;
        }
        self.marks_seen_at = Some(at);
        let text = self.buffer.text();
        // Only where each is: a mark's note is not copied to find
        // that out, as this is asked after every edit.
        let tracked = self.buffer.tracked(LAYER_MARKS);
        let lines: Vec<usize> = if tracked.len() == self.marks.len() {
            tracked
                .iter()
                .map(|range| text.byte_to_line(range.start))
                .collect()
        } else {
            Vec::new()
        };
        if lines != self.marks_lines {
            self.marks_lines = lines;
            self.marks_revision += 1;
        }
        self.marks_revision
    }

    /// The marks with where each was, before the text is replaced by
    /// what its file holds now: the line, and that line's text.
    pub(crate) fn marks_before_reload(&self) -> Vec<(usize, String, Mark)> {
        let text = self.buffer.text();
        self.marks_here()
            .into_iter()
            .map(|(range, mark)| {
                let line = text.byte_to_line(range.start);
                (line, text.slice_to_string(line_text(text, line)), mark)
            })
            .collect()
    }

    /// Puts back marks taken with `marks_before_reload`, on the text the
    /// file holds now. Each goes to the line with the text its line had,
    /// the nearest one if there are several; failing that it stays on
    /// the line it was on; and when there is no such line any more, it
    /// goes. The revision moves.
    pub(crate) fn marks_after_reload(&mut self, before: Vec<(usize, String, Mark)>) {
        let text = self.buffer.text();
        let lines = text.len_lines();
        let mut kept = Vec::with_capacity(before.len());
        if !before.is_empty() {
            let wanted: std::collections::HashSet<&str> =
                before.iter().map(|(_, line, _)| line.as_str()).collect();
            let mut found: std::collections::HashMap<String, Vec<usize>> =
                std::collections::HashMap::new();
            for line in 0..lines {
                let here = text.slice_to_string(line_text(text, line));
                if wanted.contains(here.as_str()) {
                    found.entry(here).or_default().push(line);
                }
            }
            for (was, line_was, mark) in before {
                let nearest = found
                    .get(&line_was)
                    .and_then(|at| at.iter().copied().min_by_key(|line| line.abs_diff(was)));
                let Some(line) = nearest.or((was < lines).then_some(was)) else {
                    continue;
                };
                kept.push((line_text(text, line), mark));
            }
        }
        let (ranges, marks): (Vec<_>, Vec<_>) = kept.into_iter().unzip();
        self.buffer.set_tracked(LAYER_MARKS, ranges);
        self.marks = marks;
        self.marks_changed();
    }

    /// The marks are others, or say other things: the revision moves,
    /// and is worked out again from where they are now.
    fn marks_changed(&mut self) {
        self.marks_lines.clear();
        self.marks_revision += 1;
        self.marks_seen_at = Some(self.buffer.revision());
        let text = self.buffer.text();
        self.marks_lines = self
            .marks_here()
            .iter()
            .map(|(range, _)| text.byte_to_line(range.start))
            .collect();
    }
}

/// Makes `owner`'s marks in a document the ones given, each on a line
/// counted from 0, in place of those it had. Answers with how many it
/// has now.
fn marks_set(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SetArgs { doc, owner, marks } = parse(args)?;
    let document = engine.document_mut(doc)?;
    let text = document.buffer.text();
    let lines = text.len_lines();
    let mut kept: Vec<_> = document
        .marks_here()
        .into_iter()
        .filter(|(_, mark)| mark.owner != owner)
        .collect();
    let count = marks.len();
    for mark in marks {
        let line = usize::try_from(mark.line).unwrap_or(usize::MAX);
        if line >= lines {
            return Err(CommandError::new(
                "bad_arguments",
                format!(
                    "there is no line {} to mark: the document has {lines}",
                    mark.line
                ),
            ));
        }
        let wanted = mark.color.as_deref().unwrap_or(COLORS[0]);
        let Some(color) = COLORS.iter().find(|color| **color == wanted) else {
            return Err(CommandError::new(
                "bad_arguments",
                format!(
                    "a mark's color is one of {}: not {wanted}",
                    COLORS.join(", ")
                ),
            ));
        };
        kept.push((
            line_text(text, line),
            Mark {
                owner: owner.clone(),
                note: mark.note,
                color,
            },
        ));
    }
    let (ranges, marks): (Vec<_>, Vec<_>) = kept.into_iter().unzip();
    document.buffer.set_tracked(LAYER_MARKS, ranges);
    document.marks = marks;
    document.marks_changed();
    Ok(json!({"marks": count}))
}

/// A document's marks, in the order of its lines and then of their
/// owners' names: each an `owner`, the `line` it is on now, a `note`,
/// and a `color`; and the `revision` that list is. Given `since`, the
/// revision last listed, and that is still the one, it lists nothing
/// and says the marks are `unchanged`.
fn marks_list(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ListArgs { doc, since } = parse(args)?;
    let document = engine.document_mut(doc)?;
    let revision = document.marks_revision();
    if since == Some(revision) {
        return Ok(json!({"revision": revision, "unchanged": true}));
    }
    let text = document.buffer.text();
    let mut marks: Vec<_> = document
        .marks_here()
        .into_iter()
        .map(|(range, mark)| (text.byte_to_line(range.start), mark))
        .collect();
    marks.sort_by(|a, b| (a.0, &a.1.owner).cmp(&(b.0, &b.1.owner)));
    let listed: Vec<Value> = marks
        .into_iter()
        .map(|(line, mark)| json!({"owner": mark.owner, "line": line, "note": mark.note, "color": mark.color}))
        .collect();
    Ok(json!({"marks": listed, "revision": revision}))
}

/// The commands for marks.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "marks.list",
        title: "List Marks",
        run: marks_list,
    },
    CommandSpec {
        name: "marks.set",
        title: "Set Marks",
        run: marks_set,
    },
];
