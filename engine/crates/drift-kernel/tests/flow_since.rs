//! Flow against a change: a look can be told a commit to compare the
//! folder with (`since`), and then says of each path whether a step of
//! it is on a line written since, and whether the path was there
//! before.
//!
//! Each test makes a repository of its own, with none of this machine's
//! git settings. These need the packs' grammars built: `make grammars`.

use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

#[path = "support/repo.rs"]
mod support;
use support::{Fixture, run};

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
const PING: &str = "\
from flask import request


def ping():
    return eval(request.args['x'])
";

/// A repository with the app committed on `main`.
fn app() -> Fixture {
    let fixture = Fixture::folder();
    fixture.git(&["init", "-q", "-b", "main"]);
    fixture.write("app.py", APP);
    fixture.write("store/db.py", DB);
    fixture.commit("first");
    fixture
}

fn open(fixture: &Fixture, folder: &std::path::Path) -> (Engine, u64) {
    let (mut engine, workspace) = fixture.engine_on(folder);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    run(
        &mut engine,
        "workspace.wait",
        json!({"workspace": workspace}),
    );
    (engine, workspace)
}

fn looked(engine: &mut Engine, workspace: u64, since: Option<&str>) -> Value {
    let mut args = json!({"workspace": workspace});
    if let Some(since) = since {
        args["since"] = json!(since);
    }
    let flow = run(engine, "flow.start", args)["flow"].as_u64().unwrap();
    run(engine, "flow.wait", json!({"flow": flow}));
    run(engine, "flow.poll", json!({"flow": flow}))
}

/// Each path as (its sink's rule, touched, new).
fn said(found: &Value) -> Vec<(String, Value, Value)> {
    let mut said: Vec<_> = found["paths"]
        .as_array()
        .expect("paths")
        .iter()
        .map(|path| {
            (
                path["sink"]["rule"].as_str().unwrap().to_string(),
                path["changed"]["touched"].clone(),
                path["changed"]["new"].clone(),
            )
        })
        .collect();
    said.sort_by(|a, b| a.0.cmp(&b.0));
    said
}

#[test]
fn a_look_not_compared_says_nothing_of_change() {
    let fixture = app();
    let (mut engine, workspace) = open(&fixture, &fixture.root());
    let found = looked(&mut engine, workspace, None);
    assert_eq!(found["paths"].as_array().unwrap().len(), 1);
    assert_eq!(found["paths"][0]["changed"], Value::Null);
    assert_eq!(found["since"], Value::Null);
}

#[test]
fn compared_with_the_last_commit_a_path_is_touched_by_what_is_not_committed_and_new_if_it_was_not_there()
 {
    let fixture = app();
    let (mut engine, workspace) = open(&fixture, &fixture.root());
    // Nothing has changed: nothing is touched, nothing is new.
    let found = looked(&mut engine, workspace, Some("HEAD"));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        said(&found),
        vec![("SQL execution".into(), json!(false), json!(false))]
    );
    assert_eq!(found["since"]["name"], "HEAD");
    assert_eq!(found["since"]["commit"], fixture.head());

    // The sink's line is written again, and a file nobody has added
    // brings a path of its own.
    fixture.write("store/db.py", &DB.replace("execute(q)", "execute(q, [])"));
    fixture.write("ping.py", PING);
    // (A folder opened now lists the new file at once.)
    let (mut engine, workspace) = open(&fixture, &fixture.root());
    let found = looked(&mut engine, workspace, Some("HEAD"));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        said(&found),
        vec![
            ("Code evaluation".into(), json!(true), json!(true)),
            ("SQL execution".into(), json!(true), json!(false)),
        ]
    );
    // Asked again, the commit is not looked through again, and the
    // answer is the same.
    let again = looked(&mut engine, workspace, Some("HEAD"));
    assert_eq!(said(&again), said(&found));
}

#[test]
fn compared_with_a_branch_what_was_committed_since_leaving_it_counts() {
    let fixture = app();
    fixture.git(&["switch", "-q", "-c", "work"]);
    fixture.write("ping.py", PING);
    fixture.commit("ping");
    let (mut engine, workspace) = open(&fixture, &fixture.root());
    // Against the last commit nothing is changed.
    let found = looked(&mut engine, workspace, Some("HEAD"));
    assert!(
        said(&found)
            .iter()
            .all(|(_, touched, new)| touched == false && new == false),
        "{found}"
    );
    // Against main, ping is new and written since.
    let found = looked(&mut engine, workspace, Some("main"));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        said(&found),
        vec![
            ("Code evaluation".into(), json!(true), json!(true)),
            ("SQL execution".into(), json!(false), json!(false)),
        ]
    );
    assert_ne!(found["since"]["commit"], fixture.head());
}

#[test]
fn a_folder_inside_a_repository_is_compared_by_its_own_paths() {
    let fixture = Fixture::folder();
    fixture.git(&["init", "-q", "-b", "main"]);
    fixture.write("services/web/app.py", APP);
    fixture.write("services/web/store/db.py", DB);
    fixture.write("elsewhere/ping.py", PING);
    fixture.commit("first");
    fixture.write(
        "services/web/store/db.py",
        &DB.replace("execute(q)", "execute(q, [])"),
    );
    fixture.write("services/web/ping.py", PING);
    let (mut engine, workspace) = open(&fixture, &fixture.root().join("services/web"));
    let found = looked(&mut engine, workspace, Some("HEAD"));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        said(&found),
        vec![
            ("Code evaluation".into(), json!(true), json!(true)),
            ("SQL execution".into(), json!(true), json!(false)),
        ],
        "the ping elsewhere in the repository is not this folder's"
    );
}

#[test]
fn what_cannot_be_compared_is_said_and_the_paths_are_still_found() {
    // A name git does not know.
    let fixture = app();
    let (mut engine, workspace) = open(&fixture, &fixture.root());
    let found = looked(&mut engine, workspace, Some("no-such-branch"));
    assert_eq!(found["paths"].as_array().unwrap().len(), 1);
    assert_eq!(found["paths"][0]["changed"], Value::Null);
    assert_eq!(found["since"], Value::Null);
    let problems = found["problems"].as_array().unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.as_str().unwrap().contains("no-such-branch")),
        "{problems:?}"
    );

    // A folder in no repository.
    let plain = Fixture::folder();
    plain.write("app.py", APP);
    plain.write("store/db.py", DB);
    let (mut engine, workspace) = open(&plain, &plain.root());
    let found = looked(&mut engine, workspace, Some("HEAD"));
    assert_eq!(found["paths"].as_array().unwrap().len(), 1);
    assert_eq!(found["paths"][0]["changed"], Value::Null);
    assert_eq!(found["problems"].as_array().unwrap().len(), 1, "{found}");
}
