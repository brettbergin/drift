//! Return. A new line starts under the line it left, and one level
//! further in when that line opened something: a bracket, or whatever
//! the language says opens a block (Python's colon). Between a bracket
//! and its partner, the partner goes down to a line of its own.
//!
//! The notation is `common`'s: `|` is a caret and `[..|]` a selection,
//! so the brackets tried here are round and curly.

mod common;

use common::{buffer, show};
use drift_buffer::IndentStyle;

/// Return, in a language where `after` opens a block and everything is
/// code.
fn entered(before: &str, after: &[&str]) -> String {
    entered_where(before, after, |_| true)
}

fn entered_where(before: &str, after: &[&str], is_code: impl Fn(usize) -> bool) -> String {
    let mut buffer = buffer(before);
    buffer.set_indent_style(IndentStyle::Spaces(4));
    let after: Vec<String> = after.iter().map(|token| (*token).to_string()).collect();
    buffer.newline_in(&after, is_code);
    show(&buffer)
}

#[test]
fn a_new_line_starts_under_the_line_it_left() {
    assert_eq!(entered("x = 1|", &[]), "x = 1\n|");
    assert_eq!(entered("    x = 1|", &[]), "    x = 1\n    |");
    assert_eq!(entered("    x = 1|; y", &[]), "    x = 1\n    |; y");
}

#[test]
fn a_line_that_opens_a_bracket_is_followed_one_level_in() {
    assert_eq!(entered("if x {|", &[]), "if x {\n    |");
    assert_eq!(entered("    call(|", &[]), "    call(\n        |");
    assert_eq!(
        entered("if x {   |", &[]),
        "if x {   \n    |",
        "spaces after it do not matter"
    );
}

#[test]
fn a_bracket_s_partner_goes_down_to_its_own_line() {
    assert_eq!(entered("f(|)", &[]), "f(\n    |\n)");
    assert_eq!(entered("    if x {|}", &[]), "    if x {\n        |\n    }");
    assert_eq!(entered("f(|) + 1", &[]), "f(\n    |\n) + 1");
    // Not its partner: nothing special.
    assert_eq!(entered("f(|}", &[]), "f(\n    |}");
    assert_eq!(entered("f(|x)", &[]), "f(\n    |x)");
}

#[test]
fn the_language_says_what_else_opens_a_block() {
    assert_eq!(entered("def f():|", &[":"]), "def f():\n    |");
    assert_eq!(entered("    if x:|", &[":"]), "    if x:\n        |");
    assert_eq!(
        entered("def f():|", &[]),
        "def f():\n|",
        "not in a language that does not say so"
    );
    assert_eq!(entered("begin|", &["begin", "do"]), "begin\n    |");
}

#[test]
fn a_line_that_opens_nothing_is_followed_at_its_own_depth() {
    assert_eq!(entered("    x = f()|", &[":"]), "    x = f()\n    |");
    assert_eq!(entered("    }|", &[]), "    }\n    |");
    assert_eq!(entered("    x = 1;|", &[]), "    x = 1;\n    |");
}

#[test]
fn what_opens_a_block_does_not_in_a_comment_or_a_string() {
    // The language says which text is code.
    let source = "# note:|";
    assert_eq!(entered_where(source, &[":"], |_| false), "# note:\n|");
    assert_eq!(
        entered_where("say('(|", &[], |offset| offset < 3),
        "say('(\n|"
    );
    assert_eq!(
        entered_where("say(|", &[], |offset| offset < 4),
        "say(\n    |"
    );
}

#[test]
fn tabs_stay_tabs() {
    let mut buffer = buffer("\tif x {|");
    buffer.set_indent_style(IndentStyle::Tabs);
    buffer.newline_in(&[], |_| true);
    assert_eq!(show(&buffer), "\tif x {\n\t\t|");
}

#[test]
fn every_cursor_gets_its_own_line() {
    assert_eq!(
        entered("if a {|\n    b|\nf(|)", &[]),
        "if a {\n    |\n    b\n    |\nf(\n    |\n)"
    );
}

#[test]
fn a_selection_is_replaced_by_the_new_line() {
    assert_eq!(entered("if x {[gone|]", &[]), "if x {\n    |");
    assert_eq!(entered("a[b|]c", &[]), "a\n|c");
}

#[test]
fn it_undoes_in_one_step() {
    let mut buffer = buffer("f(|)");
    buffer.set_indent_style(IndentStyle::Spaces(4));
    buffer.newline_in(&[], |_| true);
    assert_eq!(show(&buffer), "f(\n    |\n)");
    assert!(buffer.undo());
    assert_eq!(show(&buffer), "f(|)");
}
