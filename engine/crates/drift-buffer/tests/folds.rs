//! Folds: lines a view has put away under the line before them.
//!
//! A fold belongs to a view, so two panes on one document fold it
//! separately. It follows its text through every edit, whichever view
//! makes it, and through undo. Cursors move over what is folded as if
//! it were not there: down from the line a fold starts on is the line
//! after the fold.
//!
//! A fold is written here as (the line that stays in view, the last
//! line that goes), counting lines from 0; the cursors are in the
//! notation of `common`.

mod common;

use common::{buffer, show};
use drift_buffer::{Buffer, Motion};

/// Lines: 0 `a`, 1 `  b`, 2 `  c`, 3 `d`, 4 `  e`, 5 `f`.
const TEXT: &str = "a\n  b\n  c\nd\n  e\nf\n";

/// The start of `line`, in bytes.
fn start_of(buffer: &Buffer, line: usize) -> usize {
    buffer.text().line_to_byte(line)
}

/// The end of `line`, in bytes, before its line ending.
fn end_of(buffer: &Buffer, line: usize) -> usize {
    buffer.text().line_range(line).end
}

/// A buffer holding `TEXT` with a caret at `caret`, and lines 1 and 2
/// folded under line 0.
fn folded(caret: usize) -> Buffer {
    let mut buffer = buffer(TEXT);
    buffer.set_cursor(caret, false);
    assert!(buffer.fold(0, 2));
    buffer
}

// MARK: Having folds

#[test]
fn a_fold_puts_lines_away_under_the_line_before_them() {
    let mut buffer = buffer(TEXT);
    assert!(buffer.folds_of(0).is_empty());
    assert!(buffer.hidden_lines_of(0).is_empty());
    assert!(buffer.fold(0, 2));
    assert_eq!(buffer.folds_of(0), vec![(0, 2)]);
    assert_eq!(buffer.hidden_lines_of(0), vec![(1, 2)]);
}

#[test]
fn a_fold_of_no_lines_is_not_one() {
    let mut buffer = buffer(TEXT);
    assert!(!buffer.fold(1, 1));
    assert!(!buffer.fold(3, 2));
    assert!(!buffer.fold(0, 99), "nor one that ends past the text");
    assert!(buffer.folds_of(0).is_empty());
}

#[test]
fn folding_the_same_lines_twice_is_one_fold() {
    let mut buffer = buffer(TEXT);
    assert!(buffer.fold(0, 2));
    assert!(buffer.fold(0, 2));
    assert_eq!(buffer.folds_of(0), vec![(0, 2)]);
}

#[test]
fn folds_are_kept_in_the_order_of_the_text_and_hide_a_line_once() {
    let mut buffer = buffer("a\n  b\n    c\n  d\ne\n  f\n");
    assert!(buffer.fold(4, 5));
    assert!(buffer.fold(1, 2));
    assert!(buffer.fold(0, 3));
    assert_eq!(buffer.folds_of(0), vec![(0, 3), (1, 2), (4, 5)]);
    assert_eq!(buffer.hidden_lines_of(0), vec![(1, 3), (5, 5)]);
}

#[test]
fn lines_hidden_next_to_each_other_are_one_stretch() {
    // Line 1 goes under line 0, and lines 2 and 3 under line 1.
    let mut buffer = buffer("a\n  b\n    c\n    d\ne\n");
    assert!(buffer.fold(0, 1));
    assert!(buffer.fold(1, 3));
    assert_eq!(buffer.hidden_lines_of(0), vec![(1, 3)]);
}

#[test]
fn unfolding_a_line_shows_what_was_folded_under_it_and_leaves_folds_inside() {
    let mut buffer = buffer("a\n  b\n    c\n  d\ne\n");
    buffer.fold(1, 2);
    buffer.fold(0, 3);
    assert!(buffer.unfold(0));
    assert_eq!(buffer.folds_of(0), vec![(1, 2)]);
    assert!(!buffer.unfold(0), "there is nothing folded under it now");
    assert!(!buffer.unfold(2), "nor was there ever under this one");
}

