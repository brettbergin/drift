//! The engine's git commands (`git.*`): what `drift-git` can do, asked
//! for by name.
//!
//! **Nothing waits on git.** A command answers at once with the number
//! of its request. git is run on a thread of its own, and what it said
//! is an event, taken in when events are asked for (`git.poll`). Only
//! `git.wait` waits, and it is for tests. What is asked of one
//! repository is done in the order it was asked, one thing at a time,
//! so that a commit asked for after a staging finds it staged; what
//! goes to a remote has a line of its own, so that a slow fetch does
//! not hold up looking at what has changed.
//!
//! **What cannot be undone is asked about first.** A command that
//! would lose work that is in no commit (discarding changes, dropping a
//! stash, deleting a branch whose commits are nowhere else, deleting a
//! tag, removing a worktree with changes in it, overwriting a remote's
//! branch, taking one side of a conflict whole or of one of its blocks,
//! putting back a submodule that has moved or has changes of its own)
//! does nothing unless it is told
//! `"confirmed": true`. Without that its answer is a question,
//! `{"confirm": {"message", "detail"}}`, that says what would be lost,
//! for the shell to put to the person.
//!
//! After a command that may have changed a repository, whoever listens
//! is told so (`{"type": "changed", "workspace"}`), and asks again for
//! what it shows.
//!
//! **What goes to a remote says how far it has got, and can be called
//! off.** While a fetch, a pull, or a push runs, what git says of how
//! far it has got is an event, `{"type": "progress", "request",
//! "workspace", "phase", "done", "total", "percent"}` (`total` and
//! `percent` null where git does not know), at most one for a phase in
//! a tenth of a second, and always the last of each phase, before the
//! request's answer. `git.cancel` calls one off, running or waiting its
//! turn; its answer is then a refusal, `{"code": "cancelled"}`.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use drift_git::{
    Change, Changed, ChangedKind, Error, Git, NewWorktree, Progress, Push, Repo, Resolve, Side,
    Submodule, SubmoduleState, Take, Watch, changed, graph_from,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::parse;
use crate::document::Document;
use crate::viewport::{CHANGE_ADDED, CHANGE_MODIFIED, CHANGE_NONE, CHANGE_REMOVED, Viewport};
use crate::{CommandError, CommandSpec, Engine};

/// What git's index holds of an open document's file, and how the
/// document's text stands against it.
///
/// The text is compared on a thread of its own, so what is known is of
/// the text as it was a moment ago: `at` says which text.
pub(crate) struct Tracked {
    /// Which fetching of the index's text this is, so that a
    /// comparison with an earlier one is not taken for one with this.
    serial: u64,
    /// The index's text of the file.
    base: Arc<String>,
    /// The runs of lines that differ, in order.
    changes: Vec<Changed>,
    /// The text `changes` is of: the document's generation and
    /// revision then. None until it has been compared once.
    at: Option<(u64, u64)>,
    /// Whether a comparison is out.
    comparing: bool,
}

impl Document {
    /// Marks each line of `viewport` with how it stands against the
    /// index, as last compared.
    pub(crate) fn mark_changes(&self, viewport: &mut Viewport) {
        let Some(tracked) = &self.tracked else {
            return;
        };
        let changes = &tracked.changes;
        for line in &mut viewport.lines {
            // The first run that does not end before the line: a run
            // of no lines (a removal) is at the line it is above.
            let at = changes.partition_point(|run| run.line + run.count.max(1) <= line.number);
            line.change = match changes.get(at) {
                Some(run) if run.line > line.number => CHANGE_NONE,
                Some(run) => match run.kind {
                    ChangedKind::Added => CHANGE_ADDED,
                    ChangedKind::Modified => CHANGE_MODIFIED,
                    ChangedKind::Removed => CHANGE_REMOVED,
                },
                None => CHANGE_NONE,
            };
        }
    }
}

/// What a piece of work came to.
enum Answer {
    /// It was done, or looked up: this is what there is to say.
    Said(Value),
    /// What the index holds of a document's file was looked up: none,
    /// if the index has no such file. It is kept with the document.
    Base {
        /// The document.
        doc: u64,
        /// The index's text.
        base: Option<Arc<String>>,
    },
    /// A document's text was compared with what the index holds.
    Lines {
        /// The document.
        doc: u64,
        /// The fetching of the index's text it was compared with.
        serial: u64,
        /// The text that was compared: its generation and revision.
        at: (u64, u64),
        /// What differs.
        changes: Vec<Changed>,
    },
    /// It was not done: this is what to ask first.
    Ask {
        /// The question.
        message: String,
        /// What would be lost.
        detail: String,
    },
}

type Outcome = Result<Answer, Error>;

/// Work to do in a repository.
type Work = Box<dyn FnOnce(&Repo) -> Outcome + Send>;

/// A piece of work with everything it needs, ready for a thread.
type Task = Box<dyn FnOnce() -> Done + Send>;

/// A piece of work, finished.
struct Done {
    request: u64,
    workspace: u64,
    /// Whether it may have changed the repository.
    changed: bool,
    outcome: Outcome,
}

/// How git's index file stood when it was looked at: its size, when
/// it was last written, and (where there is one) which file on the disk
/// it is. git writes a new index in place of the old one each time it
/// changes it, so any change to the index changes this.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    file: u64,
    changed: (i64, i64),
}

impl Stamp {
    /// How the file at `path` stands, if it can be read.
    fn of(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        #[cfg(unix)]
        let (file, changed) = {
            use std::os::unix::fs::MetadataExt;
            (meta.ino(), (meta.ctime(), meta.ctime_nsec()))
        };
        #[cfg(not(unix))]
        let (file, changed) = (0, (0, 0));
        Some(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            file,
            changed,
        })
    }
}

/// The most files whose index text is kept at once. Past that, all of
/// it is let go and fetched again as it is asked for.
const BASES_KEPT: usize = 256;

/// What the index held of files when last fetched, by the file, with
/// how the index file stood just before.
#[derive(Default)]
struct Bases {
    held: HashMap<PathBuf, (Stamp, Option<Arc<String>>)>,
}

impl Bases {
    /// What the index holds of `file`, if it was fetched while the
    /// index stood as it does now.
    fn get(&self, file: &Path, now: Stamp) -> Option<Option<Arc<String>>> {
        self.held
            .get(file)
            .filter(|(then, _)| *then == now)
            .map(|(_, base)| base.clone())
    }

    /// Keeps what the index held of `file`, fetched after the index
    /// was seen to stand as `then`.
    fn keep(&mut self, file: PathBuf, then: Stamp, base: Option<Arc<String>>) {
        if self.held.len() >= BASES_KEPT && !self.held.contains_key(&file) {
            self.held.clear();
        }
        self.held.insert(file, (then, base));
    }
}

/// Where the index file of the worktree at `root` is: in its `.git`
/// folder, or, for a worktree or submodule whose `.git` is a file, in
/// the folder that file names. None if that cannot be told, or if git
/// is told to keep its index somewhere else.
fn index_file(root: &Path) -> Option<PathBuf> {
    if std::env::var_os("GIT_INDEX_FILE").is_some() || std::env::var_os("GIT_DIR").is_some() {
        return None;
    }
    let dot = root.join(".git");
    if fs::metadata(&dot).ok()?.is_dir() {
        return Some(dot.join("index"));
    }
    let said = fs::read_to_string(&dot).ok()?;
    let folder = said.lines().next()?.strip_prefix("gitdir:")?.trim();
    Some(root.join(folder).join("index"))
}

/// Which line of work something joins.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Lane {
    /// What is done in the repository itself.
    Here,
    /// What goes to a remote and may take as long as a network does.
    Remote,
    /// Comparing texts, which asks nothing of git and is not to wait
    /// behind anything that does.
    Compare,
}

