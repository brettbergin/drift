//! Running git: the program a person already has, what it is told, and
//! what comes back.
//!
//! drift has no git of its own. It runs the one that is installed, so
//! that a person's hooks, signing, credentials, and settings do here
//! exactly what they do in their terminal.

use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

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
    /// It was called off (see [`Watch`]): git was stopped, or never
    /// started.
    Cancelled,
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
            Self::Cancelled => write!(formatter, "called off"),
        }
    }
}

impl std::error::Error for Error {}

/// How far git has got with one part of what it is doing, as it said
/// in a line such as `Receiving objects:  45% (9/20)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// What it is doing, in git's words: `Receiving objects`,
    /// `Resolving deltas`, `Writing objects`. Said by the remote or by
    /// git here, it reads the same.
    pub phase: String,
    /// How many it has done.
    pub done: u64,
    /// How many there are, where git knows.
    pub total: Option<u64>,
}

impl Progress {
    /// How far through, from 0 to 100, where the total is known.
    #[must_use]
    pub fn percent(&self) -> Option<u8> {
        let total = self.total?;
        if total == 0 {
            return Some(100);
        }
        let percent = self.done.min(total).saturating_mul(100) / total;
        u8::try_from(percent).ok()
    }

    /// Reads one line git wrote to say how far it has got, or nothing
    /// if the line is not one.
    ///
    /// This is the one place drift reads words git writes for people,
    /// and it reads only lines of the shapes git's progress meter
    /// writes: `<phase>: <n>% (<done>/<total>)`, with anything after
    /// the closing bracket, or `<phase>: <done>`, with or without
    /// `, done.`; either with `remote: ` in front, and with a phase of
    /// more than one word, as git's are. The phase is passed
    /// on as git wrote it, in whatever language that was. Any other
    /// line is not read, and is passed on as it is.
    #[must_use]
    pub fn read(line: &str) -> Option<Self> {
        let line = line.trim();
        let line = line.strip_prefix("remote:").map_or(line, str::trim_start);
        let (phase, rest) = line.split_once(": ")?;
        // A phase is words: `Receiving objects`. What git says in a
        // word and a colon (`error:`, `fatal:`, `hint:`) is no phase.
        if !phase.trim().contains(' ') || phase.chars().any(|c| c.is_ascii_digit() || c == ':') {
            return None;
        }
        let rest = rest.trim();
        let number = |text: &str| -> Option<u64> {
            (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
                .then(|| text.parse().ok())
                .flatten()
        };
        let (done, total) = if let Some((percent, counted)) = rest.split_once("% (") {
            number(percent.trim())?;
            let (counted, _) = counted.split_once(')')?;
            let (done, total) = counted.split_once('/')?;
            (number(done)?, Some(number(total)?))
        } else {
            let count = rest.strip_suffix(", done.").unwrap_or(rest);
            (number(count)?, None)
        };
        Some(Self {
            phase: phase.to_string(),
            done,
            total,
        })
    }
}

/// What to call with each [`Progress`] heard.
type Hearer = Arc<dyn Fn(Progress) + Send + Sync>;

/// A way to call a run of git off while it is going, and to hear how
/// far it has got. Clones are the same watch: one is given to the run,
/// and another kept to call it off with.
#[derive(Clone, Default)]
pub struct Watch {
    called_off: Arc<AtomicBool>,
    hearer: Option<Hearer>,
}

impl fmt::Debug for Watch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Watch")
            .field("called_off", &self.called_off())
            .field("hears", &self.hears())
            .finish()
    }
}

impl Watch {
    /// A watch that hears nothing, and has not been called off.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The same watch, which also hands each [`Progress`] git reports
    /// to `hear`, on the thread the run is on. git is then asked to
    /// report it (`--progress`), which it does not do unasked when
    /// nobody is watching its screen.
    #[must_use]
    pub fn hearing(mut self, hear: impl Fn(Progress) + Send + Sync + 'static) -> Self {
        self.hearer = Some(Arc::new(hear));
        self
    }

    /// Whether anything hears what git reports.
    #[must_use]
    pub fn hears(&self) -> bool {
        self.hearer.is_some()
    }

    /// Calls the run off: git is stopped, and the run ends with
    /// [`Error::Cancelled`]. A run not yet started never starts.
    pub fn call_off(&self) {
        self.called_off.store(true, Ordering::SeqCst);
    }

    /// Whether it has been called off.
    #[must_use]
    pub fn called_off(&self) -> bool {
        self.called_off.load(Ordering::SeqCst)
    }

    fn hear(&self, progress: Progress) {
        if let Some(hearer) = &self.hearer {
            hearer(progress);
        }
    }
}

