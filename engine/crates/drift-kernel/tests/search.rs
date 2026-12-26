//! Search, through the engine's commands: across a folder's files, in
//! one document, and picked out in the text on screen.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::{Engine, MARK_BRACKET, MARK_FOUND, MARK_KEPT};
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn refused(engine: &mut Engine, name: &str, args: Value) -> &'static str {
    engine
        .run(name, args)
        .expect_err("this should be refused")
        .code
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of files, gone when this is dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-search-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in files {
            let whole = root.join(path);
            fs::create_dir_all(whole.parent().unwrap()).unwrap();
            fs::write(whole, text).unwrap();
        }
        Self(drift_buffer::file::real_path(&root).unwrap())
    }

    /// Opens the folder in `engine` and waits for its files.
    fn open(&self, engine: &mut Engine) -> u64 {
        let id = run(engine, "workspace.open", json!({"path": self.0}))["id"]
            .as_u64()
            .expect("an id");
        run(engine, "workspace.wait", json!({"workspace": id}));
        id
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample() -> Tree {
    Tree::new(&[
        ("a.txt", "first needle\nnothing\nNeedle and needle\n"),
        ("src/b.rs", "fn needle() {}\n"),
        ("c.txt", "none\n"),
    ])
}

/// Runs a search to its end and answers with all it found.
fn search(engine: &mut Engine, args: Value) -> Value {
    let id = run(engine, "search.start", args)["search"]
        .as_u64()
        .expect("a search");
    run(engine, "search.wait", json!({"search": id}));
    run(engine, "search.poll", json!({"search": id}))
}

// MARK: Across files

#[test]
fn a_folder_is_searched_and_what_is_found_comes_back_by_file_and_line() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let found = search(
        &mut engine,
        json!({"workspace": workspace, "pattern": "needle", "case_sensitive": true}),
    );
    assert_eq!(found["done"], json!(true));
    assert_eq!(found["matches"], json!(3));
    assert_eq!(found["matched_files"], json!(2));
    assert_eq!(found["searched_files"], json!(3));
    assert_eq!(found["truncated"], json!(false));
    assert_eq!(
        found["files"],
        json!([
            {"path": "a.txt", "hits": [
                {"line": 0, "column": 6, "length": 6, "text": "first needle", "text_column": 6, "replaced": null},
                {"line": 2, "column": 11, "length": 6, "text": "Needle and needle", "text_column": 11, "replaced": null},
            ]},
            {"path": "src/b.rs", "hits": [
                {"line": 0, "column": 3, "length": 6, "text": "fn needle() {}", "text_column": 3, "replaced": null},
            ]},
        ])
    );
}

#[test]
fn a_match_across_lines_in_a_folder_says_where_it_ends() {
    let tree = Tree::new(&[("a.txt", "start one\ntwo end\n")]);
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let found = search(
        &mut engine,
        json!({"workspace": workspace, "pattern": r"one\ntwo", "regex": true}),
    );
    assert_eq!(
        found["files"][0]["hits"],
        json!([
            {"line": 0, "column": 6, "length": 3, "text": "start one", "text_column": 6, "replaced": null,
             "end_line": 1, "end_column": 3},
        ])
    );
}

#[test]
fn the_options_of_a_search_are_its_arguments() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let any_case = search(
        &mut engine,
        json!({"workspace": workspace, "pattern": "NEEDLE"}),
    );
    assert_eq!(
        any_case["matches"],
        json!(4),
        "case is left out unless it is asked for"
    );
    let pattern = search(
        &mut engine,
        json!({"workspace": workspace, "pattern": r"^fn \w+", "regex": true, "case_sensitive": true}),
    );
    assert_eq!(pattern["matches"], json!(1));
    let only = search(
        &mut engine,
        json!({"workspace": workspace, "pattern": "needle", "include": ["*.rs"]}),
    );
    assert_eq!(only["files"][0]["path"], json!("src/b.rs"));
    assert_eq!(only["matched_files"], json!(1));
    let with = search(
        &mut engine,
        json!({"workspace": workspace, "pattern": "needle", "case_sensitive": true, "replacement": "pin", "limit": 2}),
    );
    assert_eq!(with["files"][0]["hits"][0]["replaced"], json!("pin"));
    assert_eq!(with["matches"], json!(2));
    assert_eq!(with["truncated"], json!(true));
}

#[test]
fn only_what_is_new_is_handed_over_when_asked_from_a_place() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let id = run(
        &mut engine,
        "search.start",
        json!({"workspace": workspace, "pattern": "needle"}),
    )["search"]
        .as_u64()
        .unwrap();
    run(&mut engine, "search.wait", json!({"search": id}));
    let rest = run(
        &mut engine,
        "search.poll",
        json!({"search": id, "after": 1}),
    );
    assert_eq!(rest["files"].as_array().unwrap().len(), 1);
    assert_eq!(rest["files"][0]["path"], json!("src/b.rs"));
    assert_eq!(
        rest["matched_files"],
        json!(2),
        "the counts are of everything"
    );
}

#[test]
fn a_new_search_of_a_folder_calls_off_the_one_before() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let first = run(
        &mut engine,
        "search.start",
        json!({"workspace": workspace, "pattern": "needle"}),
    )["search"]
        .as_u64()
        .unwrap();
    let second = run(
        &mut engine,
        "search.start",
        json!({"workspace": workspace, "pattern": "first"}),
    )["search"]
        .as_u64()
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(
        refused(&mut engine, "search.poll", json!({"search": first})),
        "no_such_search"
    );
    run(&mut engine, "search.wait", json!({"search": second}));
    run(&mut engine, "search.cancel", json!({"search": second}));
    assert_eq!(
        refused(&mut engine, "search.poll", json!({"search": second})),
        "no_such_search",
        "a search that was called off is gone"
    );
}

#[test]
fn a_pattern_that_cannot_be_read_is_an_error_with_the_reason() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let error = engine
        .run(
            "search.start",
            json!({"workspace": workspace, "pattern": "(", "regex": true}),
        )
        .expect_err("no search starts");
    assert_eq!(error.code, "bad_pattern");
    assert!(error.message.contains("unclosed"), "{}", error.message);
    assert_eq!(
        refused(
            &mut engine,
            "search.start",
            json!({"workspace": 999, "pattern": "x"})
        ),
        "no_such_workspace"
    );
}

#[test]
fn text_that_is_open_and_not_saved_is_searched_as_it_is() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let view = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("c.txt")}),
    )["view"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "a needle typed just now\n"}),
    );
    let found = search(
        &mut engine,
        json!({"workspace": workspace, "pattern": "needle", "case_sensitive": true}),
    );
    let paths: Vec<&str> = found["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, vec!["a.txt", "c.txt", "src/b.rs"]);
}

#[test]
fn replacing_writes_the_files_and_leaves_alone_the_ones_with_unsaved_changes() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    // One file open and clean, one open with something typed in it.
    let clean = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("src/b.rs")}),
    );
    let dirty = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("a.txt")}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": dirty["view"], "text": "typed "}),
    );
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace": workspace, "pattern": "needle", "case_sensitive": true, "replacement": "pin"}),
    );
    assert_eq!(done["files"], json!(["src/b.rs"]));
    assert_eq!(done["replacements"], json!(1));
    assert_eq!(done["skipped"], json!(["a.txt"]));
    assert_eq!(done["failed"], json!([]));
    assert_eq!(tree.read("src/b.rs"), "fn pin() {}\n");
    assert_eq!(
        tree.read("a.txt"),
        "first needle\nnothing\nNeedle and needle\n"
    );
    // The open, unchanged document now shows what is on disk.
    assert_eq!(done["reloaded"], json!([clean["id"]]));
    let text = run(
        &mut engine,
        "doc.text",
        json!({"view": clean["view"], "start": 0, "end": 100}),
    );
    assert_eq!(text, json!("fn pin() {}\n"));
    let info = run(&mut engine, "doc.info", json!({"view": clean["view"]}));
    assert_eq!(info["dirty"], json!(false));
    assert_eq!(info["disk"], json!("unchanged"));
}

