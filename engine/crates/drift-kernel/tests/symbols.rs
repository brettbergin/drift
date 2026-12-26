//! The symbol index: what a folder's files define, by name, with no
//! language server. Each file is parsed with its pack's grammar and
//! asked what it defines, as the outline is; the index is what every
//! file said, kept current as files change, with what is open and not
//! saved answering for itself.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of files, gone when this is dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-symbols-{}-{}",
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

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn path(&self, path: &str) -> String {
        self.0
            .join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
    }

    /// Opens the folder in an engine that knows the packs, and waits
    /// for its files and for what they define.
    fn open(&self) -> (Engine, u64) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.0}));
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        run(&mut engine, "symbols.wait", json!({"workspace": id}));
        (engine, id)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const APP: &str = "\
class App:
    def run(self):
        helper()


def helper():
    pass
";

fn sample() -> Tree {
    Tree::new(&[
        ("src/app.py", APP),
        ("src/util.rs", "pub fn helper() {}\n\npub struct Config;\n"),
        (
            "web/main.ts",
            "function helper(): void {}\n\nclass Widget {}\n",
        ),
        ("notes.txt", "helper is mentioned here\n"),
    ])
}

/// What an answer lists, as (name, kind, path, line, column).
fn listed(answer: &Value, key: &str) -> Vec<(String, String, String, u64, u64)> {
    answer[key]
        .as_array()
        .unwrap_or_else(|| panic!("an answer lists its {key}: {answer}"))
        .iter()
        .map(|symbol| {
            (
                symbol["name"].as_str().unwrap().to_owned(),
                symbol["kind"].as_str().unwrap().to_owned(),
                symbol["path"].as_str().unwrap().to_owned(),
                symbol["line"].as_u64().unwrap(),
                symbol["column"].as_u64().unwrap(),
            )
        })
        .collect()
}

/// Where `name` is defined, as (path, line, column), in the order
/// they are answered in.
fn definitions(engine: &mut Engine, workspace: u64, name: &str) -> Vec<(String, u64, u64)> {
    let answer = run(
        engine,
        "symbols.definitions",
        json!({"workspace": workspace, "name": name}),
    );
    listed(&answer, "definitions")
        .into_iter()
        .map(|(_, _, path, line, column)| (path, line, column))
        .collect()
}

fn place(path: &str, line: u64, column: u64) -> (String, u64, u64) {
    (path.to_owned(), line, column)
}

// MARK: The index

#[test]
fn a_folders_files_are_asked_what_they_define() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    let status = run(
        &mut engine,
        "symbols.status",
        json!({"workspace": workspace}),
    );
    assert_eq!(status["indexing"], json!(false));
    assert_eq!(status["files"], json!(3), "the three a pack can read");
    // App, run, helper; helper, Config; helper, Widget.
    assert_eq!(status["symbols"], json!(7));
}

#[test]
fn a_name_is_found_wherever_it_is_defined() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    assert_eq!(
        definitions(&mut engine, workspace, "helper"),
        vec![
            place("src/app.py", 5, 4),
            place("src/util.rs", 0, 7),
            place("web/main.ts", 0, 9)
        ]
    );
    assert_eq!(
        definitions(&mut engine, workspace, "Widget"),
        vec![place("web/main.ts", 2, 6)]
    );
    assert_eq!(definitions(&mut engine, workspace, "nothing"), vec![]);
    // A name is the whole name, as it is written.
    assert_eq!(definitions(&mut engine, workspace, "help"), vec![]);
    assert_eq!(definitions(&mut engine, workspace, "Helper"), vec![]);
}

#[test]
fn a_definition_says_what_kind_of_thing_it_is() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    let answer = run(
        &mut engine,
        "symbols.definitions",
        json!({"workspace": workspace, "name": "App"}),
    );
    assert_eq!(
        listed(&answer, "definitions"),
        vec![(
            "App".to_owned(),
            "class".to_owned(),
            "src/app.py".to_owned(),
            0,
            6
        )]
    );
    assert_eq!(answer["indexing"], json!(false));
}

