//! Marks: a line a program outside the engine has marked, with a note
//! and a colour, for a window to draw in its margin. A mark is whoever
//! set it's (`owner`), stays on its line's text through edits, and is
//! listed with the line it is on now.

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn fails(engine: &mut Engine, name: &str, args: Value) -> String {
    engine
        .run(name, args)
        .expect_err("it is refused")
        .code
        .to_string()
}

/// An engine with `text` in a document, the caret at its start.
fn open(text: &str) -> (Engine, u64) {
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.new", json!({}))["id"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": text}),
    );
    run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "document_start"}),
    );
    (engine, doc)
}

/// The marks of `doc` as (owner, line, note, color).
fn marks(engine: &mut Engine, doc: u64) -> Vec<(String, u64, String, String)> {
    run(engine, "marks.list", json!({"doc": doc}))["marks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mark| {
            (
                mark["owner"].as_str().unwrap().to_string(),
                mark["line"].as_u64().unwrap(),
                mark["note"].as_str().unwrap().to_string(),
                mark["color"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn mark(owner: &str, line: u64, note: &str, color: &str) -> (String, u64, String, String) {
    (owner.into(), line, note.into(), color.into())
}

#[test]
fn a_mark_is_listed_on_its_line_with_its_note_and_colour() {
    let (mut engine, doc) = open("one\ntwo\nthree\n");
    assert!(marks(&mut engine, doc).is_empty());
    let set = run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [
            {"line": 2, "note": "fix this", "color": "red"},
            {"line": 0},
        ]}),
    );
    assert_eq!(set["marks"], 2);
    // In the order of the lines; a mark with no colour is blue, and
    // one with no note says nothing.
    assert_eq!(
        marks(&mut engine, doc),
        vec![
            mark("todo", 0, "", "blue"),
            mark("todo", 2, "fix this", "red")
        ]
    );
}

#[test]
fn a_mark_stays_on_its_text_through_edits_above_it() {
    let (mut engine, doc) = open("one\ntwo\nthree\n");
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 1, "note": "two"}]}),
    );
    // Two lines typed above it: it is two lines further down.
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "zero\nhalf\n"}),
    );
    assert_eq!(
        marks(&mut engine, doc),
        vec![mark("todo", 3, "two", "blue")]
    );
    // And back where it was when that is undone.
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(
        marks(&mut engine, doc),
        vec![mark("todo", 1, "two", "blue")]
    );
}

#[test]
fn setting_marks_replaces_that_owners_and_nobody_elses() {
    let (mut engine, doc) = open("one\ntwo\nthree\n");
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 0}, {"line": 1}]}),
    );
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "lint", "marks": [{"line": 1, "color": "yellow"}]}),
    );
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 2}]}),
    );
    assert_eq!(
        marks(&mut engine, doc),
        vec![mark("lint", 1, "", "yellow"), mark("todo", 2, "", "blue")]
    );
    // None is none of that owner's.
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": []}),
    );
    assert_eq!(marks(&mut engine, doc), vec![mark("lint", 1, "", "yellow")]);
}

#[test]
fn a_mark_past_the_end_or_in_no_colour_there_is_is_refused() {
    let (mut engine, doc) = open("one\ntwo\n");
    assert_eq!(
        fails(
            &mut engine,
            "marks.set",
            json!({"doc": doc, "owner": "todo", "marks": [{"line": 9}]})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(
            &mut engine,
            "marks.set",
            json!({"doc": doc, "owner": "todo", "marks": [{"line": 0, "color": "mauve"}]})
        ),
        "bad_arguments"
    );
    assert_eq!(
        fails(
            &mut engine,
            "marks.set",
            json!({"doc": 99, "owner": "todo", "marks": []})
        ),
        "no_such_document"
    );
    assert!(marks(&mut engine, doc).is_empty());
}

/// A file of its own, in a folder of its own, with `text` in it.
fn file(name: &str, text: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "drift-marks-{}-{name}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn open_file(path: &std::path::Path) -> (Engine, u64) {
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.open", json!({"path": path}))["id"]
        .as_u64()
        .unwrap();
    (engine, doc)
}

#[test]
fn a_file_read_again_keeps_its_marks_on_their_text() {
    let path = file("kept.txt", "one\ntwo\nthree\nfour\n");
    let (mut engine, doc) = open_file(&path);
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [
            {"line": 1, "note": "two", "color": "red"},
            {"line": 3, "note": "four"},
        ]}),
    );
    // Someone else puts two lines at the top: each mark's text is two
    // lines further down, and the marks go with it.
    std::fs::write(&path, "zero\nhalf\none\ntwo\nthree\nfour\n").unwrap();
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    assert_eq!(
        marks(&mut engine, doc),
        vec![
            mark("todo", 3, "two", "red"),
            mark("todo", 5, "four", "blue")
        ]
    );
}

#[test]
fn a_mark_whose_text_changed_on_disk_stays_on_its_line_or_goes() {
    let path = file("changed.txt", "one\ntwo\nthree\nfour\n");
    let (mut engine, doc) = open_file(&path);
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [
            {"line": 1, "note": "two"},
            {"line": 3, "note": "four"},
        ]}),
    );
    // Line 1 is other text now, and there is no line 3.
    std::fs::write(&path, "one\nTWO\nthree").unwrap();
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    assert_eq!(
        marks(&mut engine, doc),
        vec![mark("todo", 1, "two", "blue")]
    );
}

