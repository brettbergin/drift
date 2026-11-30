//! The bracket by the caret and its partner: marked in the viewport of
//! the view whose caret it is, and where Go to Matching Bracket takes
//! each cursor.
//!
//! These need the packs' grammars built: `make grammars`.

use std::path::PathBuf;

use drift_kernel::{Engine, MARK_BRACKET};
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// An engine with `text` open in `language` (or in none), and its view.
fn open(text: &str, language: Option<&str>) -> (Engine, u64) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    let view = run(&mut engine, "doc.new", json!({"text": text}))["view"]
        .as_u64()
        .unwrap();
    if let Some(language) = language {
        run(
            &mut engine,
            "doc.set_language",
            json!({"view": view, "language": language}),
        );
    }
    (engine, view)
}

fn caret(engine: &mut Engine, view: u64, line: u64, column: u64) {
    run(
        engine,
        "cursor.set",
        json!({"view": view, "line": line, "column": column}),
    );
}

/// The bracket marks on each of the first `count` lines of `view`: the
/// columns each starts and ends at.
fn marks(engine: &Engine, view: u64, count: u32) -> Vec<Vec<(u32, u32)>> {
    let viewport = engine.viewport(view, 0, count).expect("a viewport");
    viewport
        .lines
        .iter()
        .map(|line| {
            viewport
                .marks(line)
                .iter()
                .inspect(|mark| assert_eq!(mark.kind, MARK_BRACKET))
                .map(|mark| (mark.start, mark.end))
                .collect()
        })
        .collect()
}

/// Where the caret of `view` is, as (line, column).
fn where_is(engine: &mut Engine, view: u64) -> (u64, u64) {
    let state = run(engine, "view.state", json!({"view": view}));
    (
        state["caret"]["line"].as_u64().unwrap(),
        state["caret"]["column"].as_u64().unwrap(),
    )
}

fn jump(engine: &mut Engine, view: u64) -> Value {
    run(engine, "cursor.matching_bracket", json!({"view": view}))
}

// MARK: Marks

#[test]
fn the_bracket_after_the_caret_and_its_partner_are_marked() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    caret(&mut engine, view, 0, 1);
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (8, 9)]]);
    caret(&mut engine, view, 0, 5);
    assert_eq!(marks(&engine, view, 1), vec![vec![(5, 6), (7, 8)]]);
}

#[test]
fn so_are_the_bracket_before_the_caret_and_its_partner() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    caret(&mut engine, view, 0, 9);
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (8, 9)]]);
    caret(&mut engine, view, 0, 2);
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (8, 9)]]);
}

#[test]
fn between_two_brackets_the_one_after_the_caret_is_the_one() {
    // After `]` and before `)`.
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    caret(&mut engine, view, 0, 8);
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (8, 9)]]);
}

#[test]
fn a_caret_by_no_bracket_marks_nothing() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    caret(&mut engine, view, 0, 0);
    assert_eq!(marks(&engine, view, 1), vec![vec![]]);
    caret(&mut engine, view, 0, 4);
    assert_eq!(marks(&engine, view, 1), vec![vec![]]);
}

#[test]
fn a_bracket_with_no_partner_is_not_marked() {
    let (mut engine, view) = open("f(a, [b]\n", Some("python"));
    caret(&mut engine, view, 0, 1);
    assert_eq!(marks(&engine, view, 1), vec![vec![]]);
}

#[test]
fn a_selection_marks_nothing() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": view, "start": 1, "end": 3}),
    );
    assert_eq!(marks(&engine, view, 1), vec![vec![]]);
}

#[test]
fn a_pair_over_several_lines_is_marked_on_each() {
    let (mut engine, view) = open("f(\n    a,\n)\n", Some("python"));
    caret(&mut engine, view, 0, 1);
    assert_eq!(
        marks(&engine, view, 3),
        vec![vec![(1, 2)], vec![], vec![(0, 1)]]
    );
    // Only the lines asked for.
    assert_eq!(marks(&engine, view, 2), vec![vec![(1, 2)], vec![]]);
}

