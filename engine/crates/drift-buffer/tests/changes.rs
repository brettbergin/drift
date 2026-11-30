//! What changed. A syntax tree is kept up to date by being told, for
//! each edit, where it started, where the old text ended, and where the
//! new text ends, in bytes and in rows and columns. A buffer keeps that
//! list for whoever takes it.
//!
//! Each change is said in terms of the text as the change before it left
//! it, so that they can be replayed one after another.

use drift_buffer::{Buffer, Changes, Deletion, Point, TextChange};

/// Something done to a buffer.
type Step = Box<dyn Fn(&mut Buffer)>;

/// The changes since the last look, which must not have been lost.
fn taken(buffer: &mut Buffer) -> Vec<TextChange> {
    match buffer.take_changes() {
        Changes::Exact(changes) => changes,
        Changes::Lost => panic!("the changes were lost"),
    }
}

fn point(row: usize, column: usize) -> Point {
    Point { row, column }
}

/// Where byte `offset` of `text` is, as a row and a column in bytes.
fn point_in(text: &str, offset: usize) -> Point {
    let before = &text[..offset];
    let row = before.matches('\n').count();
    let column = before.len() - before.rfind('\n').map_or(0, |at| at + 1);
    Point { row, column }
}

fn text(buffer: &Buffer) -> String {
    let rope = buffer.text();
    rope.slice_to_string(0..rope.len_bytes())
}

#[test]
fn a_new_buffer_has_no_changes() {
    let mut buffer = Buffer::from_text("one\ntwo\n");
    assert_eq!(taken(&mut buffer), vec![]);
}

#[test]
fn typing_is_one_change_where_the_caret_was() {
    let mut buffer = Buffer::from_text("one\ntwo\n");
    buffer.set_cursor(5, false);
    buffer.insert("XY");
    assert_eq!(
        taken(&mut buffer),
        vec![TextChange {
            start: 5,
            old_end: 5,
            new_end: 7,
            start_point: point(1, 1),
            old_end_point: point(1, 1),
            new_end_point: point(1, 3),
        }]
    );
}

#[test]
fn taking_the_changes_empties_the_list() {
    let mut buffer = Buffer::from_text("one");
    buffer.insert("x");
    assert_eq!(taken(&mut buffer).len(), 1);
    assert_eq!(taken(&mut buffer), vec![]);
    buffer.insert("y");
    assert_eq!(taken(&mut buffer).len(), 1);
}

#[test]
fn a_deletion_ends_where_it_started() {
    let mut buffer = Buffer::from_text("one\ntwo\n");
    buffer.set_cursor(4, false);
    buffer.delete(Deletion::Backward);
    assert_eq!(text(&buffer), "onetwo\n");
    assert_eq!(
        taken(&mut buffer),
        vec![TextChange {
            start: 3,
            old_end: 4,
            new_end: 3,
            start_point: point(0, 3),
            old_end_point: point(1, 0),
            new_end_point: point(0, 3),
        }]
    );
}

#[test]
fn text_with_line_breaks_ends_on_a_later_row() {
    let mut buffer = Buffer::from_text("ab");
    buffer.set_cursor(1, false);
    buffer.insert("1\n22\n333");
    assert_eq!(text(&buffer), "a1\n22\n333b");
    assert_eq!(
        taken(&mut buffer),
        vec![TextChange {
            start: 1,
            old_end: 1,
            new_end: 9,
            start_point: point(0, 1),
            old_end_point: point(0, 1),
            new_end_point: point(2, 3),
        }]
    );
}

#[test]
fn columns_are_bytes_not_characters() {
    // "é" is two bytes.
    let mut buffer = Buffer::from_text("é\néé");
    buffer.set_cursor("é\néé".len(), false);
    buffer.insert("é");
    let changes = taken(&mut buffer);
    assert_eq!(changes[0].start_point, point(1, 4));
    assert_eq!(changes[0].new_end_point, point(1, 6));
}

