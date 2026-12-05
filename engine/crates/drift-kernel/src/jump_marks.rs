//! Marks: places in a document that stay on their text through every
//! edit, for something outside the engine to come back to. A window's
//! jump list keeps one for each place Back can go, so that Back lands
//! on the text a jump was made from and not on whatever has since come
//! to be on that line.
//!
//! A mark is a stretch of the buffer's tracked ranges, as what a
//! language server finds wrong is, and so is carried through typing,
//! undoing, and edits made from outside alike. It is one document's,
//! and goes with the document's text: a file read again is other text,
//! and its marks are gone. Whoever set one finds that out by asking
//! where it is.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{Target, parse};
use crate::document::Document;
use crate::{CommandError, CommandSpec, Engine};

/// The layer of a document's tracked ranges (`Buffer::set_tracked`)
/// that holds its marks, one stretch for each of [`Document::places`].
pub(crate) const LAYER_PLACES: u32 = 4;

/// One mark: its number, and which end of its stretch it is.
///
/// A mark is kept as the rest of its line, and is that stretch's start:
/// what is put in where the mark is, a pasted line most of all, goes
/// ahead of it and the mark stays with its text. A mark at the end of a
/// line has nothing after it to hold on to, so it is kept as the line
/// up to it and is that stretch's end: a new line made there leaves it
/// on the line it was on.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    id: u64,
    at_end: bool,
}

impl Document {
    /// The marks, or none if the text they were set in is gone (a file
    /// read again): the buffer no longer says where each one is.
    fn places_kept(&mut self) -> &[Mark] {
        if self.buffer.tracked(LAYER_PLACES).len() != self.places.len() {
            self.places.clear();
            self.buffer.set_tracked(LAYER_PLACES, Vec::new());
        }
        &self.places
    }

    /// Sets mark `id` at a line and a UTF-16 column.
    fn set_mark(&mut self, id: u64, line: u64, column: u64) {
        self.places_kept();
        let at = self.offset_at(line, column);
        let text = self.buffer.text();
        let line = text.byte_to_line(at);
        let end = self.offset_at(line as u64, u64::MAX);
        let (range, at_end) = if at < end {
            (at..end, false)
        } else {
            (text.line_to_byte(line)..at, true)
        };
        let mut ranges = self.buffer.tracked(LAYER_PLACES).to_vec();
        ranges.push(range);
        self.buffer.set_tracked(LAYER_PLACES, ranges);
        self.places.push(Mark { id, at_end });
    }

    /// Where mark `id` is now, as a byte offset. None for one that was
    /// never set here, was dropped, or went with its text.
    fn mark_offset(&mut self, id: u64) -> Option<usize> {
        let index = self.places_kept().iter().position(|mark| mark.id == id)?;
        let range = &self.buffer.tracked(LAYER_PLACES)[index];
        Some(if self.places[index].at_end {
            range.end
        } else {
            range.start
        })
    }

    /// Forgets each of `ids` that is a mark here.
    fn drop_marks(&mut self, ids: &[u64]) {
        self.places_kept();
        let mut ranges = self.buffer.tracked(LAYER_PLACES).to_vec();
        let mut index = 0;
        self.places.retain(|mark| {
            let keep = !ids.contains(&mark.id);
            if keep {
                index += 1;
            } else {
                ranges.remove(index);
            }
            keep
        });
        self.buffer.set_tracked(LAYER_PLACES, ranges);
    }
}

#[derive(Deserialize)]
struct SetArgs {
    #[serde(flatten)]
    target: Target,
    line: u64,
    column: u64,
}

#[derive(Deserialize)]
struct MarksArgs {
    #[serde(flatten)]
    target: Target,
    marks: Vec<u64>,
}

/// Sets a mark at a line and a UTF-16 column of a document, and answers
/// with its number: `{"mark": 7}`. No two marks have the same number,
/// whatever documents they are in.
fn mark_set(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SetArgs {
        target,
        line,
        column,
    } = parse(args)?;
    engine.last_mark += 1;
    let id = engine.last_mark;
    let (document, _) = engine.target(&target)?;
    document.set_mark(id, line, column);
    Ok(json!({"mark": id}))
}

/// Where each of the marks asked about is now:
/// `{"places": [{"mark": 7, "line": 3, "column": 0}]}`. One that is
/// not this document's, or is gone, is left out.
fn mark_places(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MarksArgs { target, marks } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    let places: Vec<Value> = marks
        .iter()
        .filter_map(|&id| {
            let offset = document.mark_offset(id)?;
            let mut place = document.position(offset);
            place["mark"] = json!(id);
            Some(place)
        })
        .collect();
    Ok(json!({"places": places}))
}

/// Forgets marks. One that is not this document's is passed over.
fn mark_drop(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MarksArgs { target, marks } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    document.drop_marks(&marks);
    Ok(Value::Null)
}

/// The commands for marks.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "mark.drop",
        title: "Forget Marks",
        run: mark_drop,
    },
    CommandSpec {
        name: "mark.places",
        title: "Where Marks Are",
        run: mark_places,
    },
    CommandSpec {
        name: "mark.set",
        title: "Set a Mark",
        run: mark_set,
    },
];
