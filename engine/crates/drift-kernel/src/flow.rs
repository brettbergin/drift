//! The commands for flow: the ways, by calls, from where a stranger's
//! data comes into a folder's code to where it must not reach.
//!
//! - `flow.start` sets a look through a folder going and answers at
//!   once; `flow.poll` says how it is getting on, and hands over what
//!   was found once it is done. A folder has one look at a time:
//!   starting another calls off the one before. Text that is open and
//!   not saved is read as it is, not as it is on disk. A file whose
//!   text is as it was the look before is not read through again, and
//!   a script with no ending to its name is read by what its first
//!   line says runs it.
//! - `flow.export` writes what a look found as Markdown or as SARIF.
//! - A folder's own rules are in `.drift/flow.toml`, read over the
//!   packs' each time a look starts. `flow.mark` adds a rule to it,
//!   and `flow.catalog` says what is being looked for.
//! - What a person has said of a path (`flow.review`) is in the
//!   folder's `.drift/flow-reviews.toml`, and is put on each path as
//!   it is handed over or written out: read each time, so that what
//!   is said shows on a look that was made before it was said.
//! - `flow.wait` is for tests.
//!
//! A look can be told what a language server said calls reach
//! (`calls`): those calls are taken to reach that and nothing else,
//! and the rest are worked out by name. The look does not ask a server
//! itself: servers are the main thread's, and are asked only about
//! documents they have been shown, so the shell asks
//! (`lsp.call_hierarchy`, `lsp.outgoing_calls`) and hands the answers
//! over when it starts the look.
//!
//! What is found is `drift-flow`'s to say. It is reachability, not
//! proof.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use drift_flow::{
    Bounds, Catalogs, Defined, File, Found, Kept, Known, Project, Readers, Review, Reviews, Rule,
    Spot, Verdict, markdown, paths_with, sarif, shown,
};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{io_error, parse};
use crate::{CommandError, CommandSpec, Engine};

/// Where a folder keeps its own rules, from its root.
const PROJECT: &str = ".drift/flow.toml";
/// Where it keeps what has been said of its paths.
const REVIEWS: &str = ".drift/flow-reviews.toml";

/// What has been said of the paths of the folder at `root`: nothing,
/// if it has no such file.
fn reviews_of(root: &Path) -> Result<Reviews, String> {
    match fs::read_to_string(root.join(REVIEWS)) {
        Ok(text) => Reviews::parse(&text).map_err(|why| format!("{REVIEWS}: {why}")),
        Err(_) => Ok(Reviews::default()),
    }
}

/// What a look found, with what has been said of each path as it is
/// now; and what was wrong with what has been said, if it could not be
/// read.
fn reviewed(look: &Look, found: &Found) -> (Found, Option<String>) {
    let mut found = found.clone();
    match reviews_of(&look.root) {
        Ok(reviews) => {
            found.reviewed(&reviews);
            (found, None)
        }
        Err(why) => (found, Some(why)),
    }
}

/// The most that may be asked for of each bound: more is not looking
/// further, it is not coming back.
const MOST_DEPTH: usize = 32;
const MOST_EACH: usize = 20;
const MOST_PATHS: usize = 5000;
/// The most calls a look may be told a server's answer for.
const MOST_CALLS: usize = 100_000;

/// How a look is getting on, and what it found.
#[derive(Default)]
struct Progress {
    /// How many files it has to read, and how many it has.
    files: usize,
    read: usize,
    /// How many of them it read through: the rest were as they were
    /// the look before.
    parsed: usize,
    /// How many files of a language with a catalog it left out as
    /// tests.
    tests_left_out: usize,
    done: bool,
    cancelled: bool,
    found: Found,
    problems: Vec<String>,
}

/// What a look and whoever asks about it share.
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
}

/// What a look through a folder found in each of its files, for the
/// look after it.
pub(crate) type KeptFiles = Arc<Mutex<Kept>>;

/// A look through a folder, under way or over.
pub(crate) struct Look {
    /// The folder's root, which the files' paths are from.
    root: PathBuf,
    shared: Arc<Shared>,
}

