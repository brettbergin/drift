//! Stretches of text that something outside the buffer is keeping
//! track of (a language server's complaints, the meanings it gave to
//! names), and several changes made at once from outside (a rename, a
//! reformat).
//!
//! A tracked stretch stays on its text: what is typed before it moves
//! it, what is typed in it widens it, and what is typed against either
//! end of it is not part of it. There is always one stretch for each
//! one that was given, in the order they were given, so that whoever
//! gave them can keep what each one means beside them; a stretch whose
//! text is all gone is empty, and still there.

// A list of one stretch is meant as that, and not as the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

mod common;

use common::{buffer, show};
use drift_buffer::Buffer;

/// `text` with `word` tracked in layer 0, and a caret at `caret`.
fn tracking(text: &str, word: &str, caret: usize) -> Buffer {
    let mut buffer = Buffer::from_text(text);
    let at = text.find(word).expect("the word is in the text");
    buffer.set_tracked(0, vec![at..at + word.len()]);
    buffer.set_cursor(caret, false);
    buffer
}

fn tracked_text(buffer: &Buffer) -> Vec<String> {
    buffer
        .tracked(0)
        .iter()
        .map(|range| buffer.text().slice_to_string(range.clone()))
        .collect()
}

// MARK: Staying on the text

#[test]
fn what_is_tracked_is_given_back_as_it_was_given() {
    let mut buffer = Buffer::from_text("one two three");
    assert!(buffer.tracked(0).is_empty());
    buffer.set_tracked(0, vec![4..7, 8..13]);
    assert_eq!(buffer.tracked(0), [4..7, 8..13]);
    assert_eq!(tracked_text(&buffer), ["two", "three"]);
}

#[test]
fn typing_before_a_stretch_moves_it() {
    let mut buffer = tracking("one two three", "two", 0);
    buffer.insert("zero ");
    assert_eq!(tracked_text(&buffer), ["two"]);
    assert_eq!(buffer.tracked(0), [9..12]);
}

#[test]
fn typing_after_a_stretch_leaves_it() {
    let mut buffer = tracking("one two three", "two", 13);
    buffer.insert("!");
    assert_eq!(buffer.tracked(0), [4..7]);
}

#[test]
fn typing_inside_a_stretch_widens_it() {
    let mut buffer = tracking("one two three", "two", 5);
    buffer.insert("XX");
    assert_eq!(tracked_text(&buffer), ["tXXwo"]);
}

#[test]
fn typing_against_either_end_of_a_stretch_is_not_part_of_it() {
    let mut buffer = tracking("one two three", "two", 4);
    buffer.insert("a");
    assert_eq!(tracked_text(&buffer), ["two"], "at its start");
    let mut buffer = tracking("one two three", "two", 7);
    buffer.insert("s");
    assert_eq!(tracked_text(&buffer), ["two"], "at its end");
}

#[test]
fn deleting_part_of_a_stretch_narrows_it_and_all_of_it_empties_it() {
    // "w" goes.
    let mut buffer = tracking("one two three", "two", 5);
    buffer.replace(5..6, "");
    assert_eq!(tracked_text(&buffer), ["to"]);
    // From inside "one" to inside "three".
    let mut buffer = tracking("one two three", "two", 0);
    buffer.replace(2..10, "");
    assert_eq!(buffer.text().to_string(), "onree");
    assert_eq!(buffer.tracked(0), [2..2], "empty, and still there");
    // And what is put where it was is not it come back.
    buffer.replace(2..2, "two");
    assert!(buffer.tracked(0)[0].is_empty());
}

#[test]
fn undo_and_redo_carry_a_stretch_as_typing_does() {
    let mut buffer = tracking("one two three", "two", 0);
    buffer.insert("zero ");
    assert!(buffer.undo());
    assert_eq!(tracked_text(&buffer), ["two"]);
    assert_eq!(buffer.tracked(0), [4..7]);
    assert!(buffer.redo());
    assert_eq!(tracked_text(&buffer), ["two"]);
    assert_eq!(buffer.tracked(0), [9..12]);
}

#[test]
fn what_another_view_types_carries_a_stretch_too() {
    let mut buffer = tracking("one two three", "two", 0);
    let second = buffer.add_view(0).expect("a second view");
    buffer.set_current_view(second);
    buffer.set_cursor(0, false);
    buffer.insert(">> ");
    assert_eq!(tracked_text(&buffer), ["two"]);
}

#[test]
fn each_layer_is_tracked_apart_and_set_again_whole() {
    let mut buffer = Buffer::from_text("one two three");
    buffer.set_tracked(0, vec![0..3]);
    buffer.set_tracked(1, vec![4..7, 8..13]);
    buffer.set_cursor(0, false);
    buffer.insert("_");
    assert_eq!(buffer.tracked(0), [1..4]);
    assert_eq!(buffer.tracked(1), [5..8, 9..14]);
    buffer.set_tracked(1, vec![0..1]);
    assert_eq!(buffer.tracked(1), [0..1]);
    assert_eq!(buffer.tracked(0), [1..4], "the other layer is as it was");
    buffer.set_tracked(0, Vec::new());
    assert!(buffer.tracked(0).is_empty());
}

#[test]
fn a_stretch_given_past_the_end_or_backwards_is_made_to_fit() {
    let mut buffer = Buffer::from_text("one two");
    #[allow(clippy::reversed_empty_ranges)]
    buffer.set_tracked(0, vec![4..99, 6..2]);
    assert_eq!(buffer.tracked(0), [4..7, 6..6]);
}

// MARK: Several changes at once

#[test]
fn several_changes_are_made_where_each_was_in_the_text_before_any() {
    let mut buffer = buffer("|let total = count + count;");
    assert!(buffer.apply_edits(vec![
        (4..9, "sum".to_owned()),
        (12..17, "n".to_owned()),
        (20..25, "n".to_owned()),
    ]));
    assert_eq!(show(&buffer), "|let sum = n + n;");
}

#[test]
fn they_need_not_be_given_in_order() {
    let mut buffer = buffer("|abc");
    assert!(buffer.apply_edits(vec![(2..3, "C".to_owned()), (0..1, "A".to_owned()),]));
    assert_eq!(show(&buffer), "|AbC");
}

#[test]
fn they_are_one_step_to_undo() {
    let mut buffer = buffer("let total = count + count;|");
    buffer.apply_edits(vec![(12..17, "n".to_owned()), (20..25, "n".to_owned())]);
    assert!(buffer.undo());
    assert_eq!(show(&buffer), "let total = count + count;|");
    assert!(!buffer.undo(), "and there was only the one");
}

#[test]
fn a_cursor_stays_on_its_text_through_them() {
    // The caret is before `count`; a selection holds the first `total`.
    let mut buffer = buffer("let [total|] = total + |count;");
    assert!(buffer.apply_edits(vec![(0..3, "const".to_owned())]));
    assert_eq!(show(&buffer), "const [total|] = total + |count;");
}

#[test]
fn changes_that_run_into_each_other_are_not_made() {
    let mut buffer = buffer("|abcdef");
    assert!(!buffer.apply_edits(vec![(1..4, "X".to_owned()), (3..5, "Y".to_owned()),]));
    assert_eq!(show(&buffer), "|abcdef");
    assert!(!buffer.is_dirty());
}

#[test]
fn changes_that_change_nothing_are_not_a_change() {
    let mut buffer = buffer("|abc");
    assert!(!buffer.apply_edits(Vec::new()));
    assert!(!buffer.apply_edits(vec![(1..1, String::new())]));
    assert!(!buffer.is_dirty());
    assert!(!buffer.undo());
}
