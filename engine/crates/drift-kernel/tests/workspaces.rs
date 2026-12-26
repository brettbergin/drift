//! A window of several folders asks the engine across all of them at
//! once (docs/workspaces.md): `workspace.find`, `search.start` and
//! `symbols.find` take `workspaces`, a list of open folders, in place of
//! one `workspace`; what they find is ranked or gathered together, and
//! each result says which folder it came from. Asked of one folder,
//! each is as it always was.
//!
//! The symbols need the packs' grammars built: `make grammars`.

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
            "drift-kernel-workspaces-{}-{}",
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
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An engine that knows the packs, for what files define.
fn engine_with_packs() -> Engine {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    engine
}

fn api() -> Tree {
    Tree::new(&[
        ("src/server.rs", "fn serve() {}\nfn needle() {}\n"),
        ("src/deep/nested/handler_server.rs", "fn handle() {}\n"),
        ("notes.txt", "needle\n"),
    ])
}

fn lib() -> Tree {
    Tree::new(&[
        ("server.rs", "fn listen() {}\n"),
        ("lib.rs", "fn needle() {}\nfn needle_too() {}\n"),
    ])
}

fn paths_and_folders(found: &Value, key: &str) -> Vec<(String, u64)> {
    found[key]
        .as_array()
        .expect("a list")
        .iter()
        .map(|item| {
            (
                item["path"].as_str().expect("a path").to_string(),
                item["workspace"].as_u64().expect("the folder it is of"),
            )
        })
        .collect()
}

// MARK: Go to File

#[test]
fn files_are_ranked_across_folders_and_each_says_its_folder() {
    let (api, lib) = (api(), lib());
    let mut engine = Engine::new();
    let first = api.open(&mut engine);
    let second = lib.open(&mut engine);
    let found = run(
        &mut engine,
        "workspace.find",
        json!({"workspaces": [first, second], "query": "server"}),
    );
    // The second folder's `server.rs` is shorter than the first's
    // `src/server.rs`, so it is first however the folders are listed;
    // the one buried in folders comes last.
    assert_eq!(
        paths_and_folders(&found, "matches"),
        vec![
            ("server.rs".to_string(), second),
            ("src/server.rs".to_string(), first),
            ("src/deep/nested/handler_server.rs".to_string(), first),
        ]
    );
    assert_eq!(found["total"], json!(3));
    assert_eq!(found["indexing"], json!(false));
    assert_eq!(found["matches"][0]["positions"], json!([0, 1, 2, 3, 4, 5]));
}

#[test]
fn files_across_folders_are_no_more_than_the_limit() {
    let (api, lib) = (api(), lib());
    let mut engine = Engine::new();
    let first = api.open(&mut engine);
    let second = lib.open(&mut engine);
    let found = run(
        &mut engine,
        "workspace.find",
        json!({"workspaces": [first, second], "query": "", "limit": 4}),
    );
    assert_eq!(found["matches"].as_array().unwrap().len(), 4);
    assert_eq!(found["total"], json!(5), "every file of both is counted");
    // Nothing typed: each folder's files in its order, first folder
    // first.
    assert_eq!(found["matches"][0]["workspace"], json!(first));
}

#[test]
fn one_folder_finds_files_as_it_always_did() {
    let api = api();
    let mut engine = Engine::new();
    let id = api.open(&mut engine);
    let found = run(
        &mut engine,
        "workspace.find",
        json!({"workspace": id, "query": "notes"}),
    );
    assert_eq!(
        found,
        json!({
            "matches": [{"path": "notes.txt", "positions": [0, 1, 2, 3, 4]}],
            "total": 1,
            "indexing": false,
        })
    );
}

#[test]
fn a_folder_list_needs_folders_that_are_open() {
    let api = api();
    let mut engine = Engine::new();
    let id = api.open(&mut engine);
    assert_eq!(
        refused(
            &mut engine,
            "workspace.find",
            json!({"workspaces": [id, 999_999], "query": "x"}),
        ),
        "no_such_workspace"
    );
    assert_eq!(
        refused(&mut engine, "workspace.find", json!({"query": "x"})),
        "bad_arguments"
    );
}

// MARK: Find in Files