#[test]
fn unfolding_around_a_line_shows_it_however_deep_it_was() {
    let mut buffer = buffer("a\n  b\n    c\n  d\ne\n");
    buffer.fold(1, 2);
    buffer.fold(0, 3);
    assert!(buffer.unfold_around(3), "only the outer fold hides line 3");
    assert_eq!(buffer.folds_of(0), vec![(1, 2)]);
    buffer.fold(0, 3);
    assert!(buffer.unfold_around(2), "both hide line 2");
    assert!(buffer.folds_of(0).is_empty());
    assert!(!buffer.unfold_around(2));
}

#[test]
fn everything_can_be_unfolded_at_once() {
    let mut buffer = buffer(TEXT);
    buffer.fold(0, 2);
    buffer.fold(3, 4);
    buffer.unfold_all();
    assert!(buffer.folds_of(0).is_empty());
}

// MARK: Through edits

#[test]
fn text_added_above_a_fold_moves_it_down() {
    let mut buffer = folded(0);
    buffer.insert("x\ny\n");
    assert_eq!(buffer.folds_of(0), vec![(2, 4)]);
}

#[test]
fn text_typed_at_the_end_of_the_line_a_fold_starts_on_stays_in_view() {
    let mut buffer = folded(1);
    buffer.insert("!");
    assert_eq!(buffer.text().to_string(), "a!\n  b\n  c\nd\n  e\nf\n");
    assert_eq!(buffer.folds_of(0), vec![(0, 2)]);
}

#[test]
fn a_line_started_at_the_end_of_the_line_a_fold_starts_on_is_under_it() {
    // The new line is the first of the folded ones: whoever is typing
    // there is now inside the fold, which is for them to open.
    let mut buffer = folded(1);
    buffer.insert("\n  new");
    assert_eq!(buffer.folds_of(0), vec![(0, 3)]);
}

#[test]
fn a_line_added_at_the_end_of_what_is_folded_is_folded_too() {
    let mut buffer = folded(0);
    let other = buffer.add_view(0).expect("view 0 exists");
    buffer.set_current_view(other);
    buffer.unfold_all();
    buffer.set_cursor(end_of(&buffer, 2), false);
    buffer.insert("\n  more");
    assert_eq!(buffer.folds_of(0), vec![(0, 3)]);
    // And what is typed at the start of the line after is not.
    buffer.set_cursor(start_of(&buffer, 4), false);
    buffer.insert("x");
    assert_eq!(buffer.folds_of(0), vec![(0, 3)]);
    assert_eq!(buffer.hidden_lines_of(0), vec![(1, 3)]);
}

#[test]
fn lines_deleted_from_a_fold_make_it_smaller_and_with_none_left_it_is_gone() {
    let mut buffer = folded(0);
    // Line 2 and its line ending.
    let (from, to) = (start_of(&buffer, 2), start_of(&buffer, 3));
    buffer.replace(from..to, "");
    assert_eq!(buffer.folds_of(0), vec![(0, 1)]);
    // Line 1, from the end of the line the fold starts on.
    let (from, to) = (end_of(&buffer, 0), end_of(&buffer, 1));
    buffer.replace(from..to, "");
    assert_eq!(buffer.text().to_string(), "a\nd\n  e\nf\n");
    assert!(buffer.folds_of(0).is_empty());
}

#[test]
fn joining_the_first_folded_line_to_the_line_before_it_shows_it() {
    let mut buffer = folded(0);
    let end = end_of(&buffer, 0);
    buffer.replace(end..end + 1, "");
    assert_eq!(buffer.text().to_string(), "a  b\n  c\nd\n  e\nf\n");
    assert_eq!(buffer.folds_of(0), vec![(0, 1)]);
}

#[test]
fn deleting_everything_leaves_no_folds() {
    let mut buffer = folded(0);
    buffer.fold(3, 4);
    buffer.select_all();
    buffer.insert("");
    assert!(buffer.folds_of(0).is_empty());
}