#[test]
fn definitions_near_where_it_was_asked_from_come_first() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    let from = |engine: &mut Engine, near: &str| -> Vec<String> {
        let answer = run(
            engine,
            "symbols.definitions",
            json!({"workspace": workspace, "name": "helper", "near": near}),
        );
        listed(&answer, "definitions")
            .into_iter()
            .map(|(_, _, path, _, _)| path)
            .collect()
    };
    // The file itself, then the rest in their order.
    assert_eq!(
        from(&mut engine, "web/main.ts"),
        vec!["web/main.ts", "src/app.py", "src/util.rs"]
    );
    // A file of the same kind before files of other kinds.
    tree.write("lib/other.rs", "fn unrelated() {}\n");
    assert_eq!(
        from(&mut engine, "lib/other.rs"),
        vec!["src/util.rs", "src/app.py", "web/main.ts"]
    );
}

#[test]
fn names_are_found_by_typing_some_of_their_letters() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    let find = |engine: &mut Engine, query: &str, limit: u64| -> Value {
        run(
            engine,
            "symbols.find",
            json!({"workspace": workspace, "query": query, "limit": limit}),
        )
    };
    let found = find(&mut engine, "hlp", 50);
    let names: Vec<String> = listed(&found, "symbols")
        .into_iter()
        .map(|(name, ..)| name)
        .collect();
    assert_eq!(names, vec!["helper", "helper", "helper"]);
    assert_eq!(found["symbols"][0]["positions"], json!([0, 2, 3]));
    assert_eq!(found["total"], json!(3));
    let widget = find(&mut engine, "wid", 50);
    assert_eq!(
        listed(&widget, "symbols"),
        vec![(
            "Widget".to_owned(),
            "class".to_owned(),
            "web/main.ts".to_owned(),
            2,
            6
        )]
    );
    // No more than was asked for, and how many there are is still said.
    let two = find(&mut engine, "hlp", 2);
    assert_eq!(listed(&two, "symbols").len(), 2);
    assert_eq!(two["total"], json!(3));
    assert_eq!(listed(&find(&mut engine, "zzz", 50), "symbols"), vec![]);
}

#[test]
fn with_nothing_typed_every_name_is_listed_in_order() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    let all = run(
        &mut engine,
        "symbols.find",
        json!({"workspace": workspace, "query": ""}),
    );
    let names: Vec<String> = listed(&all, "symbols")
        .into_iter()
        .map(|(name, ..)| name)
        .collect();
    assert_eq!(
        names,
        vec![
            "App", "Config", "helper", "helper", "helper", "run", "Widget"
        ]
    );
}

// MARK: Keeping current

#[test]
fn a_file_that_changes_on_disk_is_asked_again() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    tree.write("src/util.rs", "pub fn renamed() {}\n");
    tree.write("src/new.py", "def added():\n    pass\n");
    fs::remove_file(tree.0.join("web/main.ts")).unwrap();
    run(
        &mut engine,
        "workspace.refresh",
        json!({"workspace": workspace}),
    );
    run(
        &mut engine,
        "workspace.wait",
        json!({"workspace": workspace}),
    );
    run(&mut engine, "symbols.wait", json!({"workspace": workspace}));
    assert_eq!(
        definitions(&mut engine, workspace, "renamed"),
        vec![place("src/util.rs", 0, 7)]
    );
    assert_eq!(
        definitions(&mut engine, workspace, "added"),
        vec![place("src/new.py", 0, 4)]
    );
    assert_eq!(
        definitions(&mut engine, workspace, "helper"),
        vec![place("src/app.py", 5, 4)],
        "what was in the file that changed and the file that went is gone"
    );
    assert_eq!(definitions(&mut engine, workspace, "Config"), vec![]);
}

