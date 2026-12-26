//! Saving a document as a file another open document has (issue 223).
//!
//! A file is held by one document at most. Saving a document to a file
//! that another open document holds would leave two texts claiming the
//! file, and opening it again could find either; when that other one
//! has unsaved changes, they would be cut off from their file. So such a
//! save is refused before anything is written, whether the other
//! document has unsaved changes or not, and whatever path the file is
//! named by. Nothing changes: the file, both texts, and who holds what.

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
            "drift-kernel-save-as-{}-{}",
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

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        fs::write(&path, text).expect("write file");
        path
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).expect("read file")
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

fn info(engine: &mut Engine, doc: &Value) -> Value {
    run(engine, "doc.info", json!({"doc": doc}))
}

/// Document A open on `a.txt` (which holds `disk`), with `unsaved `
/// typed at its start when `dirty`; document B new, holding `second`.
fn two_documents(scratch: &Scratch, dirty: bool) -> (Engine, Value, Value) {
    let mut engine = Engine::new();
    let a = scratch.write("a.txt", "disk");
    let a = run(&mut engine, "doc.open", json!({"path": a}))["id"].clone();
    if dirty {
        run(
            &mut engine,
            "edit.insert",
            json!({"doc": a, "text": "unsaved "}),
        );
    }
    let b = run(&mut engine, "doc.new", json!({"text": "second"}))["id"].clone();
    (engine, a, b)
}

/// Saving B as `to` is refused as `open_elsewhere`, and nothing changed:
/// the file, A (its text, its file, whether it is saved), and B (its
/// text, that it has no file and is not saved). Opening the file again
/// finds A.
fn refused(engine: &mut Engine, scratch: &Scratch, a: &Value, b: &Value, to: &str) {
    let a_before = info(engine, a);
    let a_text = text(engine, a);
    let error = engine
        .run("doc.save", json!({"doc": b, "path": to}))
        .expect_err("saving over a file another document holds is refused");
    assert_eq!(error.code, "open_elsewhere", "{error:?}");
    assert!(
        error.message.contains("a.txt"),
        "the message names the file: {}",
        error.message
    );
    assert_eq!(scratch.read("a.txt"), "disk", "nothing was written");
    assert_eq!(text(engine, a), a_text);
    let a_after = info(engine, a);
    assert_eq!(a_after["path"], a_before["path"]);
    assert_eq!(a_after["dirty"], a_before["dirty"]);
    assert_eq!(text(engine, b), "second");
    let b_after = info(engine, b);
    assert_eq!(b_after["path"], Value::Null, "B did not take the file");
    assert_eq!(b_after["dirty"], json!(true), "B is still unsaved");
    let opened = run(engine, "doc.open", json!({"path": scratch.path("a.txt")}));
    assert_eq!(&opened["id"], a, "the file is still A's");
}

#[test]
fn saving_over_a_file_open_with_unsaved_changes_is_refused() {
    let scratch = Scratch::new();
    let (mut engine, a, b) = two_documents(&scratch, true);
    assert_eq!(text(&mut engine, &a), "unsaved disk");
    let to = scratch.path("a.txt");
    refused(&mut engine, &scratch, &a, &b, &to);
    assert_eq!(info(&mut engine, &a)["dirty"], json!(true));
}

#[test]
fn saving_over_a_file_open_with_nothing_unsaved_is_refused() {
    let scratch = Scratch::new();
    let (mut engine, a, b) = two_documents(&scratch, false);
    assert_eq!(info(&mut engine, &a)["dirty"], json!(false));
    let to = scratch.path("a.txt");
    refused(&mut engine, &scratch, &a, &b, &to);
}

#[test]
fn saving_over_an_open_file_by_another_name_for_it_is_refused() {
    let scratch = Scratch::new();
    let (mut engine, a, b) = two_documents(&scratch, true);
    // Through a folder and back out of it.
    fs::create_dir(scratch.path("sub")).expect("folder");
    let through = format!("{}/../a.txt", scratch.path("sub"));
    refused(&mut engine, &scratch, &a, &b, &through);
    // Through a link to it.
    #[cfg(unix)]
    {
        let link = scratch.path("link.txt");
        std::os::unix::fs::symlink(scratch.path("a.txt"), &link).expect("link");
        refused(&mut engine, &scratch, &a, &b, &link);
    }
}

#[test]
fn saving_over_an_open_file_that_is_gone_from_disk_is_refused() {
    // A still holds the file it was opened on, and saving A writes it
    // again: B may not take it from A in the meantime.
    let scratch = Scratch::new();
    let (mut engine, a, b) = two_documents(&scratch, true);
    fs::remove_file(scratch.path("a.txt")).expect("remove");
    let error = engine
        .run("doc.save", json!({"doc": b, "path": scratch.path("a.txt")}))
        .expect_err("refused");
    assert_eq!(error.code, "open_elsewhere", "{error:?}");
    assert!(!PathBuf::from(scratch.path("a.txt")).exists());
    assert_eq!(info(&mut engine, &b)["path"], Value::Null);
    assert_eq!(info(&mut engine, &a)["path"], json!(scratch.path("a.txt")));
    // And A can still write its file.
    run(&mut engine, "doc.save", json!({"doc": a}));
    assert_eq!(scratch.read("a.txt"), "unsaved disk");
}

#[test]
fn a_document_with_a_file_keeps_it_when_saving_over_another_is_refused() {
    let scratch = Scratch::new();
    let (mut engine, a, _) = two_documents(&scratch, true);
    let b = scratch.write("b.txt", "bee");
    let b = run(&mut engine, "doc.open", json!({"path": b}))["id"].clone();
    let error = engine
        .run("doc.save", json!({"doc": b, "path": scratch.path("a.txt")}))
        .expect_err("refused");
    assert_eq!(error.code, "open_elsewhere", "{error:?}");
    assert_eq!(scratch.read("a.txt"), "disk");
    assert_eq!(info(&mut engine, &b)["path"], json!(scratch.path("b.txt")));
    assert_eq!(info(&mut engine, &a)["path"], json!(scratch.path("a.txt")));
}

#[test]
fn a_document_may_be_saved_to_its_own_file_by_another_name() {
    let scratch = Scratch::new();
    let (mut engine, a, _) = two_documents(&scratch, true);
    fs::create_dir(scratch.path("sub")).expect("folder");
    let through = format!("{}/../a.txt", scratch.path("sub"));
    let saved = run(&mut engine, "doc.save", json!({"doc": a, "path": through}));
    assert_eq!(saved["path"], json!(scratch.path("a.txt")));
    assert_eq!(saved["dirty"], json!(false));
    assert_eq!(scratch.read("a.txt"), "unsaved disk");
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path": scratch.path("a.txt")}),
    );
    assert_eq!(opened["id"], a);
}

#[test]
fn once_the_other_document_is_closed_the_file_can_be_saved_over() {
    let scratch = Scratch::new();
    let (mut engine, a, b) = two_documents(&scratch, false);
    run(&mut engine, "doc.close", json!({"doc": a}));
    let saved = run(
        &mut engine,
        "doc.save",
        json!({"doc": b, "path": scratch.path("a.txt")}),
    );
    assert_eq!(saved["path"], json!(scratch.path("a.txt")));
    assert_eq!(scratch.read("a.txt"), "second");
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path": scratch.path("a.txt")}),
    );
    assert_eq!(opened["id"], b, "the file is B's alone");
}
