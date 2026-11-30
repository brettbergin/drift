//! The buffer: text, selections, and every command that changes either.
//!
//! Every editing command works on all selections at once. It builds one
//! [`Transaction`] whose edits are in the coordinates of the text before
//! the command, applies it, and derives the new selections by mapping the
//! old ones through it. That is all multi-cursor editing is.

use std::ops::Range;

use drift_rope::Rope;

use crate::boundary::{
    find, floor_grapheme, next_grapheme, prev_grapheme, word_around, word_left, word_right,
};
use crate::edit::{Bias, Edit, Transaction};
use crate::history::{EditKind, History, Step};
use crate::selection::{Selection, Selections};

/// What Backspace, Delete, and their relatives remove at a caret. With a
/// selection, every one of them removes just the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deletion {
    /// The grapheme before the caret.
    Backward,
    /// The grapheme after the caret.
    Forward,
    /// Back to the start of the word.
    WordBackward,
    /// Forward to the end of the word.
    WordForward,
    /// Back to the start of the line, or the line break if already there.
    ToLineStart,
    /// Forward to the end of the line, or the line break if already there.
    ToLineEnd,
}

/// Where a cursor goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// One grapheme back.
    Left,
    /// One grapheme forward.
    Right,
    /// To the start of the word.
    WordLeft,
    /// To the end of the word.
    WordRight,
    /// To the first non-blank character of the line; from there, to the
    /// margin.
    LineStart,
    /// To the end of the line.
    LineEnd,
    /// One line up, keeping the column.
    Up,
    /// One line down, keeping the column.
    Down,
    /// This many lines up.
    PageUp(usize),
    /// This many lines down.
    PageDown(usize),
    /// To the start of the text.
    DocumentStart,
    /// To the end of the text.
    DocumentEnd,
}

/// What one level of indentation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentStyle {
    /// A tab character.
    Tabs,
    /// This many spaces.
    Spaces(usize),
}

impl IndentStyle {
    const DEFAULT: IndentStyle = IndentStyle::Spaces(4);

    /// Guesses the style from how the text is already indented.
    fn detect(text: &Rope) -> IndentStyle {
        // The widths a file plausibly uses; anything else is alignment.
        const WIDTHS: [usize; 3] = [2, 4, 8];
        let (mut tabs, mut spaces) = (0usize, 0usize);
        let mut steps = [0usize; 3];
        let mut previous = 0usize;
        for line in 0..text.len_lines().min(2000) {
            let range = text.line_range(line);
            let head = text.slice_to_string(range.start..(range.start + 64).min(range.end));
            if head.trim().is_empty() {
                continue;
            }
            if head.starts_with('\t') {
                tabs += 1;
                continue;
            }
            let indent = head.len() - head.trim_start_matches(' ').len();
            if indent > 0 {
                spaces += 1;
            }
            if let Some(slot) = WIDTHS
                .iter()
                .position(|&width| width == indent.abs_diff(previous))
            {
                steps[slot] += 1;
            }
            previous = indent;
        }
        if tabs > spaces {
            return IndentStyle::Tabs;
        }
        // The commonest step; the narrower one on a tie.
        let best = (0..WIDTHS.len())
            .rev()
            .max_by_key(|&slot| steps[slot])
            .unwrap_or(1);
        if steps[best] == 0 {
            IndentStyle::DEFAULT
        } else {
            IndentStyle::Spaces(WIDTHS[best])
        }
    }
}

/// How the selections after an edit follow from the ones before it.
enum Follow {
    /// A caret where each selection's replacement ends.
    CaretsAtEnds,
    /// Both ends of each selection, carried through the edit.
    KeepShape,
    /// Exactly these.
    Exactly(Selections),
}

/// An open document's text and selections.
pub struct Buffer {
    text: Rope,
    selections: Selections,
    history: History,
    revision: u64,
    indent: IndentStyle,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Buffer {
    /// An empty buffer.
    #[must_use]
    pub fn new() -> Self {
        Self::from_rope(Rope::new())
    }

    /// A buffer holding `text`, with a caret at the start.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        Self::from_rope(Rope::from(text))
    }

