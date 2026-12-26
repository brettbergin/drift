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
        Self(drift_buffer::file::real_path(&root).unwrap())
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

#[test]
fn a_folder_s_profile_says_what_kind_of_project_it_is() {
    let tree = Tree::new(&[
        (
            "pyproject.toml",
            "[project]\nname = \"inventory\"\ndependencies = [\"flask\"]\n",
        ),
        ("uv.lock", ""),
        ("Makefile", "test:\n\tuv run pytest\n"),
        ("src/app.py", ""),
    ]);
    let mut engine = Engine::new();
    let id = tree.open(&mut engine);
    let profile = run(&mut engine, "workspace.profile", json!({"workspace": id}));
    assert_eq!(profile["indexing"], json!(false));
    assert_eq!(
        profile["projects"],
        json!([
            {
                "path": "", "kind": "python", "name": "inventory", "manager": "uv",
                "runtime": null, "environment": null, "workspace": false,
                "frameworks": ["flask"], "tools": [],
                "tasks": [{"name": "install", "command": "uv sync"}],
            },
            {
                "path": "", "kind": "make", "name": null, "manager": null,
                "runtime": null, "environment": null, "workspace": false,
                "frameworks": [], "tools": [],
                "tasks": [{"name": "test", "command": "make test"}],
            },
        ])
    );
}

#[test]
fn a_profile_counts_the_folder_s_files_by_language() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let tree = Tree::new(&[
        ("a.py", ""),
        ("b.py", ""),
        ("pkg/c.py", ""),
        ("README.md", ""),
        ("Makefile", ""),
        ("data.xyz", ""),
        ("notes", ""),
    ]);
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    let id = tree.open(&mut engine);
    let profile = run(&mut engine, "workspace.profile", json!({"workspace": id}));
    // The most files first, then by name. A file no pack knows is not
    // counted, and the shares are of the files that are.
    assert_eq!(
        profile["languages"],
        json!([
            {"name": "python", "title": "Python", "files": 3, "share": 0.6},
            {"name": "make", "title": "Make", "files": 1, "share": 0.2},
            {"name": "markdown", "title": "Markdown", "files": 1, "share": 0.2},
        ])
    );
}

#[test]
fn with_no_packs_a_profile_has_no_languages() {
    let tree = Tree::new(&[("a.py", "")]);
    let mut engine = Engine::new();
    let id = tree.open(&mut engine);
    let profile = run(&mut engine, "workspace.profile", json!({"workspace": id}));
    assert_eq!(profile["languages"], json!([]));
    assert_eq!(profile["projects"], json!([]));
}

#[test]
fn a_script_with_no_extension_is_counted_by_its_shebang_line() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let tree = Tree::new(&[
        ("a.py", ""),
        ("bin/deploy", "#!/usr/bin/env python3\nprint('hi')\n"),
        ("bin/setup", "#!/bin/bash\necho hi\n"),
        ("notes", "just words\n"),
        ("data.xyz", "#!/bin/bash\n"),
    ]);
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    let id = tree.open(&mut engine);
    let profile = run(&mut engine, "workspace.profile", json!({"workspace": id}));
    // A name with an extension no pack knows is not looked into.
    assert_eq!(
        profile["languages"],
        json!([
            {"name": "python", "title": "Python", "files": 2, "share": 2.0 / 3.0},
            {"name": "bash", "title": "Shell", "files": 1, "share": 1.0 / 3.0},
        ])
    );
}

#[test]
fn a_kind_of_project_a_pack_declares_is_in_the_profile() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let tree = Tree::new(&[
        ("CMakeLists.txt", "project(tool C)\n"),
        ("src/main.c", "int main(void) { return 0; }\n"),
        ("vendor/lib/CMakeLists.txt", ""),
    ]);
    let mut engine = Engine::new();
    // With no packs, the folder is no project.
    let id = tree.open(&mut engine);
    let profile = run(&mut engine, "workspace.profile", json!({"workspace": id}));
    assert_eq!(profile["projects"], json!([]));
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    let profile = run(&mut engine, "workspace.profile", json!({"workspace": id}));
    assert_eq!(
        profile["projects"],
        json!([{
            "path": "", "kind": "cmake", "name": null, "manager": null,
            "runtime": null, "environment": null, "workspace": false,
            "frameworks": [], "tools": [],
            "tasks": [
                {"name": "build", "command": "cmake -B build && cmake --build build"},
                {"name": "test", "command": "ctest --test-dir build"},
            ],
        }])
    );
}

#[test]
fn a_file_s_entry_says_the_language_a_pack_knows_it_as() {
    let tree = Tree::new(&[
        ("main.py", "print(1)\n"),
        ("Dockerfile.dev", "FROM scratch\n"),
        // No extension: what it is, is in how it begins.
        ("deploy", "#!/usr/bin/env python3\nprint(1)\n"),
        ("plain", "nothing that says\n"),
        ("notes.xyz", "#!/bin/sh\n"),
        ("scripts/run", "#!/bin/bash\n"),
    ]);
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": repository.join("packs"), "grammars": repository.join("build/grammars")}),
    );
    let id = tree.open(&mut engine);
    let top = run(&mut engine, "workspace.children", json!({"workspace": id}));
    assert_eq!(
        top["entries"],
        json!([
            {"name": "scripts", "path": "scripts", "kind": "folder", "ignored": false},
            {"name": "deploy", "path": "deploy", "kind": "file", "ignored": false, "language": "python"},
            {"name": "Dockerfile.dev", "path": "Dockerfile.dev", "kind": "file", "ignored": false, "language": "dockerfile"},
            {"name": "main.py", "path": "main.py", "kind": "file", "ignored": false, "language": "python"},
            // An extension no pack knows is not looked into.
            {"name": "notes.xyz", "path": "notes.xyz", "kind": "file", "ignored": false},
            {"name": "plain", "path": "plain", "kind": "file", "ignored": false},
        ])
    );
    let inside = run(
        &mut engine,
        "workspace.children",
        json!({"workspace": id, "folder": "scripts"}),
    );
    assert_eq!(
        inside["entries"],
        json!([
            {"name": "run", "path": "scripts/run", "kind": "file", "ignored": false, "language": "bash"},
        ])
    );
}

#[test]
fn workspace_integrity_last_owner_releases_search() {
    let mut engine = Engine::new();
    let tree = sample();
    let args = json!({"path":tree.0, "lease":true});
    let id = run(&mut engine, "workspace.open", args.clone())["id"].clone();
    assert_eq!(run(&mut engine, "workspace.open", args)["id"], id);
    let ws = json!({"workspace":id});
    run(&mut engine, "workspace.wait", ws.clone());
    let search = run(
        &mut engine,
        "search.start",
        json!({"workspace":id,"pattern":"main"}),
    )["search"]
        .clone();
    let poll = json!({"search":search});
    run(&mut engine, "search.wait", poll.clone());
    run(&mut engine, "workspace.close", ws.clone());
    run(&mut engine, "workspace.status", ws.clone());
    run(&mut engine, "workspace.close", ws.clone());
    assert!(engine.run("search.poll", poll).is_err());
    assert!(engine.run("workspace.status", ws).is_err());
}
