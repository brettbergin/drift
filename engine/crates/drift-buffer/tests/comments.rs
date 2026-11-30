//! Toggle Comment. Every line a cursor or a selection is on is commented
//! out, or, if they all are already, brought back. What a comment looks
//! like is the language's business; the buffer is told.
//!
//! The notation is `common`'s: `|` is a caret and `[..|]` a selection.
//! (So these use no brackets of their own.)

mod common;

use common::{buffer, show};
use drift_buffer::Buffer;

const HASH: (Option<&str>, Option<(&str, &str)>) = (Some("#"), None);
const SLASHES: (Option<&str>, Option<(&str, &str)>) = (Some("//"), Some(("/*", "*/")));
const BLOCK: (Option<&str>, Option<(&str, &str)>) = (None, Some(("/*", "*/")));

fn toggled(before: &str, style: (Option<&str>, Option<(&str, &str)>)) -> String {
    let mut buffer = buffer(before);
    assert!(buffer.toggle_comment(style.0, style.1), "something to do");
    show(&buffer)
}

#[test]
fn a_line_is_commented_out_and_brought_back() {
    assert_eq!(toggled("x = 1|", HASH), "# x = 1|");
    assert_eq!(toggled("# x = 1|", HASH), "x = 1|");
    assert_eq!(toggled("let x = 1;|", SLASHES), "// let x = 1;|");
}

#[test]
fn the_comment_starts_where_the_text_does() {
    assert_eq!(toggled("    return x|", HASH), "    # return x|");
    assert_eq!(toggled("\treturn x|", HASH), "\t# return x|");
    assert_eq!(toggled("    # return x|", HASH), "    return x|");
}

#[test]
fn a_caret_stays_on_its_text() {
    assert_eq!(toggled("|x = 1", HASH), "# |x = 1");
    assert_eq!(toggled("x |= 1", HASH), "# x |= 1");
    assert_eq!(toggled("# x |= 1", HASH), "x |= 1");
}

#[test]
fn every_line_of_a_selection_is_commented_in_one_column() {
    assert_eq!(
        toggled("[def f():\n    return 1|]", HASH),
        "[# def f():\n#     return 1|]"
    );
    // The column is the least indented line's.
    assert_eq!(
        toggled("    [a = 1\n        b = 2|]", HASH),
        "    [# a = 1\n    #     b = 2|]"
    );
}

#[test]
fn blank_lines_in_a_selection_stay_blank() {
    assert_eq!(toggled("[a\n\n    \nb|]", HASH), "[# a\n\n    \n# b|]");
    assert_eq!(toggled("[# a\n\n# b|]", HASH), "[a\n\nb|]");
}

#[test]
fn lines_are_brought_back_only_when_all_of_them_are_comments() {
    // One that is not: comment them all, the comment too.
    assert_eq!(toggled("[# a\nb|]", HASH), "[# # a\n# b|]");
    assert_eq!(
        toggled("[# a\n#b\n    # c|]", HASH),
        "[a\nb\n    c|]",
        "with or without the space after the sign"
    );
}

#[test]
fn a_selection_that_ends_at_the_start_of_a_line_leaves_that_line() {
    assert_eq!(toggled("[a\n|]b", HASH), "[# a\n|]b");
    assert_eq!(toggled("[a\nb\n|]c", HASH), "[# a\n# b\n|]c");
}

#[test]
fn several_cursors_comment_their_lines_once_each() {
    assert_eq!(toggled("a|\nb\nc|", HASH), "# a|\nb\n# c|");
    assert_eq!(toggled("a| b|\nc", HASH), "# a| b|\nc");
}

#[test]
fn a_blank_line_by_itself_gets_the_sign() {
    assert_eq!(toggled("|", HASH), "# |");
    assert_eq!(toggled("a\n    |\nb", HASH), "a\n    # |\nb");
}

#[test]
fn it_undoes_in_one_step() {
    let mut buffer = buffer("[a\nb\nc|]");
    buffer.toggle_comment(Some("#"), None);
    assert_eq!(show(&buffer), "[# a\n# b\n# c|]");
    assert!(buffer.undo());
    assert_eq!(show(&buffer), "[a\nb\nc|]");
}

#[test]
fn a_language_with_no_line_comment_wraps_each_line() {
    assert_eq!(toggled("color: red;|", BLOCK), "/* color: red; */|");
    assert_eq!(toggled("/* color: red; */|", BLOCK), "color: red;|");
    assert_eq!(toggled("  color: red;|", BLOCK), "  /* color: red; */|");
    assert_eq!(
        toggled("[a: 1;\n  b: 2;|]", BLOCK),
        "[/* a: 1; */\n  /* b: 2; */|]"
    );
    assert_eq!(
        toggled("[/* a: 1; */\n  /*b: 2;*/|]", BLOCK),
        "[a: 1;\n  b: 2;|]"
    );
}

#[test]
fn the_line_comment_is_used_when_there_are_both() {
    assert_eq!(toggled("x|", SLASHES), "// x|");
}

#[test]
fn with_no_way_to_comment_nothing_happens() {
    let mut buffer: Buffer = buffer("x = 1|");
    assert!(!buffer.toggle_comment(None, None));
    assert_eq!(show(&buffer), "x = 1|");
    assert!(!buffer.is_dirty());
}