impl Drop for Look {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

/// The packs' catalogs with the rules of the folder at `root` over
/// them, and what was wrong with any of it.
fn catalogs_for(root: &Path, packs: &Packs) -> (Catalogs, Vec<String>) {
    let (catalogs, mut problems) = Catalogs::load(packs);
    // No file is a folder with no rules of its own.
    let Ok(text) = fs::read_to_string(root.join(PROJECT)) else {
        return (catalogs, problems);
    };
    match Project::parse(&text) {
        Ok(project) => (catalogs.over(&project), problems),
        Err(why) => {
            problems.push(format!("{PROJECT}: {why}"));
            (catalogs, problems)
        }
    }
}

/// Whether the folder at `root` says in its own rules that its tests
/// are looked through. Rules that cannot be read say nothing of it:
/// what is wrong with them is said where the rules are read.
fn tests_wanted(root: &Path) -> bool {
    fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
        .is_some_and(|project| project.tests())
}

/// Reads `files`, which are paths from `root`, and finds the paths
/// through them. `unsaved` is the text of those that are open in an
/// editor and not saved, and `kept` what the look before found in
/// each file.
///
/// A file is read if its language has a catalog: by its name, or, for
/// a script with no ending to its name, by what its first line says
/// runs it. One its language's pack calls a test is not, unless
/// `tests` says so, or, if it says nothing, the folder's own rules do.
#[allow(clippy::too_many_arguments)]
fn look(
    root: &Path,
    files: &[String],
    tests: Option<bool>,
    packs: Packs,
    unsaved: &HashMap<String, String>,
    bounds: &Bounds,
    known: &[Known],
    kept: &Mutex<Kept>,
    shared: &Shared,
) {
    let mut languages = Languages::new(packs);
    let (catalogs, mut problems) = catalogs_for(root, languages.packs());
    let mut readers = Readers::new(catalogs);
    let text_of = |path: &str| {
        unsaved
            .get(path)
            .cloned()
            .or_else(|| fs::read_to_string(root.join(path)).ok())
    };
    let tests = tests.unwrap_or_else(|| tests_wanted(root));
    let mut tests_left_out = 0;
    let wanted: Vec<(String, String)> = files
        .iter()
        .filter_map(|path| {
            let language =
                readers.language_of(&languages, path, || match unsaved.get(path.as_str()) {
                    Some(text) => Some(text.clone()),
                    None => drift_syntax::read_start(&root.join(path)),
                })?;
            let is_test = || {
                languages
                    .packs()
                    .pack(&language)
                    .is_some_and(|pack| pack.is_test(path))
            };
            if !tests && is_test() {
                tests_left_out += 1;
                return None;
            }
            Some((path.clone(), language))
        })
        .collect();
    shared.change(|progress| {
        progress.files = wanted.len();
        progress.tests_left_out = tests_left_out;
    });
    let read = {
        // One look at a time reads a folder: a look that was called
        // off stops at its next file, and this one waits that long.
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        readers.read_all(&mut languages, &wanted, &text_of, &mut kept, &|| {
            shared.change(|progress| progress.read += 1);
            !shared.cancelled.load(Ordering::Relaxed)
        })
    };
    if read.stopped || shared.cancelled.load(Ordering::Relaxed) {
        shared.finish(|progress| progress.cancelled = true);
        return;
    }
    shared.change(|progress| progress.parsed = read.parsed);
    // What is kept stays as it is: the search has its own of each.
    let files: Vec<File> = read.files.iter().map(|file| File::clone(file)).collect();
    let mut found = paths_with(&files, bounds, known);
    // The line of each hop, from the few files the paths go through.
    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    found.show(|file, line| {
        let text = texts
            .entry(file.to_string())
            .or_insert_with(|| text_of(file));
        text.as_deref()?.lines().nth(line as usize).map(shown)
    });
    problems.extend(readers.take_problems());
    problems.extend(languages.take_problems());
    shared.finish(|progress| {
        progress.found = found;
        progress.problems = problems;
    });
}

#[derive(Deserialize)]
struct StartArgs {
    workspace: u64,
    /// The most hops a path may have.
    depth: Option<usize>,
    /// The most of them that may go back to a caller.
    returns: Option<usize>,
    /// The most paths kept from one source to one sink.
    each: Option<usize>,
    /// The most paths kept in all.
    limit: Option<usize>,
    /// What a language server said calls reach.
    calls: Option<Vec<CallArgs>>,
    /// Whether test files are looked through: if not given, as the
    /// folder's own rules say, and if they say nothing, not.
    tests: Option<bool>,
}

/// A place a server named: a file, by its whole path or its path from
/// the folder's root, and a line and column there. What a server's
/// call item has besides is let be, so that one can be handed over as
/// it came.
#[derive(Deserialize)]
struct SpotArgs {
    path: String,
    line: u32,
    column: u32,
}

/// What a server said a call reaches: where the call is, and the name
/// of the function it reaches, or null for nothing in the folder.
#[derive(Deserialize)]
struct CallArgs {
    #[serde(flatten)]
    at: SpotArgs,
    to: Option<SpotArgs>,
}

impl SpotArgs {
    /// As flow takes it, with its path from `root`.
    fn spot(self, root: &Path) -> Spot {
        let path = Path::new(&self.path)
            .strip_prefix(root)
            .map_or(self.path.clone(), |from| {
                from.to_string_lossy().into_owned()
            });
        Spot {
            file: path,
            line: self.line,
            column: self.column,
        }
    }
}

#[derive(Deserialize)]
struct FlowArgs {
    flow: u64,
}

fn no_such_flow(id: u64) -> CommandError {
    CommandError::new("no_such_flow", format!("there is no flow {id}"))
}

impl Engine {
    fn flow(&self, id: u64) -> Result<&Look, CommandError> {
        self.flows
            .get(&id)
            .map(|(_, look)| look)
            .ok_or_else(|| no_such_flow(id))
    }
}

/// Sets a look through a folder going. Whatever look that folder had
/// is called off.
fn flow_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs {
        workspace,
        depth,
        returns,
        each,
        limit,
        calls,
        tests,
    } = parse(args)?;
    let calls = calls.unwrap_or_default();
    if calls.len() > MOST_CALLS {
        return Err(CommandError::new(
            "bad_arguments",
            format!("calls: a look is told of at most {MOST_CALLS}"),
        ));
    }
    let usual = Bounds::default();
    let bounds = Bounds {
        depth: depth.unwrap_or(usual.depth).min(MOST_DEPTH),
        returns: returns.unwrap_or(usual.returns).min(MOST_DEPTH),
        each: each.unwrap_or(usual.each).clamp(1, MOST_EACH),
        limit: limit.unwrap_or(usual.limit).clamp(1, MOST_PATHS),
        ..usual
    };
    // What is open and not saved is read as it is now.
    let unsaved: HashMap<String, String> = engine
        .open_under(workspace)?
        .into_iter()
        .filter(|(_, document)| document.buffer.is_dirty())
        .map(|(path, document)| {
            let text = document.buffer.text();
            (path, text.slice_to_string(0..text.len_bytes()))
        })
        .collect();
    let folder = engine.workspace(workspace)?;
    let (root, files, listing) = (
        folder.root().to_path_buf(),
        folder.files(),
        folder.is_indexing(),
    );
    let packs = engine.languages.borrow().packs().clone();
    let known: Vec<Known> = calls
        .into_iter()
        .map(|call| Known {
            at: call.at.spot(&root),
            to: call.to.map(|to| to.spot(&root)),
        })
        .collect();
    let kept = engine.flow_kept.entry(workspace).or_default().clone();
    let shared = Arc::new(Shared {
        cancelled: AtomicBool::new(false),
        progress: Mutex::new(Progress::default()),
        done: Condvar::new(),
    });
    let (running, from) = (shared.clone(), root.clone());
    let spawned = thread::Builder::new()
        .name("drift-flow".to_owned())
        .spawn(move || {
            look(
                &from, &files, tests, packs, &unsaved, &bounds, &known, &kept, &running,
            );
        });
    if spawned.is_err() {
        // No thread to be had: a look that found nothing, and says so.
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to look".to_string())
        });
    }
    engine.flows.retain(|_, (of, _)| *of != workspace);
    let id = engine.next_id();
    engine.flows.insert(id, (workspace, Look { root, shared }));
    // A folder still being listed is looked through as far as it is
    // listed.
    Ok(json!({"flow": id, "listing": listing}))
}

