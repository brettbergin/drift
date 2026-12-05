//! Which lines of an open document are not as git's index has them:
//! what the marks beside a file's lines are made from.
//!
//! The engine keeps what the index holds of a document's file
//! (`git.track`), and compares the document's text with it on a thread
//! of its own each time the text changes, so that typing never waits
//! for the comparison. What it found is on each line the shell is
//! handed to draw.

use std::fs;

use drift_kernel::{CHANGE_ADDED, CHANGE_MODIFIED, CHANGE_NONE, CHANGE_REMOVED, Engine};
use serde_json::{Value, json};

#[path = "support/repo.rs"]
mod support;
use support::{Fixture, ask, run, twenty, with_line};

/// Opens `file` of the fixture, has the engine keep what the index
/// holds of it, and waits for the first comparison.
fn tracked(fixture: &Fixture, engine: &mut Engine, workspace: u64, file: &str) -> u64 {
    let opened = run(
        engine,
        "doc.open",
        json!({"path": fixture.root().join(file)}),
    );
    let doc = opened["id"].as_u64().expect("a document");
    let answer = ask(
        engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    );
    assert_eq!(answer, json!({"tracked": true}), "{file}");
    compared(engine, doc);
    doc
}

/// Waits until the engine has compared `doc` as it is now.
fn compared(engine: &mut Engine, doc: u64) {
    for _ in 0..200 {
        if run(engine, "git.lines", json!({"doc": doc}))["current"] == true {
            return;
        }
        run(engine, "git.wait", json!({"lines": doc, "timeout_ms": 100}));
    }
    panic!("the document was never compared");
}

/// What differs, as (kind, line, count, old_line, old_count).
fn changes(engine: &mut Engine, doc: u64) -> Vec<(String, u64, u64, u64, u64)> {
    run(engine, "git.lines", json!({"doc": doc}))["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .map(|change| {
            (
                change["kind"].as_str().unwrap().to_string(),
                change["line"].as_u64().unwrap(),
                change["count"].as_u64().unwrap(),
                change["old_line"].as_u64().unwrap(),
                change["old_count"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn change(
    kind: &str,
    line: u64,
    count: u64,
    old_line: u64,
    old_count: u64,
) -> (String, u64, u64, u64, u64) {
    (kind.to_string(), line, count, old_line, old_count)
}

/// What each line of `doc` is marked with, as the shell is handed it.
fn marks(engine: &Engine, doc: u64) -> Vec<u8> {
    let viewport = engine.viewport(doc, 0, 100).expect("a viewport");
    viewport.lines.iter().map(|line| line.change).collect()
}

#[test]
fn a_file_is_compared_with_what_the_index_holds_of_it() {
    let fixture = Fixture::new();
    // The second line changed, the tenth gone, and one more at the end.
    let text = with_line(&twenty(), 2, "line two").replace("line 10\n", "") + "line 21\n";
    fixture.write("f.txt", &text);
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    assert_eq!(
        changes(&mut engine, doc),
        vec![
            change("modified", 1, 1, 1, 1),
            change("removed", 9, 0, 9, 1),
            change("added", 19, 1, 20, 0),
        ]
    );
    let lines = run(&mut engine, "git.lines", json!({"doc": doc}));
    assert_eq!(lines["tracked"], true);
    // And a file that is as the index has it has nothing to say.
    let other = tracked(&fixture, &mut engine, workspace, "other.txt");
    assert_eq!(changes(&mut engine, other), vec![]);
}

#[test]
fn what_is_typed_is_compared_without_being_saved_and_without_typing_waiting_for_it() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    assert_eq!(changes(&mut engine, doc), vec![]);

    run(
        &mut engine,
        "cursor.set",
        json!({"doc": doc, "line": 3, "column": 0}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "typed\nand more\n"}),
    );
    // The edit has answered, and the comparison has not been made on
    // its way: what is known is of the text as it was.
    let at_once = run(&mut engine, "git.lines", json!({"doc": doc}));
    assert_eq!(at_once["current"], false);
    assert_eq!(at_once["changes"], json!([]));
    compared(&mut engine, doc);
    assert_eq!(changes(&mut engine, doc), vec![change("added", 3, 2, 3, 0)]);
    assert_eq!(fixture.read("f.txt"), twenty(), "nothing was saved");

    // Taken back, it is as the index has it again.
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    compared(&mut engine, doc);
    assert_eq!(changes(&mut engine, doc), vec![]);
}

#[test]
fn whoever_listens_is_told_when_a_document_has_been_compared() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    run(&mut engine, "git.poll", json!({}));
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "typed\n"}),
    );
    // Asking for what has happened is what starts the comparing, and
    // says that there is more to come.
    let first = run(&mut engine, "git.poll", json!({}));
    assert_eq!(first["busy"], true, "{first}");
    let mut told = false;
    for _ in 0..500 {
        let polled = run(&mut engine, "git.poll", json!({}));
        told = told
            || polled["events"]
                .as_array()
                .expect("events")
                .iter()
                .any(|event| event["type"] == "lines" && event["doc"] == doc);
        if told {
            assert_eq!(
                polled["busy"], false,
                "nothing more is being compared: {polled}"
            );
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(told, "nobody was told");
    assert_eq!(changes(&mut engine, doc), vec![change("added", 0, 1, 0, 0)]);
}

#[test]
fn each_line_handed_to_the_shell_says_what_happened_to_it() {
    let fixture = Fixture::new();
    // Five lines, with no line ending after the last.
    fixture.write("five.txt", "one\ntwo\nthree\nfour\nfive");
    fixture.commit("five lines");
    // Two lines where `one` was; and one line, now the last and so
    // with no ending, where `three`, `four`, and `five` were.
    fixture.write("five.txt", "ONE\nnew\ntwo\nfour");
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "five.txt");
    assert_eq!(
        marks(&engine, doc),
        vec![
            CHANGE_MODIFIED,
            CHANGE_MODIFIED,
            CHANGE_NONE,
            CHANGE_MODIFIED
        ],
        "{:?}",
        changes(&mut engine, doc)
    );
    // Simpler: one line added, and one taken from above another.
    fixture.write(
        "f.txt",
        &(with_line(&twenty(), 1, "line 1\nadded").replace("line 5\n", "")),
    );
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    let marked = marks(&engine, doc);
    // The line that lines were taken from above says so.
    assert_eq!(
        marked[..6],
        [
            CHANGE_NONE,
            CHANGE_ADDED,
            CHANGE_NONE,
            CHANGE_NONE,
            CHANGE_NONE,
            CHANGE_REMOVED
        ]
    );
    assert!(marked[6..].iter().all(|mark| *mark == CHANGE_NONE));
    // Lines taken from the very end were above the empty line a text
    // ends with; and with everything gone, above the one line left.
    fixture.write("other.txt", "other\nmore\nlast\n");
    fixture.commit("three lines");
    fixture.write("other.txt", "other\n");
    let doc = tracked(&fixture, &mut engine, workspace, "other.txt");
    assert_eq!(marks(&engine, doc), vec![CHANGE_NONE, CHANGE_REMOVED]);
    fixture.write("other.txt", "");
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    compared(&mut engine, doc);
    assert_eq!(marks(&engine, doc), vec![CHANGE_REMOVED]);
}

