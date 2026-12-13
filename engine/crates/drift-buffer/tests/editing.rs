//! Typing, deleting, and undoing, at one cursor and at many. Each test
//! reads as before, action, after, in the notation of `common`.

mod common;

use common::{buffer, show};
use drift_buffer::{Buffer, Deletion, Edit, IndentStyle, Transaction};

/// Applies `action` to a buffer built from `before` and renders the result.
fn after(before: &str, action: impl FnOnce(&mut Buffer)) -> String {
    let mut buffer = buffer(before);
    action(&mut buffer);
    show(&buffer)
}

// MARK: Inserting

#[test]
fn typing_inserts_at_the_caret() {
    assert_eq!(after("ab|c", |b| b.insert("X")), "abX|c");
    assert_eq!(after("|", |b| b.insert("hello")), "hello|");
    assert_eq!(after("abc|", |b| b.insert("\u{1F600}")), "abc\u{1F600}|");
}

#[test]
fn typing_replaces_the_selection() {
    assert_eq!(after("a[bc|]d", |b| b.insert("X")), "aX|d");
    assert_eq!(after("a[|bc]d", |b| b.insert("X")), "aX|d");
    assert_eq!(after("[abc|]", |b| b.insert("")), "|");
}

#[test]
fn typing_goes_to_every_cursor() {
    assert_eq!(after("|a|b|", |b| b.insert("-")), "-|a-|b-|");
    assert_eq!(after("[a|]x[b|]", |b| b.insert("long")), "long|xlong|");
}

/// The text holds a line break as `\n` alone, however it arrives: a
/// file's `\r\n` is put back when it is written (issue 233).
#[test]
fn windows_line_endings_that_come_in_are_held_as_plain_line_breaks() {
    assert_eq!(after("a|b", |b| b.insert("x\r\ny")), "ax\ny|b");
    assert_eq!(after("a|b", |b| b.paste("x\r\ny\r\n")), "ax\ny\n|b");
    assert_eq!(
        after("a|b|", |b| b.paste("x\r\ny\r\nz")),
        "ax\ny\nz|bx\ny\nz|"
    );
    assert_eq!(after("|ab", |b| b.replace(1..1, "\r\n")), "a\n|b");
    assert_eq!(
        after("|ab", |b| {
            b.apply_edits(vec![(1..1, "x\r\n".to_owned())]);
        }),
        "|ax\nb"
    );
    // A carriage return on its own is a character, as it is in a file.
    assert_eq!(after("a|", |b| b.insert("\r")), "a\r|");
}

#[test]
fn a_new_line_keeps_the_indentation() {
    assert_eq!(after("a|", Buffer::newline), "a\n|");
    assert_eq!(after("    foo|bar", Buffer::newline), "    foo\n    |bar");
    assert_eq!(after("\tx|", Buffer::newline), "\tx\n\t|");
    assert_eq!(after("  a|\n  b|", Buffer::newline), "  a\n  |\n  b\n  |");
    // The caret is inside the indentation: only what is before it is kept.
    assert_eq!(after("  |  x", Buffer::newline), "  \n  |  x");
}

#[test]
fn replace_swaps_a_range_and_leaves_the_caret_after_it() {
    assert_eq!(
        after("hello| world", |b| b.replace(0..5, "bye")),
        "bye| world"
    );
    assert_eq!(after("|abc", |b| b.replace(3..3, "!")), "abc!|");
    assert_eq!(after("|abc", |b| b.replace(1..99, "")), "a|");
}

// MARK: Deleting

#[test]
fn backspace_removes_the_character_before_the_caret() {
    assert_eq!(after("ab|c", |b| b.delete(Deletion::Backward)), "a|c");
    assert_eq!(after("|abc", |b| b.delete(Deletion::Backward)), "|abc");
    assert_eq!(after("a\n|b", |b| b.delete(Deletion::Backward)), "a|b");
}

#[test]
fn backspace_removes_a_whole_grapheme() {
    // Woman technologist: three scalars joined by a zero-width joiner.
    assert_eq!(
        after("a\u{1F469}\u{200D}\u{1F4BB}|", |b| b
            .delete(Deletion::Backward)),
        "a|"
    );
    // e followed by a combining acute accent.
    assert_eq!(after("e\u{301}|", |b| b.delete(Deletion::Backward)), "|");
    // A flag is two regional indicators.
    assert_eq!(
        after("\u{1F1FA}\u{1F1F8}|", |b| b.delete(Deletion::Backward)),
        "|"
    );
    assert_eq!(after("a\r\n|", |b| b.delete(Deletion::Backward)), "a|");
}

