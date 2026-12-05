//! The engine's submodule commands: listing a repository's submodules
//! with how each stands, and checking them out as recorded, which asks
//! first when a submodule has moved or has changes of its own.
//!
//! The submodule is a repository in a folder beside the fixture's; git
//! is told to allow cloning from a folder through the environment the
//! engine runs it with, as a person's own settings would.

use std::fs;
use std::path::Path;

use drift_kernel::Engine;
use serde_json::{Value, json};

#[path = "support/repo.rs"]
mod support;
use support::{Fixture, ask, asked, environment, run};

const ALLOW: [&str; 2] = ["-c", "protocol.file.allow=always"];

fn git(fixture: &Fixture, dir: &Path, args: &[&str]) -> String {
    let mut all = ALLOW.to_vec();
    all.extend_from_slice(args);
    fixture.git_in(dir, &all)
}

/// An engine with the repository open, whose git may clone from a
/// folder.
fn engine(fixture: &Fixture) -> (Engine, u64) {
    engine_on(fixture, &fixture.root())
}

fn engine_on(fixture: &Fixture, folder: &Path) -> (Engine, u64) {
    let mut engine = Engine::new();
    let mut env: serde_json::Map<String, Value> = environment(&fixture.top.join("home"))
        .into_iter()
        .map(|(key, value)| (key, Value::String(value)))
        .collect();
    for (key, value) in [
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "protocol.file.allow"),
        ("GIT_CONFIG_VALUE_0", "always"),
    ] {
        env.insert(key.to_string(), json!(value));
    }
    run(&mut engine, "git.configure", json!({"env": env}));
    let opened = run(&mut engine, "workspace.open", json!({"path": folder}));
    (engine, opened["id"].as_u64().expect("an id"))
}

/// A repository of two commits at `name` beside the fixture's.
fn library(fixture: &Fixture, name: &str) {
    let lib = fixture.top.join(name);
    fs::create_dir_all(&lib).unwrap();
    fixture.git_in(&lib, &["init", "-q", "-b", "main"]);
    fs::write(lib.join("a.txt"), "one\n").unwrap();
    fixture.git_in(&lib, &["add", "-A"]);
    fixture.git_in(&lib, &["commit", "-q", "-m", "one"]);
    fs::write(lib.join("a.txt"), "two\n").unwrap();
    fixture.git_in(&lib, &["commit", "-q", "-am", "two"]);
}

/// The fixture's repository with `liba` at `deps/a` and `libb` at
/// `deps/b`, each at its second commit, committed.
fn with_two_submodules(fixture: &Fixture) {
    for (name, path) in [("liba", "deps/a"), ("libb", "deps/b")] {
        library(fixture, name);
        git(
            fixture,
            &fixture.root(),
            &["submodule", "add", "-q", &format!("../{name}"), path],
        );
    }
    fixture.commit("with libraries");
}

fn head_of(fixture: &Fixture, path: &str) -> String {
    fixture
        .git_in(&fixture.root().join(path), &["rev-parse", "HEAD"])
        .trim()
        .to_string()
}

