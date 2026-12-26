//! Views: several sets of cursors on one document, one for each pane of a
//! split editor. A view has an id of its own. Commands that move cursors
//! or edit at them say which view they are for; one that names only the
//! document means the document's first view.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::{Engine, Viewport};
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "drift-kernel-views-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create scratch directory");
        Self(drift_buffer::file::real_path(&dir).expect("canonical scratch path"))
    }

    fn file(&self, name: &str, contents: &[u8]) -> String {
        let path = self.0.join(name);
        fs::write(&path, contents).expect("write fixture");
        path.to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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

/// Opens another view and returns its id.
fn split(engine: &mut Engine, from: Value) -> u64 {
    run(engine, "view.open", from)["view"]
        .as_u64()
        .expect("a view")
}

/// Where a view's primary caret is, as (line, column).
fn caret(engine: &mut Engine, view: u64) -> (u64, u64) {
    let state = run(engine, "view.state", json!({"view": view}));
    (
        state["caret"]["line"].as_u64().expect("a line"),
        state["caret"]["column"].as_u64().expect("a column"),
    )
}

fn place(engine: &mut Engine, view: u64, line: u64, column: u64) {
    run(
        engine,
        "cursor.set",
        json!({"view": view, "line": line, "column": column}),
    );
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

/// Every caret in a viewport as (line, column, primary).
fn carets(viewport: &Viewport) -> Vec<(u64, u32, bool)> {
    viewport
        .lines
        .iter()
        .enumerate()
        .flat_map(|(index, line)| {
            viewport.carets(line).iter().map(move |caret| {
                (
                    viewport.first_line + index as u64,
                    caret.column,
                    caret.primary,
                )
            })
        })
        .collect()
}

// MARK: Having views

#[test]
fn a_document_comes_with_a_view() {
    let mut engine = Engine::new();
    let (doc, view) = document(&mut engine, "one\ntwo");
    assert_ne!(view, doc, "a view's id is not its document's");

    let state = run(&mut engine, "view.state", json!({"view": view}));
    assert_eq!(state["view"], json!(view));
    assert_eq!(state["changed"], json!(false));
    assert_eq!(state["lines"], json!(2));
    assert_eq!(state["cursors"], json!(1));
    assert_eq!(state["caret"], json!({"line": 0, "column": 0}));
    assert_eq!(state["selection"], json!({"start": 0, "end": 0}));

    // Naming only the document means its first view.
    assert_eq!(run(&mut engine, "view.state", json!({"doc": doc})), state);
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["view"], json!(view));
    let change = run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
    assert_eq!(change["view"], json!(view));
}

#[test]
fn a_split_starts_where_the_view_it_came_from_is() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "one\ntwo");
    place(&mut engine, first, 1, 2);

    let opened = run(&mut engine, "view.open", json!({"doc": doc}));
    let second = opened["view"].as_u64().expect("a view");
    assert_ne!(second, first);
    assert_ne!(second, doc);
    assert_eq!(opened["caret"], json!({"line": 1, "column": 2}));
    assert_eq!(opened["changed"], json!(false));
    assert_eq!(caret(&mut engine, second), (1, 2));

    // A split of the second view copies the second view, selection and all.
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": second, "start": 0, "end": 3}),
    );
    let third = run(&mut engine, "view.open", json!({"view": second}));
    assert_eq!(third["selection"], json!({"start": 0, "end": 3}));
    assert_eq!(caret(&mut engine, first), (1, 2));
}

#[test]
fn every_id_is_its_own() {
    let mut engine = Engine::new();
    let mut ids = Vec::new();
    for _ in 0..3 {
        let (doc, view) = document(&mut engine, "");
        let more = split(&mut engine, json!({"view": view}));
        ids.extend([doc, view, more]);
    }
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "{ids:?}");
}

#[test]
fn the_view_commands_are_listed() {
    let mut engine = Engine::new();
    let listed = run(&mut engine, "commands.list", json!({}));
    let names: Vec<&str> = listed
        .as_array()
        .expect("a list")
        .iter()
        .map(|command| command["name"].as_str().expect("a name"))
        .collect();
    for expected in ["view.close", "view.open", "view.state"] {
        assert!(names.contains(&expected), "{expected} is not in {names:?}");
    }
}

// MARK: Cursors of their own

#[test]
fn each_view_has_its_own_cursors() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "one\ntwo");
    let second = split(&mut engine, json!({"doc": doc}));

    let moved = run(
        &mut engine,
        "cursor.move",
        json!({"view": second, "motion": "document_end"}),
    );
    assert_eq!(moved["view"], json!(second));
    assert_eq!(moved["caret"], json!({"line": 1, "column": 3}));
    assert_eq!(caret(&mut engine, first), (0, 0));

    run(&mut engine, "cursor.select_all", json!({"view": first}));
    assert_eq!(
        run(&mut engine, "doc.selected_text", json!({"view": first})),
        json!(["one\ntwo"])
    );
    assert_eq!(
        run(&mut engine, "doc.selected_text", json!({"view": second})),
        json!([""])
    );
    let info = run(&mut engine, "doc.info", json!({"view": second}));
    assert_eq!(info["id"], json!(doc));
    assert_eq!(info["view"], json!(second));
    assert_eq!(info["caret"], json!({"line": 1, "column": 3}));
    assert_eq!(info["selection"], json!({"start": 7, "end": 7}));
}

