//! Deleting from each caret to a place the shell names.
//!
//! The engine deletes to the start or end of a line. A wrapped line has
//! rows, which only the shell can measure, so for those the shell says
//! where each caret's deletion stops (`edit.delete_to`): the start or
//! end of its row. The rest is the engine's deletion as ever: a cursor
//! with a selection deletes that, a caret already at its stopping place
//! deletes one character, it is one step to undo, and undo puts the
//! carets back.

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

/// A new document holding `text`, through its first view.
fn document(engine: &mut Engine, text: &str) -> u64 {
    let info = run(engine, "doc.new", json!({}));
    let view = info["view"].as_u64().expect("a view");
    run(engine, "edit.insert", json!({"view": view, "text": text}));
    view
}

fn text(engine: &mut Engine, view: u64) -> String {
    run(
        engine,
        "doc.text",
        json!({"view": view, "start": 0, "end": 1_000_000}),
    )
    .as_str()
    .expect("text")
    .to_owned()
}

fn at(line: u64, column: u64) -> Value {
    json!({"line": line, "column": column})
}

fn caret(line: u64, column: u64) -> Value {
    json!({"anchor": at(line, column), "head": at(line, column)})
}

/// Puts carets at `carets`, each a (line, column).
fn place(engine: &mut Engine, view: u64, carets: &[(u64, u64)]) {
    let cursors: Vec<Value> = carets
        .iter()
        .map(|&(line, column)| caret(line, column))
        .collect();
    run(
        engine,
        "cursor.set_all",
        json!({"view": view, "cursors": cursors}),
    );
}

/// Where every cursor's caret is, as (line, column), and whether any
/// has something selected.
fn carets(engine: &mut Engine, view: u64) -> (Vec<(u64, u64)>, bool) {
    let listed = run(engine, "cursor.list", json!({"view": view}));
    let mut selecting = false;
    let places = listed["cursors"]
        .as_array()
        .expect("cursors")
        .iter()
        .map(|cursor| {
            selecting |= cursor["anchor"] != cursor["head"];
            (
                cursor["head"]["line"].as_u64().expect("a line"),
                cursor["head"]["column"].as_u64().expect("a column"),
            )
        })
        .collect();
    (places, selecting)
}

#[test]
fn each_caret_deletes_back_to_its_place() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two\nthree four");
    place(&mut engine, view, &[(0, 7), (1, 10)]);
    let change = run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 4), at(1, 6)], "direction": "backward"}),
    );
    assert_eq!(change["changed"], json!(true));
    assert_eq!(text(&mut engine, view), "one \nthree ");
    assert_eq!(carets(&mut engine, view), (vec![(0, 4), (1, 6)], false));
}

#[test]
fn or_forward_to_it() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two\nthree four");
    place(&mut engine, view, &[(0, 0), (1, 6)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 4), at(1, 10)], "direction": "forward"}),
    );
    assert_eq!(text(&mut engine, view), "two\nthree ");
    assert_eq!(carets(&mut engine, view), (vec![(0, 0), (1, 6)], false));
}

#[test]
fn a_cursor_with_a_selection_deletes_the_selection() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two\nthree four");
    run(
        &mut engine,
        "cursor.set_all",
        json!({"view": view, "cursors": [
            {"anchor": at(0, 0), "head": at(0, 3)},
            caret(1, 10),
        ]}),
    );
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 7), at(1, 6)], "direction": "backward"}),
    );
    assert_eq!(text(&mut engine, view), " two\nthree ");
}

#[test]
fn a_caret_already_at_its_place_deletes_one_character() {
    let mut engine = Engine::new();
    // Backward at the start of a line takes the line break before it.
    let view = document(&mut engine, "one\ntwo");
    place(&mut engine, view, &[(1, 0)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(1, 0)], "direction": "backward"}),
    );
    assert_eq!(text(&mut engine, view), "onetwo");
    assert_eq!(carets(&mut engine, view).0, vec![(0, 3)]);

    // Forward at the end of a line takes the line break after it.
    let view = document(&mut engine, "one\ntwo");
    place(&mut engine, view, &[(0, 3)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 3)], "direction": "forward"}),
    );
    assert_eq!(text(&mut engine, view), "onetwo");

    // And a character is a whole one: both halves of the emoji go.
    let view = document(&mut engine, "a\u{1F600}b");
    place(&mut engine, view, &[(0, 3)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 3)], "direction": "backward"}),
    );
    assert_eq!(text(&mut engine, view), "ab");
}

