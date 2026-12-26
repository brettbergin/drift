//! What the gate's tests share: a repository made for one test, with
//! none of this machine's own git settings in it, and `drift-check`
//! run in it with an environment of its own.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// What every git run of a fixture, and every run of `drift-check`, is
/// told: a person's own settings, hooks, and signing key have no say,
/// and nothing waits for a terminal.
pub fn environment(home: &Path) -> Vec<(String, String)> {
    let home = home.to_string_lossy().into_owned();
    [
        ("HOME", home.as_str()),
        ("XDG_CONFIG_HOME", home.as_str()),
        // Where a person's own things are on Windows.
        ("LOCALAPPDATA", home.as_str()),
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

/// The top of this checkout, where `packs/` and `build/grammars` are.
pub fn checkout() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// What `drift-check` did: its exit status and what it printed.
pub struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Ran {
    /// What it printed, as JSON.
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.out)
            .unwrap_or_else(|why| panic!("not JSON ({why}): {}\n{}", self.out, self.err))
    }
}

impl std::fmt::Debug for Ran {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "exit {}\n--- out\n{}\n--- err\n{}",
            self.code, self.out, self.err
        )
    }
}

/// A repository for one test, gone when this is dropped.
pub struct Repo {
    top: PathBuf,
}

impl Repo {
    /// An empty repository on the branch `main`.
    pub fn new() -> Self {
        let repo = Self::folder();
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    /// A folder that is no repository.
    pub fn folder() -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-gate-{}-{}",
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

    /// The repository's folder.
    pub fn root(&self) -> PathBuf {
        self.top.join("repo")
    }

    fn env(&self) -> Vec<(String, String)> {
        environment(&self.top.join("home"))
    }

    /// The folder above the repository, the test's own: for a remote,
    /// a second checkout, a copy of the program.
    pub fn top(&self) -> PathBuf {
        self.top.clone()
    }

    /// git, as a person would run it in `dir`, with `env` over an
    /// environment of the test's own. A hook it runs finds this
    /// checkout's packs as `drift-check` run by the test does, and no
    /// agent's variables.
    fn git_command(&self, dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut command = Command::new("git");
        command
            .current_dir(dir)
            // Nor does git.
            .args(args.iter().map(|arg| arg.trim_start_matches(r"\\?\")))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("TMPDIR", std::env::temp_dir())
            // The same of Windows, and what its programs do not start without.
            .env("TEMP", std::env::temp_dir())
            .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
            .envs(self.env())
            .env("DRIFT_PACKS", checkout().join("packs"))
            .env("DRIFT_GRAMMARS", checkout().join("build/grammars"))
            .envs(env.iter().copied());
        command
    }

    /// Runs git in `dir`, which may refuse: its exit status and what it
    /// printed.
    pub fn try_git_in(&self, dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Ran {
        let output = self.git_command(dir, args, env).output().expect("git runs");
        Ran {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    /// Runs git in the repository, which may refuse.
    pub fn try_git(&self, args: &[&str]) -> Ran {
        self.try_git_in(&self.root(), args, &[])
    }

    /// Runs git in the repository, as a person would.
    pub fn git(&self, args: &[&str]) -> String {
        let output = self
            .git_command(&self.root(), args, &[])
            .output()
            .expect("git runs");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// Writes `text` to `path` under the repository.
    pub fn write(&self, path: &str, text: &str) {
        let whole = self.root().join(path);
        if let Some(parent) = whole.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(whole, text).unwrap();
    }

    /// A folder beside the repository, for what a test keeps out of
    /// it: keys, a pinned owners file.
    pub fn beside(&self, name: &str) -> PathBuf {
        let folder = self.top.join(name);
        fs::create_dir_all(&folder).unwrap();
        // Git's ssh-keygen takes no path written `\\?\C:\...`.
        PathBuf::from(folder.to_string_lossy().trim_start_matches(r"\\?\"))
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root().join(path)).unwrap()
    }

    /// Stages everything and commits it.
    pub fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
    }

    /// Runs `drift-check` in the repository with `args`, and with
    /// `env` over an environment of its own: no agent's variables, and
    /// this checkout's packs.
    pub fn check_with(&self, args: &[&str], env: &[(&str, &str)]) -> Ran {
        self.check_in(&self.root(), args, env)
    }

    pub fn check_in(&self, dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Ran {
        let output = Command::new(env!("CARGO_BIN_EXE_drift-check"))
            .current_dir(dir)
            // Nor does git.
            .args(args.iter().map(|arg| arg.trim_start_matches(r"\\?\")))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("TMPDIR", std::env::temp_dir())
            // The same of Windows, and what its programs do not start without.
            .env("TEMP", std::env::temp_dir())
            .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
            .envs(self.env())
            // Where this checkout has them, wherever the build is.
            .env("DRIFT_PACKS", checkout().join("packs"))
            .env("DRIFT_GRAMMARS", checkout().join("build/grammars"))
            .envs(env.iter().copied())
            // Nothing waits for a person, whoever runs the tests.
            .stdin(std::process::Stdio::null())
            .output()
            .expect("drift-check runs");
        Ran {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    pub fn check(&self, args: &[&str]) -> Ran {
        self.check_with(args, &[])
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

/// A handler that reaches the database without the login check.
pub const APP: &str = "\
from flask import request

import db
from auth import require_login


def search():
    q = request.args.get('q')
    return db.run_query(q)
";

/// The same handler, checking the login first.
pub const APP_CHECKED: &str = "\
from flask import request

import db
from auth import require_login


def search():
    require_login()
    q = request.args.get('q')
    return db.run_query(q)
";

/// A second handler that skips the check, added to `APP`.
pub const ANOTHER: &str = "

def lookup():
    name = request.form.get('name')
    return db.run_other(name)
";

pub const DB: &str = "\
def run_query(q):
    cursor.execute(q)


def run_other(name):
    cursor.execute(name)
";

pub const AUTH: &str = "\
def require_login():
    pass
";

/// The folder's assertion: handlers check the login before the
/// database, the one login check being `auth.require_login`.
pub const RULES: &str = r#"
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login"]
defined = { file = "auth.py", line = 0 }

[[require]]
name = "Logins are checked"
from = "request"
to = "sql"
through = "auth"
message = "call require_login first"
"#;

/// A repository holding `app` as app.py, the database, the login
/// check, and the assertion, committed.
pub fn committed(app: &str) -> Repo {
    let repo = Repo::new();
    repo.write("app.py", app);
    repo.write("db.py", DB);
    repo.write("auth.py", AUTH);
    repo.write(".drift/flow.toml", RULES);
    repo.commit("first");
    repo
}
