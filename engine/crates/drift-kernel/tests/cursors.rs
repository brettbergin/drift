//! Every cursor of a view, read and set at once.
//!
//! The shell moves cursors by what it alone can measure: a caret going up
//! a row in a wrapped line lands under where it was drawn. For that it
//! reads where every cursor is (`cursor.list`), works out where each one
//! goes, and puts them all there (`cursor.set_all`).

use drift_kernel::Engine;
use serde_json::{Value, json};

/// Runs a command that must succeed.
fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// The code of the error a command must fail with.
fn fails(engine: &mut Engine, name: &str, args: Value) -> String {
    engine
        .run(name, args)
        .expect_err("the command should fail")
        .code
        .to_owned()
}

/// A new document holding `text`: its id and the id of its first view,
/// whose caret is at the start.
fn document(engine: &mut Engine, text: &str) -> (u64, u64) {
    let info = run(engine, "doc.new", json!({}));
    let doc = info["id"].as_u64().expect("an id");
    let view = info["view"].as_u64().expect("a view");
    if !text.is_empty() {
        run(engine, "edit.insert", json!({"doc": doc, "text": text}));
        run(
            engine,
            "cursor.move",
            json!({"doc": doc, "motion": "document_start"}),
        );
    }
    (doc, view)
}

fn text(engine: &mut Engine, doc: u64) -> String {
    run(
        engine,
        "doc.text",
        json!({"doc": doc, "start": 0, "end": 1_000_000}),
    )
    .as_str()
    .expect("text")
    .to_owned()
}

/// A cursor as the commands write one: where it is anchored and where
/// its caret is, each as (line, column).
fn cursor(anchor: (u64, u64), head: (u64, u64)) -> Value {
    json!({
        "anchor": {"line": anchor.0, "column": anchor.1},
        "head": {"line": head.0, "column": head.1},
    })
}

fn caret(at: (u64, u64)) -> Value {
    cursor(at, at)
}

/// What `cursor.list` answers, as (anchor, head) pairs and the primary's
/// index.
type Listed = (Vec<((u64, u64), (u64, u64))>, u64);

fn list(engine: &mut Engine, target: Value) -> Listed {
    let listed = run(engine, "cursor.list", target);
    let position = |value: &Value| {
        (
            value["line"].as_u64().expect("a line"),
            value["column"].as_u64().expect("a column"),
        )
    };
    let cursors = listed["cursors"]
        .as_array()
        .expect("a list of cursors")
        .iter()
        .map(|cursor| (position(&cursor["anchor"]), position(&cursor["head"])))
        .collect();
    (cursors, listed["primary"].as_u64().expect("a primary"))
}

#[test]
fn a_new_document_has_one_caret_at_its_start() {
    let mut engine = Engine::new();
    let (doc, view) = document(&mut engine, "");
    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 0), (0, 0))], 0)
    );
    assert_eq!(
        list(&mut engine, json!({"doc": doc})),
        (vec![((0, 0), (0, 0))], 0),
        "a document alone means its first view"
    );
}

#[test]
fn every_cursor_is_listed_in_the_order_of_the_text() {
    let mut engine = Engine::new();
    let (_, view) = document(&mut engine, "one\ntwo\nthree");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 1}),
    );
    run(
        &mut engine,
        "cursor.add",
        json!({"view": view, "line": 2, "column": 3}),
    );
    run(
        &mut engine,
        "cursor.add",
        json!({"view": view, "line": 0, "column": 2}),
    );
    let (cursors, primary) = list(&mut engine, json!({"view": view}));
    assert_eq!(
        cursors,
        vec![((0, 2), (0, 2)), ((1, 1), (1, 1)), ((2, 3), (2, 3))]
    );

    // The primary is the one the view follows.
    let state = run(&mut engine, "view.state", json!({"view": view}));
    let followed = (
        state["caret"]["line"].as_u64().expect("a line"),
        state["caret"]["column"].as_u64().expect("a column"),
    );
    assert_eq!(cursors[primary as usize].1, followed);
}

