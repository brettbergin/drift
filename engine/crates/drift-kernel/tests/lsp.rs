//! Language servers, as the engine's commands see them (`lsp.*`).
//!
//! The server here is the scripted one (`drift_lsp::fake`), run as a
//! real program at the end of real pipes, and named by a language pack
//! made for the test. Nothing waits on a server but `lsp.wait`, which
//! is for tests: every request answers at once with a number, and the
//! answer is an event, later.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use drift_kernel::Engine;
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_drift-fake-lsp");

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder holding a project, a language pack that names the scripted
/// server for `.demo` files, and the server's script and log. Gone
/// when this is dropped.
struct Project {
    top: PathBuf,
}

impl Project {
    /// A project of `files`, served as `script` says.
    fn new(script: Value, files: &[(&str, &str)]) -> Self {
        let project = Self::bare(files);
        project.write_script(&script);
        let command = format!(
            "[{:?}, {:?}]",
            FAKE,
            project.top.join("script.json").to_string_lossy()
        );
        project.write_pack(&command);
        project
    }

    /// A project of `files` with no pack yet.
    fn bare(files: &[(&str, &str)]) -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-lsp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("proj")).unwrap();
        let top = drift_buffer::file::real_path(&made).unwrap();
        for (path, text) in files {
            let whole = top.join("proj").join(path);
            fs::create_dir_all(whole.parent().unwrap()).unwrap();
            fs::write(whole, text).unwrap();
        }
        Self { top }
    }

    fn write_script(&self, script: &Value) {
        let mut script = script.clone();
        script["log"] = json!(self.top.join("log.jsonl"));
        fs::write(self.top.join("script.json"), script.to_string()).unwrap();
    }

    /// The pack for `.demo` files, with its server started by `command`
    /// (a TOML list).
    fn write_pack(&self, command: &str) {
        self.write_pack_with(command, "");
    }

    /// The pack, its server having `more` lines too.
    fn write_pack_with(&self, command: &str, more: &str) {
        let folder = self.top.join("packs/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("language.toml"),
            format!(
                "name = \"demo\"\ntitle = \"Demo\"\n\n[detect]\nextensions = [\"demo\"]\n\n[lsp]\nlanguage_id = \"demolang\"\n\n[[lsp.servers]]\nname = \"fake\"\ncommand = {command}\ninstall = \"brew install fake-server\"\n{more}"
            ),
        )
        .unwrap();
    }

    fn root(&self) -> PathBuf {
        self.top.join("proj")
    }

    fn path(&self, file: &str) -> String {
        self.root()
            .join(file.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
    }

    fn uri(&self, file: &str) -> String {
        format!(
            "file://{}{}",
            if cfg!(windows) { "/" } else { "" },
            self.path(file).replace(std::path::MAIN_SEPARATOR, "/")
        )
    }

    /// An engine that knows the pack, with the project's folder open.
    fn engine(&self) -> (Engine, u64) {
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": self.top.join("packs"), "grammars": self.top.join("grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.root()}));
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        (engine, id)
    }

    /// Opens `file` and shows it to its server. The document and its
    /// view.
    fn open(&self, engine: &mut Engine, file: &str) -> (u64, u64) {
        let info = run(engine, "doc.open", json!({"path": self.path(file)}));
        let (doc, view) = (info["id"].as_u64().unwrap(), info["view"].as_u64().unwrap());
        run(engine, "lsp.open", json!({"doc": doc}));
        (doc, view)
    }

    /// What the server has been sent so far.
    fn log(&self) -> Vec<Value> {
        fs::read_to_string(self.top.join("log.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// What the server has been sent, once that includes a message for
    /// which `found` holds (or two seconds have gone).
    fn sent(&self, found: impl Fn(&Value) -> bool) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let log = self.log();
            if log.iter().any(&found) || Instant::now() >= deadline {
                return log;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The messages of one kind the server has been sent, once there
    /// are `count` of them.
    fn sent_of(&self, method: &str, count: usize) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(2);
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

fn methods(messages: &[Value]) -> Vec<&str> {
    messages
        .iter()
        .filter_map(|message| message["method"].as_str())
        .collect()
}

/// Waits, up to two seconds, for an event for which `found` holds, and
/// gives back every event that arrived on the way, that one last.
fn events_until(engine: &mut Engine, found: impl Fn(&Value) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let waited = run(
            engine,
            "lsp.wait",
            json!({"timeout_ms": left.as_millis() as u64}),
        );
        for event in waited["events"].as_array().cloned().unwrap_or_default() {
            let done = found(&event);
            seen.push(event);
            if done {
                return seen;
            }
        }
        assert!(
            Instant::now() < deadline,
            "what was waited for never came; what did: {seen:?}"
        );
    }
}

fn is_running(event: &Value) -> bool {
    event["type"] == "server" && event["state"] == "running"
}

/// The answer to request `asked` (what an `lsp.*` request answered
/// with), waited for.
fn answer(engine: &mut Engine, asked: &Value) -> Value {
    let request = asked["request"]
        .as_u64()
        .unwrap_or_else(|| panic!("not a request: {asked}"));
    let waited = run(
        engine,
        "lsp.wait",
        json!({"request": request, "timeout_ms": 2000}),
    );
    waited["events"]
        .as_array()
        .and_then(|events| {
            events
                .iter()
                .find(|event| event["type"] == "answer" && event["request"] == request)
        })
        .cloned()
        .unwrap_or_else(|| panic!("request {request} was never answered: {waited}"))
}

fn range(line: u64, column: u64, end_line: u64, end_column: u64) -> Value {
    json!({
        "start": {"line": line, "character": column},
        "end": {"line": end_line, "character": end_column},
    })
}

fn text_of(engine: &mut Engine, doc: u64) -> String {
    run(
        engine,
        "doc.text",
        json!({"doc": doc, "start": 0, "end": 1_000_000}),
    )
    .as_str()
    .unwrap()
    .to_owned()
}

const A: &str = "let total = 1\nprint(total)\n";

// MARK: Starting a server

#[test]
fn opening_a_document_starts_its_languages_server_and_shows_it_the_text() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("a.demo")}),
    );
    let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(opened["server"]["name"], "fake");
    assert_eq!(opened["server"]["state"], "starting");
    assert_eq!(opened["server"]["root"], json!(project.root()));
    let events = events_until(&mut engine, is_running);
    assert_eq!(events.last().unwrap()["name"], "fake");
    assert_eq!(events.last().unwrap()["id"], opened["server"]["id"]);

    let sent = project.sent(|message| message["method"] == "textDocument/didOpen");
    assert_eq!(
        methods(&sent),
        vec!["initialize", "initialized", "textDocument/didOpen"]
    );
    assert_eq!(
        sent[0]["params"]["rootUri"],
        project.uri("").trim_end_matches('/')
    );
    assert_eq!(sent[0]["params"]["clientInfo"]["name"], "drift");
    assert_eq!(
        sent[2]["params"]["textDocument"],
        json!({
            "uri": project.uri("a.demo"),
            // What servers call the language, which the pack says.
            "languageId": "demolang",
            "version": 1,
            "text": A,
        })
    );
    // And the engine says the same of it when asked.
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"].as_array().unwrap().len(), 1);
    assert_eq!(status["servers"][0]["state"], "running");
    assert_eq!(status["missing"], json!([]));
}

#[test]
fn a_second_document_shares_the_server_and_opening_one_twice_is_once() {
    let project = Project::new(
        json!({"capabilities": {"hoverProvider": true}, "replies": {"textDocument/hover": {"result": null}}}),
        &[("a.demo", A), ("src/b.demo", "b\n")],
    );
    let (mut engine, _) = project.engine();
    let (a, _) = project.open(&mut engine, "a.demo");
    let (_, _) = project.open(&mut engine, "src/b.demo");
    let again = run(&mut engine, "lsp.open", json!({"doc": a}));
    assert_eq!(again["server"]["name"], "fake");
    events_until(&mut engine, is_running);
    let opened = project.sent_of("textDocument/didOpen", 2);
    assert_eq!(opened.len(), 2);
    // Let anything more that was going to be sent be sent.
    let asked = run(&mut engine, "lsp.hover", json!({"doc": a}));
    answer(&mut engine, &asked);
    let log = project.log();
    assert_eq!(
        methods(&log)
            .iter()
            .filter(|method| **method == "initialize")
            .count(),
        1
    );
    assert_eq!(project.sent_of("textDocument/didOpen", 2).len(), 2);
    assert_eq!(
        run(&mut engine, "lsp.status", json!({}))["servers"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_document_in_no_language_or_with_no_file_is_not_served() {
    let project = Project::new(json!({}), &[("notes.txt", "plain\n")]);
    let (mut engine, _) = project.engine();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("notes.txt")}),
    );
    assert_eq!(
        run(&mut engine, "lsp.open", json!({"doc": info["id"]})),
        json!({"server": null})
    );
    let untitled = run(
        &mut engine,
        "doc.new",
        json!({"text": "x", "like": "x.demo"}),
    );
    assert_eq!(
        run(&mut engine, "lsp.open", json!({"doc": untitled["id"]})),
        json!({"server": null})
    );
    let refused = engine
        .run("lsp.hover", json!({"doc": info["id"]}))
        .expect_err("nobody to ask");
    assert_eq!(refused.code, "no_server");
    assert!(project.log().is_empty(), "nothing was started");
}

/// An engine that knows the pack, with no folder open.
fn engine_without_folder(project: &Project) -> Engine {
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": project.top.join("packs"), "grammars": project.top.join("grammars")}),
    );
    engine
}

#[test]
fn a_file_of_no_open_folder_is_served_from_the_nearest_project_above_it() {
    let project = Project::new(
        json!({}),
        &[
            ("pkg/Cargo.toml", "[package]\nname = \"pkg\"\n"),
            ("pkg/src/deep/a.demo", A),
            ("repo/.git/HEAD", ""),
            ("repo/b.demo", "b\n"),
        ],
    );
    let mut engine = engine_without_folder(&project);
    let (_, _) = project.open(&mut engine, "pkg/src/deep/a.demo");
    let (b, _) = project.open(&mut engine, "repo/b.demo");
    let status = run(&mut engine, "lsp.status", json!({}));
    let roots: Vec<&Value> = status["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|server| &server["root"])
        .collect();
    assert_eq!(
        roots,
        vec![
            &json!(project.root().join("pkg")),
            &json!(project.root().join("repo"))
        ]
    );
    // Asked again, it is the same server.
    let again = run(&mut engine, "lsp.open", json!({"doc": b}));
    assert_eq!(again["server"]["root"], json!(project.root().join("repo")));
}

#[test]
fn a_file_of_no_open_folder_and_no_project_is_served_from_its_own_folder() {
    let project = Project::new(json!({}), &[("loose/a.demo", A)]);
    let mut engine = engine_without_folder(&project);
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("loose/a.demo")}),
    );
    let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(
        opened["server"]["root"],
        json!(project.root().join("loose"))
    );
}

#[test]
fn a_server_that_is_not_installed_is_named_with_how_to_get_it() {
    let project = Project::bare(&[("a.demo", A)]);
    project.write_pack("[\"drift-no-such-server\", \"--stdio\"]");
    let (mut engine, _) = project.engine();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("a.demo")}),
    );
    let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    let missing = json!({
        "name": "fake",
        "language": "demo",
        "program": "drift-no-such-server",
        "install": "brew install fake-server",
    });
    assert_eq!(opened, json!({"server": null, "missing": missing}));
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"], json!([]));
    assert_eq!(status["missing"], json!([missing]));
    let refused = engine
        .run("lsp.hover", json!({"doc": info["id"]}))
        .expect_err("nobody to ask");
    assert_eq!(refused.code, "no_server");
    assert!(
        refused.message.contains("brew install fake-server"),
        "{}",
        refused.message
    );
}

#[test]
fn a_server_drift_gets_itself_says_how_when_it_is_missing() {
    let project = Project::bare(&[("a.demo", A)]);
    project.write_pack_with(
        "[\"drift-no-such-server\", \"--stdio\"]",
        "provide = { by = \"gem\", package = \"fake-server\", version = \"1.2.3\" }\n",
    );
    let (mut engine, _) = project.engine();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("a.demo")}),
    );
    let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(
        opened["missing"]["provide"],
        json!({"by": "gem", "package": "fake-server", "version": "1.2.3"}),
        "{opened}"
    );
    assert_eq!(
        run(&mut engine, "lsp.status", json!({}))["missing"][0]["provide"],
        opened["missing"]["provide"]
    );
}

#[test]
fn a_server_your_settings_start_some_other_way_is_not_one_drift_gets() {
    let project = Project::bare(&[("a.demo", A)]);
    project.write_pack_with(
        "[\"drift-no-such-server\"]",
        "provide = { by = \"npm\", package = \"fake-server\" }\n",
    );
    let (mut engine, _) = project.engine();
    let file = project.top.join("config.toml");
    fs::write(
        &file,
        "[servers.fake]\ncommand = [\"drift-also-not-there\"]\n",
    )
    .unwrap();
    run(&mut engine, "lsp.configure", json!({"settings": file}));
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("a.demo")}),
    );
    let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(
        opened["missing"]["program"], "drift-also-not-there",
        "{opened}"
    );
    assert!(opened["missing"].get("provide").is_none(), "{opened}");
}

