//! Editing that knows the language: Toggle Comment uses the language's
//! comment sign, and Return goes one level in after what the language
//! says opens a block, but not inside a comment or a string.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn engine() -> Engine {
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root().join("packs"), "grammars": root().join("build/grammars")}),
    );
    engine
}

/// A file named `name` holding `text`, open, with its caret at the end
/// of line `line`. The folder goes when the test does.
struct Open {
    folder: PathBuf,
    view: u64,
}

impl Open {
    fn new(engine: &mut Engine, name: &str, text: &str, line: u64) -> Self {
        let folder = std::env::temp_dir().join(format!(
            "drift-editing-{}-{:?}-{name}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), text).unwrap();
        let view = run(engine, "doc.open", json!({"path": folder.join(name)}))["view"]
            .as_u64()
            .unwrap();
        let length = text
            .lines()
            .nth(line as usize)
            .map_or(0, |line| line.encode_utf16().count());
        run(
            engine,
            "cursor.set",
            json!({"view": view, "line": line, "column": length}),
        );
        Self { folder, view }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn lines(engine: &Engine, view: u64) -> Vec<String> {
    let viewport = engine.viewport(view, 0, 100).unwrap();
    viewport
        .lines
        .iter()
        .map(|line| viewport.text(line).to_owned())
        .collect()
}

#[test]
fn toggle_comment_uses_the_language_s_sign() {
    let mut engine = engine();
    let python = Open::new(&mut engine, "a.py", "x = 1\ny = 2\n", 0);
    let change = run(
        &mut engine,
        "edit.toggle_comment",
        json!({"view": python.view}),
    );
    assert_eq!(change["changed"], json!(true));
    assert_eq!(lines(&engine, python.view)[..2], ["# x = 1", "y = 2"]);
    run(
        &mut engine,
        "edit.toggle_comment",
        json!({"view": python.view}),
    );
    assert_eq!(lines(&engine, python.view)[..2], ["x = 1", "y = 2"]);

    let rust = Open::new(&mut engine, "a.rs", "let x = 1;\n", 0);
    run(
        &mut engine,
        "edit.toggle_comment",
        json!({"view": rust.view}),
    );
    assert_eq!(lines(&engine, rust.view)[0], "// let x = 1;");

    let css = Open::new(&mut engine, "a.css", "a { color: red; }\n", 0);
    run(
        &mut engine,
        "edit.toggle_comment",
        json!({"view": css.view}),
    );
    assert_eq!(lines(&engine, css.view)[0], "/* a { color: red; } */");
}

#[test]
fn toggle_comment_colors_the_line_as_a_comment_at_once() {
    let mut engine = engine();
    let python = Open::new(&mut engine, "a.py", "import os\n", 0);
    run(
        &mut engine,
        "edit.toggle_comment",
        json!({"view": python.view}),
    );
    let viewport = engine.viewport(python.view, 0, 1).unwrap();
    let styles = viewport.styles(&viewport.lines[0]);
    assert_eq!(styles.len(), 1);
    assert_eq!(drift_kernel::roles()[styles[0].role as usize], "comment");
    assert_eq!((styles[0].start, styles[0].end), (0, 11));
}

#[test]
fn text_in_no_language_has_no_comment_to_toggle() {
    let mut engine = engine();
    let plain = Open::new(&mut engine, "notes.xyz", "x = 1\n", 0);
    let change = run(
        &mut engine,
        "edit.toggle_comment",
        json!({"view": plain.view}),
    );
    assert_eq!(change["changed"], json!(false));
    assert_eq!(lines(&engine, plain.view)[0], "x = 1");
}

#[test]
fn return_goes_one_level_in_after_what_the_language_says_opens_a_block() {
    let mut engine = engine();
    let python = Open::new(&mut engine, "a.py", "def f():\n", 0);
    let change = run(&mut engine, "edit.newline", json!({"view": python.view}));
    assert_eq!(lines(&engine, python.view)[..2], ["def f():", "    "]);
    assert_eq!(change["caret"], json!({"line": 1, "column": 4}));

    // A colon opens nothing in Rust, and a brace does anywhere.
    let rust = Open::new(&mut engine, "a.rs", "let x: u8\nfn f() {\n", 0);
    let change = run(&mut engine, "edit.newline", json!({"view": rust.view}));
    assert_eq!(change["caret"], json!({"line": 1, "column": 0}));
    run(
        &mut engine,
        "cursor.set",
        json!({"view": rust.view, "line": 2, "column": 8}),
    );
    let change = run(&mut engine, "edit.newline", json!({"view": rust.view}));
    assert_eq!(change["caret"], json!({"line": 3, "column": 4}));
}

#[test]
fn return_between_brackets_puts_the_closing_one_on_its_own_line() {
    let mut engine = engine();
    let rust = Open::new(&mut engine, "a.rs", "fn f() {}\n", 0);
    run(
        &mut engine,
        "cursor.set",
        json!({"view": rust.view, "line": 0, "column": 8}),
    );
    let change = run(&mut engine, "edit.newline", json!({"view": rust.view}));
    assert_eq!(lines(&engine, rust.view)[..3], ["fn f() {", "    ", "}"]);
    assert_eq!(change["caret"], json!({"line": 1, "column": 4}));
}

#[test]
fn nothing_opens_a_block_inside_a_comment_or_a_string() {
    let mut engine = engine();
    let python = Open::new(&mut engine, "a.py", "# note:\nx = \"(\"\n", 0);
    let change = run(&mut engine, "edit.newline", json!({"view": python.view}));
    assert_eq!(
        change["caret"],
        json!({"line": 1, "column": 0}),
        "after a comment"
    );
    // Line 2 now, with the caret after the bracket inside the string.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": python.view, "line": 2, "column": 6}),
    );
    let change = run(&mut engine, "edit.newline", json!({"view": python.view}));
    assert_eq!(
        change["caret"],
        json!({"line": 3, "column": 0}),
        "inside a string"
    );
}

#[test]
fn text_in_no_language_still_goes_in_after_a_bracket() {
    let mut engine = engine();
    let plain = Open::new(&mut engine, "notes.xyz", "list {\nsay \"{\"\n# so {\n", 0);
    let change = run(&mut engine, "edit.newline", json!({"view": plain.view}));
    assert_eq!(change["caret"], json!({"line": 1, "column": 4}));
    // What is code is judged by the rules any text is colored by: text
    // in quotes is not, and neither is a comment.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": plain.view, "line": 2, "column": 6}),
    );
    let change = run(&mut engine, "edit.newline", json!({"view": plain.view}));
    assert_eq!(
        change["caret"],
        json!({"line": 3, "column": 0}),
        "inside a string"
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": plain.view, "line": 4, "column": 6}),
    );
    let change = run(&mut engine, "edit.newline", json!({"view": plain.view}));
    assert_eq!(
        change["caret"],
        json!({"line": 5, "column": 0}),
        "after a comment"
    );
}