/// Stops `child` and everything it started: asked first, so that git
/// lets go of the lock files it holds, and then told, if it has not
/// gone within a moment.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        use std::ffi::c_int;

        const SIGKILL: c_int = 9;
        const SIGTERM: c_int = 15;

        unsafe extern "C" {
            fn kill(pid: c_int, signal: c_int) -> c_int;
        }

        let Ok(group) = c_int::try_from(child.id()) else {
            let _ = child.kill();
            let _ = child.wait();
            return;
        };
        // SAFETY: `kill` takes two integers and touches no memory of
        // this process. The child was started as the leader of a group
        // of its own and has not been waited for, so the group is
        // still its and holds only what it started.
        unsafe {
            kill(-group, SIGTERM);
        }
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        // SAFETY: as above; the leader has still not been waited for.
        unsafe {
            kill(-group, SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Reads what git writes to its standard error as it writes it: lines
/// end at a line ending or at a carriage return, which is how git
/// redraws its progress in place. Each [`Progress`] line goes to
/// `watch`; the rest is kept, a line to a line, and given back.
fn read_complaint(mut from: impl Read, watch: &Watch) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut line = Vec::new();
    let mut take = |line: &mut Vec<u8>| {
        if line.is_empty() {
            return;
        }
        match Progress::read(&String::from_utf8_lossy(line)) {
            Some(progress) => watch.hear(progress),
            None => {
                kept.extend_from_slice(line);
                kept.push(b'\n');
            }
        }
        line.clear();
    };
    let mut buffer = [0u8; 4096];
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for &byte in &buffer[..read] {
            if byte == b'\n' || byte == b'\r' {
                take(&mut line);
            } else {
                line.push(byte);
            }
        }
    }
    take(&mut line);
    kept
}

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
            .map(|folder| folder.join(if cfg!(windows) { "git.exe" } else { "git" }))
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

    /// Runs git in `dir` with `args` as [`run`](Self::run) does, and
    /// while it runs, hands what it says of how far it has got to
    /// `watch`, and stops it if `watch` is called off. Lines that say
    /// how far it has got are not part of what it is said to have
    /// complained of, if it fails.
    pub fn run_watched(&self, dir: &Path, args: &[&str], watch: &Watch) -> Result<Vec<u8>, Error> {
        if watch.called_off() {
            return Err(Error::Cancelled);
        }
        let mut command = self.command(dir, args);
        command.stdin(Stdio::null());
        // A group of its own, so that what git starts (a remote's
        // helper, a hook) is stopped with it.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = self.spawn(&mut command, dir)?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let printed = thread::spawn(move || {
            let mut printed = Vec::new();
            if let Some(mut stdout) = stdout {
                let _ = stdout.read_to_end(&mut printed);
            }
            printed
        });
        let complained = {
            let watch = watch.clone();
            thread::spawn(move || {
                stderr
                    .map(|stderr| read_complaint(stderr, &watch))
                    .unwrap_or_default()
            })
        };
        let status = loop {
            if watch.called_off() {
                stop(&mut child);
                // What it printed is not wanted, and is not waited
                // for: something it started may be holding on to it.
                return Err(Error::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => thread::sleep(Duration::from_millis(10)),
                Err(error) => {
                    stop(&mut child);
                    return Err(Error::Io(error));
                }
            }
        };
        let printed = printed.join().unwrap_or_default();
        let complained = complained.join().unwrap_or_default();
        Self::answer(args, status, printed, &complained)
    }

    /// git, ready to run in `dir` with `args`, told what every run is.
    fn command(&self, dir: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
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
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Starts `command`, which is to run in `dir`.
    fn spawn(&self, command: &mut Command, dir: &Path) -> Result<Child, Error> {
        command.spawn().map_err(|error| {
            // No such file: the program, unless it is the folder.
            if error.kind() == io::ErrorKind::NotFound && dir.is_dir() {
                Error::NoGit
            } else {
                Error::Io(error)
            }
        })
    }

    fn run_with(&self, dir: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, Error> {
        let mut command = self.command(dir, args);
        command.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let mut child = self.spawn(&mut command, dir)?;
        let stdin = child.stdin.take();
        // Written from a thread of its own, so that git can be read
        // from while it is still being written to.
        let output = thread::scope(|scope| {
            if let (Some(input), Some(mut stdin)) = (input, stdin) {
                scope.spawn(move || {
                    let _ = stdin.write_all(input);
                });
            }
            child.wait_with_output()
        })
        .map_err(Error::Io)?;
        Self::answer(args, output.status, output.stdout, &output.stderr)
    }

    /// What a run of git with `args` that ended with `status`, having
    /// printed `printed` and complained `complained`, comes to.
    fn answer(
        args: &[&str],
        status: std::process::ExitStatus,
        printed: Vec<u8>,
        complained: &[u8],
    ) -> Result<Vec<u8>, Error> {
        if status.success() {
            return Ok(printed);
        }
        let complaint = String::from_utf8_lossy(complained).trim().to_string();
        let message = if complaint.is_empty() {
            String::from_utf8_lossy(&printed).trim().to_string()
        } else {
            complaint
        };
        Err(Error::Failed(Failure {
            command: format!("git {}", args.join(" ")),
            status: status.code(),
            message,
        }))
    }
}