/// The work git is doing for the engine, and what has come of it.
type DiscardReviews = VecDeque<((u64, Vec<String>), Vec<String>)>;
pub(crate) struct GitWork {
    discards: Arc<Mutex<DiscardReviews>>,
    /// Where git is looked for before the search path.
    folders: Vec<PathBuf>,
    /// The program to run, if one was named outright.
    program: Option<PathBuf>,
    /// What every run is also told. For tests.
    env: Vec<(String, String)>,
    /// The git that was found, once it has been looked for.
    found: Option<Option<Git>>,
    last_request: u64,
    /// The documents let go of (`git.untrack`), each with the last
    /// request there was then: what the index holds of one, fetched
    /// for a request made before it was let go of, is not kept.
    let_go: HashMap<u64, u64>,
    /// How many times the index's text of a file has been kept.
    last_serial: u64,
    /// What the index held of files when last fetched, so that a file
    /// is not fetched again while the index has not moved. Shared with
    /// the threads that fetch.
    bases: Arc<Mutex<Bases>>,
    /// A thread for each line of work of each repository, by the
    /// folder it was asked about.
    lines: HashMap<(PathBuf, Lane), Sender<Task>>,
    finished: Receiver<Done>,
    finish: Sender<Done>,
    /// What has happened and has not yet been handed over.
    events: VecDeque<Value>,
    /// What goes to a remote and has not been answered, by request:
    /// a way to call each off.
    remote: HashMap<u64, Watch>,
    /// How far each request that goes to a remote has got, as git said
    /// it: its request, its open folder, and what git said.
    heard: Receiver<(u64, u64, Progress)>,
    hear: Sender<(u64, u64, Progress)>,
    /// What has been told of how far each request has got.
    told: HashMap<u64, Told>,
}

/// What has been told of how far one request has got, and what has
/// been heard since and held back.
struct Told {
    /// The phase last told of, and when.
    phase: String,
    at: Instant,
    /// The latest heard that has not been told.
    held: Option<Value>,
}

/// How often how far a phase has got is told, at most.
const TELL_EVERY: Duration = Duration::from_millis(100);

/// How far `request` has got, as an event.
fn progress_event(request: u64, workspace: u64, progress: &Progress) -> Value {
    json!({
        "type": "progress",
        "request": request,
        "workspace": workspace,
        "phase": progress.phase,
        "done": progress.done,
        "total": progress.total,
        "percent": progress.percent(),
    })
}

impl Default for GitWork {
    fn default() -> Self {
        let (finish, finished) = mpsc::channel();
        let (hear, heard) = mpsc::channel();
        Self {
            folders: Vec::new(),
            program: None,
            env: Vec::new(),
            found: None,
            discards: Arc::default(),
            last_request: 0,
            let_go: HashMap::new(),
            last_serial: 0,
            bases: Arc::default(),
            lines: HashMap::new(),
            finished,
            finish,
            events: VecDeque::new(),
            remote: HashMap::new(),
            heard,
            hear,
            told: HashMap::new(),
        }
    }
}

/// How a refusal is told: a word to switch on, and git's or drift's own
/// words for a person.
fn refusal(error: &Error) -> Value {
    let code = match error {
        Error::NoGit => "no_git",
        Error::NotARepository(_) => "not_a_repository",
        Error::Failed(_) => "git_failed",
        Error::Io(_) => "io",
        Error::Unreadable(_) => "git_unreadable",
        Error::Refused(_) => "refused",
        Error::Cancelled => "cancelled",
    };
    json!({"code": code, "message": error.to_string()})
}

impl GitWork {
    /// The git to run, looked for the first time it is wanted.
    pub(crate) fn git(&mut self) -> Option<Git> {
        if self.found.is_none() {
            let found = match &self.program {
                Some(program) => Some(Git::at(program)),
                None => Git::find(&self.folders),
            };
            self.found = Some(found.map(|git| {
                self.env
                    .iter()
                    .fold(git, |git, (key, value)| git.with_env(key, value))
            }));
        }
        self.found.clone().flatten()
    }

    /// Starts `work` in the repository `folder` is in, on behalf of
    /// the open folder `workspace`, and gives back the answer to give
    /// at once: the request's number. `absent` is what to say if the
    /// folder is in no repository, where that is not a refusal.
    fn start(
        &mut self,
        (workspace, folder): (u64, PathBuf),
        lane: Lane,
        changes: bool,
        absent: Option<Value>,
        work: Work,
    ) -> Value {
        self.last_request += 1;
        let request = self.last_request;
        let git = self.git();
        let root = folder.clone();
        let task: Task = Box::new(move || {
            let outcome = match git {
                None => Err(Error::NoGit),
                Some(git) => match (Repo::discover(&git, &root), absent) {
                    (Err(Error::NotARepository(_)), Some(absent)) => Ok(Answer::Said(absent)),
                    (found, _) => found.and_then(|repo| work(&repo)),
                },
            };
            Done {
                request,
                workspace,
                // Asked about and not done, nothing has changed. Done
                // or refused part way, something may have.
                changed: changes && !matches!(outcome, Ok(Answer::Ask { .. })),
                outcome,
            }
        });
        self.send((folder, lane), task);
        json!({"request": request})
    }

    /// Hands `task` to the thread of one line of work, started if this
    /// is the first thing asked of it.
    fn send(&mut self, line: (PathBuf, Lane), task: Task) {
        let finish = self.finish.clone();
        let line = self.lines.entry(line).or_insert_with(|| {
            let (send, tasks) = mpsc::channel::<Task>();
            thread::spawn(move || {
                for task in tasks {
                    if finish.send(task()).is_err() {
                        break;
                    }
                }
            });
            send
        });
        // A line whose thread has gone cannot be: it ends only when
        // this end of it is let go.
        let _ = line.send(task);
    }

    /// Whether `request` has been answered and not yet handed over.
    fn answered(&self, request: u64) -> bool {
        self.events
            .iter()
            .any(|event| event["type"] == "answer" && event["request"] == request)
    }

    /// Whether a comparison of `doc` has come in and not yet been
    /// handed over.
    fn compared(&self, doc: u64) -> bool {
        self.events
            .iter()
            .any(|event| event["type"] == "lines" && event["doc"] == doc)
    }

    /// Takes in what has been heard of how far requests have got: each
    /// told at once if it is of a phase not yet told of or enough time
    /// has gone by, else held back, the latest in place of the one
    /// before. With `answered`, the request is over, and whatever is
    /// held back of it is told now.
    fn hear(&mut self, answered: Option<u64>) {
        while let Ok((request, workspace, progress)) = self.heard.try_recv() {
            let event = progress_event(request, workspace, &progress);
            let now = Instant::now();
            match self.told.get_mut(&request) {
                Some(told) if told.phase == progress.phase && now - told.at < TELL_EVERY => {
                    told.held = Some(event);
                }
                Some(told) => {
                    // The last of the phase before, first.
                    self.events.extend(told.held.take());
                    self.events.push_back(event);
                    told.phase = progress.phase;
                    told.at = now;
                }
                None => {
                    self.events.push_back(event);
                    self.told.insert(
                        request,
                        Told {
                            phase: progress.phase,
                            at: now,
                            held: None,
                        },
                    );
                }
            }
        }
        for (request, told) in &mut self.told {
            if (Some(*request) == answered || told.at.elapsed() >= TELL_EVERY)
                && let Some(held) = told.held.take()
            {
                self.events.push_back(held);
                told.at = Instant::now();
            }
        }
        if let Some(answered) = answered {
            self.told.remove(&answered);
            self.remote.remove(&answered);
        }
    }

    /// Lets go of the lines of work for `folder`: it is no longer open.
    pub(crate) fn forget(&mut self, folder: &Path) {
        self.lines.retain(|(root, _), _| root != folder);
    }
}

fn said(value: &impl Serialize) -> Outcome {
    serde_json::to_value(value)
        .map(Answer::Said)
        .map_err(|error| Error::Unreadable(error.to_string()))
}

/// Done, with nothing to say.
fn done(_: ()) -> Outcome {
    Ok(Answer::Said(json!({})))
}

fn ask(message: String, detail: String) -> Outcome {
    Ok(Answer::Ask { message, detail })
}