#[test]
fn undo_takes_a_fold_back_with_its_text() {
    let mut buffer = folded(0);
    buffer.insert("x\ny\n");
    assert_eq!(buffer.folds_of(0), vec![(2, 4)]);
    assert!(buffer.undo());
    assert_eq!(buffer.text().to_string(), TEXT);
    assert_eq!(buffer.folds_of(0), vec![(0, 2)]);
    assert!(buffer.redo());
    assert_eq!(buffer.folds_of(0), vec![(2, 4)]);
}

// MARK: By view

#[test]
fn each_view_has_its_own_folds() {
    let mut buffer = folded(0);
    let other = buffer.add_view(0).expect("view 0 exists");
    assert_eq!(
        buffer.folds_of(other),
        vec![(0, 2)],
        "a new view starts with the folds of the one it was split from"
    );
    buffer.set_current_view(other);
    buffer.unfold_all();
    buffer.fold(3, 4);
    assert_eq!(buffer.folds_of(0), vec![(0, 2)]);
    assert_eq!(buffer.folds_of(other), vec![(3, 4)]);
    // An edit through one view moves both views' folds.
    buffer.set_cursor(0, false);
    buffer.insert("x\n");
    assert_eq!(buffer.folds_of(0), vec![(1, 3)]);
    assert_eq!(buffer.folds_of(other), vec![(4, 5)]);
}

#[test]
fn a_view_that_is_removed_takes_its_folds_with_it() {
    let mut buffer = folded(0);
    let other = buffer.add_view(0).expect("view 0 exists");
    buffer.set_current_view(other);
    buffer.unfold_all();
    buffer.fold(3, 4);
    assert!(buffer.remove_view(0));
    assert_eq!(buffer.view_count(), 1);
    assert_eq!(buffer.folds_of(0), vec![(3, 4)]);
    assert!(buffer.folds_of(1).is_empty(), "there is no view 1 now");
}

// MARK: Moving over what is folded

#[test]
fn down_from_the_line_a_fold_starts_on_is_the_line_after_the_fold() {
    let mut buffer = folded(1);
    buffer.move_cursors(Motion::Down, false);
    assert_eq!(show(&buffer), "a\n  b\n  c\nd|\n  e\nf\n");
    buffer.move_cursors(Motion::Up, false);
    assert_eq!(show(&buffer), "a|\n  b\n  c\nd\n  e\nf\n");
}

#[test]
fn a_page_counts_only_the_lines_in_view() {
    let mut buffer = folded(0);
    buffer.move_cursors(Motion::PageDown(2), false);
    assert_eq!(show(&buffer), "a\n  b\n  c\nd\n|  e\nf\n");
    buffer.move_cursors(Motion::PageUp(2), false);
    assert_eq!(show(&buffer), "|a\n  b\n  c\nd\n  e\nf\n");
}

#[test]
fn right_from_the_end_of_the_line_a_fold_starts_on_is_the_line_after_the_fold() {
    let mut buffer = folded(1);
    buffer.move_cursors(Motion::Right, false);
    assert_eq!(show(&buffer), "a\n  b\n  c\n|d\n  e\nf\n");
    buffer.move_cursors(Motion::Left, false);
    assert_eq!(show(&buffer), "a|\n  b\n  c\nd\n  e\nf\n");
}

#[test]
fn a_word_at_a_time_goes_over_a_fold_too() {
    let mut buffer = folded(1);
    buffer.move_cursors(Motion::WordRight, false);
    assert_eq!(show(&buffer), "a\n  b\n  c\n|d\n  e\nf\n");
    buffer.move_cursors(Motion::WordLeft, false);
    assert_eq!(show(&buffer), "a|\n  b\n  c\nd\n  e\nf\n");
}

