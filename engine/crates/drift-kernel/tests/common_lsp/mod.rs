//! What the tests of language servers that count columns another way,
//! and of servers' settings, share: a project served by the scripted
//! server, and waiting for what it says.
//!
//! Everything that waits here waits up to thirty seconds and stops the
//! moment what it waits for has come: a busy machine is slow, not
//! wrong.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use drift_kernel::Engine;
use serde_json::{Value, json};

pub const FAKE: &str = env!("CARGO_BIN_EXE_drift-fake-lsp");

/// How long anything is waited for.
pub const PATIENCE: Duration = Duration::from_secs(30);

pub fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder holding a project, a language pack that names the scripted
/// server for `.demo` files (a language with no grammar), and the
/// server's script and log. Gone when this is dropped.
pub struct Project {
    pub top: PathBuf,
}

impl Project {
    /// A project of `files`, served as `script` says.
    pub fn new(script: &Value, files: &[(&str, &str)]) -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-lsp-more-{}-{}",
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
        let project = Self { top };
        project.write_script("script.json", "log.jsonl", script);
        let folder = project.top.join("packs/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("language.toml"),
            format!(
                "name = \"demo\"\ntitle = \"Demo\"\n\n[detect]\nextensions = [\"demo\"]\n\n[lsp]\nlanguage_id = \"demolang\"\n\n[[lsp.servers]]\nname = \"fake\"\ncommand = [{:?}, {:?}]\n",
                FAKE,
                project.top.join("script.json").to_string_lossy()
            ),
        )
        .unwrap();
        project
    }

    /// Writes a script called `name` whose server writes what it is
    /// sent to `log`.
    pub fn write_script(&self, name: &str, log: &str, script: &Value) {
        let mut script = script.clone();
        script["log"] = json!(self.top.join(log));
        fs::write(self.top.join(name), script.to_string()).unwrap();
    }

    pub fn root(&self) -> PathBuf {
        self.top.join("proj")
    }

    pub fn path(&self, file: &str) -> String {
        self.root()
            .join(file.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
    }

    pub fn uri(&self, file: &str) -> String {
        format!(
            "file://{}{}",
            if cfg!(windows) { "/" } else { "" },
            self.path(file).replace(std::path::MAIN_SEPARATOR, "/")
        )
    }

    /// An engine that knows the pack, with the project's folder open.
    pub fn engine(&self) -> Engine {
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": self.top.join("packs"), "grammars": self.top.join("grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.root()}));
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        engine
    }

    /// Opens `file` and shows it to its server. The document and its
    /// view.
    pub fn open(&self, engine: &mut Engine, file: &str) -> (u64, u64) {
        let info = run(engine, "doc.open", json!({"path": self.path(file)}));
        let (doc, view) = (info["id"].as_u64().unwrap(), info["view"].as_u64().unwrap());
        run(engine, "lsp.open", json!({"doc": doc}));
        (doc, view)
    }

    /// What the server whose log is `log` has been sent so far.
    pub fn log_of(&self, log: &str) -> Vec<Value> {
        fs::read_to_string(self.top.join(log))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// The messages of one kind the server has been sent, once there
    /// are `count` of them. The engine is asked what has happened
    /// meanwhile, so that what it owes the server is sent.
    pub fn sent_of(&self, engine: &mut Engine, method: &str, count: usize) -> Vec<Value> {
        self.sent_to(engine, "log.jsonl", method, count)
    }

    /// As `sent_of`, of the server whose log is `log`.
    pub fn sent_to(
        &self,
        engine: &mut Engine,
        log: &str,
        method: &str,
        count: usize,
    ) -> Vec<Value> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            run(engine, "lsp.poll", json!({}));
            let found: Vec<Value> = self
                .log_of(log)
                .into_iter()
                .filter(|message| message["method"] == method)
                .collect();
            if found.len() >= count || Instant::now() >= deadline {
                return found;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the server's own requests were answered with, once there
    /// are `count` answers.
    pub fn answers(&self, engine: &mut Engine, count: usize) -> Vec<Value> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            run(engine, "lsp.poll", json!({}));
            let found: Vec<Value> = self
                .log_of("log.jsonl")
                .into_iter()
                .filter(|message| message.get("method").is_none())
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

/// Waits for an event for which `found` holds, and gives back every
/// event that arrived on the way, that one last.
pub fn events_until(engine: &mut Engine, found: impl Fn(&Value) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + PATIENCE;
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

pub fn is_running(event: &Value) -> bool {
    event["type"] == "server" && event["state"] == "running"
}

/// The answer to request `asked` (what an `lsp.*` request answered
/// with), waited for.
pub fn answer(engine: &mut Engine, asked: &Value) -> Value {
    let request = asked["request"]
        .as_u64()
        .unwrap_or_else(|| panic!("not a request: {asked}"));
    let waited = run(
        engine,
        "lsp.wait",
        json!({"request": request, "timeout_ms": PATIENCE.as_millis() as u64}),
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

pub fn range(line: u64, column: u64, end_line: u64, end_column: u64) -> Value {
    json!({
        "start": {"line": line, "character": column},
        "end": {"line": end_line, "character": end_column},
    })
}

pub fn text_of(engine: &mut Engine, doc: u64) -> String {
    run(
        engine,
        "doc.text",
        json!({"doc": doc, "start": 0, "end": 1_000_000}),
    )
    .as_str()
    .unwrap()
    .to_owned()
}
