//! Flow looks through a folder's program, not its tests: a file its
//! language's pack calls a test (`[tests]` in `language.toml`) is
//! neither read for sources, for hops, nor for sinks, unless the
//! folder's own `.drift/flow.toml` says `tests = true` or the look is
//! started with `tests`. How many were left out is said.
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
            "drift-kernel-flow-tests-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let tree = Self(drift_buffer::file::real_path(&root).unwrap());
        for (path, text) in files {
            tree.write(path, text);
        }
        tree
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    /// Opens the folder in an engine that knows the packs, and waits
    /// for its files to be listed.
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
        (engine, id)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Looks through the folder with `more` besides, and gives what
/// `flow.poll` says once it is done.
fn looked(engine: &mut Engine, workspace: u64, more: Value) -> Value {
    let mut args = json!({"workspace": workspace});
    for (key, value) in more.as_object().into_iter().flatten() {
        args[key] = value.clone();
    }
    let flow = run(engine, "flow.start", args)["flow"]
        .as_u64()
        .expect("a number");
    run(engine, "flow.wait", json!({"flow": flow}));
    let found = run(engine, "flow.poll", json!({"flow": flow}));
    assert_eq!(found["done"], true);
    assert_eq!(found["problems"], json!([]));
    found
}

/// Every file each path found touches: its source's, each hop's and
/// where it goes, and its sink's. In order, each once.
fn touched(found: &Value) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for path in found["paths"].as_array().expect("paths") {
        let mut add = |file: &Value| {
            if let Some(file) = file.as_str() {
                files.push(file.to_string());
            }
        };
        add(&path["source"]["file"]);
        for hop in path["hops"].as_array().unwrap() {
            add(&hop["file"]);
            add(&hop["to_file"]);
        }
        add(&path["sink"]["file"]);
    }
    files.sort();
    files.dedup();
    files
}

/// A Go folder: a handler that hands a request to a query, and a test
/// of it whose helper runs a command with what a request says, and a
/// path from the program into a function only a test file has.
fn go() -> Tree {
    Tree::new(&[
        (
            "main.go",
            "package main\n\nfunc search(w http.ResponseWriter, r *http.Request) {\n\tq := r.URL.Query().Get(\"q\")\n\trunQuery(q)\n\tfixture(q)\n}\n",
        ),
        (
            "db.go",
            "package main\n\nfunc runQuery(q string) {\n\tdb.Query(q)\n}\n",
        ),
        (
            "main_test.go",
            "package main\n\nfunc fixture(q string) {\n\tdb.Exec(q)\n}\n\nfunc helper(w http.ResponseWriter, r *http.Request) {\n\texec.Command(r.FormValue(\"cmd\"))\n}\n",
        ),
        (
            "testdata/gen.go",
            "package main\n\nfunc gen(w http.ResponseWriter, r *http.Request) {\n\tdb.Query(r.URL.Path)\n}\n",
        ),
    ])
}

#[test]
fn a_go_folders_tests_are_left_out_and_paths_through_them_go() {
    let tree = go();
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(touched(&found), ["db.go", "main.go"], "{found}");
    assert_eq!(found["paths"].as_array().unwrap().len(), 1, "{found}");
    assert_eq!(found["files"], 2, "only the program's files are read");
    assert_eq!(found["read"], 2);
    assert_eq!(found["tests_left_out"], 2);
}

#[test]
fn a_folder_that_says_so_has_its_tests_looked_through() {
    let tree = go();
    tree.write(".drift/flow.toml", "tests = true\n");
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(
        touched(&found),
        ["db.go", "main.go", "main_test.go", "testdata/gen.go"],
        "{found}"
    );
    assert_eq!(found["files"], 4);
    assert_eq!(found["tests_left_out"], 0);
    // A look can be told otherwise, either way.
    let without = looked(&mut engine, workspace, json!({"tests": false}));
    assert_eq!(touched(&without), ["db.go", "main.go"], "{without}");
    assert_eq!(without["tests_left_out"], 2);
    tree.write(".drift/flow.toml", "");
    let with = looked(&mut engine, workspace, json!({"tests": true}));
    assert_eq!(
        touched(&with),
        ["db.go", "main.go", "main_test.go", "testdata/gen.go"],
        "{with}"
    );
    assert_eq!(with["tests_left_out"], 0);
}

