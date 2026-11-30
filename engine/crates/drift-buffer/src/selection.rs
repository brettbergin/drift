//! Cursors and selections. A buffer always has at least one.

use std::ops::Range;

/// A stretch of selected text, or a caret when both ends are the same.
///
/// `anchor` is where the selection started and stays put; `head` is the
/// end that moves, where the caret is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The fixed end.
    pub anchor: usize,
    /// The moving end, where the caret is.
    pub head: usize,
    /// The column Up and Down are trying to stay in, kept while the caret
    /// passes through shorter lines.
    goal: Option<usize>,
}

impl Selection {
    /// A selection from `anchor` to `head`.
    #[must_use]
    pub fn new(anchor: usize, head: usize) -> Self {
        Self {
            anchor,
            head,
            goal: None,
        }
    }

    /// A caret: a selection of nothing.
    #[must_use]
    pub fn caret(at: usize) -> Self {
        Self::new(at, at)
    }

    /// The lower end.
    #[must_use]
    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    /// The upper end.
    #[must_use]
    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    /// The selected bytes.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.start()..self.end()
    }

    /// Whether this is a caret.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Whether the head is before the anchor.
    #[must_use]
    pub fn is_backward(&self) -> bool {
        self.head < self.anchor
    }

    /// The column vertical movement is holding on to, if any.
    #[must_use]
    pub fn goal(&self) -> Option<usize> {
        self.goal
    }

    /// The same selection, holding on to `goal`.
    #[must_use]
    pub fn with_goal(mut self, goal: Option<usize>) -> Self {
        self.goal = goal;
        self
    }

    fn touches(&self, later: &Selection) -> bool {
        later.start() < self.end()
            || (later.start() == self.end() && (self.is_empty() || later.is_empty()))
    }
}

/// Every selection in a buffer: in order, never overlapping, never empty.
/// One of them is the primary, the one the view follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selections {
    items: Vec<Selection>,
    primary: usize,
}

impl Selections {
    /// Selections from a list in any order, with `primary` an index into
    /// that list. Overlapping selections, and carets that sit on another
    /// selection, are merged; an empty list becomes a caret at the start.
    #[must_use]
    pub fn new(items: Vec<Selection>, primary: usize) -> Self {
        if items.is_empty() {
            return Self::caret(0);
        }
        let primary = primary.min(items.len() - 1);
        let mut tagged: Vec<(Selection, bool)> = items
            .into_iter()
            .enumerate()
            .map(|(index, item)| (item, index == primary))
            .collect();
        tagged.sort_by_key(|(item, _)| (item.start(), item.end()));

        let mut merged: Vec<(Selection, bool)> = Vec::with_capacity(tagged.len());
        for (item, is_primary) in tagged {
            match merged.last_mut() {
                Some((last, last_primary)) if last.touches(&item) => {
                    // The merged selection points the way its non-empty
                    // part did.
                    let backward = if last.is_empty() {
                        item.is_backward()
                    } else {
                        last.is_backward()
                    };
                    let (start, end) = (last.start(), last.end().max(item.end()));
                    *last = if backward {
                        Selection::new(end, start)
                    } else {
                        Selection::new(start, end)
                    };
                    *last_primary |= is_primary;
                }
                _ => merged.push((item, is_primary)),
            }
        }
        let primary = merged
            .iter()
            .position(|(_, is_primary)| *is_primary)
            .unwrap_or(0);
        Self {
            items: merged.into_iter().map(|(item, _)| item).collect(),
            primary,
        }
    }

    /// A single caret.
    #[must_use]
    pub fn caret(at: usize) -> Self {
        Self {
            items: vec![Selection::caret(at)],
            primary: 0,
        }
    }

    /// A single selection.
    #[must_use]
    pub fn single(selection: Selection) -> Self {
        Self {
            items: vec![selection],
            primary: 0,
        }
    }

    /// The selections, in order of position.
    #[must_use]
    pub fn items(&self) -> &[Selection] {
        &self.items
    }

    /// The selection the view follows.
    #[must_use]
    pub fn primary(&self) -> Selection {
        self.items[self.primary]
    }

    /// The index of the primary selection in [`Selections::items`].
    #[must_use]
    pub fn primary_index(&self) -> usize {
        self.primary
    }

    /// How many selections there are; at least one.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Never true: there is always a selection. Here because `len` is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    /// New selections made by changing each one.
    #[must_use]
    pub fn map(&self, change: impl FnMut(Selection) -> Selection) -> Selections {
        Selections::new(
            self.items.iter().copied().map(change).collect(),
            self.primary,
        )
    }
}