#[test]
fn a_command_that_names_only_the_document_uses_its_first_view() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "abc");
    let second = split(&mut engine, json!({"doc": doc}));
    place(&mut engine, second, 0, 3);

    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "X"}));
    assert_eq!(text(&mut engine, doc), "Xabc");
    assert_eq!(caret(&mut engine, first), (0, 1));
}

#[test]
fn typing_in_one_view_carries_the_other() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "abc");
    let second = split(&mut engine, json!({"doc": doc}));
    place(&mut engine, first, 0, 1);
    place(&mut engine, second, 0, 3);

    let typed = run(
        &mut engine,
        "edit.insert",
        json!({"view": second, "text": "X"}),
    );
    assert_eq!(typed["caret"], json!({"line": 0, "column": 4}));
    assert_eq!(text(&mut engine, doc), "abcX");
    assert_eq!(
        caret(&mut engine, first),
        (0, 1),
        "it was before the change"
    );

    run(
        &mut engine,
        "edit.insert",
        json!({"view": first, "text": "\n"}),
    );
    assert_eq!(text(&mut engine, doc), "a\nbcX");
    assert_eq!(caret(&mut engine, first), (1, 0));
    assert_eq!(
        caret(&mut engine, second),
        (1, 3),
        "it was after the change"
    );
}

#[test]
fn undo_from_another_view_shows_it_where_the_change_was() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "abc");
    let second = split(&mut engine, json!({"doc": doc}));
    place(&mut engine, first, 0, 2);
    place(&mut engine, second, 0, 0);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": first, "text": "X"}),
    );
    assert_eq!(text(&mut engine, doc), "abXc");

    let undone = run(&mut engine, "edit.undo", json!({"view": second}));
    assert_eq!(undone["changed"], json!(true));
    assert_eq!(undone["view"], json!(second));
    assert_eq!(undone["caret"], json!({"line": 0, "column": 2}));
    assert_eq!(text(&mut engine, doc), "abc");
    assert_eq!(caret(&mut engine, first), (0, 2));
}

#[test]
fn the_viewport_shows_a_views_own_cursors() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "one\ntwo\nthree");
    let second = split(&mut engine, json!({"doc": doc}));
    place(&mut engine, first, 0, 1);
    place(&mut engine, second, 2, 4);
    run(
        &mut engine,
        "cursor.add",
        json!({"view": second, "line": 1, "column": 0}),
    );

    let shown = engine.viewport(first, 0, 10).expect("the first view");
    assert_eq!(carets(&shown), vec![(0, 1, true)]);
    assert_eq!((shown.primary_line, shown.primary_column), (0, 1));

    let shown = engine.viewport(second, 0, 10).expect("the second view");
    assert_eq!(carets(&shown), vec![(1, 0, true), (2, 4, false)]);
    assert_eq!((shown.primary_line, shown.primary_column), (1, 0));
    assert_eq!(shown.total_lines, 3);

    // A document's id shows its first view.
    let shown = engine.viewport(doc, 0, 10).expect("the document");
    assert_eq!(carets(&shown), vec![(0, 1, true)]);
}

#[test]
fn a_selection_in_one_view_is_not_drawn_in_the_other() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "one\ntwo");
    let second = split(&mut engine, json!({"doc": doc}));
    run(&mut engine, "cursor.select_all", json!({"view": second}));

    let spans = |engine: &Engine, view: u64| -> usize {
        let shown = engine.viewport(view, 0, 10).expect("the view");
        shown
            .lines
            .iter()
            .map(|line| shown.selections(line).len())
            .sum()
    };
    assert_eq!(spans(&engine, first), 0);
    assert_eq!(spans(&engine, second), 2);
}

// MARK: Closing

#[test]
fn a_closed_view_is_gone() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "abc");
    let second = split(&mut engine, json!({"doc": doc}));

    assert_eq!(
        run(&mut engine, "view.close", json!({"view": second})),
        Value::Null
    );
    assert_eq!(
        fails(&mut engine, "view.state", json!({"view": second})),
        "no_such_view"
    );
    assert_eq!(
        fails(
            &mut engine,
            "edit.insert",
            json!({"view": second, "text": "x"})
        ),
        "no_such_view"
    );
    assert_eq!(
        fails(&mut engine, "view.close", json!({"view": second})),
        "no_such_view"
    );
    assert!(engine.viewport(second, 0, 1).is_none());
    // The document and its other view carry on.
    run(
        &mut engine,
        "edit.insert",
        json!({"view": first, "text": "x"}),
    );
    assert_eq!(text(&mut engine, doc), "xabc");
}