#[test]
fn replacing_can_be_kept_to_some_of_the_files() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace": workspace, "pattern": "needle", "replacement": "pin", "files": ["a.txt"]}),
    );
    assert_eq!(done["files"], json!(["a.txt"]));
    assert_eq!(done["replacements"], json!(3));
    assert_eq!(tree.read("a.txt"), "first pin\nnothing\npin and pin\n");
    assert_eq!(tree.read("src/b.rs"), "fn needle() {}\n");
    assert_eq!(
        refused(
            &mut engine,
            "search.replace",
            json!({"workspace": workspace, "pattern": "needle"})
        ),
        "bad_arguments",
        "a replace says what to put in"
    );
}

#[test]
fn a_replace_can_leave_out_a_file_or_some_of_its_matches() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let done = run(
        &mut engine,
        "search.replace",
        json!({
            "workspace": workspace, "pattern": "needle", "replacement": "pin",
            "leave_out": [
                {"path": "src/b.rs"},
                {"path": "a.txt", "hits": [{"line": 2, "column": 0}]},
            ],
        }),
    );
    assert_eq!(done["files"], json!(["a.txt"]));
    assert_eq!(done["replacements"], json!(2));
    assert_eq!(
        done["skipped"],
        json!([]),
        "left out is not a file that could not be changed"
    );
    assert_eq!(tree.read("a.txt"), "first pin\nnothing\nNeedle and pin\n");
    assert_eq!(tree.read("src/b.rs"), "fn needle() {}\n");
}

// MARK: Picked out on screen

/// The marks on each of the first `count` lines of `view`: the columns
/// each starts and ends at, and its kind.
fn marks(engine: &Engine, view: u64, count: u32) -> Vec<Vec<(u32, u32, u8)>> {
    let viewport = engine.viewport(view, 0, count).expect("a viewport");
    viewport
        .lines
        .iter()
        .map(|line| {
            viewport
                .marks(line)
                .iter()
                .map(|mark| (mark.start, mark.end, mark.kind))
                .collect()
        })
        .collect()
}

fn document(engine: &mut Engine, text: &str) -> u64 {
    run(engine, "doc.new", json!({"text": text}))["view"]
        .as_u64()
        .unwrap()
}

#[test]
fn what_is_being_looked_for_is_marked_in_every_document() {
    let mut engine = Engine::new();
    let one = document(&mut engine, "a needle\nno\nneedle needle\n");
    let two = document(&mut engine, "\u{1d11e} needle\n");
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 0, "pattern": "needle", "case_sensitive": true}),
    );
    assert_eq!(
        marks(&engine, one, 3),
        vec![
            vec![(2, 8, MARK_FOUND)],
            vec![],
            vec![(0, 6, MARK_FOUND), (7, 13, MARK_FOUND)],
        ]
    );
    // In UTF-16 columns: the clef is two.
    assert_eq!(marks(&engine, two, 1), vec![vec![(3, 9, MARK_FOUND)]]);
    run(&mut engine, "highlight.clear", json!({"slot": 0}));
    assert_eq!(marks(&engine, one, 3), vec![vec![], vec![], vec![]]);
}

#[test]
fn several_things_can_be_marked_at_once_each_in_its_own_kind() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "alpha beta alpha gamma\n");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 3}),
    );
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 1, "pattern": "alpha"}),
    );
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 2, "pattern": "GAMMA"}),
    );
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 0, "pattern": r"b\w+", "regex": true}),
    );
    assert_eq!(
        marks(&engine, view, 1),
        vec![vec![
            (0, 5, MARK_FOUND + 1),
            (6, 10, MARK_FOUND),
            (11, 16, MARK_FOUND + 1),
            (17, 22, MARK_FOUND + 2),
        ]]
    );
    assert_eq!(
        run(&mut engine, "highlight.list", json!({})),
        json!({"highlights": [
            {"slot": 0, "pattern": r"b\w+", "regex": true, "case_sensitive": false, "whole_word": false},
            {"slot": 1, "pattern": "alpha", "regex": false, "case_sensitive": false, "whole_word": false},
            {"slot": 2, "pattern": "GAMMA", "regex": false, "case_sensitive": false, "whole_word": false},
        ]})
    );
    // A slot set again is replaced.
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 1, "pattern": "alpha", "whole_word": true, "case_sensitive": true}),
    );
    run(&mut engine, "highlight.clear", json!({"slot": 0}));
    run(&mut engine, "highlight.clear", json!({"slot": 2}));
    assert_eq!(
        marks(&engine, view, 1),
        vec![vec![(0, 5, MARK_FOUND + 1), (11, 16, MARK_FOUND + 1)]]
    );
}

/// As [`marks`], for what is drawn for whoever is looking as `scope`.
fn marks_for(engine: &Engine, scope: u64, view: u64, count: u32) -> Vec<Vec<(u32, u32, u8)>> {
    let viewport = engine
        .viewport_for(scope, view, 0, count)
        .expect("a viewport");
    viewport
        .lines
        .iter()
        .map(|line| {
            viewport
                .marks(line)
                .iter()
                .map(|mark| (mark.start, mark.end, mark.kind))
                .collect()
        })
        .collect()
}

#[test]
fn each_scope_looks_for_its_own_thing_and_the_pins_are_everyones() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "alpha beta gamma\n");
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 0, "scope": 7, "pattern": "alpha"}),
    );
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 0, "scope": 9, "pattern": "beta"}),
    );
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 1, "pattern": "gamma"}),
    );
    let pin = (11, 16, MARK_FOUND + 1);
    assert_eq!(
        marks_for(&engine, 7, view, 1),
        vec![vec![(0, 5, MARK_FOUND), pin]]
    );
    assert_eq!(
        marks_for(&engine, 9, view, 1),
        vec![vec![(6, 10, MARK_FOUND), pin]]
    );
    assert_eq!(
        marks(&engine, view, 1),
        vec![vec![pin]],
        "scope 0 has looked for nothing"
    );
    assert_eq!(
        run(&mut engine, "highlight.list", json!({"scope": 9})),
        json!({"highlights": [
            {"slot": 0, "pattern": "beta", "regex": false, "case_sensitive": false, "whole_word": false},
            {"slot": 1, "pattern": "gamma", "regex": false, "case_sensitive": false, "whole_word": false},
        ]})
    );
    // Letting go of one scope's leaves the other's alone.
    run(
        &mut engine,
        "highlight.clear",
        json!({"slot": 0, "scope": 7}),
    );
    assert_eq!(marks_for(&engine, 7, view, 1), vec![vec![pin]]);
    assert_eq!(
        marks_for(&engine, 9, view, 1),
        vec![vec![(6, 10, MARK_FOUND), pin]]
    );
    // A pin is everyone's, so it has no scope.
    assert_eq!(
        refused(
            &mut engine,
            "highlight.set",
            json!({"slot": 2, "scope": 9, "pattern": "x"})
        ),
        "bad_arguments"
    );
}

