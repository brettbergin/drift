//! A look told what a language server said calls reach (`calls` of
//! `flow.start`): the shell asks the server (`lsp.call_hierarchy`,
//! `lsp.outgoing_calls`) and hands its answers to the look, which
//! takes them over names for those calls.
//!
//! These need the packs' grammars built: `make grammars`. The server
//! is the scripted one.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_drift-fake-lsp");

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

const APP: &str = "\
from flask import request


def search():
    q = request.args.get('q')
    run(q)
";

/// Three functions named `run`: two reach a sink, one does not.
const RUNS: [(&str, &str); 3] = [
    ("a.py", "def run(q):\n    return q\n"),
    ("b.py", "def run(q):\n    cursor.execute(q)\n"),
    ("c.py", "def run(q):\n    cursor.execute(q)\n"),
];

/// A folder of the app and the three runs, the repository's Python
/// pack with the scripted server as its server, and the server's
/// script. Gone when this is dropped.
struct Project {
    top: PathBuf,
}

impl Project {
    fn new(script: &Value) -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-flow-calls-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("proj")).unwrap();
        let top = drift_buffer::file::real_path(&made).unwrap();
        for (path, text) in [("app.py", APP)].into_iter().chain(RUNS) {
            fs::write(top.join("proj").join(path), text).unwrap();
        }
        // The Python pack, served by the scripted server.
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let (from, to) = (repo.join("packs/python"), top.join("packs/python"));
        copy(&from, &to);
        let language = fs::read_to_string(from.join("language.toml")).unwrap();
        // Its servers, the last thing before its grammar, are the
        // scripted one.
        let (servers, grammar) = (
            language.find("[[lsp.servers]]").unwrap(),
            language.find("[grammar]").unwrap(),
        );
        let mut served = language[..servers].to_string();
        let mut script = script.clone();
        script["log"] = json!(top.join("log.jsonl"));
        fs::write(top.join("script.json"), script.to_string()).unwrap();
        served.push_str(&format!(
            "[[lsp.servers]]\nname = \"fake\"\ncommand = [{:?}, {:?}]\ninstall = \"none\"\n\n{}",
            FAKE,
            top.join("script.json").to_string_lossy(),
            &language[grammar..]
        ));
        fs::write(to.join("language.toml"), served).unwrap();
        Self { top }
    }

    fn path(&self, file: &str) -> String {
        self.top
            .join("proj")
            .join(file.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
    }

    fn engine(&self) -> (Engine, u64) {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": self.top.join("packs"), "grammars": repo.join("build/grammars")}),
        );
        let opened = run(
            &mut engine,
            "workspace.open",
            json!({"path": self.top.join("proj")}),
        );
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        (engine, id)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy(&path, &to.join(entry.file_name()));
        } else {
            fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

fn range(line: u64, column: u64, end_line: u64, end_column: u64) -> Value {
    json!({
        "start": {"line": line, "character": column},
        "end": {"line": end_line, "character": end_column},
    })
}

/// Looks through the folder with `more` and gives what was found.
fn looked(engine: &mut Engine, workspace: u64, more: Value) -> Value {
    let mut args = json!({"workspace": workspace});
    for (key, value) in more.as_object().into_iter().flatten() {
        args[key] = value.clone();
    }
    let flow = run(engine, "flow.start", args)["flow"]
        .as_u64()
        .expect("a number");
    run(engine, "flow.wait", json!({"flow": flow}));
    run(engine, "flow.poll", json!({"flow": flow}))
}

/// The file of each path's sink.
fn sinks(found: &Value) -> Vec<String> {
    found["paths"]
        .as_array()
        .unwrap_or_else(|| panic!("paths: {found}"))
        .iter()
        .map(|path| path["sink"]["file"].as_str().unwrap().to_string())
        .collect()
}

/// A server that says the call of `run` in the app is to `c.py`'s.
fn server() -> Project {
    let run_in_c = json!({
        "name": "run", "kind": 12, "uri": "$root/c.py",
        "range": range(0, 0, 1, 21), "selectionRange": range(0, 4, 0, 7),
    });
    Project::new(&json!({
        "capabilities": {"callHierarchyProvider": true},
        "replies": {"textDocument/prepareCallHierarchy": {"result": [run_in_c]}},
    }))
}

#[test]
fn what_a_server_says_a_call_reaches_is_taken_over_its_name() {
    let project = server();
    let (mut engine, workspace) = project.engine();
    let by_name = looked(&mut engine, workspace, json!({}));
    assert_eq!(sinks(&by_name), ["b.py", "c.py"]);

    // The shell asks the server about the call, where its name is.
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("app.py")}),
    );
    let view = info["view"].as_u64().unwrap();
    run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    let asked = run(
        &mut engine,
        "lsp.call_hierarchy",
        json!({"view": view, "line": 5, "column": 4}),
    );
    let request = asked["request"].as_u64().expect("a request");
    let waited = run(
        &mut engine,
        "lsp.wait",
        json!({"request": request, "timeout_ms": 2000}),
    );
    let answer = waited["events"]
        .as_array()
        .and_then(|events| events.iter().find(|event| event["request"] == request))
        .cloned()
        .unwrap_or_else(|| panic!("no answer: {waited}"));
    let item = answer["result"]["items"][0].clone();
    assert_eq!(item["path"], project.path("c.py"));

    // And hands the look what it said, the item as it came.
    let found = looked(
        &mut engine,
        workspace,
        json!({"calls": [{"path": project.path("app.py"), "line": 5, "column": 4, "to": item}]}),
    );
    assert_eq!(found["problems"], json!([]));
    assert_eq!(sinks(&found), ["c.py"]);
    let hop = &found["paths"][0]["hops"][0];
    assert_eq!(hop["resolved"], json!({"how": "server", "candidates": 1}));
    let trust = found["paths"][0]["confidence"].as_f64().unwrap();
    assert!((trust - 0.95).abs() < 0.001, "{trust}");
}