#[test]
fn what_is_open_and_not_saved_answers_for_its_file() {
    let tree = sample();
    let (mut engine, workspace) = tree.open();
    let view = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.path("src/app.py")}),
    )["view"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "def fresh():\n    pass\n\n\n"}),
    );
    run(&mut engine, "syntax.wait", json!({"view": view}));
    assert_eq!(
        definitions(&mut engine, workspace, "fresh"),
        vec![place("src/app.py", 0, 4)]
    );
    // What was there has moved down with the text.
    assert_eq!(
        definitions(&mut engine, workspace, "App"),
        vec![place("src/app.py", 4, 6)]
    );
    // And what is deleted in the editor is not found, saved or not.
    run(&mut engine, "cursor.select_all", json!({"view": view}));
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x = 1\n"}),
    );
    run(&mut engine, "syntax.wait", json!({"view": view}));
    assert_eq!(
        definitions(&mut engine, workspace, "helper"),
        vec![place("src/util.rs", 0, 7), place("web/main.ts", 0, 9)]
    );
    let found = run(
        &mut engine,
        "symbols.find",
        json!({"workspace": workspace, "query": "App"}),
    );
    assert_eq!(listed(&found, "symbols"), vec![]);
}

#[test]
fn what_git_ignores_is_not_in_the_index() {
    let tree = Tree::new(&[
        (".gitignore", "build/\n"),
        ("build/gen.py", "def generated():\n    pass\n"),
        ("src/a.py", "def written():\n    pass\n"),
    ]);
    let (mut engine, workspace) = tree.open();
    assert_eq!(definitions(&mut engine, workspace, "generated"), vec![]);
    assert_eq!(
        definitions(&mut engine, workspace, "written"),
        vec![place("src/a.py", 0, 4)]
    );
}

#[test]
fn a_file_that_cannot_be_read_as_its_language_does_not_stop_the_rest() {
    let tree = Tree::new(&[
        ("a.py", "def first():\n    pass\n"),
        ("z.py", "def last():\n    pass\n"),
    ]);
    // Not text at all, under a name that says Python.
    fs::write(tree.0.join("m.py"), [0u8, 159, 146, 150, 0, 1, 2]).unwrap();
    let (mut engine, workspace) = tree.open();
    assert_eq!(
        definitions(&mut engine, workspace, "first"),
        vec![place("a.py", 0, 4)]
    );
    assert_eq!(
        definitions(&mut engine, workspace, "last"),
        vec![place("z.py", 0, 4)]
    );
}

#[test]
fn a_column_is_counted_as_the_editor_counts_it() {
    // Before the name: a comment of 10 UTF-16 units that is 13 bytes,
    // then `pub fn `.
    let tree = Tree::new(&[("a.rs", "/* \u{e9}\u{1f600} */ pub fn after() {}\n")]);
    let (mut engine, id) = tree.open();
    assert_eq!(
        definitions(&mut engine, id, "after"),
        vec![place("a.rs", 0, 17)]
    );
}

// MARK: The name under the caret

#[test]
fn the_name_under_the_caret_can_be_asked_for() {
    let tree = sample();
    let (mut engine, _) = tree.open();
    let view = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.path("src/app.py")}),
    )["view"]
        .as_u64()
        .unwrap();
    let word = |engine: &mut Engine, line: u64, column: u64| -> Value {
        run(
            engine,
            "cursor.set",
            json!({"view": view, "line": line, "column": column}),
        );
        run(engine, "symbols.word", json!({"view": view}))["word"].clone()
    };
    assert_eq!(word(&mut engine, 2, 10), json!("helper"), "in the middle");
    assert_eq!(word(&mut engine, 2, 8), json!("helper"), "at its start");
    assert_eq!(word(&mut engine, 2, 14), json!("helper"), "at its end");
    assert_eq!(word(&mut engine, 3, 0), json!(null), "on an empty line");
    assert_eq!(word(&mut engine, 2, 4), json!(null), "in the indentation");
    // What is selected on one line is the name, whatever it is.
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": view, "start": 6, "end": 9}),
    );
    assert_eq!(
        run(&mut engine, "symbols.word", json!({"view": view}))["word"],
        json!("App")
    );
    // Part of one word and part of the next: what is selected, not the
    // word its end is in.
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": view, "start": 2, "end": 8}),
    );
    assert_eq!(
        run(&mut engine, "symbols.word", json!({"view": view}))["word"],
        json!("ass Ap")
    );
    // More than a line is not a name.
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": view, "start": 6, "end": 18}),
    );
    assert_eq!(
        run(&mut engine, "symbols.word", json!({"view": view}))["word"],
        json!(null)
    );
}