#[cfg(unix)]
#[test]
fn every_server_the_packs_name_is_listed_with_where_it_is() {
    let project = Project::bare(&[("a.demo", A)]);
    project.write_script(&json!({}));
    project.write_pack_with(
        "[\"demo-server\", \"--stdio\"]",
        "provide = { by = \"npm\", package = \"fake-server\" }\n",
    );
    let (mut engine, _) = project.engine();
    run(
        &mut engine,
        "lsp.configure",
        json!({"path": [project.top.join("tools/bin")]}),
    );
    let listed = run(&mut engine, "lsp.servers", json!({}));
    assert_eq!(
        listed,
        json!({"servers": [{
            "language": "demo",
            "title": "Demo",
            "name": "fake",
            "command": ["demo-server", "--stdio"],
            "yours": false,
            "install": "brew install fake-server",
            "provide": {"by": "npm", "package": "fake-server"},
            "found": null,
        }]})
    );
    // Found once it is on the search path.
    install(&project, &project.top.join("tools/bin"), "demo-server");
    let listed = run(&mut engine, "lsp.servers", json!({}));
    assert_eq!(
        listed["servers"][0]["found"],
        json!(project.top.join("tools/bin/demo-server"))
    );
    // As your settings say to start it, when they say.
    let file = project.top.join("config.toml");
    fs::write(
        &file,
        "[servers.fake]\ncommand = [\"other-server\", \"-v\"]\n",
    )
    .unwrap();
    run(&mut engine, "lsp.configure", json!({"settings": file}));
    let listed = run(&mut engine, "lsp.servers", json!({}));
    assert_eq!(
        listed["servers"][0]["command"],
        json!(["other-server", "-v"])
    );
    assert_eq!(listed["servers"][0]["yours"], true);
    assert_eq!(listed["servers"][0]["found"], Value::Null);
}

/// A program called `name` in `folder` that is the scripted server
/// following `project`'s script.
#[cfg(unix)]
fn install(project: &Project, folder: &Path, name: &str) {
    fs::create_dir_all(folder).unwrap();
    let program = folder.join(name);
    fs::write(
        &program,
        format!(
            "#!/bin/sh\nexec {:?} {:?}\n",
            FAKE,
            project.top.join("script.json").to_string_lossy()
        ),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_server_is_looked_for_in_the_project_and_then_where_the_shell_says() {
    // In the project: where npm and a virtual environment put programs.
    for inside in ["node_modules/.bin", ".venv/bin"] {
        let project = Project::bare(&[("a.demo", A)]);
        project.write_script(&json!({}));
        project.write_pack("[\"demo-server\"]");
        install(&project, &project.root().join(inside), "demo-server");
        let (mut engine, _) = project.engine();
        let info = run(
            &mut engine,
            "doc.open",
            json!({"path": project.path("a.demo")}),
        );
        let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
        assert_eq!(opened["server"]["name"], "fake", "{inside}: {opened}");
        events_until(&mut engine, is_running);
    }
    // And on the search path the shell gives.
    let project = Project::bare(&[("a.demo", A)]);
    project.write_script(&json!({}));
    project.write_pack("[\"demo-server\"]");
    install(&project, &project.top.join("tools/bin"), "demo-server");
    let (mut engine, _) = project.engine();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("a.demo")}),
    );
    let before = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(before["server"], Value::Null, "not found yet: {before}");
    run(
        &mut engine,
        "lsp.configure",
        json!({"path": [project.top.join("tools/bin")]}),
    );
    let after = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(after["server"]["name"], "fake", "{after}");
    events_until(&mut engine, is_running);
    assert_eq!(
        run(&mut engine, "lsp.status", json!({}))["missing"],
        json!([]),
        "found now, so no longer missing"
    );
}

// MARK: Keeping the server's copy of the text

#[test]
fn what_is_typed_reaches_the_server_before_it_is_asked_anything() {
    let project = Project::new(
        json!({"capabilities": {"hoverProvider": true}, "replies": {"textDocument/hover": {"result": null}}}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "// new\n"}),
    );
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    answer(&mut engine, &asked);
    let sent = project.log();
    assert_eq!(
        methods(&sent),
        vec![
            "initialize",
            "initialized",
            "textDocument/didOpen",
            "textDocument/didChange",
            "textDocument/hover"
        ]
    );
    assert_eq!(
        sent[3]["params"],
        json!({
            "textDocument": {"uri": project.uri("a.demo"), "version": 2},
            "contentChanges": [{"text": format!("// new\n{A}")}],
        })
    );
    let _ = doc;
}

#[test]
fn what_is_typed_reaches_the_server_when_events_are_asked_for_and_once() {
    let project = Project::new(
        json!({"capabilities": {"hoverProvider": true}, "replies": {"textDocument/hover": {"result": null}}}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x"}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "y"}),
    );
    run(&mut engine, "lsp.poll", json!({}));
    let changes = project.sent_of("textDocument/didChange", 1);
    assert_eq!(changes.len(), 1, "two keys, one telling");
    assert_eq!(
        changes[0]["params"]["contentChanges"][0]["text"],
        format!("xy{A}")
    );
    // Nothing typed since: nothing more to tell.
    run(&mut engine, "lsp.poll", json!({}));
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    answer(&mut engine, &asked);
    assert_eq!(project.sent_of("textDocument/didChange", 1).len(), 1);
    // An undo is a change like any other.
    run(&mut engine, "edit.undo", json!({"view": view}));
    run(&mut engine, "lsp.poll", json!({}));
    let changes = project.sent_of("textDocument/didChange", 2);
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1]["params"]["textDocument"]["version"], 3);
}

#[test]
fn saving_and_closing_are_told_to_the_server() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x"}),
    );
    run(&mut engine, "doc.save", json!({"doc": doc}));
    let saved = project.sent(|message| message["method"] == "textDocument/didSave");
    assert_eq!(
        methods(&saved)[2..],
        [
            "textDocument/didOpen",
            // What was typed is told before the save is.
            "textDocument/didChange",
            "textDocument/didSave"
        ]
    );
    assert_eq!(
        saved.last().unwrap()["params"]["textDocument"]["uri"],
        project.uri("a.demo")
    );
    run(&mut engine, "doc.close", json!({"doc": doc}));
    let closed = project.sent(|message| message["method"] == "textDocument/didClose");
    assert_eq!(
        closed.last().unwrap()["params"],
        json!({"textDocument": {"uri": project.uri("a.demo")}})
    );
}

#[test]
fn one_document_is_closed_with_its_server_which_keeps_running() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [publishing(json!([
            {"range": range(0, 0, 0, 3), "severity": 1, "message": "bad"},
        ]))]}}),
        &[("a.demo", A), ("b.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    project.open(&mut engine, "b.demo");
    // Each has been found wrong.
    let deadline = Instant::now() + Duration::from_secs(2);
    while run(&mut engine, "lsp.problems", json!({}))["files"]
        .as_array()
        .unwrap()
        .len()
        < 2
        && Instant::now() < deadline
    {
        run(&mut engine, "lsp.wait", json!({"timeout_ms": 50}));
    }
    let problems = run(&mut engine, "lsp.problems", json!({}));
    assert_eq!(problems["files"].as_array().unwrap().len(), 2);

    assert_eq!(
        run(&mut engine, "lsp.close", json!({"doc": doc})),
        Value::Null
    );
    let closed = project.sent_of("textDocument/didClose", 1);
    assert_eq!(closed.len(), 1);
    assert_eq!(
        closed[0]["params"],
        json!({"textDocument": {"uri": project.uri("a.demo")}})
    );
    // What it found wrong is let go of, and said to be.
    let cleared = events_until(&mut engine, |event| {
        event["type"] == "diagnostics" && event["doc"] == doc && event["errors"] == 0
    });
    assert!(!cleared.is_empty());
    let problems = run(&mut engine, "lsp.problems", json!({}));
    let files = problems["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{problems}");
    assert_eq!(files[0]["path"], project.path("b.demo"));
    // It is no longer this document's to ask, though it still runs
    // for the other.
    let refused = engine
        .run("lsp.hover", json!({"view": view}))
        .expect_err("not shown to it");
    assert_eq!(refused.code, "no_server");
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"].as_array().unwrap().len(), 1);
    assert_eq!(status["servers"][0]["state"], "running");

    // Closing it again, or one never shown, tells the server nothing.
    run(&mut engine, "lsp.close", json!({"doc": doc}));
    // Shown again, it is opened again with the server already running.
    run(&mut engine, "lsp.open", json!({"doc": doc}));
    let opened = project.sent_of("textDocument/didOpen", 3);
    assert_eq!(opened.len(), 3);
    assert_eq!(
        opened[2]["params"]["textDocument"]["uri"],
        project.uri("a.demo")
    );
    let log = project.log();
    let all = methods(&log);
    assert_eq!(all.iter().filter(|&&m| m == "initialize").count(), 1);
    assert_eq!(
        all.iter()
            .filter(|&&m| m == "textDocument/didClose")
            .count(),
        1
    );
}

#[test]
fn a_document_whose_file_was_renamed_is_closed_as_one_and_opened_as_the_other() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    fs::rename(project.path("a.demo"), project.path("moved.demo")).unwrap();
    let moved = run(
        &mut engine,
        "doc.moved",
        json!({"from": project.path("a.demo"), "to": project.path("moved.demo")}),
    );
    assert_eq!(moved["documents"], json!([doc]));
    let sent = project.sent(|message| {
        message["method"] == "textDocument/didOpen"
            && message["params"]["textDocument"]["uri"] == project.uri("moved.demo")
    });
    let tail: Vec<(&str, &str)> = sent[2..]
        .iter()
        .map(|message| {
            (
                message["method"].as_str().unwrap(),
                message["params"]["textDocument"]["uri"].as_str().unwrap(),
            )
        })
        .collect();
    let (old, new) = (project.uri("a.demo"), project.uri("moved.demo"));
    assert_eq!(
        tail,
        vec![
            ("textDocument/didOpen", old.as_str()),
            ("textDocument/didClose", old.as_str()),
            ("textDocument/didOpen", new.as_str()),
        ]
    );
}

#[test]
fn a_document_saved_under_another_name_is_closed_as_one_and_opened_as_the_other() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    run(
        &mut engine,
        "doc.save",
        json!({"doc": doc, "path": project.path("renamed.demo")}),
    );
    let sent = project.sent(|message| {
        message["method"] == "textDocument/didOpen"
            && message["params"]["textDocument"]["uri"] == project.uri("renamed.demo")
    });
    let tail: Vec<(&str, &str)> = sent[2..]
        .iter()
        .map(|message| {
            (
                message["method"].as_str().unwrap(),
                message["params"]["textDocument"]["uri"].as_str().unwrap(),
            )
        })
        .collect();
    let (old, new) = (project.uri("a.demo"), project.uri("renamed.demo"));
    assert_eq!(
        tail,
        vec![
            ("textDocument/didOpen", old.as_str()),
            ("textDocument/didClose", old.as_str()),
            ("textDocument/didOpen", new.as_str()),
        ]
    );
    assert_eq!(sent.last().unwrap()["params"]["textDocument"]["version"], 1);
}

#[test]
fn a_file_read_again_from_disk_is_told_to_the_server_whole() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    fs::write(project.path("a.demo"), "changed on disk\n").unwrap();
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    run(&mut engine, "lsp.poll", json!({}));
    let changes = project.sent_of("textDocument/didChange", 1);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        changes[0]["params"]["contentChanges"][0]["text"],
        "changed on disk\n"
    );
}

/// A server that takes what changed, not the whole text.
const INCREMENTAL: &str = r#"{"textDocumentSync": {"openClose": true, "change": 2}}"#;

/// Where each line of `text` starts, as a server counts lines: after
/// `\r\n`, `\n`, or a lone `\r`.
fn server_line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut at = 0;
    while at < bytes.len() {
        let width = match bytes[at] {
            b'\r' if bytes.get(at + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            _ => 0,
        };
        if width > 0 {
            starts.push(at + width);
            at += width;
        } else {
            at += 1;
        }
    }
    starts
}

/// The byte a position names in `text`, its column in UTF-16 units: on
/// a line that is there, at the start of a character, and not past the
/// end of the line's own text.
fn server_byte(text: &str, position: &Value) -> usize {
    let line = position["line"].as_u64().unwrap() as usize;
    let column = position["character"].as_u64().unwrap() as usize;
    let starts = server_line_starts(text);
    assert!(line < starts.len(), "no line {line} in {text:?}");
    let start = starts[line];
    let end = starts.get(line + 1).map_or(text.len(), |&next| {
        next - if text[..next].ends_with("\r\n") { 2 } else { 1 }
    });
    let mut counted = 0;
    for (at, character) in text[start..end].char_indices() {
        if counted == column {
            return start + at;
        }
        counted += character.len_utf16();
        assert!(
            counted <= column,
            "{position} is inside a character of {text:?}"
        );
    }
    assert_eq!(
        counted, column,
        "{position} is past the end of its line in {text:?}"
    );
    end
}

/// Whether `text` holds a `\r` that ends a line for a server and not
/// for the editor.
fn has_lone_return(text: &str) -> bool {
    text.match_indices('\r')
        .any(|(at, _)| text.as_bytes().get(at + 1) != Some(&b'\n'))
}

