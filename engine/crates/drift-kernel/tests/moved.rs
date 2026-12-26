//! A file renamed or moved while it is open: its document follows it.
//! The shell moves the file and then says so (`doc.moved`); the
//! document is the same one at the new path, with its unsaved text,
//! its undo history, and its cursors, and nothing is read or written.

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
            "drift-kernel-moved-{}-{}",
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
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().expect("a folder")).expect("create folder");
        fs::write(&path, text).expect("write");
        self.path(name)
    }

    /// Moves a file or folder, as the shell does before it says so.
    fn rename(&self, from: &str, to: &str) {
        let to = self.0.join(to);
        fs::create_dir_all(to.parent().expect("a folder")).expect("create folder");
        fs::rename(self.0.join(from), to).expect("rename");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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
fn a_document_follows_its_file_to_a_new_name_with_what_was_typed() {
    let scratch = Scratch::new();
    let old = scratch.write("a.txt", "one\n");
    let mut engine = Engine::new();
    let opened = run(&mut engine, "doc.open", json!({"path": old}));
    let doc = opened["id"].clone();
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "zero\n"}),
    );

    scratch.rename("a.txt", "b.txt");
    let moved = run(
        &mut engine,
        "doc.moved",
        json!({"from": old, "to": scratch.path("b.txt")}),
    );
    assert_eq!(moved["documents"], json!([doc]));

    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["path"], json!(scratch.path("b.txt")));
    assert_eq!(info["name"], json!("b.txt"));
    assert_eq!(
        info["dirty"],
        json!(true),
        "what was typed is still unsaved"
    );
    assert_eq!(
        info["disk"],
        json!("unchanged"),
        "the file is as it was read"
    );
    assert_eq!(text(&mut engine, &doc), "zero\none\n");
    // Nothing was written by being told.
    assert_eq!(fs::read_to_string(scratch.path("b.txt")).unwrap(), "one\n");

    // Undo still takes the typing back, and a save goes to the new file.
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(text(&mut engine, &doc), "one\n");
    run(&mut engine, "edit.redo", json!({"doc": doc}));
    run(&mut engine, "doc.save", json!({"doc": doc}));
    assert_eq!(
        fs::read_to_string(scratch.path("b.txt")).unwrap(),
        "zero\none\n"
    );
    assert!(!scratch.0.join("a.txt").exists(), "and not to the old one");

    // Opening the new path finds this document, not another.
    let again = run(
        &mut engine,
        "doc.open",
        json!({"path": scratch.path("b.txt")}),
    );
    assert_eq!(again["id"], doc);
}

#[test]
fn every_document_under_a_folder_follows_the_folder() {
    let scratch = Scratch::new();
    let one = scratch.write("src/one.txt", "1\n");
    let two = scratch.write("src/deep/two.txt", "2\n");
    let other = scratch.write("srcs/three.txt", "3\n");
    let mut engine = Engine::new();
    let one = run(&mut engine, "doc.open", json!({"path": one}))["id"].clone();
    let two = run(&mut engine, "doc.open", json!({"path": two}))["id"].clone();
    let other = run(&mut engine, "doc.open", json!({"path": other}))["id"].clone();
    let untitled = run(&mut engine, "doc.new", json!({}))["id"].clone();

    scratch.rename("src", "lib/source");
    let moved = run(
        &mut engine,
        "doc.moved",
        json!({"from": scratch.path("src"), "to": scratch.path("lib/source")}),
    );
    let mut followed: Vec<u64> = moved["documents"]
        .as_array()
        .expect("documents")
        .iter()
        .map(|id| id.as_u64().expect("an id"))
        .collect();
    followed.sort_unstable();
    let mut expected = vec![one.as_u64().unwrap(), two.as_u64().unwrap()];
    expected.sort_unstable();
    assert_eq!(followed, expected);

    let path = |engine: &mut Engine, doc: &Value| {
        run(engine, "doc.info", json!({"doc": doc}))["path"].clone()
    };
    assert_eq!(
        path(&mut engine, &one),
        json!(scratch.path("lib/source/one.txt"))
    );
    assert_eq!(
        path(&mut engine, &two),
        json!(scratch.path("lib/source/deep/two.txt"))
    );
    // A folder whose name only starts the same is another folder.
    assert_eq!(
        path(&mut engine, &other),
        json!(scratch.path("srcs/three.txt"))
    );
    assert_eq!(path(&mut engine, &untitled), Value::Null);
}

#[test]
fn a_new_name_can_be_a_new_language() {
    let scratch = Scratch::new();
    let old = scratch.write("notes.txt", "x = 1\n");
    let mut engine = Engine::new();
    let packs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../packs");
    let grammars = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/grammars");
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": packs, "grammars": grammars}),
    );
    let doc = run(&mut engine, "doc.open", json!({"path": old}))["id"].clone();
    let before = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_ne!(before["language"], json!("python"));
    scratch.rename("notes.txt", "notes.py");
    run(
        &mut engine,
        "doc.moved",
        json!({"from": old, "to": scratch.path("notes.py")}),
    );
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["language"], json!("python"));
}

#[test]
fn nothing_open_there_is_nothing_to_do() {
    let scratch = Scratch::new();
    let kept = scratch.write("kept.txt", "k\n");
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.open", json!({"path": kept}))["id"].clone();
    let moved = run(
        &mut engine,
        "doc.moved",
        json!({"from": scratch.path("gone.txt"), "to": scratch.path("there.txt")}),
    );
    assert_eq!(moved["documents"], json!([]));
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["path"], json!(scratch.path("kept.txt")));
}