#[test]
fn a_match_across_lines_is_marked_on_each_of_them_wherever_the_view_starts() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "x one\ntwo y\nno\n");
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 0, "pattern": r"one\ntwo", "regex": true}),
    );
    assert_eq!(
        marks(&engine, view, 3),
        vec![vec![(2, 5, MARK_FOUND)], vec![(0, 3, MARK_FOUND)], vec![]]
    );
    // A view that starts on its second line still shows that part.
    let viewport = engine.viewport(view, 1, 1).expect("a viewport");
    let shown: Vec<(u32, u32, u8)> = viewport
        .marks(&viewport.lines[0])
        .iter()
        .map(|mark| (mark.start, mark.end, mark.kind))
        .collect();
    assert_eq!(shown, vec![(0, 3, MARK_FOUND)]);
}

#[test]
fn the_bracket_by_the_caret_is_still_marked_among_them() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "f(needle)\n");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 1}),
    );
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 0, "pattern": "needle"}),
    );
    assert_eq!(
        marks(&engine, view, 1),
        vec![vec![
            (1, 2, MARK_BRACKET),
            (2, 8, MARK_FOUND),
            (8, 9, MARK_BRACKET)
        ]]
    );
}

#[test]
fn a_highlight_that_cannot_be_read_or_has_no_slot_is_refused() {
    let mut engine = Engine::new();
    assert_eq!(
        refused(
            &mut engine,
            "highlight.set",
            json!({"slot": 0, "pattern": "(", "regex": true})
        ),
        "bad_pattern"
    );
    assert_eq!(
        refused(
            &mut engine,
            "highlight.set",
            json!({"slot": 99, "pattern": "x"})
        ),
        "bad_arguments"
    );
    assert_eq!(
        refused(
            &mut engine,
            "highlight.set",
            json!({"slot": 0, "pattern": ""})
        ),
        "bad_pattern"
    );
}

// MARK: In one document

fn selection(engine: &mut Engine, view: u64) -> (u64, u64) {
    let state = run(engine, "view.state", json!({"view": view}));
    (
        state["selection"]["start"].as_u64().unwrap(),
        state["selection"]["end"].as_u64().unwrap(),
    )
}

#[test]
fn find_selects_the_next_match_after_the_caret_and_goes_round() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two one\nthree one\n");
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one"}),
    );
    assert_eq!(found["found"], json!(true));
    assert_eq!(found["wrapped"], json!(false));
    assert_eq!(found["count"], json!(3));
    assert_eq!(found["index"], json!(1));
    assert_eq!(selection(&mut engine, view), (0, 3));
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one"}),
    );
    assert_eq!(found["index"], json!(2));
    assert_eq!(selection(&mut engine, view), (8, 11));
    run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one"}),
    );
    assert_eq!(selection(&mut engine, view), (18, 21));
    let round = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one"}),
    );
    assert_eq!(round["wrapped"], json!(true));
    assert_eq!(round["index"], json!(1));
    assert_eq!(selection(&mut engine, view), (0, 3));
}

#[test]
fn while_a_pattern_is_being_typed_its_match_stays_where_it_started() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "two one two one\n");
    for (typed, selected) in [
        ("o", (2, 3)),
        ("on", (4, 6)),
        ("one", (4, 7)),
        ("one t", (4, 9)),
    ] {
        let found = run(
            &mut engine,
            "find.next",
            json!({"view": view, "pattern": typed, "incremental": true}),
        );
        assert_eq!(found["found"], json!(true), "{typed}");
        assert_eq!(selection(&mut engine, view), selected, "{typed}");
    }
    // Without it, the same pattern again moves on.
    run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one"}),
    );
    assert_eq!(selection(&mut engine, view), (12, 15));
}

#[test]
fn find_goes_backward_too() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two one\nthree one\n");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 9}),
    );
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one", "backward": true}),
    );
    assert_eq!(found["wrapped"], json!(false));
    assert_eq!(selection(&mut engine, view), (0, 3));
    let round = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one", "backward": true}),
    );
    assert_eq!(round["wrapped"], json!(true));
    assert_eq!(selection(&mut engine, view), (18, 21));
}

#[test]
fn find_with_nothing_to_find_leaves_the_caret_and_says_so() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two\n");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 4}),
    );
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "zebra"}),
    );
    assert_eq!(found["found"], json!(false));
    assert_eq!(found["count"], json!(0));
    assert_eq!(selection(&mut engine, view), (4, 4));
    assert_eq!(
        refused(
            &mut engine,
            "find.next",
            json!({"view": view, "pattern": "(", "regex": true})
        ),
        "bad_pattern"
    );
}

#[test]
fn find_counts_in_utf16_units_and_takes_the_same_options() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "\u{1d11e} Cat cat category\n");
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "cat", "case_sensitive": true, "whole_word": true}),
    );
    assert_eq!(found["count"], json!(1));
    assert_eq!(selection(&mut engine, view), (7, 10));
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": r"c\w+y", "regex": true}),
    );
    assert_eq!(found["found"], json!(true));
    assert_eq!(selection(&mut engine, view), (11, 19));
}

#[test]
fn find_and_replace_run_across_lines_when_the_pattern_says_where_a_line_ends() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "x one\ntwo y\none\nthree\n");
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": r"one\ntwo", "regex": true}),
    );
    assert_eq!(found["count"], json!(1));
    assert_eq!(selection(&mut engine, view), (2, 9));
    let done = run(
        &mut engine,
        "find.replace",
        json!({"view": view, "pattern": r"(\w+)\n(t\w+)", "regex": true, "replacement": "$2 $1", "all": true}),
    );
    assert_eq!(done["replaced"], json!(2));
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"view": view, "start": 0, "end": 100})
        ),
        json!("x two one y\nthree one\n")
    );
}

#[test]
fn a_find_can_be_kept_to_what_was_selected_and_that_follows_the_edits() {
    let mut engine = Engine::new();
    let opened = run(
        &mut engine,
        "doc.new",
        json!({"text": "one two\none two\none two\n"}),
    );
    let (doc, view) = (
        opened["id"].as_u64().unwrap(),
        opened["view"].as_u64().unwrap(),
    );
    let other = document(&mut engine, "one\n");
    // Nothing selected is nothing to keep to.
    assert_eq!(
        run(
            &mut engine,
            "find.within",
            json!({"view": view, "keep": true})
        ),
        json!({"stretches": 0})
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 0}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 2, "column": 0, "extend": true}),
    );
    assert_eq!(
        run(
            &mut engine,
            "find.within",
            json!({"view": view, "keep": true})
        ),
        json!({"stretches": 1})
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 0}),
    );
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one", "within": true}),
    );
    assert_eq!(found["count"], json!(1));
    assert_eq!(selection(&mut engine, view), (8, 11));
    let again = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one", "within": true}),
    );
    assert_eq!(again["wrapped"], json!(true));
    assert_eq!(selection(&mut engine, view), (8, 11));
    // Without it, the whole document.
    let all = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one"}),
    );
    assert_eq!(all["count"], json!(3));
    // Replace All keeps to it too, and what is kept grows and shrinks
    // with what is replaced in it.
    let done = run(
        &mut engine,
        "find.replace",
        json!({"view": view, "pattern": "two", "replacement": "2", "all": true, "within": true}),
    );
    assert_eq!(done["replaced"], json!(1));
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"view": view, "start": 0, "end": 100})
        ),
        json!("one two\none 2\none two\n")
    );
    let found = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": r"one 2\n", "regex": true, "within": true}),
    );
    assert_eq!(
        found["count"],
        json!(1),
        "the kept stretch is the line it was"
    );
    // Picked out, it is in that document and in what is kept only.
    run(
        &mut engine,
        "highlight.set",
        json!({"slot": 0, "pattern": "one", "within": doc}),
    );
    assert_eq!(
        marks(&engine, view, 3),
        vec![vec![], vec![(0, 3, MARK_FOUND), (0, 5, MARK_KEPT)], vec![]]
    );
    assert_eq!(marks(&engine, other, 1), vec![vec![]]);
    // Let go of, nothing is kept, and a find kept to it finds nothing.
    assert_eq!(
        run(
            &mut engine,
            "find.within",
            json!({"view": view, "keep": false})
        ),
        json!({"stretches": 0})
    );
    let none = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one", "within": true}),
    );
    assert_eq!(none["count"], json!(0));
}