/// How a look is getting on; and, once it is done, what it found.
fn flow_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    let look = engine.flow(flow)?;
    let progress = look
        .shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut problems = progress.problems.clone();
    let paths = if progress.found.paths.is_empty() {
        Vec::new()
    } else {
        let (found, wrong) = reviewed(look, &progress.found);
        problems.extend(wrong);
        found.paths
    };
    Ok(json!({
        "done": progress.done,
        "cancelled": progress.cancelled,
        "files": progress.files,
        "read": progress.read,
        "parsed": progress.parsed,
        "tests_left_out": progress.tests_left_out,
        "paths": paths,
        "truncated": progress.found.truncated,
        "problems": problems,
    }))
}

/// Does not answer until a look is over. For tests.
fn flow_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    let shared = engine.flow(flow)?.shared.clone();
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

/// Calls a look off and forgets it.
fn flow_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    engine
        .flows
        .remove(&flow)
        .map(|_| Value::Null)
        .ok_or_else(|| no_such_flow(flow))
}

#[derive(Deserialize)]
struct ExportArgs {
    flow: u64,
    /// `markdown` or `sarif`.
    format: String,
}

/// What a look found, written out.
fn flow_export(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ExportArgs { flow, format } = parse(args)?;
    let look = engine.flow(flow)?;
    let progress = look
        .shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let (found, _) = reviewed(look, &progress.found);
    let text = match format.as_str() {
        "markdown" => markdown(&found),
        "sarif" => {
            let log = sarif(
                &found,
                Some(&look.root.to_string_lossy()),
                env!("CARGO_PKG_VERSION"),
            );
            let mut text = serde_json::to_string_pretty(&log).unwrap_or_default();
            text.push('\n');
            text
        }
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "what is found is written out as \"markdown\" or as \"sarif\"",
            ));
        }
    };
    Ok(json!({"text": text}))
}

