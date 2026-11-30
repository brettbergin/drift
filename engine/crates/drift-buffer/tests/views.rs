//! Several views of one buffer, as in a split editor: each has its own
//! cursors, commands act on one of them, and an edit made through one
//! carries the others along so they stay on the same text.
//!
//! In the notation of `common`, a pair of strings is the same text with
//! view 0's cursors and with view 1's.

mod common;

use common::{buffer, show_view};
use drift_buffer::{Buffer, Deletion, Motion};

/// A buffer seen through two views: view 0's cursors as in `first`, view
/// 1's as in `second`. Commands act on view 0.
fn pair(first: &str, second: &str) -> Buffer {
    let mut pair = buffer(first);
    let other = buffer(second);
    assert_eq!(
        pair.text().to_string(),
        other.text().to_string(),
        "both views show the same text"
    );
    let view = pair.add_view(0).expect("view 0 exists");
    pair.set_current_view(view);
    pair.set_selections(other.selections().clone());
    pair.set_current_view(0);
    pair
}

fn both(buffer: &Buffer) -> (String, String) {
    (show_view(buffer, 0), show_view(buffer, 1))
}

/// What both views show after `action` runs through view 0.
fn after(first: &str, second: &str, action: impl FnOnce(&mut Buffer)) -> (String, String) {
    let mut buffer = pair(first, second);
    action(&mut buffer);
    both(&buffer)
}

fn strings(first: &str, second: &str) -> (String, String) {
    (first.to_owned(), second.to_owned())
}

// MARK: Having views

#[test]
fn a_buffer_starts_with_one_view() {
    let buffer = buffer("a|bc");
    assert_eq!(buffer.view_count(), 1);
    assert_eq!(buffer.current_view(), 0);
    assert_eq!(buffer.selections_of(0), Some(buffer.selections()));
    assert_eq!(buffer.selections_of(1), None);
}

#[test]
fn a_new_view_starts_at_the_cursors_it_was_split_from() {
    let mut buffer = buffer("a|b[cd|]");
    assert_eq!(buffer.add_view(0), Some(1));
    assert_eq!(buffer.view_count(), 2);
    assert_eq!(show_view(&buffer, 1), "a|b[cd|]");
    assert_eq!(
        buffer.current_view(),
        0,
        "adding a view does not switch to it"
    );
    assert_eq!(buffer.add_view(7), None, "there is no view 7 to copy");
    assert_eq!(buffer.view_count(), 2);
}

#[test]
fn each_view_moves_its_own_cursors() {
    let mut buffer = pair("|abc", "|abc");
    buffer.move_cursors(Motion::Right, false);
    assert_eq!(both(&buffer), strings("a|bc", "|abc"));

    assert!(buffer.set_current_view(1));
    assert_eq!(buffer.current_view(), 1);
    buffer.move_cursors(Motion::DocumentEnd, false);
    assert_eq!(both(&buffer), strings("a|bc", "abc|"));
    buffer.select_all();
    assert_eq!(both(&buffer), strings("a|bc", "[abc|]"));
    assert_eq!(
        buffer.selections(),
        buffer.selections_of(1).expect("view 1"),
        "selections() is the current view's"
    );
}

#[test]
fn there_is_no_switching_to_a_view_that_does_not_exist() {
    let mut buffer = pair("a|bc", "ab|c");
    assert!(!buffer.set_current_view(2));
    assert_eq!(buffer.current_view(), 0);
    buffer.insert("X");
    assert_eq!(both(&buffer), strings("aX|bc", "aXb|c"));
}

// MARK: Edits carry the other views

#[test]
fn typing_moves_a_cursor_that_is_after_it() {
    assert_eq!(
        after("a|bc", "abc|", |b| b.insert("X")),
        strings("aX|bc", "aXbc|")
    );
    assert_eq!(
        after("|abc", "ab|c", |b| b.insert("\u{1F600}")),
        strings("\u{1F600}|abc", "\u{1F600}ab|c")
    );
}

#[test]
fn typing_leaves_a_cursor_that_is_before_it() {
    assert_eq!(
        after("ab|c", "|abc", |b| b.insert("X")),
        strings("abX|c", "|abXc")
    );
}

#[test]
fn typing_at_another_views_caret_leaves_that_caret_in_front() {
    // Someone else's typing does not drag your caret along.
    assert_eq!(
        after("a|bc", "a|bc", |b| b.insert("X")),
        strings("aX|bc", "a|Xbc")
    );
    assert_eq!(
        after("a|bc", "a|bc", Buffer::newline),
        strings("a\n|bc", "a|\nbc")
    );
}

#[test]
fn deleting_pulls_back_a_cursor_that_is_after_it() {
    assert_eq!(
        after("abc|d", "abcd|", |b| b.delete(Deletion::Backward)),
        strings("ab|d", "abd|")
    );
}

#[test]
fn deleting_the_text_under_a_caret_leaves_it_where_the_text_was() {
    assert_eq!(
        after("a[bcd|]e", "abc|de", |b| b.delete(Deletion::Backward)),
        strings("a|e", "a|e")
    );
}

#[test]
fn a_selection_in_another_view_keeps_the_text_it_covered() {
    // Typed at its start, at its end, and inside it.
    assert_eq!(
        after("a|bcd", "a[bc|]d", |b| b.insert("X")),
        strings("aX|bcd", "aX[bc|]d")
    );
    assert_eq!(
        after("abc|d", "a[bc|]d", |b| b.insert("X")),
        strings("abcX|d", "a[bc|]Xd")
    );
    assert_eq!(
        after("ab|cd", "a[bc|]d", |b| b.insert("X")),
        strings("abX|cd", "a[bXc|]d")
    );
    // A selection made backwards stays backwards.
    assert_eq!(
        after("|abcd", "a[|bc]d", |b| b.insert("X")),
        strings("X|abcd", "Xa[|bc]d")
    );
}