#[test]
fn forward_delete_removes_the_character_after_the_caret() {
    assert_eq!(after("a|bc", |b| b.delete(Deletion::Forward)), "a|c");
    assert_eq!(after("abc|", |b| b.delete(Deletion::Forward)), "abc|");
    assert_eq!(after("|e\u{301}x", |b| b.delete(Deletion::Forward)), "|x");
    assert_eq!(after("a|\nb", |b| b.delete(Deletion::Forward)), "a|b");
}

#[test]
fn deleting_with_a_selection_removes_just_the_selection() {
    for deletion in [
        Deletion::Backward,
        Deletion::Forward,
        Deletion::WordBackward,
        Deletion::ToLineEnd,
    ] {
        assert_eq!(
            after("a[bc|]d", |b| b.delete(deletion)),
            "a|d",
            "{deletion:?}"
        );
    }
}

#[test]
fn deleting_at_every_cursor() {
    assert_eq!(
        after("ab|cd|ef|", |b| b.delete(Deletion::Backward)),
        "a|c|e|"
    );
    // Two carets side by side each take one character; they end as one.
    assert_eq!(after("a|b|", |b| b.delete(Deletion::Backward)), "|");
    assert_eq!(after("|a|b", |b| b.delete(Deletion::Forward)), "|");
}

#[test]
fn deleting_a_word_backward() {
    assert_eq!(
        after("foo bar|", |b| b.delete(Deletion::WordBackward)),
        "foo |"
    );
    assert_eq!(after("foo  |", |b| b.delete(Deletion::WordBackward)), "|");
    assert_eq!(
        after("foo.bar|", |b| b.delete(Deletion::WordBackward)),
        "foo.|"
    );
    assert_eq!(after("foo.|", |b| b.delete(Deletion::WordBackward)), "foo|");
    assert_eq!(
        after("snake_case1|", |b| b.delete(Deletion::WordBackward)),
        "|"
    );
    assert_eq!(after("a\n|", |b| b.delete(Deletion::WordBackward)), "a|");
    assert_eq!(after("|x", |b| b.delete(Deletion::WordBackward)), "|x");
}

#[test]
fn deleting_a_word_forward() {
    assert_eq!(
        after("|foo bar", |b| b.delete(Deletion::WordForward)),
        "| bar"
    );
    assert_eq!(
        after("foo| bar", |b| b.delete(Deletion::WordForward)),
        "foo|"
    );
    assert_eq!(after("a|\nb", |b| b.delete(Deletion::WordForward)), "a|b");
    assert_eq!(after("x|", |b| b.delete(Deletion::WordForward)), "x|");
}

#[test]
fn deleting_to_the_ends_of_the_line() {
    assert_eq!(
        after("one\ntwo| three\nfour", |b| b.delete(Deletion::ToLineStart)),
        "one\n| three\nfour"
    );
    assert_eq!(
        after("one\ntwo| three\nfour", |b| b.delete(Deletion::ToLineEnd)),
        "one\ntwo|\nfour"
    );
    // Already at the end: take the line break, as Ctrl+K does.
    assert_eq!(
        after("one|\ntwo", |b| b.delete(Deletion::ToLineEnd)),
        "one|two"
    );
    assert_eq!(
        after("one\n|two", |b| b.delete(Deletion::ToLineStart)),
        "one|two"
    );
}

// MARK: Indenting

#[test]
fn tab_at_a_caret_moves_to_the_next_stop() {
    assert_eq!(after("|x", Buffer::indent), "    |x");
    assert_eq!(after("ab|", Buffer::indent), "ab  |");
    assert_eq!(after("abcd|", Buffer::indent), "abcd    |");
}

#[test]
fn tab_with_tabs_inserts_a_tab() {
    let mut buffer = buffer("ab|");
    buffer.set_indent_style(IndentStyle::Tabs);
    buffer.indent();
    assert_eq!(show(&buffer), "ab\t|");
}

#[test]
fn tab_over_a_selection_indents_its_lines() {
    assert_eq!(after("[a\nb|]\nc", Buffer::indent), "    [a\n    b|]\nc");
    // A selection that ends at the start of a line does not take that line.
    assert_eq!(after("[a\n|]b", Buffer::indent), "    [a\n|]b");
    // Blank lines are left blank.
    assert_eq!(after("[a\n\nb|]", Buffer::indent), "    [a\n\n    b|]");
}

