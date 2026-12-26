//! What Flow finds in files, kept beyond one run in a SQLite store
//! (`flow.store`): a file drift has read before is not read through
//! again, by another engine, in another folder, or after the rules
//! changed by name; and what is found is what is found without it.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder, gone when this is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(what: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-flow-store-{what}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(drift_buffer::file::real_path(&root).unwrap())
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const APP: &str = "\
from flask import request

import db


def search():
    q = request.args.get('q')
    return db.run_query(q)


def handle(message):
    audit(read_queue())
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

fn app() -> Scratch {
    let tree = Scratch::new("app");
    tree.write("app.py", APP);
    tree.write("store/db.py", DB);
    tree.write("README.md", "# An app\n");
    tree
}

/// An engine that knows the packs, keeping what it finds in the store
/// at `store` if one is given, with the folder at `root` open.
fn open(root: &Path, store: Option<&Path>) -> (Engine, u64) {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": repo.join("packs"), "grammars": repo.join("build/grammars")}),
    );
    if let Some(store) = store {
        run(&mut engine, "flow.store", json!({"path": store}));
    }
    let id = run(&mut engine, "workspace.open", json!({"path": root}))["id"]
        .as_u64()
        .expect("an id");
    run(&mut engine, "workspace.wait", json!({"workspace": id}));
    (engine, id)
}