/// "1 commit", "3 commits".
fn counted(count: u32, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

const FOR_GOOD: &str = "This cannot be undone.";

impl Engine {
    /// Takes in one finished piece of work: as the events it is, and
    /// for what is kept with a document, as that.
    fn git_took(&mut self, done: Done) {
        // How far it got comes before what it came to. Whatever it
        // heard was sent before it was done, so is here to be taken.
        self.git.hear(Some(done.request));
        let answer =
            |result: Value| json!({"type": "answer", "request": done.request, "result": result});
        match done.outcome {
            Ok(Answer::Said(result)) => self.git.events.push_back(answer(result)),
            Ok(Answer::Ask { message, detail }) => self.git.events.push_back(answer(
                json!({"confirm": {"message": message, "detail": detail}}),
            )),
            Ok(Answer::Base { doc, base }) => {
                self.git
                    .events
                    .push_back(answer(json!({"tracked": base.is_some()})));
                let let_go = self
                    .git
                    .let_go
                    .get(&doc)
                    .is_some_and(|last| done.request <= *last);
                if let Some(document) = self.documents.get_mut(&doc).filter(|_| !let_go) {
                    self.git.last_serial += 1;
                    let serial = self.git.last_serial;
                    document.tracked = base.map(|base| Tracked {
                        serial,
                        base,
                        changes: Vec::new(),
                        at: None,
                        comparing: false,
                    });
                    // What was marked is of another text of the index,
                    // or of none: whoever draws it draws again.
                    self.git
                        .events
                        .push_back(json!({"type": "lines", "doc": doc}));
                }
            }
            Ok(Answer::Lines {
                doc,
                serial,
                at,
                changes,
            }) => {
                let current = self
                    .documents
                    .get_mut(&doc)
                    .and_then(|document| document.tracked.as_mut())
                    .filter(|tracked| tracked.serial == serial);
                if let Some(tracked) = current {
                    tracked.comparing = false;
                    tracked.changes = changes;
                    tracked.at = Some(at);
                    self.git
                        .events
                        .push_back(json!({"type": "lines", "doc": doc}));
                }
            }
            Err(error) => self.git.events.push_back(
                json!({"type": "answer", "request": done.request, "error": refusal(&error)}),
            ),
        }
        if done.changed {
            self.git
                .events
                .push_back(json!({"type": "changed", "workspace": done.workspace}));
        }
    }

    /// Takes in everything that has finished, and has every document
    /// whose text has changed since it was last compared with the
    /// index compared again: on a thread of its own, with a copy of
    /// the text that is a pointer and not the text.
    fn git_take_in(&mut self) {
        self.git.hear(None);
        while let Ok(done) = self.git.finished.try_recv() {
            self.git_took(done);
        }
        let mut stale = Vec::new();
        for document in self.documents.values_mut() {
            let stamp = document.text_stamp();
            let Some(tracked) = document.tracked.as_mut() else {
                continue;
            };
            if tracked.comparing || tracked.at == Some(stamp) {
                continue;
            }
            tracked.comparing = true;
            stale.push((
                document.id,
                tracked.serial,
                stamp,
                Arc::clone(&tracked.base),
                document.buffer.text().clone(),
            ));
        }
        for (doc, serial, at, base, text) in stale {
            let task: Task = Box::new(move || Done {
                request: 0,
                workspace: 0,
                changed: false,
                outcome: Ok(Answer::Lines {
                    doc,
                    serial,
                    at,
                    changes: changed(&base, &text.to_string()),
                }),
            });
            self.git.send((PathBuf::new(), Lane::Compare), task);
        }
    }

    /// Whether any document is being compared with the index.
    fn git_is_comparing(&self) -> bool {
        self.documents.values().any(|document| {
            document
                .tracked
                .as_ref()
                .is_some_and(|tracked| tracked.comparing)
        })
    }

    /// Hands over what has happened, and says whether more is on its
    /// way without being asked for.
    fn git_hand_over(&mut self) -> Value {
        let events: Vec<Value> = self.git.events.drain(..).collect();
        json!({"events": events, "busy": self.git_is_comparing()})
    }

    /// Starts `work` in the repository the open folder `workspace` is
    /// in.
    fn git_start(
        &mut self,
        workspace: u64,
        lane: Lane,
        changes: bool,
        work: impl FnOnce(&Repo) -> Outcome + Send + 'static,
    ) -> Result<Value, CommandError> {
        let folder = self.workspace(workspace)?.root().to_path_buf();
        Ok(self
            .git
            .start((workspace, folder), lane, changes, None, Box::new(work)))
    }

    /// Starts `work`, which goes to a remote, in the repository the
    /// open folder `workspace` is in: on that repository's line for
    /// what goes to a remote, with a [`Watch`] that tells how far it
    /// has got and can call it off.
    fn git_remote(
        &mut self,
        workspace: u64,
        work: impl FnOnce(&Repo, &Watch) -> Outcome + Send + 'static,
    ) -> Result<Value, CommandError> {
        let folder = self.workspace(workspace)?.root().to_path_buf();
        // The number `start` gives it, next.
        let request = self.git.last_request + 1;
        let hear = self.git.hear.clone();
        let watch = Watch::new().hearing(move |progress| {
            let _ = hear.send((request, workspace, progress));
        });
        self.git.remote.insert(request, watch.clone());
        let started = self.git.start(
            (workspace, folder),
            Lane::Remote,
            true,
            None,
            Box::new(move |repo| work(repo, &watch)),
        );
        debug_assert_eq!(started["request"], request);
        Ok(started)
    }

    /// Looks something up in the repository.
    fn git_read(
        &mut self,
        workspace: u64,
        work: impl FnOnce(&Repo) -> Outcome + Send + 'static,
    ) -> Result<Value, CommandError> {
        self.git_start(workspace, Lane::Here, false, work)
    }

    /// Does something to the repository.
    fn git_do(
        &mut self,
        workspace: u64,
        work: impl FnOnce(&Repo) -> Outcome + Send + 'static,
    ) -> Result<Value, CommandError> {
        self.git_start(workspace, Lane::Here, true, work)
    }
}

#[derive(Deserialize)]
struct In {
    workspace: u64,
}

#[derive(Deserialize)]
struct ConfigureArgs {
    /// The folders to look for git in, before the search path.
    path: Option<Vec<String>>,
    /// The program to run, wherever it is.
    program: Option<String>,
    /// What every run of git is also told. For tests, which keep a
    /// person's own settings out of what they make.
    env: Option<HashMap<String, String>>,
}

/// Says where git is, or is to be looked for.
fn git_configure(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ConfigureArgs { path, program, env } = parse(args)?;
    let git = &mut engine.git;
    if let Some(path) = path {
        git.folders = path.into_iter().map(PathBuf::from).collect();
    }
    if let Some(program) = program {
        git.program = Some(PathBuf::from(program));
    }
    if let Some(env) = env {
        git.env = env.into_iter().collect();
        git.env.sort();
    }
    git.found = None;
    Ok(Value::Null)
}

/// Where the checkout is and what has changed in it. A folder that is
/// in no repository answers `{"repository": false}`.
fn git_status(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    let folder = engine.workspace(workspace)?.root().to_path_buf();
    let work: Work = Box::new(|repo| {
        let status = repo.status()?;
        Ok(Answer::Said(json!({
            "repository": true,
            "root": repo.root(),
            "head": status.head,
            "entries": status.entries,
        })))
    });
    Ok(engine.git.start(
        (workspace, folder),
        Lane::Here,
        false,
        Some(json!({"repository": false})),
        work,
    ))
}

#[derive(Deserialize)]
struct DiffArgs {
    workspace: u64,
    path: String,
    /// What is staged, rather than what is not.
    #[serde(default)]
    staged: bool,
    /// What this commit did to the file, rather than what has changed
    /// since the last.
    commit: Option<String>,
    /// What the file was called before the commit, if it renamed it.
    from: Option<String>,
}

/// The changes to a file: what is not staged, what is, or what a
/// commit did. Each changed line that stands in place of another says
/// what changed inside it.
fn git_diff(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DiffArgs {
        workspace,
        path,
        staged,
        commit,
        from,
    } = parse(args)?;
    if let Some(commit) = commit {
        return engine.git_read(workspace, move |repo| {
            said(&repo.commit_diff(&commit, &path, from.as_deref())?)
        });
    }
    let side = if staged { Side::Index } else { Side::Worktree };
    engine.git_read(workspace, move |repo| {
        let diff = repo.diff(&path, side)?;
        let mut value = json!(diff);
        value["review"] = json!(repo.review_key(&diff, side));
        Ok(Answer::Said(value))
    })
}

#[derive(Deserialize)]
struct ShowArgs {
    workspace: u64,
    commit: String,
}

/// A commit: itself as the log lists it, its whole message, and the
/// files it changed.
fn git_show(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ShowArgs { workspace, commit } = parse(args)?;
    engine.git_read(workspace, move |repo| said(&repo.show(&commit)?))
}

#[derive(Deserialize)]
struct PathsArgs {
    review: Option<String>,
    workspace: u64,
    paths: Vec<String>,
    #[serde(default)]
    confirmed: bool,
}

fn borrowed(paths: &[String]) -> Vec<&str> {
    paths.iter().map(String::as_str).collect()
}

fn git_stage(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PathsArgs {
        review,
        workspace,
        paths,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        if let Some(key) = review.as_deref() {
            let [path] = paths.as_slice() else {
                return Err(Error::Refused("Review one file at a time".into()));
            };
            repo.reviewed_diff(path, Side::Worktree, Some(key))?;
        }
        repo.stage(&borrowed(&paths)).and_then(done)
    })
}