#[test]
fn outdent_removes_one_level() {
    assert_eq!(after("    a|", Buffer::outdent), "a|");
    assert_eq!(after("      a|", Buffer::outdent), "  a|");
    assert_eq!(after("  a|", Buffer::outdent), "a|");
    assert_eq!(after("\ta|", Buffer::outdent), "a|");
    assert_eq!(after("a|", Buffer::outdent), "a|");
    assert_eq!(after("    [a\n    b|]", Buffer::outdent), "[a\nb|]");
}

#[test]
fn the_indent_style_is_read_from_the_text() {
    assert_eq!(
        Buffer::from_text("def f():\n    pass\n").indent_style(),
        IndentStyle::Spaces(4)
    );
    assert_eq!(
        Buffer::from_text("a:\n  b: 1\n  c:\n    d: 2\n").indent_style(),
        IndentStyle::Spaces(2)
    );
    assert_eq!(
        Buffer::from_text("func f() {\n\treturn\n}\n").indent_style(),
        IndentStyle::Tabs
    );
    assert_eq!(
        Buffer::from_text("no indentation\nat all\n").indent_style(),
        IndentStyle::Spaces(4)
    );
    assert_eq!(Buffer::new().indent_style(), IndentStyle::Spaces(4));
}

// MARK: Undo

#[test]
fn undo_and_redo_walk_the_edits() {
    let mut buffer = buffer("|");
    buffer.insert("one");
    buffer.newline();
    buffer.insert("two");
    assert_eq!(show(&buffer), "one\ntwo|");
    assert!(buffer.undo());
    assert_eq!(show(&buffer), "one\n|");
    assert!(buffer.undo());
    assert_eq!(show(&buffer), "one|");
    assert!(buffer.undo());
    assert_eq!(show(&buffer), "|");
    assert!(!buffer.undo(), "nothing left to undo");
    assert!(buffer.redo());
    assert_eq!(show(&buffer), "one|");
    assert!(buffer.redo());
    assert!(buffer.redo());
    assert_eq!(show(&buffer), "one\ntwo|");
    assert!(!buffer.redo(), "nothing left to redo");
}

#[test]
fn typed_characters_undo_a_word_at_a_time() {
    let mut buffer = buffer("|");
    for ch in ["h", "i", " ", "y", "o", "u"] {
        buffer.insert(ch);
    }
    assert_eq!(show(&buffer), "hi you|");
    buffer.undo();
    assert_eq!(show(&buffer), "hi |");
    buffer.undo();
    assert_eq!(show(&buffer), "hi|");
    buffer.undo();
    assert_eq!(show(&buffer), "|");
}

#[test]
fn moving_the_caret_ends_a_run_of_typing() {
    let mut buffer = buffer("|");
    buffer.insert("a");
    buffer.insert("b");
    buffer.set_selections(drift_buffer::Selections::caret(0));
    buffer.insert("c");
    buffer.insert("d");
    assert_eq!(show(&buffer), "cd|ab");
    buffer.undo();
    assert_eq!(show(&buffer), "|ab");
    buffer.undo();
    assert_eq!(show(&buffer), "|");
}

#[test]
fn backspaces_undo_together() {
    let mut buffer = buffer("hello|");
    for _ in 0..3 {
        buffer.delete(Deletion::Backward);
    }
    assert_eq!(show(&buffer), "he|");
    buffer.undo();
    assert_eq!(show(&buffer), "hello|");
}

#[test]
fn undo_puts_the_selection_back() {
    let mut buffer = buffer("a[bc|]d");
    buffer.insert("X");
    assert_eq!(show(&buffer), "aX|d");
    buffer.undo();
    assert_eq!(show(&buffer), "a[bc|]d");
    buffer.redo();
    assert_eq!(show(&buffer), "aX|d");
}

#[test]
fn undo_covers_every_cursor() {
    let mut buffer = buffer("|a|b|");
    buffer.insert("-");
    assert_eq!(show(&buffer), "-|a-|b-|");
    assert!(buffer.undo());
    assert_eq!(show(&buffer), "|a|b|");
    assert!(!buffer.undo(), "one step, not one per cursor");
}

#[test]
fn an_edit_after_undo_starts_a_new_branch() {
    let mut buffer = buffer("|");
    buffer.insert("one");
    buffer.newline();
    buffer.undo();
    buffer.insert("!");
    assert_eq!(show(&buffer), "one!|");
    assert!(!buffer.redo(), "the undone newline is not on this branch");
    buffer.undo();
    assert_eq!(show(&buffer), "one|");
    // Redo follows the newest branch.
    assert!(buffer.redo());
    assert_eq!(show(&buffer), "one!|");
}

