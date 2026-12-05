//! The outline: what a file defines, in order, with what is inside
//! what. It comes from the pack's tags query, so a language with none
//! has no outline, and it is what Go to Symbol lists.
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

/// The outline of `text` as `language`: each symbol's name, kind,
/// depth, line and column.
fn outline(text: &str, language: Option<&str>) -> Vec<(String, String, u64, u64, u64)> {
    let mut engine = engine();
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
    run(&mut engine, "syntax.outline", json!({"view": view}))["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|symbol| {
            (
                symbol["name"].as_str().unwrap().to_owned(),
                symbol["kind"].as_str().unwrap().to_owned(),
                symbol["depth"].as_u64().unwrap(),
                symbol["line"].as_u64().unwrap(),
                symbol["column"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn entry(
    name: &str,
    kind: &str,
    depth: u64,
    line: u64,
    column: u64,
) -> (String, String, u64, u64, u64) {
    (name.to_owned(), kind.to_owned(), depth, line, column)
}

const PYTHON: &str = "import os

class Greeter:
    def greet(self):
        def inner():
            pass
        return inner

def main():
    Greeter().greet()
";

#[test]
fn python_s_classes_and_functions_are_listed_with_what_is_inside_what() {
    assert_eq!(
        outline(PYTHON, Some("python")),
        vec![
            entry("Greeter", "class", 0, 2, 6),
            entry("greet", "function", 1, 3, 8),
            entry("inner", "function", 2, 4, 12),
            entry("main", "function", 0, 8, 4),
        ]
    );
}

#[test]
fn each_thing_says_where_all_of_it_starts_and_ends() {
    let mut engine = engine();
    let view = run(&mut engine, "doc.new", json!({"text": PYTHON}))["view"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "doc.set_language",
        json!({"view": view, "language": "python"}),
    );
    let symbols = run(&mut engine, "syntax.outline", json!({"view": view}))["symbols"].clone();
    let extents: Vec<(&str, Value, Value)> = symbols
        .as_array()
        .unwrap()
        .iter()
        .map(|symbol| {
            (
                symbol["name"].as_str().unwrap(),
                symbol["start"].clone(),
                symbol["end"].clone(),
            )
        })
        .collect();
    let at = |line: u64, column: u64| json!({"line": line, "column": column});
    assert_eq!(
        extents,
        vec![
            ("Greeter", at(2, 0), at(6, 20)),
            ("greet", at(3, 4), at(6, 20)),
            ("inner", at(4, 8), at(5, 16)),
            ("main", at(8, 0), at(9, 21)),
        ]
    );
}

#[test]
fn a_name_s_place_is_in_utf16_columns() {
    // An e with an acute is two bytes and one column; the clef is four
    // bytes and two columns.
    let text = "x = '\u{e9}\u{1d11e}'; y = 2\n";
    let found = outline(text, Some("python"));
    assert_eq!(
        found,
        vec![
            entry("x", "constant", 0, 0, 0),
            entry("y", "constant", 0, 0, 11),
        ]
    );
}

#[test]
fn markdown_s_headings_are_its_outline() {
    let text =
        "# Drift\n\nAn editor.\n\n## Install\n\n### On a Mac\n\ntext\n\n## Use\n\nSetext\n======\n";
    assert_eq!(
        outline(text, Some("markdown")),
        vec![
            entry("Drift", "heading", 0, 0, 2),
            entry("Install", "heading", 1, 4, 3),
            entry("On a Mac", "heading", 2, 6, 4),
            entry("Use", "heading", 1, 10, 3),
            entry("Setext", "heading", 0, 12, 0),
        ]
    );
}

#[test]
fn rust_s_types_and_functions_are_listed() {
    let text = "struct Point { x: f64 }\n\nimpl Point {\n    fn norm(&self) -> f64 { self.x }\n}\n\nfn main() {}\n";
    let found = outline(text, Some("rust"));
    let names: Vec<(&str, u64)> = found
        .iter()
        .map(|(name, _, _, line, _)| (name.as_str(), *line))
        .collect();
    assert_eq!(
        names,
        vec![("Point", 0), ("Point", 2), ("norm", 3), ("main", 6)]
    );
}

#[test]
fn a_rust_impl_block_is_in_the_outline_with_its_methods_under_it() {
    let text = "struct Point<T> { x: T }

impl<T> Point<T> {
    fn norm(&self) {}
}

impl Default for Point<u8> {
    fn default() -> Self { todo!() }
}
";
    assert_eq!(
        outline(text, Some("rust")),
        vec![
            entry("Point", "class", 0, 0, 7),
            entry("Point<T>", "implementation", 0, 2, 8),
            entry("norm", "method", 1, 3, 7),
            entry("Point<u8>", "implementation", 0, 6, 17),
            entry("default", "method", 1, 7, 7),
        ]
    );
}

#[test]
fn a_language_whose_pack_names_nothing_has_no_outline() {
    assert_eq!(outline("{\"a\": 1}\n", Some("json")), vec![]);
}

#[test]
fn text_in_no_language_has_no_outline() {
    assert_eq!(outline("def f(): pass\n", None), vec![]);
}

#[test]
fn the_outline_follows_the_text() {
    let mut engine = engine();
    let view = run(&mut engine, "doc.new", json!({"text": "def one(): pass\n"}))["view"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "doc.set_language",
        json!({"view": view, "language": "python"}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 0}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "def two(): pass\n"}),
    );
    let names: Vec<String> = run(&mut engine, "syntax.outline", json!({"view": view}))["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|symbol| symbol["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, vec!["one", "two"]);
}

#[test]
fn the_outline_says_whether_a_parse_is_still_owed() {
    let mut engine = engine();
    let view = run(&mut engine, "doc.new", json!({"text": PYTHON}))["view"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "doc.set_language",
        json!({"view": view, "language": "python"}),
    );
    let answer = run(&mut engine, "syntax.outline", json!({"view": view}));
    assert_eq!(
        answer["pending"],
        json!(false),
        "a small text is parsed at once"
    );

    // A text too large to parse while typing is parsed elsewhere, and
    // until then its outline is from the tree before the edit.
    let large = "def f():\n    pass\n".repeat(20_000);
    assert!(large.len() > drift_kernel::PARSE_NOW_BYTES);
    let view = run(&mut engine, "doc.new", json!({"text": large}))["view"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "doc.set_language",
        json!({"view": view, "language": "python"}),
    );
    run(&mut engine, "syntax.wait", json!({"view": view}));
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "def g(): pass\n"}),
    );
    let answer = run(&mut engine, "syntax.outline", json!({"view": view}));
    assert_eq!(answer["pending"], json!(true), "just after an edit");
    run(&mut engine, "syntax.wait", json!({"view": view}));
    let answer = run(&mut engine, "syntax.outline", json!({"view": view}));
    assert_eq!(answer["pending"], json!(false));
    assert_eq!(answer["symbols"][0]["name"], json!("g"));
}