#[test]
fn what_a_find_is_kept_to_is_marked_and_the_mark_follows_the_edits() {
    let mut engine = Engine::new();
    let opened = run(
        &mut engine,
        "doc.new",
        json!({"text": "one two\none two\n\none two\n"}),
    );
    let view = opened["view"].as_u64().unwrap();
    let other = run(&mut engine, "view.open", json!({"view": view}))["view"]
        .as_u64()
        .unwrap();
    assert_eq!(marks(&engine, view, 4), vec![vec![]; 4]);
    // From the middle of the first line to the middle of the last.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 4}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 3, "column": 3, "extend": true}),
    );
    run(
        &mut engine,
        "find.within",
        json!({"view": view, "keep": true}),
    );
    // With nothing looked for yet, and on each line as much as is
    // kept of it; a line with nothing on it has nothing to mark.
    let kept = vec![
        vec![(4, 7, MARK_KEPT)],
        vec![(0, 7, MARK_KEPT)],
        vec![],
        vec![(0, 3, MARK_KEPT)],
    ];
    assert_eq!(marks(&engine, view, 4), kept);
    assert_eq!(
        marks(&engine, other, 4),
        kept,
        "every view of the document shows it"
    );
    // Typing inside what is kept makes it longer.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 3}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "!!"}),
    );
    assert_eq!(marks(&engine, view, 2)[1], vec![(0, 9, MARK_KEPT)]);
    run(
        &mut engine,
        "find.within",
        json!({"view": view, "keep": false}),
    );
    assert_eq!(marks(&engine, view, 4), vec![vec![]; 4]);
}

#[test]
fn replace_in_a_document_changes_the_selected_match_and_moves_on() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one two one\n");
    run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "one"}),
    );
    let done = run(
        &mut engine,
        "find.replace",
        json!({"view": view, "pattern": "one", "replacement": "1"}),
    );
    assert_eq!(done["replaced"], json!(1));
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"view": view, "start": 0, "end": 100})
        ),
        json!("1 two one\n")
    );
    assert_eq!(
        selection(&mut engine, view),
        (6, 9),
        "the next one is selected"
    );
    // With no match selected, it only finds.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 0}),
    );
    let done = run(
        &mut engine,
        "find.replace",
        json!({"view": view, "pattern": "one", "replacement": "1"}),
    );
    assert_eq!(done["replaced"], json!(0));
    assert_eq!(selection(&mut engine, view), (6, 9));
}

#[test]
fn replace_all_in_a_document_is_one_step_to_undo() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "get_a(x) get_b(y)\nget_c(z)\n");
    let done = run(
        &mut engine,
        "find.replace",
        json!({"view": view, "pattern": r"get_(\w)\((\w)\)", "regex": true, "replacement": "$2.$1", "all": true}),
    );
    assert_eq!(done["replaced"], json!(3));
    assert_eq!(done["count"], json!(0), "none are left to find");
    assert_eq!(done["found"], json!(false));
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"view": view, "start": 0, "end": 100})
        ),
        json!("x.a y.b\nz.c\n")
    );
    run(&mut engine, "edit.undo", json!({"view": view}));
    assert_eq!(
        run(
            &mut engine,
            "doc.text",
            json!({"view": view, "start": 0, "end": 100})
        ),
        json!("get_a(x) get_b(y)\nget_c(z)\n")
    );
}

#[test]
fn a_replace_across_files_can_be_undone_once() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let clean = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("src/b.rs")}),
    );
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace": workspace, "pattern": "needle", "replacement": "pin"}),
    );
    assert_eq!(done["files"], json!(["a.txt", "src/b.rs"]));
    let undo = done["undo"].as_u64().expect("an undo");
    assert_eq!(tree.read("a.txt"), "first pin\nnothing\npin and pin\n");

    let undone = run(&mut engine, "search.undo", json!({"undo": undo}));
    assert_eq!(undone["files"], json!(["a.txt", "src/b.rs"]));
    assert_eq!(undone["changed"], json!([]));
    assert_eq!(undone["skipped"], json!([]));
    assert_eq!(undone["failed"], json!([]));
    assert_eq!(undone["reloaded"], json!([clean["id"]]));
    assert_eq!(
        tree.read("a.txt"),
        "first needle\nnothing\nNeedle and needle\n"
    );
    assert_eq!(tree.read("src/b.rs"), "fn needle() {}\n");
    let text = run(
        &mut engine,
        "doc.text",
        json!({"view": clean["view"], "start": 0, "end": 100}),
    );
    assert_eq!(text, json!("fn needle() {}\n"));
    // It is gone once used.
    assert_eq!(
        refused(&mut engine, "search.undo", json!({"undo": undo})),
        "no_such_undo"
    );
}

#[test]
fn undoing_a_replace_leaves_alone_a_file_changed_since() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace": workspace, "pattern": "needle", "replacement": "pin"}),
    );
    let undo = done["undo"].as_u64().expect("an undo");
    // One changed on disk since, one open with something typed in it.
    fs::write(tree.0.join("a.txt"), "rewritten\n").unwrap();
    let dirty = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("src/b.rs")}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": dirty["view"], "text": "typed "}),
    );
    let undone = run(&mut engine, "search.undo", json!({"undo": undo}));
    assert_eq!(undone["files"], json!([]));
    assert_eq!(undone["changed"], json!(["a.txt"]));
    assert_eq!(undone["skipped"], json!(["src/b.rs"]));
    assert_eq!(tree.read("a.txt"), "rewritten\n");
    assert_eq!(tree.read("src/b.rs"), "fn pin() {}\n");
}

#[test]
fn only_the_last_replaces_of_a_folder_are_kept_to_undo() {
    let tree = Tree::new(&[("a.txt", "0\n")]);
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let mut undos = Vec::new();
    for step in 0..10 {
        let done = run(
            &mut engine,
            "search.replace",
            json!({"workspace": workspace, "pattern": step.to_string(), "replacement": (step + 1).to_string()}),
        );
        undos.push(done["undo"].as_u64().expect("an undo"));
    }
    assert_eq!(tree.read("a.txt"), "10\n");
    // The oldest are let go; the newest undo in turn.
    assert_eq!(
        refused(&mut engine, "search.undo", json!({"undo": undos[0]})),
        "no_such_undo"
    );
    for undo in undos.iter().rev().take(3) {
        run(&mut engine, "search.undo", json!({"undo": undo}));
    }
    assert_eq!(tree.read("a.txt"), "7\n");
}

#[test]
fn a_replace_that_changes_nothing_has_nothing_to_undo() {
    let tree = sample();
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace": workspace, "pattern": "absent", "replacement": "pin"}),
    );
    assert_eq!(done["undo"], json!(null));
}