#[test]
fn a_call_a_server_says_reaches_nothing_here_is_not_followed() {
    let project = server();
    let (mut engine, workspace) = project.engine();
    // Paths may be from the folder's root, too.
    let nowhere = looked(
        &mut engine,
        workspace,
        json!({"calls": [{"path": "app.py", "line": 5, "column": 4, "to": null}]}),
    );
    assert_eq!(sinks(&nowhere), Vec::<String>::new());
    let library = looked(
        &mut engine,
        workspace,
        json!({"calls": [{"path": "app.py", "line": 5, "column": 4,
            "to": {"path": "/usr/lib/python3/run.py", "line": 0, "column": 4}}]}),
    );
    assert_eq!(sinks(&library), Vec::<String>::new());
    // An answer about some other place changes nothing.
    let elsewhere = looked(
        &mut engine,
        workspace,
        json!({"calls": [{"path": "app.py", "line": 0, "column": 0, "to": null}]}),
    );
    assert_eq!(sinks(&elsewhere), ["b.py", "c.py"]);
}

/// Looks with `more` and asks how it is getting on until it is done:
/// a look whose calls are put to the servers is not done at once.
fn looked_until_done(engine: &mut Engine, workspace: u64, more: Value) -> Value {
    let mut args = json!({"workspace": workspace});
    for (key, value) in more.as_object().into_iter().flatten() {
        args[key] = value.clone();
    }
    let flow = run(engine, "flow.start", args)["flow"]
        .as_u64()
        .expect("a number");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let polled = run(engine, "flow.poll", json!({"flow": flow}));
        if polled["done"] == true {
            return polled;
        }
        assert!(std::time::Instant::now() < until, "not done: {polled}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A server whose answer to where a name is defined is `to`.
fn defining(to: &Value) -> Project {
    Project::new(&json!({
        "capabilities": {"definitionProvider": true},
        "replies": {"textDocument/definition": {"result": to}},
    }))
}

#[test]
fn a_look_puts_its_calls_to_the_servers_and_goes_by_what_they_say() {
    let project = defining(&json!([{"uri": "$root/c.py", "range": range(0, 4, 0, 7)}]));
    let (mut engine, workspace) = project.engine();
    let found = looked_until_done(&mut engine, workspace, json!({"servers": true}));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(sinks(&found), ["c.py"]);
    assert_eq!(
        found["servers"],
        json!({"asking": false, "asked": 1, "answered": 1})
    );
    let hop = &found["paths"][0]["hops"][0];
    assert_eq!(hop["resolved"], json!({"how": "server", "candidates": 1}));
}

#[test]
fn a_folder_that_says_so_has_its_calls_put_to_the_servers() {
    let project =
        defining(&json!({"uri": "file:///C:/usr/lib/python3/run.py", "range": range(0, 4, 0, 7)}));
    fs::create_dir_all(project.top.join("proj/.drift")).unwrap();
    fs::write(
        project.top.join("proj/.drift/flow.toml"),
        "[look]\nservers = true\n",
    )
    .unwrap();
    let (mut engine, workspace) = project.engine();
    // The call is a library's, by what the server says: not followed.
    let found = looked_until_done(&mut engine, workspace, json!({}));
    assert_eq!(sinks(&found), Vec::<String>::new());
    assert_eq!(found["servers"]["answered"], 1);
    // Told not to, a look goes by names.
    let by_name = looked_until_done(&mut engine, workspace, json!({"servers": false}));
    assert_eq!(sinks(&by_name), ["b.py", "c.py"]);
    assert_eq!(by_name["servers"], Value::Null);
}

#[test]
fn a_server_with_no_answer_leaves_the_look_by_names() {
    let project = defining(&json!(null));
    let (mut engine, workspace) = project.engine();
    let found = looked_until_done(&mut engine, workspace, json!({"servers": true}));
    assert_eq!(sinks(&found), ["b.py", "c.py"]);
    assert_eq!(
        found["servers"],
        json!({"asking": false, "asked": 1, "answered": 0})
    );
}