#[test]
fn a_group_undoes_as_one_step() {
    let mut buffer = buffer("|");
    buffer.begin_undo_group();
    buffer.insert("a");
    buffer.newline();
    buffer.insert("b");
    buffer.end_undo_group();
    assert_eq!(show(&buffer), "a\nb|");
    buffer.undo();
    assert_eq!(show(&buffer), "|");
    buffer.redo();
    assert_eq!(show(&buffer), "a\nb|");
}

#[test]
fn dirty_follows_the_saved_point_through_undo() {
    let mut buffer = buffer("abc|");
    assert!(!buffer.is_dirty());
    buffer.insert("d");
    assert!(buffer.is_dirty());
    buffer.mark_saved();
    assert!(!buffer.is_dirty());
    buffer.insert("e");
    assert!(buffer.is_dirty());
    buffer.undo();
    assert!(!buffer.is_dirty(), "back at the saved text");
    buffer.undo();
    assert!(buffer.is_dirty(), "before the saved text");
    buffer.redo();
    assert!(!buffer.is_dirty());
}

#[test]
fn saving_ends_a_run_of_typing() {
    let mut buffer = buffer("|");
    buffer.insert("a");
    buffer.mark_saved();
    buffer.insert("b");
    buffer.undo();
    assert_eq!(show(&buffer), "a|");
    assert!(!buffer.is_dirty());
}

#[test]
fn the_revision_counts_changes_to_the_text_only() {
    let mut buffer = buffer("abc|");
    let start = buffer.revision();
    buffer.set_selections(drift_buffer::Selections::caret(0));
    assert_eq!(buffer.revision(), start);
    buffer.insert("x");
    assert_eq!(buffer.revision(), start + 1);
    buffer.undo();
    assert_eq!(buffer.revision(), start + 2);
    buffer.redo();
    assert_eq!(buffer.revision(), start + 3);
    buffer.delete(Deletion::Forward);
    assert_eq!(buffer.revision(), start + 4);
    // An edit that changes nothing is not a change.
    buffer.insert("");
    assert_eq!(buffer.revision(), start + 4);
}

// MARK: Transactions

#[test]
fn a_transaction_applies_every_edit_in_original_coordinates() {
    let mut rope = drift_rope::Rope::from("0123456789");
    let transaction = Transaction::new(vec![
        Edit {
            range: 7..9,
            text: "X".into(),
        },
        Edit {
            range: 0..1,
            text: "start".into(),
        },
        Edit {
            range: 3..3,
            text: "+".into(),
        },
    ])
    .expect("the edits do not overlap");
    let inverse = transaction.apply(&mut rope);
    assert_eq!(rope.to_string(), "start12+3456X9");
    inverse.apply(&mut rope);
    assert_eq!(rope.to_string(), "0123456789");
}

#[test]
fn overlapping_edits_are_not_a_transaction() {
    assert!(
        Transaction::new(vec![
            Edit {
                range: 0..5,
                text: String::new()
            },
            Edit {
                range: 3..6,
                text: String::new()
            }
        ])
        .is_none()
    );
    // Touching is fine.
    assert!(
        Transaction::new(vec![
            Edit {
                range: 0..3,
                text: String::new()
            },
            Edit {
                range: 3..6,
                text: String::new()
            }
        ])
        .is_some()
    );
}

#[test]
fn offsets_map_through_a_transaction() {
    use drift_buffer::Bias::{After, Before};
    // "0123456789": delete 2..4, insert "abc" at 6.
    let transaction = Transaction::new(vec![
        Edit {
            range: 2..4,
            text: String::new(),
        },
        Edit {
            range: 6..6,
            text: "abc".into(),
        },
    ])
    .expect("valid");
    assert_eq!(transaction.map(0, Before), 0);
    assert_eq!(transaction.map(2, Before), 2);
    assert_eq!(
        transaction.map(3, Before),
        2,
        "inside a deletion collapses to it"
    );
    assert_eq!(transaction.map(3, After), 2);
    assert_eq!(transaction.map(4, Before), 2);
    assert_eq!(transaction.map(5, Before), 3);
    assert_eq!(
        transaction.map(6, Before),
        4,
        "stays before text inserted at it"
    );
    assert_eq!(
        transaction.map(6, After),
        7,
        "moves after text inserted at it"
    );
    assert_eq!(transaction.map(7, Before), 8);
    assert_eq!(transaction.map(10, After), 11);
}