#[test]
fn a_search_says_which_of_its_results_are_out_of_date() {
    let tree = Tree::new(&[
        ("a.txt", "needle\n"),
        ("b.txt", "needle\n"),
        ("c.txt", "needle\n"),
        ("d.txt", "needle\n"),
        ("e.txt", "nothing\n"),
    ]);
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let open = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("c.txt")}),
    );
    let id = run(
        &mut engine,
        "search.start",
        json!({"workspace": workspace, "pattern": "needle"}),
    )["search"]
        .as_u64()
        .expect("a search");
    run(&mut engine, "search.wait", json!({"search": id}));
    assert_eq!(
        run(&mut engine, "search.stale", json!({"search": id})),
        json!({"files": [], "unmatched_changed": []})
    );
    // Changed on disk, gone, typed in, and written again as it was: the
    // first three are out of date; the last is not. A file the search
    // found nothing in that has changed is named apart.
    fs::write(tree.0.join("a.txt"), "needle moved\n").unwrap();
    fs::remove_file(tree.0.join("b.txt")).unwrap();
    run(
        &mut engine,
        "edit.insert",
        json!({"view": open["view"], "text": "typed "}),
    );
    fs::write(tree.0.join("d.txt"), "needle\n").unwrap();
    fs::write(tree.0.join("e.txt"), "something\n").unwrap();
    assert_eq!(
        run(&mut engine, "search.stale", json!({"search": id})),
        json!({"files": ["a.txt", "b.txt", "c.txt"], "unmatched_changed": ["e.txt"]})
    );
    assert_eq!(
        refused(&mut engine, "search.stale", json!({"search": 999_999})),
        "no_such_search"
    );
}

#[test]
fn a_search_of_unsaved_text_is_out_of_date_once_that_text_changes() {
    let tree = Tree::new(&[("a.txt", "plain\n")]);
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let open = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("a.txt")}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": open["view"], "text": "needle "}),
    );
    let id = run(
        &mut engine,
        "search.start",
        json!({"workspace": workspace, "pattern": "needle"}),
    )["search"]
        .as_u64()
        .expect("a search");
    run(&mut engine, "search.wait", json!({"search": id}));
    // What was searched is what is in the editor, not what is on disk.
    assert_eq!(
        run(&mut engine, "search.stale", json!({"search": id})),
        json!({"files": [], "unmatched_changed": []})
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": open["view"], "text": "more "}),
    );
    assert_eq!(
        run(&mut engine, "search.stale", json!({"search": id})),
        json!({"files": ["a.txt"], "unmatched_changed": []})
    );
}

#[test]
fn a_search_notices_a_file_it_found_nothing_in_that_has_changed() {
    let tree = Tree::new(&[
        ("a.txt", "needle\n"),
        ("b.txt", "plain\n"),
        ("c.txt", "plain\n"),
        ("d.txt", "plain\n"),
    ]);
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let open = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("c.txt")}),
    );
    let id = run(
        &mut engine,
        "search.start",
        json!({"workspace": workspace, "pattern": "needle"}),
    )["search"]
        .as_u64()
        .expect("a search");
    run(&mut engine, "search.wait", json!({"search": id}));
    assert_eq!(
        run(&mut engine, "search.stale", json!({"search": id})),
        json!({"files": [], "unmatched_changed": []})
    );
    // Now matching on disk, typed into in the editor, and gone: each is
    // named, though none of them had a match; the file with a match is
    // left to `files`.
    fs::write(tree.0.join("b.txt"), "a needle now\n").unwrap();
    run(
        &mut engine,
        "edit.insert",
        json!({"view": open["view"], "text": "needle "}),
    );
    fs::remove_file(tree.0.join("d.txt")).unwrap();
    assert_eq!(
        run(&mut engine, "search.stale", json!({"search": id})),
        json!({"files": [], "unmatched_changed": ["b.txt", "c.txt", "d.txt"]})
    );
}

// MARK: Finding in large documents

/// About `bytes` of lines of every length up to a few hundred bytes,
/// some with a word to find in them, so that however a large text is cut
/// up to be looked through, matches sit at every distance from the cuts.
fn large_text(bytes: usize) -> String {
    let mut text = String::with_capacity(bytes + 512);
    let mut line = 0usize;
    while text.len() < bytes {
        let width = line * 37 % 300;
        if line % 11 == 3 {
            text.push_str("Needle ");
        }
        text.push_str(&"x".repeat(width));
        if line % 7 == 2 {
            text.push_str(" needle");
        }
        text.push('\n');
        line += 1;
    }
    text
}

/// What `find.next` says about `pattern` in the document of `view`.
fn found(engine: &mut Engine, view: u64, pattern: Value) -> Value {
    let mut args = pattern;
    args["view"] = json!(view);
    run(engine, "find.next", args)
}

#[test]
fn find_looks_through_a_document_over_64_mb() {
    let mut engine = Engine::new();
    let mut text = "plain line\n".repeat(7 << 20);
    text.push_str("the needle is here\n");
    assert!(text.len() > 64 << 20);
    let view = document(&mut engine, &text);
    let plain = found(&mut engine, view, json!({"pattern": "needle"}));
    assert_eq!(plain["found"], json!(true));
    assert_eq!(plain["count"], json!(1));
    let at = text.find("needle").unwrap();
    assert_eq!(selection(&mut engine, view), (at as u64, at as u64 + 6));
    let regex = found(
        &mut engine,
        view,
        json!({"pattern": r"^the \w+", "regex": true}),
    );
    assert_eq!(regex["count"], json!(1));
}

#[test]
fn find_counts_in_a_large_document_as_in_the_text_itself() {
    let mut engine = Engine::new();
    let text = large_text(9 << 20);
    let view = document(&mut engine, &text);
    let needles = text.matches("needle").count();
    let any_case = needles + text.matches("Needle").count();
    let line_ends = text
        .lines()
        .filter(|line| line.ends_with(" needle"))
        .count();
    for (pattern, count) in [
        (
            json!({"pattern": "needle", "case_sensitive": true}),
            needles,
        ),
        (json!({"pattern": "needle"}), any_case),
        (json!({"pattern": "NEEDLE", "whole_word": true}), any_case),
        (
            json!({"pattern": r" needle$", "regex": true, "case_sensitive": true}),
            line_ends,
        ),
        (
            json!({"pattern": r"^Needle", "regex": true, "case_sensitive": true}),
            text.matches("Needle").count(),
        ),
    ] {
        let answer = found(&mut engine, view, pattern.clone());
        assert_eq!(answer["count"], json!(count), "{pattern}");
    }
}

#[test]
fn replace_all_in_a_large_document_replaces_every_match() {
    let mut engine = Engine::new();
    let text = large_text(9 << 20);
    let view = document(&mut engine, &text);
    let done = run(
        &mut engine,
        "find.replace",
        json!({"view": view, "pattern": r"(n)eedle", "regex": true, "case_sensitive": true, "replacement": "${1}ail", "all": true}),
    );
    assert_eq!(done["replaced"], json!(text.matches("needle").count()));
    assert_eq!(done["count"], json!(0));
    let now = run(
        &mut engine,
        "doc.text",
        json!({"view": view, "start": 0, "end": text.len() + 10}),
    );
    assert!(
        now.as_str() == Some(text.replace("needle", "nail").as_str()),
        "the text differs"
    );
}

#[test]
fn a_pattern_across_lines_is_found_in_a_document_over_64_mb() {
    let mut engine = Engine::new();
    let mut text = "plain line\n".repeat(7 << 20);
    text.push_str("the needle\nis here\n");
    let view = document(&mut engine, &text);
    for pattern in [
        json!({"pattern": "needle\nis", "case_sensitive": true}),
        json!({"pattern": r"needle\n\w+", "regex": true}),
    ] {
        let answer = found(&mut engine, view, pattern.clone());
        assert_eq!(answer["count"], json!(1), "{pattern}");
        let at = text.find("needle").unwrap() as u64;
        assert_eq!(selection(&mut engine, view).0, at, "{pattern}");
    }
}

