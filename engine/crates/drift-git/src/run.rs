//! Running git: the program a person already has, what it is told, and
//! what comes back.
//!
//! drift has no git of its own. It runs the one that is installed, so
//! that a person's hooks, signing, credentials, and settings do here
//! exactly what they do in their terminal.

use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What git said when it would not do what it was asked.
#[derive(Debug)]
pub struct Failure {
    /// What was run, as a person would type it.
    pub command: String,
    /// What it exited with, if it exited of its own accord.
    pub status: Option<i32>,
    /// What it said: its complaint, or failing that what it printed.
    pub message: String,
}

/// Why something was not done.
#[derive(Debug)]
pub enum Error {
    /// There is no git to run.
    NoGit,
    /// The folder is in no repository.
    NotARepository(PathBuf),
    /// git ran, and said no.
    Failed(Failure),
    /// git could not be run.
    Io(io::Error),
    /// What git printed is not what it was expected to.
    Unreadable(String),
    /// drift itself said no, before git was asked: there is no such
    /// hunk, a commit has no message.
    Refused(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoGit => write!(formatter, "git is not installed, or was not found"),
            Self::NotARepository(path) => {
                write!(formatter, "{} is not in a git repository", path.display())
            }
            Self::Failed(failure) if failure.message.is_empty() => {
                write!(formatter, "{} failed", failure.command)
            }
            Self::Failed(failure) => write!(formatter, "{}", failure.message),
            Self::Io(error) => write!(formatter, "git could not be run: {error}"),
            Self::Unreadable(what) => {
                write!(formatter, "drift could not read what git said: {what}")
            }
            Self::Refused(why) => write!(formatter, "{why}"),
        }
    }
}

impl std::error::Error for Error {}

/// Whether `path` is a file that can be run.
fn is_program(path: &Path) -> bool {
    let Ok(about) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        about.is_file() && about.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        about.is_file()
    }
}

/// A git program, and what every run of it is told.
#[derive(Clone, Debug)]
pub struct Git {
    program: PathBuf,
    env: Vec<(String, String)>,
}

impl Git {
    /// The git at `program`, whether or not there is one there.
    pub fn at(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            env: Vec::new(),
        }
    }

    /// The first `git` in `folders`, or failing that on the search path
    /// this process was given.
    #[must_use]
    pub fn find(folders: &[PathBuf]) -> Option<Self> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        folders
            .iter()
            .cloned()
            .chain(std::env::split_paths(&path))
            .map(|folder| folder.join("git"))
            .find(|program| is_program(program))
            .map(Self::at)
    }

    /// The same git, also told `key` is `value` each time it is run.
    #[must_use]
    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_string(), value.to_string()));
        self
    }

    /// Where the program is.
    #[must_use]
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Which git it is: `2.50.1`.
    pub fn version(&self) -> Result<String, Error> {
        let printed = self.run(Path::new("."), &["--version"])?;
        let printed = String::from_utf8_lossy(&printed);
        // "git version 2.50.1 (Apple Git-155)".
        printed
            .split_whitespace()
            .nth(2)
            .map(str::to_string)
            .ok_or_else(|| Error::Unreadable(printed.trim().to_string()))
    }

    /// Runs git in `dir` with `args` and gives back what it printed.
    pub fn run(&self, dir: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
        self.run_with(dir, args, None)
    }

    /// Runs git in `dir` with `args`, handing it `input` to read, and
    /// gives back what it printed.
    pub fn feed(&self, dir: &Path, args: &[&str], input: &[u8]) -> Result<Vec<u8>, Error> {
        self.run_with(dir, args, Some(input))
    }

    fn run_with(&self, dir: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, Error> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(dir)
            // Names as they are, not escaped; no colors; no pager.
            .args([
                "-c",
                "core.quotepath=false",
                "-c",
                "color.ui=false",
                "--no-pager",
            ])
            .args(args)
            // There is no terminal to ask at and no editor anyone can
            // see, so nothing may wait for either; and looking is not
            // to take a lock a person's own git might be waiting for.
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .env("GIT_EDITOR", "true")
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| {
            // No such file: the program, unless it is the folder.
            if error.kind() == io::ErrorKind::NotFound && dir.is_dir() {
                Error::NoGit
            } else {
                Error::Io(error)
            }
        })?;
        let stdin = child.stdin.take();
        // Written from a thread of its own, so that git can be read
        // from while it is still being written to.
        let output = std::thread::scope(|scope| {
            if let (Some(input), Some(mut stdin)) = (input, stdin) {
                scope.spawn(move || {
                    let _ = stdin.write_all(input);
                });
            }
            child.wait_with_output()
        })
        .map_err(Error::Io)?;
        if output.status.success() {
            return Ok(output.stdout);
        }
        let complaint = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let message = if complaint.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        } else {
            complaint
        };
        Err(Error::Failed(Failure {
            command: format!("git {}", args.join(" ")),
            status: output.status.code(),
            message,
        }))
    }
}
