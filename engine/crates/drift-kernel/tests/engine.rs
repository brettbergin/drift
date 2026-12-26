//! The engine as the shell sees it: named commands in, JSON out, and a
//! viewport of lines to draw. Positions cross this boundary as a line
//! number and a UTF-16 column, or as a UTF-16 offset into the whole text,
//! because that is what AppKit counts in.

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
            "drift-kernel-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create scratch directory");
        // The engine reports canonical paths; compare against the same.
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

/// A new document holding `text`, with the caret at the start.
fn document(engine: &mut Engine, text: &str) -> u64 {
    let doc = run(engine, "doc.new", json!({}))["id"]
        .as_u64()
        .expect("an id");
    if !text.is_empty() {
        run(engine, "edit.insert", json!({"doc": doc, "text": text}));
        run(
            engine,
            "cursor.move",
            json!({"doc": doc, "motion": "document_start"}),
        );
    }
    doc
}

fn viewport(engine: &Engine, doc: u64, first: u64, count: u32) -> Viewport {
    engine
        .viewport(doc, first, count)
        .expect("the document exists")
}

fn line_texts(viewport: &Viewport) -> Vec<&str> {
    viewport
        .lines
        .iter()
        .map(|line| viewport.text(line))
        .collect()
}

// MARK: Commands

#[test]
fn the_engine_lists_its_commands() {
    let mut engine = Engine::new();
    let listed = run(&mut engine, "commands.list", json!({}));
    let names: Vec<&str> = listed
        .as_array()
        .expect("a list")
        .iter()
        .map(|command| command["name"].as_str().expect("a name"))
        .collect();
    for expected in [
        "doc.open",
        "doc.save",
        "edit.insert",
        "edit.undo",
        "cursor.move",
        "commands.list",
    ] {
        assert!(
            names.contains(&expected),
            "{expected} is not listed in {names:?}"
        );
    }
    assert!(
        names.windows(2).all(|pair| pair[0] < pair[1]),
        "sorted, no duplicates"
    );
    let titled = listed
        .as_array()
        .expect("a list")
        .iter()
        .all(|command| !command["title"].as_str().unwrap_or("").is_empty());
    assert!(titled, "every command has a title for the palette");
}