#[test]
fn at_the_edge_of_the_text_there_is_nothing_to_delete() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one");
    place(&mut engine, view, &[(0, 0)]);
    let change = run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 0)], "direction": "backward"}),
    );
    assert_eq!(change["changed"], json!(false));
    assert_eq!(text(&mut engine, view), "one");
}

#[test]
fn carets_that_reach_for_the_same_text_delete_it_once() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two three");
    place(&mut engine, view, &[(0, 3), (0, 7)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 0), at(0, 0)], "direction": "backward"}),
    );
    assert_eq!(text(&mut engine, view), " three");
    assert_eq!(carets(&mut engine, view).0, vec![(0, 0)]);
}

#[test]
fn it_is_one_step_to_undo_and_the_carets_come_back() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two\nthree four");
    place(&mut engine, view, &[(0, 7), (1, 10)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 4), at(1, 6)], "direction": "backward"}),
    );
    run(&mut engine, "edit.undo", json!({"view": view}));
    assert_eq!(text(&mut engine, view), "one two\nthree four");
    assert_eq!(
        carets(&mut engine, view),
        (vec![(0, 7), (1, 10)], false),
        "carets, where they were, with nothing selected"
    );
}

#[test]
fn a_place_outside_the_text_is_brought_inside() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two\nthree");
    place(&mut engine, view, &[(0, 4)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": view, "to": [at(0, 99)], "direction": "forward"}),
    );
    assert_eq!(text(&mut engine, view), "one \nthree");
}

#[test]
fn every_cursor_needs_a_place_and_the_direction_a_name() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two\nthree four");
    place(&mut engine, view, &[(0, 7), (1, 10)]);
    for args in [
        json!({"view": view, "to": [at(0, 4)], "direction": "backward"}),
        json!({"view": view, "to": [at(0, 4), at(1, 6), at(1, 0)], "direction": "backward"}),
        json!({"view": view, "to": [at(0, 4), at(1, 6)], "direction": "sideways"}),
        json!({"view": view, "to": [at(0, 4), at(1, 6)]}),
        json!({"view": view, "direction": "backward"}),
    ] {
        assert_eq!(fails(&mut engine, "edit.delete_to", args), "bad_arguments");
    }
    assert_eq!(
        text(&mut engine, view),
        "one two\nthree four",
        "nothing was deleted"
    );
    assert_eq!(
        fails(
            &mut engine,
            "edit.delete_to",
            json!({"view": view + 100, "to": [at(0, 0)], "direction": "backward"})
        ),
        "no_such_view"
    );
}

#[test]
fn it_is_for_one_view_and_the_others_cursors_follow_the_text() {
    let mut engine = Engine::new();
    let first = document(&mut engine, "one two\nthree four");
    let second = run(&mut engine, "view.open", json!({"view": first}))["view"]
        .as_u64()
        .expect("a view");
    place(&mut engine, first, &[(0, 7)]);
    place(&mut engine, second, &[(1, 5)]);
    run(
        &mut engine,
        "edit.delete_to",
        json!({"view": first, "to": [at(0, 0)], "direction": "backward"}),
    );
    assert_eq!(text(&mut engine, first), "\nthree four");
    assert_eq!(carets(&mut engine, second).0, vec![(1, 5)]);
}

#[test]
fn the_command_is_listed() {
    let mut engine = Engine::new();
    let listed = run(&mut engine, "commands.list", json!({}));
    let names: Vec<&str> = listed
        .as_array()
        .expect("a list")
        .iter()
        .map(|command| command["name"].as_str().expect("a name"))
        .collect();
    assert!(names.contains(&"edit.delete_to"), "{names:?}");
}