#[test]
fn deleting_part_of_another_views_selection_shrinks_it() {
    assert_eq!(
        after("a[bc|]de", "ab[cd|]e", |b| b.delete(Deletion::Backward)),
        strings("a|de", "a[d|]e")
    );
    assert_eq!(
        after("[abcd|]", "a[bc|]d", |b| b.delete(Deletion::Backward)),
        strings("|", "|")
    );
}

#[test]
fn every_cursor_of_another_view_is_carried() {
    assert_eq!(
        after("|abc", "a|b|c", |b| b.insert("XX")),
        strings("XX|abc", "XXa|b|c")
    );
    // Many cursors typing, one watching from the end.
    assert_eq!(
        after("|a|b", "ab|", |b| b.insert("-")),
        strings("-|a-|b", "-a-b|")
    );
}

#[test]
fn cursors_brought_together_by_a_deletion_become_one() {
    let mut buffer = pair("ab[cd|]e", "abc|d|e|");
    buffer.delete(Deletion::Backward);
    assert_eq!(both(&buffer), strings("ab|e", "ab|e|"));
    assert_eq!(buffer.selections_of(1).expect("view 1").len(), 2);
}

#[test]
fn indenting_leaves_another_views_caret_at_the_start_of_its_line() {
    assert_eq!(
        after("[a\nb|]", "a\n|b", Buffer::indent),
        strings("    [a\n    b|]", "    a\n|    b")
    );
}

#[test]
fn a_replacement_from_outside_the_keyboard_carries_the_other_view() {
    assert_eq!(
        after("ab|c", "abc|", |b| b.replace(0..1, "XY")),
        strings("XY|bc", "XYbc|")
    );
}

// MARK: Undo

#[test]
fn undo_through_one_view_restores_the_text_for_all() {
    let mut buffer = pair("ab|c", "abc|");
    buffer.insert("X");
    assert_eq!(both(&buffer), strings("abX|c", "abXc|"));

    // Undone from the other view: it is shown where the change was, and
    // the view that made the change is carried back.
    buffer.set_current_view(1);
    assert!(buffer.undo());
    assert_eq!(buffer.text().to_string(), "abc");
    assert_eq!(both(&buffer), strings("ab|c", "ab|c"));

    assert!(buffer.redo());
    assert_eq!(buffer.text().to_string(), "abXc");
    assert_eq!(show_view(&buffer, 1), "abX|c");
}

#[test]
fn switching_views_ends_a_run_of_typing() {
    let mut buffer = pair("|", "|");
    buffer.insert("a");
    buffer.insert("b");
    buffer.set_current_view(1);
    buffer.insert("c");
    assert_eq!(buffer.text().to_string(), "cab");

    assert!(buffer.undo());
    assert_eq!(
        buffer.text().to_string(),
        "ab",
        "what the other view typed is its own step"
    );
    assert!(buffer.undo());
    assert_eq!(buffer.text().to_string(), "");
}

#[test]
fn naming_the_view_already_in_use_does_not_end_a_run_of_typing() {
    let mut buffer = pair("|", "|");
    buffer.insert("a");
    assert!(buffer.set_current_view(0));
    buffer.insert("b");
    assert!(buffer.undo());
    assert_eq!(buffer.text().to_string(), "");
}

// MARK: Removing views

/// Three views with their carets after a, b, and c.
fn three() -> Buffer {
    let mut buffer = pair("a|bc", "ab|c");
    let third = buffer.add_view(0).expect("view 0 exists");
    buffer.set_current_view(third);
    buffer.move_cursors(Motion::DocumentEnd, false);
    buffer.set_current_view(0);
    assert_eq!(show_view(&buffer, 2), "abc|");
    buffer
}

#[test]
fn removing_a_view_moves_the_later_ones_down() {
    let mut buffer = three();
    assert!(buffer.remove_view(1));
    assert_eq!(buffer.view_count(), 2);
    assert_eq!(both(&buffer), strings("a|bc", "abc|"));
    assert_eq!(buffer.selections_of(2), None);
}

#[test]
fn the_view_in_use_stays_in_use_when_an_earlier_one_is_removed() {
    let mut buffer = three();
    buffer.set_current_view(2);
    assert!(buffer.remove_view(0));
    assert_eq!(buffer.current_view(), 1);
    buffer.insert("!");
    assert_eq!(both(&buffer), strings("ab|c!", "abc!|"));
}

#[test]
fn removing_the_view_in_use_falls_back_to_the_one_before_it() {
    let mut buffer = three();
    buffer.set_current_view(2);
    assert!(buffer.remove_view(2));
    assert_eq!(buffer.current_view(), 1);

    buffer.set_current_view(0);
    assert!(buffer.remove_view(0));
    assert_eq!(buffer.current_view(), 0);
    assert_eq!(buffer.view_count(), 1);
    assert_eq!(show_view(&buffer, 0), "ab|c");
}

#[test]
fn the_last_view_cannot_be_removed() {
    let mut buffer = buffer("a|bc");
    assert!(!buffer.remove_view(0));
    assert_eq!(buffer.view_count(), 1);
    let mut buffer = pair("a|bc", "ab|c");
    assert!(!buffer.remove_view(2), "there is no view 2");
    assert_eq!(buffer.view_count(), 2);
}

#[test]
fn a_removed_view_no_longer_takes_part() {
    let mut buffer = pair("a|bc", "ab|c");
    assert!(buffer.remove_view(1));
    buffer.insert("X");
    assert_eq!(show_view(&buffer, 0), "aX|bc");
    assert_eq!(buffer.selections_of(1), None);
}