#[test]
fn bad_requests_are_errors_not_crashes() {
    let mut engine = Engine::new();
    assert_eq!(
        fails(&mut engine, "no.such.command", json!({})),
        "unknown_command"
    );
    assert_eq!(
        fails(&mut engine, "edit.insert", json!({"text": "x"})),
        "bad_arguments"
    );
    assert_eq!(
        fails(
            &mut engine,
            "edit.insert",
            json!({"doc": "one", "text": "x"})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(&mut engine, "edit.insert", json!({"doc": 99, "text": "x"})),
        "no_such_document"
    );
    assert_eq!(
        fails(
            &mut engine,
            "cursor.move",
            json!({"doc": 99, "motion": "left"})
        ),
        "no_such_document"
    );
    let doc = document(&mut engine, "");
    assert_eq!(
        fails(
            &mut engine,
            "cursor.move",
            json!({"doc": doc, "motion": "sideways"})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(
            &mut engine,
            "edit.delete",
            json!({"doc": doc, "what": "everything"})
        ),
        "bad_arguments"
    );
}

#[test]
fn requests_and_responses_are_json_envelopes() {
    let mut engine = Engine::new();
    let response: Value =
        serde_json::from_str(&engine.run_json(r#"{"cmd": "doc.new", "args": {}}"#)).expect("json");
    assert_eq!(response["ok"], true);
    let doc = response["result"]["id"].as_u64().expect("an id");

    // Arguments may be left out when a command takes none.
    let response: Value =
        serde_json::from_str(&engine.run_json(r#"{"cmd": "commands.list"}"#)).expect("json");
    assert_eq!(response["ok"], true);

    let request = json!({"cmd": "edit.insert", "args": {"doc": doc + 1, "text": "x"}}).to_string();
    let response: Value = serde_json::from_str(&engine.run_json(&request)).expect("json");
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "no_such_document");
    assert!(
        !response["error"]["message"]
            .as_str()
            .unwrap_or("")
            .is_empty()
    );

    for malformed in ["", "not json", "[]", r#"{"args": {}}"#, r#"{"cmd": 5}"#] {
        let response: Value = serde_json::from_str(&engine.run_json(malformed)).expect("json");
        assert_eq!(response["ok"], false, "{malformed:?}");
        assert_eq!(response["error"]["code"], "bad_request", "{malformed:?}");
    }
}

// MARK: Documents

#[test]
fn a_new_document_is_empty_and_clean() {
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.new", json!({}));
    assert_eq!(info["path"], Value::Null);
    assert_eq!(info["name"], "untitled");
    assert_eq!(info["dirty"], false);
    assert_eq!(info["lines"], 1);
    assert_eq!(info["encoding"], "utf8");
    assert_eq!(info["line_ending"], "lf");
    assert_eq!(info["disk"], "none");
    let other = run(&mut engine, "doc.new", json!({}));
    assert_ne!(info["id"], other["id"]);
}

#[test]
fn opening_a_file_reports_what_it_is() {
    let scratch = Scratch::new();
    let path = scratch.file("notes.txt", b"one\r\ntwo\r\n");
    let mut engine = Engine::new();
    let info = run(&mut engine, "doc.open", json!({"path": path}));
    assert_eq!(info["path"], path.as_str());
    assert_eq!(info["name"], "notes.txt");
    assert_eq!(info["lines"], 3);
    assert_eq!(info["dirty"], false);
    assert_eq!(info["encoding"], "utf8");
    assert_eq!(info["line_ending"], "crlf");
    assert_eq!(info["binary"], false);
    assert_eq!(info["disk"], "unchanged");
}

#[test]
fn opening_the_same_file_again_gives_the_same_document() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"text\n");
    let mut engine = Engine::new();
    let first = run(&mut engine, "doc.open", json!({"path": path}));
    let again = run(
        &mut engine,
        "doc.open",
        json!({"path": format!("{}/./a.txt", scratch.0.display())}),
    );
    assert!(first["id"].as_u64().is_some());
    assert_eq!(first["id"], again["id"]);
    let other = scratch.file("b.txt", b"text\n");
    assert_ne!(
        run(&mut engine, "doc.open", json!({"path": other}))["id"],
        first["id"]
    );
}

#[test]
fn opening_what_is_not_there_is_an_error() {
    let scratch = Scratch::new();
    let mut engine = Engine::new();
    let missing = scratch.0.join("missing.txt").to_string_lossy().into_owned();
    assert_eq!(
        fails(&mut engine, "doc.open", json!({"path": missing})),
        "io"
    );
    assert_eq!(
        fails(
            &mut engine,
            "doc.open",
            json!({"path": scratch.0.to_string_lossy()})
        ),
        "io"
    );
}

#[test]
fn editing_and_saving_a_file() {
    let scratch = Scratch::new();
    let path = scratch.file("notes.txt", b"one\r\ntwo\r\n");
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.open", json!({"path": path}))["id"]
        .as_u64()
        .expect("id");

    let change = run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "zero"}),
    );
    assert_eq!(change["dirty"], true);
    assert_eq!(change["revision"], 1);
    assert_eq!(
        run(&mut engine, "doc.info", json!({"doc": doc}))["dirty"],
        true
    );
    assert_eq!(
        fs::read(&path).expect("read"),
        b"one\r\ntwo\r\n",
        "nothing is written until a save"
    );

    let info = run(&mut engine, "doc.save", json!({"doc": doc}));
    assert_eq!(info["dirty"], false);
    assert_eq!(info["disk"], "unchanged");
    assert_eq!(fs::read(&path).expect("read"), b"zeroone\r\ntwo\r\n");
}

#[test]
fn saving_a_new_document_needs_a_path_once() {
    let scratch = Scratch::new();
    let mut engine = Engine::new();
    let doc = document(&mut engine, "hello\n");
    assert_eq!(
        fails(&mut engine, "doc.save", json!({"doc": doc})),
        "no_path"
    );

    let path = scratch.0.join("new.txt").to_string_lossy().into_owned();
    let info = run(&mut engine, "doc.save", json!({"doc": doc, "path": path}));
    assert_eq!(info["path"], path.as_str());
    assert_eq!(info["name"], "new.txt");
    assert_eq!(info["dirty"], false);
    assert_eq!(fs::read(&path).expect("read"), b"hello\n");

    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "!"}));
    run(&mut engine, "doc.save", json!({"doc": doc}));
    assert_eq!(fs::read(&path).expect("read"), b"!hello\n");
}