fn git_unstage(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PathsArgs {
        workspace, paths, ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.unstage(&borrowed(&paths)).and_then(done)
    })
}

fn git_stage_all(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_do(workspace, |repo| repo.stage_all().and_then(done))
}

fn git_unstage_all(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_do(workspace, |repo| repo.unstage_all().and_then(done))
}

#[derive(Deserialize)]
struct HunkArgs {
    review: Option<String>,
    workspace: u64,
    path: String,
    /// Which hunk of the file's changes, from 0.
    hunk: usize,
    /// Which lines of the hunk, counting every one of its lines from 0.
    #[serde(default)]
    lines: Vec<usize>,
    #[serde(default)]
    confirmed: bool,
}

fn git_stage_hunk(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HunkArgs {
        review,
        workspace,
        path,
        hunk,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.reviewed_stage_hunk(&path, hunk, review.as_deref())
            .and_then(done)
    })
}

fn git_unstage_hunk(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HunkArgs {
        review,
        workspace,
        path,
        hunk,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.reviewed_unstage_hunk(&path, hunk, review.as_deref())
            .and_then(done)
    })
}

fn git_stage_lines(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HunkArgs {
        review,
        workspace,
        path,
        hunk,
        lines,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.reviewed_stage_lines(&path, hunk, &lines, review.as_deref())
            .and_then(done)
    })
}

fn git_unstage_lines(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HunkArgs {
        review,
        workspace,
        path,
        hunk,
        lines,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.reviewed_unstage_lines(&path, hunk, &lines, review.as_deref())
            .and_then(done)
    })
}

/// Throws away what is not staged of some files. Asks first.
fn git_discard(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PathsArgs {
        review,
        workspace,
        paths,
        confirmed,
    } = parse(args)?;
    let pending = engine.git.discards.clone();
    engine.git_do(workspace, move |repo| {
        if let Some(key) = review.as_deref() {
            let [path] = paths.as_slice() else {
                return Err(Error::Refused("Review one file at a time".into()));
            };
            repo.reviewed_diff(path, Side::Worktree, Some(key))?;
        }
        // Both shells round-trip paths and workspace. Remember the entire set
        // on the worker so a second change cannot hide behind the first path.
        let identity = (workspace, paths.clone());
        let mut states = paths
            .iter()
            .map(|path| {
                repo.diff(path, Side::Worktree)
                    .map(|diff| repo.review_key(&diff, Side::Worktree))
            })
            .collect::<Result<Vec<_>, _>>()?;
        states.push(repo.discard_index_key(&borrowed(&paths))?);
        {
            let mut pending = pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let previous = pending
                .iter()
                .position(|(id, _)| id == &identity)
                .and_then(|i| pending.remove(i));
            if confirmed {
                if previous.is_none_or(|(_, old)| old != states) {
                    return Err(Error::Refused(
                        "The selection changed. Review the files before discarding.".into(),
                    ));
                }
            } else {
                if pending.len() >= 64 {
                    pending.pop_front();
                }
                pending.push_back((identity, states));
            }
        }
        if confirmed {
            return repo.discard(&borrowed(&paths)).and_then(done);
        }
        let status = repo.status()?;
        let unknown: Vec<&str> = paths
            .iter()
            .map(String::as_str)
            .filter(|path| {
                status
                    .entries
                    .iter()
                    .any(|entry| entry.path == *path && entry.worktree == Change::Untracked)
            })
            .collect();
        let message = match paths.as_slice() {
            [one] => format!("Discard the changes to {one}?"),
            many => format!("Discard the changes to {} files?", many.len()),
        };
        let mut detail = String::new();
        if unknown.len() < paths.len() {
            detail.push_str("What git knows goes back to what is staged. ");
        }
        match unknown.as_slice() {
            [] => {}
            [one] => detail.push_str(&format!("{one} is not known to git and will be deleted. ")),
            many => detail.push_str(&format!(
                "{} are not known to git and will be deleted. ",
                many.join(", ")
            )),
        }
        ask(message, detail + FOR_GOOD)
    })
}

/// Throws away one hunk of what is not staged of a file. Asks first.
fn git_discard_hunk(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HunkArgs {
        review,
        workspace,
        path,
        hunk,
        confirmed,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        if confirmed {
            return repo
                .reviewed_discard_hunk(&path, hunk, review.as_deref())
                .and_then(done);
        }
        ask(
            format!("Discard this change to {path}?"),
            format!("Its lines go back to what is staged. {FOR_GOOD}"),
        )
    })
}

/// Throws away some lines of a hunk of what is not staged of a file.
/// Asks first.
fn git_discard_lines(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HunkArgs {
        review,
        workspace,
        path,
        hunk,
        lines,
        confirmed,
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        if confirmed {
            return repo
                .reviewed_discard_lines(&path, hunk, &lines, review.as_deref())
                .and_then(done);
        }
        ask(
            format!("Discard this change to {path}?"),
            format!("Its lines go back to what is staged. {FOR_GOOD}"),
        )
    })
}

#[derive(Deserialize)]
struct CommitArgs {
    workspace: u64,
    message: String,
    /// Put it in place of the last commit.
    #[serde(default)]
    amend: bool,
}

/// Commits what is staged. Its answer is the commit. Amending with an
/// empty message keeps the message the last commit had.
fn git_commit(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CommitArgs {
        workspace,
        message,
        amend,
    } = parse(args)?;
    engine.git_do(workspace, move |repo| said(&repo.commit(&message, amend)?))
}

fn usual_count() -> usize {
    200
}

#[derive(Deserialize)]
struct LogArgs {
    workspace: u64,
    #[serde(default = "usual_count")]
    count: usize,
    #[serde(default)]
    skip: usize,
    /// Of every branch, not only the one checked out.
    #[serde(default)]
    all: bool,
    /// Only the commits that changed this file.
    path: Option<String>,
    /// The commit each column of the graph was waiting for under the
    /// last commit of the page before: what that page answered.
    #[serde(default)]
    waiting: Vec<Option<String>>,
}

/// The log, and where each of its commits goes in a drawing of it.
fn git_log(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let LogArgs {
        workspace,
        count,
        skip,
        all,
        path,
        waiting,
    } = parse(args)?;
    engine.git_read(workspace, move |repo| {
        let commits = repo.log(count, skip, all, path.as_deref())?;
        let (graph, waiting) = graph_from(&waiting, &commits);
        said(&json!({"graph": graph, "waiting": waiting, "commits": commits}))
    })
}

#[derive(Deserialize)]
struct BlameArgs {
    workspace: u64,
    path: String,
    /// The open document to lay to commits as it is now, saved or not,
    /// in place of the file as it is on disk.
    doc: Option<u64>,
}

fn git_blame(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let BlameArgs {
        workspace,
        path,
        doc,
    } = parse(args)?;
    // A copy of the text as it is now: a pointer, not the text.
    let text = match doc {
        Some(doc) => Some(engine.document_mut(doc)?.buffer.text().clone()),
        None => None,
    };
    engine.git_read(workspace, move |repo| {
        let text = text.map(|text| text.to_string());
        let lines = repo.blame(&path, text.as_ref().map(String::as_bytes))?;
        said(&json!({"lines": lines}))
    })
}