#[test]
fn the_name_at_a_place_is_found_with_where_it_starts_and_ends_and_the_caret_stays() {
    let tree = sample();
    let (mut engine, _) = tree.open();
    let view = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.path("src/app.py")}),
    )["view"]
        .as_u64()
        .unwrap();
    // The caret is somewhere else, on a selection, which a place
    // overrides.
    run(
        &mut engine,
        "cursor.set_range",
        json!({"view": view, "start": 6, "end": 9}),
    );
    let at = |engine: &mut Engine, line: u64, column: u64| -> Value {
        run(
            engine,
            "symbols.word",
            json!({"view": view, "line": line, "column": column}),
        )
    };
    assert_eq!(
        at(&mut engine, 2, 10),
        json!({
            "word": "helper",
            "start": {"line": 2, "column": 8},
            "end": {"line": 2, "column": 14},
        })
    );
    assert_eq!(
        at(&mut engine, 2, 8)["word"],
        json!("helper"),
        "on its first character"
    );
    assert_eq!(
        at(&mut engine, 2, 13)["word"],
        json!("helper"),
        "on its last character"
    );
    // A place is a character, the one after it: just past a name is
    // not on it, as the pointer just past it is not.
    assert_eq!(
        at(&mut engine, 2, 14),
        json!({"word": null}),
        "just past it"
    );
    assert_eq!(
        at(&mut engine, 2, 4),
        json!({"word": null}),
        "in the indentation"
    );
    assert_eq!(
        at(&mut engine, 99, 0),
        json!({"word": null}),
        "past the end"
    );
    // The caret and its selection are as they were.
    assert_eq!(
        run(&mut engine, "symbols.word", json!({"view": view}))["word"],
        json!("App")
    );
}

// MARK: Refusals

#[test]
fn a_folder_that_is_not_open_has_no_index() {
    let mut engine = Engine::new();
    for command in ["symbols.status", "symbols.wait"] {
        let refused = engine
            .run(command, json!({"workspace": 99}))
            .expect_err("no such folder");
        assert_eq!(refused.code, "no_such_workspace");
    }
    let refused = engine
        .run("symbols.definitions", json!({"workspace": 99, "name": "x"}))
        .expect_err("no such folder");
    assert_eq!(refused.code, "no_such_workspace");
}

#[test]
fn a_large_file_is_asked_what_it_defines_after_the_rest() {
    // Over 2 MB: once, a file this size defined nothing.
    let filler = "x = 1\n".repeat(400_000);
    let lines = 400_000;
    let large = format!("{filler}def far_down():\n    pass\n");
    assert!(large.len() > 2 * 1024 * 1024);
    let tree = Tree::new(&[("big.py", &large), ("small.py", "def near():\n    pass\n")]);
    let (mut engine, workspace) = tree.open();
    assert_eq!(
        definitions(&mut engine, workspace, "far_down"),
        vec![place("big.py", lines, 4)]
    );
    assert_eq!(
        definitions(&mut engine, workspace, "near"),
        vec![place("small.py", 0, 4)]
    );
}

#[test]
fn a_script_with_no_extension_is_read_by_its_shebang_line() {
    let tree = Tree::new(&[
        (
            "bin/deploy",
            "#!/usr/bin/env python3\n\ndef ship():\n    pass\n",
        ),
        ("notes", "def ship(): is words here\n"),
    ]);
    let (mut engine, workspace) = tree.open();
    assert_eq!(
        definitions(&mut engine, workspace, "ship"),
        vec![place("bin/deploy", 2, 4)]
    );
}

#[test]
fn a_rust_impl_block_defines_nothing_in_the_folder_s_index() {
    let tree = Tree::new(&[(
        "src/point.rs",
        "struct Point;\n\nimpl Point {\n    fn norm(&self) {}\n}\n",
    )]);
    let (mut engine, workspace) = tree.open();
    assert_eq!(
        definitions(&mut engine, workspace, "Point"),
        vec![place("src/point.rs", 0, 7)]
    );
    assert_eq!(
        definitions(&mut engine, workspace, "norm"),
        vec![place("src/point.rs", 3, 7)]
    );
}