#[test]
fn a_file_changed_on_disk_is_reported_and_can_be_reloaded() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"one\n");
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.open", json!({"path": path}))["id"]
        .as_u64()
        .expect("id");
    fs::write(&path, b"one\ntwo\n").expect("someone else writes");
    assert_eq!(
        run(&mut engine, "doc.info", json!({"doc": doc}))["disk"],
        "changed"
    );

    let info = run(&mut engine, "doc.reload", json!({"doc": doc}));
    assert_eq!(info["disk"], "unchanged");
    assert_eq!(info["lines"], 3);
    assert_eq!(info["dirty"], false);
    assert_eq!(
        line_texts(&viewport(&engine, doc, 0, 10)),
        ["one", "two", ""]
    );

    fs::remove_file(&path).expect("someone deletes it");
    assert_eq!(
        run(&mut engine, "doc.info", json!({"doc": doc}))["disk"],
        "missing"
    );
}

#[test]
fn a_closed_document_is_gone() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "x");
    run(&mut engine, "doc.close", json!({"doc": doc}));
    assert_eq!(
        fails(&mut engine, "doc.info", json!({"doc": doc})),
        "no_such_document"
    );
    assert!(engine.viewport(doc, 0, 1).is_none());
}

// MARK: Editing through commands

#[test]
fn every_editing_command_reaches_the_buffer() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "");
    let text = |engine: &Engine| line_texts(&viewport(engine, doc, 0, 100)).join("\n");

    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "hello world"}),
    );
    run(
        &mut engine,
        "edit.delete",
        json!({"doc": doc, "what": "word_backward"}),
    );
    assert_eq!(text(&engine), "hello ");
    run(
        &mut engine,
        "edit.delete",
        json!({"doc": doc, "what": "backward"}),
    );
    run(&mut engine, "edit.newline", json!({"doc": doc}));
    run(&mut engine, "edit.indent", json!({"doc": doc}));
    run(
        &mut engine,
        "edit.paste",
        json!({"doc": doc, "text": "pasted"}),
    );
    assert_eq!(text(&engine), "hello\n    pasted");
    run(&mut engine, "edit.outdent", json!({"doc": doc}));
    assert_eq!(text(&engine), "hello\npasted");
    run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "document_start"}),
    );
    run(
        &mut engine,
        "edit.delete",
        json!({"doc": doc, "what": "forward"}),
    );
    run(
        &mut engine,
        "edit.delete",
        json!({"doc": doc, "what": "to_line_end"}),
    );
    run(
        &mut engine,
        "edit.delete",
        json!({"doc": doc, "what": "word_forward"}),
    );
    assert_eq!(text(&engine), "pasted");
    run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "line_end"}),
    );
    run(
        &mut engine,
        "edit.delete",
        json!({"doc": doc, "what": "to_line_start"}),
    );
    assert_eq!(text(&engine), "");

    assert_eq!(
        run(&mut engine, "edit.undo", json!({"doc": doc}))["changed"],
        true
    );
    assert_eq!(text(&engine), "pasted");
    assert_eq!(
        run(&mut engine, "edit.redo", json!({"doc": doc}))["changed"],
        true
    );
    assert_eq!(text(&engine), "");
    assert_eq!(
        run(&mut engine, "edit.redo", json!({"doc": doc}))["changed"],
        false
    );
}

#[test]
fn an_undo_group_spans_commands() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "");
    run(&mut engine, "edit.begin_group", json!({"doc": doc}));
    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "a"}));
    run(&mut engine, "edit.newline", json!({"doc": doc}));
    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "b"}));
    run(&mut engine, "edit.end_group", json!({"doc": doc}));
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(line_texts(&viewport(&engine, doc, 0, 10)), [""]);
}