#[derive(Deserialize)]
struct MarkArgs {
    workspace: u64,
    /// The name whose calls are to be sources, or sinks.
    name: String,
    /// `source` or `sink`.
    #[serde(rename = "as")]
    what: String,
    /// The one function whose calls are meant, if only one's are: its
    /// file, from the folder, and the line its name is on, from 0.
    #[serde(default)]
    defined: Option<Defined>,
}

/// Adds a rule to a folder's own that makes calls of a name sources,
/// or sinks.
fn flow_mark(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MarkArgs {
        workspace,
        name,
        what,
        defined,
    } = parse(args)?;
    let sink = match what.as_str() {
        "sink" => true,
        "source" => false,
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "a name is marked as a \"source\" or as a \"sink\"",
            ));
        }
    };
    let name = name.trim();
    let is_a_name = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || "_$.".contains(character));
    if !is_a_name {
        return Err(CommandError::new(
            "bad_arguments",
            "what is marked is a name: letters, digits, `_`, `$`, and `.`",
        ));
    }
    if let Some(at) = &defined {
        let inside = !at.file.is_empty()
            && std::path::Path::new(&at.file)
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
        if !inside {
            return Err(CommandError::new(
                "bad_arguments",
                "a definition's file is a path inside the folder, from it",
            ));
        }
    }
    let path = engine.workspace(workspace)?.root().join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let mut text = before.clone();
    Project::mark_defined(&mut text, name, sink, defined.as_ref());
    let changed = text != before;
    if changed {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| io_error(&error))?;
        }
        fs::write(&path, text).map_err(|error| io_error(&error))?;
    }
    Ok(json!({"path": path, "changed": changed, "defined": defined.is_some()}))
}

#[derive(Deserialize)]
struct ReviewArgs {
    workspace: u64,
    /// The path, by the fingerprint a look gave it.
    fingerprint: String,
    /// `fine` or `fix`; null takes back what was said.
    verdict: Option<String>,
    /// Why, in a person's words.
    #[serde(default)]
    note: String,
    /// What the path is called, for a person reading the file.
    #[serde(default)]
    title: String,
}

/// The most a note may be, in bytes: a note is a sentence or two.
const MOST_NOTE: usize = 4000;