#[test]
fn a_search_across_folders_reports_each_folder_on_its_own() {
    let (api, lib) = (api(), lib());
    let mut engine = Engine::new();
    let first = api.open(&mut engine);
    let second = lib.open(&mut engine);
    let started = run(
        &mut engine,
        "search.start",
        json!({"workspaces": [first, second], "pattern": "needle", "case_sensitive": true}),
    );
    let id = started["search"].as_u64().expect("a search");
    // Each folder's own search, which can be asked on its own.
    let each: Vec<(u64, u64)> = started["folders"]
        .as_array()
        .expect("the folders")
        .iter()
        .map(|folder| {
            (
                folder["workspace"].as_u64().unwrap(),
                folder["search"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        each.iter().map(|(of, _)| *of).collect::<Vec<_>>(),
        vec![first, second]
    );
    run(&mut engine, "search.wait", json!({"search": id}));
    let found = run(&mut engine, "search.poll", json!({"search": id}));
    assert_eq!(found["done"], json!(true));
    assert_eq!(found["matches"], json!(4));
    assert_eq!(found["matched_files"], json!(3));
    let folders = found["folders"].as_array().expect("progress by folder");
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[0]["workspace"], json!(first));
    assert_eq!(folders[0]["matches"], json!(2));
    assert_eq!(folders[0]["done"], json!(true));
    let first_paths: Vec<&str> = folders[0]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect();
    assert_eq!(first_paths, vec!["notes.txt", "src/server.rs"]);
    assert_eq!(folders[1]["workspace"], json!(second));
    assert_eq!(folders[1]["files"][0]["path"], json!("lib.rs"));
    assert_eq!(folders[1]["matches"], json!(2));
    // Asked from after what was taken in, folder by folder.
    let later = run(
        &mut engine,
        "search.poll",
        json!({"search": id, "after": [2, 0]}),
    );
    assert_eq!(later["folders"][0]["files"], json!([]));
    assert_eq!(later["folders"][1]["files"][0]["path"], json!("lib.rs"));
    // And each folder's own search says the same as its part.
    let own = run(&mut engine, "search.poll", json!({"search": each[1].1}));
    assert_eq!(own["files"], folders[1]["files"]);
}

#[test]
fn what_has_changed_since_a_search_across_folders_is_said_for_each() {
    let (api, lib) = (api(), lib());
    let mut engine = Engine::new();
    let first = api.open(&mut engine);
    let second = lib.open(&mut engine);
    let id = run(
        &mut engine,
        "search.start",
        json!({"workspaces": [first, second], "pattern": "needle"}),
    )["search"]
        .as_u64()
        .unwrap();
    run(&mut engine, "search.wait", json!({"search": id}));
    fs::write(lib.0.join("lib.rs"), "changed\n").unwrap();
    let stale = run(&mut engine, "search.stale", json!({"search": id}));
    assert_eq!(
        stale["folders"],
        json!([
            {"workspace": first, "files": [], "unmatched_changed": []},
            {"workspace": second, "files": ["lib.rs"], "unmatched_changed": []},
        ])
    );
    // Called off, it is gone, and so is each folder's part.
    run(&mut engine, "search.cancel", json!({"search": id}));
    assert_eq!(
        refused(&mut engine, "search.poll", json!({"search": id})),
        "no_such_search"
    );
}

#[test]
fn a_new_search_of_a_folder_calls_off_a_search_across_it() {
    let (api, lib) = (api(), lib());
    let mut engine = Engine::new();
    let first = api.open(&mut engine);
    let second = lib.open(&mut engine);
    let across = run(
        &mut engine,
        "search.start",
        json!({"workspaces": [first, second], "pattern": "needle"}),
    )["search"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "search.start",
        json!({"workspace": second, "pattern": "fn"}),
    );
    assert_eq!(
        refused(&mut engine, "search.poll", json!({"search": across})),
        "no_such_search"
    );
}

#[test]
fn one_folder_is_searched_as_it_always_was() {
    let api = api();
    let mut engine = Engine::new();
    let id = api.open(&mut engine);
    let started = run(
        &mut engine,
        "search.start",
        json!({"workspace": id, "pattern": "needle"}),
    );
    assert_eq!(started.as_object().unwrap().len(), 1, "{started}");
    let search = started["search"].as_u64().unwrap();
    run(&mut engine, "search.wait", json!({"search": search}));
    let found = run(&mut engine, "search.poll", json!({"search": search}));
    assert!(found.get("folders").is_none());
    assert_eq!(found["matches"], json!(2));
}

// MARK: Go to Symbol in Folder

#[test]
fn symbols_are_ranked_across_folders_and_each_says_its_folder() {
    let (api, lib) = (api(), lib());
    let mut engine = engine_with_packs();
    let first = api.open(&mut engine);
    let second = lib.open(&mut engine);
    run(&mut engine, "symbols.wait", json!({"workspace": first}));
    run(&mut engine, "symbols.wait", json!({"workspace": second}));
    let found = run(
        &mut engine,
        "symbols.find",
        json!({"workspaces": [first, second], "query": "needle"}),
    );
    let names: Vec<(&str, &str, u64)> = found["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|symbol| {
            (
                symbol["name"].as_str().unwrap(),
                symbol["path"].as_str().unwrap(),
                symbol["workspace"].as_u64().unwrap(),
            )
        })
        .collect();
    // Of the two that are just `needle`, the first folder's first.
    assert_eq!(
        names,
        vec![
            ("needle", "src/server.rs", first),
            ("needle", "lib.rs", second),
            ("needle_too", "lib.rs", second),
        ]
    );
    assert_eq!(found["total"], json!(3));
    assert_eq!(found["indexing"], json!(false));
    // A folder each, the same as asked alone.
    let alone = run(
        &mut engine,
        "symbols.find",
        json!({"workspace": second, "query": "needle"}),
    );
    assert_eq!(alone["total"], json!(2));
    assert!(alone["symbols"][0].get("workspace").is_none());
}