#[test]
fn a_pattern_across_lines_counts_in_a_large_document_as_in_the_text_itself() {
    let mut engine = Engine::new();
    let text = large_text(9 << 20);
    let view = document(&mut engine, &text);
    let joined = text.matches(" needle\nNeedle").count();
    let line_starts = text.matches("x\nx").count();
    for (pattern, count) in [
        (
            json!({"pattern": " needle\nNeedle", "case_sensitive": true}),
            joined,
        ),
        (json!({"pattern": " NEEDLE\nneedle"}), joined),
        (
            json!({"pattern": r"needle$\n^Needle", "regex": true, "case_sensitive": true}),
            joined,
        ),
        (
            json!({"pattern": "x\nx", "case_sensitive": true}),
            line_starts,
        ),
        (
            json!({"pattern": r"x\nx", "regex": true, "whole_word": true}),
            0,
        ),
    ] {
        let answer = found(&mut engine, view, pattern.clone());
        assert_eq!(answer["count"], json!(count), "{pattern}");
    }
}

#[test]
fn replace_all_across_lines_in_a_large_document_replaces_every_match() {
    let mut engine = Engine::new();
    let text = large_text(9 << 20);
    let view = document(&mut engine, &text);
    let done = run(
        &mut engine,
        "find.replace",
        json!({"view": view, "pattern": r"(needle)\n(Needle)", "regex": true, "case_sensitive": true, "replacement": "$2+$1", "all": true}),
    );
    assert_eq!(
        done["replaced"],
        json!(text.matches("needle\nNeedle").count())
    );
    let now = run(
        &mut engine,
        "doc.text",
        json!({"view": view, "start": 0, "end": text.len() + 10}),
    );
    assert!(
        now.as_str() == Some(text.replace("needle\nNeedle", "Needle+needle").as_str()),
        "the text differs"
    );
}

#[test]
fn the_start_or_end_of_everything_in_a_document_over_64_mb_is_still_too_large() {
    let mut engine = Engine::new();
    let view = document(&mut engine, &"plain line\n".repeat(7 << 20));
    assert_eq!(
        refused(
            &mut engine,
            "find.next",
            json!({"view": view, "pattern": r"line\n\z", "regex": true})
        ),
        "too_large"
    );
}

// MARK: Windows line endings and a byte order mark

/// How many matches of `pattern`, a regular expression, Find counts in
/// the file at `path` of `tree`, opened as a document.
fn find_counts(engine: &mut Engine, tree: &Tree, path: &str, pattern: &str) -> Value {
    let opened = run(engine, "doc.open", json!({"path": tree.0.join(path)}));
    let found = run(
        engine,
        "find.next",
        json!({"view": opened["view"], "pattern": pattern, "regex": true, "case_sensitive": true}),
    );
    found["count"].clone()
}

#[test]
fn find_and_replace_in_files_agree_on_where_a_line_starts_and_ends() {
    // (the file, what is looked for, what it becomes, how many there
    // are, and the file afterwards)
    let cases: [(&str, &str, &str, u64, &str); 6] = [
        ("test\r\ntest\r\n", "test$", "ok", 2, "ok\r\nok\r\n"),
        ("test\ntest\n", "test$", "ok", 2, "ok\nok\n"),
        ("\u{feff}abc\n", "^abc", "x", 1, "\u{feff}x\n"),
        ("abc\n", "^abc", "x", 1, "x\n"),
        ("aa\r\nbb\r\n", "(.+)$", "|", 2, "|\r\n|\r\n"),
        ("aa\r\nbb\r\n", r"[\n]", "|", 2, "aa|bb|"),
    ];
    for (text, pattern, replacement, count, after) in cases {
        let tree = Tree::new(&[("a.txt", text)]);
        let mut engine = Engine::new();
        let workspace = tree.open(&mut engine);
        assert_eq!(
            find_counts(&mut engine, &tree, "a.txt", pattern),
            json!(count),
            "Find, {pattern:?} in {text:?}"
        );
        let found = search(
            &mut engine,
            json!({"workspace": workspace, "pattern": pattern, "regex": true, "case_sensitive": true}),
        );
        assert_eq!(found["matches"], json!(count), "{pattern:?} in {text:?}");
        let done = run(
            &mut engine,
            "search.replace",
            json!({"workspace": workspace, "pattern": pattern, "regex": true, "case_sensitive": true, "replacement": replacement}),
        );
        assert_eq!(
            done["replacements"],
            json!(count),
            "{pattern:?} in {text:?}"
        );
        assert_eq!(
            fs::read(tree.0.join("a.txt")).unwrap(),
            after.as_bytes(),
            "{pattern:?} in {text:?}"
        );
        run(&mut engine, "search.undo", json!({"undo": done["undo"]}));
        assert_eq!(
            fs::read(tree.0.join("a.txt")).unwrap(),
            text.as_bytes(),
            "undone, {pattern:?} in {text:?}"
        );
    }
}

#[test]
fn a_replace_in_files_across_lines_keeps_windows_line_endings() {
    let tree = Tree::new(&[("a.txt", "aaa\r\nbbb\r\n")]);
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace": workspace, "pattern": "aaa\nbbb", "case_sensitive": true, "replacement": "xx\nyy"}),
    );
    assert_eq!(done["replacements"], json!(1));
    assert_eq!(fs::read(tree.0.join("a.txt")).unwrap(), b"xx\r\nyy\r\n");
    // Opened, it is still a file with Windows line endings.
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("a.txt")}),
    );
    let text = run(
        &mut engine,
        "doc.text",
        json!({"view": opened["view"], "start": 0, "end": 100}),
    );
    assert_eq!(text, json!("xx\nyy\n"));
    run(&mut engine, "search.undo", json!({"undo": done["undo"]}));
    assert_eq!(fs::read(tree.0.join("a.txt")).unwrap(), b"aaa\r\nbbb\r\n");
}

#[test]
fn confirmed_preview_only_writes_the_files_and_bytes_that_were_shown() {
    let tree = Tree::new(&[("a", "old\nold\n"), ("b", "other"), ("c", "old")]);
    let mut engine = Engine::new();
    let ws = tree.open(&mut engine);
    let id = run(
        &mut engine,
        "search.start",
        json!({"workspace":ws,"pattern":"old"}),
    )["search"]
        .clone();
    run(&mut engine, "search.wait", json!({"search":id}));
    fs::write(tree.0.join("a"), "shift\nold\nold\n").unwrap();
    fs::write(tree.0.join("b"), "old").unwrap();
    let result = run(
        &mut engine,
        "search.replace",
        json!({
            "workspace":ws,"pattern":"old","replacement":"new","search":id,
            "leave_out":[{"path":"a","hits":[{"line":1,"column":0}]}]
        }),
    );
    assert_eq!(tree.read("a"), "shift\nold\nold\n");
    assert_eq!(tree.read("b"), "old");
    assert_eq!(tree.read("c"), "new");
    assert_eq!(result["failed"][0]["path"], "a");
    assert_eq!(result["files"], json!(["c"]));
}

#[test]
fn preview_must_be_complete_and_belong_to_the_query_and_workspace() {
    let tree = sample();
    let mut engine = Engine::new();
    let ws = tree.open(&mut engine);
    let second = sample();
    let other = second.open(&mut engine);
    for (limit, workspace, pattern) in [(1, ws, "needle"), (0, ws, "nothing"), (0, other, "needle")]
    {
        let id = run(
            &mut engine,
            "search.start",
            json!({"workspace":ws,"pattern":"needle","limit":limit}),
        )["search"]
            .clone();
        run(&mut engine, "search.wait", json!({"search":id}));
        assert_eq!(
            refused(
                &mut engine,
                "search.replace",
                json!({
                    "workspace":workspace,"search":id,"pattern":pattern,"replacement":"new"
                })
            ),
            "stale_preview"
        );
    }
    assert_eq!(tree.read("a.txt"), second.read("a.txt"));
}