#[derive(Deserialize)]
struct HistoryArgs {
    workspace: u64,
    path: String,
    /// The stretch of lines, from 0 and both counted, in the text as it
    /// is now.
    start: u32,
    end: u32,
    /// The open document whose text that is, saved or not, in place of
    /// the file as it is on disk.
    doc: Option<u64>,
    /// What the lines define, if it is known.
    name: Option<String>,
}

/// The versions of a stretch of a file's lines, newest first, through
/// renames and moves: a function's history.
fn git_history(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HistoryArgs {
        workspace,
        path,
        start,
        end,
        doc,
        name,
    } = parse(args)?;
    if start > end {
        return Err(CommandError::new(
            "bad_arguments",
            "a stretch of lines ends where it starts or after",
        ));
    }
    // A copy of the text as it is now: a pointer, not the text.
    let text = match doc {
        Some(doc) => Some(engine.document_mut(doc)?.buffer.text().clone()),
        None => None,
    };
    engine.git_read(workspace, move |repo| {
        let text = text.map(|text| text.to_string());
        let versions = repo.history_of(&path, start, end, text.as_deref(), name.as_deref())?;
        said(&json!({"versions": versions}))
    })
}

#[derive(Deserialize)]
struct CountArgs {
    workspace: u64,
    #[serde(default = "usual_count")]
    count: usize,
}

fn git_reflog(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CountArgs { workspace, count } = parse(args)?;
    engine.git_read(workspace, move |repo| {
        said(&json!({"entries": repo.reflog(count)?}))
    })
}

fn git_branches(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_read(workspace, |repo| {
        said(&json!({"branches": repo.branches()?}))
    })
}

#[derive(Deserialize)]
struct BranchArgs {
    workspace: u64,
    name: String,
    /// The commit or branch to start a new branch from.
    base: Option<String>,
    /// Check a new branch out once it is made.
    #[serde(default)]
    switch: bool,
    /// Switch to what is named with no branch checked out: a tag, or
    /// a commit.
    #[serde(default)]
    detach: bool,
    #[serde(default)]
    confirmed: bool,
}

fn git_branch_create(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let BranchArgs {
        workspace,
        name,
        base,
        switch,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.create_branch(&name, base.as_deref(), switch)
            .and_then(done)
    })
}

/// Checks out a branch; or with `detach`, the commit a tag or anything
/// else names, with no branch checked out.
fn git_switch(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let BranchArgs {
        workspace,
        name,
        detach,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        if detach {
            repo.switch_detached(&name).and_then(done)
        } else {
            repo.switch(&name).and_then(done)
        }
    })
}

/// Deletes a branch. Asks first if it has commits that are nowhere
/// else.
fn git_branch_delete(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let BranchArgs {
        workspace,
        name,
        confirmed,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        let lost = repo.unmerged_commits(&name)?;
        if lost > 0 && !confirmed {
            let commits = counted(lost, "commit is", "commits are");
            return ask(
                format!("Delete the branch {name}?"),
                format!("{commits} on no other branch and would be lost. {FOR_GOOD}"),
            );
        }
        // Nothing is lost, or it has been asked about: either way it
        // is not git's to refuse on that account.
        repo.delete_branch(&name, true).and_then(done)
    })
}

#[derive(Deserialize)]
struct RenameArgs {
    workspace: u64,
    from: String,
    to: String,
}

fn git_branch_rename(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let RenameArgs {
        workspace,
        from,
        to,
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.rename_branch(&from, &to).and_then(done)
    })
}

fn git_tags(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_read(workspace, |repo| said(&json!({"tags": repo.tags()?})))
}

#[derive(Deserialize)]
struct TagArgs {
    workspace: u64,
    name: String,
    /// The commit or branch to put a new tag on.
    target: Option<String>,
    /// What a new tag says, which makes it annotated.
    message: Option<String>,
    #[serde(default)]
    confirmed: bool,
}

fn git_tag_create(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TagArgs {
        workspace,
        name,
        target,
        message,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.create_tag(&name, target.as_deref(), message.as_deref())
            .and_then(done)
    })
}

/// Deletes a tag, here only. Asks first, saying which commit it is on:
/// an annotated tag's message is lost with it, and the name is.
fn git_tag_delete(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TagArgs {
        workspace,
        name,
        confirmed,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        if confirmed {
            return repo.delete_tag(&name).and_then(done);
        }
        let Some(tag) = repo.tags()?.into_iter().find(|tag| tag.name == name) else {
            return Err(Error::Refused(format!("there is no tag {name}")));
        };
        let short: String = tag.commit.chars().take(7).collect();
        let what = if tag.annotated {
            "Its message is lost with it; the commit is not."
        } else {
            "The commit is not lost."
        };
        ask(
            format!("Delete the tag {name}?"),
            format!(
                "It is on commit {short}. {what} A remote that has the tag keeps it. {FOR_GOOD}"
            ),
        )
    })
}

/// Pushes one tag to the remote the branch follows, or `origin`. It
/// can be called off, as a push can.
fn git_tag_push(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TagArgs {
        workspace, name, ..
    } = parse(args)?;
    engine.git_remote(workspace, move |repo, watch| {
        repo.push_tag_with(&name, watch).and_then(done)
    })
}

fn git_stashes(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_read(workspace, |repo| said(&json!({"stashes": repo.stashes()?})))
}

#[derive(Deserialize)]
struct StashArgs {
    workspace: u64,
    /// What to say of it.
    message: Option<String>,
    /// Put away the files git does not know too.
    #[serde(default)]
    untracked: bool,
    /// Put away only what has changed in these files, relative to the
    /// repository's top; none, or left out, is everything.
    #[serde(default)]
    paths: Vec<String>,
}

/// Puts away what has changed, or what has in some files. Says
/// whether there was anything.
fn git_stash(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StashArgs {
        workspace,
        message,
        untracked,
        paths,
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        said(&json!({"stashed": repo.stash_some(message.as_deref(), untracked, &paths)?}))
    })
}

#[derive(Deserialize)]
struct StashedArgs {
    workspace: u64,
    /// Which stash, the newest 0.
    index: usize,
    #[serde(default)]
    confirmed: bool,
}

fn git_stash_apply(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StashedArgs {
        workspace, index, ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.stash_apply(index).and_then(done)
    })
}

fn git_stash_pop(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StashedArgs {
        workspace, index, ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| repo.stash_pop(index).and_then(done))
}

/// Lets a stash go. Asks first.
fn git_stash_drop(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StashedArgs {
        workspace,
        index,
        confirmed,
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        if confirmed {
            return repo.stash_drop(index).and_then(done);
        }
        let Some(stash) = repo.stashes()?.into_iter().nth(index) else {
            return Err(Error::Refused("there is no such stash".to_string()));
        };
        ask(
            format!("Drop {}: {}?", stash.name, stash.message),
            format!("What it holds is in no branch. {FOR_GOOD}"),
        )
    })
}

fn git_fetch(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_remote(workspace, |repo, watch| {
        repo.fetch_with(watch).and_then(done)
    })
}

fn git_pull(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_remote(workspace, |repo, watch| {
        repo.pull_with(watch).and_then(done)
    })
}

#[derive(Deserialize)]
struct CancelArgs {
    request: u64,
}

/// Calls off a fetch, a pull, or a push, running or waiting its turn.
/// Answers at once whether there was one to call off; the request's
/// own answer, when it comes, is a refusal that says it was called
/// off. Anything else, or anything already over, is not called off.
fn git_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CancelArgs { request } = parse(args)?;
    // Over, if its answer is in, even if not yet handed over.
    engine.git_take_in();
    let watch = engine.git.remote.get(&request);
    let cancelled = watch.is_some_and(|watch| !watch.called_off());
    if let Some(watch) = watch {
        watch.call_off();
    }
    Ok(json!({"cancelled": cancelled}))
}

#[derive(Deserialize)]
struct PushArgs {
    workspace: u64,
    /// Overwrite what the remote has, if it is still what was last
    /// seen there. There is no overwriting without that check.
    #[serde(default)]
    force: bool,
    /// Push to a branch of the same name, and follow it.
    #[serde(default)]
    set_upstream: bool,
    #[serde(default)]
    confirmed: bool,
}