#[test]
fn a_selection_is_listed_from_its_anchor_to_its_caret() {
    let mut engine = Engine::new();
    let (_, view) = document(&mut engine, "one two");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 5}),
    );
    for _ in 0..2 {
        run(
            &mut engine,
            "cursor.move",
            json!({"view": view, "motion": "left", "extend": true}),
        );
    }
    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 5), (0, 3))], 0),
        "selected backward: the caret is before the anchor"
    );
}

#[test]
fn columns_are_counted_in_utf16_units() {
    let mut engine = Engine::new();
    // The emoji is two UTF-16 units.
    let (_, view) = document(&mut engine, "a\u{1F600}b");
    run(
        &mut engine,
        "cursor.move",
        json!({"view": view, "motion": "line_end"}),
    );
    assert_eq!(
        list(&mut engine, json!({"view": view})).0,
        vec![((0, 4), (0, 4))]
    );

    run(
        &mut engine,
        "cursor.set_all",
        json!({"view": view, "cursors": [caret((0, 3))]}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "-"}),
    );
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"view": view, "start": 0, "end": 100})
        ),
        json!("a\u{1F600}-b")
    );
}

#[test]
fn set_all_puts_every_cursor_where_it_is_told() {
    let mut engine = Engine::new();
    let (doc, view) = document(&mut engine, "one\ntwo\nthree");
    let before = run(&mut engine, "view.state", json!({"view": view}));

    let change = run(
        &mut engine,
        "cursor.set_all",
        json!({
            "view": view,
            "cursors": [caret((0, 1)), cursor((1, 0), (1, 2))],
            "primary": 1,
        }),
    );
    // The answer every cursor command gives.
    assert_eq!(change["view"], json!(view));
    assert_eq!(change["cursors"], json!(2));
    assert_eq!(change["caret"], json!({"line": 1, "column": 2}));
    assert_eq!(change["selection"], json!({"start": 4, "end": 6}));
    assert_eq!(change["changed"], json!(false));
    assert_eq!(change["revision"], before["revision"], "no text changed");

    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 1), (0, 1)), ((1, 0), (1, 2))], 1)
    );

    // And they are cursors like any others: typing goes in at each.
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "X"}),
    );
    assert_eq!(text(&mut engine, doc), "oXne\nXo\nthree");
}

#[test]
fn the_primary_is_the_first_cursor_unless_another_is_named() {
    let mut engine = Engine::new();
    let (_, view) = document(&mut engine, "one\ntwo\nthree");
    let change = run(
        &mut engine,
        "cursor.set_all",
        json!({"view": view, "cursors": [caret((2, 1)), caret((0, 0))]}),
    );
    assert_eq!(change["caret"], json!({"line": 2, "column": 1}));
    // Listed in the order of the text, so the primary is now the second.
    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 0), (0, 0)), ((2, 1), (2, 1))], 1)
    );
}

#[test]
fn a_backward_selection_can_be_set() {
    let mut engine = Engine::new();
    let (doc, view) = document(&mut engine, "one two");
    run(
        &mut engine,
        "cursor.set_all",
        json!({"view": view, "cursors": [cursor((0, 7), (0, 4))]}),
    );
    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 7), (0, 4))], 0)
    );
    // Extending moves the caret's end, not the anchor's.
    run(
        &mut engine,
        "cursor.move",
        json!({"view": view, "motion": "left", "extend": true}),
    );
    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 7), (0, 3))], 0)
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": ""}),
    );
    assert_eq!(text(&mut engine, doc), "one");
}

#[test]
fn cursors_that_overlap_become_one() {
    let mut engine = Engine::new();
    let (_, view) = document(&mut engine, "one\ntwo words\nthree");
    run(
        &mut engine,
        "cursor.set_all",
        json!({
            "view": view,
            "cursors": [
                cursor((1, 2), (1, 6)),
                caret((0, 0)),
                cursor((1, 0), (1, 3)),
                caret((1, 5)),
            ],
            "primary": 3,
        }),
    );
    let (cursors, primary) = list(&mut engine, json!({"view": view}));
    assert_eq!(cursors.len(), 2, "{cursors:?}");
    assert_eq!(cursors[0], ((0, 0), (0, 0)));
    let (anchor, head) = cursors[1];
    assert_eq!(
        (anchor.min(head), anchor.max(head)),
        ((1, 0), (1, 6)),
        "one selection over everything the three covered"
    );
    assert_eq!(primary, 1, "the primary went into the merged selection");
}