#[test]
fn several_cursors_change_back_to_front() {
    // Each change is in terms of the text the one before it left, and a
    // change further on does not move anything before it: so the last
    // cursor's comes first, and every position is as it was to begin
    // with.
    let mut buffer = Buffer::from_text("a\nb\nc\n");
    buffer.set_cursor(1, false);
    buffer.add_cursor(3);
    buffer.add_cursor(5);
    buffer.insert("!!");
    assert_eq!(text(&buffer), "a!!\nb!!\nc!!\n");
    let changes = taken(&mut buffer);
    assert_eq!(
        changes
            .iter()
            .map(|change| (change.start, change.old_end, change.new_end))
            .collect::<Vec<_>>(),
        vec![(5, 5, 7), (3, 3, 5), (1, 1, 3)]
    );
    assert_eq!(
        changes
            .iter()
            .map(|change| (change.start_point, change.new_end_point))
            .collect::<Vec<_>>(),
        vec![
            (point(2, 1), point(2, 3)),
            (point(1, 1), point(1, 3)),
            (point(0, 1), point(0, 3)),
        ]
    );
}

#[test]
fn undo_and_redo_are_changes_too() {
    let mut buffer = Buffer::from_text("one\n");
    buffer.set_cursor(3, false);
    buffer.insert("!\n?");
    taken(&mut buffer);

    assert!(buffer.undo());
    assert_eq!(text(&buffer), "one\n");
    assert_eq!(
        taken(&mut buffer),
        vec![TextChange {
            start: 3,
            old_end: 6,
            new_end: 3,
            start_point: point(0, 3),
            old_end_point: point(1, 1),
            new_end_point: point(0, 3),
        }]
    );

    assert!(buffer.redo());
    assert_eq!(
        taken(&mut buffer),
        vec![TextChange {
            start: 3,
            old_end: 3,
            new_end: 6,
            start_point: point(0, 3),
            old_end_point: point(0, 3),
            new_end_point: point(1, 1),
        }]
    );
}

#[test]
fn moving_and_selecting_change_nothing() {
    let mut buffer = Buffer::from_text("one two\n");
    buffer.set_cursor(2, false);
    buffer.select_all();
    buffer.add_cursor(1);
    assert_eq!(taken(&mut buffer), vec![]);
}

#[test]
fn replayed_on_the_old_text_the_changes_give_the_new_text() {
    // The check a syntax tree depends on. A plain string is edited the
    // way each change says, taking the new bytes from where the change
    // says they are, and must come out as the buffer's text at every
    // step. Points are checked against the same strings.
    let mut buffer = Buffer::from_text("fn main() {\n    let x = 1;\n}\n");
    let mut model = text(&buffer);
    let steps: Vec<Step> = vec![
        Box::new(|b| {
            b.set_cursor(11, false);
            b.insert("\n    // hello\n    let y = \"é\";");
        }),
        Box::new(|b| {
            b.set_cursor(0, false);
            b.delete(Deletion::Forward);
        }),
        Box::new(|b| {
            b.set_cursor(4, false);
            b.set_cursor(20, true);
            b.insert("Z");
        }),
        Box::new(|b| {
            b.select_all();
            b.insert("");
        }),
        Box::new(|b| b.insert("x\ny\nz")),
        Box::new(|b| {
            b.undo();
        }),
        Box::new(|b| {
            b.undo();
        }),
        Box::new(|b| {
            b.redo();
        }),
    ];
    for step in steps {
        step(&mut buffer);
        let after = text(&buffer);
        let changes = taken(&mut buffer);
        // One cursor throughout, so each step is at most one change and
        // its new bytes are where it says in the text after the step.
        assert!(changes.len() <= 1);
        for change in changes {
            assert_eq!(change.start_point, point_in(&model, change.start));
            assert_eq!(change.old_end_point, point_in(&model, change.old_end));
            let inserted = &after[change.start..change.new_end];
            model.replace_range(change.start..change.old_end, inserted);
            assert_eq!(change.new_end_point, point_in(&model, change.new_end));
        }
        assert_eq!(model, after);
    }
}

#[test]
fn a_list_nobody_takes_does_not_grow_without_end() {
    // A document with no syntax never asks. Past a limit the buffer
    // stops keeping the list and says so once, which tells a reader to
    // start over from the text.
    let mut buffer = Buffer::from_text("");
    for _ in 0..(Buffer::CHANGE_LIMIT + 10) {
        buffer.insert("x");
    }
    assert_eq!(buffer.take_changes(), Changes::Lost);
    assert_eq!(buffer.take_changes(), Changes::Exact(vec![]), "said once");
    buffer.insert("y");
    assert_eq!(taken(&mut buffer).len(), 1);
}