/// Pushes the branch that is checked out. Asks first if told to
/// overwrite.
fn git_push(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PushArgs {
        workspace,
        force,
        set_upstream,
        confirmed,
    } = parse(args)?;
    engine.git_remote(workspace, move |repo, watch| {
        if force && !confirmed {
            let head = repo.status()?.head;
            let Some(upstream) = head.upstream else {
                return Err(Error::Refused(
                    "this branch follows no branch on a remote, so there is nothing to overwrite"
                        .to_string(),
                ));
            };
            let detail = if head.behind == 0 {
                "Nothing that has been fetched from it would be lost. If it has changed since \
                 it was last fetched, git refuses."
                    .to_string()
            } else {
                let commits = counted(head.behind, "commit there is", "commits there are");
                format!(
                    "{commits} not here and would be removed from it. If it has changed since \
                     it was last fetched, git refuses."
                )
            };
            return ask(format!("Overwrite {upstream} with what is here?"), detail);
        }
        let how = match (force, set_upstream) {
            (true, _) => Push::ForceWithLease,
            (false, true) => Push::SetUpstream,
            (false, false) => Push::Plain,
        };
        repo.push_with(how, watch).and_then(done)
    })
}

fn git_worktrees(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_read(workspace, |repo| {
        said(&json!({"worktrees": repo.worktrees()?}))
    })
}

/// Every submodule the repository records, with how each stands.
fn git_submodules(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_read(workspace, |repo| {
        said(&json!({"submodules": repo.submodules()?}))
    })
}

#[derive(Deserialize)]
struct SubmoduleUpdateArgs {
    workspace: u64,
    /// The submodules to update, by path: every one, if none.
    #[serde(default)]
    paths: Vec<String>,
    /// Clone those not yet checked out.
    #[serde(default)]
    init: bool,
    #[serde(default)]
    confirmed: bool,
}

/// The question to ask before updating `at_risk`, the submodules that
/// have moved or have changes of their own; none if there are none.
fn submodules_at_risk(at_risk: &[Submodule]) -> Option<Outcome> {
    let first = at_risk.first()?;
    let message = if at_risk.len() == 1 {
        format!("Update the submodule {}?", first.path)
    } else {
        format!("Update {} submodules?", at_risk.len())
    };
    let said: Vec<String> = at_risk
        .iter()
        .map(|submodule| match submodule.state {
            SubmoduleState::Moved => format!(
                "{} has another commit checked out than the one recorded",
                submodule.path
            ),
            _ => format!("{} has changes of its own", submodule.path),
        })
        .collect();
    Some(ask(
        message,
        format!(
            "{}. Each is put back at the commit recorded: commits made in one on no branch \
             would then be on none, and git refuses to check out over changes it would lose.",
            said.join("; ")
        ),
    ))
}

/// Checks out in each submodule the commit the repository records for
/// it, cloning those not yet checked out if told to `init`. It may go
/// to the network, so it is on the remote line, says how far it has
/// got, and can be called off, as a fetch can. Asks first if one of
/// them has moved to another commit or has changes of its own.
fn git_submodule_update(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SubmoduleUpdateArgs {
        workspace,
        paths,
        init,
        confirmed,
    } = parse(args)?;
    engine.git_remote(workspace, move |repo, watch| {
        if !confirmed {
            let at_risk: Vec<Submodule> = repo
                .submodules()?
                .into_iter()
                .filter(|submodule| paths.is_empty() || paths.contains(&submodule.path))
                .filter(|submodule| {
                    matches!(
                        submodule.state,
                        SubmoduleState::Moved | SubmoduleState::Changed
                    )
                })
                .collect();
            if let Some(question) = submodules_at_risk(&at_risk) {
                return question;
            }
        }
        repo.update_submodules_with(init, &borrowed(&paths), watch)
            .and_then(done)
    })
}

#[derive(Deserialize)]
struct WorktreeAddArgs {
    workspace: u64,
    /// The folder to make it in.
    path: String,
    /// A new branch to make for it.
    branch: Option<String>,
    /// Where to start that branch from.
    base: Option<String>,
    /// A branch there already is, to check out in it.
    existing: Option<String>,
    /// A commit to check out in it by itself.
    detached: Option<String>,
}

/// Makes a worktree: on a new `branch` (from `base`), of an `existing`
/// branch, or of a commit `detached`. One of the three.
fn git_worktree_add(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorktreeAddArgs {
        workspace,
        path,
        branch,
        base,
        existing,
        detached,
    } = parse(args)?;
    let new = match (branch, existing, detached) {
        (Some(name), None, None) => NewWorktree::Branch { name, base },
        (None, Some(branch), None) => NewWorktree::Existing(branch),
        (None, None, Some(commit)) => NewWorktree::Detached(commit),
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "a new worktree is on a new \"branch\", an \"existing\" one, or a commit \
                 \"detached\": one of the three",
            ));
        }
    };
    engine.git_do(workspace, move |repo| {
        repo.add_worktree(Path::new(&path), &new).and_then(done)
    })
}

#[derive(Deserialize)]
struct WorktreeArgs {
    workspace: u64,
    path: String,
    /// Why it is being locked.
    reason: Option<String>,
    #[serde(default)]
    confirmed: bool,
}

/// Removes a worktree's folder. Asks first if work in it would be
/// lost.
fn git_worktree_remove(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorktreeArgs {
        workspace,
        path,
        confirmed,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        let (changes, locked) = repo
            .worktrees()?
            .into_iter()
            .find(|worktree| worktree.path == path)
            .map_or((0, None), |worktree| (worktree.changes, worktree.locked));
        if let Some(reason) = &locked
            && !confirmed
        {
            let why = if reason.is_empty() {
                "It is locked.".to_string()
            } else {
                format!("It is locked: {reason}.")
            };
            let lost = if changes > 0 {
                let files = counted(changes, "file in it has", "files in it have");
                format!(" {files} changes that are in no commit, and would be lost. {FOR_GOOD}")
            } else {
                String::new()
            };
            return ask(
                format!("Remove the worktree at {path}?"),
                format!("{why}{lost}"),
            );
        }
        if changes > 0 && !confirmed {
            let files = counted(changes, "file in it has", "files in it have");
            return ask(
                format!("Remove the worktree at {path}?"),
                format!("{files} changes that are in no commit, and would be lost. {FOR_GOOD}"),
            );
        }
        if locked.is_some() {
            repo.remove_locked_worktree(Path::new(&path)).and_then(done)
        } else {
            repo.remove_worktree(Path::new(&path), changes > 0)
                .and_then(done)
        }
    })
}

fn git_worktree_prune(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let In { workspace } = parse(args)?;
    engine.git_do(workspace, |repo| repo.prune_worktrees().and_then(done))
}

fn git_worktree_lock(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorktreeArgs {
        workspace,
        path,
        reason,
        ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.lock_worktree(Path::new(&path), reason.as_deref())
            .and_then(done)
    })
}

fn git_worktree_unlock(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorktreeArgs {
        workspace, path, ..
    } = parse(args)?;
    engine.git_do(workspace, move |repo| {
        repo.unlock_worktree(Path::new(&path)).and_then(done)
    })
}

#[derive(Deserialize)]
struct ResolveArgs {
    workspace: u64,
    path: String,
    /// `ours` or `theirs`.
    side: String,
    #[serde(default)]
    confirmed: bool,
}

/// Settles a conflict by taking one side of it whole. Asks first.
fn git_resolve(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ResolveArgs {
        workspace,
        path,
        side,
        confirmed,
    } = parse(args)?;
    let (with, whose) = match side.as_str() {
        "ours" => (Resolve::Ours, "our"),
        "theirs" => (Resolve::Theirs, "their"),
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "a side is \"ours\" or \"theirs\"",
            ));
        }
    };
    engine.git_do(workspace, move |repo| {
        if confirmed {
            return repo.resolve(&path, with).and_then(done);
        }
        ask(
            format!("Take {whose} side of {path} whole?"),
            format!(
                "What the other side changed in it, and anything typed in it since the merge \
                 stopped, is replaced. {FOR_GOOD}"
            ),
        )
    })
}

