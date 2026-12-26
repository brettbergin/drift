//! A large file opens behind its window: `doc.open` answers at once
//! with the file's first lines, the rest is read on a thread of its
//! own, and `doc.loading` says how far it has got and takes the whole
//! text in when it is there. Until then nothing can be typed or saved.
//! A small file opens whole, as it always did.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use drift_kernel::{Engine, LOAD_BEHIND_BYTES};
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "drift-kernel-loading-{}-{}",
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

    /// Writes a file and gives its path.
    fn write(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        fs::write(&path, text).expect("write file");
        path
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
        json!({"doc": doc, "start": 0, "end": u64::MAX}),
    )
    .as_str()
    .expect("text")
    .to_owned()
}

/// Numbered lines, `bytes` of them or a little more.
fn lines(bytes: usize) -> String {
    let mut text = String::with_capacity(bytes + 64);
    let mut number = 0;
    while text.len() < bytes {
        text.push_str(&format!(
            "line {number} of a file that is read behind its window\n"
        ));
        number += 1;
    }
    text
}

/// Asks after the load until it is over, for at most 30 seconds, and
/// gives the answer that said so.
fn finish(engine: &mut Engine, doc: &Value) -> Value {
    let started = Instant::now();
    loop {
        let progress = run(engine, "doc.loading", json!({"doc": doc}));
        if progress["loading"] == json!(false) {
            return progress;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the load did not end: {progress}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_small_file_opens_whole_and_is_not_loading() {
    let scratch = Scratch::new();
    let path = scratch.write("small.txt", "one\ntwo\n");
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.open", json!({"path": path}));
    assert_eq!(info["loading"], Value::Null);
    assert_eq!(info["lines"], json!(3));
    assert_eq!(text(&mut engine, &info["id"]), "one\ntwo\n");
    let progress = run(&mut engine, "doc.loading", json!({"doc": info["id"]}));
    assert_eq!(progress["loading"], json!(false));
    assert_eq!(progress["done"], json!(false));
    let typed = run(
        &mut engine,
        "edit.insert",
        json!({"doc": info["id"], "text": "zero\n"}),
    );
    assert_eq!(typed["changed"], json!(true));
    assert_eq!(text(&mut engine, &info["id"]), "zero\none\ntwo\n");
}

#[test]
fn a_file_past_the_limit_opens_with_its_first_lines_and_says_it_is_loading() {
    let scratch = Scratch::new();
    let whole = lines(2 * 1024 * 1024);
    let path = scratch.write("big.txt", &whole);
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    assert_eq!(info["loading"]["total"], json!(whole.len()));
    assert!(info["loading"]["read"].is_u64(), "{info}");
    assert_eq!(info["path"], json!(path));
    assert_eq!(info["dirty"], json!(false));
    // Whatever the thread has done by now, the document holds only the
    // file's start until it is asked after.
    let shown = text(&mut engine, &info["id"]);
    assert!(!shown.is_empty());
    assert!(shown.len() < whole.len());
    assert!(whole.starts_with(&shown));
    assert!(shown.ends_with('\n'), "whole lines");
}

#[test]
fn the_whole_text_is_there_once_the_load_is_asked_after_and_over() {
    let scratch = Scratch::new();
    let whole = lines(2 * 1024 * 1024);
    let path = scratch.write("big.txt", &whole);
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    let doc = &info["id"];
    let progress = finish(&mut engine, doc);
    assert_eq!(progress["done"], json!(true));
    assert_eq!(progress["failed"], Value::Null);
    assert_eq!(progress["read"], json!(whole.len()));
    assert_eq!(progress["total"], json!(whole.len()));
    assert_eq!(text(&mut engine, doc), whole);
    let after = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(after["loading"], Value::Null);
    assert_eq!(after["dirty"], json!(false));
    assert_eq!(after["lines"], json!(whole.lines().count() + 1));
    // It is said once that the load is done.
    let again = run(&mut engine, "doc.loading", json!({"doc": doc}));
    assert_eq!(again["loading"], json!(false));
    assert_eq!(again["done"], json!(false));
    // And now it can be typed in and saved.
    let typed = run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "first\n"}),
    );
    assert_eq!(typed["changed"], json!(true));
    run(&mut engine, "doc.save", json!({"doc": doc}));
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        format!("first\n{whole}")
    );
}

#[test]
fn nothing_can_be_typed_or_saved_while_a_file_loads() {
    let scratch = Scratch::new();
    let whole = lines(2 * 1024 * 1024);
    let path = scratch.write("big.txt", &whole);
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    let doc = &info["id"];
    let shown = text(&mut engine, doc);
    for (name, args) in [
        ("edit.insert", json!({"doc": doc, "text": "x"})),
        ("edit.paste", json!({"doc": doc, "text": "x\ny"})),
        ("edit.newline", json!({"doc": doc})),
        ("edit.delete", json!({"doc": doc, "what": "forward"})),
        (
            "edit.replace",
            json!({"doc": doc, "start": 0, "end": 4, "text": "x"}),
        ),
        ("edit.indent", json!({"doc": doc})),
        ("edit.undo", json!({"doc": doc})),
    ] {
        let answer = run(&mut engine, name, args);
        assert_eq!(answer["changed"], json!(false), "{name}");
        assert_eq!(answer["dirty"], json!(false), "{name}");
    }
    assert_eq!(text(&mut engine, doc), shown);
    // A save now would write the first lines over the whole file.
    let refused = engine
        .run("doc.save", json!({"doc": doc}))
        .expect_err("a save while loading");
    assert_eq!(refused.code, "loading");
    let elsewhere = scratch.path("copy.txt");
    let refused = engine
        .run("doc.save", json!({"doc": doc, "path": elsewhere}))
        .expect_err("a save to another file while loading");
    assert_eq!(refused.code, "loading");
    assert!(!PathBuf::from(&elsewhere).exists());
    let refused = engine
        .run("doc.reload", json!({"doc": doc}))
        .expect_err("a reload while loading");
    assert_eq!(refused.code, "loading");
    assert_eq!(fs::read_to_string(&path).expect("read"), whole);
    // What was refused left nothing behind.
    finish(&mut engine, doc);
    assert_eq!(text(&mut engine, doc), whole);
}

