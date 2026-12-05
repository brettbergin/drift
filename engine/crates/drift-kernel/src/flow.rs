//! The commands for flow: the ways, by calls, from where a stranger's
//! data comes into a folder's code to where it must not reach.
//!
//! - `flow.start` sets a look through a folder going and answers at
//!   once; `flow.poll` says how it is getting on, and hands over what
//!   was found once it is done. A folder has one look at a time:
//!   starting another calls off the one before. Text that is open and
//!   not saved is read as it is, not as it is on disk. A file whose
//!   text is as it was the look before is not read through again.
//! - Where a language server that is running for the folder says it
//!   knows who calls whom, it is asked what each function calls
//!   before imports and names are gone by. Nothing waits on it: the
//!   asking is done between one `flow.poll` and the next, and a
//!   server that is too long answering is given up on.
//! - `flow.export` writes what a look found as Markdown or as SARIF.
//! - A folder's own rules are in `.drift/flow.toml`, read over the
//!   packs' each time a look starts. `flow.mark` adds a rule to it,
//!   and `flow.catalog` says what is being looked for.
//! - `flow.wait` is for tests.
//!
//! What is found is `drift-flow`'s to say. It is reachability, not
//! proof.

use std::collections::HashMap;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use drift_flow::{
    Bounds, Catalogs, File, Found, Kept, Place, Project, Readers, Rule, Told, ToldCall, calling,
    markdown, paths_told, sarif, shown,
};
use drift_lsp::read as said;
use drift_lsp::uri::file_uri;
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{io_error, parse};
use crate::{CommandError, CommandSpec, Engine};

/// Where a folder keeps its own rules, from its root.
const PROJECT: &str = ".drift/flow.toml";

/// The most that may be asked for of each bound: more is not looking
/// further, it is not coming back.
const MOST_DEPTH: usize = 32;
const MOST_EACH: usize = 20;
const MOST_PATHS: usize = 5000;

/// How a look is getting on, and what it found.
#[derive(Default)]
struct Progress {
    /// How many files it has to read, and how many it has.
    files: usize,
    read: usize,
    /// How many of them it read through: the rest were as they were
    /// the look before.
    parsed: usize,
    /// How many functions a language server was asked about.
    asked: usize,
    done: bool,
    cancelled: bool,
    found: Found,
    problems: Vec<String>,
}

/// The files of a folder, read, and what was wrong with the rules
/// they were read by.
type ReadThrough = (Vec<Arc<File>>, Vec<String>);