#[test]
fn a_position_outside_the_text_is_brought_inside() {
    let mut engine = Engine::new();
    let (_, view) = document(&mut engine, "one\ntwo\nthree");
    run(
        &mut engine,
        "cursor.set_all",
        json!({"view": view, "cursors": [caret((0, 99)), caret((99, 0))]}),
    );
    assert_eq!(
        list(&mut engine, json!({"view": view})).0,
        vec![((0, 3), (0, 3)), ((2, 5), (2, 5))],
        "the end of the line, and the end of the text"
    );
}

#[test]
fn set_all_needs_a_cursor_and_a_primary_among_them() {
    let mut engine = Engine::new();
    let (_, view) = document(&mut engine, "one");
    assert_eq!(
        fails(
            &mut engine,
            "cursor.set_all",
            json!({"view": view, "cursors": []})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(
            &mut engine,
            "cursor.set_all",
            json!({"view": view, "cursors": [caret((0, 1))], "primary": 1})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(&mut engine, "cursor.set_all", json!({"view": view})),
        "bad_arguments"
    );
    // A refused command moved nothing.
    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 0), (0, 0))], 0)
    );
}

#[test]
fn each_view_has_its_own_cursors() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "one\ntwo\nthree");
    let second = run(&mut engine, "view.open", json!({"view": first}))["view"]
        .as_u64()
        .expect("a view");

    run(
        &mut engine,
        "cursor.set_all",
        json!({"view": second, "cursors": [caret((1, 1)), caret((2, 2))]}),
    );
    assert_eq!(
        list(&mut engine, json!({"view": second})).0,
        vec![((1, 1), (1, 1)), ((2, 2), (2, 2))]
    );
    assert_eq!(
        list(&mut engine, json!({"view": first})),
        (vec![((0, 0), (0, 0))], 0),
        "the other view's cursor stayed"
    );
    assert_eq!(
        list(&mut engine, json!({"doc": doc})),
        (vec![((0, 0), (0, 0))], 0),
        "and the document alone still means its first view"
    );
}

#[test]
fn listing_and_setting_need_a_document_or_view_that_is_open() {
    let mut engine = Engine::new();
    let (doc, _) = document(&mut engine, "one");
    assert_eq!(
        fails(&mut engine, "cursor.list", json!({"doc": doc + 100})),
        "no_such_document"
    );
    assert_eq!(
        fails(&mut engine, "cursor.list", json!({"view": doc + 100})),
        "no_such_view"
    );
    assert_eq!(
        fails(
            &mut engine,
            "cursor.set_all",
            json!({"view": doc + 100, "cursors": [caret((0, 0))]})
        ),
        "no_such_view"
    );
}

#[test]
fn both_commands_are_listed() {
    let mut engine = Engine::new();
    let listed = run(&mut engine, "commands.list", json!({}));
    let names: Vec<&str> = listed
        .as_array()
        .expect("a list")
        .iter()
        .map(|command| command["name"].as_str().expect("a name"))
        .collect();
    assert!(names.contains(&"cursor.list"), "{names:?}");
    assert!(names.contains(&"cursor.set_all"), "{names:?}");
}

#[test]
fn a_position_inside_a_character_is_the_characters_start() {
    let mut engine = Engine::new();
    // a(0) emoji(1,2) b(3): column 2 is the second half of the emoji.
    let (_, view) = document(&mut engine, "a\u{1F600}b");
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 2}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 1}));
    run(
        &mut engine,
        "cursor.set_all",
        json!({"view": view, "cursors": [cursor((0, 2), (0, 3))]}),
    );
    assert_eq!(
        list(&mut engine, json!({"view": view})),
        (vec![((0, 1), (0, 3))], 0)
    );

    // e, a combining accent, x: between the letter and its accent is
    // not a place either.
    let (_, view) = document(&mut engine, "e\u{301}x");
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 1}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 0}));
    // And a place that is one stays where it is.
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 2}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 2}));
}