#[test]
fn cursors_stay_where_they_were_put_while_the_file_loaded() {
    let scratch = Scratch::new();
    let whole = lines(2 * 1024 * 1024);
    let path = scratch.write("big.txt", &whole);
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    let doc = &info["id"];
    let other = run(&mut engine, "view.open", json!({"doc": doc}));
    run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 40, "column": 7}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": other["view"], "line": 12, "column": 3}),
    );
    finish(&mut engine, doc);
    let first = run(&mut engine, "view.state", json!({"doc": doc}));
    assert_eq!(first["caret"], json!({"line": 40, "column": 7}));
    let second = run(&mut engine, "view.state", json!({"view": other["view"]}));
    assert_eq!(second["caret"], json!({"line": 12, "column": 3}));
    assert_eq!(first["lines"], json!(whole.lines().count() + 1));
}

#[test]
fn opening_a_loading_file_again_gives_the_same_document() {
    let scratch = Scratch::new();
    let whole = lines(2 * 1024 * 1024);
    let path = scratch.write("big.txt", &whole);
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    let again = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    assert_eq!(again["id"], info["id"]);
    assert_eq!(again["loading"]["total"], json!(whole.len()));
}

#[test]
fn closing_a_loading_document_lets_it_go() {
    let scratch = Scratch::new();
    let path = scratch.write("big.txt", &lines(2 * 1024 * 1024));
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    run(&mut engine, "doc.close", json!({"doc": info["id"]}));
    let gone = engine
        .run("doc.loading", json!({"doc": info["id"]}))
        .expect_err("a closed document");
    assert_eq!(gone.code, "no_such_document");
    // And the file opens afresh.
    let fresh = run(&mut engine, "doc.open", json!({"path": path}));
    assert_ne!(fresh["id"], info["id"]);
    assert_eq!(fresh["loading"], Value::Null);
}

#[test]
fn a_file_with_other_line_endings_loads_behind_too() {
    let scratch = Scratch::new();
    let whole = lines(1024 * 1024);
    let path = scratch.write("dos.txt", &whole.replace('\n', "\r\n"));
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    let doc = &info["id"];
    let shown = text(&mut engine, doc);
    assert!(whole.starts_with(&shown));
    assert!(!shown.is_empty() && shown.len() < whole.len());
    let progress = finish(&mut engine, doc);
    assert_eq!(progress["done"], json!(true));
    assert_eq!(text(&mut engine, doc), whole);
    let after = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(after["line_ending"], json!("crlf"));
}

#[test]
fn the_limit_is_what_decides_when_no_other_is_given() {
    let scratch = Scratch::new();
    let limit = usize::try_from(LOAD_BEHIND_BYTES).expect("limit");
    let under = scratch.write("under.txt", &lines(limit / 64));
    let whole = lines(limit);
    let over = scratch.write("over.txt", &whole);
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.open", json!({"path": under}));
    assert_eq!(info["loading"], Value::Null);
    let info = run(&mut engine, "doc.open", json!({"path": over}));
    assert_eq!(info["loading"]["total"], json!(whole.len()));
    assert!(info["length"].as_u64().expect("length") < whole.len() as u64);
    finish(&mut engine, &info["id"]);
    let after = run(&mut engine, "doc.info", json!({"doc": info["id"]}));
    assert_eq!(after["length"], json!(whole.len()));
}

#[test]
fn a_load_that_fails_says_so_and_leaves_the_first_lines_read_only() {
    let scratch = Scratch::new();
    let whole = lines(2 * 1024 * 1024);
    let path = scratch.write("big.txt", &whole);
    let mut engine = Engine::new();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": path, "behind_from": 1024}),
    );
    let doc = &info["id"];
    // Closing it calls the load off; here it is called off under the
    // document, as a file that went away would end it.
    engine.cancel_load_for_test(doc.as_u64().expect("id"));
    let progress = finish(&mut engine, doc);
    if progress["failed"].is_null() {
        // The load was quicker than the cancel.
        assert_eq!(text(&mut engine, doc), whole);
        return;
    }
    assert_eq!(progress["done"], json!(false));
    let typed = run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
    assert_eq!(typed["changed"], json!(false));
    let refused = engine
        .run("doc.save", json!({"doc": doc}))
        .expect_err("a save of half a file");
    assert_eq!(refused.code, "loading");
    // Reading it again is the way out.
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    assert_eq!(text(&mut engine, doc), whole);
    let typed = run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
    assert_eq!(typed["changed"], json!(true));
}
