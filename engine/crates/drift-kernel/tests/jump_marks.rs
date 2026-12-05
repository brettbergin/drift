//! Marks: places in a document that stay on their text through every
//! edit, for something outside the engine to come back to. The jump
//! list keeps one for each place Back can go.
//!
//! A place is written here as (line, column), both from 0.

use std::fs;
use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

const SOURCE: &str = "one\ntwo\nthree\nfour\n";

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// An engine with `text` open, and its document and view.
fn open(text: &str) -> (Engine, u64, u64) {
    let mut engine = Engine::new();
    let made = run(&mut engine, "doc.new", json!({"text": text}));
    let (doc, view) = (made["id"].as_u64().unwrap(), made["view"].as_u64().unwrap());
    (engine, doc, view)
}

fn mark(engine: &mut Engine, doc: u64, line: u64, column: u64) -> u64 {
    run(
        engine,
        "mark.set",
        json!({"doc": doc, "line": line, "column": column}),
    )["mark"]
        .as_u64()
        .expect("setting a mark answers with its number")
}

/// Where each of `marks` is now, in the order asked; None for one that
/// is gone.
fn places(engine: &mut Engine, doc: u64, marks: &[u64]) -> Vec<Option<(u64, u64)>> {
    let answer = run(engine, "mark.places", json!({"doc": doc, "marks": marks}));
    let found = answer["places"]
        .as_array()
        .unwrap_or_else(|| panic!("an answer lists places: {answer}"));
    marks
        .iter()
        .map(|mark| {
            found
                .iter()
                .find(|place| place["mark"].as_u64() == Some(*mark))
                .map(|place| {
                    (
                        place["line"].as_u64().unwrap(),
                        place["column"].as_u64().unwrap(),
                    )
                })
        })
        .collect()
}

fn insert(engine: &mut Engine, view: u64, line: u64, column: u64, text: &str) {
    run(
        engine,
        "cursor.set",
        json!({"view": view, "line": line, "column": column}),
    );
    run(engine, "edit.insert", json!({"view": view, "text": text}));
}

#[test]
fn a_mark_is_where_it_was_set() {
    let (mut engine, doc, _) = open(SOURCE);
    let first = mark(&mut engine, doc, 2, 3);
    let second = mark(&mut engine, doc, 0, 0);
    assert_ne!(first, second, "each mark has a number of its own");
    assert_eq!(
        places(&mut engine, doc, &[first, second]),
        [Some((2, 3)), Some((0, 0))]
    );
}

#[test]
fn lines_added_above_a_mark_move_it_down_with_its_text() {
    let (mut engine, doc, view) = open(SOURCE);
    let on_three = mark(&mut engine, doc, 2, 3);
    insert(&mut engine, view, 0, 0, "zero\nhalf\n");
    assert_eq!(places(&mut engine, doc, &[on_three]), [Some((4, 3))]);
}

#[test]
fn lines_removed_above_a_mark_move_it_up() {
    let (mut engine, doc, view) = open(SOURCE);
    let on_four = mark(&mut engine, doc, 3, 1);
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 0}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 2, "column": 0, "extend": true}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": ""}),
    );
    assert_eq!(places(&mut engine, doc, &[on_four]), [Some((1, 1))]);
}

#[test]
fn text_typed_ahead_of_a_mark_on_its_line_moves_it_along() {
    let (mut engine, doc, view) = open(SOURCE);
    let in_three = mark(&mut engine, doc, 2, 3);
    insert(&mut engine, view, 2, 0, "ab");
    assert_eq!(places(&mut engine, doc, &[in_three]), [Some((2, 5))]);
}

#[test]
fn what_is_changed_after_a_mark_leaves_it_alone() {
    let (mut engine, doc, view) = open(SOURCE);
    let in_two = mark(&mut engine, doc, 1, 1);
    insert(&mut engine, view, 3, 0, "more\n");
    insert(&mut engine, view, 1, 3, "!");
    assert_eq!(places(&mut engine, doc, &[in_two]), [Some((1, 1))]);
}

#[test]
fn lines_put_in_at_the_start_of_a_marked_line_go_above_the_mark() {
    // A line pasted where a line starts is above that line's text; a
    // mark at the start of the line stays with the text.
    let (mut engine, doc, view) = open(SOURCE);
    let at_three = mark(&mut engine, doc, 2, 0);
    insert(&mut engine, view, 2, 0, "pasted\n");
    assert_eq!(places(&mut engine, doc, &[at_three]), [Some((3, 0))]);
}