#[test]
fn a_python_folders_tests_are_left_out_unless_asked_for() {
    let tree = Tree::new(&[
        (
            "app.py",
            "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n",
        ),
        ("db.py", "def run_query(q):\n    cursor.execute(q)\n"),
        (
            "test_app.py",
            "from flask import request\n\n\ndef test_search():\n    eval(request.args['x'])\n",
        ),
        (
            "store_test.py",
            "from flask import request\n\n\ndef check():\n    eval(request.form['y'])\n",
        ),
        (
            "conftest.py",
            "from flask import request\n\n\ndef client():\n    eval(request.args['z'])\n",
        ),
        (
            "tests/helpers.py",
            "from flask import request\n\n\ndef helper():\n    eval(request.args['w'])\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(touched(&found), ["app.py", "db.py"], "{found}");
    assert_eq!(found["tests_left_out"], 4);
    let with = looked(&mut engine, workspace, json!({"tests": true}));
    assert_eq!(
        touched(&with),
        [
            "app.py",
            "conftest.py",
            "db.py",
            "store_test.py",
            "test_app.py",
            "tests/helpers.py"
        ],
        "{with}"
    );
}

#[test]
fn a_typescript_folders_tests_are_left_out_unless_asked_for() {
    let tree = Tree::new(&[
        (
            "src/server.ts",
            "import { run } from './db';\n\nexport function search(req: any) {\n  run(req.query.q);\n}\n",
        ),
        (
            "src/db.ts",
            "export function run(q: string) {\n  pool.query(q);\n}\n",
        ),
        (
            "src/server.test.ts",
            "function handler(req: any) {\n  eval(req.body.code);\n}\n",
        ),
        (
            "src/server.spec.ts",
            "function other(req: any) {\n  eval(req.params.code);\n}\n",
        ),
        (
            "src/__tests__/helpers.ts",
            "function helper(req: any) {\n  eval(req.headers.code);\n}\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(touched(&found), ["src/db.ts", "src/server.ts"], "{found}");
    assert_eq!(found["tests_left_out"], 3);
    tree.write(".drift/flow.toml", "tests = true\n");
    let with = looked(&mut engine, workspace, json!({}));
    assert_eq!(
        touched(&with),
        [
            "src/__tests__/helpers.ts",
            "src/db.ts",
            "src/server.spec.ts",
            "src/server.test.ts",
            "src/server.ts"
        ],
        "{with}"
    );
    assert_eq!(with["tests_left_out"], 0);
}

#[test]
fn a_javascript_folders_test_and_tests_folders_are_left_out_too() {
    let tree = Tree::new(&[
        (
            "lib/server.js",
            "const { run } = require('./db');\n\nfunction search(req) {\n  run(req.query.q);\n}\n",
        ),
        (
            "lib/db.js",
            "function run(q) {\n  pool.query(q);\n}\nmodule.exports = { run };\n",
        ),
        (
            "test/server.js",
            "function handler(req) {\n  eval(req.body.code);\n}\n",
        ),
        (
            "packages/api/tests/helpers.ts",
            "function helper(req: any) {\n  eval(req.headers.code);\n}\n",
        ),
        (
            "web/tests/view.tsx",
            "function view(req: any) {\n  eval(req.params.code);\n}\n",
        ),
        // A file called `test.js` is not a folder of tests, nor is a
        // folder whose name only starts so.
        (
            "lib/test.js",
            "function probe(req) {\n  eval(req.query.code);\n}\n",
        ),
        (
            "testing/tool.js",
            "function tool(req) {\n  eval(req.query.tool);\n}\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(
        touched(&found),
        [
            "lib/db.js",
            "lib/server.js",
            "lib/test.js",
            "testing/tool.js"
        ],
        "{found}"
    );
    assert_eq!(found["tests_left_out"], 3);
    tree.write(".drift/flow.toml", "tests = true\n");
    let with = looked(&mut engine, workspace, json!({}));
    assert_eq!(with["tests_left_out"], 0);
    assert!(
        touched(&with).contains(&"test/server.js".to_string()),
        "{with}"
    );
}

#[test]
fn a_test_files_unsaved_text_is_left_out_too() {
    let tree = go();
    let (mut engine, workspace) = tree.open();
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.0.join("main_test.go")}),
    );
    let doc = opened["id"].as_u64().expect("an id");
    run(
        &mut engine,
        "edit.replace",
        json!({"doc": doc, "start": 0, "end": 0, "text": "// more\n"}),
    );
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(touched(&found), ["db.go", "main.go"], "{found}");
}

#[test]
fn a_look_is_told_tests_as_a_yes_or_a_no() {
    let tree = go();
    let (mut engine, workspace) = tree.open();
    let refused = engine
        .run(
            "flow.start",
            json!({"workspace": workspace, "tests": "yes"}),
        )
        .expect_err("it is refused");
    assert_eq!(refused.code, "bad_arguments");
}
