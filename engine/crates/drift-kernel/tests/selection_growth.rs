//! Expand Selection and Shrink Selection. Each cursor's selection grows
//! to the next larger thing the language sees around it: the name, the
//! arguments it is one of, the call, the statement, and so on out to
//! the whole text. Shrinking goes back the way it came. Text in no
//! language grows by word, line, and everything.
//!
//! These need the packs' grammars built: `make grammars`.

use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn engine() -> Engine {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    engine
}

/// A new document of `text`, in `language` if one is named, with a
/// caret at `line` and `column`.
fn document(
    engine: &mut Engine,
    text: &str,
    language: Option<&str>,
    line: u64,
    column: u64,
) -> u64 {
    let view = run(engine, "doc.new", json!({"text": text}))["view"]
        .as_u64()
        .unwrap();
    if let Some(language) = language {
        run(
            engine,
            "doc.set_language",
            json!({"view": view, "language": language}),
        );
    }
    run(
        engine,
        "cursor.set",
        json!({"view": view, "line": line, "column": column}),
    );
    view
}

fn selected(engine: &mut Engine, view: u64) -> Vec<String> {
    run(engine, "doc.selected_text", json!({"view": view}))
        .as_array()
        .unwrap()
        .iter()
        .map(|text| text.as_str().unwrap().to_owned())
        .collect()
}

fn expand(engine: &mut Engine, view: u64) -> Value {
    run(engine, "selection.expand", json!({"view": view}))
}

fn shrink(engine: &mut Engine, view: u64) -> Value {
    run(engine, "selection.shrink", json!({"view": view}))
}

const PYTHON: &str = "x = foo(bar, 42)\ny = 2\n";

#[test]
fn a_selection_grows_through_what_the_language_sees_around_it() {
    let mut engine = engine();
    let view = document(&mut engine, PYTHON, Some("python"), 0, 9);
    let mut steps = Vec::new();
    for _ in 0..5 {
        expand(&mut engine, view);
        steps.push(selected(&mut engine, view).join("|"));
    }
    assert_eq!(
        steps,
        vec![
            "bar",
            "(bar, 42)",
            "foo(bar, 42)",
            "x = foo(bar, 42)",
            "x = foo(bar, 42)\ny = 2\n",
        ]
    );
    // There is nothing larger than everything.
    let change = expand(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec![PYTHON]);
    assert_eq!(change["changed"], json!(false));
}

#[test]
fn shrinking_goes_back_the_way_it_came() {
    let mut engine = engine();
    let view = document(&mut engine, PYTHON, Some("python"), 0, 9);
    for _ in 0..3 {
        expand(&mut engine, view);
    }
    assert_eq!(selected(&mut engine, view), vec!["foo(bar, 42)"]);
    shrink(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["(bar, 42)"]);
    shrink(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["bar"]);
    let change = shrink(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec![""]);
    assert_eq!(
        change["caret"],
        json!({"line": 0, "column": 9}),
        "the caret is back where it was"
    );
    // And no further.
    shrink(&mut engine, view);
    assert_eq!(change["caret"], json!({"line": 0, "column": 9}));
    assert_eq!(selected(&mut engine, view), vec![""]);
}

#[test]
fn moving_the_cursor_forgets_the_way_back() {
    let mut engine = engine();
    let view = document(&mut engine, PYTHON, Some("python"), 0, 9);
    expand(&mut engine, view);
    expand(&mut engine, view);
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 0}),
    );
    shrink(&mut engine, view);
    assert_eq!(
        selected(&mut engine, view),
        vec![""],
        "nothing to go back to"
    );
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["caret"],
        json!({"line": 1, "column": 0})
    );
}

#[test]
fn a_selection_made_by_hand_grows_to_what_holds_it() {
    let mut engine = engine();
    let view = document(&mut engine, PYTHON, Some("python"), 0, 0);
    // "ar, 4": parts of two arguments.
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": view, "start": 9, "end": 14}),
    );
    expand(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["(bar, 42)"]);
}

#[test]
fn every_cursor_grows() {
    let mut engine = engine();
    let view = document(&mut engine, PYTHON, Some("python"), 0, 9);
    run(
        &mut engine,
        "cursor.add",
        json!({"view": view, "line": 1, "column": 4}),
    );
    expand(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["bar", "2"]);
    expand(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["(bar, 42)", "y = 2"]);
    shrink(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["bar", "2"]);
}

#[test]
fn text_in_no_language_grows_by_word_line_and_everything() {
    let mut engine = engine();
    let view = document(&mut engine, "one two three\nfour\n", None, 0, 5);
    let mut steps = Vec::new();
    for _ in 0..4 {
        expand(&mut engine, view);
        steps.push(selected(&mut engine, view).join("|"));
    }
    assert_eq!(
        steps,
        vec![
            "two",
            "one two three",
            "one two three\nfour\n",
            "one two three\nfour\n",
        ]
    );
    shrink(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["one two three"]);
}

#[test]
fn each_view_grows_its_own_selection() {
    let mut engine = engine();
    let view = document(&mut engine, PYTHON, Some("python"), 0, 9);
    let other = run(&mut engine, "view.open", json!({"view": view}))["view"]
        .as_u64()
        .unwrap();
    expand(&mut engine, view);
    assert_eq!(selected(&mut engine, view), vec!["bar"]);
    assert_eq!(selected(&mut engine, other), vec![""]);
    // The other view growing is not this one's way back.
    expand(&mut engine, other);
    shrink(&mut engine, view);
    assert_eq!(selected(&mut engine, other), vec!["bar"]);
}
