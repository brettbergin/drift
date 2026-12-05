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
        // The line's text, without what ends it: typed above, or at
        // its start, the mark goes with the text.
        let start = text.line_to_byte(line);
        let mut end = if line + 1 < lines {
            text.line_to_byte(line + 1)
        } else {
            text.len_bytes()
        };
        let whole = text.slice_to_string(start..end);
        end = start + whole.trim_end_matches(['\n', '\r']).len();
        kept.push((
            start..end,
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
    Ok(json!({"marks": count}))
}

/// A document's marks, in the order of its lines and then of their
/// owners' names: each an `owner`, the `line` it is on now, a `note`,
/// and a `color`.
fn marks_list(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ListArgs { doc } = parse(args)?;
    let document = engine.document_mut(doc)?;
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
    Ok(json!({"marks": listed}))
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