#[test]
fn replacement_resumes_after_normalized_line_breaks() {
    for (replacement, start) in [("\r\n", 1), ("\r\n\r\n", 2)] {
        let mut engine = Engine::new();
        let view = document(&mut engine, "aaa\n");
        run(
            &mut engine,
            "find.next",
            json!({"view":view, "pattern":"a"}),
        );
        let answer = run(
            &mut engine,
            "find.replace",
            json!({"view":view,"pattern":"a","replacement":replacement}),
        );
        assert_eq!(selection(&mut engine, view), (start, start + 1));
        assert_eq!(answer["index"], 1);
    }
}

#[test]
fn a_capture_with_normalized_line_breaks_keeps_the_next_match() {
    let tree = Tree::new(&[("mixed", "x\r\naaa\n")]);
    let mut engine = Engine::new();
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path":tree.0.join("mixed")}),
    );
    let view = opened["view"].as_u64().unwrap();
    let pattern = r"(x\r\n)|a";
    run(
        &mut engine,
        "find.next",
        json!({"view":view,"pattern":pattern,"regex":true}),
    );
    assert_eq!(selection(&mut engine, view), (0, 3));
    let answer = run(
        &mut engine,
        "find.replace",
        json!({"view":view,"pattern":pattern,"regex":true,"replacement":"$1"}),
    );
    assert_eq!(selection(&mut engine, view), (2, 3));
    assert_eq!(answer["index"], 1);
}

#[cfg(unix)]
#[test]
fn replace_through_alias_reloads_the_clean_target_and_skips_dirty_undo() {
    for dirty in [false, true] {
        let tree = Tree::new(&[("z.txt", "foo")]);
        std::os::unix::fs::symlink("z.txt", tree.0.join("a.txt")).unwrap();
        let mut engine = Engine::new();
        let ws = tree.open(&mut engine);
        let doc = run(
            &mut engine,
            "doc.open",
            json!({"path":tree.0.join("z.txt")}),
        );
        let view = doc["view"].clone();
        let done = run(
            &mut engine,
            "search.replace",
            json!({"workspace":ws,"pattern":"foo","replacement":"bar","files":["a.txt"]}),
        );
        assert_eq!(done["files"], json!(["a.txt"]));
        assert_eq!(done["reloaded"], json!([doc["id"]]));
        assert_eq!(
            run(
                &mut engine,
                "doc.text",
                json!({"view":view,"start":0,"end":100})
            ),
            "bar"
        );
        if dirty {
            run(
                &mut engine,
                "edit.insert",
                json!({"view":view,"text":"local"}),
            );
        }
        let undo = run(&mut engine, "search.undo", json!({"undo":done["undo"]}));
        let text = run(
            &mut engine,
            "doc.text",
            json!({"view":view,"start":0,"end":100}),
        );
        if dirty {
            assert_eq!(undo["skipped"], json!(["a.txt"]));
            assert_eq!(tree.read("z.txt"), "bar");
            assert!(text.as_str().unwrap().contains("local"));
            assert_eq!(undo["reloaded"], json!([]));
        } else {
            assert_eq!(undo["files"], json!(["a.txt"]));
            assert_eq!(undo["reloaded"], json!([doc["id"]]));
            assert_eq!(tree.read("z.txt"), "foo");
            assert_eq!(text, "foo");
        }
    }
}

#[cfg(target_os = "macos")]
#[cfg(unix)]
#[test]
fn existing_extended_attributes_survive_save_replace_and_undo() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    let tree = Tree::new(&[("notes", "old")]);
    let path = tree.0.join("notes");
    let key = "com.example.drift.notes";
    let xattr = |args: &[&str]| {
        let output = Command::new("/usr/bin/xattr")
            .args(args)
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    xattr(&["-w", key, "Blue"]);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let check = |expected: &str| {
        assert_eq!(tree.read("notes"), expected);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(xattr(&["-p", key]), b"Blue\n");
    };
    check("old");
    let mut engine = Engine::new();
    let ws = tree.open(&mut engine);
    let doc = run(&mut engine, "doc.open", json!({"path":path}));
    run(
        &mut engine,
        "edit.insert",
        json!({"view":doc["view"],"text":"saved "}),
    );
    run(&mut engine, "doc.save", json!({"view":doc["view"]}));
    check("saved old");
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace":ws,"pattern":"old","replacement":"new"}),
    );
    assert_eq!(done["files"], json!(["notes"]));
    check("saved new");
    run(&mut engine, "search.undo", json!({"undo":done["undo"]}));
    check("saved old");
}

#[test]
fn save_replace_and_undo_preserve_a_near_limit_basename() {
    let name = "a".repeat(250);
    let tree = Tree::new(&[(&name, "abc")]);
    let mut engine = Engine::new();
    let doc = run(&mut engine, "doc.open", json!({"path":tree.0.join(&name)}))["id"].clone();
    run(&mut engine, "edit.insert", json!({"doc":doc, "text":"X"}));
    run(&mut engine, "doc.save", json!({"doc":doc}));
    assert_eq!(tree.read(&name), "Xabc");
    let mut engine = Engine::new();
    let workspace = tree.open(&mut engine);
    let done = run(
        &mut engine,
        "search.replace",
        json!({"workspace":workspace, "pattern":"abc", "replacement":"xyz"}),
    );
    assert_eq!(done["files"], json!([name]));
    assert_eq!(tree.read(&name), "Xxyz");
    let undone = run(&mut engine, "search.undo", json!({"undo":done["undo"]}));
    assert_eq!(undone["files"], json!([name]));
    assert_eq!(tree.read(&name), "Xabc");
    assert_eq!(fs::read_dir(&tree.0).unwrap().count(), 1);
}

