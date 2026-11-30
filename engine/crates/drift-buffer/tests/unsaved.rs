//! Text that was never saved. A buffer made from text counts that text as
//! saved, which is right for a file just read. A document brought back
//! from a session without ever having had a file is different: its text
//! is not on disk anywhere, and there is no change to undo to get rid of
//! it.

use drift_buffer::Buffer;

fn text(buffer: &Buffer) -> String {
    let rope = buffer.text();
    rope.slice_to_string(0..rope.len_bytes())
}

#[test]
fn text_a_buffer_is_made_from_counts_as_saved() {
    assert!(!Buffer::from_text("draft\n").is_dirty());
}

#[test]
fn a_buffer_marked_unsaved_is_dirty_with_nothing_to_undo() {
    let mut buffer = Buffer::from_text("draft\n");
    buffer.mark_unsaved();
    assert!(buffer.is_dirty());
    assert!(!buffer.undo(), "there is no change to take back");
    assert_eq!(text(&buffer), "draft\n");
    assert!(buffer.is_dirty());
}

#[test]
fn marking_unsaved_changes_no_text() {
    let mut buffer = Buffer::from_text("draft\n");
    let revision = buffer.revision();
    buffer.mark_unsaved();
    assert_eq!(buffer.revision(), revision);
    assert_eq!(text(&buffer), "draft\n");
}

#[test]
fn it_stays_dirty_wherever_undo_goes() {
    let mut buffer = Buffer::from_text("draft\n");
    buffer.mark_unsaved();
    buffer.insert("x");
    assert!(buffer.is_dirty());
    assert!(buffer.undo());
    assert_eq!(text(&buffer), "draft\n");
    assert!(
        buffer.is_dirty(),
        "back at the text it started with, which was never saved"
    );
    assert!(buffer.redo());
    assert!(buffer.is_dirty());
}

#[test]
fn saving_makes_it_clean_and_from_then_on_dirty_means_what_it_always_did() {
    let mut buffer = Buffer::from_text("draft\n");
    buffer.mark_unsaved();
    buffer.insert("x");
    buffer.mark_saved();
    assert!(!buffer.is_dirty());
    buffer.insert("y");
    assert!(buffer.is_dirty());
    assert!(buffer.undo());
    assert!(!buffer.is_dirty(), "back at the saved text");
    assert!(buffer.undo());
    assert!(buffer.is_dirty(), "before the saved text");
}
