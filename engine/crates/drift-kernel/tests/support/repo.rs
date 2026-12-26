//! What the tests of the engine's git commands share: a repository
//! made for one test with none of this machine's git settings in it,
//! and asking the engine and waiting for its answer.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

pub static NEXT: AtomicUsize = AtomicUsize::new(0);

/// What every git run for a fixture is told: none of this machine's
/// own settings, and the same commits from the same steps.
pub fn environment(home: &Path) -> Vec<(String, String)> {
    let home = home.to_string_lossy().into_owned();
    [
        ("HOME", home.as_str()),
        ("XDG_CONFIG_HOME", home.as_str()),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_AUTHOR_NAME", "Ada"),
        ("GIT_AUTHOR_EMAIL", "ada@example.com"),
        ("GIT_COMMITTER_NAME", "Ada"),
        ("GIT_COMMITTER_EMAIL", "ada@example.com"),
        ("GIT_AUTHOR_DATE", "2026-01-02T03:04:05+00:00"),
        ("GIT_COMMITTER_DATE", "2026-01-02T03:04:05+00:00"),
        ("GIT_TERMINAL_PROMPT", "0"),
    ]
    .iter()
    .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
    .collect()
}

/// A repository for one test, in a folder of its own beside whatever
/// else the test makes. Gone when this is dropped.
pub struct Fixture {
    pub top: PathBuf,
}

impl Fixture {
    /// A repository on `main` with one commit: `f.txt` of twenty
    /// lines, and `other.txt`.
    pub fn new() -> Self {
        let fixture = Self::folder();
        fixture.git(&["init", "-q", "-b", "main"]);
        fixture.write("f.txt", &twenty());
        fixture.write("other.txt", "other\n");
        fixture.commit("first");
        fixture
    }

    /// A folder that is no repository.
    pub fn folder() -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-git-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("repo")).unwrap();
        fs::create_dir_all(made.join("home")).unwrap();
        Self {
            top: drift_buffer::file::real_path(&made).unwrap(),
        }
    }

    pub fn root(&self) -> PathBuf {
        self.top.join("repo")
    }

    pub fn try_git_in(&self, dir: &Path, args: &[&str]) -> Result<String, String> {
        let output = Command::new("git")
            .current_dir(dir)
            // Git for Windows takes no path written `\\?\C:\...`, which
            // is how the system names the fixture's folder.
            .args(args.iter().map(|arg| arg.trim_start_matches(r"\\?\")))
            .envs(environment(&self.top.join("home")))
            .output()
            .expect("git runs");
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).into_owned())
        }
    }

    pub fn git_in(&self, dir: &Path, args: &[&str]) -> String {
        match self.try_git_in(dir, args) {
            Ok(printed) => printed,
            Err(complaint) => panic!("git {args:?} failed: {complaint}"),
        }
    }

    /// Runs git itself in the repository.
    pub fn git(&self, args: &[&str]) -> String {
        self.git_in(&self.root(), args)
    }

    pub fn write(&self, path: &str, text: &str) {
        let whole = self.root().join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root().join(path)).unwrap()
    }

    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.head()
    }

    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    /// What git's own short status says, a file to a line.
    pub fn short(&self) -> Vec<String> {
        self.git(&["status", "--porcelain=v1", "--untracked-files=all"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// An engine told to run git as the fixture does, with `folder`
    /// (the repository, unless another is given) open.
    pub fn engine_on(&self, folder: &Path) -> (Engine, u64) {
        let mut engine = Engine::new();
        let env: serde_json::Map<String, Value> = environment(&self.top.join("home"))
            .into_iter()
            .map(|(key, value)| (key, Value::String(value)))
            .collect();
        run(&mut engine, "git.configure", json!({"env": env}));
        let opened = run(&mut engine, "workspace.open", json!({"path": folder}));
        let id = opened["id"].as_u64().expect("an id");
        (engine, id)
    }

    pub fn engine(&self) -> (Engine, u64) {
        self.engine_on(&self.root())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

pub fn twenty() -> String {
    (1..=20).map(|n| format!("line {n}\n")).collect()
}

pub fn with_line(text: &str, number: usize, to: &str) -> String {
    text.lines()
        .enumerate()
        .map(|(index, line)| format!("{}\n", if index + 1 == number { to } else { line }))
        .collect()
}

pub fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// Asks, waits for the answer, and gives back it and every event that
/// came with it.
pub fn asked(engine: &mut Engine, name: &str, args: Value) -> (Result<Value, Value>, Vec<Value>) {
    let request = run(engine, name, args)["request"]
        .as_u64()
        .unwrap_or_else(|| panic!("{name} answers with the number of its request"));
    let waited = run(
        engine,
        "git.wait",
        json!({"request": request, "timeout_ms": 30_000}),
    );
    let events = waited["events"].as_array().cloned().unwrap_or_default();
    let answer = events
        .iter()
        .find(|event| event["type"] == "answer" && event["request"] == request)
        .unwrap_or_else(|| panic!("{name} was never answered: {events:?}"));
    let outcome = if answer["error"].is_null() {
        Ok(answer["result"].clone())
    } else {
        Err(answer["error"].clone())
    };
    (outcome, events)
}

/// Asks, and gives back the answer, which must not be a refusal.
pub fn ask(engine: &mut Engine, name: &str, args: Value) -> Value {
    match asked(engine, name, args).0 {
        Ok(result) => result,
        Err(error) => panic!("{name} was refused: {error}"),
    }
}