#[test]
fn loading_replacement_is_refused_until_the_buffer_is_writable() {
    for all in [true, false] {
        let tree = Tree::new(&[("a", "ABC\n")]);
        let mut e = Engine::new();
        let info = run(
            &mut e,
            "doc.open",
            json!({"path":tree.0.join("a"),"behind_from":1}),
        );
        assert!(!info["loading"].is_null());
        let doc = &info["id"];
        let args = json!({"doc":doc,"pattern":"ABC","replacement":"DEF","all":all});
        run(&mut e, "find.next", json!({"doc":doc,"pattern":"ABC"}));
        assert_eq!(refused(&mut e, "find.replace", args.clone()), "loading");
        assert_eq!(run(&mut e, "doc.info", json!({"doc":doc}))["dirty"], false);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while run(&mut e, "doc.loading", json!({"doc":doc}))["loading"] == true {
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        run(&mut e, "find.next", json!({"doc":doc,"pattern":"ABC"}));
        let result = run(&mut e, "find.replace", args);
        assert_eq!(result["replaced"], 1);
        assert_eq!(result["changed"], true);
        run(&mut e, "doc.save", json!({"doc":doc}));
        assert_eq!(tree.read("a"), "DEF\n");
    }
}

#[test]
fn unchanged_replace_on_disk_counts_only_changed_expansions() {
    let tree = Tree::new(&[("a", "Text text")]);
    let mut e = Engine::new();
    let w = tree.open(&mut e);
    let file = tree.0.join("a");
    let before = fs::metadata(&file).unwrap();
    let result = run(
        &mut e,
        "search.replace",
        json!({"workspace":w,"regex":true,"pattern":"(text)","replacement":"$1"}),
    );
    assert_eq!(result["replacements"], 0);
    assert_eq!(result["files"], json!([]));
    assert!(result["undo"].is_null());
    assert_eq!(
        fs::metadata(&file).unwrap().modified().unwrap(),
        before.modified().unwrap()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        assert_eq!(fs::metadata(&file).unwrap().ino(), before.ino());
    }
    let result = run(
        &mut e,
        "search.replace",
        json!({"workspace":w,"pattern":"text","replacement":"text"}),
    );
    assert_eq!(result["replacements"], 1);
    assert_eq!(tree.read("a"), "text text");
}

#[test]
fn unchanged_replace_traverses_without_dirtying_or_adding_to_undo() {
    let tree = Tree::new(&[("a", "Text text")]);
    let mut e = Engine::new();
    let info = run(&mut e, "doc.open", json!({"path":tree.0.join("a")}));
    let doc = &info["id"];
    run(&mut e, "find.next", json!({"doc":doc,"pattern":"text"}));
    for all in [false, true] {
        let r = run(
            &mut e,
            "find.replace",
            json!({"doc":doc,"all":all,"regex":true,"pattern":"(text)","replacement":"$1"}),
        );
        assert_eq!(r["replaced"], 0);
        assert_eq!(r["changed"], false);
        assert_eq!(r["dirty"], false);
        assert_eq!(r["revision"], info["revision"]);
        if !all {
            assert_eq!(r["index"], 2);
        }
    }
    let r = run(
        &mut e,
        "find.replace",
        json!({"doc":doc,"all":true,"pattern":"text","replacement":"text"}),
    );
    assert_eq!(r["replaced"], 1);
    assert_eq!(run(&mut e, "edit.undo", json!({"doc":doc}))["dirty"], false);
}

#[test]
fn search_only_reports_a_proven_extra_match() {
    for split in [false, true] {
        for count in 1usize..=3 {
            let head = "x\n".repeat(if split { 1 } else { count });
            let tail = "x\n".repeat(count.saturating_sub(1));
            let tree = if split {
                Tree::new(&[("a", &head), ("b", &tail)])
            } else {
                Tree::new(&[("a", &head)])
            };
            let mut e = Engine::new();
            let w = tree.open(&mut e);
            let result = search(&mut e, json!({"workspace":w,"pattern":"x","limit":2}));
            assert_eq!(result["matches"], count.min(2));
            assert_eq!(
                result["truncated"],
                count > 2,
                "split {split}, hits {count}"
            );
        }
    }
}

#[test]
fn word_neighbours_distinguish_punctuation_letters_and_combining_marks() {
    let tree = Tree::new(&[(
        "a",
        "foo–bar bar… ébar baré bar\u{301} 🙂bar🙂 中文bar あbar",
    )]);
    let mut e = Engine::new();
    let doc = run(&mut e, "doc.open", json!({"path":tree.0.join("a")}))["id"].clone();
    let r = run(
        &mut e,
        "find.next",
        json!({"doc":doc,"pattern":"bar","whole_word":true}),
    );
    assert_eq!(r["count"], 3);
    let w = tree.open(&mut e);
    let done = run(
        &mut e,
        "search.replace",
        json!({"workspace":w,"pattern":"bar","whole_word":true,"replacement":"z"}),
    );
    assert_eq!(done["replacements"], 3);
    assert_eq!(
        tree.read("a"),
        "foo–z z… ébar baré bar\u{301} 🙂z🙂 中文bar あbar"
    );
}

#[cfg(unix)]
#[test]
fn hard_links_survive_refused_save_replace_and_undo() {
    use std::os::unix::fs::MetadataExt as _;
    let tree = Tree::new(&[("first", "test")]);
    let first = tree.0.join("first");
    let second = tree.0.join("second");
    fs::hard_link(&first, &second).unwrap();
    let check = |text: &str| {
        assert_eq!(tree.read("first"), text);
        assert_eq!(tree.read("second"), text);
        assert_eq!(
            fs::metadata(&first).unwrap().ino(),
            fs::metadata(&second).unwrap().ino()
        );
    };
    let mut e = Engine::new();
    let doc = run(&mut e, "doc.open", json!({"path":first}))["id"].clone();
    run(&mut e, "edit.insert", json!({"doc":doc,"text":"my "}));
    let error = e.run("doc.save", json!({"doc":doc})).unwrap_err();
    assert!(error.message.contains("hard link"));
    assert_eq!(run(&mut e, "doc.info", json!({"doc":doc}))["dirty"], true);
    check("test");
    let mut e = Engine::new();
    let w = tree.open(&mut e);
    let q = json!({"workspace":w,"files":["first"],"pattern":"test","replacement":"new"});
    let done = run(&mut e, "search.replace", q.clone());
    assert_eq!(done["replacements"], 0);
    assert!(done["failed"].to_string().contains("hard link"));
    check("test");
    fs::remove_file(&second).unwrap();
    let done = run(&mut e, "search.replace", q);
    assert_eq!(done["replacements"], 1);
    fs::hard_link(&first, &second).unwrap();
    let undone = run(&mut e, "search.undo", json!({"undo":done["undo"]}));
    assert!(
        undone["failed"].to_string().contains("hard link"),
        "{undone}"
    );
    check("new");
}

#[cfg(unix)]
#[test]
fn daily_edit_without_servers_navigates_edits_undoes_saves_and_reloads() {
    use std::os::unix::fs::symlink;
    let text = "🙂x".repeat(4000);
    let tree = Tree::new(&[("Å.py", "x = 1\n"), ("long.txt", &text)]);
    symlink("Å.py", tree.0.join("link.py")).unwrap();
    let mut e = Engine::new();
    run(
        &mut e,
        "lsp.configure",
        json!({"path":[tree.0.join("empty")]}),
    );
    assert_eq!(run(&mut e, "lsp.servers", json!({}))["servers"], json!([]));
    let w = tree.open(&mut e);
    let matched = run(&mut e, "workspace.find", json!({"workspace":w,"query":"å"}));
    assert_eq!(matched["total"], 1);
    let path = tree.0.join("Å.py");
    let doc = run(&mut e, "doc.open", json!({"path":tree.0.join("link.py")}))["id"].clone();
    assert_eq!(run(&mut e, "doc.open", json!({"path":path}))["id"], doc);
    let found = search(
        &mut e,
        json!({"workspace":w,"pattern":"x","case_sensitive":true}),
    );
    assert_eq!(found["matches"], 4001);
    let result = run(
        &mut e,
        "search.replace",
        json!({"workspace":w,"pattern":"x","replacement":"z","case_sensitive":true}),
    );
    assert_eq!(result["replacements"], 4001);
    assert_eq!(tree.read("long.txt"), "🙂z".repeat(4000));
    assert_eq!(tree.read("link.py"), "z = 1\n");
    let undone = run(&mut e, "search.undo", json!({"undo":result["undo"]}));
    assert_eq!(undone["failed"], json!([]));
    assert_eq!(tree.read("long.txt"), text);
    assert_eq!(tree.read("link.py"), "x = 1\n");
    run(&mut e, "edit.insert", json!({"doc":doc,"text":"# ok\n"}));
    run(&mut e, "doc.save", json!({"doc":doc}));
    assert_eq!(tree.read("link.py"), "# ok\nx = 1\n");
    fs::write(path, "x = 2\n").unwrap();
    let state = run(&mut e, "doc.reload", json!({"doc":doc}));
    assert_eq!(state["dirty"], false);
    assert_eq!(state["length"], 6);
    assert!(tree.0.join("link.py").is_symlink());
}
