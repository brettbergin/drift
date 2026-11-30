//! The colors any text has. A file no pack knows is not left gray:
//! strings, numbers, comments, and brackets are found a line at a time,
//! by rules that hold in most languages and are wrong in few places
//! that matter.

use drift_syntax::{Role, generic};

/// The colored pieces of `line` and what each is.
fn colored(line: &str) -> Vec<(&str, Role)> {
    generic::highlight(line)
        .iter()
        .map(|span| (&line[span.start..span.end], span.role))
        .collect()
}

#[test]
fn plain_words_and_empty_lines_have_no_color() {
    assert_eq!(colored(""), vec![]);
    assert_eq!(colored("just some words here"), vec![]);
    assert_eq!(colored("   \t "), vec![]);
}

#[test]
fn text_in_quotes_is_a_string() {
    assert_eq!(
        colored("say \"hello there\" now"),
        vec![("\"hello there\"", Role::String)]
    );
    assert_eq!(colored("say 'hello' now"), vec![("'hello'", Role::String)]);
    assert_eq!(colored("run `ls -l`"), vec![("`ls -l`", Role::String)]);
    assert_eq!(
        colored("a \"one\" b \"two\""),
        vec![("\"one\"", Role::String), ("\"two\"", Role::String)]
    );
}

#[test]
fn an_escaped_quote_does_not_end_a_string() {
    assert_eq!(
        colored(r#"x = "a \" b" + y"#),
        vec![(r#""a \" b""#, Role::String)]
    );
    assert_eq!(colored(r#"p = "c:\\""#), vec![(r#""c:\\""#, Role::String)]);
}

#[test]
fn a_quote_that_never_closes_is_not_a_string() {
    // An apostrophe is not a quote, and half a line of prose is not a
    // string.
    assert_eq!(colored("don't stop"), vec![]);
    assert_eq!(colored("it's Bob's"), vec![]);
    assert_eq!(colored("he said \"wait"), vec![]);
    assert_eq!(
        colored("5' 10\""),
        vec![("5", Role::Number), ("10", Role::Number)]
    );
}

#[test]
fn numbers_are_numbers() {
    assert_eq!(colored("x = 42"), vec![("42", Role::Number)]);
    assert_eq!(
        colored("3.14 and 1e9 and 0xFF and 1_000"),
        vec![
            ("3.14", Role::Number),
            ("1e9", Role::Number),
            ("0xFF", Role::Number),
            ("1_000", Role::Number),
        ]
    );
    assert_eq!(colored("-7"), vec![("7", Role::Number)]);
    assert_eq!(
        colored("1.2.3"),
        vec![("1.2", Role::Number), ("3", Role::Number)]
    );
}

#[test]
fn digits_inside_a_word_are_not_numbers() {
    assert_eq!(colored("x2 = utf8 + a1b"), vec![]);
    assert_eq!(colored("sha256sum v2"), vec![]);
}

#[test]
fn a_comment_runs_to_the_end_of_the_line() {
    assert_eq!(colored("# a note"), vec![("# a note", Role::Comment)]);
    assert_eq!(
        colored("x = 1 # one"),
        vec![("1", Role::Number), ("# one", Role::Comment)]
    );
    assert_eq!(
        colored("x = 1 // one \"two\" 3"),
        vec![("1", Role::Number), ("// one \"two\" 3", Role::Comment),]
    );
    assert_eq!(
        colored("    // indented"),
        vec![("// indented", Role::Comment)]
    );
}

#[test]
fn a_comment_starts_at_the_start_or_after_a_space() {
    // An address, a color, a C# are not comments.
    assert_eq!(colored("see http://example.com/a"), vec![]);
    assert_eq!(colored("color:#fff"), vec![]);
    assert_eq!(colored("C# and F#"), vec![]);
    assert_eq!(colored("a//b"), vec![]);
}

#[test]
fn a_comment_sign_inside_a_string_is_part_of_the_string() {
    assert_eq!(
        colored("url = \"http://x # y\" # real"),
        vec![
            ("\"http://x # y\"", Role::String),
            ("# real", Role::Comment),
        ]
    );
}

#[test]
fn a_block_comment_on_one_line_is_a_comment() {
    assert_eq!(
        colored("a /* b */ c 1"),
        vec![("/* b */", Role::Comment), ("1", Role::Number)]
    );
    assert_eq!(colored("a /* never closed 1"), vec![("1", Role::Number)]);
}

#[test]
fn brackets_are_punctuation() {
    assert_eq!(
        colored("f(a[0], {b})"),
        vec![
            ("(", Role::Punctuation),
            ("[", Role::Punctuation),
            ("0", Role::Number),
            ("]", Role::Punctuation),
            ("{", Role::Punctuation),
            ("})", Role::Punctuation),
        ]
    );
}

#[test]
fn text_that_is_not_ascii_is_left_whole() {
    let line = "caf\u{e9} = \"na\u{ef}ve \u{1f600}\" # \u{e9}t\u{e9} 2";
    assert_eq!(
        colored(line),
        vec![
            ("\"na\u{ef}ve \u{1f600}\"", Role::String),
            ("# \u{e9}t\u{e9} 2", Role::Comment),
        ]
    );
}