#[test]
fn a_change_reports_where_the_caret_went() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "");
    // U+1F600 is one character, four bytes, two UTF-16 units.
    let change = run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "a\u{1F600}\nb\u{e9}"}),
    );
    assert_eq!(change["lines"], 2);
    assert_eq!(change["caret"], json!({"line": 1, "column": 2}));
    assert_eq!(
        change["selection"],
        json!({"start": 6, "end": 6}),
        "UTF-16 offsets into the whole text"
    );
    let change = run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "up"}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 3}));
    assert_eq!(change["selection"], json!({"start": 3, "end": 3}));
    let change = run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "left", "extend": true}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 1}));
    assert_eq!(change["selection"], json!({"start": 1, "end": 3}));
}

// MARK: Positions

#[test]
fn the_cursor_is_set_by_line_and_utf16_column() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "a\u{1F600}b\nsecond");
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 0, "column": 3}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 3}));
    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "X"}));
    assert_eq!(
        line_texts(&viewport(&engine, doc, 0, 10)),
        ["a\u{1F600}Xb", "second"]
    );

    // Inside the surrogate pair: before the character.
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 0, "column": 2}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 1}));
    // Past the end of the line: the end of the line, not the next line.
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 0, "column": 99}),
    );
    assert_eq!(change["caret"], json!({"line": 0, "column": 5}));
    // Past the last line: the end of the text.
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 99, "column": 0}),
    );
    assert_eq!(change["caret"], json!({"line": 1, "column": 6}));
}

#[test]
fn dragging_and_clicking_select() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "one two\nthree");
    run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 0, "column": 4}),
    );
    let change = run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 1, "column": 2, "extend": true}),
    );
    assert_eq!(change["selection"], json!({"start": 4, "end": 10}));

    let change = run(
        &mut engine,
        "cursor.select_word",
        json!({"doc": doc, "line": 0, "column": 5}),
    );
    assert_eq!(change["selection"], json!({"start": 4, "end": 7}));
    let change = run(
        &mut engine,
        "cursor.select_line",
        json!({"doc": doc, "line": 0, "column": 5}),
    );
    assert_eq!(change["selection"], json!({"start": 0, "end": 8}));
    let change = run(&mut engine, "cursor.select_all", json!({"doc": doc}));
    assert_eq!(change["selection"], json!({"start": 0, "end": 13}));
}

#[test]
fn many_cursors_through_commands() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "ab\nab\nab");
    run(
        &mut engine,
        "cursor.add",
        json!({"doc": doc, "line": 1, "column": 0}),
    );
    let change = run(
        &mut engine,
        "cursor.add_vertically",
        json!({"doc": doc, "direction": 1}),
    );
    assert_eq!(change["cursors"], 3);
    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "-"}));
    assert_eq!(
        line_texts(&viewport(&engine, doc, 0, 10)),
        ["-ab", "-ab", "-ab"]
    );
    let change = run(&mut engine, "cursor.keep_primary", json!({"doc": doc}));
    assert_eq!(change["cursors"], 1);

    run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 0, "column": 2}),
    );
    run(
        &mut engine,
        "cursor.select_next_occurrence",
        json!({"doc": doc}),
    );
    let change = run(
        &mut engine,
        "cursor.select_next_occurrence",
        json!({"doc": doc}),
    );
    assert_eq!(change["cursors"], 2);
    assert_eq!(
        run(&mut engine, "doc.selected_text", json!({"doc": doc})),
        json!(["ab", "ab"])
    );
}

#[test]
fn text_is_read_and_replaced_by_utf16_range() {
    // What an input method needs: read a range, replace a range, set the
    // selection, all in UTF-16 offsets into the whole text.
    let mut engine = Engine::new();
    let doc = document(&mut engine, "a\u{1F600}b\nc");
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"doc": doc, "start": 1, "end": 4})
        ),
        "\u{1F600}b"
    );
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"doc": doc, "start": 3, "end": 99})
        ),
        "b\nc"
    );
    assert_eq!(
        run(&mut engine, "doc.info", json!({"doc": doc}))["length"],
        6
    );

    let change = run(
        &mut engine,
        "edit.replace",
        json!({"doc": doc, "start": 1, "end": 3, "text": "\u{e9}\u{e9}"}),
    );
    assert_eq!(
        line_texts(&viewport(&engine, doc, 0, 10)),
        ["a\u{e9}\u{e9}b", "c"]
    );
    assert_eq!(
        change["selection"],
        json!({"start": 3, "end": 3}),
        "the caret follows the replacement"
    );

    let change = run(
        &mut engine,
        "cursor.set_range",
        json!({"doc": doc, "start": 1, "end": 3}),
    );
    assert_eq!(change["selection"], json!({"start": 1, "end": 3}));
    assert_eq!(
        run(&mut engine, "doc.selected_text", json!({"doc": doc})),
        json!(["\u{e9}\u{e9}"])
    );
}