#[derive(Deserialize)]
struct ConflictsArgs {
    workspace: u64,
    path: String,
}

/// The blocks git marked in a file it could not merge:
/// `{"regions": [{start_line, end_line, ours_label, base_label,
/// theirs_label, ours, base, theirs}]}`, lines from 0, each side's
/// lines with their line endings.
fn git_conflicts(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ConflictsArgs { workspace, path } = parse(args)?;
    engine.git_read(workspace, move |repo| said(&repo.conflicts(&path)?))
}

#[derive(Deserialize)]
struct ResolveRegionArgs {
    workspace: u64,
    path: String,
    /// Which block, from 0, as `git.conflicts` lists them now.
    region: usize,
    /// The block's key, as `git.conflicts` gave it: if the file has
    /// changed so that block `region` is no longer that block, nothing
    /// is done and nothing is asked.
    key: String,
    /// `ours`, `theirs`, `both`, or `base`.
    take: String,
    #[serde(default)]
    confirmed: bool,
}

/// "1 line, "ours 2"", "3 lines, the first "a"": enough of what goes
/// for a person to know it.
fn lines_said(lines: &[String]) -> String {
    let first = lines
        .first()
        .map(|line| line.trim_end_matches(['\r', '\n']))
        .unwrap_or_default();
    match lines.len() {
        0 => "no lines".to_string(),
        1 => format!("1 line, \"{first}\""),
        many => format!("{many} lines, the first \"{first}\""),
    }
}

/// Settles one block of a conflict with one side's lines, both, or
/// the lines both started from. Asks first unless it is both, which
/// keeps every line of either side. Once no block is left in a file
/// git has as unmerged, the file is staged.
fn git_resolve_region(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ResolveRegionArgs {
        workspace,
        path,
        region,
        key,
        take,
        confirmed,
    } = parse(args)?;
    let take = match take.as_str() {
        "ours" => Take::Ours,
        "theirs" => Take::Theirs,
        "both" => Take::Both,
        "base" => Take::Base,
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "take is \"ours\", \"theirs\", \"both\", or \"base\"",
            ));
        }
    };
    engine.git_do(workspace, move |repo| {
        if confirmed || take == Take::Both {
            return repo
                .resolve_region(&path, region, Some(&key), take)
                .and_then(done);
        }
        let conflicts = repo.conflicts(&path)?;
        let Some(block) = conflicts
            .regions
            .get(region)
            .filter(|block| block.key == key)
        else {
            // Refused in drift-git's own words.
            return repo
                .resolve_region(&path, region, Some(&key), take)
                .and_then(done);
        };
        let number = region + 1;
        let (message, lost) = match take {
            Take::Ours => (
                format!("Take our side of conflict {number} in {path}?"),
                format!("Their side's {} in it goes", lines_said(&block.theirs)),
            ),
            Take::Theirs => (
                format!("Take their side of conflict {number} in {path}?"),
                format!("Our side's {} in it goes", lines_said(&block.ours)),
            ),
            Take::Base | Take::Both => (
                format!("Take what both sides started from in conflict {number} in {path}?"),
                format!(
                    "Our side's {} and their side's {} in it go",
                    lines_said(&block.ours),
                    lines_said(&block.theirs)
                ),
            ),
        };
        ask(
            message,
            format!("{lost}, with anything typed in it since the merge stopped. {FOR_GOOD}"),
        )
    })
}

/// What has happened since events were last asked for: answers, and
/// repositories that may have changed.
fn git_poll(engine: &mut Engine, _: Value) -> Result<Value, CommandError> {
    engine.git_take_in();
    Ok(engine.git_hand_over())
}

fn usual_wait() -> u64 {
    20_000
}

#[derive(Deserialize)]
struct TrackArgs {
    workspace: u64,
    doc: u64,
}

/// Has the engine keep what the index holds of an open document's
/// file, and from then on mark the document's lines with how they
/// stand against it. Asked again, it looks at the index again: for
/// when something has been staged or committed. If the index file has
/// not changed since the file was last fetched, what was fetched then
/// is used, and git is not asked. Answers whether the index has the
/// file at all.
fn git_track(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TrackArgs { workspace, doc } = parse(args)?;
    let path = engine.document_mut(doc)?.path().map(Path::to_path_buf);
    let bases = Arc::clone(&engine.git.bases);
    // Where git is told to look for its index, it is not looked at
    // here, and every file is fetched.
    let elsewhere = engine
        .git
        .env
        .iter()
        .any(|(key, _)| key == "GIT_INDEX_FILE" || key == "GIT_DIR");
    engine.git_read(workspace, move |repo| {
        // A document in no file, or in one that is not the
        // repository's, is in no index.
        let Some((path, inside)) = path.and_then(|path| {
            // Match the canonical path used by the document. Git for
            // Windows returns a drive path with forward slashes.
            #[cfg(windows)]
            let canonical = drift_buffer::file::real_path(repo.root()).ok()?;
            #[cfg(windows)]
            let root = canonical.as_path();
            #[cfg(not(windows))]
            let root = repo.root();
            let inside = path.strip_prefix(root).ok()?;
            let inside = inside.to_string_lossy().into_owned();
            // A rev:path expression is interpreted by git, not the OS.
            #[cfg(windows)]
            let inside = inside.replace('\\', "/");
            Some((path, inside))
        }) else {
            return Ok(Answer::Base { doc, base: None });
        };
        // How the index stands before anything is fetched: if it
        // moves while the file is fetched, it will not stand so next
        // time, and the file is fetched again.
        let stamp = index_file(repo.root())
            .filter(|_| !elsewhere)
            .and_then(|index| Stamp::of(&index));
        let held = stamp.and_then(|stamp| bases.lock().ok()?.get(&path, stamp));
        if let Some(base) = held {
            return Ok(Answer::Base { doc, base });
        }
        let base = match repo.blob(&format!(":{inside}")) {
            Ok(held) => Some(Arc::new(String::from_utf8_lossy(&held).into_owned())),
            // git knows no such file.
            Err(Error::Failed(_)) => None,
            Err(other) => return Err(other),
        };
        if let (Some(stamp), Ok(mut bases)) = (stamp, bases.lock()) {
            bases.keep(path, stamp, base.clone());
        }
        Ok(Answer::Base { doc, base })
    })
}

#[derive(Deserialize)]
struct DocArgs {
    doc: u64,
}

/// Lets go of what the index holds of an open document's file: its
/// lines are no longer marked or compared, until it is tracked again.
/// What was asked for it before is not kept when it comes. For when
/// git is turned off.
fn git_untrack(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    engine.document_mut(doc)?.tracked = None;
    let last = engine.git.last_request;
    engine.git.let_go.insert(doc, last);
    Ok(json!({}))
}

/// The runs of an open document's lines that are not as the index has
/// them, as last compared; and whether that was of the text as it is
/// now. Answers at once: comparing is not done here.
fn git_lines(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    let document = engine.document_mut(doc)?;
    let stamp = document.text_stamp();
    Ok(match &document.tracked {
        None => json!({"tracked": false, "current": true, "changes": []}),
        Some(tracked) => json!({
            "tracked": true,
            "current": tracked.at == Some(stamp),
            "changes": tracked.changes,
        }),
    })
}

#[derive(Deserialize)]
struct WaitArgs {
    /// The request to wait for. Without one, anything.
    request: Option<u64>,
    /// The document to wait for a comparison of.
    lines: Option<u64>,
    #[serde(default = "usual_wait")]
    timeout_ms: u64,
}

/// Does not answer until a request has been answered (or, with none
/// named, until something has happened), or the time is up. For tests;
/// a window asks `git.poll` on a timer.
fn git_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WaitArgs {
        request,
        lines,
        timeout_ms,
    } = parse(args)?;
    let until = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        engine.git_take_in();
        let ready = match (request, lines) {
            (Some(request), _) => engine.git.answered(request),
            (None, Some(doc)) => engine.git.compared(doc),
            (None, None) => !engine.git.events.is_empty(),
        };
        let left = until.saturating_duration_since(Instant::now());
        if ready || left.is_zero() {
            return Ok(engine.git_hand_over());
        }
        if let Ok(done) = engine.git.finished.recv_timeout(left) {
            engine.git_took(done);
        }
    }
}