    /// A buffer holding `text`, with a caret at the start.
    #[must_use]
    pub fn from_rope(text: Rope) -> Self {
        let indent = IndentStyle::detect(&text);
        Self {
            text,
            selections: Selections::caret(0),
            history: History::default(),
            revision: 0,
            indent,
        }
    }

    /// The text. Clone it for a snapshot that later edits do not touch.
    #[must_use]
    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// The selections.
    #[must_use]
    pub fn selections(&self) -> &Selections {
        &self.selections
    }

    /// Goes up by one each time the text changes, including by undo and
    /// redo. Moving a cursor does not change it.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the text differs from what was last saved (or opened).
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    /// The text as it is now is what is on disk.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// What Tab inserts and Shift+Tab removes.
    #[must_use]
    pub fn indent_style(&self) -> IndentStyle {
        self.indent
    }

    /// Overrides the style guessed from the text.
    pub fn set_indent_style(&mut self, style: IndentStyle) {
        self.indent = style;
    }

    // MARK: Selections

    /// Replaces the selections. Positions past the end or inside a
    /// character are pulled back to the nearest valid one.
    pub fn set_selections(&mut self, selections: Selections) {
        self.selections = self.clamped(&selections);
        self.history.seal();
    }

    fn clamped(&self, selections: &Selections) -> Selections {
        selections.map(|selection| {
            Selection::new(
                self.text.floor_char_boundary(selection.anchor),
                self.text.floor_char_boundary(selection.head),
            )
            .with_goal(selection.goal())
        })
    }

    /// Moves every cursor. With `extend`, the anchors stay and the
    /// selections grow or shrink.
    pub fn move_cursors(&mut self, motion: Motion, extend: bool) {
        let moved = self.selections.map(|selection| {
            let (head, goal) = self.destination(selection, motion, extend);
            let anchor = if extend { selection.anchor } else { head };
            Selection::new(anchor, head).with_goal(goal)
        });
        self.selections = moved;
        self.history.seal();
    }

    /// Where `motion` takes the head of `selection`, and the column to
    /// keep for the next vertical move.
    fn destination(
        &self,
        selection: Selection,
        motion: Motion,
        extend: bool,
    ) -> (usize, Option<usize>) {
        let text = &self.text;
        let head = selection.head;
        let collapse = !extend && !selection.is_empty();
        let target = match motion {
            Motion::Left if collapse => selection.start(),
            Motion::Right if collapse => selection.end(),
            Motion::Left => prev_grapheme(text, head),
            Motion::Right => next_grapheme(text, head),
            Motion::WordLeft => word_left(text, head),
            Motion::WordRight => word_right(text, head),
            Motion::LineStart => {
                let line = self.line_text_range(text.byte_to_line(head));
                let first_text = line.start + self.leading_blank(line.clone());
                if head == first_text {
                    line.start
                } else {
                    first_text
                }
            }
            Motion::LineEnd => self.line_text_range(text.byte_to_line(head)).end,
            Motion::DocumentStart => 0,
            Motion::DocumentEnd => text.len_bytes(),
            Motion::Up => return self.vertical(selection, -1),
            Motion::Down => return self.vertical(selection, 1),
            Motion::PageUp(lines) => {
                return self.vertical(selection, -(lines.min(isize::MAX as usize) as isize));
            }
            Motion::PageDown(lines) => {
                return self.vertical(selection, lines.min(isize::MAX as usize) as isize);
            }
        };
        (target, None)
    }

    /// `lines` up (negative) or down from the head, in the column the
    /// selection is holding on to.
    fn vertical(&self, selection: Selection, lines: isize) -> (usize, Option<usize>) {
        let text = &self.text;
        let line = text.byte_to_line(selection.head);
        let column = selection
            .goal()
            .unwrap_or_else(|| self.column_of(selection.head));
        let Some(target) = line.checked_add_signed(lines) else {
            return (0, Some(column));
        };
        if target >= text.len_lines() {
            return (text.len_bytes(), Some(column));
        }
        (self.offset_at_column(target, column), Some(column))
    }

