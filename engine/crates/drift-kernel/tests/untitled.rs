//! A new document that starts with text: how a document that never had a
//! file comes back from a saved session. The text is there, it counts as
//! unsaved, and there is no change to undo that would take it away.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "drift-kernel-untitled-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create scratch directory");
        Self(drift_buffer::file::real_path(&dir).expect("canonical scratch path"))
    }

    fn path(&self, name: &str) -> String {
        self.0
            .join(name.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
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

fn text(engine: &mut Engine, doc: &Value) -> String {
    run(
        engine,
        "doc.text",
        json!({"doc": doc, "start": 0, "end": 1_000_000}),
    )
    .as_str()
    .expect("text")
    .to_owned()
}

#[test]
fn a_new_document_can_start_with_text() {
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.new", json!({"text": "one\ntwo\n"}));
    assert_eq!(info["path"], Value::Null);
    assert_eq!(info["name"], json!("untitled"));
    assert_eq!(info["lines"], json!(3));
    assert_eq!(info["length"], json!(8));
    assert_eq!(info["caret"], json!({"line": 0, "column": 0}));
    assert_eq!(
        info["dirty"],
        json!(true),
        "its text has never been saved anywhere"
    );
    assert_eq!(text(&mut engine, &info["id"]), "one\ntwo\n");
}

#[test]
fn the_text_it_started_with_is_not_a_change_to_undo() {
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.new", json!({"text": "one\ntwo\n"}));
    let undone = run(&mut engine, "edit.undo", json!({"doc": info["id"]}));
    assert_eq!(undone["changed"], json!(false));
    assert_eq!(undone["dirty"], json!(true));
    assert_eq!(text(&mut engine, &info["id"]), "one\ntwo\n");
}

#[test]
fn typing_and_taking_it_back_leaves_it_unsaved() {
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.new", json!({"text": "one\n"}));
    let doc = &info["id"];
    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
    assert_eq!(text(&mut engine, doc), "xone\n");
    let undone = run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(text(&mut engine, doc), "one\n");
    assert_eq!(undone["dirty"], json!(true));
}

#[test]
fn saving_it_makes_it_a_file_like_any_other() {
    let scratch = Scratch::new();
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.new", json!({"text": "one\ntwo\n"}));
    let doc = &info["id"];
    let path = scratch.path("kept.txt");
    let saved = run(&mut engine, "doc.save", json!({"doc": doc, "path": path}));
    assert_eq!(saved["dirty"], json!(false));
    assert_eq!(fs::read_to_string(&path).expect("the file"), "one\ntwo\n");

    let typed = run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
    assert_eq!(typed["dirty"], json!(true));
    let undone = run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(undone["dirty"], json!(false), "back at what was saved");
}

#[test]
fn without_text_a_new_document_is_empty_and_has_nothing_unsaved() {
    let mut engine = Engine::new();
    for args in [json!({}), json!({"text": ""}), Value::Null] {
        let info = run(&mut engine, "doc.new", args);
        assert_eq!(info["length"], json!(0));
        assert_eq!(info["lines"], json!(1));
        assert_eq!(info["dirty"], json!(false));
    }
}

#[test]
fn each_one_is_its_own_document() {
    let mut engine = Engine::new();
    let first = run(&mut engine, "doc.new", json!({"text": "one"}));
    let second = run(&mut engine, "doc.new", json!({"text": "two"}));
    assert_ne!(first["id"], second["id"]);
    assert_ne!(first["view"], second["view"]);
    assert_eq!(text(&mut engine, &first["id"]), "one");
    assert_eq!(text(&mut engine, &second["id"]), "two");
}

#[test]
fn the_text_has_to_be_text() {
    let mut engine = Engine::new();
    let error = engine
        .run("doc.new", json!({"text": 5}))
        .expect_err("a number is not text");
    assert_eq!(error.code, "bad_arguments");
}