/// What a look and whoever asks about it share.
struct Shared {
    cancelled: AtomicBool,
    progress: Mutex<Progress>,
    done: Condvar,
    /// The files once they are read, set down here for the engine to
    /// pick up when a language server is to be asked about them.
    read: Mutex<Option<ReadThrough>>,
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

/// How much of a file with no ending to its name is read to see
/// whether it is a script, and of what language.
const SCRIPT_START_BYTES: u64 = 512;

/// How the file at `path` under `root` begins, if it begins as a
/// script does, with `#!`: enough of it to tell its language by.
fn script_start(root: &Path, path: &str, unsaved: &HashMap<String, String>) -> Option<String> {
    let start = match unsaved.get(path) {
        Some(text) => text.chars().take(SCRIPT_START_BYTES as usize).collect(),
        None => {
            let mut start = Vec::new();
            fs::File::open(root.join(path))
                .ok()?
                .take(SCRIPT_START_BYTES)
                .read_to_end(&mut start)
                .ok()?;
            String::from_utf8_lossy(&start).into_owned()
        }
    };
    start.starts_with("#!").then_some(start)
}

/// The most functions a look asks language servers about, and the
/// longest it gives them to answer in all, however long a server is
/// given for one answer (`lsp.configure`).
const MOST_ASKED: usize = 2000;
const MOST_ASKING: Duration = Duration::from_secs(10);

/// A language server being asked who calls whom, for a look.
struct Asking {
    files: Vec<Arc<File>>,
    problems: Vec<String>,
    /// What has been asked and not answered, by the number its answer
    /// comes back under: the server asked, which file and which of
    /// its functions it is about, and whether it is what the function
    /// calls that was asked (or only which function is there).
    waiting: HashMap<u64, (u64, usize, usize, bool)>,
    /// What has been said so far.
    told: Vec<Told>,
    /// The files shown to a server for the asking, to take back.
    lent: Vec<(u64, String)>,
    /// When what has not been answered is given up on.
    until: Instant,
}

/// A look through a folder, under way or over.
pub(crate) struct Look {
    /// The folder's root, which the files' paths are from.
    root: PathBuf,
    shared: Arc<Shared>,
    asked: Arc<Asked>,
    /// Whether a language server may be asked once the files are
    /// read: one was there for the folder when the look started.
    may_ask: bool,
    asking: Option<Asking>,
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

/// What a look has to go by.
struct Asked {
    /// The folder's root, which the files' paths are from.
    root: PathBuf,
    /// The folder's files, as paths from its root.
    files: Arc<Vec<String>>,
    packs: Packs,
    /// The text of the files that are open in an editor and not
    /// saved.
    unsaved: HashMap<String, String>,
    bounds: Bounds,
    kept: KeptFiles,
}

impl Asked {
    fn text_of(&self, path: &str) -> Option<String> {
        self.unsaved
            .get(path)
            .cloned()
            .or_else(|| fs::read_to_string(self.root.join(path)).ok())
    }
}

/// Reads the folder's files: those of a language that has a catalog,
/// by their names, and scripts with no ending to their names by what
/// their first line says runs them. None if the look was called off,
/// which it has then said.
fn read(asked: &Asked, shared: &Shared) -> Option<(Vec<Arc<File>>, Vec<String>)> {
    let mut languages = Languages::new(asked.packs.clone());
    let (catalogs, mut problems) = catalogs_for(&asked.root, languages.packs());
    let mut readers = Readers::new(catalogs);
    let wanted: Vec<(String, String)> = asked
        .files
        .iter()
        .filter_map(|path| {
            let named = languages
                .packs()
                .detect(Some(Path::new(path)), "")
                .is_some();
            let name = path.rsplit('/').next().unwrap_or(path);
            let start = if named || name.trim_start_matches('.').contains('.') {
                String::new()
            } else {
                script_start(&asked.root, path, &asked.unsaved)?
            };
            let language = readers.language(&languages, path, &start)?;
            Some((path.clone(), language))
        })
        .collect();
    shared.change(|progress| progress.files = wanted.len());
    let read = {
        // One look at a time reads a folder: a look that was called
        // off stops at its next file, and this one waits that long.
        let mut kept = asked.kept.lock().unwrap_or_else(PoisonError::into_inner);
        readers.read_all(
            &mut languages,
            &wanted,
            &|path| asked.text_of(path),
            &mut kept,
            &|| {
                shared.change(|progress| progress.read += 1);
                !shared.cancelled.load(Ordering::Relaxed)
            },
        )
    };
    if read.stopped || shared.cancelled.load(Ordering::Relaxed) {
        shared.finish(|progress| progress.cancelled = true);
        return None;
    }
    shared.change(|progress| progress.parsed = read.parsed);
    problems.extend(readers.take_problems());
    problems.extend(languages.take_problems());
    Some((read.files, problems))
}

/// Finds the paths through `files`, which were read, with what a
/// language server said of who calls whom in them, and says the look
/// is over.
fn search(
    asked: &Asked,
    files: &[Arc<File>],
    told: &[Told],
    problems: Vec<String>,
    shared: &Shared,
) {
    let mut found = paths_told(files, told, &asked.bounds);
    // The line of each hop, from the few files the paths go through.
    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    found.show(|file, line| {
        let text = texts
            .entry(file.to_string())
            .or_insert_with(|| asked.text_of(file));
        text.as_deref()?.lines().nth(line as usize).map(shown)
    });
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

/// A place a language server gave, as flow says one.
fn place(span: &said::Span) -> Place {
    let small = |number: u64| u32::try_from(number).unwrap_or(u32::MAX);
    Place {
        line: small(span.line),
        column: small(span.column),
        end_line: small(span.end_line),
        end_column: small(span.end_column),
    }
}

impl Engine {
    /// Lets go of every look for which `which` holds of its number
    /// and its folder's: it is called off, what it had asked of a
    /// language server is given up on, and the files it had shown one
    /// are taken back.
    pub(crate) fn flow_let_go(&mut self, which: impl Fn(u64, u64) -> bool) {
        let going: Vec<u64> = self
            .flows
            .iter()
            .filter(|(id, (workspace, _))| which(**id, *workspace))
            .map(|(id, _)| *id)
            .collect();
        for id in going {
            let Some((_, mut look)) = self.flows.remove(&id) else {
                continue;
            };
            if let Some(asking) = look.asking.take() {
                for request in asking.waiting.keys() {
                    self.lsp.flow_give_up(*request);
                }
                for (server, uri) in &asking.lent {
                    self.lsp.flow_take_back(*server, uri);
                }
            }
        }
    }

    /// Takes each look on as far as it can go without waiting: one
    /// whose files are read asks the folder's language servers who
    /// calls whom, and one that has its answers, or has waited long
    /// enough for them, sets its search going.
    pub(crate) fn flow_pump(&mut self) {
        let asking = |look: &Look| look.may_ask || look.asking.is_some();
        if !self.flows.values().any(|(_, look)| asking(look)) {
            return;
        }
        self.lsp_pump();
        let ids: Vec<u64> = self.flows.keys().copied().collect();
        for id in ids {
            self.flow_ask(id);
            self.flow_asked(id);
        }
    }

    /// Asks the language servers of look `id`'s folder what each
    /// function calls, if the look's files are read and it has not
    /// asked yet.
    fn flow_ask(&mut self, id: u64) {
        let Some((_, look)) = self.flows.get_mut(&id) else {
            return;
        };
        if !look.may_ask || look.asking.is_some() {
            return;
        }
        let read = look
            .shared
            .read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some((files, problems)) = read else {
            return;
        };
        look.may_ask = false;
        let mut asking = Asking {
            files,
            problems,
            waiting: HashMap::new(),
            told: Vec::new(),
            lent: Vec::new(),
            until: Instant::now() + self.lsp.patience().min(MOST_ASKING),
        };
        let mut asked = 0;
        'servers: for (server, name) in self.lsp.know_calls(&look.root) {
            // The languages it serves, and what it calls each.
            let serves: HashMap<String, String> = self
                .languages
                .borrow()
                .packs()
                .all()
                .iter()
                .filter(|pack| pack.lsp.servers.iter().any(|named| named.name == name))
                .map(|pack| (pack.name.clone(), pack.lsp.language_id.clone()))
                .collect();
            for (index, file) in asking.files.iter().enumerate() {
                let Some(language) = serves.get(&file.language) else {
                    continue;
                };
                let functions = calling(&file.facts);
                if functions.is_empty() {
                    continue;
                }
                if asked + functions.len() > MOST_ASKED {
                    break 'servers;
                }
                let Some(text) = look.asked.text_of(&file.path) else {
                    continue;
                };
                let uri = file_uri(&look.root.join(&file.path));
                if self.lsp.flow_show(server, &uri, language, &text) {
                    asking.lent.push((server, uri.clone()));
                }
                for function in functions {
                    let at = file.facts.functions[function].at;
                    let params = json!({
                        "textDocument": {"uri": uri},
                        "position": {"line": at.line, "character": at.column},
                    });
                    if let Some(request) = self.lsp.flow_ask(server, false, params) {
                        asking
                            .waiting
                            .insert(request, (server, index, function, false));
                        asked += 1;
                    }
                }
            }
        }
        look.shared.change(|progress| progress.asked = asked);
        look.asking = Some(asking);
    }

    /// Sets look `id`'s search going if it was asking a language
    /// server and has been answered, or has waited long enough.
    fn flow_asked(&mut self, id: u64) {
        let Some((_, look)) = self.flows.get_mut(&id) else {
            return;
        };
        let over = look.asking.as_ref().is_some_and(|asking| {
            asking.waiting.is_empty()
                || Instant::now() >= asking.until
                || look.shared.cancelled.load(Ordering::Relaxed)
        });
        if !over {
            return;
        }
        let Some(asking) = look.asking.take() else {
            return;
        };
        for request in asking.waiting.keys() {
            self.lsp.flow_give_up(*request);
        }
        for (server, uri) in &asking.lent {
            self.lsp.flow_take_back(*server, uri);
        }
        let (shared, asked) = (look.shared.clone(), look.asked.clone());
        let Asking {
            files,
            told,
            problems,
            ..
        } = asking;
        let spawned = thread::Builder::new()
            .name("drift-flow".to_owned())
            .spawn(move || search(&asked, &files, &told, problems, &shared));
        if spawned.is_err() {
            look.shared.finish(|progress| {
                progress
                    .problems
                    .push("no thread could be started to look".to_string());
            });
        }
    }

    /// A language server has answered something a look asked, or has
    /// been given up on (`answer` is None).
    pub(crate) fn flow_answered(&mut self, request: u64, answer: Option<&Value>) {
        for (_, look) in self.flows.values_mut() {
            let Some(asking) = &mut look.asking else {
                continue;
            };
            let Some((server, file, function, calls)) = asking.waiting.remove(&request) else {
                continue;
            };
            let Some(answer) = answer else {
                return;
            };
            if !calls {
                // Which function is there, as the server knows it:
                // handed back to it whole, to ask what it calls.
                if let Some(item) = said::call_items(answer).into_iter().next()
                    && let Some(next) = self.lsp.flow_ask(server, true, json!({"item": item.raw}))
                {
                    asking.waiting.insert(next, (server, file, function, true));
                }
                return;
            }
            let read = &asking.files[file];
            // A file's path as a report names it: from the folder's
            // root. Empty for one that is not under it.
            let named = |path: &str| {
                Path::new(path)
                    .strip_prefix(&look.root)
                    .map(|inside| {
                        inside
                            .components()
                            .map(|part| part.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<String>>()
                            .join("/")
                    })
                    .unwrap_or_default()
            };
            let calls = said::outgoing_calls(answer)
                .iter()
                .flat_map(|call| {
                    let (to_file, to) = (named(&call.item.path), place(&call.item.span));
                    call.sites.iter().map(move |site| ToldCall {
                        at: place(site),
                        to_file: to_file.clone(),
                        to,
                    })
                })
                .collect();
            asking.told.push(Told {
                file: read.path.clone(),
                function: read.facts.functions[function].at,
                calls,
            });
            return;
        }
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
    } = parse(args)?;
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
    let kept = engine.flow_kept.entry(workspace).or_default().clone();
    let may_ask = engine.lsp.serves(&root);
    let asked = Arc::new(Asked {
        root: root.clone(),
        files,
        packs,
        unsaved,
        bounds,
        kept,
    });
    let shared = Arc::new(Shared {
        cancelled: AtomicBool::new(false),
        progress: Mutex::new(Progress::default()),
        done: Condvar::new(),
        read: Mutex::new(None),
    });
    let (running, going_by) = (shared.clone(), asked.clone());
    let spawned = thread::Builder::new()
        .name("drift-flow".to_owned())
        .spawn(move || {
            let Some((files, problems)) = read(&going_by, &running) else {
                return;
            };
            if may_ask {
                // Set down for the engine, which asks the server and
                // sets the search going when it has.
                *running.read.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((files, problems));
                running.done.notify_all();
            } else {
                search(&going_by, &files, &[], problems, &running);
            }
        });
    if spawned.is_err() {
        // No thread to be had: a look that found nothing, and says so.
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to look".to_string())
        });
    }
    engine.flow_let_go(|_, of| of == workspace);
    let id = engine.next_id();
    let look = Look {
        root,
        shared,
        asked,
        may_ask,
        asking: None,
    };
    engine.flows.insert(id, (workspace, look));
    // A folder still being listed is looked through as far as it is
    // listed.
    Ok(json!({"flow": id, "listing": listing}))
}

/// How a look is getting on; and, once it is done, what it found.
fn flow_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    engine.flow_pump();
    let look = engine.flow(flow)?;
    let progress = look
        .shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Ok(json!({
        "done": progress.done,
        "cancelled": progress.cancelled,
        "files": progress.files,
        "read": progress.read,
        "parsed": progress.parsed,
        "asked": progress.asked,
        "paths": progress.found.paths,
        "truncated": progress.found.truncated,
        "problems": progress.problems,
    }))
}

/// Does not answer until a look is over. For tests.
fn flow_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    let shared = engine.flow(flow)?.shared.clone();
    loop {
        // A server that is being asked is heard here, as it would be
        // between one `flow.poll` and the next.
        engine.flow_pump();
        let progress = shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if progress.done {
            return Ok(Value::Null);
        }
        drop(
            shared
                .done
                .wait_timeout(progress, Duration::from_millis(5))
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

/// Calls a look off and forgets it.
fn flow_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    engine.flow(flow)?;
    engine.flow_let_go(|id, _| id == flow);
    Ok(Value::Null)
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
    let text = match format.as_str() {
        "markdown" => markdown(&progress.found),
        "sarif" => {
            let log = sarif(
                &progress.found,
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
}

/// Adds a rule to a folder's own that makes calls of a name sources,
/// or sinks.
fn flow_mark(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MarkArgs {
        workspace,
        name,
        what,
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
    let path = engine.workspace(workspace)?.root().join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let mut text = before.clone();
    Project::mark(&mut text, name, sink);
    let changed = text != before;
    if changed {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| io_error(&error))?;
        }
        fs::write(&path, text).map_err(|error| io_error(&error))?;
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
    Ok(json!({"languages": languages, "problems": problems}))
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