#[test]
fn when_the_first_view_closes_the_next_one_is_first() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "abc");
    let second = split(&mut engine, json!({"doc": doc}));
    place(&mut engine, second, 0, 3);

    run(&mut engine, "view.close", json!({"view": first}));
    let state = run(&mut engine, "view.state", json!({"doc": doc}));
    assert_eq!(state["view"], json!(second));
    assert_eq!(state["caret"], json!({"line": 0, "column": 3}));
    let shown = engine.viewport(doc, 0, 1).expect("the document");
    assert_eq!(carets(&shown), vec![(0, 3, true)]);
}

#[test]
fn a_documents_last_view_cannot_be_closed() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "abc");
    assert_eq!(
        fails(&mut engine, "view.close", json!({"view": first})),
        "last_view"
    );
    assert_eq!(caret(&mut engine, first), (0, 0));
    // Closing a view means saying which.
    assert_eq!(
        fails(&mut engine, "view.close", json!({"doc": doc})),
        "bad_arguments"
    );
}

#[test]
fn closing_a_document_closes_its_views() {
    let mut engine = Engine::new();
    let (doc, first) = document(&mut engine, "abc");
    let second = split(&mut engine, json!({"doc": doc}));
    run(&mut engine, "doc.close", json!({"doc": doc}));
    for view in [first, second] {
        assert_eq!(
            fails(&mut engine, "view.state", json!({"view": view})),
            "no_such_view"
        );
        assert!(engine.viewport(view, 0, 1).is_none());
    }
}

// MARK: Which document

#[test]
fn a_view_stands_for_its_document() {
    let scratch = Scratch::new();
    let path = scratch.file("notes.txt", b"one\n");
    let mut engine = Engine::new();
    let opened = run(&mut engine, "doc.open", json!({"path": path}));
    let (doc, first) = (
        opened["id"].as_u64().expect("an id"),
        opened["view"].as_u64().expect("a view"),
    );
    let second = split(&mut engine, json!({"view": first}));

    run(
        &mut engine,
        "edit.insert",
        json!({"view": second, "text": "zero "}),
    );
    let saved = run(&mut engine, "doc.save", json!({"view": second}));
    assert_eq!(saved["id"], json!(doc));
    assert_eq!(saved["dirty"], json!(false));
    assert_eq!(fs::read(&path).expect("the file"), b"zero one\n");
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"view": second, "start": 0, "end": 4})
        ),
        json!("zero")
    );
}

#[test]
fn a_view_and_a_document_named_together_must_belong_together() {
    let mut engine = Engine::new();
    let (first_doc, first_view) = document(&mut engine, "abc");
    let (second_doc, second_view) = document(&mut engine, "xyz");

    let both = json!({"doc": first_doc, "view": first_view, "text": "1"});
    run(&mut engine, "edit.insert", both);
    assert_eq!(text(&mut engine, first_doc), "1abc");

    assert_eq!(
        fails(
            &mut engine,
            "edit.insert",
            json!({"doc": first_doc, "view": second_view, "text": "2"})
        ),
        "no_such_view"
    );
    assert_eq!(text(&mut engine, first_doc), "1abc");
    assert_eq!(text(&mut engine, second_doc), "xyz");
    // The document is checked first, so a closed document says so.
    assert_eq!(
        fails(
            &mut engine,
            "edit.insert",
            json!({"doc": 9999, "view": first_view, "text": "3"})
        ),
        "no_such_document"
    );
    assert_eq!(fails(&mut engine, "view.state", json!({})), "bad_arguments");
    assert_eq!(
        fails(&mut engine, "view.open", json!({"view": 9999})),
        "no_such_view"
    );
}

#[test]
fn reloading_keeps_every_views_place() {
    let scratch = Scratch::new();
    let path = scratch.file("notes.txt", b"one\ntwo\nthree\n");
    let mut engine = Engine::new();
    let opened = run(&mut engine, "doc.open", json!({"path": path}));
    let (doc, first) = (
        opened["id"].as_u64().expect("an id"),
        opened["view"].as_u64().expect("a view"),
    );
    let second = split(&mut engine, json!({"doc": doc}));
    place(&mut engine, first, 0, 2);
    place(&mut engine, second, 2, 1);

    fs::write(&path, b"ONE\nTWO\nTHREE\n").expect("rewrite the file");
    let info = run(&mut engine, "doc.reload", json!({"view": second}));
    assert_eq!(info["view"], json!(second));
    assert_eq!(info["caret"], json!({"line": 2, "column": 1}));
    assert_eq!(text(&mut engine, doc), "ONE\nTWO\nTHREE\n");
    assert_eq!(caret(&mut engine, first), (0, 2));
    assert_eq!(caret(&mut engine, second), (2, 1));
}
