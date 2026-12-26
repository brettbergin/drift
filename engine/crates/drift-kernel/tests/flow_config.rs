//! A folder's own rules as a console sees and changes them:
//! `flow.config` says everything that sets what flow looks for in a
//! folder, and where each part of it comes from; `flow.config_edit`
//! changes the folder's `.drift/flow.toml` an entry at a time, as text,
//! and refuses what the engine could not read. `[look]` says how far a
//! look goes when `flow.start` does not.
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

/// The code a command refuses with.
fn refused(engine: &mut Engine, name: &str, args: Value) -> String {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => error.code.to_string(),
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of files, gone when this is dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-flow-config-{}-{}",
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

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    fn path(&self, path: &str) -> String {
        self.0
            .join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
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

const APP: &str = "\
from flask import request

import db


def search():
    q = request.args.get('q')
    return db.run_query(q)
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

fn app() -> Tree {
    Tree::new(&[
        ("app.py", APP),
        ("store/db.py", DB),
        (
            "README.md",
            "# An app\n\nrequest.args and cursor.execute are words here.\n",
        ),
        ("build.c", "int main(void) { execute(); }\n"),
    ])
}

/// Looks through the folder, waits, and gives what was found.
fn looked(engine: &mut Engine, workspace: u64, more: Value) -> Value {
    let mut args = json!({"workspace": workspace});
    for (key, value) in more.as_object().into_iter().flatten() {
        args[key] = value.clone();
    }
    let flow = run(engine, "flow.start", args)["flow"]
        .as_u64()
        .expect("a number");
    run(engine, "flow.wait", json!({"flow": flow}));
    let mut found = run(engine, "flow.poll", json!({"flow": flow}));
    found["flow"] = json!(flow);
    found
}

/// Each path found, as where it starts, each hop, and where it ends.
fn paths(found: &Value) -> usize {
    found["paths"].as_array().map_or(0, Vec::len)
}

const OURS: &str = "\
# Kept by hand as well.
disable = [\"Code evaluation\"]

[[sink]]
name = \"Our shell\"
kind = \"command\" # ours
symbols = [\"run_shell\"]

[[require]]
name = \"No shell from requests\"
from = \"request\"
to = \"Our shell\"
";

#[test]
fn the_config_says_every_rule_and_where_it_comes_from() {
    let tree = app();
    tree.write(".drift/flow.toml", OURS);
    let (mut engine, workspace) = tree.open();
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(config["exists"], json!(true));
    assert_eq!(config["problem"], Value::Null);
    assert_eq!(config["path"], json!(tree.path(".drift/flow.toml")));
    assert_eq!(config["disable"], json!(["Code evaluation"]));
    assert_eq!(config["tests"], json!(false));
    assert_eq!(
        config["look"],
        json!({"depth": 8, "returns": 1, "each": 3, "limit": 500})
    );
    assert_eq!(config["look_set"], json!({}));
    assert_eq!(config["servers"], json!(false));
    assert_eq!(config["most"]["depth"], json!(32));
    let rules = config["rules"].as_array().expect("rules");
    let ours = rules
        .iter()
        .find(|rule| rule["name"] == json!("Our shell"))
        .expect("the folder's rule");
    assert_eq!(ours["from"], json!("folder"));
    assert_eq!(ours["as"], json!("sink"));
    assert_eq!(ours["language"], Value::Null);
    assert_eq!(ours["symbols"], json!(["run_shell"]));
    assert_eq!(ours["on"], json!(true));
    assert_eq!(ours["argument"], Value::Null);
    assert_eq!(ours["builds"], json!(false));
    let eval = rules
        .iter()
        .find(|rule| {
            rule["name"] == json!("Code evaluation") && rule["language"] == json!("python")
        })
        .expect("the pack's rule");
    assert_eq!(eval["from"], json!("pack"));
    assert_eq!(eval["on"], json!(false));
    assert_eq!(eval["overridden"], json!(false));
    assert_eq!(
        config["requirements"][0]["name"],
        json!("No shell from requests")
    );
    assert_eq!(config["requirements"][0]["unknown"], json!([]));
    assert_eq!(
        config["reviews"],
        json!({"fine": 0, "fix": 0, "paths": [], "problem": null})
    );
    let version = config["version"].as_str().expect("a version").to_string();
    assert_eq!(version.len(), 16);
    // Asked again, it says the same.
    assert_eq!(
        run(&mut engine, "flow.config", json!({"workspace": workspace})),
        config
    );
}

#[test]
fn a_folder_with_no_rules_has_a_config_too() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(config["exists"], json!(false));
    assert_eq!(config["version"], json!(""));
    assert_eq!(config["disable"], json!([]));
    assert!(
        config["rules"]
            .as_array()
            .is_some_and(|rules| !rules.is_empty())
    );
}

#[test]
fn a_rule_of_the_folders_over_a_packs_says_so() {
    let tree = app();
    tree.write(
        ".drift/flow.toml",
        "[[sink]]\nname = \"SQL execution\"\nkind = \"sql\"\nlanguage = \"python\"\nsymbols = [\"*.run_sql\"]\n",
    );
    let (mut engine, workspace) = tree.open();
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    let rules = config["rules"].as_array().expect("rules");
    let theirs = rules
        .iter()
        .find(|rule| {
            rule["name"] == json!("SQL execution")
                && rule["language"] == json!("python")
                && rule["from"] == json!("pack")
        })
        .expect("the pack's");
    assert_eq!(theirs["overridden"], json!(true));
}

#[test]
fn a_file_the_engine_cannot_read_is_said() {
    let tree = app();
    tree.write(".drift/flow.toml", "[look]\ndepth = 99\n");
    let (mut engine, workspace) = tree.open();
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(config["exists"], json!(true));
    assert!(
        config["problem"]
            .as_str()
            .is_some_and(|why| why.contains("depth")),
        "{config}"
    );
}

#[test]
fn edits_are_written_keeping_the_file_as_written() {
    let tree = app();
    tree.write(".drift/flow.toml", OURS);
    let (mut engine, workspace) = tree.open();
    let edited = run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "edits": [
            {"op": "enable", "name": "Code evaluation"},
            {"op": "disable", "name": "SQL execution"},
            {"op": "put", "as": "sink", "rule": {"name": "Our shell", "kind": "exec", "symbols": ["run_shell"]}}
        ]}),
    );
    assert_eq!(edited["changed"], json!(true));
    let text = tree.read(".drift/flow.toml");
    assert!(
        text.starts_with("# Kept by hand as well.\ndisable = [\"SQL execution\"]\n"),
        "{text}"
    );
    assert!(text.contains("kind = \"exec\" # ours"), "{text}");
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(edited["version"], config["version"]);
    // Made again, nothing changes and nothing is written.
    let again = run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "edits": [{"op": "disable", "name": "SQL execution"}]}),
    );
    assert_eq!(again["changed"], json!(false));
}