/// The text a server that was shown `opened` has after every change
/// it has been sent, made the way the protocol says. With `only_what_changed`,
/// it must not have been sent the whole text unless the text it had
/// held a lone return.
fn server_text(opened: &str, changes: &[Value], only_what_changed: bool) -> String {
    let mut text = opened.to_owned();
    for message in changes {
        for change in message["params"]["contentChanges"].as_array().unwrap() {
            let new = change["text"].as_str().unwrap();
            match change.get("range") {
                None => {
                    assert!(
                        !only_what_changed || has_lone_return(&text),
                        "the whole text, for a change to {text:?}"
                    );
                    text = new.to_owned();
                }
                Some(range) => {
                    let start = server_byte(&text, &range["start"]);
                    let end = server_byte(&text, &range["end"]);
                    text.replace_range(start..end, new);
                }
            }
        }
    }
    text
}

#[test]
fn a_server_that_takes_changes_is_told_only_what_changed() {
    let project = Project::new(
        json!({"capabilities": serde_json::from_str::<Value>(INCREMENTAL).unwrap()}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    // `print(total)` becomes `print(\u{1F600}total)`.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 6}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "\u{1F600}"}),
    );
    run(&mut engine, "lsp.poll", json!({}));
    // Then a key after it: its column counts the face as two.
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x"}),
    );
    run(&mut engine, "lsp.poll", json!({}));
    let changes = project.sent_of("textDocument/didChange", 2);
    assert_eq!(
        changes[0]["params"],
        json!({
            "textDocument": {"uri": project.uri("a.demo"), "version": 2},
            "contentChanges": [{"range": range(1, 6, 1, 6), "text": "\u{1F600}"}],
        })
    );
    assert_eq!(
        changes[1]["params"]["contentChanges"],
        json!([{"range": range(1, 8, 1, 8), "text": "x"}])
    );
    assert_eq!(changes[1]["params"]["textDocument"]["version"], 3);
}

