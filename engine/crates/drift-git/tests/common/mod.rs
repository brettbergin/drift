//! What the git tests share: a repository made for one test, with none
//! of this machine's own git settings in it, and removed after.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_git::{Git, Repo};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// When every commit of a fixture is made, so that the same steps make
/// the same commits in two repositories.
pub const WHEN: &str = "2026-01-02T03:04:05+00:00";

/// What every git run for a fixture is told: a person's own settings,
/// hooks, and signing key have no say in it, and nothing waits for a
/// terminal.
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
        ("GIT_AUTHOR_DATE", WHEN),
        ("GIT_COMMITTER_DATE", WHEN),
        ("GIT_TERMINAL_PROMPT", "0"),
    ]
    .iter()
    .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
    .collect()
}

/// A repository for one test: `repo` under a folder of its own, beside
/// whatever else the test makes there (a remote, other worktrees). Gone
/// when this is dropped.
pub struct Fixture {
    top: PathBuf,
}

impl Fixture {
    /// An empty repository on the branch `main`.
    pub fn new() -> Self {
        let fixture = Self::folder();
        fixture.git(&["init", "-q", "-b", "main"]);
        fixture
    }

    /// A folder that is no repository.
    pub fn folder() -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-git-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("repo")).unwrap();
        fs::create_dir_all(made.join("home")).unwrap();
        Self {
            // Named as a person would, without the `\\?\` of Windows.
            top: PathBuf::from(
                fs::canonicalize(&made)
                    .unwrap()
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\"),
            ),
        }
    }

    /// The folder everything of this fixture is in.
    pub fn top(&self) -> PathBuf {
        self.top.clone()
    }

    /// The repository's folder.
    pub fn root(&self) -> PathBuf {
        self.top.join("repo")
    }

    /// Runs git itself in `dir`, as a person would, and gives back what
    /// it printed or what it complained of.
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

    pub fn try_git(&self, args: &[&str]) -> Result<String, String> {
        self.try_git_in(&self.root(), args)
    }

    /// Writes `text` to `path` under the repository.
    pub fn write(&self, path: &str, text: &str) {
        let whole = self.root().join(path);
        if let Some(parent) = whole.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(whole, text).unwrap();
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root().join(path)).unwrap()
    }

    pub fn remove(&self, path: &str) {
        fs::remove_file(self.root().join(path)).unwrap();
    }

    /// Commits everything as it is, and gives back the commit's id.
    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
        self.head()
    }

    /// The id of the commit that is checked out.
    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    /// The git drift runs, told the same things the fixture's own git
    /// is.
    pub fn drift(&self) -> Git {
        let mut git = Git::find(&[]).expect("there is a git on this machine");
        for (key, value) in environment(&self.top.join("home")) {
            git = git.with_env(&key, &value);
        }
        git
    }

    /// The repository, as drift sees it.
    pub fn repo(&self) -> Repo {
        Repo::discover(&self.drift(), &self.root()).expect("the fixture is a repository")
    }

    /// Everything two repositories that went through the same steps
    /// must agree on: what is checked out, every ref, the index, what
    /// has changed, the stashes, the worktrees, and every file. Where
    /// the fixture is on the disk is written `TOP`.
    pub fn state(&self) -> String {
        let mut state = String::new();
        let head = self
            .try_git(&["symbolic-ref", "-q", "HEAD"])
            .or_else(|_| self.try_git(&["rev-parse", "HEAD"]))
            .unwrap_or_else(|_| "none".to_string());
        state.push_str(&format!("head: {}\n", head.trim()));
        for (title, args) in [
            (
                "refs",
                vec!["for-each-ref", "--format=%(refname) %(objectname)"],
            ),
            ("index", vec!["ls-files", "-s"]),
            (
                "status",
                vec![
                    "status",
                    "--porcelain=v1",
                    "--untracked-files=all",
                    "--branch",
                ],
            ),
            ("stashes", vec!["stash", "list", "--format=%gd %T %gs"]),
            ("worktrees", vec!["worktree", "list", "--porcelain"]),
        ] {
            state.push_str(&format!("--- {title}\n{}", self.git(&args)));
        }
        state.push_str("--- files\n");
        let mut files = Vec::new();
        gather(&self.root(), &self.root(), &mut files);
        files.sort();
        for (path, text) in files {
            state.push_str(&format!("{path}:\n{text}\n"));
        }
        // Git writes a path with `/` everywhere.
        state.replace(&self.top.to_string_lossy().replace('\\', "/"), "TOP")
    }
}

/// Every file under `folder` but git's own, with what it holds.
fn gather(root: &Path, folder: &Path, files: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().is_some_and(|name| name == ".git") {
            continue;
        }
        if path.is_dir() {
            gather(root, &path, files);
        } else {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            files.push((
                name,
                String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned(),
            ));
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

/// Two repositories that have been through the same `steps`: one for
/// drift to act on, and one for git itself to, so that what each leaves
/// can be compared.
pub fn twins(steps: impl Fn(&Fixture)) -> (Fixture, Fixture) {
    let (ours, gits) = (Fixture::new(), Fixture::new());
    steps(&ours);
    steps(&gits);
    assert_eq!(ours.state(), gits.state(), "the twins start out the same");
    (ours, gits)
}

/// Twenty lines, `line 1` to `line 20`.
pub fn twenty() -> String {
    (1..=20).map(|n| format!("line {n}\n")).collect()
}

/// `text` with its line `number` (from 1) made `to`.
pub fn with_line(text: &str, number: usize, to: &str) -> String {
    text.lines()
        .enumerate()
        .map(|(index, line)| format!("{}\n", if index + 1 == number { to } else { line }))
        .collect()
}