#[test]
fn once_a_change_is_staged_it_is_no_longer_a_change() {
    let fixture = Fixture::new();
    fixture.write("f.txt", &with_line(&twenty(), 2, "line two"));
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    assert_eq!(
        changes(&mut engine, doc),
        vec![change("modified", 1, 1, 1, 1)]
    );
    ask(
        &mut engine,
        "git.stage",
        json!({"workspace": workspace, "paths": ["f.txt"]}),
    );
    // The index has moved: the engine is told to look at it again.
    ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    );
    compared(&mut engine, doc);
    assert_eq!(changes(&mut engine, doc), vec![]);
    assert_eq!(marks(&engine, doc)[1], CHANGE_NONE);
}

#[test]
fn a_file_git_does_not_know_and_a_document_in_no_file_have_nothing_marked() {
    let fixture = Fixture::new();
    fixture.write("new.txt", "new\nlines\n");
    let (mut engine, workspace) = fixture.engine();
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path": fixture.root().join("new.txt")}),
    );
    let doc = opened["id"].as_u64().unwrap();
    let answer = ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    );
    assert_eq!(answer, json!({"tracked": false}));
    let lines = run(&mut engine, "git.lines", json!({"doc": doc}));
    assert_eq!(
        lines,
        json!({"tracked": false, "current": true, "changes": []})
    );
    assert_eq!(marks(&engine, doc), vec![CHANGE_NONE; 3]);

    let untitled = run(&mut engine, "doc.new", json!({}))["id"]
        .as_u64()
        .unwrap();
    let answer = ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": untitled}),
    );
    assert_eq!(answer, json!({"tracked": false}));

    // A file outside the repository is not one of its files, though
    // one of its files has the same name.
    let outside = fixture.top.join("other.txt");
    fs::write(&outside, "elsewhere\n").unwrap();
    let elsewhere = run(&mut engine, "doc.open", json!({"path": outside}))["id"]
        .as_u64()
        .unwrap();
    let answer = ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": elsewhere}),
    );
    assert_eq!(answer, json!({"tracked": false}));
}

#[test]
fn a_file_that_was_tracked_and_is_no_longer_in_the_index_loses_its_marks() {
    let fixture = Fixture::new();
    fixture.write("f.txt", &with_line(&twenty(), 2, "line two"));
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    assert_eq!(marks(&engine, doc)[1], CHANGE_MODIFIED);
    fixture.git(&["rm", "-q", "--cached", "f.txt"]);
    let answer = ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    );
    assert_eq!(answer, json!({"tracked": false}));
    assert_eq!(marks(&engine, doc)[1], CHANGE_NONE);
    assert_eq!(
        run(&mut engine, "git.lines", json!({"doc": doc}))["changes"],
        json!([])
    );
}

#[test]
fn a_document_that_is_not_open_cannot_be_tracked_or_asked_about() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    let refused = engine
        .run("git.track", json!({"workspace": workspace, "doc": 999}))
        .unwrap_err();
    assert_eq!(refused.code, "no_such_document");
    let refused = engine.run("git.lines", json!({"doc": 999})).unwrap_err();
    assert_eq!(refused.code, "no_such_document");
}