fn states(engine: &mut Engine, workspace: u64) -> Vec<(String, String)> {
    let listed = ask(engine, "git.submodules", json!({"workspace": workspace}));
    listed["submodules"]
        .as_array()
        .expect("submodules")
        .iter()
        .map(|submodule| {
            (
                submodule["path"].as_str().unwrap().to_string(),
                submodule["state"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn pair(path: &str, state: &str) -> (String, String) {
    (path.to_string(), state.to_string())
}

#[test]
fn submodules_lists_each_with_how_it_stands() {
    let fixture = Fixture::new();
    with_two_submodules(&fixture);
    let recorded = head_of(&fixture, "deps/a");
    fixture.git_in(
        &fixture.root().join("deps/b"),
        &["checkout", "-q", "HEAD~1"],
    );
    let (mut engine, workspace) = engine(&fixture);
    let listed = ask(
        &mut engine,
        "git.submodules",
        json!({"workspace": workspace}),
    );
    let first = &listed["submodules"][0];
    assert_eq!(first["name"], "deps/a");
    assert_eq!(first["path"], "deps/a");
    assert_eq!(first["url"], "../liba");
    assert_eq!(first["recorded"], json!(recorded));
    assert_eq!(first["checked_out"], json!(recorded));
    assert_eq!(
        states(&mut engine, workspace),
        vec![pair("deps/a", "up_to_date"), pair("deps/b", "moved")]
    );
}

#[test]
fn a_repository_with_none_lists_none() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = engine(&fixture);
    let listed = ask(
        &mut engine,
        "git.submodules",
        json!({"workspace": workspace}),
    );
    assert_eq!(listed, json!({"submodules": []}));
}

#[test]
fn status_says_what_has_changed_in_a_submodule() {
    let fixture = Fixture::new();
    with_two_submodules(&fixture);
    fs::write(fixture.root().join("deps/a/new.txt"), "new\n").unwrap();
    let (mut engine, workspace) = engine(&fixture);
    let status = ask(&mut engine, "git.status", json!({"workspace": workspace}));
    let entries = status["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0]["path"], "deps/a");
    assert_eq!(
        entries[0]["submodule"],
        json!({"commit_changed": false, "modified": false, "untracked": true})
    );
}

#[test]
fn updating_initializes_and_checks_out_what_is_recorded() {
    let fixture = Fixture::new();
    with_two_submodules(&fixture);
    // A clone has them recorded and not checked out.
    let clone = fixture.top.join("clone");
    fixture.git_in(
        &fixture.top,
        &[
            "clone",
            "-q",
            fixture.root().to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    let (mut engine, workspace) = engine_on(&fixture, &clone);
    assert_eq!(
        states(&mut engine, workspace),
        vec![
            pair("deps/a", "not_initialized"),
            pair("deps/b", "not_initialized")
        ]
    );
    // Without init, nothing is cloned.
    let (done, events) = asked(
        &mut engine,
        "git.submodule_update",
        json!({"workspace": workspace}),
    );
    assert_eq!(done, Ok(json!({})));
    assert!(
        events
            .iter()
            .any(|event| event["type"] == "changed" && event["workspace"] == workspace)
    );
    assert!(!clone.join("deps/a/a.txt").exists());
    // With it, only the one asked for.
    ask(
        &mut engine,
        "git.submodule_update",
        json!({"workspace": workspace, "init": true, "paths": ["deps/a"]}),
    );
    assert_eq!(
        fs::read_to_string(clone.join("deps/a/a.txt")).unwrap(),
        "two\n"
    );
    assert_eq!(
        states(&mut engine, workspace),
        vec![
            pair("deps/a", "up_to_date"),
            pair("deps/b", "not_initialized")
        ]
    );
    ask(
        &mut engine,
        "git.submodule_update",
        json!({"workspace": workspace, "init": true}),
    );
    assert_eq!(
        states(&mut engine, workspace),
        vec![pair("deps/a", "up_to_date"), pair("deps/b", "up_to_date")]
    );
}

#[test]
fn updating_a_moved_or_changed_submodule_asks_first_saying_which() {
    let fixture = Fixture::new();
    with_two_submodules(&fixture);
    let recorded = head_of(&fixture, "deps/a");
    fixture.git_in(
        &fixture.root().join("deps/a"),
        &["checkout", "-q", "HEAD~1"],
    );
    let moved = head_of(&fixture, "deps/a");
    fs::write(fixture.root().join("deps/b/new.txt"), "mine\n").unwrap();
    let (mut engine, workspace) = engine(&fixture);

    // Asking changes nothing, and nobody is told that anything did.
    let args = json!({"workspace": workspace});
    let (answer, events) = asked(&mut engine, "git.submodule_update", args.clone());
    let answer = answer.unwrap();
    let message = answer["confirm"]["message"].as_str().unwrap_or("");
    let detail = answer["confirm"]["detail"].as_str().unwrap_or("");
    assert_eq!(message, "Update 2 submodules?", "{answer}");
    assert!(
        detail.contains("deps/a") && detail.contains("deps/b"),
        "{detail}"
    );
    assert!(detail.contains("another commit"), "{detail}");
    assert!(detail.contains("changes of its own"), "{detail}");
    assert!(events.iter().all(|event| event["type"] != "changed"));
    assert_eq!(head_of(&fixture, "deps/a"), moved);

    // One asked for by itself is asked about by itself.
    let (answer, _) = asked(
        &mut engine,
        "git.submodule_update",
        json!({"workspace": workspace, "paths": ["deps/a"]}),
    );
    assert_eq!(
        answer.unwrap()["confirm"]["message"],
        "Update the submodule deps/a?"
    );
    assert_eq!(head_of(&fixture, "deps/a"), moved);

    // Confirmed, it is done.
    let mut confirmed = args;
    confirmed["confirmed"] = json!(true);
    let done = ask(&mut engine, "git.submodule_update", confirmed);
    assert_eq!(done, json!({}));
    assert_eq!(head_of(&fixture, "deps/a"), recorded);
    assert_eq!(
        fixture.read("deps/b/new.txt"),
        "mine\n",
        "a file git does not know is left"
    );
}

#[test]
fn updating_what_is_up_to_date_does_not_ask() {
    let fixture = Fixture::new();
    with_two_submodules(&fixture);
    fixture.git_in(
        &fixture.root().join("deps/a"),
        &["checkout", "-q", "HEAD~1"],
    );
    let (mut engine, workspace) = engine(&fixture);
    let done = ask(
        &mut engine,
        "git.submodule_update",
        json!({"workspace": workspace, "paths": ["deps/b"]}),
    );
    assert_eq!(
        done,
        json!({}),
        "deps/b is as recorded; deps/a is not asked about"
    );
}

#[cfg(unix)]
#[test]
fn an_update_that_is_called_off_stops_and_its_answer_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    with_two_submodules(&fixture);
    // A git whose update of submodules never ends by itself.
    let slow = fixture.top.join("slow-git");
    fs::write(
        &slow,
        "#!/bin/sh\ncase \" $* \" in *\" submodule update \"*) exec sleep 30;; esac\nexec git \"$@\"\n",
    )
    .unwrap();
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
    let (mut engine, workspace) = engine(&fixture);
    run(&mut engine, "git.configure", json!({"program": slow}));
    let request = run(
        &mut engine,
        "git.submodule_update",
        json!({"workspace": workspace, "init": true}),
    )["request"]
        .as_u64()
        .unwrap();
    let asked = std::time::Instant::now();
    assert_eq!(
        run(&mut engine, "git.cancel", json!({"request": request})),
        json!({"cancelled": true})
    );
    let mut events: Vec<Value> = Vec::new();
    let answer = loop {
        assert!(
            asked.elapsed() < std::time::Duration::from_secs(20),
            "never answered: {events:?}"
        );
        let waited = run(&mut engine, "git.wait", json!({"timeout_ms": 100}));
        events.extend(waited["events"].as_array().unwrap().iter().cloned());
        if let Some(answer) = events
            .iter()
            .find(|event| event["type"] == "answer" && event["request"] == request)
        {
            break answer.clone();
        }
    };
    assert_eq!(
        answer["error"],
        json!({"code": "cancelled", "message": "called off"})
    );
}