/// The git commands.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "git.blame",
        title: "Blame",
        run: git_blame,
    },
    CommandSpec {
        name: "git.branch_create",
        title: "New Branch",
        run: git_branch_create,
    },
    CommandSpec {
        name: "git.branch_delete",
        title: "Delete Branch",
        run: git_branch_delete,
    },
    CommandSpec {
        name: "git.branch_rename",
        title: "Rename Branch",
        run: git_branch_rename,
    },
    CommandSpec {
        name: "git.branches",
        title: "List Branches",
        run: git_branches,
    },
    CommandSpec {
        name: "git.cancel",
        title: "Call Off a Fetch, Pull, or Push",
        run: git_cancel,
    },
    CommandSpec {
        name: "git.commit",
        title: "Commit",
        run: git_commit,
    },
    CommandSpec {
        name: "git.configure",
        title: "Say Where git Is",
        run: git_configure,
    },
    CommandSpec {
        name: "git.conflicts",
        title: "List a File's Conflicts",
        run: git_conflicts,
    },
    CommandSpec {
        name: "git.diff",
        title: "Changes to a File",
        run: git_diff,
    },
    CommandSpec {
        name: "git.discard",
        title: "Discard Changes",
        run: git_discard,
    },
    CommandSpec {
        name: "git.discard_hunk",
        title: "Discard a Change",
        run: git_discard_hunk,
    },
    CommandSpec {
        name: "git.discard_lines",
        title: "Discard Lines",
        run: git_discard_lines,
    },
    CommandSpec {
        name: "git.fetch",
        title: "Fetch",
        run: git_fetch,
    },
    CommandSpec {
        name: "git.history",
        title: "Show Function History",
        run: git_history,
    },
    CommandSpec {
        name: "git.lines",
        title: "Changed Lines",
        run: git_lines,
    },
    CommandSpec {
        name: "git.log",
        title: "Log",
        run: git_log,
    },
    CommandSpec {
        name: "git.poll",
        title: "What git Has Said",
        run: git_poll,
    },
    CommandSpec {
        name: "git.pull",
        title: "Pull",
        run: git_pull,
    },
    CommandSpec {
        name: "git.push",
        title: "Push",
        run: git_push,
    },
    CommandSpec {
        name: "git.reflog",
        title: "Where the Checkout Has Been",
        run: git_reflog,
    },
    CommandSpec {
        name: "git.resolve",
        title: "Take One Side of a Conflict",
        run: git_resolve,
    },
    CommandSpec {
        name: "git.resolve_region",
        title: "Settle One Conflict",
        run: git_resolve_region,
    },
    CommandSpec {
        name: "git.show",
        title: "Show a Commit",
        run: git_show,
    },
    CommandSpec {
        name: "git.stage",
        title: "Stage",
        run: git_stage,
    },
    CommandSpec {
        name: "git.stage_all",
        title: "Stage Everything",
        run: git_stage_all,
    },
    CommandSpec {
        name: "git.stage_hunk",
        title: "Stage a Change",
        run: git_stage_hunk,
    },
    CommandSpec {
        name: "git.stage_lines",
        title: "Stage Lines",
        run: git_stage_lines,
    },
    CommandSpec {
        name: "git.stash",
        title: "Stash",
        run: git_stash,
    },
    CommandSpec {
        name: "git.stash_apply",
        title: "Apply a Stash",
        run: git_stash_apply,
    },
    CommandSpec {
        name: "git.stash_drop",
        title: "Drop a Stash",
        run: git_stash_drop,
    },
    CommandSpec {
        name: "git.stash_pop",
        title: "Pop a Stash",
        run: git_stash_pop,
    },
    CommandSpec {
        name: "git.stashes",
        title: "List Stashes",
        run: git_stashes,
    },
    CommandSpec {
        name: "git.status",
        title: "What Has Changed",
        run: git_status,
    },
    CommandSpec {
        name: "git.submodule_update",
        title: "Update Submodules",
        run: git_submodule_update,
    },
    CommandSpec {
        name: "git.submodules",
        title: "List Submodules",
        run: git_submodules,
    },
    CommandSpec {
        name: "git.switch",
        title: "Switch Branch",
        run: git_switch,
    },
    CommandSpec {
        name: "git.tag_create",
        title: "New Tag",
        run: git_tag_create,
    },
    CommandSpec {
        name: "git.tag_delete",
        title: "Delete Tag",
        run: git_tag_delete,
    },
    CommandSpec {
        name: "git.tag_push",
        title: "Push Tag",
        run: git_tag_push,
    },
    CommandSpec {
        name: "git.tags",
        title: "List Tags",
        run: git_tags,
    },
    CommandSpec {
        name: "git.track",
        title: "Compare a Document with the Index",
        run: git_track,
    },
    CommandSpec {
        name: "git.unstage",
        title: "Unstage",
        run: git_unstage,
    },
    CommandSpec {
        name: "git.unstage_all",
        title: "Unstage Everything",
        run: git_unstage_all,
    },
    CommandSpec {
        name: "git.unstage_hunk",
        title: "Unstage a Change",
        run: git_unstage_hunk,
    },
    CommandSpec {
        name: "git.unstage_lines",
        title: "Unstage Lines",
        run: git_unstage_lines,
    },
    CommandSpec {
        name: "git.untrack",
        title: "Stop Comparing a Document with the Index",
        run: git_untrack,
    },
    CommandSpec {
        name: "git.wait",
        title: "Wait for git",
        run: git_wait,
    },
    CommandSpec {
        name: "git.worktree_add",
        title: "New Worktree",
        run: git_worktree_add,
    },
    CommandSpec {
        name: "git.worktree_lock",
        title: "Lock a Worktree",
        run: git_worktree_lock,
    },
    CommandSpec {
        name: "git.worktree_prune",
        title: "Prune Worktrees",
        run: git_worktree_prune,
    },
    CommandSpec {
        name: "git.worktree_remove",
        title: "Remove a Worktree",
        run: git_worktree_remove,
    },
    CommandSpec {
        name: "git.worktree_unlock",
        title: "Unlock a Worktree",
        run: git_worktree_unlock,
    },
    CommandSpec {
        name: "git.worktrees",
        title: "List Worktrees",
        run: git_worktrees,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(len: u64) -> Stamp {
        Stamp {
            len,
            modified: None,
            file: 1,
            changed: (0, 0),
        }
    }

    #[test]
    fn what_was_fetched_is_used_only_while_the_index_stands_as_it_did() {
        let mut bases = Bases::default();
        let file = PathBuf::from("/repo/f.txt");
        bases.keep(file.clone(), stamp(1), Some(Arc::new("held".into())));
        assert_eq!(
            bases
                .get(&file, stamp(1))
                .flatten()
                .as_deref()
                .map(String::as_str),
            Some("held")
        );
        assert!(bases.get(&file, stamp(2)).is_none());
        assert!(bases.get(Path::new("/repo/other.txt"), stamp(1)).is_none());
        // A file the index does not have is kept as that.
        bases.keep(file.clone(), stamp(2), None);
        assert_eq!(bases.get(&file, stamp(2)), Some(None));
    }

    #[test]
    fn no_more_than_so_many_files_are_kept() {
        let mut bases = Bases::default();
        for at in 0..=BASES_KEPT {
            bases.keep(PathBuf::from(format!("/repo/{at}")), stamp(1), None);
        }
        assert!(bases.held.len() <= BASES_KEPT);
    }

    #[test]
    fn the_index_of_a_worktree_whose_git_is_a_file_is_where_that_file_says() {
        let root = std::env::temp_dir().join(format!("drift-index-file-{}", std::process::id()));
        let elsewhere = if cfg!(windows) {
            "C:/elsewhere/.git/worktrees/w"
        } else {
            "/elsewhere/.git/worktrees/w"
        };
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".git"), format!("gitdir: {elsewhere}\n")).unwrap();
        assert_eq!(index_file(&root), Some(Path::new(elsewhere).join("index")));
        fs::remove_file(root.join(".git")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        assert_eq!(index_file(&root), Some(root.join(".git/index")));
        fs::remove_dir_all(&root).unwrap();
    }
}
