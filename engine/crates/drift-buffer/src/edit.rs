//! Changes to text: one [`Edit`], or several applied as one [`Transaction`].

use std::ops::Range;

use drift_rope::Rope;

/// Which side of inserted text a position at the insertion point ends up
/// on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bias {
    /// Stay in front of the inserted text.
    Before,
    /// Move behind the inserted text.
    After,
}

/// A place in text as a row and a column, the column in bytes from the
/// start of the row. This is how a syntax tree counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    /// The line, from 0.
    pub row: usize,
    /// Bytes from the start of the line.
    pub column: usize,
}

/// One edit as it happened: what a syntax tree needs to be told to stay
/// in step with the text. Every position is in the text as the change
/// before this one left it, except where the new text ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextChange {
    /// Where the change starts, in bytes.
    pub start: usize,
    /// Where the text it replaced ended.
    pub old_end: usize,
    /// Where the text it put there ends.
    pub new_end: usize,
    /// `start` as a row and column.
    pub start_point: Point,
    /// `old_end` as a row and column.
    pub old_end_point: Point,
    /// `new_end` as a row and column, in the text after the change.
    pub new_end_point: Point,
}

/// What [`crate::Buffer::take_changes`] hands over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changes {
    /// Every change since the last time, in the order they happened.
    Exact(Vec<TextChange>),
    /// More changes than are kept happened with nobody taking them. Start
    /// over from the text.
    Lost,
}

/// Replace the bytes in `range` with `text`. An empty range inserts; empty
/// text deletes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The bytes to replace, as offsets into the text before the change.
    pub range: Range<usize>,
    /// What to put there.
    pub text: String,
}

/// Edits that happen together. Every range refers to the text as it was
/// before any of them, which is what lets many cursors edit at once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transaction {
    /// Sorted by position, never overlapping.
    edits: Vec<Edit>,
}

impl Transaction {
    /// A transaction from edits in any order. None if two of them overlap
    /// or one has a backwards range. Edits that only touch are fine; two
    /// insertions at one place keep the order they were given in.
    #[must_use]
    pub fn new(mut edits: Vec<Edit>) -> Option<Self> {
        if edits.iter().any(|edit| edit.range.end < edit.range.start) {
            return None;
        }
        edits.sort_by_key(|edit| (edit.range.start, edit.range.end));
        if edits
            .windows(2)
            .any(|pair| pair[1].range.start < pair[0].range.end)
        {
            return None;
        }
        Some(Self { edits })
    }

    /// A transaction of one edit.
    #[must_use]
    pub fn single(range: Range<usize>, text: impl Into<String>) -> Self {
        let start = range.start.min(range.end);
        Self {
            edits: vec![Edit {
                range: start..range.end.max(start),
                text: text.into(),
            }],
        }
    }

    /// The edits, in order of position.
    #[must_use]
    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }

    /// Whether applying this would change nothing.
    #[must_use]
    pub fn is_noop(&self) -> bool {
        self.edits
            .iter()
            .all(|edit| edit.range.is_empty() && edit.text.is_empty())
    }

    /// What applying this to `rope` will change, one [`TextChange`] for
    /// each edit that does anything, the last edit first.
    ///
    /// Back to front is the order the edits are applied in, and it makes
    /// every position simple: an edit further on moves nothing before
    /// it, so each change's start and old end are where they are in
    /// `rope` now.
    #[must_use]
    pub fn changes(&self, rope: &Rope) -> Vec<TextChange> {
        let point_at = |offset: usize| {
            let row = rope.byte_to_line(offset);
            Point {
                row,
                column: offset - rope.line_to_byte(row),
            }
        };
        self.edits
            .iter()
            .rev()
            .filter(|edit| !(edit.range.is_empty() && edit.text.is_empty()))
            .map(|edit| {
                let start = rope.floor_char_boundary(edit.range.start);
                let old_end = rope.floor_char_boundary(edit.range.end).max(start);
                let start_point = point_at(start);
                let new_end_point = match edit.text.rfind('\n') {
                    None => Point {
                        row: start_point.row,
                        column: start_point.column + edit.text.len(),
                    },
                    Some(last_break) => Point {
                        row: start_point.row + edit.text.matches('\n').count(),
                        column: edit.text.len() - last_break - 1,
                    },
                };
                TextChange {
                    start,
                    old_end,
                    new_end: start + edit.text.len(),
                    start_point,
                    old_end_point: point_at(old_end),
                    new_end_point,
                }
            })
            .collect()
    }

    /// Applies every edit to `rope` and returns the transaction that undoes
    /// it.
    pub fn apply(&self, rope: &mut Rope) -> Transaction {
        // Read what each edit removes while the text is still untouched,
        // and work out where each replacement will sit afterwards.
        let mut inverse = Vec::with_capacity(self.edits.len());
        let mut shift = 0isize;
        for edit in &self.edits {
            let start = rope.floor_char_boundary(edit.range.start);
            let end = rope.floor_char_boundary(edit.range.end).max(start);
            let after = start.saturating_add_signed(shift);
            inverse.push(Edit {
                range: after..after + edit.text.len(),
                text: rope.slice_to_string(start..end),
            });
            shift += edit.text.len() as isize - (end - start) as isize;
        }
        // Back to front, so earlier offsets stay valid.
        for edit in self.edits.iter().rev() {
            rope.replace(edit.range.clone(), &edit.text);
        }
        Transaction { edits: inverse }
    }

    /// Where a position in the old text is in the new text.
    ///
    /// A position inside replaced text moves to the end of the replacement.
    /// `bias` decides only the case of text inserted exactly at the
    /// position.
    #[must_use]
    pub fn map(&self, offset: usize, bias: Bias) -> usize {
        let mut shift = 0isize;
        for edit in &self.edits {
            let Range { start, end } = edit.range;
            if offset < start {
                break;
            }
            let replaced_at = start.saturating_add_signed(shift);
            if start == end {
                // A pure insertion.
                if offset == start {
                    return match bias {
                        Bias::Before => replaced_at,
                        Bias::After => replaced_at + edit.text.len(),
                    };
                }
            } else if offset == start {
                return replaced_at;
            } else if offset <= end {
                return replaced_at + edit.text.len();
            }
            shift += edit.text.len() as isize - (end - start) as isize;
        }
        offset.saturating_add_signed(shift)
    }
}