#[test]
fn an_edit_to_a_file_changed_meanwhile_is_refused() {
    let tree = app();
    tree.write(".drift/flow.toml", OURS);
    let (mut engine, workspace) = tree.open();
    let version =
        run(&mut engine, "flow.config", json!({"workspace": workspace}))["version"].clone();
    tree.write(".drift/flow.toml", &format!("{OURS}\n# and by hand\n"));
    let edit = json!({"workspace": workspace, "version": version,
        "edits": [{"op": "tests", "value": true}]});
    assert_eq!(refused(&mut engine, "flow.config_edit", edit), "changed");
    assert!(!tree.read(".drift/flow.toml").contains("tests"));
}

#[test]
fn an_edit_the_engine_would_refuse_writes_nothing() {
    let tree = app();
    tree.write(".drift/flow.toml", OURS);
    let (mut engine, workspace) = tree.open();
    let edit = json!({"workspace": workspace, "edits": [
        {"op": "tests", "value": true},
        {"op": "put", "as": "source", "rule": {"name": "Nothing", "kind": "request"}}
    ]});
    assert_eq!(refused(&mut engine, "flow.config_edit", edit), "bad_rules");
    assert_eq!(tree.read(".drift/flow.toml"), OURS);
    let unknown = json!({"workspace": workspace, "edits": [{"op": "rename", "name": "x"}]});
    assert_eq!(
        refused(&mut engine, "flow.config_edit", unknown),
        "bad_arguments"
    );
}

#[test]
fn a_folder_with_no_file_is_given_one() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let edited = run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "version": "", "edits": [{"op": "disable", "name": "SQL execution"}]}),
    );
    assert_eq!(edited["changed"], json!(true));
    assert_eq!(
        tree.read(".drift/flow.toml"),
        "disable = [\"SQL execution\"]\n"
    );
    assert_eq!(paths(&looked(&mut engine, workspace, json!({}))), 0);
}

