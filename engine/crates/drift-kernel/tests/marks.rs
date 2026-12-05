//! Marks: a line a program outside the engine has marked, with a note
//! and a colour, for a window to draw in its margin. A mark is whoever
//! set it's (`owner`), stays on its line's text through edits, and is
//! listed with the line it is on now.

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn fails(engine: &mut Engine, name: &str, args: Value) -> String {
    engine
        .run(name, args)
        .expect_err("it is refused")
        .code
        .to_string()
}

/// An engine with `text` in a document, the caret at its start.
fn open(text: &str) -> (Engine, u64) {
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.new", json!({}))["id"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": text}),
    );
    run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "document_start"}),
    );
    (engine, doc)
}

/// The marks of `doc` as (owner, line, note, color).
fn marks(engine: &mut Engine, doc: u64) -> Vec<(String, u64, String, String)> {
    run(engine, "marks.list", json!({"doc": doc}))["marks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mark| {
            (
                mark["owner"].as_str().unwrap().to_string(),
                mark["line"].as_u64().unwrap(),
                mark["note"].as_str().unwrap().to_string(),
                mark["color"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn mark(owner: &str, line: u64, note: &str, color: &str) -> (String, u64, String, String) {
    (owner.into(), line, note.into(), color.into())
}

#[test]
fn a_mark_is_listed_on_its_line_with_its_note_and_colour() {
    let (mut engine, doc) = open("one\ntwo\nthree\n");
    assert!(marks(&mut engine, doc).is_empty());
    let set = run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [
            {"line": 2, "note": "fix this", "color": "red"},
            {"line": 0},
        ]}),
    );
    assert_eq!(set["marks"], 2);
    // In the order of the lines; a mark with no colour is blue, and
    // one with no note says nothing.
    assert_eq!(
        marks(&mut engine, doc),
        vec![
            mark("todo", 0, "", "blue"),
            mark("todo", 2, "fix this", "red")
        ]
    );
}

#[test]
fn a_mark_stays_on_its_text_through_edits_above_it() {
    let (mut engine, doc) = open("one\ntwo\nthree\n");
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 1, "note": "two"}]}),
    );
    // Two lines typed above it: it is two lines further down.
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "zero\nhalf\n"}),
    );
    assert_eq!(
        marks(&mut engine, doc),
        vec![mark("todo", 3, "two", "blue")]
    );
    // And back where it was when that is undone.
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(
        marks(&mut engine, doc),
        vec![mark("todo", 1, "two", "blue")]
    );
}

#[test]
fn setting_marks_replaces_that_owners_and_nobody_elses() {
    let (mut engine, doc) = open("one\ntwo\nthree\n");
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 0}, {"line": 1}]}),
    );
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "lint", "marks": [{"line": 1, "color": "yellow"}]}),
    );
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 2}]}),
    );
    assert_eq!(
        marks(&mut engine, doc),
        vec![mark("lint", 1, "", "yellow"), mark("todo", 2, "", "blue")]
    );
    // None is none of that owner's.
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": []}),
    );
    assert_eq!(marks(&mut engine, doc), vec![mark("lint", 1, "", "yellow")]);
}

#[test]
fn a_mark_past_the_end_or_in_no_colour_there_is_is_refused() {
    let (mut engine, doc) = open("one\ntwo\n");
    assert_eq!(
        fails(
            &mut engine,
            "marks.set",
            json!({"doc": doc, "owner": "todo", "marks": [{"line": 9}]})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(
            &mut engine,
            "marks.set",
            json!({"doc": doc, "owner": "todo", "marks": [{"line": 0, "color": "mauve"}]})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(
            &mut engine,
            "marks.set",
            json!({"doc": 99, "owner": "todo", "marks": []})
        ),
        "no_such_document"
    );
    assert!(marks(&mut engine, doc).is_empty());
}