// MARK: The viewport

#[test]
fn the_viewport_is_a_window_of_lines() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "zero\none\ntwo\nthree\n");
    let all = viewport(&engine, doc, 0, 100);
    assert_eq!(all.total_lines, 5);
    assert_eq!(all.first_line, 0);
    assert_eq!(line_texts(&all), ["zero", "one", "two", "three", ""]);

    let middle = viewport(&engine, doc, 1, 2);
    assert_eq!(middle.first_line, 1);
    assert_eq!(line_texts(&middle), ["one", "two"]);
    assert_eq!(line_texts(&viewport(&engine, doc, 4, 10)), [""]);
    assert!(viewport(&engine, doc, 5, 10).lines.is_empty());
    assert!(viewport(&engine, doc, 0, 0).lines.is_empty());
}

#[test]
fn the_viewport_carries_the_revision() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "");
    let before = viewport(&engine, doc, 0, 1).revision;
    run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
    assert_eq!(viewport(&engine, doc, 0, 1).revision, before + 1);
    run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "left"}),
    );
    assert_eq!(viewport(&engine, doc, 0, 1).revision, before + 1);
}

#[test]
fn a_windows_file_shows_no_carriage_returns() {
    let scratch = Scratch::new();
    // Mixed endings are kept in the text, but are not something to draw.
    let path = scratch.file("mixed.txt", b"a\r\nb\nc");
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.open", json!({"path": path}))["id"]
        .as_u64()
        .expect("id");
    assert_eq!(line_texts(&viewport(&engine, doc, 0, 10)), ["a", "b", "c"]);
}

#[test]
fn the_viewport_places_carets_in_utf16_columns() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "a\u{1F600}b\nsecond");
    run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 0, "column": 3}),
    );
    run(
        &mut engine,
        "cursor.add",
        json!({"doc": doc, "line": 1, "column": 6}),
    );
    let view = viewport(&engine, doc, 0, 10);
    let carets: Vec<Vec<(u32, bool)>> = view
        .lines
        .iter()
        .map(|line| {
            view.carets(line)
                .iter()
                .map(|caret| (caret.column, caret.primary))
                .collect()
        })
        .collect();
    assert_eq!(carets, [vec![(3, false)], vec![(6, true)]]);
    assert_eq!((view.primary_line, view.primary_column), (1, 6));
}

#[test]
fn the_viewport_cuts_a_selection_into_lines() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "first\nsecond\nthird");
    run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 0, "column": 2}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 2, "column": 3, "extend": true}),
    );
    let view = viewport(&engine, doc, 0, 10);
    let spans: Vec<Vec<(u32, u32, bool)>> = view
        .lines
        .iter()
        .map(|line| {
            view.selections(line)
                .iter()
                .map(|span| (span.start, span.end, span.through_line_end))
                .collect()
        })
        .collect();
    // Start column, end column, and whether the line break is selected too.
    assert_eq!(
        spans,
        [vec![(2, 5, true)], vec![(0, 6, true)], vec![(0, 3, false)]]
    );
    // The caret of a selection is at its head.
    assert!(view.carets(&view.lines[0]).is_empty());
    assert_eq!(
        view.carets(&view.lines[2])
            .iter()
            .map(|caret| caret.column)
            .collect::<Vec<_>>(),
        [3]
    );

    // A window that starts inside the selection still sees it.
    let lower = viewport(&engine, doc, 1, 1);
    assert_eq!(
        lower
            .selections(&lower.lines[0])
            .iter()
            .map(|s| (s.start, s.end))
            .collect::<Vec<_>>(),
        [(0, 6)]
    );
}

#[test]
fn an_empty_line_inside_a_selection_is_still_marked() {
    let mut engine = Engine::new();
    let doc = document(&mut engine, "a\n\nb");
    run(&mut engine, "cursor.select_all", json!({"doc": doc}));
    let view = viewport(&engine, doc, 0, 10);
    let middle = view.selections(&view.lines[1]);
    assert_eq!(
        middle
            .iter()
            .map(|s| (s.start, s.end, s.through_line_end))
            .collect::<Vec<_>>(),
        [(0, 0, true)]
    );
}