#[test]
fn the_folders_look_table_says_how_far_a_look_goes() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    assert_eq!(paths(&looked(&mut engine, workspace, json!({}))), 1);
    run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "edits": [{"op": "look", "bound": "depth", "value": 0}]}),
    );
    assert_eq!(tree.read(".drift/flow.toml"), "[look]\ndepth = 0\n");
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(config["look"]["depth"], json!(0));
    assert_eq!(config["look_set"], json!({"depth": 0}));
    assert_eq!(paths(&looked(&mut engine, workspace, json!({}))), 0);
    // What a look is asked for goes over what the folder says.
    assert_eq!(
        paths(&looked(&mut engine, workspace, json!({"depth": 1}))),
        1
    );
}

#[test]
fn a_rule_can_be_tried_before_it_is_written() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let tried = run(
        &mut engine,
        "flow.config_try",
        json!({"workspace": workspace, "as": "sink", "language": "python", "symbols": ["*.run_query"]}),
    );
    assert_eq!(tried["problem"], Value::Null);
    assert_eq!(tried["truncated"], json!(false));
    let places = tried["places"].as_array().expect("places");
    assert_eq!(places.len(), 1, "{tried}");
    assert_eq!(places[0]["file"], json!("app.py"));
    assert_eq!(places[0]["line"], json!(7));
    assert_eq!(places[0]["text"], json!("return db.run_query(q)"));
    // By a query too.
    let queried = run(
        &mut engine,
        "flow.config_try",
        json!({"workspace": workspace, "as": "source", "language": "python",
               "query": "(attribute attribute: (identifier) @a (#eq? @a \"args\")) @source"}),
    );
    assert_eq!(
        queried["places"].as_array().map(Vec::len),
        Some(1),
        "{queried}"
    );
    // Nothing is written.
    assert_eq!(tree.read(".drift/flow.toml"), "");
}

#[test]
fn a_rule_that_cannot_be_tried_says_why() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let nothing = run(
        &mut engine,
        "flow.config_try",
        json!({"workspace": workspace, "as": "sink", "language": "python"}),
    );
    assert!(
        nothing["problem"]
            .as_str()
            .is_some_and(|why| why.contains("would find nothing")),
        "{nothing}"
    );
    let wrong = run(
        &mut engine,
        "flow.config_try",
        json!({"workspace": workspace, "as": "sink", "language": "python", "query": "(no_such_node) @sink"}),
    );
    assert!(wrong["problem"].is_string(), "{wrong}");
    assert_eq!(wrong["places"], json!([]));
    let unknown = run(
        &mut engine,
        "flow.config_try",
        json!({"workspace": workspace, "as": "sink", "language": "cobol", "symbols": ["x"]}),
    );
    assert!(
        unknown["problem"]
            .as_str()
            .is_some_and(|why| why.contains("cobol")),
        "{unknown}"
    );
}

#[test]
fn the_config_lists_what_was_said_of_paths() {
    let tree = app();
    tree.write(
        ".drift/flow-reviews.toml",
        "[[path]]\nfingerprint = \"3f0c2a9b81d4e677\"\ntitle = \"A to B\"\nverdict = \"fine\"\nnote = \"checked\"\n",
    );
    let (mut engine, workspace) = tree.open();
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(
        config["reviews"],
        json!({"fine": 1, "fix": 0, "problem": null, "paths": [
            {"fingerprint": "3f0c2a9b81d4e677", "title": "A to B", "verdict": "fine", "note": "checked"}
        ]})
    );
}

#[test]
fn a_sinks_argument_and_the_servers_switch_are_said_and_written() {
    let tree = app();
    tree.write(".drift/flow.toml", OURS);
    let (mut engine, workspace) = tree.open();
    let version =
        run(&mut engine, "flow.config", json!({"workspace": workspace}))["version"].clone();
    run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "version": version, "edits": [
            {"op": "put", "as": "sink", "rule": {
                "name": "Our shell", "kind": "command", "symbols": ["run_shell"],
                "argument": 0, "builds": true,
            }},
            {"op": "servers", "on": true},
        ]}),
    );
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(config["servers"], json!(true));
    let ours = config["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .find(|rule| rule["name"] == json!("Our shell"))
        .expect("the folder's rule")
        .clone();
    assert_eq!(ours["argument"], json!(0));
    assert_eq!(ours["builds"], json!(true));
    // A pack's sink says its own.
    let sql = config["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .find(|rule| {
            rule["as"] == json!("sink")
                && rule["argument"] == json!(0)
                && rule["from"] == json!("pack")
        });
    assert!(sql.is_some(), "a pack's SQL sink judges its first argument");
}
