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
