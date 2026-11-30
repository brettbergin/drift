//! An open folder, through the engine's commands: its tree a folder at
//! a time, and its files found by typing.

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

/// The code of the error `name` fails with.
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
            "drift-kernel-workspace-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in files {
            let whole = root.join(path);
            fs::create_dir_all(whole.parent().unwrap()).unwrap();
            fs::write(whole, text).unwrap();
        }
        Self(fs::canonicalize(&root).unwrap())
    }

    /// Opens the folder in `engine` and waits for its files.
    fn open(&self, engine: &mut Engine) -> u64 {
        let opened = run(engine, "workspace.open", json!({"path": self.0}));
        let id = opened["id"].as_u64().expect("an id");
        run(engine, "workspace.wait", json!({"workspace": id}));
        id
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample() -> Tree {
    Tree::new(&[
        (".gitignore", "build/\n"),
        ("build/main.o", ""),
        ("src/main.rs", "fn main() {}\n"),
        ("src/lib.rs", ""),
        ("README.md", "# sample\n"),
    ])
}

#[test]
fn opening_a_folder_says_what_and_where_it_is() {
    let tree = sample();
    let mut engine = Engine::new();
    let opened = run(&mut engine, "workspace.open", json!({"path": tree.0}));
    assert_eq!(opened["root"], json!(tree.0));
    assert_eq!(
        opened["name"].as_str(),
        tree.0.file_name().and_then(|name| name.to_str())
    );
    assert!(opened["id"].as_u64().is_some());
}

#[test]
fn a_folder_opened_twice_is_one_workspace() {
    let tree = sample();
    let mut engine = Engine::new();
    let first = run(&mut engine, "workspace.open", json!({"path": tree.0}));
    let again = run(
        &mut engine,
        "workspace.open",
        json!({"path": tree.0.join("src/..")}),
    );
    assert!(first["id"].as_u64().is_some());
    assert_eq!(first["id"], again["id"]);
}

#[test]
fn a_folder_s_entries_come_a_folder_at_a_time() {
    let tree = sample();
    let mut engine = Engine::new();
    let id = tree.open(&mut engine);
    let top = run(&mut engine, "workspace.children", json!({"workspace": id}));
    assert_eq!(
        top["entries"],
        json!([
            {"name": "build", "path": "build", "kind": "folder", "ignored": true},
            {"name": "src", "path": "src", "kind": "folder", "ignored": false},
            {"name": ".gitignore", "path": ".gitignore", "kind": "file", "ignored": false},
            {"name": "README.md", "path": "README.md", "kind": "file", "ignored": false},
        ])
    );
    let inside = run(
        &mut engine,
        "workspace.children",
        json!({"workspace": id, "folder": "src"}),
    );
    assert_eq!(
        inside["entries"],
        json!([
            {"name": "lib.rs", "path": "src/lib.rs", "kind": "file", "ignored": false},
            {"name": "main.rs", "path": "src/main.rs", "kind": "file", "ignored": false},
        ])
    );
}

#[test]
fn files_are_found_by_typing() {
    let tree = sample();
    let mut engine = Engine::new();
    let id = tree.open(&mut engine);
    let found = run(
        &mut engine,
        "workspace.find",
        json!({"workspace": id, "query": "mr"}),
    );
    assert_eq!(
        found,
        json!({
            "matches": [{"path": "src/main.rs", "positions": [4, 9]}],
            "total": 1,
            "indexing": false,
        })
    );
    // Nothing typed: the files as they are, as many as asked for.
    let all = run(
        &mut engine,
        "workspace.find",
        json!({"workspace": id, "query": "", "limit": 2}),
    );
    let paths: Vec<&str> = all["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, vec![".gitignore", "README.md"]);
    assert_eq!(all["total"], json!(4), "what git ignores is not counted");
}

#[test]
fn the_status_says_how_many_files_there_are() {
    let tree = sample();
    let mut engine = Engine::new();
    let id = tree.open(&mut engine);
    assert_eq!(
        run(&mut engine, "workspace.status", json!({"workspace": id})),
        json!({"indexing": false, "files": 4, "truncated": false})
    );
}

#[test]
fn looking_again_finds_what_is_new() {
    let tree = sample();
    let mut engine = Engine::new();
    let id = tree.open(&mut engine);
    fs::write(tree.0.join("src/new_file.rs"), "").unwrap();
    run(&mut engine, "workspace.refresh", json!({"workspace": id}));
    run(&mut engine, "workspace.wait", json!({"workspace": id}));
    let found = run(
        &mut engine,
        "workspace.find",
        json!({"workspace": id, "query": "newfile"}),
    );
    assert_eq!(found["matches"][0]["path"], json!("src/new_file.rs"));
}

#[test]
fn a_closed_workspace_is_gone() {
    let tree = sample();
    let mut engine = Engine::new();
    let id = tree.open(&mut engine);
    run(&mut engine, "workspace.close", json!({"workspace": id}));
    assert_eq!(
        refused(&mut engine, "workspace.children", json!({"workspace": id})),
        "no_such_workspace"
    );
    assert_eq!(
        refused(&mut engine, "workspace.close", json!({"workspace": id})),
        "no_such_workspace"
    );
}

#[test]
fn what_cannot_be_opened_or_listed_is_an_error_not_a_crash() {
    let tree = sample();
    let mut engine = Engine::new();
    assert_eq!(
        refused(
            &mut engine,
            "workspace.open",
            json!({"path": tree.0.join("README.md")})
        ),
        "io"
    );
    assert_eq!(
        refused(
            &mut engine,
            "workspace.open",
            json!({"path": tree.0.join("missing")})
        ),
        "io"
    );
    let id = tree.open(&mut engine);
    assert_eq!(
        refused(
            &mut engine,
            "workspace.children",
            json!({"workspace": id, "folder": "../.."})
        ),
        "io"
    );
    assert_eq!(
        refused(
            &mut engine,
            "workspace.find",
            json!({"workspace": 999, "query": "a"})
        ),
        "no_such_workspace"
    );
}
