//! Flow asks a language server who calls whom before it goes by
//! imports and names: where a server that is running for the folder
//! says it knows call hierarchies, each function that makes calls is
//! asked about, and a call the server places is to where the server
//! says. What it does not place, cannot say, or is too long saying is
//! matched as it would have been with no server.
//!
//! The server is the scripted one (`drift_lsp::fake`), named by a
//! copy of the Python pack made for the test. These need the packs'
//! grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use drift_kernel::Engine;
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_drift-fake-lsp");

/// How long anything here is waited for. The machine may be busy:
/// this is the most, and nothing waits longer than it has to.
const PATIENCE: Duration = Duration::from_secs(30);

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// `handler.go(q)` could be either `go`: names say "one of 2".
const APP: &str = "\
def search():
    q = request.args.get('q')
    return handler.go(q)
";
const FAST: &str = "def go(q):\n    cursor.execute(q)\n";
const SLOW: &str = "def go(q):\n    eval(q)\n";

/// A folder holding a project, a copy of the Python pack that names
/// the scripted server as Python's, and the server's script and log.
/// Gone when this is dropped.
struct Project {
    top: PathBuf,
}

impl Project {
    /// The three files above, served as `script` says.
    fn new(script: Value) -> Self {
        Self::of(
            script,
            &[("app.py", APP), ("fast.py", FAST), ("slow.py", SLOW)],
        )
    }