/// Says of a path that it was looked at and is fine, or that it needs
/// fixing; or takes back what was said. Kept in the folder's
/// `.drift/flow-reviews.toml`, which a file that cannot be read is not
/// written over.
fn flow_review(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ReviewArgs {
        workspace,
        fingerprint,
        verdict,
        note,
        title,
    } = parse(args)?;
    let verdict = match verdict.as_deref() {
        None => None,
        Some("fine") => Some(Verdict::Fine),
        Some("fix") => Some(Verdict::Fix),
        Some(_) => {
            return Err(CommandError::new(
                "bad_arguments",
                "a path is said to be \"fine\", or to need a \"fix\"; null takes that back",
            ));
        }
    };
    let is_a_fingerprint = !fingerprint.is_empty()
        && fingerprint.len() <= 64
        && fingerprint.chars().all(|c| c.is_ascii_hexdigit());
    if !is_a_fingerprint {
        return Err(CommandError::new(
            "bad_arguments",
            "a path is named by the fingerprint a look gave it: hex digits",
        ));
    }
    if note.len() > MOST_NOTE || title.len() > MOST_NOTE {
        return Err(CommandError::new(
            "bad_arguments",
            format!("a note is at most {MOST_NOTE} bytes"),
        ));
    }
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let mut reviews = reviews_of(&root).map_err(|why| CommandError::new("bad_reviews", why))?;
    let review = verdict.map(|verdict| Review {
        verdict,
        note: note.trim().to_string(),
    });
    let changed = reviews.set(&fingerprint, title.trim(), review);
    let path = root.join(REVIEWS);
    if changed {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| io_error(&error))?;
        }
        fs::write(&path, reviews.text()).map_err(|error| io_error(&error))?;
    }
    Ok(json!({"path": path, "changed": changed}))
}

#[derive(Deserialize)]
struct WorkspaceArgs {
    workspace: u64,
}

/// What is looked for in a folder: for each language that has a
/// catalog, its sources and sinks, with the folder's own rules over
/// the pack's.
fn flow_catalog(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let (catalogs, problems) = catalogs_for(&root, engine.languages.borrow().packs());
    // What the folder switches off, of what the packs and it say.
    let disabled: Vec<Value> = fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
        .map(|project| {
            let (whole, _) = Catalogs::load(engine.languages.borrow().packs());
            whole
                .disabled(&project)
                .into_iter()
                .map(|(pack, sink, rule)| {
                    json!({
                        "name": rule.name,
                        "language": pack,
                        "kind": rule.kind,
                        "framework": rule.framework,
                        "as": if sink { "sink" } else { "source" },
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let rules = |rules: &[Rule]| -> Vec<Value> {
        rules
            .iter()
            .map(|rule| json!({"name": rule.name, "kind": rule.kind, "framework": rule.framework}))
            .collect()
    };
    let languages: Vec<Value> = catalogs
        .packs()
        .into_iter()
        .filter_map(|pack| {
            let catalog = catalogs.get(pack)?;
            Some(json!({
                "pack": pack,
                "family": catalogs.family(pack),
                "sources": rules(&catalog.sources),
                "sinks": rules(&catalog.sinks),
            }))
        })
        .collect();
    Ok(json!({"languages": languages, "disabled": disabled, "problems": problems}))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.cancel",
        title: "Stop Looking for Flows",
        run: flow_cancel,
    },
    CommandSpec {
        name: "flow.catalog",
        title: "What Flow Looks For",
        run: flow_catalog,
    },
    CommandSpec {
        name: "flow.export",
        title: "Write Out Flows",
        run: flow_export,
    },
    CommandSpec {
        name: "flow.mark",
        title: "Mark a Name as a Source or a Sink",
        run: flow_mark,
    },
    CommandSpec {
        name: "flow.poll",
        title: "Flows Found So Far",
        run: flow_poll,
    },
    CommandSpec {
        name: "flow.review",
        title: "Say What a Flow Is",
        run: flow_review,
    },
    CommandSpec {
        name: "flow.start",
        title: "Look for Flows in a Folder",
        run: flow_start,
    },
    CommandSpec {
        name: "flow.wait",
        title: "Wait for Flows",
        run: flow_wait,
    },
];