/// What a comparison found is for the text it was made of: what was
/// found of text that has since changed is not put on the new text as
/// if it were about it.
#[test]
fn what_was_found_of_older_text_is_not_taken_for_news_of_the_text_as_it_is() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    // Two edits, the second before the first has been compared.
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "first\n"}),
    );
    run(&mut engine, "git.poll", json!({}));
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "second\n"}),
    );
    compared(&mut engine, doc);
    assert_eq!(changes(&mut engine, doc), vec![change("added", 0, 2, 0, 0)]);
    let _: Value = run(&mut engine, "git.poll", json!({}));
}

/// When git is turned off a document is no longer kept compared: its
/// marks go at once, and a fetching of the index's text that was out
/// when it was let go does not bring them back.
#[test]
fn a_document_let_go_of_loses_its_marks_and_is_not_tracked_again_by_what_was_out() {
    let fixture = Fixture::new();
    fixture.write("f.txt", &with_line(&twenty(), 2, "line two"));
    let (mut engine, workspace) = fixture.engine();
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    assert_eq!(marks(&engine, doc)[1], CHANGE_MODIFIED);

    // Asked again, and let go of before the answer is taken in.
    let out = run(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    )["request"]
        .as_u64()
        .expect("a request");
    assert_eq!(
        run(&mut engine, "git.untrack", json!({"doc": doc})),
        json!({})
    );
    assert_eq!(marks(&engine, doc)[1], CHANGE_NONE, "gone at once");
    let lines = run(&mut engine, "git.lines", json!({"doc": doc}));
    assert_eq!(lines["tracked"], false);
    assert_eq!(lines["changes"], json!([]));
    run(
        &mut engine,
        "git.wait",
        json!({"request": out, "timeout_ms": 30_000}),
    );
    assert_eq!(
        run(&mut engine, "git.lines", json!({"doc": doc}))["tracked"],
        false,
        "what was out is not taken for a tracking"
    );
    // Typed into, it is not compared.
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "typed\n"}),
    );
    run(&mut engine, "git.poll", json!({}));
    assert_eq!(marks(&engine, doc)[0], CHANGE_NONE);

    // Tracked again, it is marked again.
    let again = ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    );
    assert_eq!(again, json!({"tracked": true}));
    compared(&mut engine, doc);
    assert_eq!(marks(&engine, doc)[0], CHANGE_ADDED);
    // And a document that is not open cannot be let go of.
    let refused = engine.run("git.untrack", json!({"doc": 999})).unwrap_err();
    assert_eq!(refused.code, "no_such_document");
}

/// A git that writes down what it is asked, a line to a run, in `log`,
/// and then does it as the real git would.
#[cfg(unix)]
fn git_that_writes_down(fixture: &Fixture, log: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let real = String::from_utf8(
        std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let wrapper = fixture.top.join("git-that-writes-down");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            real.trim()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    wrapper
}

/// How many times git has been asked for what a file is in the index.
#[cfg(unix)]
fn fetches(log: &std::path::Path) -> usize {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains(" cat-file "))
        .count()
}

#[cfg(unix)]
#[test]
fn a_file_tracked_again_with_the_index_as_it_was_is_not_fetched_again() {
    let fixture = Fixture::new();
    fixture.write("f.txt", &with_line(&twenty(), 2, "line two"));
    let (mut engine, workspace) = fixture.engine();
    let log = fixture.top.join("asked.log");
    let program = git_that_writes_down(&fixture, &log);
    run(&mut engine, "git.configure", json!({"program": program}));
    let doc = tracked(&fixture, &mut engine, workspace, "f.txt");
    assert_eq!(fetches(&log), 1);

    // Asked again, as a window does each time it looks at how the
    // repository stands: the index has not moved, so git is not asked.
    for _ in 0..3 {
        let answer = ask(
            &mut engine,
            "git.track",
            json!({"workspace": workspace, "doc": doc}),
        );
        assert_eq!(answer, json!({"tracked": true}));
    }
    compared(&mut engine, doc);
    assert_eq!(fetches(&log), 1);
    assert_eq!(
        changes(&mut engine, doc),
        vec![change("modified", 1, 1, 1, 1)]
    );

    // Staged, the index has moved: what it now holds is fetched.
    ask(
        &mut engine,
        "git.stage",
        json!({"workspace": workspace, "paths": ["f.txt"]}),
    );
    ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    );
    compared(&mut engine, doc);
    assert_eq!(fetches(&log), 2);
    assert_eq!(changes(&mut engine, doc), vec![]);

    // And so when the index is moved by git run outside drift.
    fixture.git(&["reset", "-q", "f.txt"]);
    ask(
        &mut engine,
        "git.track",
        json!({"workspace": workspace, "doc": doc}),
    );
    compared(&mut engine, doc);
    assert_eq!(fetches(&log), 3);
    assert_eq!(
        changes(&mut engine, doc),
        vec![change("modified", 1, 1, 1, 1)]
    );
}
