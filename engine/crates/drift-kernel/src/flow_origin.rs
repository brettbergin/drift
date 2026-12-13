//! Where a path came in: the commit that brought one of a look's paths
//! into the folder.
//!
//! - `flow.origin` sets a look for it going and answers at once;
//!   `flow.origin_poll` says how it is getting on, and what it found
//!   once it is done. `flow.origin_wait` is for tests, and
//!   `flow.origin_cancel` calls one off.
//! - The commits looked through are those from the one checked out back
//!   along each first parent. The folder is read as each has it, by the
//!   rules as they are now and as far as the look looked, and a path is
//!   there if one of the same shape is found: the same rule at each end
//!   and the same functions, by name, wherever they are written
//!   ([`drift_flow::shape`]), so that a file renamed does not bring the
//!   path in again.
//! - The look halves the commits: there at the newest, not at the
//!   oldest, so it came in between, and the one in the middle says on
//!   which side. What it finds is a commit at which the path is there
//!   and at whose first parent it is not. A path that came and went and
//!   came again may have come in at more than one; this is one of them.
//! - A missing path is inconclusive unless one of its files changed.
//!   A path present at the first commit came in with that commit.
//!
//! What a file holds at a commit is read once each look, by its text: a
//! file no commit in between changed is not read through again.

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use drift_flow::{Bounds, Kept, Readers, shape};
use drift_git::{Commit, Git, Repo};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::flow::{catalogs_for, found_at};
use crate::{CommandError, CommandSpec, Engine};

/// The most commits looked back through.
const MOST_COMMITS: usize = 100_000;

/// How a look for where a path came in is getting on.
#[derive(Default)]
struct Progress {
    /// How many commits it looks between, and how many it has read the
    /// folder at.
    searched: usize,
    checked: usize,
    done: bool,
    cancelled: bool,
    /// The commit the path came in with.
    commit: Option<Commit>,
    /// The commit before it, at which the path was not there.
    before: Option<String>,
    /// Whether it came in with what is not committed.
    uncommitted: bool,
    /// Whether it came in with the first commit looked at.
    first: bool,
    problems: Vec<String>,
}

struct Shared {
    cancelled: AtomicBool,
    progress: Mutex<Progress>,
    done: Condvar,
}