#[test]
fn marks_are_in_utf16_columns() {
    // The clef is four bytes and two columns.
    let (mut engine, view) = open("f('\u{1d11e}', [b])\n", Some("python"));
    caret(&mut engine, view, 0, 1);
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (11, 12)]]);
}

#[test]
fn each_view_has_the_marks_of_its_own_caret() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    let other = run(&mut engine, "view.open", json!({"view": view}))["view"]
        .as_u64()
        .unwrap();
    caret(&mut engine, view, 0, 1);
    caret(&mut engine, other, 0, 0);
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (8, 9)]]);
    assert_eq!(marks(&engine, other, 1), vec![vec![]]);
}

#[test]
fn the_marks_follow_an_edit() {
    let (mut engine, view) = open("f(a\n", Some("python"));
    caret(&mut engine, view, 0, 3);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": ")"}),
    );
    // The caret is after the bracket just typed.
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (3, 4)]]);
}

#[test]
fn text_in_no_language_is_marked_by_counting() {
    let (mut engine, view) = open("f(\"(\", [b])\n", None);
    caret(&mut engine, view, 0, 1);
    assert_eq!(marks(&engine, view, 1), vec![vec![(1, 2), (10, 11)]]);
}

// MARK: Go to Matching Bracket

#[test]
fn the_caret_goes_to_just_before_the_partner() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    caret(&mut engine, view, 0, 1);
    let answer = jump(&mut engine, view);
    assert_eq!(answer["changed"], json!(false), "the text is as it was");
    assert_eq!(where_is(&mut engine, view), (0, 8));
    // And back.
    jump(&mut engine, view);
    assert_eq!(where_is(&mut engine, view), (0, 1));
}

#[test]
fn from_after_a_closing_bracket_it_goes_to_before_the_opening_one() {
    let (mut engine, view) = open("x = [\n    1,\n]\n", Some("python"));
    caret(&mut engine, view, 2, 1);
    jump(&mut engine, view);
    assert_eq!(where_is(&mut engine, view), (0, 4));
    jump(&mut engine, view);
    assert_eq!(where_is(&mut engine, view), (2, 0));
}

#[test]
fn a_caret_by_no_bracket_stays_where_it_is() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    caret(&mut engine, view, 0, 4);
    jump(&mut engine, view);
    assert_eq!(where_is(&mut engine, view), (0, 4));
}

#[test]
fn every_cursor_goes_to_its_own_partner() {
    let (mut engine, view) = open("f(a)\ng[b]\nplain\n", Some("python"));
    run(
        &mut engine,
        "cursor.set_all",
        json!({"view": view, "cursors": [
            {"anchor": {"line": 0, "column": 1}, "head": {"line": 0, "column": 1}},
            {"anchor": {"line": 1, "column": 1}, "head": {"line": 1, "column": 1}},
            {"anchor": {"line": 2, "column": 2}, "head": {"line": 2, "column": 2}},
        ]}),
    );
    jump(&mut engine, view);
    let listed = run(&mut engine, "cursor.list", json!({"view": view}));
    let heads: Vec<(u64, u64)> = listed["cursors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|cursor| {
            (
                cursor["head"]["line"].as_u64().unwrap(),
                cursor["head"]["column"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(heads, vec![(0, 3), (1, 3), (2, 2)]);
}

#[test]
fn a_selection_is_let_go_of() {
    let (mut engine, view) = open("f(a, [b])\n", Some("python"));
    // Selected from the start to before the bracket: the caret is there.
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": view, "start": 0, "end": 1}),
    );
    jump(&mut engine, view);
    let state = run(&mut engine, "view.state", json!({"view": view}));
    assert_eq!(state["caret"], json!({"line": 0, "column": 8}));
    assert_eq!(state["selection"], json!({"start": 8, "end": 8}));
}

#[test]
fn it_works_in_text_in_no_language() {
    let (mut engine, view) = open("f(\n  (a)\n)\n", None);
    caret(&mut engine, view, 0, 1);
    jump(&mut engine, view);
    assert_eq!(where_is(&mut engine, view), (2, 0));
}