    /// The bytes of `line` without its line ending, CR LF included.
    fn line_text_range(&self, line: usize) -> Range<usize> {
        let range = self.text.line_range(line);
        let ends_with_cr =
            range.end > range.start && self.text.char_at(range.end - 1) == Some('\r');
        range.start..range.end - usize::from(ends_with_cr)
    }

    /// How many bytes of spaces and tabs start the text in `range`.
    fn leading_blank(&self, range: Range<usize>) -> usize {
        let mut bytes = 0;
        for chunk in self.text.chunks(range) {
            let blank = chunk.len() - chunk.trim_start_matches([' ', '\t']).len();
            bytes += blank;
            if blank < chunk.len() {
                break;
            }
        }
        bytes
    }

    /// The column of `offset`: characters since the start of its line.
    fn column_of(&self, offset: usize) -> usize {
        let start = self.text.line_to_byte(self.text.byte_to_line(offset));
        self.text
            .chunks(start..offset)
            .map(|chunk| chunk.chars().count())
            .sum()
    }

    /// The offset `column` characters into `line`, or the end of the line
    /// if it is shorter. Never inside a grapheme.
    fn offset_at_column(&self, line: usize, column: usize) -> usize {
        let range = self.line_text_range(line);
        let mut remaining = column;
        let mut offset = range.start;
        'chunks: for chunk in self.text.chunks(range.clone()) {
            for ch in chunk.chars() {
                if remaining == 0 {
                    break 'chunks;
                }
                remaining -= 1;
                offset += ch.len_utf8();
            }
        }
        floor_grapheme(&self.text, offset.min(range.end)).max(range.start)
    }

    /// Selects everything.
    pub fn select_all(&mut self) {
        self.selections = Selections::single(Selection::new(0, self.text.len_bytes()));
        self.history.seal();
    }

    /// Selects the word at `offset`, as a double click does.
    pub fn select_word_at(&mut self, offset: usize) {
        let (start, end) = word_around(&self.text, offset);
        self.selections = Selections::single(Selection::new(start, end));
        self.history.seal();
    }

    /// Selects the line at `offset` with its line break, as a triple click
    /// does.
    pub fn select_line_at(&mut self, offset: usize) {
        let line = self.text.byte_to_line(offset);
        let start = self.text.line_to_byte(line);
        let end = self.text.line_to_byte(line + 1);
        self.selections = Selections::single(Selection::new(start, end));
        self.history.seal();
    }

    /// Puts the cursor at `offset`, as a click does. With `extend`, the
    /// primary selection reaches to it instead, as a drag or a Shift+click
    /// does. Either way only one selection remains.
    pub fn set_cursor(&mut self, offset: usize, extend: bool) {
        let head = self.text.floor_char_boundary(offset);
        let anchor = if extend {
            self.selections.primary().anchor
        } else {
            head
        };
        self.selections = Selections::single(Selection::new(anchor, head));
        self.history.seal();
    }

    /// Adds a caret at `offset` and makes it the primary. If a caret is
    /// already there it is removed instead, unless it is the only one.
    pub fn add_cursor(&mut self, offset: usize) {
        let at = self.text.floor_char_boundary(offset);
        let mut items = self.selections.items().to_vec();
        if let Some(existing) = items
            .iter()
            .position(|item| item.is_empty() && item.head == at)
        {
            if items.len() > 1 {
                items.remove(existing);
                let primary = items.len() - 1;
                self.selections = Selections::new(items, primary);
            }
        } else {
            items.push(Selection::caret(at));
            let primary = items.len() - 1;
            self.selections = Selections::new(items, primary);
        }
        self.history.seal();
    }

    /// Adds a caret on the line below the last cursor (`direction` 1) or
    /// above the first (`direction` -1), in the same column.
    pub fn add_cursor_vertically(&mut self, direction: isize) {
        let items = self.selections.items();
        let from = if direction < 0 {
            items[0]
        } else {
            items[items.len() - 1]
        };
        let column = from.goal().unwrap_or_else(|| self.column_of(from.head));
        let line = self.text.byte_to_line(from.head);
        let Some(target) = line.checked_add_signed(direction.signum()) else {
            return;
        };
        if target >= self.text.len_lines() {
            return;
        }
        let caret = Selection::caret(self.offset_at_column(target, column)).with_goal(Some(column));
        let mut all = items.to_vec();
        all.push(caret);
        let primary = all.len() - 1;
        self.selections = Selections::new(all, primary);
        self.history.seal();
    }

    /// Drops every selection but the primary, as Escape does.
    pub fn keep_primary_selection(&mut self) {
        self.selections = Selections::single(self.selections.primary());
        self.history.seal();
    }

    /// With a caret, selects the word under it. With a selection, also
    /// selects the next place the same text occurs, wrapping around.
    pub fn select_next_occurrence(&mut self) {
        if self.selections.items().iter().any(Selection::is_empty) {
            let expanded = self.selections.map(|selection| {
                if selection.is_empty() {
                    let (start, end) = word_around(&self.text, selection.head);
                    Selection::new(start, end)
                } else {
                    selection
                }
            });
            self.selections = expanded;
            self.history.seal();
            return;
        }
        let primary = self.selections.primary();
        let needle = self.text.slice_to_string(primary.range());
        let len = self.text.len_bytes();
        let taken = |at: usize| {
            self.selections
                .items()
                .iter()
                .any(|item| item.start() < at + needle.len() && at < item.end())
        };
        let mut from = primary.end();
        let mut wrapped = false;
        let found = loop {
            let limit = if wrapped { primary.start() } else { len };
            match find(&self.text, &needle, from..limit) {
                Some(at) if !taken(at) => break Some(at),
                Some(at) => from = at + needle.len().max(1),
                None if wrapped => break None,
                None => {
                    wrapped = true;
                    from = 0;
                }
            }
        };
        if let Some(at) = found {
            let mut items = self.selections.items().to_vec();
            items.push(Selection::new(at, at + needle.len()));
            let primary = items.len() - 1;
            self.selections = Selections::new(items, primary);
            self.history.seal();
        }
    }

    /// The text each selection covers, in order. A caret gives "".
    #[must_use]
    pub fn selected_text(&self) -> Vec<String> {
        self.selections
            .items()
            .iter()
            .map(|item| self.text.slice_to_string(item.range()))
            .collect()
    }

    // MARK: Editing

    /// Applies `transaction`, records it for undo, and moves the
    /// selections as `follow` says. Does nothing for a no-op.
    fn commit(&mut self, transaction: Transaction, kind: EditKind, follow: Follow) {
        if transaction.is_noop() {
            return;
        }
        let before = self.selections.clone();
        let undo = transaction.apply(&mut self.text);
        self.revision += 1;
        let after = match follow {
            Follow::CaretsAtEnds => {
                before.map(|item| Selection::caret(transaction.map(item.end(), Bias::After)))
            }
            Follow::KeepShape => before.map(|item| {
                Selection::new(
                    transaction.map(item.anchor, Bias::After),
                    transaction.map(item.head, Bias::After),
                )
            }),
            Follow::Exactly(selections) => selections,
        };
        let after = self.clamped(&after);
        self.history.record(
            Step {
                redo: transaction,
                undo,
            },
            &before,
            &after,
            kind,
        );
        self.selections = after;
    }

    /// Replaces every selection with the text `per_selection` gives it.
    fn replace_selections(
        &mut self,
        kind: EditKind,
        mut per_selection: impl FnMut(usize, &Selection) -> String,
    ) {
        let edits = self
            .selections
            .items()
            .iter()
            .enumerate()
            .map(|(index, item)| Edit {
                range: item.range(),
                text: per_selection(index, item),
            })
            .collect();
        if let Some(transaction) = Transaction::new(edits) {
            self.commit(transaction, kind, Follow::CaretsAtEnds);
        }
    }

    /// Types `text` at every cursor, replacing what is selected.
    pub fn insert(&mut self, text: &str) {
        let mut graphemes = unicode_segmentation::UnicodeSegmentation::graphemes(text, true);
        let kind = match (graphemes.next(), graphemes.next()) {
            (Some(only), None) if only.contains(['\n', '\r']) => EditKind::Other,
            (Some(only), None) if only.chars().all(char::is_whitespace) => EditKind::TypingSpace,
            (Some(_), None) => EditKind::TypingWord,
            _ => EditKind::Other,
        };
        self.replace_selections(kind, |_, _| text.to_owned());
    }

    /// Pastes `text`. With several cursors and exactly one line of text
    /// for each, every cursor gets its own line; otherwise each gets all
    /// of it.
    pub fn paste(&mut self, text: &str) {
        let lines: Vec<&str> = text.split('\n').collect();
        if self.selections.len() > 1 && lines.len() == self.selections.len() {
            self.replace_selections(EditKind::Other, |index, _| {
                lines[index].trim_end_matches('\r').to_owned()
            });
        } else {
            self.replace_selections(EditKind::Other, |_, _| text.to_owned());
        }
    }

    /// Starts a new line at every cursor, indented like the line it left.
    pub fn newline(&mut self) {
        let indents: Vec<String> = self
            .selections
            .items()
            .iter()
            .map(|item| {
                let line_start = self.text.line_to_byte(self.text.byte_to_line(item.start()));
                let blank = self.leading_blank(line_start..item.start());
                self.text.slice_to_string(line_start..line_start + blank)
            })
            .collect();
        self.replace_selections(EditKind::Other, |index, _| format!("\n{}", indents[index]));
    }

    /// Replaces `range` with `text` and leaves a single caret after it.
    /// For changes that come from outside the keyboard: an input method, a
    /// language server, a script.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let start = self.text.floor_char_boundary(range.start);
        let end = self.text.floor_char_boundary(range.end).max(start);
        let caret = Selections::caret(start + text.len());
        self.commit(
            Transaction::single(start..end, text),
            EditKind::Other,
            Follow::Exactly(caret),
        );
    }

    /// Deletes at every cursor.
    pub fn delete(&mut self, deletion: Deletion) {
        let text = &self.text;
        let all_carets = self.selections.items().iter().all(Selection::is_empty);
        let mut ranges: Vec<Range<usize>> = self
            .selections
            .items()
            .iter()
            .map(|item| {
                if !item.is_empty() {
                    return item.range();
                }
                let at = item.head;
                match deletion {
                    Deletion::Backward => prev_grapheme(text, at)..at,
                    Deletion::Forward => at..next_grapheme(text, at),
                    Deletion::WordBackward => word_left(text, at)..at,
                    Deletion::WordForward => at..word_right(text, at),
                    Deletion::ToLineStart => {
                        let start = text.line_to_byte(text.byte_to_line(at));
                        if start == at {
                            prev_grapheme(text, at)..at
                        } else {
                            start..at
                        }
                    }
                    Deletion::ToLineEnd => {
                        let end = self.line_text_range(text.byte_to_line(at)).end;
                        if end == at {
                            at..next_grapheme(text, at)
                        } else {
                            at..end
                        }
                    }
                }
            })
            .filter(|range| !range.is_empty())
            .collect();
        // Neighbouring cursors can reach for the same text.
        ranges.sort_by_key(|range| range.start);
        let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
        for range in ranges {
            match merged.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => merged.push(range),
            }
        }
        let kind = match deletion {
            Deletion::Backward if all_carets => EditKind::DeletingBackward,
            Deletion::Forward if all_carets => EditKind::DeletingForward,
            _ => EditKind::Other,
        };
        let edits = merged
            .into_iter()
            .map(|range| Edit {
                range,
                text: String::new(),
            })
            .collect();
        if let Some(transaction) = Transaction::new(edits) {
            self.commit(transaction, kind, Follow::CaretsAtEnds);
        }
    }

    /// The first byte of every line a selection touches, once each. A
    /// selection that ends at the very start of a line does not touch it.
    fn selected_line_starts(&self) -> Vec<usize> {
        let mut starts = Vec::new();
        for item in self.selections.items() {
            let first = self.text.byte_to_line(item.start());
            let mut last = self.text.byte_to_line(item.end());
            if !item.is_empty() && last > first && self.text.line_to_byte(last) == item.end() {
                last -= 1;
            }
            for line in first..=last {
                let start = self.text.line_to_byte(line);
                if starts.last() != Some(&start) {
                    starts.push(start);
                }
            }
        }
        starts.dedup();
        starts
    }

    /// Tab. At carets, moves to the next indent stop. With a selection,
    /// indents every line it touches by one level.
    pub fn indent(&mut self) {
        if self.selections.items().iter().all(Selection::is_empty) {
            let style = self.indent;
            let columns: Vec<usize> = self
                .selections
                .items()
                .iter()
                .map(|item| self.column_of(item.head))
                .collect();
            self.replace_selections(EditKind::Other, |index, _| match style {
                IndentStyle::Tabs => "\t".to_owned(),
                IndentStyle::Spaces(width) => {
                    " ".repeat(width.max(1) - columns[index] % width.max(1))
                }
            });
            return;
        }
        let unit = match self.indent {
            IndentStyle::Tabs => "\t".to_owned(),
            IndentStyle::Spaces(width) => " ".repeat(width.max(1)),
        };
        let edits = self
            .selected_line_starts()
            .into_iter()
            .filter(|&start| {
                // Blank lines stay blank.
                let line = self.line_text_range(self.text.byte_to_line(start));
                !line.is_empty()
            })
            .map(|start| Edit {
                range: start..start,
                text: unit.clone(),
            })
            .collect();
        if let Some(transaction) = Transaction::new(edits) {
            self.commit(transaction, EditKind::Other, Follow::KeepShape);
        }
    }

    /// Shift+Tab. Removes one level of indentation from every line a
    /// selection or caret is on.
    pub fn outdent(&mut self) {
        let width = match self.indent {
            IndentStyle::Tabs => 4,
            IndentStyle::Spaces(width) => width.max(1),
        };
        let edits = self
            .selected_line_starts()
            .into_iter()
            .filter_map(|start| {
                let head = self
                    .text
                    .slice_to_string(start..(start + width).min(self.text.len_bytes()));
                let remove = if head.starts_with('\t') {
                    1
                } else {
                    head.len() - head.trim_start_matches(' ').len()
                };
                (remove > 0).then(|| Edit {
                    range: start..start + remove,
                    text: String::new(),
                })
            })
            .collect();
        if let Some(transaction) = Transaction::new(edits) {
            self.commit(transaction, EditKind::Other, Follow::KeepShape);
        }
    }

    // MARK: Undo

    /// Takes back the last change. False if there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some((transactions, selections)) = self.history.undo() else {
            return false;
        };
        self.replay(&transactions, &selections);
        true
    }

    /// Reapplies the change last undone. False if there is nothing to
    /// redo.
    pub fn redo(&mut self) -> bool {
        let Some((transactions, selections)) = self.history.redo() else {
            return false;
        };
        self.replay(&transactions, &selections);
        true
    }

    fn replay(&mut self, transactions: &[Transaction], selections: &Selections) {
        for transaction in transactions {
            transaction.apply(&mut self.text);
        }
        self.revision += 1;
        self.selections = self.clamped(selections);
    }

    /// Everything until the matching [`Buffer::end_undo_group`] undoes as
    /// one step. Groups nest.
    pub fn begin_undo_group(&mut self) {
        self.history.begin_group();
    }

    /// Ends a group started with [`Buffer::begin_undo_group`].
    pub fn end_undo_group(&mut self) {
        self.history.end_group();
    }
}