    fn of(mut script: Value, files: &[(&str, &str)]) -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-flow-lsp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("proj")).unwrap();
        let top = fs::canonicalize(&made).unwrap();
        for (path, text) in files {
            let whole = top.join("proj").join(path);
            fs::create_dir_all(whole.parent().unwrap()).unwrap();
            fs::write(whole, text).unwrap();
        }
        script["log"] = json!(top.join("log.jsonl"));
        fs::write(top.join("script.json"), script.to_string()).unwrap();

        // The Python pack as it is, but for whose server it names.
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let real = repository.join("packs/python");
        let pack = top.join("packs/python");
        fs::create_dir_all(pack.join("queries")).unwrap();
        for entry in fs::read_dir(real.join("queries")).unwrap().flatten() {
            fs::copy(entry.path(), pack.join("queries").join(entry.file_name())).unwrap();
        }
        fs::copy(real.join("flow.toml"), pack.join("flow.toml")).unwrap();
        let language = fs::read_to_string(real.join("language.toml")).unwrap();
        let (before, rest) = language
            .split_once("[[lsp.servers]]")
            .expect("the pack names servers");
        let after = &rest[rest.find("[grammar]").expect("the pack has a grammar")..];
        let server = format!(
            "[[lsp.servers]]\nname = \"fake\"\ncommand = [{:?}, {:?}]\ninstall = \"nothing to install\"\n\n",
            FAKE,
            top.join("script.json").to_string_lossy()
        );
        fs::write(
            pack.join("language.toml"),
            format!("{before}{server}{after}"),
        )
        .unwrap();
        Self { top }
    }

    fn path(&self, file: &str) -> String {
        self.top
            .join("proj")
            .join(file)
            .to_string_lossy()
            .into_owned()
    }

    fn uri(&self, file: &str) -> String {
        format!("file://{}", self.path(file))
    }

    /// An engine that knows the pack, with the project's folder open.
    fn engine(&self) -> (Engine, u64) {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": self.top.join("packs"), "grammars": repository.join("build/grammars")}),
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

    /// Opens `file`, shows it to the server, and waits for the server
    /// to be running.
    fn open(&self, engine: &mut Engine, file: &str) -> u64 {
        let info = run(engine, "doc.open", json!({"path": self.path(file)}));
        let doc = info["id"].as_u64().unwrap();
        let attached = run(engine, "lsp.open", json!({"doc": doc}));
        assert_eq!(attached["server"]["name"], "fake", "{attached}");
        let deadline = Instant::now() + PATIENCE;
        loop {
            let status = run(engine, "lsp.status", json!({}));
            if status["servers"][0]["state"] == "running" {
                return doc;
            }
            assert!(Instant::now() < deadline, "the server never ran: {status}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the server has been sent so far.
    fn log(&self) -> Vec<Value> {
        fs::read_to_string(self.top.join("log.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// The messages of one kind the server has been sent, once there
    /// are `count` of them.
    fn sent_of(&self, method: &str, count: usize) -> Vec<Value> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let found: Vec<Value> = self
                .log()
                .into_iter()
                .filter(|message| message["method"] == method)
                .collect();
            if found.len() >= count || Instant::now() >= deadline {
                return found;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

fn range(line: u64, column: u64, end_line: u64, end_column: u64) -> Value {
    json!({
        "start": {"line": line, "character": column},
        "end": {"line": end_line, "character": end_column},
    })
}

/// A function as a server hands one over: called `name`, in the file
/// at `uri`, its name where `selection` says.
fn item(name: &str, uri: &str, selection: Value) -> Value {
    json!({
        "name": name, "kind": 12, "uri": uri,
        "range": selection, "selectionRange": selection, "data": name,
    })
}

/// A server that knows `search` in `app.py` and no other function,
/// and says of it what `calls` says.
fn knowing(calls: Value) -> Value {
    json!({
        "capabilities": {"callHierarchyProvider": true},
        "replies": {
            // The functions are asked about in the order of their
            // files: `search`, then each `go`.
            "textDocument/prepareCallHierarchy": [
                {"result": [item("search", "$uri", range(0, 4, 0, 10))]},
                {"result": null},
            ],
            "callHierarchy/outgoingCalls": {"result": calls},
        },
    })
}

/// Looks through the folder, waits, and gives what was found.
fn looked(engine: &mut Engine, workspace: u64) -> Value {
    let flow = run(engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    run(engine, "flow.wait", json!({"flow": flow}));
    let found = run(engine, "flow.poll", json!({"flow": flow}));
    assert_eq!(found["done"], true, "{found}");
    found
}

/// Each path found: where it ends, and how each of its hops was
/// worked out.
fn told(found: &Value) -> Vec<String> {
    found["paths"]
        .as_array()
        .unwrap_or_else(|| panic!("paths: {found}"))
        .iter()
        .map(|path| {
            let hops: Vec<String> = path["hops"]
                .as_array()
                .unwrap()
                .iter()
                .map(|hop| {
                    format!(
                        "{} in {} by {}",
                        hop["to"].as_str().unwrap_or("-"),
                        hop["to_file"].as_str().unwrap(),
                        hop["resolved"]
                    )
                })
                .collect();
            format!(
                "{} -> {}:{}",
                hops.join(", "),
                path["sink"]["file"].as_str().unwrap(),
                path["sink"]["at"]["line"]
            )
        })
        .collect()
}

const BY_NAME: [&str; 2] = [
    "go in fast.py by {\"how\":\"name\",\"candidates\":2,\"same_file\":false} -> fast.py:1",
    "go in slow.py by {\"how\":\"name\",\"candidates\":2,\"same_file\":false} -> slow.py:1",
];

#[test]
fn a_server_that_knows_who_calls_whom_is_asked_before_names_are_gone_by() {
    // The server says `handler.go(q)` is a call to the `go` of
    // slow.py: marked where the name called is, as servers mark it.
    let project = Project::new(knowing(json!([{
        "to": item("go", "$root/slow.py", range(0, 4, 0, 6)),
        "fromRanges": [range(2, 19, 2, 21)],
    }])));
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "app.py");
    let found = looked(&mut engine, workspace);
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        told(&found),
        ["go in slow.py by {\"how\":\"server\"} -> slow.py:1"],
        "one path, to the one the server said: {found}"
    );
    let hop = &found["paths"][0]["hops"][0];
    assert_eq!(hop["kind"], "calls");
    assert_eq!(hop["at"]["line"], 2);
    let trust = hop["confidence"].as_f64().expect("a number");
    assert!((trust - 0.95).abs() < 0.001, "{trust}");
    assert_eq!(found["asked"], 3, "each function that makes a call");

    // It was asked about each function where its name is, and then,
    // of the one it knew, what that one calls: handed back to it
    // whole, with what it kept in it.
    let prepared = project.sent_of("textDocument/prepareCallHierarchy", 3);
    let about: Vec<(String, Value)> = prepared
        .iter()
        .map(|message| {
            let params = &message["params"];
            (
                params["textDocument"]["uri"].as_str().unwrap().to_string(),
                params["position"].clone(),
            )
        })
        .collect();
    assert_eq!(
        about,
        [
            (project.uri("app.py"), json!({"line": 0, "character": 4})),
            (project.uri("fast.py"), json!({"line": 0, "character": 4})),
            (project.uri("slow.py"), json!({"line": 0, "character": 4})),
        ]
    );
    let outgoing = project.sent_of("callHierarchy/outgoingCalls", 1);
    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0]["params"]["item"]["data"], "search");

    // A file the editor has not open is shown to the server for the
    // asking, as it is on disk, and taken away again after; the one
    // that is open is left as it is.
    let opened: Vec<Value> = project.sent_of("textDocument/didOpen", 3);
    let shown: Vec<(&str, &str, &str)> = opened
        .iter()
        .map(|message| {
            let document = &message["params"]["textDocument"];
            (
                document["uri"].as_str().unwrap(),
                document["languageId"].as_str().unwrap(),
                document["text"].as_str().unwrap(),
            )
        })
        .collect();
    let (app, fast, slow) = (
        project.uri("app.py"),
        project.uri("fast.py"),
        project.uri("slow.py"),
    );
    assert_eq!(
        shown,
        [
            (app.as_str(), "python", APP),
            (fast.as_str(), "python", FAST),
            (slow.as_str(), "python", SLOW),
        ]
    );
    let closed: Vec<String> = project
        .sent_of("textDocument/didClose", 2)
        .iter()
        .map(|message| {
            message["params"]["textDocument"]["uri"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(closed, [fast, slow]);
}

#[test]
fn a_call_the_server_places_where_no_name_would_is_followed() {
    // Nothing is called `dispatch`: by name this goes nowhere.
    let app = APP.replace("handler.go(q)", "handler.dispatch(q)");
    let project = Project::of(
        knowing(json!([{
            "to": item("go", "$root/slow.py", range(0, 4, 0, 6)),
            "fromRanges": [range(2, 19, 2, 27)],
        }])),
        &[("app.py", &app), ("fast.py", FAST), ("slow.py", SLOW)],
    );
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "app.py");
    assert_eq!(
        told(&looked(&mut engine, workspace)),
        ["go in slow.py by {\"how\":\"server\"} -> slow.py:1"]
    );
}

#[test]
fn a_call_the_server_places_outside_what_was_read_is_not_followed() {
    // The server knows better than the name: `go` here is a library's.
    let project = Project::new(knowing(json!([{
        "to": item("go", "file:///usr/lib/python3/handler.py", range(10, 4, 10, 6)),
        "fromRanges": [range(2, 19, 2, 21)],
    }])));
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "app.py");
    let found = looked(&mut engine, workspace);
    assert_eq!(told(&found), Vec::<String>::new(), "{found}");
}

#[test]
fn a_call_the_server_does_not_place_is_matched_as_it_was() {
    // It knows the function and lists none of its calls, then lists
    // one that is not this one: either way this call is by name.
    for calls in [
        json!([]),
        json!(null),
        json!([{
            "to": item("get", "$root/slow.py", range(0, 4, 0, 6)),
            "fromRanges": [range(1, 21, 1, 24)],
        }]),
    ] {
        let project = Project::new(knowing(calls.clone()));
        let (mut engine, workspace) = project.engine();
        project.open(&mut engine, "app.py");
        let found = looked(&mut engine, workspace);
        if calls.as_array().is_some_and(|calls| !calls.is_empty()) {
            // The call it did place, `request.args.get`, is followed
            // to where it said, which has a sink of its own.
            assert_eq!(
                told(&found),
                [
                    "go in slow.py by {\"how\":\"server\"} -> slow.py:1",
                    BY_NAME[0],
                    BY_NAME[1],
                ],
                "{calls}"
            );
        } else {
            assert_eq!(told(&found), BY_NAME, "{calls}");
        }
        assert_eq!(found["asked"], 3);
    }
}

#[test]
fn a_server_that_cannot_say_or_refuses_leaves_every_hop_as_it_was() {
    // It does not say it knows call hierarchies: it is not asked.
    let project = Project::new(json!({"capabilities": {"hoverProvider": true}}));
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "app.py");
    let found = looked(&mut engine, workspace);
    assert_eq!(told(&found), BY_NAME);
    assert_eq!(found["asked"], 0);
    assert!(
        project
            .log()
            .iter()
            .all(|message| message["method"] != "textDocument/prepareCallHierarchy"),
        "it was not asked"
    );

    // It says it does, and refuses each time it is asked.
    let project = Project::new(json!({
        "capabilities": {"callHierarchyProvider": true},
        "replies": {
            "textDocument/prepareCallHierarchy": {"error": {"code": -32603, "message": "no"}},
        },
    }));
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "app.py");
    let found = looked(&mut engine, workspace);
    assert_eq!(told(&found), BY_NAME);
    assert_eq!(found["problems"], json!([]));

    // And with no server at all, nothing is different.
    let (mut engine, workspace) = project.engine();
    let found = looked(&mut engine, workspace);
    assert_eq!(told(&found), BY_NAME);
    assert_eq!(found["asked"], 0);
}

#[test]
fn a_server_that_does_not_answer_is_given_up_on_and_nothing_waits_on_it() {
    let project = Project::new(json!({
        "capabilities": {"callHierarchyProvider": true},
        "replies": {"textDocument/prepareCallHierarchy": {"silent": true}},
    }));
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "app.py");
    // A server is given this long, and no longer.
    let given = Duration::from_secs(3);
    run(
        &mut engine,
        "lsp.configure",
        json!({"timeout_ms": given.as_millis() as u64}),
    );
    let flow = run(&mut engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    // Until the server has been asked.
    let deadline = Instant::now() + PATIENCE;
    while run(&mut engine, "flow.poll", json!({"flow": flow}))["asked"] != 3 {
        assert!(Instant::now() < deadline, "the server was never asked");
        thread::sleep(Duration::from_millis(5));
    }
    let asked = Instant::now();
    // Asking how the look is getting on answers at once, though the
    // server never will: the look is not over, and has no paths. (An
    // answer that waited for the server would say it was over.)
    let first = run(&mut engine, "flow.poll", json!({"flow": flow}));
    if asked.elapsed() < given {
        assert_eq!(first["done"], false, "{first}");
        assert_eq!(first["paths"], json!([]));
    }
    // And once the server has had its time, the look goes by names.
    let deadline = Instant::now() + PATIENCE;
    let found = loop {
        let found = run(&mut engine, "flow.poll", json!({"flow": flow}));
        if found["done"] == true {
            break found;
        }
        assert!(Instant::now() < deadline, "the look never ended: {found}");
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(told(&found), BY_NAME);
    assert_eq!(found["asked"], 3);
    // The files it was shown for the asking are taken away all the
    // same.
    assert_eq!(project.sent_of("textDocument/didClose", 2).len(), 2);
}

#[test]
fn a_look_that_is_called_off_while_a_server_is_asked_takes_its_files_back() {
    let project = Project::new(json!({
        "capabilities": {"callHierarchyProvider": true},
        "replies": {"textDocument/prepareCallHierarchy": {"silent": true}},
    }));
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "app.py");
    let flow = run(&mut engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    // Until the server has been asked.
    let deadline = Instant::now() + PATIENCE;
    while run(&mut engine, "flow.poll", json!({"flow": flow}))["asked"] != 3 {
        assert!(Instant::now() < deadline, "the server was never asked");
        thread::sleep(Duration::from_millis(5));
    }
    run(&mut engine, "flow.cancel", json!({"flow": flow}));
    assert_eq!(project.sent_of("textDocument/didClose", 2).len(), 2);
    // And the server is still there to be asked by the next look.
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"][0]["state"], "running");
}
