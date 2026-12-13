//! The buffer: text, selections, and every command that changes either.
//!
//! Every editing command works on all selections at once. It builds one
//! [`Transaction`] whose edits are in the coordinates of the text before
//! the command, applies it, and derives the new selections by mapping the
//! old ones through it. That is all multi-cursor editing is.
//!
//! The text holds a line break as `\n` alone, however it arrives:
//! every command that puts text in turns a `\r\n` in it into `\n`, as
//! reading a file with Windows line endings does, and writing the file
//! puts its `\r\n` back once.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

use drift_rope::Rope;

use crate::boundary::{
    Class, chars_backward, chars_forward, class, find, floor_grapheme, next_grapheme,
    prev_grapheme, word_around, word_left, word_right,
};
use crate::edit::{Bias, Changes, Edit, TextChange, Transaction};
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

/// Lines a view has put away under the line before them, as places in
/// the text, so that the fold follows its text through an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FoldAnchor {
    /// Somewhere on the line that stays in view: its end, when the
    /// fold was made.
    start: usize,
    /// The start of the first line after the fold. None for a fold
    /// that runs to the end of the text.
    after: Option<usize>,
}

/// An open document's text and selections.
///
/// A buffer can be looked at through several views at once, as in a split
/// editor. Each view has its own selections. One view is current: every
/// command acts on its selections, and the others are carried through the
/// change so they stay on the same text.
pub struct Buffer {
    text: Rope,
    /// The selections of each view. Never empty.
    views: Vec<Selections>,
    /// The folds of each view, in the order of the text; of two that
    /// start on the same line, the longer first.
    folds: Vec<Vec<FoldAnchor>>,
    /// The view commands act on.
    current: usize,
    history: History,
    revision: u64,
    indent: IndentStyle,
    /// Every edit since they were last taken, in the order they happened.
    changes: Vec<TextChange>,
    /// More edits happened than `changes` keeps, and it was emptied.
    changes_lost: bool,
    /// Stretches of the text that something outside is keeping track
    /// of, by layer: what a language server complained of, the meanings
    /// it gave to names. Each stays on its text through every edit.
    tracked: BTreeMap<u32, Vec<Range<usize>>>,
    /// Whether the text is not to be changed (see
    /// [`Buffer::set_read_only`]).
    read_only: bool,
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
            views: vec![Selections::caret(0)],
            folds: vec![Vec::new()],
            current: 0,
            history: History::default(),
            revision: 0,
            indent,
            changes: Vec::new(),
            changes_lost: false,
            tracked: BTreeMap::new(),
            read_only: false,
        }
    }

    /// Whether the text is not to be changed.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Says whether the text is not to be changed. While it is not,
    /// every edit does nothing: nothing is typed, removed, or replaced,
    /// and there is nothing new to undo. Cursors still move. For text
    /// that is only part of what it will be, a file still being read.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// The most changes kept for [`Buffer::take_changes`]. A document
    /// nobody is parsing never takes them.
    pub const CHANGE_LIMIT: usize = 1024;

    /// Every edit since this was last called, in the order they
    /// happened, for keeping a syntax tree in step with the text. If
    /// more than [`Buffer::CHANGE_LIMIT`] went by untaken, says so once
    /// and starts again.
    pub fn take_changes(&mut self) -> Changes {
        if std::mem::take(&mut self.changes_lost) {
            self.changes.clear();
            return Changes::Lost;
        }
        Changes::Exact(std::mem::take(&mut self.changes))
    }

    /// Notes what `transaction` is about to do to the text.
    fn note(&mut self, transaction: &Transaction) {
        if self.changes_lost {
            return;
        }
        let changes = transaction.changes(&self.text);
        if self.changes.len() + changes.len() > Self::CHANGE_LIMIT {
            self.changes.clear();
            self.changes_lost = true;
        } else {
            self.changes.extend(changes);
        }
    }

    /// The text. Clone it for a snapshot that later edits do not touch.
    #[must_use]
    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// The selections of the current view.
    #[must_use]
    pub fn selections(&self) -> &Selections {
        &self.views[self.current]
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

    /// Says that the text as it is has never been saved anywhere: the
    /// buffer is dirty, and stays dirty wherever undo and redo go, until
    /// it is saved. For text that did not come from a file, such as a
    /// document brought back from a session without ever having had one.
    pub fn mark_unsaved(&mut self) {
        self.history.mark_unsaved();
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

    // MARK: Views

    /// How many views the buffer has; at least one.
    #[must_use]
    pub fn view_count(&self) -> usize {
        self.views.len()
    }

    /// The view commands act on.
    #[must_use]
    pub fn current_view(&self) -> usize {
        self.current
    }

    /// Makes `view` the one commands act on. Changing views ends a run of
    /// typing, so what each view typed undoes on its own. False if there
    /// is no such view.
    pub fn set_current_view(&mut self, view: usize) -> bool {
        if view >= self.views.len() {
            return false;
        }
        if view != self.current {
            self.current = view;
            self.history.seal();
        }
        true
    }

    /// The selections of `view`, whether or not it is the current one.
    #[must_use]
    pub fn selections_of(&self, view: usize) -> Option<&Selections> {
        self.views.get(view)
    }

    /// Adds a view whose cursors start where those of view `like` are, as
    /// a split does, and returns its number. The current view stays
    /// current. None if there is no view `like`.
    pub fn add_view(&mut self, like: usize) -> Option<usize> {
        let selections = self.views.get(like)?.clone();
        self.views.push(selections);
        // And with the same lines folded: a split shows what was there.
        self.folds.push(self.folds[like].clone());
        Some(self.views.len() - 1)
    }

    /// Removes a view; the ones after it move down one. If it was the
    /// current view, the one before it becomes current. False if there is
    /// no such view or it is the only one.
    pub fn remove_view(&mut self, view: usize) -> bool {
        if view >= self.views.len() || self.views.len() == 1 {
            return false;
        }
        self.views.remove(view);
        self.folds.remove(view);
        if view < self.current {
            self.current -= 1;
        } else if view == self.current {
            self.current = self.current.saturating_sub(1);
            self.history.seal();
        }
        true
    }

    /// Where a view that did not make a change has its selections after
    /// it: on the same text.
    fn carried(selections: &Selections, transaction: &Transaction) -> Selections {
        selections.map(|item| {
            if item.is_empty() {
                // Text typed exactly at another view's caret goes in
                // behind it: someone else's typing does not drag a caret.
                return Selection::caret(transaction.map(item.head, Bias::Before));
            }
            // A selection keeps the text it covered and does not take in
            // what is typed at either edge.
            let start = transaction.map(item.start(), Bias::After);
            let end = transaction.map(item.end(), Bias::Before).max(start);
            if item.is_backward() {
                Selection::new(end, start)
            } else {
                Selection::new(start, end)
            }
        })
    }

    /// Carries every view but the current one through `transaction`,
    /// which has just been applied, and every view's folds.
    fn carry_other_views(&mut self, transaction: &Transaction) {
        for view in 0..self.views.len() {
            if view != self.current {
                let carried = Self::carried(&self.views[view], transaction);
                self.views[view] = self.clamped(&carried);
            }
        }
        for view in 0..self.folds.len() {
            if self.folds[view].is_empty() {
                continue;
            }
            // What is typed where a fold starts stays in front of it,
            // on the line in view; what is typed at the start of the
            // line after a fold stays on that line.
            let mut carried: Vec<FoldAnchor> = self.folds[view]
                .iter()
                .map(|fold| FoldAnchor {
                    start: transaction.map(fold.start, Bias::Before),
                    after: fold.after.map(|after| transaction.map(after, Bias::Before)),
                })
                .collect();
            carried.retain(|fold| self.fold_lines(fold).is_some());
            self.sort_folds(&mut carried);
            self.folds[view] = carried;
        }
        // What is tracked stays on its text. What is typed against
        // either end of a stretch is not part of it, so its start goes
        // after what is put there and its end stays before.
        for ranges in self.tracked.values_mut() {
            for range in ranges {
                let end = transaction.map(range.end, Bias::Before);
                let start = transaction.map(range.start, Bias::After).min(end);
                *range = start..end;
            }
        }
    }

    // MARK: Folds

    /// The lines of a fold: the one it starts on, and the last one that
    /// goes. None for a fold that no longer hides any line.
    fn fold_lines(&self, fold: &FoldAnchor) -> Option<(usize, usize)> {
        let total = self.text.len_lines();
        let length = self.text.len_bytes();
        let line = self.text.byte_to_line(fold.start.min(length));
        let last = match fold.after {
            Some(after) => self.text.byte_to_line(after.min(length)).checked_sub(1)?,
            None => total - 1,
        };
        (last > line).then_some((line, last))
    }

    /// Puts `folds` in the order of the text; of two that start on the
    /// same line, the longer first; and each only once.
    fn sort_folds(&self, folds: &mut Vec<FoldAnchor>) {
        let mut keyed: Vec<((usize, usize), FoldAnchor)> = folds
            .iter()
            .filter_map(|fold| self.fold_lines(fold).map(|lines| (lines, *fold)))
            .collect();
        keyed.sort_by(|a, b| a.0.0.cmp(&b.0.0).then(b.0.1.cmp(&a.0.1)));
        keyed.dedup_by_key(|(lines, _)| *lines);
        *folds = keyed.into_iter().map(|(_, fold)| fold).collect();
    }

    /// The folds of `view`: for each, the line it starts on, which
    /// stays in view, and the last line that goes. In the order of the
    /// text; of two that start on the same line, the longer first. A
    /// view that is not there has none.
    #[must_use]
    pub fn folds_of(&self, view: usize) -> Vec<(usize, usize)> {
        self.folds.get(view).map_or_else(Vec::new, |folds| {
            folds
                .iter()
                .filter_map(|fold| self.fold_lines(fold))
                .collect()
        })
    }

    /// The lines `view` does not show: stretches of them, each its
    /// first and last line, in order, with none touching the next.
    #[must_use]
    pub fn hidden_lines_of(&self, view: usize) -> Vec<(usize, usize)> {
        let mut hidden: Vec<(usize, usize)> = Vec::new();
        // In the order of the lines they start on, so each either adds
        // to the last stretch or starts another.
        for (line, last) in self.folds_of(view) {
            match hidden.last_mut() {
                Some(stretch) if line < stretch.1 + 1 => stretch.1 = stretch.1.max(last),
                _ => hidden.push((line + 1, last)),
            }
        }
        hidden
    }

    /// Folds the lines after `line` through `last` away under `line`,
    /// in the current view. False, with nothing done, if that is no
    /// lines or they are not all there.
    pub fn fold(&mut self, line: usize, last: usize) -> bool {
        let total = self.text.len_lines();
        if last <= line || last >= total {
            return false;
        }
        let fold = FoldAnchor {
            start: self.text.line_range(line).end,
            after: (last + 1 < total).then(|| self.text.line_to_byte(last + 1)),
        };
        let mut folds = std::mem::take(&mut self.folds[self.current]);
        folds.push(fold);
        self.sort_folds(&mut folds);
        self.folds[self.current] = folds;
        true
    }

    /// Shows what is folded under `line` in the current view. Folds
    /// inside it stay folded. False if nothing is folded under it.
    pub fn unfold(&mut self, line: usize) -> bool {
        self.drop_folds(|(start, _)| start == line)
    }

    /// Shows `line` in the current view, however many folds hide it.
    /// False if none does.
    pub fn unfold_around(&mut self, line: usize) -> bool {
        self.drop_folds(|(start, last)| start < line && line <= last)
    }

    /// Shows every line of the current view.
    pub fn unfold_all(&mut self) {
        self.folds[self.current].clear();
    }

    /// Lets go of the current view's folds whose lines `goes` picks.
    /// Whether there were any.
    fn drop_folds(&mut self, goes: impl Fn((usize, usize)) -> bool) -> bool {
        let folds = std::mem::take(&mut self.folds[self.current]);
        let before = folds.len();
        let kept: Vec<FoldAnchor> = folds
            .into_iter()
            .filter(|fold| self.fold_lines(fold).is_some_and(|lines| !goes(lines)))
            .collect();
        let dropped = kept.len() < before;
        self.folds[self.current] = kept;
        dropped
    }

    /// Shows every line of `view` that either end of one of its
    /// selections is on: a cursor that has landed inside a fold opens
    /// it, and every fold around that one. Whether anything was opened.
    pub fn reveal_cursors(&mut self, view: usize) -> bool {
        let Some(selections) = self.views.get(view) else {
            return false;
        };
        if self.folds[view].is_empty() {
            return false;
        }
        let lines: Vec<usize> = selections
            .items()
            .iter()
            .flat_map(|item| [item.anchor, item.head])
            .map(|offset| self.text.byte_to_line(offset))
            .collect();
        let folds = std::mem::take(&mut self.folds[view]);
        let before = folds.len();
        let kept: Vec<FoldAnchor> = folds
            .into_iter()
            .filter(|fold| {
                self.fold_lines(fold).is_some_and(|(start, last)| {
                    !lines.iter().any(|&line| start < line && line <= last)
                })
            })
            .collect();
        let opened = kept.len() < before;
        self.folds[view] = kept;
        opened
    }

    /// Moves every cursor of the current view that is inside what is
    /// folded to the end of the line it is folded under, selecting
    /// nothing: what folding does to a cursor in what it puts away.
    pub fn cursors_out_of_hidden(&mut self) {
        let hidden = self.hidden_lines_of(self.current);
        if hidden.is_empty() {
            return;
        }
        let moved = self.views[self.current].map(|item| {
            let inside = [item.head, item.anchor]
                .into_iter()
                .find_map(|offset| Self::hidden_around(&hidden, self.text.byte_to_line(offset)));
            match inside {
                Some((first, _)) => Selection::caret(self.line_text_range(first - 1).end),
                None => item,
            }
        });
        self.views[self.current] = self.clamped(&moved);
        self.history.seal();
    }

    /// The stretch of hidden lines `line` is in, if it is in one.
    fn hidden_around(hidden: &[(usize, usize)], line: usize) -> Option<(usize, usize)> {
        hidden
            .iter()
            .copied()
            .find(|&(first, last)| first <= line && line <= last)
    }

    /// Where a cursor that `target` would put on a hidden line goes
    /// instead: going forward, the start of the next line in view, and
    /// going back, or with no line in view after, the end of the line
    /// the fold starts on. A `target` in view is where it goes.
    fn out_of_hidden(&self, target: usize, forward: bool) -> usize {
        let hidden = self.hidden_lines_of(self.current);
        if hidden.is_empty() {
            return target;
        }
        let Some((first, last)) = Self::hidden_around(&hidden, self.text.byte_to_line(target))
        else {
            return target;
        };
        if forward && last + 1 < self.text.len_lines() {
            self.text.line_to_byte(last + 1)
        } else {
            self.line_text_range(first - 1).end
        }
    }

    // MARK: Selections

    /// Replaces the selections. Positions past the end or inside a
    /// character are pulled back to the nearest valid one.
    pub fn set_selections(&mut self, selections: Selections) {
        self.views[self.current] = self.clamped(&selections);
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
        let moved = self.views[self.current].map(|selection| {
            let (head, goal) = self.destination(selection, motion, extend);
            let anchor = if extend { selection.anchor } else { head };
            Selection::new(anchor, head).with_goal(goal)
        });
        self.views[self.current] = moved;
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
        // Which way it goes, for stepping over what is folded.
        let forward = matches!(
            motion,
            Motion::Right | Motion::WordRight | Motion::LineEnd | Motion::DocumentEnd
        );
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
        (self.out_of_hidden(target, forward), None)
    }

    /// The line `lines` lines in view up (negative) or down from
    /// `line`, stepping over what is folded. None above the first line;
    /// below the last line in view, the number of lines there are.
    fn line_in_view(&self, hidden: &[(usize, usize)], line: usize, lines: isize) -> Option<usize> {
        let total = self.text.len_lines();
        let mut line = line;
        for _ in 0..lines.unsigned_abs() {
            if lines > 0 {
                let mut next = line + 1;
                if let Some((_, last)) = Self::hidden_around(hidden, next) {
                    next = last + 1;
                }
                if next >= total {
                    return Some(total);
                }
                line = next;
            } else {
                let mut previous = line.checked_sub(1)?;
                if let Some((first, _)) = Self::hidden_around(hidden, previous) {
                    // The line a fold starts on is always in view.
                    previous = first - 1;
                }
                line = previous;
            }
        }
        Some(line)
    }

    /// `lines` up (negative) or down from the head, in the column the
    /// selection is holding on to.
    fn vertical(&self, selection: Selection, lines: isize) -> (usize, Option<usize>) {
        let text = &self.text;
        let line = text.byte_to_line(selection.head);
        let column = selection
            .goal()
            .unwrap_or_else(|| self.column_of(selection.head));
        let hidden = self.hidden_lines_of(self.current);
        if !hidden.is_empty() {
            // Counting only the lines in view.
            let Some(target) = self.line_in_view(&hidden, line, lines) else {
                return (0, Some(column));
            };
            if target >= text.len_lines() {
                // Past the last line in view: its end.
                let end = self.out_of_hidden(text.len_bytes(), true);
                return (end, Some(column));
            }
            return (self.offset_at_column(target, column), Some(column));
        }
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
        self.views[self.current] = Selections::single(Selection::new(0, self.text.len_bytes()));
        self.history.seal();
    }

    /// The word `offset` is in, or is at the end of: letters, digits,
    /// and underscores, which is what a name is made of. None where
    /// there is no word: in space, or among punctuation.
    #[must_use]
    pub fn word_at(&self, offset: usize) -> Option<Range<usize>> {
        let text = &self.text;
        let offset = text.floor_char_boundary(offset.min(text.len_bytes()));
        let is_word = |ch: char| class(ch) == Class::Word;
        let in_word = text.char_at(offset).is_some_and(is_word);
        let after_word = chars_backward(text, offset)
            .next()
            .is_some_and(|(_, ch)| is_word(ch));
        if !in_word && !after_word {
            return None;
        }
        let mut start = offset;
        for (at, ch) in chars_backward(text, offset) {
            if !is_word(ch) {
                break;
            }
            start = at;
        }
        let mut end = offset;
        for (at, ch) in chars_forward(text, offset) {
            if !is_word(ch) {
                break;
            }
            end = at + ch.len_utf8();
        }
        Some(start..end)
    }

    // MARK: What is tracked from outside

    /// Keeps track of `ranges` as layer `layer`, in place of whatever
    /// that layer held: each stays on its text through every edit. A
    /// range past the end of the text, or backwards, is made to fit.
    pub fn set_tracked(&mut self, layer: u32, ranges: Vec<Range<usize>>) {
        if ranges.is_empty() {
            self.tracked.remove(&layer);
            return;
        }
        let length = self.text.len_bytes();
        let fitted = ranges
            .into_iter()
            .map(|range| {
                let start = self.text.floor_char_boundary(range.start.min(length));
                let end = self.text.floor_char_boundary(range.end.min(length));
                start..end.max(start)
            })
            .collect();
        self.tracked.insert(layer, fitted);
    }

    /// Where the ranges of layer `layer` are now: one for each that was
    /// given, in the order they were given. One whose text is all gone
    /// is empty.
    #[must_use]
    pub fn tracked(&self, layer: u32) -> &[Range<usize>] {
        self.tracked.get(&layer).map_or(&[], Vec::as_slice)
    }

    /// Makes several changes at once, as one step to undo: each a range
    /// of the text as it is now, and what goes there. For changes that
    /// come from outside the keyboard: a rename, a reformat. Cursors
    /// stay on their text. False, with nothing changed, if two of the
    /// changes run into each other or none of them changes anything.
    pub fn apply_edits(&mut self, edits: Vec<(Range<usize>, String)>) -> bool {
        let length = self.text.len_bytes();
        let edits: Vec<Edit> = edits
            .into_iter()
            .map(|(range, text)| {
                let start = self.text.floor_char_boundary(range.start.min(length));
                let end = self.text.floor_char_boundary(range.end.min(length));
                let text = match plain_line_breaks(&text) {
                    Cow::Borrowed(_) => text,
                    Cow::Owned(plain) => plain,
                };
                Edit {
                    range: start..end.max(start),
                    text,
                }
            })
            .collect();
        if self.read_only {
            return false;
        }
        let Some(transaction) = Transaction::new(edits).filter(|found| !found.is_noop()) else {
            return false;
        };
        // A caret stays on its text, and a selection keeps what it had.
        let after = self.views[self.current].map(|item| {
            if item.is_empty() {
                return Selection::caret(transaction.map(item.head, Bias::After));
            }
            let start = transaction.map(item.start(), Bias::After);
            let end = transaction.map(item.end(), Bias::Before).max(start);
            if item.head >= item.anchor {
                Selection::new(start, end)
            } else {
                Selection::new(end, start)
            }
        });
        self.commit(transaction, EditKind::Other, Follow::Exactly(after));
        true
    }

    /// Selects the word at `offset`, as a double click does.
    pub fn select_word_at(&mut self, offset: usize) {
        let (start, end) = word_around(&self.text, offset);
        self.views[self.current] = Selections::single(Selection::new(start, end));
        self.history.seal();
    }

    /// What `range` grows to with nothing known about the text: the
    /// word it is in, then its line, then everything. None when it is
    /// everything already.
    #[must_use]
    pub fn wider(&self, range: Range<usize>) -> Option<Range<usize>> {
        let holds = |outer: &Range<usize>| {
            outer.start <= range.start && range.end <= outer.end && outer.len() > range.len()
        };
        let (start, end) = word_around(&self.text, range.start);
        if holds(&(start..end)) {
            return Some(start..end);
        }
        let line = self.line_text_range(self.text.byte_to_line(range.start));
        if holds(&line) {
            return Some(line);
        }
        let all = 0..self.text.len_bytes();
        holds(&all).then_some(all)
    }

    /// Selects the line at `offset` with its line break, as a triple click
    /// does.
    pub fn select_line_at(&mut self, offset: usize) {
        let line = self.text.byte_to_line(offset);
        let start = self.text.line_to_byte(line);
        let end = self.text.line_to_byte(line + 1);
        self.views[self.current] = Selections::single(Selection::new(start, end));
        self.history.seal();
    }

    /// Puts the cursor at `offset`, as a click does. With `extend`, the
    /// primary selection reaches to it instead, as a drag or a Shift+click
    /// does. Either way only one selection remains.
    pub fn set_cursor(&mut self, offset: usize, extend: bool) {
        let head = self.text.floor_char_boundary(offset);
        let anchor = if extend {
            self.views[self.current].primary().anchor
        } else {
            head
        };
        self.views[self.current] = Selections::single(Selection::new(anchor, head));
        self.history.seal();
    }

    /// Adds a caret at `offset` and makes it the primary. If a caret is
    /// already there it is removed instead, unless it is the only one.
    pub fn add_cursor(&mut self, offset: usize) {
        let at = self.text.floor_char_boundary(offset);
        let mut items = self.views[self.current].items().to_vec();
        if let Some(existing) = items
            .iter()
            .position(|item| item.is_empty() && item.head == at)
        {
            if items.len() > 1 {
                items.remove(existing);
                let primary = items.len() - 1;
                self.views[self.current] = Selections::new(items, primary);
            }
        } else {
            items.push(Selection::caret(at));
            let primary = items.len() - 1;
            self.views[self.current] = Selections::new(items, primary);
        }
        self.history.seal();
    }

    /// Adds a caret on the line below the last cursor (`direction` 1) or
    /// above the first (`direction` -1), in the same column.
    pub fn add_cursor_vertically(&mut self, direction: isize) {
        let items = self.views[self.current].items();
        let from = if direction < 0 {
            items[0]
        } else {
            items[items.len() - 1]
        };
        let column = from.goal().unwrap_or_else(|| self.column_of(from.head));
        let line = self.text.byte_to_line(from.head);
        // The next line in view, over whatever is folded.
        let hidden = self.hidden_lines_of(self.current);
        let Some(target) = self.line_in_view(&hidden, line, direction.signum()) else {
            return;
        };
        if target >= self.text.len_lines() {
            return;
        }
        let caret = Selection::caret(self.offset_at_column(target, column)).with_goal(Some(column));
        let mut all = items.to_vec();
        all.push(caret);
        let primary = all.len() - 1;
        self.views[self.current] = Selections::new(all, primary);
        self.history.seal();
    }

    /// Drops every selection but the primary, as Escape does.
    pub fn keep_primary_selection(&mut self) {
        self.views[self.current] = Selections::single(self.views[self.current].primary());
        self.history.seal();
    }

    /// With a caret, selects the word under it. With a selection, also
    /// selects the next place the same text occurs, wrapping around.
    pub fn select_next_occurrence(&mut self) {
        if self.views[self.current]
            .items()
            .iter()
            .any(Selection::is_empty)
        {
            let expanded = self.views[self.current].map(|selection| {
                if selection.is_empty() {
                    let (start, end) = word_around(&self.text, selection.head);
                    Selection::new(start, end)
                } else {
                    selection
                }
            });
            self.views[self.current] = expanded;
            self.history.seal();
            return;
        }
        let primary = self.views[self.current].primary();
        let needle = self.text.slice_to_string(primary.range());
        let len = self.text.len_bytes();
        let taken = |at: usize| {
            self.views[self.current]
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
            let mut items = self.views[self.current].items().to_vec();
            items.push(Selection::new(at, at + needle.len()));
            let primary = items.len() - 1;
            self.views[self.current] = Selections::new(items, primary);
            self.history.seal();
        }
    }

    /// The text each selection covers, in order. A caret gives "".
    #[must_use]
    pub fn selected_text(&self) -> Vec<String> {
        self.views[self.current]
            .items()
            .iter()
            .map(|item| self.text.slice_to_string(item.range()))
            .collect()
    }

    // MARK: Editing

    /// Applies `transaction`, records it for undo, and moves the
    /// selections as `follow` says. Does nothing for a no-op, or to text
    /// that is not to be changed.
    fn commit(&mut self, transaction: Transaction, kind: EditKind, follow: Follow) {
        if self.read_only || transaction.is_noop() {
            return;
        }
        let before = self.views[self.current].clone();
        self.note(&transaction);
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
        self.carry_other_views(&transaction);
        self.history.record(
            Step {
                redo: transaction,
                undo,
            },
            &before,
            &after,
            kind,
        );
        self.views[self.current] = after;
    }

    /// Replaces every selection with the text `per_selection` gives it.
    fn replace_selections(
        &mut self,
        kind: EditKind,
        mut per_selection: impl FnMut(usize, &Selection) -> String,
    ) {
        let edits = self
            .selections()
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
        let text = plain_line_breaks(text);
        let text = text.as_ref();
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
        let text = plain_line_breaks(text);
        let text = text.as_ref();
        let lines: Vec<&str> = text.split('\n').collect();
        if self.views[self.current].len() > 1 && lines.len() == self.views[self.current].len() {
            self.replace_selections(EditKind::Other, |index, _| lines[index].to_owned());
        } else {
            self.replace_selections(EditKind::Other, |_, _| text.to_owned());
        }
    }

    /// Starts a new line at every cursor, indented like the line it left.
    pub fn newline(&mut self) {
        let indents: Vec<String> = self
            .selections()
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

    /// Return, in a language. A new line starts under the line it left,
    /// and one level further in when that line opened something: a
    /// bracket, or one of `after` (Python's `:`). Between a bracket and
    /// its partner, the partner goes down to a line of its own.
    ///
    /// `is_code` says whether the byte at an offset is code and not a
    /// comment or a string, where nothing opens anything.
    pub fn newline_in(&mut self, after: &[String], is_code: impl Fn(usize) -> bool) {
        let unit = match self.indent {
            IndentStyle::Tabs => "\t".to_owned(),
            IndentStyle::Spaces(width) => " ".repeat(width.max(1)),
        };
        // For each cursor: what it is replaced with, and how far into
        // that the caret ends up.
        let plans: Vec<(Range<usize>, String, usize)> = self
            .selections()
            .items()
            .iter()
            .map(|item| {
                let line_start = self.text.line_to_byte(self.text.byte_to_line(item.start()));
                let blank = self.leading_blank(line_start..item.start());
                let indent = self.text.slice_to_string(line_start..line_start + blank);
                let before = self.text.slice_to_string(line_start..item.start());
                let said = before.trim_end();
                let last = said.chars().last();
                let code =
                    last.is_some_and(|last| is_code(line_start + said.len() - last.len_utf8()));
                let bracket = last.filter(|last| matches!(last, '(' | '[' | '{'));
                let opens = code
                    && (bracket.is_some()
                        || after
                            .iter()
                            .any(|token| !token.is_empty() && said.ends_with(token.as_str())));
                if !opens {
                    let text = format!("\n{indent}");
                    let caret = text.len();
                    return (item.range(), text, caret);
                }
                let partner = bracket.map(|bracket| match bracket {
                    '(' => ')',
                    '[' => ']',
                    _ => '}',
                });
                let inner = format!("\n{indent}{unit}");
                let caret = inner.len();
                if partner.is_some() && self.text.char_at(item.end()) == partner {
                    (item.range(), format!("{inner}\n{indent}"), caret)
                } else {
                    (item.range(), inner, caret)
                }
            })
            .collect();

        // Where each caret is once all of them have been replaced.
        let mut order: Vec<usize> = (0..plans.len()).collect();
        order.sort_by_key(|&index| plans[index].0.start);
        let mut carets = vec![0; plans.len()];
        let mut shift = 0isize;
        for index in order {
            let (range, text, caret) = &plans[index];
            carets[index] = range.start.saturating_add_signed(shift) + caret;
            shift += text.len() as isize - range.len() as isize;
        }
        let mut next = 0;
        let after_edit = self.views[self.current].map(|_| {
            next += 1;
            Selection::caret(carets[next - 1])
        });
        let edits = plans
            .into_iter()
            .map(|(range, text, _)| Edit { range, text })
            .collect();
        if let Some(transaction) = Transaction::new(edits) {
            self.commit(transaction, EditKind::Other, Follow::Exactly(after_edit));
        }
    }

    /// Toggle Comment. Comments out every line a cursor or a selection
    /// is on, or, if every one of them is a comment already, brings them
    /// back. `line` is what starts a comment that runs to the end of the
    /// line; `block` is what opens and closes one, used a line at a time
    /// in a language that has only that. Blank lines among others are
    /// left alone. False if there is no way to comment, or nothing
    /// changed.
    pub fn toggle_comment(&mut self, line: Option<&str>, block: Option<(&str, &str)>) -> bool {
        let lines: Vec<(usize, String)> = self
            .selected_line_starts()
            .into_iter()
            .map(|start| {
                let range = self.line_text_range(self.text.byte_to_line(start));
                (start, self.text.slice_to_string(range))
            })
            .collect();
        let indent_of = |text: &str| text.len() - text.trim_start_matches([' ', '\t']).len();
        // The lines that count are the ones with something on them, or
        // all of them when none has.
        let all_blank = lines.iter().all(|(_, text)| text.trim().is_empty());
        let counted: Vec<&(usize, String)> = lines
            .iter()
            .filter(|(_, text)| all_blank || !text.trim().is_empty())
            .collect();

        let mut edits = Vec::new();
        match (line, block) {
            (None, None) => return false,
            (Some(sign), _) => {
                let commented = !all_blank
                    && counted
                        .iter()
                        .all(|(_, text)| text[indent_of(text)..].starts_with(sign));
                if commented {
                    for (start, text) in &counted {
                        let at = start + indent_of(text);
                        let rest = &text[indent_of(text) + sign.len()..];
                        let space = usize::from(rest.starts_with(' '));
                        edits.push(Edit {
                            range: at..at + sign.len() + space,
                            text: String::new(),
                        });
                    }
                } else {
                    // One column for all of them: the least indented's.
                    let column = counted
                        .iter()
                        .map(|(_, text)| indent_of(text))
                        .min()
                        .unwrap_or(0);
                    for (start, _) in &counted {
                        edits.push(Edit {
                            range: start + column..start + column,
                            text: format!("{sign} "),
                        });
                    }
                }
            }
            (None, Some((open, close))) => {
                let wrapped = |text: &str| {
                    let text = text.trim();
                    text.len() >= open.len() + close.len()
                        && text.starts_with(open)
                        && text.ends_with(close)
                };
                let commented = !all_blank && counted.iter().all(|(_, text)| wrapped(text));
                for (start, text) in &counted {
                    let (first, last) = (indent_of(text), text.trim_end().len());
                    if commented {
                        let inner = &text[first + open.len()..last - close.len()];
                        let lead = usize::from(inner.starts_with(' '));
                        let trail = usize::from(inner.len() > lead && inner.ends_with(' '));
                        edits.push(Edit {
                            range: start + first..start + first + open.len() + lead,
                            text: String::new(),
                        });
                        edits.push(Edit {
                            range: start + last - close.len() - trail..start + last,
                            text: String::new(),
                        });
                    } else {
                        edits.push(Edit {
                            range: start + first..start + first,
                            text: format!("{open} "),
                        });
                        edits.push(Edit {
                            range: start + last..start + last,
                            text: format!(" {close}"),
                        });
                    }
                }
            }
        }
        let Some(transaction) = Transaction::new(edits).filter(|found| !found.is_noop()) else {
            return false;
        };
        // A caret stays on its text. A selection keeps everything it
        // had, the new signs at its edges included.
        let after = self.views[self.current].map(|item| {
            if item.is_empty() {
                return Selection::caret(transaction.map(item.head, Bias::After));
            }
            let start = transaction.map(item.start(), Bias::Before);
            let end = transaction.map(item.end(), Bias::After);
            if item.head >= item.anchor {
                Selection::new(start, end)
            } else {
                Selection::new(end, start)
            }
        });
        self.commit(transaction, EditKind::Other, Follow::Exactly(after));
        true
    }

    /// Replaces `range` with `text` and leaves a single caret after it.
    /// For changes that come from outside the keyboard: an input method, a
    /// language server, a script.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let text = plain_line_breaks(text);
        let text = text.as_ref();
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
        let all_carets = self.views[self.current]
            .items()
            .iter()
            .all(Selection::is_empty);
        let ranges: Vec<Range<usize>> = self
            .selections()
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
            .collect();
        let kind = match deletion {
            Deletion::Backward if all_carets => EditKind::DeletingBackward,
            Deletion::Forward if all_carets => EditKind::DeletingForward,
            _ => EditKind::Other,
        };
        self.delete_ranges(ranges, kind);
    }

    /// Deletes from each caret to the place given for it in `places`,
    /// which has one byte offset for each cursor, in order. A cursor with
    /// a selection deletes the selection instead, and a caret already at
    /// its place deletes one character, backward or forward: what
    /// deleting to the start or end of a line does, with the caller
    /// saying where that is. For a row of a wrapped line, which only the
    /// shell can measure.
    pub fn delete_to(&mut self, places: &[usize], backward: bool) {
        let text = &self.text;
        let ranges: Vec<Range<usize>> = self
            .selections()
            .items()
            .iter()
            .zip(places)
            .map(|(item, &place)| {
                if !item.is_empty() {
                    return item.range();
                }
                let at = item.head;
                let place = text.floor_char_boundary(place.min(text.len_bytes()));
                if place != at {
                    place.min(at)..place.max(at)
                } else if backward {
                    prev_grapheme(text, at)..at
                } else {
                    at..next_grapheme(text, at)
                }
            })
            .collect();
        self.delete_ranges(ranges, EditKind::Other);
    }

    /// Deletes `ranges` as one change, leaving a caret where each was.
    fn delete_ranges(&mut self, ranges: Vec<Range<usize>>, kind: EditKind) {
        let mut ranges: Vec<Range<usize>> = ranges
            .into_iter()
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
        for item in self.views[self.current].items() {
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
        if self.views[self.current]
            .items()
            .iter()
            .all(Selection::is_empty)
        {
            let style = self.indent;
            let columns: Vec<usize> = self
                .selections()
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
            self.note(transaction);
            transaction.apply(&mut self.text);
            self.carry_other_views(transaction);
        }
        self.revision += 1;
        self.views[self.current] = self.clamped(selections);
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

/// `text` with each `\r\n` in it made a `\n`: how the text holds a line
/// break. A `\r` on its own is a character, as it is in a file.
fn plain_line_breaks(text: &str) -> Cow<'_, str> {
    if text.contains("\r\n") {
        Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(text)
    }
}