impl Shared {
    fn change(&self, change: impl FnOnce(&mut Progress)) {
        change(&mut self.progress.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn finish(&self, change: impl FnOnce(&mut Progress)) {
        self.change(|progress| {
            change(progress);
            progress.done = true;
        });
        self.done.notify_all();
    }

    fn going(&self) -> bool {
        !self.cancelled.load(Ordering::Relaxed)
    }
}

/// A look for where a path came in, under way or over.
pub(crate) struct Origin {
    shared: Arc<Shared>,
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

/// What a look for where a path came in needs.
struct Asked {
    root: std::path::PathBuf,
    git: Option<Git>,
    packs: Packs,
    tests: bool,
    bounds: Bounds,
    /// The path's shape.
    shape: String,
    question: Option<crate::flow::AskArgs>,
    files: std::collections::HashSet<String>,
    /// Where what is found in files is kept beyond this run, if it is.
    lasting: Option<Arc<dyn drift_flow::Lasting>>,
}

/// What the folder is read with, kept from one commit to the next.
struct Reading {
    languages: Languages,
    readers: Readers,
    kept: Kept,
}

/// Whether a path of `asked`'s shape is in the folder as `commit` has
/// it.
fn there_at(
    asked: &Asked,
    repo: &Repo,
    prefix: &str,
    commit: &str,
    reading: &mut Reading,
    shared: &Shared,
) -> Result<bool, String> {
    let paths = found_at(
        repo,
        commit,
        prefix,
        asked.tests,
        &asked.bounds,
        &mut reading.languages,
        &mut reading.readers,
        &mut reading.kept,
        asked.question.as_ref(),
        &|| shared.going(),
    )?;
    shared.change(|progress| progress.checked += 1);
    Ok(paths.iter().any(|path| shape(path) == asked.shape))
}

fn trace(asked: &Asked, shared: &Shared) -> Result<(), String> {
    let git = asked.git.as_ref().ok_or("git was not found")?;
    // Git names its folder as it really is, links followed.
    let root = fs::canonicalize(&asked.root).unwrap_or_else(|_| asked.root.clone());
    let repo = Repo::discover(git, &root).map_err(|why| why.to_string())?;
    let prefix = root
        .strip_prefix(repo.root())
        .ok()
        .map(|inside| inside.to_string_lossy().into_owned())
        .filter(|inside| !inside.is_empty())
        .map_or_else(String::new, |inside| format!("{inside}/"));
    let commits = repo
        .first_parents(MOST_COMMITS)
        .map_err(|why| why.to_string())?;
    shared.change(|progress| progress.searched = commits.len());
    if commits.is_empty() {
        shared.finish(|progress| progress.uncommitted = true);
        return Ok(());
    }
    let languages = Languages::new(asked.packs.clone());
    let (catalogs, problems) = catalogs_for(&root, languages.packs());
    let mut reading = Reading {
        languages,
        readers: Readers::new(catalogs),
        kept: Kept::lasting(asked.lasting.clone()),
    };
    let mut there = |commit: &str| there_at(asked, &repo, &prefix, commit, &mut reading, shared);
    let (mut newest, mut oldest) = (0, commits.len() - 1);
    if !there(&commits[newest])? {
        let changed = repo
            .changed_since(&commits[newest])
            .map_err(|why| why.to_string())?
            .into_iter()
            .any(|change| {
                change
                    .path
                    .strip_prefix(&prefix)
                    .is_some_and(|name| asked.files.contains(name))
            });
        shared.finish(|progress| {
            progress.uncommitted=changed;
            if !changed {progress.problems.push("Could not trace this path at HEAD. Check the selected function and analysis limits.".to_owned());}
            progress.problems.extend(problems);
        });
        return Ok(());
    }
    let first = newest == oldest || there(&commits[oldest])?;
    if !first {
        // There at `newest`, not at `oldest`.
        while oldest - newest > 1 {
            let middle = newest + (oldest - newest) / 2;
            if there(&commits[middle])? {
                newest = middle;
            } else {
                oldest = middle;
            }
        }
    }
    let came = if first { oldest } else { newest };
    let commit = repo
        .commit_info(&commits[came])
        .map_err(|why| why.to_string())?;
    let before = (!first).then(|| commits[oldest].clone());
    shared.finish(|progress| {
        progress.commit = Some(commit);
        progress.before = before;
        progress.first = first;
        progress.problems.extend(problems);
    });
    Ok(())
}

#[derive(Deserialize)]
struct StartArgs {
    /// The look the path was found by.
    flow: u64,
    /// The path, by its fingerprint.
    fingerprint: String,
}

/// Sets a look going for the commit that brought one of a look's paths
/// in. Whatever look for that the folder had is called off.
fn origin_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs { flow, fingerprint } = parse(args)?;
    let workspace = engine
        .flows
        .get(&flow)
        .map(|(workspace, _)| *workspace)
        .ok_or_else(|| CommandError::new("no_such_flow", format!("there is no flow {flow}")))?;
    let look = engine.flow(flow)?;
    let path = look.path(&fingerprint).ok_or_else(|| {
        CommandError::new(
            "no_such_path",
            format!("flow {flow} has found no path {fingerprint}, or is not done looking"),
        )
    })?;
    let (tests, bounds) = look.how();
    let question = look.question();
    let asked = Asked {
        root: look.root().to_path_buf(),
        git: engine.git.git(),
        packs: engine.languages.borrow().packs().clone(),
        tests,
        bounds,
        shape: shape(&path),
        question,
        files: [path.source.file, path.sink.file]
            .into_iter()
            .chain(path.hops.into_iter().map(|hop| hop.file))
            .collect(),
        lasting: engine.lasting(),
    };
    let shared = Arc::new(Shared {
        cancelled: AtomicBool::new(false),
        progress: Mutex::new(Progress::default()),
        done: Condvar::new(),
    });
    let running = shared.clone();
    let spawned = thread::Builder::new()
        .name("drift-flow-origin".to_owned())
        .spawn(move || {
            if let Err(why) = trace(&asked, &running) {
                let cancelled = !running.going();
                running.finish(|progress| {
                    progress.cancelled = cancelled;
                    if !cancelled {
                        progress.problems.push(why);
                    }
                });
            }
        });
    if spawned.is_err() {
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to look".to_string());
        });
    }
    engine.flow_origins.retain(|_, (of, _)| *of != workspace);
    let id = engine.next_id();
    engine
        .flow_origins
        .insert(id, (workspace, Origin { shared }));
    Ok(json!({"origin": id}))
}

#[derive(Deserialize)]
struct OriginArgs {
    origin: u64,
}

fn no_such_origin(id: u64) -> CommandError {
    CommandError::new(
        "no_such_origin",
        format!("there is no look {id} for where a path came in"),
    )
}

fn shared_of(engine: &Engine, id: u64) -> Result<Arc<Shared>, CommandError> {
    engine
        .flow_origins
        .get(&id)
        .map(|(_, origin)| origin.shared.clone())
        .ok_or_else(|| no_such_origin(id))
}

/// How a look for where a path came in is getting on, and what it
/// found once it is done.
fn origin_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let OriginArgs { origin } = parse(args)?;
    let shared = shared_of(engine, origin)?;
    let progress = shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Ok(json!({
        "done": progress.done,
        "cancelled": progress.cancelled,
        "searched": progress.searched,
        "checked": progress.checked,
        "commit": progress.commit,
        "before": progress.before,
        "uncommitted": progress.uncommitted,
        "first": progress.first,
        "problems": progress.problems,
    }))
}

/// Does not answer until a look for where a path came in is over. For
/// tests.
fn origin_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let OriginArgs { origin } = parse(args)?;
    let shared = shared_of(engine, origin)?;
    let mut progress = shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    while !progress.done {
        progress = shared
            .done
            .wait(progress)
            .unwrap_or_else(PoisonError::into_inner);
    }
    Ok(Value::Null)
}

/// Calls a look for where a path came in off, and forgets it.
fn origin_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let OriginArgs { origin } = parse(args)?;
    engine
        .flow_origins
        .remove(&origin)
        .map(|_| Value::Null)
        .ok_or_else(|| no_such_origin(origin))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.origin",
        title: "Find Where a Flow Came In",
        run: origin_start,
    },
    CommandSpec {
        name: "flow.origin_cancel",
        title: "Stop Finding Where a Flow Came In",
        run: origin_cancel,
    },
    CommandSpec {
        name: "flow.origin_poll",
        title: "Where a Flow Came In",
        run: origin_poll,
    },
    CommandSpec {
        name: "flow.origin_wait",
        title: "Wait for Where a Flow Came In",
        run: origin_wait,
    },
];