#[test]
fn selecting_down_over_a_fold_selects_what_is_folded() {
    let mut buffer = folded(0);
    buffer.move_cursors(Motion::Down, true);
    assert_eq!(show(&buffer), "[a\n  b\n  c\n|]d\n  e\nf\n");
}

#[test]
fn when_the_last_lines_are_folded_nothing_moves_into_them() {
    let mut buffer = buffer("a\nb\n  c\n  d");
    buffer.fold(1, 3);
    buffer.set_cursor(2, false);
    buffer.move_cursors(Motion::Down, false);
    assert_eq!(
        show(&buffer),
        "a\nb|\n  c\n  d",
        "down stops at the end of the line"
    );
    buffer.move_cursors(Motion::Right, false);
    assert_eq!(show(&buffer), "a\nb|\n  c\n  d");
    buffer.set_cursor(0, false);
    buffer.move_cursors(Motion::DocumentEnd, false);
    assert_eq!(
        show(&buffer),
        "a\nb|\n  c\n  d",
        "the end of what is in view"
    );
    buffer.set_cursor(0, false);
    buffer.move_cursors(Motion::PageDown(50), false);
    assert_eq!(show(&buffer), "a\nb|\n  c\n  d");
}

#[test]
fn a_cursor_added_below_goes_on_the_next_line_in_view() {
    let mut buffer = folded(0);
    buffer.add_cursor_vertically(1);
    assert_eq!(show(&buffer), "|a\n  b\n  c\n|d\n  e\nf\n");
    buffer.add_cursor_vertically(1);
    assert_eq!(show(&buffer), "|a\n  b\n  c\n|d\n|  e\nf\n");
    // And above, from the line after a fold, on the line it starts on.
    let mut buffer = folded(0);
    buffer.set_cursor(start_of(&buffer, 3), false);
    buffer.add_cursor_vertically(-1);
    assert_eq!(show(&buffer), "|a\n  b\n  c\n|d\n  e\nf\n");
}

#[test]
fn a_cursor_that_lands_inside_a_fold_opens_it() {
    let mut buffer = buffer("a\n  b\n    c\n  d\ne\n  f\n");
    buffer.fold(1, 2);
    buffer.fold(0, 3);
    buffer.fold(4, 5);
    assert!(!buffer.reveal_cursors(0), "a cursor in view opens nothing");
    // Put there by something other than moving: a find, a click.
    buffer.set_cursor(start_of(&buffer, 2), false);
    assert!(buffer.reveal_cursors(0));
    assert_eq!(
        buffer.folds_of(0),
        vec![(4, 5)],
        "every fold that hid it, and no other"
    );
    assert!(!buffer.reveal_cursors(0));
    assert!(!buffer.reveal_cursors(7), "nor in a view that is not there");
}

#[test]
fn a_selection_that_starts_or_ends_inside_a_fold_opens_it() {
    let mut buffer = folded(0);
    let (from, to) = (start_of(&buffer, 2), start_of(&buffer, 4));
    buffer.set_cursor(from, false);
    buffer.set_cursor(to, true);
    assert!(buffer.reveal_cursors(0));
    assert!(buffer.folds_of(0).is_empty());
}

#[test]
fn cursors_inside_what_is_folded_can_be_moved_to_the_line_it_is_under() {
    let mut buffer = buffer("ab\n  b|\n  [c|]\nd|\n");
    buffer.fold(0, 2);
    buffer.cursors_out_of_hidden();
    assert_eq!(show(&buffer), "ab|\n  b\n  c\nd|\n");
    assert_eq!(buffer.folds_of(0), vec![(0, 2)]);
}

#[test]
fn with_nothing_folded_cursors_move_as_they_always_did() {
    let mut buffer = buffer(TEXT);
    buffer.set_cursor(1, false);
    buffer.move_cursors(Motion::Down, false);
    assert_eq!(show(&buffer), "a\n | b\n  c\nd\n  e\nf\n");
    buffer.move_cursors(Motion::Right, false);
    assert_eq!(show(&buffer), "a\n  |b\n  c\nd\n  e\nf\n");
}