#[test]
fn a_same_time_replacement_is_protected_until_an_explicit_save_as() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", b"abc");
    let when = fs::metadata(&path).unwrap().modified().unwrap();
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.open", json!({"path":path}))["id"].clone();
    run(&mut engine, "edit.insert", json!({"doc":doc,"text":"new "}));
    let other = scratch.file("b.txt", b"def");
    fs::File::options()
        .write(true)
        .open(&other)
        .unwrap()
        .set_modified(when)
        .unwrap();
    fs::rename(other, &path).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), when);
    assert_eq!(
        run(&mut engine, "doc.info", json!({"doc":doc}))["disk"],
        "changed"
    );
    assert_eq!(
        fails(&mut engine, "doc.save", json!({"doc":doc})),
        "disk_changed"
    );
    assert_eq!(fs::read(&path).unwrap(), b"def");
    assert_eq!(
        run(&mut engine, "doc.info", json!({"doc":doc}))["dirty"],
        true
    );
    let saved = run(&mut engine, "doc.save", json!({"doc":doc,"path":path}));
    assert_eq!(saved["disk"], "unchanged");
    assert_eq!(fs::read(&path).unwrap(), b"new abc");
    run(&mut engine, "doc.save", json!({"doc":doc}));
}

#[test]
fn reviewed_batch_is_undoable_refuses_aliases_and_preflights_every_buffer() {
    let dir = Scratch::new();
    let a = dir.file("a.py", b"pass\n");
    let b = dir.file("b.py", b"pass\n");
    let mut e = Engine::new();
    let one = run(&mut e, "doc.open", json!({"path":a}))["id"].clone();
    let two = run(&mut e, "doc.open", json!({"path":b}))["id"].clone();
    let paths = json!({"paths":[a,b]});
    let disk = json!({"paths":[a,b,dir.file("closed.py",b"pass")],"disk":true});
    assert!(e.run("edit.snapshot", disk.clone()).is_ok());
    let snapshot = run(&mut e, "edit.snapshot", paths.clone());
    let mut args = json!({"snapshot":snapshot,"edits":[
        {"path":a,"before":"pass\n","after":"x=2\n"},
        {"path":b,"before":"pass\n","after":"y=1\n"}]});
    let clean = json!({"doc":one});
    let mut duplicate = args.clone();
    duplicate["edits"][1]["path"] = json!(a);
    assert!(e.run("edit.reviewed", duplicate).is_err());
    assert_eq!(run(&mut e, "doc.info", clean.clone())["dirty"], false);
    run(&mut e, "edit.insert", json!({"doc":two,"text":"mine"}));
    assert!(e.run("edit.snapshot", disk).is_err());
    assert!(e.run("edit.reviewed", args.clone()).is_err());
    assert_eq!(run(&mut e, "doc.info", clean.clone())["dirty"], false);
    assert_eq!(run(&mut e, "doc.info", json!({"doc":two}))["dirty"], true);
    run(&mut e, "edit.undo", json!({"doc":two}));
    assert!(e.run("edit.reviewed", args.clone()).is_err());
    args["snapshot"] = run(&mut e, "edit.snapshot", paths.clone());
    assert_eq!(run(&mut e, "edit.reviewed", args.clone()), json!([a, b]));
    assert_eq!(run(&mut e, "doc.info", clean.clone())["dirty"], true);
    assert_eq!(fs::read_to_string(&a).unwrap(), "pass\n");
    run(&mut e, "edit.undo", clean.clone());
    run(&mut e, "edit.undo", json!({"doc":two}));
    assert_eq!(run(&mut e, "doc.info", clean.clone())["dirty"], false);
    args["snapshot"] = run(&mut e, "edit.snapshot", paths);
    fs::remove_file(&b).unwrap();
    assert!(e.run("edit.reviewed", args).is_err());
    assert_eq!(run(&mut e, "doc.info", clean)["dirty"], false);
    fs::hard_link(&a, &b).unwrap();
    assert!(e.run("edit.snapshot", json!({"paths":[a,b]})).is_err());
}