fn looked(engine: &mut Engine, workspace: u64) -> Value {
    let flow = run(engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    run(engine, "flow.wait", json!({"flow": flow}));
    run(engine, "flow.poll", json!({"flow": flow}))
}

fn census(engine: &mut Engine, workspace: u64) -> Value {
    let id = run(engine, "flow.census_start", json!({"workspace": workspace}))["census"]
        .as_u64()
        .expect("a number");
    run(engine, "flow.census_wait", json!({"census": id}));
    run(engine, "flow.census_poll", json!({"census": id}))
}

/// What a look found, as the shells are handed it, less what says how
/// it went.
fn found(look: &Value) -> Value {
    assert_eq!(look["done"], json!(true), "{look}");
    json!({"paths": look["paths"], "problems": look["problems"]})
}

#[test]
fn what_one_run_read_the_next_reads_from_the_store() {
    let tree = app();
    let store = Scratch::new("store");
    let at = store.0.join("flow.sqlite");
    let (mut first, workspace) = open(&tree.0, Some(&at));
    let read = looked(&mut first, workspace);
    assert_eq!(read["parsed"], json!(2), "{read}");
    assert!(!read["paths"].as_array().unwrap().is_empty());
    let kept = run(&mut first, "flow.store", json!({"path": at}));
    assert_eq!(kept["files"], json!(2), "{kept}");
    assert_eq!(kept["path"], json!(at));
    drop(first);

    // Started again: nothing is read through, and what is found is
    // what was.
    let (mut again, workspace) = open(&tree.0, Some(&at));
    let had = looked(&mut again, workspace);
    assert_eq!(had["parsed"], json!(0), "{had}");
    assert_eq!(found(&had), found(&read));

    // And it is what an engine with no store finds.
    let (mut plain, workspace) = open(&tree.0, None);
    let fresh = looked(&mut plain, workspace);
    assert_eq!(fresh["parsed"], json!(2));
    assert_eq!(found(&fresh), found(&read));

    // A file changed is read through, and only it.
    tree.write("store/db.py", "def run_query(q):\n    return q\n");
    let (mut changed, workspace) = open(&tree.0, Some(&at));
    let after = looked(&mut changed, workspace);
    assert_eq!(after["parsed"], json!(1), "{after}");
    assert!(after["paths"].as_array().unwrap().is_empty(), "{after}");
}

#[test]
fn the_store_knows_a_file_by_its_text_not_where_it_is() {
    let (one, other) = (app(), app());
    let store = Scratch::new("store");
    let at = store.0.join("flow.sqlite");
    let (mut first, workspace) = open(&one.0, Some(&at));
    assert_eq!(looked(&mut first, workspace)["parsed"], json!(2));
    let (mut second, workspace) = open(&other.0, Some(&at));
    assert_eq!(looked(&mut second, workspace)["parsed"], json!(0));
}

#[test]
fn rules_changed_by_name_read_nothing_through_and_find_what_a_fresh_read_finds() {
    let tree = app();
    let store = Scratch::new("store");
    let at = store.0.join("flow.sqlite");
    let (mut engine, workspace) = open(&tree.0, Some(&at));
    let before = looked(&mut engine, workspace);
    let rules = "\
[[source]]
name = \"Queue\"
kind = \"queue\"
symbols = [\"read_queue\"]

[[sink]]
name = \"Audit\"
kind = \"audit\"
symbols = [\"audit\"]
";
    tree.write(".drift/flow.toml", rules);
    let marked = looked(&mut engine, workspace);
    assert_eq!(marked["parsed"], json!(0), "{marked}");
    assert_eq!(
        marked["paths"].as_array().unwrap().len(),
        before["paths"].as_array().unwrap().len() + 1,
        "{marked}"
    );
    // A new engine, the store's own entries judged by the new rules.
    let (mut again, again_workspace) = open(&tree.0, Some(&at));
    let had = looked(&mut again, again_workspace);
    assert_eq!(had["parsed"], json!(0), "{had}");
    let (mut plain, plain_workspace) = open(&tree.0, None);
    let fresh = looked(&mut plain, plain_workspace);
    assert_eq!(found(&marked), found(&fresh));
    assert_eq!(found(&had), found(&fresh));

    // Switched off by name, and back: still nothing read through.
    tree.write(
        ".drift/flow.toml",
        &format!("disable = [\"Audit\"]\n{rules}"),
    );
    let off = looked(&mut engine, workspace);
    assert_eq!(off["parsed"], json!(0));
    assert_eq!(found(&off), found(&before));
    tree.write(".drift/flow.toml", rules);
    assert_eq!(found(&looked(&mut engine, workspace)), found(&fresh));
}

#[test]
fn a_rule_with_a_new_query_reads_each_file_through_once() {
    let tree = app();
    let store = Scratch::new("store");
    let at = store.0.join("flow.sqlite");
    let (mut engine, workspace) = open(&tree.0, Some(&at));
    looked(&mut engine, workspace);
    tree.write(
        ".drift/flow.toml",
        "\
[[source]]
name = \"Message\"
kind = \"queue\"
language = \"python\"
query = '''
(call function: (identifier) @name (#eq? @name \"read_queue\")) @source
'''

[[sink]]
name = \"Audit\"
kind = \"audit\"
symbols = [\"audit\"]
",
    );
    let queried = looked(&mut engine, workspace);
    assert_eq!(queried["parsed"], json!(2), "{queried}");
    assert_eq!(queried["problems"], json!([]), "{queried}");
    let (mut plain, plain_workspace) = open(&tree.0, None);
    let fresh = looked(&mut plain, plain_workspace);
    assert_eq!(found(&queried), found(&fresh));
    assert!(
        fresh["paths"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| path["source"]["rule"] == "Message"),
        "{fresh}"
    );
    // What that query found is kept now too.
    let (mut again, again_workspace) = open(&tree.0, Some(&at));
    assert_eq!(looked(&mut again, again_workspace)["parsed"], json!(0));
}

#[test]
fn a_census_from_the_store_is_the_census_without_it() {
    let tree = app();
    tree.write(
        "crypto.py",
        "from cryptography.fernet import Fernet\n\n\ndef seal(key, data):\n    return Fernet(key).encrypt(data)\n",
    );
    let store = Scratch::new("store");
    let at = store.0.join("flow.sqlite");
    let (mut first, workspace) = open(&tree.0, Some(&at));
    let taken = census(&mut first, workspace);
    assert!(!taken["families"].as_array().unwrap().is_empty(), "{taken}");
    let (mut again, workspace) = open(&tree.0, Some(&at));
    let had = census(&mut again, workspace);
    assert_eq!(had["parsed"], taken["parsed"]);
    assert_eq!(had["families"], taken["families"]);
    let (mut plain, workspace) = open(&tree.0, None);
    assert_eq!(census(&mut plain, workspace)["families"], taken["families"]);
}

#[test]
fn a_store_cleared_or_off_keeps_nothing() {
    let tree = app();
    let store = Scratch::new("store");
    let at = store.0.join("flow.sqlite");
    let (mut engine, workspace) = open(&tree.0, Some(&at));
    looked(&mut engine, workspace);
    let cleared = run(&mut engine, "flow.store_clear", json!({}));
    assert_eq!(cleared["files"], json!(0), "{cleared}");
    let (mut again, again_workspace) = open(&tree.0, Some(&at));
    assert_eq!(looked(&mut again, again_workspace)["parsed"], json!(2));

    let off = run(&mut again, "flow.store", json!({"off": true}));
    assert_eq!(off["path"], Value::Null);
    tree.write("store/db.py", "def run_query(q):\n    return q\n");
    looked(&mut again, again_workspace);
    let (mut third, third_workspace) = open(&tree.0, Some(&at));
    assert_eq!(looked(&mut third, third_workspace)["parsed"], json!(1));
}

#[test]
fn a_store_that_cannot_be_made_is_refused() {
    let tree = app();
    let blocked = Scratch::new("blocked");
    blocked.write("file", "not a folder");
    let mut engine = Engine::new();
    let refused = engine
        .run(
            "flow.store",
            json!({"path": blocked.0.join("file/flow.sqlite")}),
        )
        .expect_err("refused");
    assert_eq!(refused.code, "no_store");
    drop(tree);
}