#[test]
fn a_server_told_only_what_changed_always_has_the_editors_text() {
    // Lines that end both ways are kept as they are, so both reach the
    // server.
    let opened = "fn \u{e9}t\u{e9}() {\r\n    \u{1F600} \u{4e2d}\n}\r\nlast";
    let project = Project::new(
        json!({"capabilities": serde_json::from_str::<Value>(INCREMENTAL).unwrap()}),
        &[("a.demo", opened)],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    assert_eq!(text_of(&mut engine, doc), opened);
    const PIECES: &[&str] = &[
        "a",
        " ",
        "\u{e9}",
        "\u{e8}",
        "\u{4e2d}",
        "\u{1F600}",
        "\n",
        "\r\n",
        "(",
    ];
    let mut seed: u64 = 0x5EED_1234;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    for round in 0..60 {
        for _ in 0..=random(3) {
            let text = text_of(&mut engine, doc);
            let units = text.encode_utf16().count() as u64;
            let inserted: String = (0..random(4))
                .map(|_| PIECES[random(PIECES.len())])
                .collect();
            match random(6) {
                // Two cursors, typing at once.
                0 => {
                    let lines = text.split('\n').count() as u64;
                    run(
                        &mut engine,
                        "cursor.set",
                        json!({"view": view, "line": 0, "column": random(4)}),
                    );
                    run(
                        &mut engine,
                        "cursor.add",
                        json!({"view": view, "line": lines - 1, "column": 0}),
                    );
                    run(
                        &mut engine,
                        "edit.insert",
                        json!({"view": view, "text": inserted}),
                    );
                }
                1 => {
                    run(&mut engine, "edit.undo", json!({"view": view}));
                }
                _ => {
                    let a = random(units as usize + 1) as u64;
                    let b = (a + random(4) as u64).min(units);
                    run(
                        &mut engine,
                        "edit.replace",
                        json!({"view": view, "start": a, "end": b, "text": inserted}),
                    );
                }
            }
        }
        run(&mut engine, "lsp.poll", json!({}));
        let now = text_of(&mut engine, doc);
        // What has been sent so far, once it has all arrived.
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let changes: Vec<Value> = project
                .log()
                .into_iter()
                .filter(|message| message["method"] == "textDocument/didChange")
                .collect();
            let server = server_text(opened, &changes, true);
            if server == now {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "round {round}: the server has {server:?}, the editor {now:?}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

// MARK: Asking

/// A project whose server can do `capabilities` and answers
/// `method` with `result`.
fn answering(capabilities: Value, method: &str, result: Value) -> Project {
    Project::new(
        json!({"capabilities": capabilities, "replies": {method: {"result": result}}}),
        &[("a.demo", A), ("b.demo", "other\n")],
    )
}

#[test]
fn hover_asks_about_the_caret_and_answers_with_text() {
    let project = answering(
        json!({"hoverProvider": true}),
        "textDocument/hover",
        json!({"contents": {"kind": "markdown", "value": "`total`: int"}, "range": range(1, 6, 1, 11)}),
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 8}),
    );
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert_eq!(got["what"], "hover");
    assert_eq!(got["doc"], doc);
    assert_eq!(
        got["result"],
        json!({
            "text": "`total`: int",
            "markdown": true,
            "span": {"line": 1, "column": 6, "end_line": 1, "end_column": 11},
        })
    );
    let sent = project.sent_of("textDocument/hover", 1);
    assert_eq!(
        sent[0]["params"],
        json!({
            "textDocument": {"uri": project.uri("a.demo")},
            "position": {"line": 1, "character": 8},
        })
    );
    // Or about a place that is said.
    let asked = run(
        &mut engine,
        "lsp.hover",
        json!({"view": view, "line": 0, "column": 4}),
    );
    answer(&mut engine, &asked);
    let sent = project.sent_of("textDocument/hover", 2);
    assert_eq!(
        sent[1]["params"]["position"],
        json!({"line": 0, "character": 4})
    );
}

#[test]
fn a_hover_with_nothing_to_say_answers_with_nothing() {
    let project = answering(
        json!({"hoverProvider": true}),
        "textDocument/hover",
        Value::Null,
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert_eq!(got["result"], Value::Null);
    assert!(got.get("error").is_none());
}

#[test]
fn where_a_name_is_defined_declared_and_implemented_are_places() {
    for (command, method, capability) in [
        (
            "lsp.definition",
            "textDocument/definition",
            "definitionProvider",
        ),
        (
            "lsp.type_definition",
            "textDocument/typeDefinition",
            "typeDefinitionProvider",
        ),
        (
            "lsp.implementation",
            "textDocument/implementation",
            "implementationProvider",
        ),
    ] {
        let project = answering(
            json!({capability: true}),
            method,
            json!([{"targetUri": "$root/b.demo", "targetRange": range(0, 0, 0, 5), "targetSelectionRange": range(0, 0, 0, 5)}]),
        );
        let (mut engine, _) = project.engine();
        let (_, view) = project.open(&mut engine, "a.demo");
        let asked = run(
            &mut engine,
            command,
            json!({"view": view, "line": 1, "column": 7}),
        );
        let got = answer(&mut engine, &asked);
        assert_eq!(
            got["result"],
            json!({"locations": [{
                "path": project.path("b.demo"),
                "line": 0, "column": 0, "end_line": 0, "end_column": 5,
                // And the line it is on, to show.
                "text": "other", "text_column": 0,
            }]}),
            "{command}"
        );
        let sent = project.sent_of(method, 1);
        assert_eq!(
            sent[0]["params"]["position"],
            json!({"line": 1, "character": 7}),
            "{command}"
        );
    }
}

#[test]
fn references_are_places_with_or_without_the_definition_itself() {
    let project = answering(
        json!({"referencesProvider": true}),
        "textDocument/references",
        json!([
            {"uri": "$uri", "range": range(0, 4, 0, 9)},
            {"uri": "$uri", "range": range(1, 6, 1, 11)},
        ]),
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.references", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    let found = got["result"]["locations"].as_array().unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1]["path"], project.path("a.demo"));
    assert_eq!(found[1]["line"], 1);
    let asked = run(
        &mut engine,
        "lsp.references",
        json!({"view": view, "include_declaration": false}),
    );
    answer(&mut engine, &asked);
    let sent = project.sent_of("textDocument/references", 2);
    assert_eq!(
        sent[0]["params"]["context"],
        json!({"includeDeclaration": true})
    );
    assert_eq!(
        sent[1]["params"]["context"],
        json!({"includeDeclaration": false})
    );
}

#[test]
fn a_place_comes_with_its_line_to_show_as_the_text_is_now() {
    let long = format!("{}needle{}\n", "x".repeat(500), "y".repeat(500));
    let project = Project::new(
        json!({
            "capabilities": {"referencesProvider": true},
            "replies": {"textDocument/references": {"result": [
                {"uri": "$uri", "range": range(1, 6, 1, 11)},
                {"uri": "$root/b.demo", "range": range(1, 4, 1, 9)},
                {"uri": "$root/long.demo", "range": range(0, 500, 0, 506)},
                {"uri": "$root/gone.demo", "range": range(0, 0, 0, 1)},
            ]}},
        }),
        &[
            ("a.demo", A),
            ("b.demo", "first\n    total here\n"),
            ("long.demo", &long),
        ],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    // What is open is shown as it is in the editor, saved or not.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 0}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "  "}),
    );
    let asked = run(&mut engine, "lsp.references", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    let found = got["result"]["locations"].as_array().unwrap();
    assert_eq!(found.len(), 4);
    assert_eq!(found[0]["text"], "  print(total)");
    assert_eq!(found[0]["text_column"], 6);
    // What is not open is read from its file.
    assert_eq!(found[1]["text"], "    total here");
    assert_eq!(found[1]["text_column"], 4);
    // Of a very long line, the part around the place, and where the
    // place is in that part.
    let text = found[2]["text"].as_str().unwrap();
    let at = found[2]["text_column"].as_u64().unwrap() as usize;
    assert!(text.len() < 400, "{} bytes", text.len());
    assert_eq!(&text[at..at + 6], "needle");
    assert!(at > 0, "something before it, to read it by");
    // A file that is not there has no line to show, and is still a place.
    assert_eq!(found[3]["text"], Value::Null);
    assert_eq!(found[3]["path"], project.path("gone.demo"));
}

#[test]
fn completion_answers_with_what_could_be_typed() {
    let project = answering(
        json!({"completionProvider": {"triggerCharacters": ["."]}}),
        "textDocument/completion",
        json!({"isIncomplete": true, "items": [
            {"label": "total", "kind": 6, "detail": "int"},
            {"label": "to_string()", "kind": 2, "insertText": "to_string"},
        ]}),
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.completion", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert_eq!(got["result"]["incomplete"], true);
    let items = got["result"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["label"], "total");
    assert_eq!(items[0]["kind"], "variable");
    assert_eq!(items[1]["insert"], "to_string");
    // Asked for by a key the server said it wants to hear of.
    let asked = run(
        &mut engine,
        "lsp.completion",
        json!({"view": view, "trigger": "."}),
    );
    answer(&mut engine, &asked);
    let sent = project.sent_of("textDocument/completion", 2);
    assert_eq!(sent[0]["params"]["context"], json!({"triggerKind": 1}));
    assert_eq!(
        sent[1]["params"]["context"],
        json!({"triggerKind": 2, "triggerCharacter": "."})
    );
}

#[test]
fn a_completion_is_resolved_for_its_documentation_from_the_last_list() {
    let project = Project::new(
        json!({
            "capabilities": {"completionProvider": {"resolveProvider": true}},
            "replies": {
                "textDocument/completion": {"result": [
                    {"label": "print", "data": {"id": 7}},
                    {"label": "total", "documentation": "a plain *note*"},
                ]},
                "completionItem/resolve": {"result": {
                    "label": "print", "detail": "def print(x)",
                    "documentation": {"kind": "markdown", "value": "Prints **x**."},
                }},
            },
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let listed = run(&mut engine, "lsp.completion", json!({"view": view}));
    let got = answer(&mut engine, &listed);
    assert_eq!(got["result"]["items"][1]["documentation"], "a plain *note*");
    assert_eq!(got["result"]["items"][1]["markdown"], false);
    let asked = run(
        &mut engine,
        "lsp.resolve_completion",
        json!({"request": listed["request"], "index": 0}),
    );
    let resolved = answer(&mut engine, &asked);
    assert_eq!(resolved["what"], "resolve_completion");
    assert_eq!(resolved["result"]["detail"], "def print(x)");
    assert_eq!(resolved["result"]["documentation"], "Prints **x**.");
    assert_eq!(resolved["result"]["markdown"], true);
    // The server is handed the item as it gave it.
    let sent = project.sent_of("completionItem/resolve", 1);
    assert_eq!(
        sent[0]["params"],
        json!({"label": "print", "data": {"id": 7}})
    );

    // An item of a list that is not the last, or that is not there,
    // is not asked about.
    let again = run(&mut engine, "lsp.completion", json!({"view": view}));
    answer(&mut engine, &again);
    let stale = engine
        .run(
            "lsp.resolve_completion",
            json!({"request": listed["request"], "index": 0}),
        )
        .expect_err("an old list");
    assert_eq!(stale.code, "no_such_list");
    let past = engine
        .run(
            "lsp.resolve_completion",
            json!({"request": again["request"], "index": 2}),
        )
        .expect_err("no third item");
    assert_eq!(past.code, "bad_arguments");
}

#[test]
fn a_server_that_cannot_resolve_completions_is_not_asked_to() {
    let project = answering(
        json!({"completionProvider": {}}),
        "textDocument/completion",
        json!([{"label": "print"}]),
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let listed = run(&mut engine, "lsp.completion", json!({"view": view}));
    answer(&mut engine, &listed);
    let refused = engine
        .run(
            "lsp.resolve_completion",
            json!({"request": listed["request"], "index": 0}),
        )
        .expect_err("it cannot");
    assert_eq!(refused.code, "unsupported");
    let status = run(&mut engine, "lsp.status", json!({}));
    let can = status["servers"][0]["can"].as_array().unwrap();
    assert!(can.contains(&json!("completion")));
    assert!(!can.contains(&json!("resolve_completion")));
}

#[test]
fn signature_help_answers_with_how_a_function_is_called() {
    let project = answering(
        json!({"signatureHelpProvider": {"triggerCharacters": ["("]}}),
        "textDocument/signatureHelp",
        json!({"signatures": [{"label": "print(value, sep)", "parameters": [{"label": "value"}, {"label": "sep"}]}],
               "activeSignature": 0, "activeParameter": 1}),
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.signature_help", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert_eq!(
        got["result"],
        json!({
            "signatures": [{"label": "print(value, sep)", "documentation": null, "parameters": [[6, 11], [13, 16]]}],
            "active": 0,
            "active_parameter": 1,
        })
    );
}

#[test]
fn rename_answers_with_the_changes_it_would_make_and_makes_none() {
    let project = answering(
        json!({"renameProvider": true}),
        "textDocument/rename",
        json!({"changes": {"$uri": [
            {"range": range(0, 4, 0, 9), "newText": "sum"},
            {"range": range(1, 6, 1, 11), "newText": "sum"},
        ]}}),
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    let asked = run(
        &mut engine,
        "lsp.rename",
        json!({"view": view, "line": 0, "column": 5, "name": "sum"}),
    );
    let got = answer(&mut engine, &asked);
    let files = got["result"]["edit"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["path"], project.path("a.demo"));
    assert_eq!(files[0]["edits"].as_array().unwrap().len(), 2);
    assert_eq!(text_of(&mut engine, doc), A, "nothing is changed by asking");
    let sent = project.sent_of("textDocument/rename", 1);
    assert_eq!(sent[0]["params"]["newName"], "sum");
    assert_eq!(
        sent[0]["params"]["position"],
        json!({"line": 0, "character": 5})
    );
}

#[test]
fn code_actions_are_asked_for_what_is_selected_with_what_is_wrong_there() {
    let wrong =
        json!({"range": range(1, 6, 1, 11), "severity": 1, "message": "undefined", "code": "E1"});
    let project = Project::new(
        json!({
            "capabilities": {"codeActionProvider": true},
            "replies": {"textDocument/codeAction": {"result": [
                {"title": "Define it", "kind": "quickfix", "isPreferred": true,
                 "edit": {"changes": {"$uri": [{"range": range(0, 0, 0, 0), "newText": "x\n"}]}}},
                {"title": "Run a thing", "command": "demo.run", "arguments": [1]},
            ]}},
            "after": {"textDocument/didOpen": [{"notify": "textDocument/publishDiagnostics", "params": {
                "uri": "$uri",
                "diagnostics": [wrong, {"range": range(0, 0, 0, 3), "severity": 2, "message": "elsewhere"}],
            }}]},
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "diagnostics");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 8}),
    );
    let asked = run(&mut engine, "lsp.code_actions", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    let actions = got["result"]["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0]["title"], "Define it");
    assert_eq!(actions[0]["preferred"], true);
    assert_eq!(
        actions[0]["edit"]["files"][0]["path"],
        project.path("a.demo")
    );
    assert_eq!(
        actions[1]["command"],
        json!({"command": "demo.run", "arguments": [1]})
    );
    // Each says whose it is, so that it can be run.
    assert!(actions[1]["server"].is_u64(), "{}", actions[1]);
    let sent = project.sent_of("textDocument/codeAction", 1);
    assert_eq!(sent[0]["params"]["range"], range(1, 8, 1, 8));
    assert_eq!(
        sent[0]["params"]["context"]["diagnostics"],
        json!([wrong]),
        "what is wrong at the caret, as the server said it, and not what is wrong elsewhere"
    );
}

#[test]
fn a_command_is_run_by_the_server_it_came_from() {
    let project = answering(
        json!({"executeCommandProvider": {"commands": ["demo.run"]}}),
        "workspace/executeCommand",
        Value::Null,
    );
    let (mut engine, _) = project.engine();
    let (_, _) = project.open(&mut engine, "a.demo");
    let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
    let asked = run(
        &mut engine,
        "lsp.execute",
        json!({"server": server, "command": "demo.run", "arguments": [1, "two"]}),
    );
    let got = answer(&mut engine, &asked);
    assert_eq!(got["what"], "execute");
    assert!(got.get("error").is_none(), "{got}");
    let sent = project.sent_of("workspace/executeCommand", 1);
    assert_eq!(
        sent[0]["params"],
        json!({"command": "demo.run", "arguments": [1, "two"]})
    );
}

#[test]
fn formatting_changes_the_document_as_one_step() {
    let project = answering(
        json!({"documentFormattingProvider": true}),
        "textDocument/formatting",
        json!([
            {"range": range(0, 3, 0, 4), "newText": "  "},
            {"range": range(1, 0, 1, 0), "newText": "    "},
        ]),
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.format", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert_eq!(got["result"], json!({"applied": true, "edits": 2}));
    assert_eq!(
        text_of(&mut engine, doc),
        "let  total = 1\n    print(total)\n"
    );
    run(&mut engine, "edit.undo", json!({"view": view}));
    assert_eq!(text_of(&mut engine, doc), A);
    let sent = project.sent_of("textDocument/formatting", 1);
    assert_eq!(
        sent[0]["params"]["options"],
        json!({"tabSize": 4, "insertSpaces": true})
    );
}

#[test]
fn formatting_that_answers_after_more_typing_is_not_applied() {
    let project = Project::new(
        json!({
            "capabilities": {"documentFormattingProvider": true},
            "replies": {"textDocument/formatting": {"delay_ms": 150, "result": [
                {"range": range(0, 0, 0, 3), "newText": "LET"},
            ]}},
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.format", json!({"view": view}));
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x"}),
    );
    let got = answer(&mut engine, &asked);
    assert_eq!(got["result"]["applied"], false);
    assert_eq!(text_of(&mut engine, doc), format!("x{A}"));
}

#[test]
fn a_call_hierarchy_starts_from_a_function_and_is_followed_both_ways() {
    let item = json!({
        "name": "total", "kind": 12, "uri": "$uri",
        "range": range(0, 0, 0, 13), "selectionRange": range(0, 4, 0, 9), "data": 7,
    });
    let caller = json!({
        "name": "main", "kind": 12, "uri": "$root/b.demo",
        "range": range(0, 0, 0, 5), "selectionRange": range(0, 0, 0, 5),
    });
    let project = Project::new(
        json!({
            "capabilities": {"callHierarchyProvider": true},
            "replies": {
                "textDocument/prepareCallHierarchy": {"result": [item]},
                "callHierarchy/incomingCalls": {"result": [{"from": caller, "fromRanges": [range(0, 2, 0, 4)]}]},
                "callHierarchy/outgoingCalls": {"result": [{"to": caller, "fromRanges": []}]},
            },
        }),
        &[("a.demo", A), ("b.demo", "other\n")],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.call_hierarchy", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    let items = got["result"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], "total");
    assert_eq!(items[0]["kind"], "function");
    assert_eq!(items[0]["path"], project.path("a.demo"));
    assert_eq!(
        (&items[0]["line"], &items[0]["column"]),
        (&json!(0), &json!(4))
    );
    let server = items[0]["server"].clone();
    assert!(server.is_u64(), "{}", items[0]);

    let asked = run(
        &mut engine,
        "lsp.incoming_calls",
        json!({"server": server, "item": items[0]["raw"]}),
    );
    let got = answer(&mut engine, &asked);
    let calls = got["result"]["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["item"]["name"], "main");
    assert_eq!(calls[0]["item"]["path"], project.path("b.demo"));
    assert_eq!(calls[0]["item"]["server"], server);
    assert_eq!(
        calls[0]["sites"],
        json!([{"line": 0, "column": 2, "end_line": 0, "end_column": 4}])
    );
    // The server is handed back the item whole, with what it kept in it.
    let sent = project.sent_of("callHierarchy/incomingCalls", 1);
    assert_eq!(sent[0]["params"]["item"]["data"], 7);
    assert_eq!(sent[0]["params"]["item"]["uri"], project.uri("a.demo"));

    let asked = run(
        &mut engine,
        "lsp.outgoing_calls",
        json!({"server": server, "item": items[0]["raw"]}),
    );
    let got = answer(&mut engine, &asked);
    assert_eq!(got["result"]["calls"][0]["item"]["name"], "main");
}

#[test]
fn what_a_server_said_it_cannot_do_is_not_asked_of_it() {
    let project = Project::new(json!({"capabilities": {}}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    for command in [
        "lsp.hover",
        "lsp.definition",
        "lsp.references",
        "lsp.completion",
        "lsp.signature_help",
        "lsp.code_actions",
        "lsp.format",
        "lsp.call_hierarchy",
    ] {
        let refused = engine
            .run(command, json!({"view": view}))
            .expect_err("it cannot");
        assert_eq!(refused.code, "unsupported", "{command}");
    }
    let refused = engine
        .run("lsp.rename", json!({"view": view, "name": "x"}))
        .expect_err("it cannot");
    assert_eq!(refused.code, "unsupported");
    let sent = project.sent(|message| message["method"] == "textDocument/didOpen");
    assert_eq!(
        methods(&sent),
        vec!["initialize", "initialized", "textDocument/didOpen"]
    );
}

#[test]
fn a_server_says_what_it_can_be_asked_once_it_has_said_what_it_can_do() {
    let project = Project::new(
        json!({"capabilities": {
            "hoverProvider": true,
            "definitionProvider": {"workDoneProgress": true},
            "referencesProvider": false,
            "callHierarchyProvider": true,
        }}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("a.demo")}),
    );
    let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(opened["server"]["can"], Value::Null, "not known yet");
    events_until(&mut engine, is_running);
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(
        status["servers"][0]["can"],
        json!([
            "hover",
            "definition",
            "call_hierarchy",
            "incoming_calls",
            "outgoing_calls"
        ])
    );
}

#[test]
fn a_server_says_which_keys_it_wants_to_hear_of() {
    let project = Project::new(
        json!({"capabilities": {
            "completionProvider": {"triggerCharacters": [":", ">", 7]},
            "signatureHelpProvider": {"triggerCharacters": ["<"], "retriggerCharacters": [";"]},
        }}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path("a.demo")}),
    );
    let opened = run(&mut engine, "lsp.open", json!({"doc": info["id"]}));
    assert_eq!(opened["server"]["triggers"], Value::Null, "not known yet");
    events_until(&mut engine, is_running);
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(
        status["servers"][0]["triggers"],
        json!({"completion": [":", ">"], "signature": ["<"], "signature_again": [";"]}),
        "what is not a string is not a key"
    );

    // One that names none names none; what to do then is the shell's.
    let project = Project::new(
        json!({"capabilities": {"completionProvider": {}}}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(
        status["servers"][0]["triggers"],
        json!({"completion": [], "signature": [], "signature_again": []})
    );
}

#[test]
fn a_refusal_from_the_server_is_an_answer_that_says_why() {
    let project = Project::new(
        json!({
            "capabilities": {"hoverProvider": true},
            "replies": {"textDocument/hover": {"error": {"code": -32603, "message": "it broke"}}},
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert_eq!(got["error"], "it broke");
    assert!(got.get("result").is_none());
}

#[test]
fn a_request_can_be_called_off_and_one_that_takes_too_long_is() {
    let project = Project::new(
        json!({
            "capabilities": {"hoverProvider": true, "definitionProvider": true},
            "replies": {
                "textDocument/hover": {"silent": true},
                "textDocument/definition": {"result": null},
            },
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    // Called off: the server is told, and there is never an answer.
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    run(
        &mut engine,
        "lsp.cancel",
        json!({"request": asked["request"]}),
    );
    let after = run(&mut engine, "lsp.definition", json!({"view": view}));
    answer(&mut engine, &after);
    let sent = project.sent_of("$/cancelRequest", 1);
    assert_eq!(sent.len(), 1);
    // Too long: answered with that, and the server is told to stop.
    run(&mut engine, "lsp.configure", json!({"timeout_ms": 60}));
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert!(
        got["error"].as_str().unwrap_or("").contains("too long"),
        "{got}"
    );
    assert_eq!(project.sent_of("$/cancelRequest", 2).len(), 2);
}

// MARK: What is wrong

fn publishing(diagnostics: Value) -> Value {
    json!({"notify": "textDocument/publishDiagnostics", "params": {
        "uri": "$uri", "version": "$version", "diagnostics": diagnostics,
    }})
}

#[test]
fn what_a_server_finds_wrong_is_an_event_and_can_be_asked_for() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [publishing(json!([
            {"range": range(1, 6, 1, 11), "severity": 1, "message": "undefined name", "source": "demo", "code": "E1"},
            {"range": range(0, 0, 0, 3), "severity": 2, "message": "prefer const"},
        ]))]}}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    let events = events_until(&mut engine, |event| event["type"] == "diagnostics");
    assert_eq!(
        *events.last().unwrap(),
        json!({
            "type": "diagnostics",
            "path": project.path("a.demo"),
            "doc": doc,
            "errors": 1,
            "warnings": 1,
        })
    );
    let found = run(&mut engine, "lsp.diagnostics", json!({"doc": doc}));
    assert_eq!(
        found["diagnostics"],
        json!([
            // In the order of the text.
            {"line": 0, "column": 0, "end_line": 0, "end_column": 3,
             "severity": "warning", "message": "prefer const", "source": null, "code": null},
            {"line": 1, "column": 6, "end_line": 1, "end_column": 11,
             "severity": "error", "message": "undefined name", "source": "demo", "code": "E1"},
        ])
    );
}

#[test]
fn what_is_wrong_stays_on_its_text_as_more_is_typed() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [publishing(json!([
            {"range": range(1, 6, 1, 11), "severity": 1, "message": "undefined name"},
        ]))]}}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "diagnostics");
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "// one\n// two\n"}),
    );
    let found = run(&mut engine, "lsp.diagnostics", json!({"doc": doc}));
    assert_eq!(found["diagnostics"][0]["line"], 3);
    assert_eq!(found["diagnostics"][0]["column"], 6);
    assert_eq!(found["diagnostics"][0]["end_column"], 11);
}

#[test]
fn what_is_wrong_is_replaced_when_the_server_says_again_and_gone_when_it_says_nothing() {
    let project = Project::new(
        json!({"after": {
            "textDocument/didOpen": [publishing(json!([
                {"range": range(0, 0, 0, 3), "severity": 1, "message": "first"},
            ]))],
            "textDocument/didChange": [publishing(json!([]))],
        }}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "diagnostics");
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x"}),
    );
    run(&mut engine, "lsp.poll", json!({}));
    let events = events_until(&mut engine, |event| event["type"] == "diagnostics");
    assert_eq!(events.last().unwrap()["errors"], 0);
    assert_eq!(
        run(&mut engine, "lsp.diagnostics", json!({"doc": doc}))["diagnostics"],
        json!([])
    );
}

#[test]
fn what_was_found_wrong_in_text_since_changed_is_not_believed() {
    // The server answers the change with what it found in the first
    // version, as a slow one does.
    let project = Project::new(
        json!({"after": {
            "textDocument/didOpen": [publishing(json!([
                {"range": range(1, 6, 1, 11), "severity": 1, "message": "current"},
            ]))],
            "textDocument/didChange": [{"notify": "textDocument/publishDiagnostics", "params": {
                "uri": "$uri", "version": 1,
                "diagnostics": [{"range": range(0, 0, 0, 1), "severity": 1, "message": "stale"}],
            }}, {"notify": "demo/done", "params": null}],
        }}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "diagnostics");
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "\n"}),
    );
    run(&mut engine, "lsp.poll", json!({}));
    // Something the server sends after it, so that it is known to have
    // been taken in.
    let asked = run(&mut engine, "lsp.diagnostics", json!({"doc": doc}));
    let _ = asked;
    let deadline = Instant::now() + Duration::from_secs(2);
    while project.sent_of("textDocument/didChange", 1).is_empty() && Instant::now() < deadline {}
    thread::sleep(Duration::from_millis(100));
    run(&mut engine, "lsp.poll", json!({}));
    let found = run(&mut engine, "lsp.diagnostics", json!({"doc": doc}));
    assert_eq!(
        found["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|found| found["message"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["current"]
    );
    assert_eq!(found["diagnostics"][0]["line"], 2, "carried down a line");
}

#[test]
fn what_is_wrong_in_files_that_are_not_open_is_listed_with_the_rest() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [
            publishing(json!([{"range": range(0, 0, 0, 3), "severity": 2, "message": "here"}])),
            {"notify": "textDocument/publishDiagnostics", "params": {
                "uri": "$root/b.demo",
                "diagnostics": [{"range": range(0, 0, 0, 5), "severity": 1, "message": "there"}],
            }},
        ]}}),
        &[("a.demo", A), ("b.demo", "other\n")],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    let events = events_until(&mut engine, |event| {
        event["type"] == "diagnostics" && event["path"] == project.path("b.demo")
    });
    assert_eq!(events.last().unwrap()["doc"], Value::Null);
    let problems = run(&mut engine, "lsp.problems", json!({}));
    assert_eq!(
        problems["files"],
        json!([
            {"path": project.path("a.demo"), "doc": doc, "errors": 0, "warnings": 1, "diagnostics": [
                {"line": 0, "column": 0, "end_line": 0, "end_column": 3,
                 "severity": "warning", "message": "here", "source": null, "code": null},
            ]},
            {"path": project.path("b.demo"), "doc": null, "errors": 1, "warnings": 0, "diagnostics": [
                {"line": 0, "column": 0, "end_line": 0, "end_column": 5,
                 "severity": "error", "message": "there", "source": null, "code": null},
            ]},
        ])
    );
}

// MARK: Changes from outside

#[test]
fn an_edit_across_files_changes_what_is_open_in_place_and_what_is_not_on_disk() {
    let project = Project::new(json!({}), &[("a.demo", A), ("b.demo", "total here\n")]);
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    let applied = run(
        &mut engine,
        "lsp.apply",
        json!({"edit": {"files": [
            {"path": project.path("a.demo"), "edits": [
                {"line": 0, "column": 4, "end_line": 0, "end_column": 9, "text": "sum"},
                {"line": 1, "column": 6, "end_line": 1, "end_column": 11, "text": "sum"},
            ]},
            {"path": project.path("b.demo"), "edits": [
                {"line": 0, "column": 0, "end_line": 0, "end_column": 5, "text": "sum"},
            ]},
        ]}}),
    );
    assert_eq!(
        applied,
        json!({"changed": [doc], "written": [project.path("b.demo")], "failed": []})
    );
    assert_eq!(text_of(&mut engine, doc), "let sum = 1\nprint(sum)\n");
    // Open, so not saved for you; and one step to take back.
    assert_eq!(fs::read_to_string(project.path("a.demo")).unwrap(), A);
    assert_eq!(
        fs::read_to_string(project.path("b.demo")).unwrap(),
        "sum here\n"
    );
    run(&mut engine, "edit.undo", json!({"view": view}));
    assert_eq!(text_of(&mut engine, doc), A);
}

#[test]
fn an_edit_is_placed_as_the_editor_counts_columns() {
    // Before the name: two letters outside the basic plane, four units.
    let project = Project::new(json!({}), &[("a.demo", "\u{1d4d0}\u{1d4d1} name\n")]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    run(
        &mut engine,
        "lsp.apply",
        json!({"edit": {"files": [{"path": project.path("a.demo"), "edits": [
            {"line": 0, "column": 5, "end_line": 0, "end_column": 9, "text": "other"},
        ]}]}}),
    );
    assert_eq!(text_of(&mut engine, doc), "\u{1d4d0}\u{1d4d1} other\n");
}

#[test]
fn an_edit_that_cannot_be_made_says_so_and_the_rest_is_made() {
    let project = Project::new(json!({}), &[("a.demo", A), ("b.demo", "total here\n")]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    let applied = run(
        &mut engine,
        "lsp.apply",
        json!({"edit": {"files": [
            // Two changes that run into each other.
            {"path": project.path("a.demo"), "edits": [
                {"line": 0, "column": 0, "end_line": 0, "end_column": 6, "text": "x"},
                {"line": 0, "column": 4, "end_line": 0, "end_column": 9, "text": "y"},
            ]},
            {"path": project.path("gone.demo"), "edits": [
                {"line": 0, "column": 0, "end_line": 0, "end_column": 1, "text": "z"},
            ]},
            {"path": project.path("b.demo"), "edits": [
                {"line": 0, "column": 0, "end_line": 0, "end_column": 5, "text": "sum"},
            ]},
        ]}}),
    );
    assert_eq!(applied["changed"], json!([]));
    assert_eq!(applied["written"], json!([project.path("b.demo")]));
    let failed = applied["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2);
    assert_eq!(failed[0]["path"], project.path("a.demo"));
    assert_eq!(failed[1]["path"], project.path("gone.demo"));
    assert_eq!(text_of(&mut engine, doc), A);
}

// MARK: Changes to files themselves

/// An edit that does `operations`, each before any text is changed
/// unless it says otherwise, and changes `files`.
fn edit_of(operations: Value, files: Value) -> Value {
    json!({"edit": {"operations": operations, "files": files}})
}

/// A change that puts `text` at the start of the file at `path`.
fn put(path: &str, text: &str) -> Value {
    json!({"path": path, "edits": [{"line": 0, "column": 0, "end_line": 0, "end_column": 0, "text": text}]})
}

#[test]
fn an_edit_may_make_a_file_and_write_in_it() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let made = project.path("deep/er/new.demo");
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            json!([{"kind": "create", "path": made}]),
            json!([put(&made, "fresh\n")]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(applied["created"], json!([made]));
    assert_eq!(applied["written"], json!([made]));
    assert!(applied.get("asked").is_none(), "nothing is lost: {applied}");
    assert_eq!(fs::read_to_string(&made).unwrap(), "fresh\n");
}

#[test]
fn a_file_is_not_made_where_one_is_unless_the_edit_says_what_to_do() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let there = project.path("a.demo");
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(json!([{"kind": "create", "path": there}]), json!([])),
    );
    assert_eq!(applied["failed"][0]["path"], json!(there));
    assert!(
        applied["failed"][0]["why"]
            .as_str()
            .unwrap()
            .contains("already"),
        "{applied}"
    );
    assert_eq!(fs::read_to_string(&there).unwrap(), A);
    // Told to leave what is there, it does, and that is no failure.
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            json!([{"kind": "create", "path": there, "ignore_if_exists": true}]),
            json!([]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert!(applied.get("created").is_none(), "{applied}");
    assert!(applied.get("asked").is_none(), "{applied}");
    assert_eq!(fs::read_to_string(&there).unwrap(), A);
}

#[test]
fn making_a_file_over_one_that_is_there_is_asked_about_first() {
    let project = Project::new(json!({}), &[("a.demo", A), ("b.demo", "other\n")]);
    let (mut engine, _) = project.engine();
    let there = project.path("a.demo");
    // Overwriting wins over leaving alone, as the protocol says.
    let edit = edit_of(
        json!([{"kind": "create", "path": there, "overwrite": true, "ignore_if_exists": true}]),
        json!([put(&project.path("b.demo"), "x")]),
    );
    let applied = run(&mut engine, "lsp.apply", edit.clone());
    let asked = &applied["asked"];
    assert!(
        asked["message"].as_str().unwrap().contains("a.demo"),
        "{applied}"
    );
    assert!(
        asked["detail"].as_str().unwrap().contains(&there),
        "{applied}"
    );
    // Asking changed nothing, in that file or any other.
    assert_eq!(applied["written"], json!([]));
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(fs::read_to_string(&there).unwrap(), A);
    assert_eq!(
        fs::read_to_string(project.path("b.demo")).unwrap(),
        "other\n"
    );
    // Told it was asked about, it is done.
    let mut confirmed = edit;
    confirmed["confirmed"] = json!(true);
    let applied = run(&mut engine, "lsp.apply", confirmed);
    assert!(applied.get("asked").is_none(), "{applied}");
    assert_eq!(applied["created"], json!([there]));
    assert_eq!(fs::read_to_string(&there).unwrap(), "");
    assert_eq!(
        fs::read_to_string(project.path("b.demo")).unwrap(),
        "xother\n"
    );
}

#[test]
fn an_edit_may_rename_a_file_and_an_open_document_goes_with_it() {
    let project = Project::new(json!({}), &[("a.demo", A), ("b.demo", "other\n")]);
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    // Typed and not saved: it is still there after.
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "// typed\n"}),
    );
    let (from, to) = (project.path("a.demo"), project.path("sub/renamed.demo"));
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            json!([{"kind": "rename", "path": from, "to": to}]),
            // What follows is to the file by its new name: the open
            // document, not the file on disk.
            json!([put(&to, "// edited\n")]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(
        applied["renamed"],
        json!([{"from": from, "to": to, "doc": doc}])
    );
    assert_eq!(applied["changed"], json!([doc]));
    assert_eq!(applied["written"], json!([]));
    assert!(applied.get("asked").is_none(), "{applied}");
    assert!(!Path::new(&from).exists());
    assert_eq!(fs::read_to_string(&to).unwrap(), A, "moved as it was saved");
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["path"], json!(to));
    assert_eq!(info["name"], "renamed.demo");
    assert_eq!(info["dirty"], true);
    assert_eq!(info["disk"], "unchanged");
    assert_eq!(
        text_of(&mut engine, doc),
        format!("// edited\n// typed\n{A}")
    );
    // Saving writes the file it is now.
    run(&mut engine, "doc.save", json!({"doc": doc}));
    assert_eq!(
        fs::read_to_string(&to).unwrap(),
        format!("// edited\n// typed\n{A}")
    );
    assert!(!Path::new(&from).exists());
    // Opening the new name finds the same document.
    let again = run(&mut engine, "doc.open", json!({"path": to}));
    assert_eq!(again["id"], json!(doc));
    // And its server is told one document closed and another opened.
    let opened = project.sent_of("textDocument/didOpen", 2);
    assert_eq!(opened.len(), 2);
    assert_eq!(
        opened[1]["params"]["textDocument"]["uri"],
        json!(project.uri("sub/renamed.demo"))
    );
    let closed = project.sent_of("textDocument/didClose", 1);
    assert_eq!(
        closed[0]["params"]["textDocument"]["uri"],
        json!(project.uri("a.demo"))
    );
}

#[test]
fn renaming_a_folder_takes_the_documents_open_in_it() {
    let project = Project::new(json!({}), &[("old/in/a.demo", A), ("b.demo", "other\n")]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "old/in/a.demo");
    let (outside, _) = project.open(&mut engine, "b.demo");
    let (from, to) = (project.path("old"), project.path("new"));
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            json!([{"kind": "rename", "path": from, "to": to}]),
            json!([]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(
        applied["renamed"],
        json!([{"from": project.path("old/in/a.demo"), "to": project.path("new/in/a.demo"), "doc": doc}])
    );
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["path"], json!(project.path("new/in/a.demo")));
    let info = run(&mut engine, "doc.info", json!({"doc": outside}));
    assert_eq!(info["path"], json!(project.path("b.demo")));
    assert_eq!(
        fs::read_to_string(project.path("new/in/a.demo")).unwrap(),
        A
    );
}

#[test]
fn a_file_is_not_renamed_onto_another_unless_the_edit_says_what_to_do() {
    let project = Project::new(json!({}), &[("a.demo", A), ("b.demo", "other\n")]);
    let (mut engine, _) = project.engine();
    let (from, to) = (project.path("a.demo"), project.path("b.demo"));
    let untouched = |why: &str| {
        assert_eq!(fs::read_to_string(&from).unwrap(), A, "{why}");
        assert_eq!(fs::read_to_string(&to).unwrap(), "other\n", "{why}");
    };
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            json!([{"kind": "rename", "path": from, "to": to}]),
            json!([]),
        ),
    );
    assert_eq!(applied["failed"].as_array().unwrap().len(), 1, "{applied}");
    assert!(applied.get("renamed").is_none(), "{applied}");
    untouched("refused");
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            json!([{"kind": "rename", "path": from, "to": to, "ignore_if_exists": true}]),
            json!([]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert!(applied.get("renamed").is_none(), "{applied}");
    untouched("left alone");
    // Over the other is asked about first, and asking changes nothing.
    let over = edit_of(
        json!([{"kind": "rename", "path": from, "to": to, "overwrite": true}]),
        json!([]),
    );
    let applied = run(&mut engine, "lsp.apply", over.clone());
    assert!(
        applied["asked"]["message"]
            .as_str()
            .unwrap()
            .contains("b.demo"),
        "{applied}"
    );
    untouched("asked");
    let mut confirmed = over;
    confirmed["confirmed"] = json!(true);
    let applied = run(&mut engine, "lsp.apply", confirmed);
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(
        applied["renamed"],
        json!([{"from": from, "to": to, "doc": null}])
    );
    assert!(!Path::new(&from).exists());
    assert_eq!(fs::read_to_string(&to).unwrap(), A);
}

fn review_and_apply(engine: &mut Engine, edit: Value) -> Value {
    let question = run(engine, "lsp.apply", edit.clone());
    assert!(question.get("asked").is_some(), "{question}");
    run(engine, "lsp.apply", confirmed(edit))
}

/// A response to a review request.
fn confirmed(mut edit: Value) -> Value {
    edit["confirmed"] = json!(true);
    edit
}

#[test]
fn making_a_file_over_an_open_one_leaves_its_document_with_only_what_follows() {
    let project = Project::new(json!({}), &[("dest.demo", "old")]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "dest.demo");
    let dest = project.path("dest.demo");
    let applied = review_and_apply(
        &mut engine,
        edit_of(
            json!([{"kind": "create", "path": dest, "overwrite": true}]),
            json!([put(&dest, "X")]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(applied["created"], json!([dest]));
    assert_eq!(applied["changed"], json!([doc]));
    assert_eq!(applied["written"], json!([]));
    // The file was made anew, and the document is of it: what was in
    // the old one is not under what was written.
    assert_eq!(fs::read_to_string(&dest).unwrap(), "");
    assert_eq!(text_of(&mut engine, doc), "X");
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["path"], json!(dest));
    assert_eq!(info["dirty"], true);
    run(&mut engine, "doc.save", json!({"doc": doc}));
    assert_eq!(fs::read_to_string(&dest).unwrap(), "X");
}

#[test]
fn making_a_file_over_a_closed_one_writes_only_what_follows() {
    let project = Project::new(json!({}), &[("dest.demo", "old")]);
    let (mut engine, _) = project.engine();
    let dest = project.path("dest.demo");
    let applied = review_and_apply(
        &mut engine,
        edit_of(
            json!([{"kind": "create", "path": dest, "overwrite": true}]),
            json!([put(&dest, "X")]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(applied["created"], json!([dest]));
    assert_eq!(applied["written"], json!([dest]));
    assert_eq!(fs::read_to_string(&dest).unwrap(), "X");
}

#[test]
fn a_file_is_not_made_over_one_open_with_unsaved_changes() {
    let project = Project::new(json!({}), &[("dest.demo", "old")]);
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "dest.demo");
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "typed "}),
    );
    let dest = project.path("dest.demo");
    let applied = review_and_apply(
        &mut engine,
        edit_of(
            json!([{"kind": "create", "path": dest, "overwrite": true}]),
            json!([put(&dest, "X")]),
        ),
    );
    let failed = applied["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2, "{applied}");
    assert_eq!(failed[0]["path"], json!(dest));
    assert!(
        failed[0]["why"].as_str().unwrap().contains("not saved"),
        "{applied}"
    );
    assert!(applied.get("created").is_none(), "{applied}");
    assert_eq!(applied["changed"], json!([]));
    // Neither what was typed nor the file is lost.
    assert_eq!(fs::read_to_string(&dest).unwrap(), "old");
    assert_eq!(text_of(&mut engine, doc), "typed old");
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["dirty"], true);
}

#[test]
fn renaming_onto_an_open_file_leaves_its_document_with_what_was_moved_there() {
    let project = Project::new(
        json!({}),
        &[("src.demo", "source\n"), ("dest.demo", "old\n")],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "dest.demo");
    let (src, dest) = (project.path("src.demo"), project.path("dest.demo"));
    let applied = review_and_apply(
        &mut engine,
        edit_of(
            json!([{"kind": "rename", "path": src, "to": dest, "overwrite": true}]),
            json!([put(&dest, "X")]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(applied["changed"], json!([doc]));
    assert_eq!(applied["written"], json!([]));
    assert!(!Path::new(&src).exists());
    assert_eq!(fs::read_to_string(&dest).unwrap(), "source\n");
    assert_eq!(text_of(&mut engine, doc), "Xsource\n");
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["path"], json!(dest));
}

#[test]
fn renaming_an_open_file_onto_another_open_one_is_refused_and_each_keeps_its_own() {
    let project = Project::new(
        json!({}),
        &[("src.demo", "source\n"), ("dest.demo", "old\n")],
    );
    let (mut engine, _) = project.engine();
    let (moving, _) = project.open(&mut engine, "src.demo");
    let (staying, _) = project.open(&mut engine, "dest.demo");
    let (src, dest) = (project.path("src.demo"), project.path("dest.demo"));
    let applied = review_and_apply(
        &mut engine,
        edit_of(
            json!([{"kind": "rename", "path": src, "to": dest, "overwrite": true}]),
            json!([put(&dest, "X")]),
        ),
    );
    let failed = applied["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2, "{applied}");
    assert_eq!(failed[0]["path"], json!(src));
    assert!(
        failed[0]["why"].as_str().unwrap().contains("open"),
        "{applied}"
    );
    assert!(applied.get("renamed").is_none(), "{applied}");
    assert_eq!(applied["changed"], json!([]));
    assert_eq!(fs::read_to_string(&src).unwrap(), "source\n");
    assert_eq!(fs::read_to_string(&dest).unwrap(), "old\n");
    // One document to a path, as before.
    let info = run(&mut engine, "doc.info", json!({"doc": moving}));
    assert_eq!(info["path"], json!(src));
    let info = run(&mut engine, "doc.info", json!({"doc": staying}));
    assert_eq!(info["path"], json!(dest));
    assert_eq!(text_of(&mut engine, moving), "source\n");
    assert_eq!(text_of(&mut engine, staying), "old\n");
}

#[test]
fn renaming_onto_a_file_open_with_unsaved_changes_is_refused() {
    let project = Project::new(
        json!({}),
        &[("src.demo", "source\n"), ("dest.demo", "old\n")],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "dest.demo");
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "typed "}),
    );
    let (src, dest) = (project.path("src.demo"), project.path("dest.demo"));
    let applied = review_and_apply(
        &mut engine,
        edit_of(
            json!([{"kind": "rename", "path": src, "to": dest, "overwrite": true}]),
            json!([put(&dest, "X")]),
        ),
    );
    let failed = applied["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2, "{applied}");
    assert_eq!(failed[0]["path"], json!(src));
    assert!(
        failed[0]["why"].as_str().unwrap().contains("not saved"),
        "{applied}"
    );
    assert!(applied.get("renamed").is_none(), "{applied}");
    assert_eq!(fs::read_to_string(&src).unwrap(), "source\n");
    assert_eq!(fs::read_to_string(&dest).unwrap(), "old\n");
    assert_eq!(text_of(&mut engine, doc), "typed old\n");
    let info = run(&mut engine, "doc.info", json!({"doc": doc}));
    assert_eq!(info["path"], json!(dest));
    assert_eq!(info["dirty"], true);
}

#[cfg(unix)]
#[test]
fn moving_a_link_leaves_the_document_of_what_it_led_to_where_it_is() {
    let project = Project::new(
        json!({}),
        &[("src.demo", "source\n"), ("folder/in.demo", "inside\n")],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "src.demo");
    let (inside, _) = project.open(&mut engine, "folder/in.demo");
    let src = project.path("src.demo");
    // A link as written, relative or whole, to a file or a folder.
    let links = [
        ("relative.demo", PathBuf::from("src.demo")),
        ("whole.demo", PathBuf::from(&src)),
        ("folder-link", PathBuf::from("folder")),
    ];
    for (name, target) in &links {
        std::os::unix::fs::symlink(target, project.path(name)).unwrap();
        let (from, to) = (project.path(name), project.path(&format!("nested/{name}")));
        let applied = run(
            &mut engine,
            "lsp.apply",
            edit_of(
                json!([{"kind": "rename", "path": from, "to": to}]),
                json!([]),
            ),
        );
        assert_eq!(applied["failed"], json!([]), "{name}");
        assert_eq!(
            applied["renamed"],
            json!([{"from": from, "to": to, "doc": null}]),
            "{name}"
        );
        assert!(
            fs::symlink_metadata(&to).unwrap().file_type().is_symlink(),
            "{name}"
        );
        let info = run(&mut engine, "doc.info", json!({"doc": doc}));
        assert_eq!(info["path"], json!(src), "{name}");
        let info = run(&mut engine, "doc.info", json!({"doc": inside}));
        assert_eq!(
            info["path"],
            json!(project.path("folder/in.demo")),
            "{name}"
        );
    }
    assert_eq!(fs::read_to_string(&src).unwrap(), "source\n");
    assert_eq!(text_of(&mut engine, doc), "source\n");
}

#[test]
fn deleting_a_file_is_asked_about_first_and_asking_changes_nothing() {
    let project = Project::new(json!({}), &[("a.demo", A), ("b.demo", "other\n")]);
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    let gone = project.path("b.demo");
    let edit = edit_of(
        json!([{"kind": "delete", "path": gone, "before": 1}]),
        json!([put(&project.path("a.demo"), "x")]),
    );
    let applied = run(&mut engine, "lsp.apply", edit.clone());
    let asked = &applied["asked"];
    assert!(
        asked["message"].as_str().unwrap().contains("b.demo"),
        "{applied}"
    );
    assert!(
        asked["detail"].as_str().unwrap().contains(&gone),
        "{applied}"
    );
    assert!(
        asked["detail"]
            .as_str()
            .unwrap()
            .contains("cannot be undone"),
        "{applied}"
    );
    assert_eq!(applied["changed"], json!([]));
    assert_eq!(text_of(&mut engine, doc), A, "not even what it may do");
    assert_eq!(fs::read_to_string(&gone).unwrap(), "other\n");
    // Said to be no: still nothing.
    let mut refused = edit.clone();
    refused["confirmed"] = json!(false);
    let applied = run(&mut engine, "lsp.apply", refused);
    assert!(applied.get("asked").is_some());
    assert_eq!(fs::read_to_string(&gone).unwrap(), "other\n");
    let mut confirmed = edit;
    confirmed["confirmed"] = json!(true);
    let applied = run(&mut engine, "lsp.apply", confirmed);
    assert!(applied.get("asked").is_none(), "{applied}");
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(applied["deleted"], json!([gone]));
    assert_eq!(applied["changed"], json!([doc]));
    assert!(!Path::new(&gone).exists());
}

#[test]
fn a_folder_is_deleted_only_if_the_edit_says_with_what_is_in_it() {
    let project = Project::new(json!({}), &[("a.demo", A), ("old/in/b.demo", "other\n")]);
    let (mut engine, _) = project.engine();
    let folder = project.path("old");
    let applied = review_and_apply(
        &mut engine,
        json!({"edit": {"operations": [{"kind": "delete", "path": folder}], "files": []}}),
    );
    assert_eq!(applied["failed"].as_array().unwrap().len(), 1, "{applied}");
    assert!(Path::new(&project.path("old/in/b.demo")).exists());
    let applied = review_and_apply(
        &mut engine,
        json!({"edit": {
            "operations": [{"kind": "delete", "path": folder, "recursive": true}], "files": [],
        }}),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(applied["deleted"], json!([folder]));
    assert!(!Path::new(&folder).exists());
}

#[test]
fn deleting_what_is_not_there_fails_unless_the_edit_says_it_may_be_missing() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    let missing = project.path("never.demo");
    // Nothing would be lost, so nothing is asked.
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(json!([{"kind": "delete", "path": missing}]), json!([])),
    );
    assert!(applied.get("asked").is_none(), "{applied}");
    assert_eq!(applied["failed"][0]["path"], json!(missing));
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            json!([{"kind": "delete", "path": missing, "ignore_if_not_exists": true}]),
            json!([]),
        ),
    );
    assert_eq!(applied["failed"], json!([]));
    assert!(applied.get("deleted").is_none(), "{applied}");
}

#[test]
fn what_follows_something_that_could_not_be_done_to_a_file_is_not_done() {
    let project = Project::new(json!({}), &[("a.demo", A), ("b.demo", "other\n")]);
    let (mut engine, _) = project.engine();
    let (a, b) = (project.path("a.demo"), project.path("b.demo"));
    let applied = run(
        &mut engine,
        "lsp.apply",
        edit_of(
            // b is there already, so a is not renamed to it; and what
            // was to be written in it then is not written.
            json!([{"kind": "rename", "path": a, "to": b, "before": 1}]),
            json!([put(&a, "first "), put(&b, "second ")]),
        ),
    );
    assert_eq!(applied["written"], json!([a]), "what came before was made");
    let failed = applied["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2, "{applied}");
    assert_eq!(failed[1]["path"], json!(b));
    assert_eq!(fs::read_to_string(&a).unwrap(), format!("first {A}"));
    assert_eq!(fs::read_to_string(&b).unwrap(), "other\n");
}

#[test]
fn a_server_that_asks_to_delete_a_file_is_told_no_and_the_question_is_an_event() {
    let project = Project::new(
        json!({
            "capabilities": {"executeCommandProvider": {"commands": ["demo.tidy"]}},
            "replies": {"workspace/executeCommand": {"result": null}},
            "after": {"workspace/executeCommand": [{"request": "workspace/applyEdit", "params": {
                "label": "tidy",
                "edit": {"documentChanges": [
                    {"textDocument": {"uri": "$root/a.demo"}, "edits": [{"range": range(0, 0, 0, 3), "newText": "const"}]},
                    {"kind": "delete", "uri": "$root/b.demo"},
                ]},
            }}]},
        }),
        &[("a.demo", A), ("b.demo", "other\n")],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
    run(
        &mut engine,
        "lsp.execute",
        json!({"server": server, "command": "demo.tidy"}),
    );
    let events = events_until(&mut engine, |event| event["type"] == "edit_asked");
    let asked = events.last().unwrap();
    assert!(
        asked["message"].as_str().unwrap().contains("b.demo"),
        "{asked}"
    );
    assert_eq!(asked["label"], "tidy");
    // Nothing was done, not the part that loses nothing either.
    assert_eq!(text_of(&mut engine, doc), A);
    assert!(Path::new(&project.path("b.demo")).exists());
    let sent = project.sent(|message| message["result"].get("applied").is_some());
    let told = sent
        .iter()
        .find(|message| message["result"].get("applied").is_some())
        .expect("the server was answered");
    assert_eq!(told["result"]["applied"], false);
    assert!(told["result"]["failureReason"].is_string(), "{told}");
    // The edit comes with the question, to be made once that is
    // answered.
    let applied = run(
        &mut engine,
        "lsp.apply",
        json!({"edit": asked["edit"], "confirmed": true}),
    );
    assert_eq!(applied["failed"], json!([]));
    assert_eq!(text_of(&mut engine, doc), "const total = 1\nprint(total)\n");
    assert!(!Path::new(&project.path("b.demo")).exists());
}

#[test]
fn a_server_may_rename_a_file_and_the_event_says_which_document_went_with_it() {
    let project = Project::new(
        json!({
            "capabilities": {"executeCommandProvider": {"commands": ["demo.move"]}},
            "replies": {"workspace/executeCommand": {"result": null}},
            "after": {"workspace/executeCommand": [{"request": "workspace/applyEdit", "params": {
                "edit": {"documentChanges": [
                    {"kind": "rename", "oldUri": "$root/a.demo", "newUri": "$root/moved.demo"},
                ]},
            }}]},
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
    run(
        &mut engine,
        "lsp.execute",
        json!({"server": server, "command": "demo.move"}),
    );
    let events = events_until(&mut engine, |event| event["type"] == "edited");
    assert_eq!(
        events.last().unwrap()["renamed"],
        json!([{"from": project.path("a.demo"), "to": project.path("moved.demo"), "doc": doc}])
    );
    let sent = project.sent(|message| message["result"].get("applied").is_some());
    let told = sent
        .iter()
        .find(|message| message["result"].get("applied").is_some())
        .expect("the server was answered");
    assert_eq!(told["result"], json!({"applied": true}));
    assert!(Path::new(&project.path("moved.demo")).exists());
}

#[test]
fn a_server_may_ask_for_an_edit_and_is_told_whether_it_was_made() {
    let project = Project::new(
        json!({
            "capabilities": {"executeCommandProvider": {"commands": ["demo.fix"]}},
            "replies": {"workspace/executeCommand": {"result": null}},
            "after": {"workspace/executeCommand": [{"request": "workspace/applyEdit", "params": {
                "label": "fix",
                "edit": {"changes": {"$root/a.demo": [{"range": range(0, 0, 0, 3), "newText": "const"}]}},
            }}]},
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
    run(
        &mut engine,
        "lsp.execute",
        json!({"server": server, "command": "demo.fix"}),
    );
    let events = events_until(&mut engine, |event| event["type"] == "edited");
    assert_eq!(
        *events.last().unwrap(),
        json!({"type": "edited", "changed": [doc], "written": []})
    );
    assert_eq!(text_of(&mut engine, doc), "const total = 1\nprint(total)\n");
    let sent = project.sent(|message| message["result"].get("applied").is_some());
    let told = sent
        .iter()
        .find(|message| message["result"].get("applied").is_some())
        .expect("the server was answered");
    assert_eq!(told["result"], json!({"applied": true}));
}

#[test]
fn what_else_a_server_asks_is_answered_so_that_it_is_not_left_waiting() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [
            {"request": "workspace/configuration", "params": {"items": [{"section": "a"}, {"section": "b"}]}},
            {"request": "client/registerCapability", "params": {"registrations": []}},
            {"request": "window/workDoneProgress/create", "params": {"token": "t"}},
            {"request": "demo/unheardOf", "params": null},
        ]}}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    // Anything that takes in what the server has sent.
    let deadline = Instant::now() + Duration::from_secs(2);
    let answers = loop {
        run(&mut engine, "lsp.poll", json!({}));
        let answers: Vec<Value> = project
            .log()
            .into_iter()
            .filter(|message| message.get("method").is_none())
            .collect();
        if answers.len() >= 4 || Instant::now() >= deadline {
            break answers;
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(answers.len(), 4, "{answers:?}");
    // In the order they were asked: no settings for either section;
    // yes; yes; and no such thing.
    assert_eq!(answers[0]["result"], json!([null, null]));
    assert_eq!(answers[1]["result"], Value::Null);
    assert!(answers[1].get("error").is_none());
    assert!(answers[2].get("error").is_none());
    assert_eq!(answers[3]["error"]["code"], -32601);
    let _ = doc;
}

#[test]
fn what_a_server_says_to_the_person_and_how_far_it_has_got_are_events() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [
            {"notify": "window/showMessage", "params": {"type": 2, "message": "no config found"}},
            {"notify": "window/logMessage", "params": {"type": 4, "message": "chatter"}},
            {"notify": "$/progress", "params": {"token": "t", "value": {"kind": "begin", "title": "Indexing", "percentage": 0}}},
            {"notify": "$/progress", "params": {"token": "t", "value": {"kind": "report", "message": "3/10", "percentage": 30}}},
            {"notify": "$/progress", "params": {"token": "t", "value": {"kind": "end"}}},
        ]}}),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    project.open(&mut engine, "a.demo");
    let events = events_until(&mut engine, |event| {
        event["type"] == "progress" && event["title"].is_null()
    });
    let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
    let of_kind = |kind: &str| -> Vec<&Value> {
        events
            .iter()
            .filter(|event| event["type"] == kind)
            .collect()
    };
    assert_eq!(
        of_kind("message"),
        vec![
            &json!({"type": "message", "server": server, "level": "warning", "text": "no config found"})
        ],
        "what it says to the person, and not what it says to its log"
    );
    assert_eq!(
        of_kind("progress"),
        vec![
            &json!({"type": "progress", "server": server, "title": "Indexing", "message": null, "percent": 0}),
            &json!({"type": "progress", "server": server, "title": "Indexing", "message": "3/10", "percent": 30}),
            &json!({"type": "progress", "server": server, "title": null, "message": null, "percent": null}),
        ]
    );
}

// MARK: Ending

/// Every event that arrives in the next `long`.
fn events_for(engine: &mut Engine, long: Duration) -> Vec<Value> {
    let deadline = Instant::now() + long;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        let waited = run(
            engine,
            "lsp.wait",
            json!({"timeout_ms": left.as_millis() as u64}),
        );
        seen.extend(waited["events"].as_array().cloned().unwrap_or_default());
    }
    seen
}

fn is_server(event: &Value, state: &str) -> bool {
    event["type"] == "server" && event["state"] == state
}

#[test]
fn a_server_that_dies_is_started_again_and_shown_what_was_open() {
    let project = Project::new(
        json!({
            "capabilities": {"hoverProvider": true},
            "stderr": "demo: cannot go on",
            "replies": {"textDocument/hover": {"exit": 7}},
        }),
        &[("a.demo", A), ("b.demo", "b\n")],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    project.open(&mut engine, "b.demo");
    events_until(&mut engine, is_running);
    let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    let events = events_until(&mut engine, |event| is_server(event, "starting"));
    // Why it went is said, and that it is being started again.
    let going = events.last().unwrap();
    assert_eq!(going["id"], server);
    let why = going["message"].as_str().unwrap();
    assert!(why.contains("status 7"), "{going}");
    assert!(why.contains("demo: cannot go on"), "{going}");
    // What it had been asked is answered, with that.
    assert!(
        events.iter().any(|event| event["type"] == "answer"
            && event["request"] == asked["request"]
            && event["error"].is_string()),
        "{events:?}"
    );
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"][0]["state"], "starting");
    // Until it is back, it cannot be asked; what is typed meanwhile
    // is in what it is shown when it is.
    let refused = engine
        .run("lsp.hover", json!({"view": view}))
        .expect_err("it is not back yet");
    assert_eq!(refused.code, "no_server");
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x"}),
    );

    let events = events_until(&mut engine, is_running);
    assert_eq!(
        events.last().unwrap()["id"],
        server,
        "the same server, again"
    );
    assert!(
        !events.iter().any(|event| is_server(event, "failed")),
        "{events:?}"
    );
    let opened = project.sent_of("textDocument/didOpen", 4);
    let log = project.log();
    assert_eq!(
        methods(&log)
            .iter()
            .filter(|&&method| method == "initialize")
            .count(),
        2
    );
    let again: Vec<(&Value, &Value, &Value)> = opened[2..]
        .iter()
        .map(|message| {
            let shown = &message["params"]["textDocument"];
            (&shown["uri"], &shown["version"], &shown["text"])
        })
        .collect();
    assert_eq!(
        again,
        vec![
            (
                &json!(project.uri("a.demo")),
                &json!(1),
                &json!(format!("x{A}"))
            ),
            (&json!(project.uri("b.demo")), &json!(1), &json!("b\n")),
        ]
    );
    // And it is told what is typed from there.
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "y"}),
    );
    run(&mut engine, "lsp.poll", json!({}));
    let changes = project.sent_of("textDocument/didChange", 1);
    assert_eq!(changes[0]["params"]["textDocument"]["version"], 2);
    assert_eq!(text_of(&mut engine, doc), format!("xy{A}"));
}

#[test]
fn a_server_that_keeps_dying_is_given_up_on_and_that_is_said_once() {
    let project = Project::new(
        json!({
            "capabilities": {"hoverProvider": true},
            "stderr": "demo: cannot go on",
            "after": {"initialized": [{"exit": 7}]},
        }),
        &[("a.demo", A)],
    );
    let (mut engine, _) = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !events.iter().any(|event| is_server(event, "failed")) {
        assert!(
            Instant::now() < deadline,
            "it was never given up on: {events:?}"
        );
        events.extend(events_for(&mut engine, Duration::from_millis(100)));
    }
    // Nothing more comes of it.
    events.extend(events_for(&mut engine, Duration::from_millis(1500)));
    let starting = events
        .iter()
        .filter(|event| is_server(event, "starting"))
        .count();
    let failed: Vec<&Value> = events
        .iter()
        .filter(|event| is_server(event, "failed"))
        .collect();
    assert_eq!(starting, 3, "started again three times: {events:?}");
    assert_eq!(failed.len(), 1, "given up on once: {events:?}");
    assert!(
        failed[0]["message"]
            .as_str()
            .unwrap()
            .starts_with("the server exited with status 7"),
        "{}",
        failed[0]
    );
    let started = methods(&project.log())
        .iter()
        .filter(|&&method| method == "initialize")
        .count();
    assert_eq!(started, 4);
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"][0]["state"], "failed");
    let refused = engine
        .run("lsp.hover", json!({"view": view}))
        .expect_err("it is gone");
    assert_eq!(refused.code, "no_server");

    // Started again by hand, it is shown what is open, and answers.
    project.write_script(&json!({
        "capabilities": {"hoverProvider": true},
        "replies": {"textDocument/hover": {"result": {"contents": "back"}}},
    }));
    let server = status["servers"][0]["id"].clone();
    run(&mut engine, "lsp.restart", json!({"server": server}));
    events_until(&mut engine, is_running);
    // (Each start before died before it could be shown anything.)
    let opened = project.sent_of("textDocument/didOpen", 1);
    assert_eq!(opened.len(), 1);
    assert_eq!(
        opened[0]["params"]["textDocument"]["uri"],
        project.uri("a.demo")
    );
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert!(got.get("error").is_none(), "{got}");
}

#[test]
fn a_server_drift_lets_go_of_is_not_started_again() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    run(&mut engine, "lsp.stop", json!({}));
    let events = events_for(&mut engine, Duration::from_millis(800));
    assert_eq!(events, Vec::<Value>::new());
    let started = methods(&project.log())
        .iter()
        .filter(|&&method| method == "initialize")
        .count();
    assert_eq!(started, 1);

    // Nor one started again by hand: the one let go stays gone.
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    run(&mut engine, "lsp.restart", json!({}));
    events_until(&mut engine, is_running);
    let events = events_for(&mut engine, Duration::from_millis(800));
    assert_eq!(events, Vec::<Value>::new());
    let started = methods(&project.log())
        .iter()
        .filter(|&&method| method == "initialize")
        .count();
    assert_eq!(started, 3);
    assert_eq!(
        run(&mut engine, "lsp.status", json!({}))["servers"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn stopping_a_server_says_goodbye_and_closing_its_folder_stops_it() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, workspace) = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    run(&mut engine, "lsp.stop", json!({}));
    let sent = project.sent(|message| message["method"] == "exit");
    assert_eq!(methods(&sent)[3..], ["shutdown", "exit"]);
    assert_eq!(
        run(&mut engine, "lsp.status", json!({}))["servers"],
        json!([])
    );

    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, workspace_two) = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    run(
        &mut engine,
        "workspace.close",
        json!({"workspace": workspace_two}),
    );
    let sent = project.sent(|message| message["method"] == "exit");
    assert!(methods(&sent).contains(&"exit"), "{sent:?}");
    let _ = workspace;
}

#[test]
fn an_engine_that_goes_takes_its_servers_with_it() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    {
        let (mut engine, _) = project.engine();
        project.open(&mut engine, "a.demo");
        events_until(&mut engine, is_running);
    }
    let sent = project.sent(|message| message["method"] == "exit");
    assert!(methods(&sent).contains(&"exit"), "{sent:?}");
}

// MARK: Refusals

#[test]
fn a_request_about_nothing_is_refused() {
    let mut engine = Engine::new();
    for command in ["lsp.open", "lsp.hover", "lsp.diagnostics"] {
        let refused = engine
            .run(command, json!({"doc": 99}))
            .expect_err("no such document");
        assert_eq!(refused.code, "no_such_document", "{command}");
    }
    let refused = engine
        .run("lsp.execute", json!({"server": 99, "command": "x"}))
        .expect_err("no such server");
    assert_eq!(refused.code, "no_server");
    assert_eq!(
        run(&mut engine, "lsp.poll", json!({})),
        json!({"events": []})
    );
}

#[test]
fn a_server_is_given_the_settings_its_pack_keeps_for_it() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [
            {"request": "workspace/configuration", "params": {"items": [
                {"section": "demo"},
                {"section": "demo.analysis.mode"},
                {"section": "other"},
                {},
            ]}},
        ]}}),
        &[("a.demo", A)],
    );
    let pack = project.top.join("packs/demo/language.toml");
    let mut text = fs::read_to_string(&pack).unwrap();
    text.push_str("\n[lsp.servers.settings.demo]\nstrict = true\n\n[lsp.servers.settings.demo.analysis]\nmode = \"all\"\n");
    fs::write(&pack, text).unwrap();
    let (mut engine, _) = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    let whole = json!({"demo": {"strict": true, "analysis": {"mode": "all"}}});
    // When it starts, as its options.
    let started = project.sent_of("initialize", 1);
    assert_eq!(started[0]["params"]["initializationOptions"], whole);
    // And when it asks, by section; all of them for no section.
    let deadline = Instant::now() + Duration::from_secs(2);
    let answer = loop {
        run(&mut engine, "lsp.poll", json!({}));
        let answer = project
            .log()
            .into_iter()
            .find(|message| message.get("method").is_none() && message["result"].is_array());
        if answer.is_some() || Instant::now() >= deadline {
            break answer;
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(
        answer.expect("the server was answered")["result"],
        json!([whole["demo"], "all", null, whole])
    );
}

#[test]
fn a_server_with_no_settings_is_started_with_no_options() {
    let project = Project::new(json!({}), &[("a.demo", A)]);
    let (mut engine, _) = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    let started = project.sent_of("initialize", 1);
    assert!(started[0]["params"].get("initializationOptions").is_none());
}

#[test]
fn server_edits_must_match_the_version_shown_to_the_sender() {
    for (version, allowed) in [(json!(1), false), (json!(2), true), (Value::Null, true)] {
        let project = Project::new(
            json!({
                "capabilities":{"hoverProvider":true,"executeCommandProvider":{"commands":["demo.fix"]}},
                "replies":{"textDocument/hover":{"result":null},"workspace/executeCommand":{"result":null}},
                "after":{"workspace/executeCommand":[{"request":"workspace/applyEdit","params":{
                    "edit":{"documentChanges":[{"textDocument":{"uri":"$root/a.demo","version":version},"edits":[{"range":range(0,0,0,3),"newText":"const"}]}]}
                }}]},
            }),
            &[("a.demo", A)],
        );
        let (mut engine, _) = project.engine();
        let (doc, view) = project.open(&mut engine, "a.demo");
        run(
            &mut engine,
            "edit.insert",
            json!({"view":view,"text":"// new\n"}),
        );
        let h = run(&mut engine, "lsp.hover", json!({"view":view}));
        answer(&mut engine, &h);
        let change = project
            .log()
            .into_iter()
            .find(|m| m["method"] == "textDocument/didChange")
            .unwrap();
        assert_eq!(change["params"]["textDocument"]["version"], 2);
        let before = text_of(&mut engine, doc);
        let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
        run(
            &mut engine,
            "lsp.execute",
            json!({"server":server,"command":"demo.fix"}),
        );
        events_until(&mut engine, |event| event["type"] == "edited");
        let sent = project.sent(|m| m["result"].get("applied").is_some());
        let told = sent
            .iter()
            .find(|m| m["result"].get("applied").is_some())
            .unwrap();
        assert_eq!(told["result"]["applied"], allowed, "{told}");
        if allowed {
            assert_eq!(
                text_of(&mut engine, doc),
                before.replacen("// ", "const", 1)
            );
        } else {
            assert_eq!(text_of(&mut engine, doc), before);
            assert!(
                told["result"]["failureReason"]
                    .as_str()
                    .unwrap()
                    .contains("version")
            );
        }
    }
}

#[test]
fn delayed_confirmation_rechecks_the_version_before_any_operation() {
    let project = Project::new(
        json!({
            "capabilities": {"executeCommandProvider": {"commands": ["demo.tidy"]}},
            "replies": {"workspace/executeCommand": {"result": null}},
            "after": {"workspace/executeCommand": [{"request": "workspace/applyEdit", "params": {
                "label": "tidy",
                "edit": {"documentChanges": [
                    {"textDocument": {"uri": "$root/a.demo","version":1}, "edits": [{"range": range(0, 0, 0, 3), "newText": "const"}]},
                    {"kind": "delete", "uri": "$root/b.demo"},
                ]},
            }}]},
        }),
        &[("a.demo", A), ("b.demo", "other\n")],
    );
    let (mut engine, _) = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    let server = run(&mut engine, "lsp.status", json!({}))["servers"][0]["id"].clone();
    run(
        &mut engine,
        "lsp.execute",
        json!({"server": server, "command": "demo.tidy"}),
    );
    let events = events_until(&mut engine, |event| event["type"] == "edit_asked");
    let asked = events.last().unwrap();
    run(
        &mut engine,
        "edit.insert",
        json!({"view":view,"text":"// new\n"}),
    );
    let before = text_of(&mut engine, doc);
    let applied = run(
        &mut engine,
        "lsp.apply",
        json!({"edit":asked["edit"],"confirmed":true}),
    );
    assert!(!applied["failed"].as_array().unwrap().is_empty());
    assert_eq!(text_of(&mut engine, doc), before);
    assert!(Path::new(&project.path("b.demo")).exists());
}

#[test]
fn nested_module_roots_stop_at_the_open_folder_and_close_with_it() {
    let project = Project::new(
        json!({"after": {"textDocument/didOpen": [
            {"request": "workspace/workspaceFolders", "params": null}
        ]}}),
        &[
            ("outer/go.work", ""),
            ("outer/workhorse/go.mod", ""),
            ("outer/workhorse/internal/a.demo", A),
            ("outer/workhorse/b.demo", A),
            ("outer/c.demo", A),
            ("other/d.demo", A),
        ],
    );
    fs::write(project.top.join("go.mod"), "").unwrap();
    project.write_pack_with(
        &format!(
            "[{:?}, {:?}]",
            FAKE,
            project.top.join("script.json").to_string_lossy()
        ),
        r#"root_markers = ["go.work", "go.mod"]"#,
    );
    let (mut engine, workspace) = project.engine();
    let (doc, _) = project.open(&mut engine, "outer/workhorse/internal/a.demo");
    let opened = run(&mut engine, "lsp.open", json!({"doc": doc}));
    let module = "outer/workhorse";
    assert_eq!(opened["server"]["root"], project.path(module), "{opened}");
    events_until(&mut engine, is_running);
    let init = project.sent_of("initialize", 1);
    let folders = json!([{"uri": project.uri(module), "name": "workhorse"}]);
    assert_eq!(init[0]["params"]["rootUri"], project.uri(module));
    assert_eq!(init[0]["params"]["workspaceFolders"], folders);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        run(&mut engine, "lsp.poll", json!({}));
        if let Some(answer) = project
            .log()
            .into_iter()
            .find(|message| message.get("method").is_none())
        {
            assert_eq!(answer["result"], folders);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "workspace folders never supplied"
        );
        thread::sleep(Duration::from_millis(5));
    }
    // Each fake writes to the same log. Wait for each to finish
    // opening its document before starting the next.
    for (file, root, count) in [
        ("outer/workhorse/b.demo", module, 2),
        ("outer/c.demo", "outer", 3),
        ("other/d.demo", "", 4),
    ] {
        let (doc, _) = project.open(&mut engine, file);
        let shown = run(&mut engine, "lsp.open", json!({"doc": doc}));
        assert_eq!(
            shown["server"]["root"],
            project
                .path(root)
                .trim_end_matches(std::path::MAIN_SEPARATOR)
        );
        if root != module {
            events_until(&mut engine, |event| {
                is_running(event) && event["id"] == shown["server"]["id"]
            });
        }
        assert_eq!(
            project.sent_of("textDocument/didOpen", count).len(),
            count,
            "{file}"
        );
    }
    assert_eq!(project.sent_of("initialize", 3).len(), 3);
    run(
        &mut engine,
        "workspace.close",
        json!({"workspace": workspace}),
    );
    assert_eq!(project.sent_of("exit", 3).len(), 3);
}

#[test]
fn deletion_requires_successful_text_edits_and_unchanged_destinations() {
    let project = Project::new(json!({}), &[("old.demo", A)]);
    let (mut engine, _) = project.engine();
    let old = project.path("old.demo");
    let new = project.path("new.demo");
    let edit = edit_of(
        json!([{"kind":"delete","path":old,"before":1}]),
        json!([put(&new, "text")]),
    );
    run(&mut engine, "lsp.apply", edit.clone());
    let result = run(&mut engine, "lsp.apply", confirmed(edit));
    assert!(!result["failed"].as_array().unwrap().is_empty());
    assert!(Path::new(&old).exists());
    let create = edit_of(
        json!([{"kind":"delete","path":old},{"kind":"create","path":new,"overwrite":true}]),
        json!([]),
    );
    run(&mut engine, "lsp.apply", create.clone());
    fs::write(&new, "other work").unwrap();
    let result = run(&mut engine, "lsp.apply", confirmed(create));
    assert!(!result["failed"].as_array().unwrap().is_empty());
    assert_eq!(fs::read_to_string(new).unwrap(), "other work");
    assert!(Path::new(&old).exists());
}
