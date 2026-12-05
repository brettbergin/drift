//! Text that is not to be changed: every edit does nothing, cursors
//! still move, and it can be changed again once it is said that it may.

use drift_buffer::{Buffer, Deletion, Motion};

#[test]
fn nothing_changes_text_that_is_read_only() {
    let mut buffer = Buffer::from_text("one\ntwo\n");
    buffer.set_read_only(true);
    assert!(buffer.is_read_only());
    buffer.insert("x");
    buffer.paste("a\nb");
    buffer.newline();
    buffer.delete(Deletion::Forward);
    buffer.replace(0..3, "three");
    buffer.indent();
    assert!(!buffer.apply_edits(vec![(0..1, "O".to_owned())]));
    assert!(!buffer.undo());
    assert_eq!(buffer.text().to_string(), "one\ntwo\n");
    assert_eq!(buffer.revision(), 0);
    assert!(!buffer.is_dirty());
}

#[test]
fn cursors_move_in_text_that_is_read_only() {
    let mut buffer = Buffer::from_text("one\ntwo\n");
    buffer.set_read_only(true);
    buffer.move_cursors(Motion::Down, false);
    assert_eq!(buffer.selections().primary().head, 4);
}

#[test]
fn text_can_be_changed_again_once_it_is_no_longer_read_only() {
    let mut buffer = Buffer::from_text("one\n");
    buffer.set_read_only(true);
    buffer.insert("x");
    buffer.set_read_only(false);
    assert!(!buffer.is_read_only());
    buffer.insert("x");
    assert_eq!(buffer.text().to_string(), "xone\n");
}