#[test]
fn the_same_text_twice_keeps_a_mark_on_the_nearer() {
    let path = file("twice.txt", "a\nx\nb\nc\nd\n");
    let (mut engine, doc) = open_file(&path);
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 1}]}),
    );
    std::fs::write(&path, "x\na\nb\nx\nc\nd\n").unwrap();
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    assert_eq!(marks(&mut engine, doc), vec![mark("todo", 0, "", "blue")]);
}

/// The revision `doc`'s marks are at.
fn revision(engine: &mut Engine, doc: u64) -> u64 {
    run(engine, "marks.list", json!({"doc": doc}))["revision"]
        .as_u64()
        .unwrap()
}

#[test]
fn the_marks_revision_moves_only_when_what_is_listed_changes() {
    let (mut engine, doc) = open("one\ntwo\nthree\n");
    let none = revision(&mut engine, doc);
    // No marks: an edit's answer says nothing of them.
    let typed = run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
    assert!(typed.get("marks").is_none());
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 1}]}),
    );
    let set = revision(&mut engine, doc);
    assert!(set > none);
    // Typing on a line moves no mark: the revision stays, in the
    // edit's answer and in the list.
    let typed = run(&mut engine, "edit.insert", json!({"doc": doc, "text": "y"}));
    assert_eq!(typed["marks"], set);
    assert_eq!(revision(&mut engine, doc), set);
    // Asked again since that revision, nothing is listed.
    let since = run(&mut engine, "marks.list", json!({"doc": doc, "since": set}));
    assert_eq!(since["unchanged"], true);
    assert!(since.get("marks").is_none());
    // A new line above the mark moves it, and the revision.
    let typed = run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "\n"}),
    );
    let moved = typed["marks"].as_u64().unwrap();
    assert!(moved > set);
    assert_eq!(revision(&mut engine, doc), moved);
    let since = run(&mut engine, "marks.list", json!({"doc": doc, "since": set}));
    assert_eq!(since["revision"], moved);
    assert_eq!(since["marks"].as_array().unwrap().len(), 1);
    // Setting the same marks again still changes the revision: a note
    // or a colour may be new.
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 2, "note": "new"}]}),
    );
    assert!(revision(&mut engine, doc) > moved);
}

#[test]
fn reading_a_file_again_moves_the_marks_revision() {
    let path = file("rev.txt", "one\ntwo\n");
    let (mut engine, doc) = open_file(&path);
    run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": [{"line": 1}]}),
    );
    let before = revision(&mut engine, doc);
    std::fs::write(&path, "one\ntwo\n").unwrap();
    let info = run(&mut engine, "doc.reload", json!({"doc": doc}));
    let after = info["marks"].as_u64().unwrap();
    assert!(after > before);
    assert_eq!(revision(&mut engine, doc), after);
}

/// Ten thousand marks in a hundred thousand lines: setting them,
/// listing them, and typing with them there each stay well inside what
/// a keystroke can spend. The limits are loose, for a slow machine
/// running an unoptimized build; what they catch is work that grows
/// with the square of the marks.
#[test]
fn ten_thousand_marks_are_set_listed_and_typed_past_quickly() {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};
    let mut text = String::new();
    for line in 0..100_000 {
        let _ = writeln!(text, "line {line} of some text that is about this long");
    }
    let (mut engine, doc) = open(&text);
    let wanted: Vec<Value> = (0..10_000)
        .map(|mark| json!({"line": mark * 10, "note": format!("note {mark}"), "color": "red"}))
        .collect();
    let started = Instant::now();
    let set = run(
        &mut engine,
        "marks.set",
        json!({"doc": doc, "owner": "todo", "marks": wanted}),
    );
    let setting = started.elapsed();
    assert_eq!(set["marks"], 10_000);

    let started = Instant::now();
    let listed = run(&mut engine, "marks.list", json!({"doc": doc}));
    let listing = started.elapsed();
    assert_eq!(listed["marks"].as_array().unwrap().len(), 10_000);
    let revision = listed["revision"].as_u64().unwrap();

    // Typing on the first line moves no mark, and says so.
    let started = Instant::now();
    for _ in 0..100 {
        let typed = run(&mut engine, "edit.insert", json!({"doc": doc, "text": "x"}));
        assert_eq!(typed["marks"], revision);
    }
    let typing = started.elapsed() / 100;

    let started = Instant::now();
    let since = run(
        &mut engine,
        "marks.list",
        json!({"doc": doc, "since": revision}),
    );
    let unchanged = started.elapsed();
    assert_eq!(since["unchanged"], true);

    eprintln!(
        "10,000 marks: set {setting:?}, list {listing:?}, a key typed {typing:?}, unchanged {unchanged:?}"
    );
    assert!(setting < Duration::from_secs(2), "set took {setting:?}");
    assert!(listing < Duration::from_secs(1), "list took {listing:?}");
    assert!(typing < Duration::from_millis(500), "a key took {typing:?}");
    assert!(
        unchanged < Duration::from_millis(50),
        "unchanged took {unchanged:?}"
    );
}
