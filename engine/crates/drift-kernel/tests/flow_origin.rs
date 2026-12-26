//! Where a path came in: `flow.origin` looks back along the first
//! parents of what is checked out for the commit that brought one of a
//! look's paths in, and `git.history` gives each version of a
//! function.
//!
//! Each test makes a repository of its own, with none of this machine's
//! git settings. These need the packs' grammars built: `make grammars`.

use std::path::{Path, PathBuf};

use drift_kernel::Engine;
use serde_json::{Value, json};

#[path = "support/repo.rs"]
mod support;
use support::{Fixture, ask, run};

const SAFE: &str = "\
from flask import request

import db


def search():
    q = request.args.get('q')
    return q
";
const RISKY: &str = "\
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

/// A repository with no commit yet.
fn repository() -> Fixture {
    let fixture = Fixture::folder();
    fixture.git(&["init", "-q", "-b", "main"]);
    fixture
}

fn open(fixture: &Fixture) -> (Engine, u64) {
    open_at(fixture, &fixture.root())
}

fn open_at(fixture: &Fixture, folder: &Path) -> (Engine, u64) {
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

/// A look's one path: the look and the path's fingerprint.
fn one_path(engine: &mut Engine, workspace: u64) -> (u64, String) {
    let flow = run(engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .unwrap();
    run(engine, "flow.wait", json!({"flow": flow}));
    let found = run(engine, "flow.poll", json!({"flow": flow}));
    let paths = found["paths"].as_array().expect("paths");
    assert_eq!(paths.len(), 1, "{found}");
    (flow, paths[0]["fingerprint"].as_str().unwrap().to_string())
}

/// Where the path came in, once that is known.
fn origin(engine: &mut Engine, flow: u64, fingerprint: &str) -> Value {
    let origin = run(
        engine,
        "flow.origin",
        json!({"flow": flow, "fingerprint": fingerprint}),
    )["origin"]
        .as_u64()
        .unwrap();
    run(engine, "flow.origin_wait", json!({"origin": origin}));
    run(engine, "flow.origin_poll", json!({"origin": origin}))
}

#[test]
fn a_path_came_in_with_the_commit_before_which_it_was_not_there() {
    let fixture = repository();
    fixture.write("app.py", SAFE);
    fixture.write("store/db.py", DB);
    fixture.commit("first");
    fixture.write("README", "one\n");
    fixture.commit("a readme");
    fixture.write("app.py", RISKY);
    let risky = fixture.commit("search the store");
    for (number, text) in ["two\n", "three\n", "four\n"].iter().enumerate() {
        fixture.write("README", text);
        fixture.commit(&format!("readme {number}"));
    }
    // The source's file is renamed since: the path is the same shape,
    // and did not come in with the rename.
    fixture.git(&["mv", "app.py", "web.py"]);
    fixture.commit("rename the app");

    let (mut engine, workspace) = open(&fixture);
    let (flow, fingerprint) = one_path(&mut engine, workspace);
    let found = origin(&mut engine, flow, &fingerprint);
    assert_eq!(found["done"], true, "{found}");
    assert_eq!(found["problems"], json!([]));
    assert_eq!(found["commit"]["id"], risky.as_str(), "{found}");
    assert_eq!(found["commit"]["author"], "Ada");
    assert_eq!(found["commit"]["subject"], "search the store");
    assert_eq!(found["uncommitted"], false);
    assert_eq!(found["first"], false);
    assert_eq!(found["searched"], 7);
    let checked = found["checked"].as_u64().unwrap();
    assert!(checked < 7, "halving looks at fewer than all: {checked}");
}

#[test]
fn a_path_in_a_folder_inside_a_repository_came_in_with_its_own_commit() {
    let fixture = repository();
    fixture.write("services/web/app.py", SAFE);
    fixture.write("services/web/store/db.py", DB);
    // The same path in another folder from the start: not this one's.
    fixture.write("services/old/app.py", RISKY);
    fixture.write("services/old/store/db.py", DB);
    fixture.commit("first");
    fixture.write("services/web/app.py", RISKY);
    let risky = fixture.commit("search the store");
    fixture.write("README", "one\n");
    fixture.commit("a readme");

    let (mut engine, workspace) = open_at(&fixture, &fixture.root().join("services/web"));
    let (flow, fingerprint) = one_path(&mut engine, workspace);
    let found = origin(&mut engine, flow, &fingerprint);
    assert_eq!(found["problems"], json!([]));
    assert_eq!(found["uncommitted"], false, "{found}");
    assert_eq!(found["commit"]["id"], risky.as_str(), "{found}");
}

#[test]
fn a_path_that_is_in_no_commit_came_in_with_what_is_not_committed() {
    let fixture = repository();
    fixture.write("app.py", SAFE);
    fixture.write("store/db.py", DB);
    fixture.commit("first");
    fixture.write("app.py", RISKY);
    let (mut engine, workspace) = open(&fixture);
    let (flow, fingerprint) = one_path(&mut engine, workspace);
    let found = origin(&mut engine, flow, &fingerprint);
    assert_eq!(found["done"], true);
    assert_eq!(found["uncommitted"], true, "{found}");
    assert_eq!(found["commit"], Value::Null);
}

#[test]
fn a_path_there_from_the_first_commit_came_in_with_it() {
    let fixture = repository();
    fixture.write("app.py", RISKY);
    fixture.write("store/db.py", DB);
    let first = fixture.commit("first");
    fixture.write("README", "one\n");
    fixture.commit("a readme");
    let (mut engine, workspace) = open(&fixture);
    let (flow, fingerprint) = one_path(&mut engine, workspace);
    let found = origin(&mut engine, flow, &fingerprint);
    assert_eq!(found["commit"]["id"], first.as_str(), "{found}");
    assert_eq!(found["first"], true, "{found}");
}

#[test]
fn a_path_the_look_did_not_find_is_refused() {
    let fixture = repository();
    fixture.write("app.py", RISKY);
    fixture.write("store/db.py", DB);
    fixture.commit("first");
    let (mut engine, workspace) = open(&fixture);
    let (flow, _) = one_path(&mut engine, workspace);
    let refused = engine
        .run(
            "flow.origin",
            json!({"flow": flow, "fingerprint": "00000000deadbeef"}),
        )
        .unwrap_err();
    assert_eq!(refused.code, "no_such_path", "{refused:?}");
}

// A function's history.

#[test]
fn a_functions_history_is_its_versions_newest_first() {
    let fixture = repository();
    fixture.write("app.py", SAFE);
    fixture.write("store/db.py", DB);
    fixture.commit("first");
    fixture.write("app.py", RISKY);
    fixture.commit("search the store");
    let (mut engine, workspace) = open(&fixture);
    let answer = ask(
        &mut engine,
        "git.history",
        json!({"workspace": workspace, "path": "app.py", "start": 5, "end": 7, "name": "search"}),
    );
    let versions = answer["versions"].as_array().expect("versions");
    let subjects: Vec<&str> = versions
        .iter()
        .map(|version| version["commit"]["subject"].as_str().unwrap())
        .collect();
    assert_eq!(subjects, vec!["search the store", "first"], "{answer}");
    assert_eq!(
        versions[0]["lines"][2]["text"],
        "    return db.run_query(q)"
    );
    assert_eq!(versions[0]["lines"][2]["came"], true);
    assert_eq!(versions[1]["born"], true);
}

#[test]
fn origin_replays_a_function_question_in_both_directions() {
    for (what, file, line) in [("goes", "app.py", 6), ("reaches", "store/db.py", 0)] {
        let fixture = repository();
        fixture.write("app.py", SAFE);
        fixture.write("store/db.py", DB);
        fixture.commit("initial");
        fixture.write("app.py", RISKY);
        let changed = fixture.commit("connect the database");
        fixture.write("unrelated.txt", "working changes");
        let (mut engine, workspace) = open(&fixture);
        let flow = run(
            &mut engine,
            "flow.start",
            json!({"workspace":workspace,"ask":{"what":what,"file":file,"line":line,"column":5}}),
        )["flow"]
            .as_u64()
            .unwrap();
        run(&mut engine, "flow.wait", json!({"flow":flow}));
        let result = run(&mut engine, "flow.poll", json!({"flow":flow}));
        let fingerprint = result["paths"][0]["fingerprint"].as_str().expect("path");
        let answer = origin(&mut engine, flow, fingerprint);
        assert_eq!(answer["uncommitted"], false, "{what} {answer}");
        assert_eq!(answer["commit"]["id"], changed.as_str());
    }
}

#[test]
fn origin_replays_a_stale_result_without_blaming_an_unrelated_change() {
    let fixture = repository();
    fixture.write("app.py", SAFE);
    fixture.write("store/db.py", DB);
    fixture.commit("initial");
    fixture.write("app.py", RISKY);
    let (mut engine, workspace) = open(&fixture);
    let (flow, fingerprint) = one_path(&mut engine, workspace);
    fixture.write("app.py", SAFE);
    fixture.write("unrelated.txt", "new local file");
    let result = origin(&mut engine, flow, &fingerprint);
    assert_eq!(result["uncommitted"], false);
    assert!(result["commit"].is_null());
    assert!(result["problems"][0].as_str().unwrap().contains("HEAD"));
}
