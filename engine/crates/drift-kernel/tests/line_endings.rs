//! A file's line ending is written once, whatever way text came in.
//!
//! A file with Windows line endings is held with plain line breaks and
//! written with `\r\n` again on save. Text that arrives with `\r\n` of
//! its own (a paste from elsewhere, an edit from a language server, a
//! program on the socket) is held the same way, so a `\r\n` that comes
//! in is one `\r\n` on disk, not `\r\r\n` (issue 233).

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
            "drift-kernel-line-endings-{}-{}",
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

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// Opens `path`: its document and first view.
fn open(engine: &mut Engine, path: &str) -> (u64, u64) {
    let info = run(engine, "doc.open", json!({"path": path}));
    let doc = info["id"].as_u64().expect("a document");
    let view = info["view"].as_u64().expect("a view");
    (doc, view)
}

fn save(engine: &mut Engine, doc: u64) {
    run(engine, "doc.save", json!({"doc": doc}));
}

#[test]
fn a_paste_with_windows_line_endings_is_saved_with_one_each() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"end\r\n");
    let mut engine = Engine::new();
    let (doc, _) = open(&mut engine, &path);
    run(
        &mut engine,
        "edit.paste",
        json!({"doc": doc, "text": "x\r\ny\r\n"}),
    );
    save(&mut engine, doc);
    assert_eq!(fs::read(&path).unwrap(), b"x\r\ny\r\nend\r\n");
}

#[test]
fn a_paste_at_several_cursors_is_saved_with_one_line_ending_each() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"one\r\ntwo\r\n");
    let mut engine = Engine::new();
    let (doc, view) = open(&mut engine, &path);
    run(
        &mut engine,
        "cursor.add",
        json!({"view": view, "line": 1, "column": 0}),
    );
    // Not one line for each cursor, so each gets all of it.
    run(
        &mut engine,
        "edit.paste",
        json!({"view": view, "text": "a\r\nb\r\nc\r\n"}),
    );
    save(&mut engine, doc);
    assert_eq!(
        fs::read(&path).unwrap(),
        b"a\r\nb\r\nc\r\none\r\na\r\nb\r\nc\r\ntwo\r\n"
    );
}

#[test]
fn typed_text_with_windows_line_endings_is_saved_with_one_each() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"end\r\n");
    let mut engine = Engine::new();
    let (doc, _) = open(&mut engine, &path);
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "x\r\n"}),
    );
    save(&mut engine, doc);
    assert_eq!(fs::read(&path).unwrap(), b"x\r\nend\r\n");
}

#[test]
fn a_replacement_with_windows_line_endings_is_saved_with_one_each() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"end\r\n");
    let mut engine = Engine::new();
    let (doc, _) = open(&mut engine, &path);
    run(
        &mut engine,
        "edit.replace",
        json!({"doc": doc, "start": 0, "end": 0, "text": "x\r\ny\r\n"}),
    );
    save(&mut engine, doc);
    assert_eq!(fs::read(&path).unwrap(), b"x\r\ny\r\nend\r\n");
}

#[test]
fn a_paste_into_a_file_with_plain_line_breaks_keeps_them_plain() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"end\n");
    let mut engine = Engine::new();
    let (doc, _) = open(&mut engine, &path);
    run(
        &mut engine,
        "edit.paste",
        json!({"doc": doc, "text": "x\r\ny\r\n"}),
    );
    save(&mut engine, doc);
    assert_eq!(fs::read(&path).unwrap(), b"x\ny\nend\n");
}

#[test]
fn a_server_edit_to_an_open_file_is_saved_with_one_line_ending_each() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"end\r\n");
    let mut engine = Engine::new();
    let (doc, _) = open(&mut engine, &path);
    run(
        &mut engine,
        "lsp.apply",
        json!({"edit": {"files": [{"path": path, "edits": [
            {"line": 0, "column": 0, "end_line": 0, "end_column": 0, "text": "x\r\ny\r\n"},
        ]}]}}),
    );
    save(&mut engine, doc);
    assert_eq!(fs::read(&path).unwrap(), b"x\r\ny\r\nend\r\n");
}

#[test]
fn a_server_edit_to_a_file_that_is_not_open_is_written_with_one_line_ending_each() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"end\r\n");
    let mut engine = Engine::new();
    let applied = run(
        &mut engine,
        "lsp.apply",
        json!({"edit": {"files": [{"path": path, "edits": [
            {"line": 0, "column": 0, "end_line": 0, "end_column": 0, "text": "x\r\ny\r\n"},
        ]}]}}),
    );
    assert_eq!(applied["written"], json!([path]));
    assert_eq!(fs::read(&path).unwrap(), b"x\r\ny\r\nend\r\n");
}

#[test]
fn a_pasted_line_ending_survives_save_and_reopen_as_one() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"end\r\n");
    let mut engine = Engine::new();
    let (doc, _) = open(&mut engine, &path);
    run(
        &mut engine,
        "edit.paste",
        json!({"doc": doc, "text": "x\r\n"}),
    );
    save(&mut engine, doc);
    run(&mut engine, "doc.close", json!({"doc": doc}));

    let mut again = Engine::new();
    let (doc, _) = open(&mut again, &path);
    assert_eq!(
        run(
            &mut again,
            "doc.text",
            json!({"doc": doc, "start": 0, "end": 1_000_000})
        ),
        "x\nend\n",
        "held with plain line breaks, as the file's own are"
    );
    run(&mut again, "edit.insert", json!({"doc": doc, "text": "!"}));
    save(&mut again, doc);
    assert_eq!(fs::read(&path).unwrap(), b"!x\r\nend\r\n");
}

/// Repeated edits in one session, checking the entire buffer at each
/// checkpoint and then what the next session opens from disk.
#[test]
fn maturity_long_session_reopens_exact_text() {
    let scratch = Scratch::new();
    let path = scratch.file("session.txt", b"end\r\n");
    let mut engine = Engine::new();
    let (doc, _) = open(&mut engine, &path);
    let mut expected = String::new();
    for i in 1..=1000 {
        let row = format!("row {i} 🦀\n");
        run(&mut engine, "edit.paste", json!({"doc":doc,"text":row}));
        assert_eq!(
            run(&mut engine, "edit.undo", json!({"doc":doc}))["changed"],
            true
        );
        assert_eq!(
            run(&mut engine, "edit.redo", json!({"doc":doc}))["changed"],
            true
        );
        expected.push_str(&row);
        if i % 100 == 0 {
            save(&mut engine, doc);
            let text = format!("{expected}end\n");
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                text.replace('\n', "\r\n")
            );
            let mut reader = Engine::new();
            let (reopened, _) = open(&mut reader, &path);
            assert_eq!(
                run(
                    &mut reader,
                    "doc.text",
                    json!({"doc":reopened,"start":0,"end":text.encode_utf16().count()})
                ),
                text
            );
        }
    }
}