#[test]
fn a_new_line_made_at_the_end_of_a_marked_line_leaves_the_mark_on_its_line() {
    let (mut engine, doc, view) = open(SOURCE);
    let end_of_two = mark(&mut engine, doc, 1, 3);
    insert(&mut engine, view, 1, 3, "\nnew");
    assert_eq!(places(&mut engine, doc, &[end_of_two]), [Some((1, 3))]);
}

#[test]
fn a_mark_whose_text_is_deleted_is_where_the_text_was() {
    let (mut engine, doc, view) = open(SOURCE);
    let in_three = mark(&mut engine, doc, 2, 3);
    // From the start of `two` to the start of `four`.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 0}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 3, "column": 0, "extend": true}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": ""}),
    );
    assert_eq!(places(&mut engine, doc, &[in_three]), [Some((1, 0))]);
}

#[test]
fn undoing_an_edit_puts_a_mark_back() {
    let (mut engine, doc, view) = open(SOURCE);
    let on_three = mark(&mut engine, doc, 2, 3);
    insert(&mut engine, view, 0, 0, "zero\n");
    assert_eq!(places(&mut engine, doc, &[on_three]), [Some((3, 3))]);
    run(&mut engine, "edit.undo", json!({"view": view}));
    assert_eq!(places(&mut engine, doc, &[on_three]), [Some((2, 3))]);
}

#[test]
fn a_dropped_mark_is_gone_and_the_others_stay() {
    let (mut engine, doc, view) = open(SOURCE);
    let first = mark(&mut engine, doc, 1, 1);
    let second = mark(&mut engine, doc, 2, 2);
    let third = mark(&mut engine, doc, 3, 3);
    run(
        &mut engine,
        "mark.drop",
        json!({"doc": doc, "marks": [second, 9999]}),
    );
    insert(&mut engine, view, 0, 0, "zero\n");
    assert_eq!(
        places(&mut engine, doc, &[first, second, third]),
        [Some((2, 1)), None, Some((4, 3))]
    );
}

#[test]
fn a_mark_past_the_end_is_at_the_end() {
    let (mut engine, doc, _) = open("one\ntwo");
    let far = mark(&mut engine, doc, 40, 7);
    let wide = mark(&mut engine, doc, 0, 99);
    assert_eq!(
        places(&mut engine, doc, &[far, wide]),
        [Some((1, 3)), Some((0, 3))]
    );
}

#[test]
fn a_mark_counts_columns_as_the_editor_does() {
    // The face is two UTF-16 units and four bytes.
    let (mut engine, doc, view) = open("a\u{1F600}b\n");
    let after_face = mark(&mut engine, doc, 0, 3);
    insert(&mut engine, view, 0, 0, "\u{1F600}");
    assert_eq!(places(&mut engine, doc, &[after_face]), [Some((0, 5))]);
}

#[test]
fn a_mark_is_one_documents() {
    let (mut engine, doc, _) = open(SOURCE);
    let other = run(&mut engine, "doc.new", json!({"text": "elsewhere\n"}))["id"]
        .as_u64()
        .unwrap();
    let here = mark(&mut engine, doc, 1, 1);
    assert_eq!(places(&mut engine, other, &[here]), [None]);
}

#[test]
fn reading_the_file_again_loses_its_marks() {
    // The text read is other text: nothing says where in it a mark
    // would be. Whoever set one finds it gone and sets it again.
    let dir = std::env::temp_dir().join(format!("drift-marks-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create scratch directory");
    let path: PathBuf = dir.join("read-again.txt");
    fs::write(&path, SOURCE).unwrap();
    let mut engine = Engine::new();
    let opened = run(&mut engine, "doc.open", json!({"path": path}));
    let doc = opened["id"].as_u64().unwrap();
    let set = mark(&mut engine, doc, 2, 1);
    fs::write(&path, "other\ntext\n").unwrap();
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    assert_eq!(places(&mut engine, doc, &[set]), [None]);
    let again = mark(&mut engine, doc, 1, 1);
    assert_eq!(places(&mut engine, doc, &[again]), [Some((1, 1))]);
    let _ = fs::remove_dir_all(&dir);
}
