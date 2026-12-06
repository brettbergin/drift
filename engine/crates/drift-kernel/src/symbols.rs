//! The symbol index: what a folder's files define, by name, with no
//! language server.
//!
//! Each file a pack can read is parsed with the pack's grammar and
//! asked what it defines, the way a document's outline is. That is done
//! apart, on threads of its own, a file at a time; a file that has not
//! changed since it was last asked is not asked again. While a pass is
//! under way the answers come from the pass before it, so nothing
//! flickers: a name is found a moment late, never half found.
//!
//! What is open in the editor answers for its own file, saved or not,
//! from the tree the editor already has.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::SystemTime;

use drift_rope::Rope;
use drift_syntax::{Language, Languages, Packs, Symbol, Syntax};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{Target, parse};
use crate::workspace::{Asked, Folders};
use crate::{CommandError, CommandSpec, Engine};

/// A file larger than this is asked what it defines only after every
/// smaller one has been, so that parsing it does not hold up the rest:
/// what the smaller files define is there to be found while it is read.
const LARGE_BYTES: u64 = 2 * 1024 * 1024;

/// A file larger than this is not asked what it defines at all: it is
/// a bundle or a dump.
const MOST_INDEXED_BYTES: u64 = 16 * 1024 * 1024;

/// One thing a file defines.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Defined {
    name: String,
    /// What its pack calls it: `function`, `class`.
    kind: String,
    /// The line its name is on, from 0.
    line: usize,
    /// Where on the line its name starts, in UTF-16 units.
    column: usize,
}

/// What `symbols` are, as places: a line and a UTF-16 column each. An
/// `implementation` (Rust's `impl Point`) is part of a file's outline
/// and defines nothing: Go to Definition of `Point` is not to it.
fn defined(text: &Rope, symbols: Vec<Symbol>) -> Vec<Defined> {
    symbols
        .into_iter()
        .filter(|symbol| symbol.kind != "implementation")
        .map(|symbol| {
            let line = text.byte_to_line(symbol.at);
            let column =
                text.byte_to_utf16(symbol.at) - text.byte_to_utf16(text.line_to_byte(line));
            Defined {
                name: symbol.name,
                kind: symbol.kind,
                line,
                column,
            }
        })
        .collect()
}

/// A file as it was when it was asked: its length and when it was
/// last written.
type Stamp = (u64, Option<SystemTime>);

/// What each file of a folder defines: the file's path from the
/// folder's root, and its list.
type ByFile = Vec<(String, Arc<Vec<Defined>>)>;

/// What one file defines, and the file as it was when it said so.
#[derive(Clone)]
struct FileSymbols {
    stamp: Stamp,
    symbols: Arc<Vec<Defined>>,
}

/// One pass over a folder's files.
struct Pass {
    /// Set to call the pass off: a newer one has started.
    cancelled: AtomicBool,
    finished: Mutex<bool>,
    done: Condvar,
}

impl Pass {
    fn is_finished(&self) -> bool {
        *self.finished.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait(&self) {
        let mut finished = self.finished.lock().unwrap_or_else(PoisonError::into_inner);
        while !*finished {
            finished = self
                .done
                .wait(finished)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn finish(&self) {
        *self.finished.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.done.notify_all();
    }
}

/// What a folder's files define.
pub(crate) struct SymbolIndex {
    /// The list of files the last pass was started for: a new list
    /// (the folder was looked at again) starts another.
    files: Arc<Vec<String>>,
    /// What every file said, as of the last pass that finished.
    table: Arc<Mutex<HashMap<String, FileSymbols>>>,
    pass: Arc<Pass>,
}

impl Drop for SymbolIndex {
    fn drop(&mut self) {
        self.pass.cancelled.store(true, Ordering::Relaxed);
    }
}

impl SymbolIndex {
    /// Starts a pass over `files`, which are paths from `root`.
    fn start(
        root: PathBuf,
        files: Arc<Vec<String>>,
        packs: Packs,
        before: Option<&SymbolIndex>,
    ) -> Self {
        // Whatever pass was under way is no longer wanted.
        if let Some(before) = before {
            before.pass.cancelled.store(true, Ordering::Relaxed);
        }
        let table = before.map_or_else(
            || Arc::new(Mutex::new(HashMap::new())),
            |before| before.table.clone(),
        );
        let pass = Arc::new(Pass {
            cancelled: AtomicBool::new(false),
            finished: Mutex::new(false),
            done: Condvar::new(),
        });
        let index = Self {
            files: files.clone(),
            table: table.clone(),
            pass: pass.clone(),
        };
        let running = pass.clone();
        let spawned = thread::Builder::new()
            .name("drift-symbols".to_owned())
            .spawn(move || {
                run_pass(&root, &files, packs, &table, &running);
                running.finish();
            });
        if spawned.is_err() {
            // No thread to be had: an index that has nothing new, and
            // says it is done.
            pass.finish();
        }
        index
    }

    fn is_indexing(&self) -> bool {
        !self.pass.is_finished()
    }

    /// What every file said, by file.
    fn snapshot(&self) -> HashMap<String, FileSymbols> {
        self.table
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Asks every file of `files` a pack can read what it defines, and
/// puts the answers in `table` in place of what was there. A file that
/// is as it was the last time keeps its answer.
fn run_pass(
    root: &Path,
    files: &[String],
    packs: Packs,
    table: &Mutex<HashMap<String, FileSymbols>>,
    pass: &Pass,
) {
    let known = table.lock().unwrap_or_else(PoisonError::into_inner).clone();
    // Its own languages: loading a grammar and compiling its queries
    // is not something to do on the thread that types.
    let mut languages = Languages::new(packs);
    // Which language each file is in, by its name. One lookup for each
    // name: names repeat.
    let mut by_name: HashMap<&str, Option<Arc<Language>>> = HashMap::new();
    let mut work: Vec<(&String, Arc<Language>)> = Vec::new();
    for file in files {
        let name = file.rsplit('/').next().unwrap_or(file);
        let mut language = match by_name.get(name) {
            Some(language) => language.clone(),
            None => {
                let pack = languages
                    .packs()
                    .detect(Some(Path::new(name)), "")
                    .map(|pack| pack.name.clone());
                let language = pack.and_then(|pack| languages.get(&pack));
                by_name.insert(name, language.clone());
                language
            }
        };
        // A name with no extension that no pack knows (a script) goes by
        // how its own file begins.
        if language.is_none()
            && let Some(pack) = languages
                .packs()
                .detect_file(Path::new(name), || {
                    drift_syntax::read_start(&root.join(file))
                })
                .map(|pack| pack.name.clone())
        {
            language = languages.get(&pack);
        }
        if let Some(language) = language {
            work.push((file, language));
        }
    }

    // The files a pack can read, as they stand now. A large one waits
    // for the rest.
    let mut small = Vec::new();
    let mut large = Vec::new();
    for (file, language) in work {
        let Ok(metadata) = fs::metadata(root.join(file)) else {
            continue;
        };
        let stamp: Stamp = (metadata.len(), metadata.modified().ok());
        let asking = Asking {
            file,
            language,
            stamp,
        };
        let unchanged = known.get(file).is_some_and(|had| had.stamp == stamp);
        if metadata.len() > LARGE_BYTES && !unchanged {
            large.push(asking);
        } else {
            small.push(asking);
        }
    }

    let mut fresh = ask_all(root, &small, &known, pass);
    if pass.cancelled.load(Ordering::Relaxed) {
        return;
    }
    if large.is_empty() {
        *table.lock().unwrap_or_else(PoisonError::into_inner) = fresh;
        return;
    }
    // What the smaller files say is wanted now. A large file keeps what
    // it said before, if anything, until it has been read again.
    let mut meanwhile = fresh.clone();
    for asking in &large {
        if let Some(had) = known.get(asking.file) {
            meanwhile.insert(asking.file.clone(), had.clone());
        }
    }
    *table.lock().unwrap_or_else(PoisonError::into_inner) = meanwhile;

    fresh.extend(ask_all(root, &large, &known, pass));
    if !pass.cancelled.load(Ordering::Relaxed) {
        *table.lock().unwrap_or_else(PoisonError::into_inner) = fresh;
    }
}

/// A file to ask what it defines.
struct Asking<'a> {
    file: &'a String,
    language: Arc<Language>,
    stamp: Stamp,
}

/// What each of `work` defines, on threads of their own, from `known`
/// where a file is as it was. Stops early if `pass` is called off.
fn ask_all(
    root: &Path,
    work: &[Asking<'_>],
    known: &HashMap<String, FileSymbols>,
    pass: &Pass,
) -> HashMap<String, FileSymbols> {
    let next = AtomicUsize::new(0);
    let fresh: Mutex<HashMap<String, FileSymbols>> = Mutex::new(HashMap::new());
    let threads = thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(1, 12)
        .min(work.len().max(1));
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    if pass.cancelled.load(Ordering::Relaxed) {
                        return;
                    }
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(asking) = work.get(at) else {
                        return;
                    };
                    let entry = match known.get(asking.file) {
                        Some(had) if had.stamp == asking.stamp => had.clone(),
                        _ => FileSymbols {
                            stamp: asking.stamp,
                            symbols: Arc::new(asked(
                                &root.join(asking.file),
                                asking.stamp.0,
                                &asking.language,
                            )),
                        },
                    };
                    fresh
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(asking.file.clone(), entry);
                }
            });
        }
    });
    fresh.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// What the file at `path` defines, read as `language`. Nothing for a
/// file that is too large, cannot be read, or is not text.
fn asked(path: &Path, length: u64, language: &Arc<Language>) -> Vec<Defined> {
    if length > MOST_INDEXED_BYTES {
        return Vec::new();
    }
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let rope = Rope::from(text.as_str());
    let mut syntax = Syntax::new(language.clone());
    if !syntax.parse(&rope) {
        return Vec::new();
    }
    defined(&rope, syntax.outline(&rope))
}

impl Engine {
    /// Makes sure the folder `id` has an index that is of its files as
    /// they are listed now, starting a pass if it has not. Whether
    /// answers may still change: the files are still being listed, or
    /// a pass is under way.
    fn index_symbols(&mut self, id: u64) -> Result<bool, CommandError> {
        let workspace = self.workspace(id)?;
        if workspace.is_indexing() {
            return Ok(true);
        }
        let files = workspace.files();
        let current = self
            .symbols
            .get(&id)
            .is_some_and(|index| Arc::ptr_eq(&index.files, &files));
        if !current {
            let root = workspace.root().to_path_buf();
            let packs = self.languages.borrow().packs().clone();
            let started = SymbolIndex::start(root, files, packs, self.symbols.get(&id));
            self.symbols.insert(id, started);
        }
        Ok(self.symbols.get(&id).is_some_and(SymbolIndex::is_indexing))
    }

    /// What the folder `id`'s files define, by file, in the order of
    /// the files' paths; with what is open in the editor answering for
    /// its own file. And whether that may still change.
    fn defined_in(&mut self, id: u64) -> Result<(ByFile, bool), CommandError> {
        let indexing = self.index_symbols(id)?;
        let root = self.workspace(id)?.root().to_path_buf();
        let mut files: HashMap<String, Arc<Vec<Defined>>> = self
            .symbols
            .get(&id)
            .map(SymbolIndex::snapshot)
            .unwrap_or_default()
            .into_iter()
            .map(|(path, file)| (path, file.symbols))
            .collect();
        // What is open, as it is in the editor now.
        for document in self.documents.values_mut() {
            let Some(inside) = document
                .path()
                .and_then(|path| path.strip_prefix(&root).ok())
                .map(|inside| inside.to_string_lossy().into_owned())
            else {
                continue;
            };
            let Some(syntax) = document.syntax.get_mut() else {
                continue;
            };
            syntax.follow(&mut document.buffer);
            let text = document.buffer.text();
            files.insert(inside, Arc::new(defined(text, syntax.outline(text))));
        }
        let mut files: ByFile = files.into_iter().collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Ok((files, indexing))
    }
}

#[derive(Deserialize)]
struct WorkspaceArgs {
    workspace: u64,
}

#[derive(Deserialize)]
struct DefinitionsArgs {
    workspace: u64,
    /// The name, whole and as it is written.
    name: String,
    /// The file it is asked from, by its path from the folder's root:
    /// what that file defines comes first, then files of its kind.
    near: Option<String>,
}

#[derive(Deserialize)]
struct FindArgs {
    #[serde(flatten)]
    folders: Folders,
    #[serde(default)]
    query: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    50
}

#[derive(Deserialize)]
struct DocArgs {
    #[serde(flatten)]
    target: Target,
}

fn listed(path: &str, symbol: &Defined) -> Value {
    json!({
        "name": symbol.name,
        "kind": symbol.kind,
        "path": path,
        "line": symbol.line,
        "column": symbol.column,
    })
}

/// How far the folder's index has got.
fn symbols_status(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let indexing = engine.index_symbols(workspace)?;
    let table = engine
        .symbols
        .get(&workspace)
        .map(SymbolIndex::snapshot)
        .unwrap_or_default();
    Ok(json!({
        "indexing": indexing,
        "files": table.len(),
        "symbols": table.values().map(|file| file.symbols.len()).sum::<usize>(),
    }))
}

/// Does not answer until every file has been asked. For tests and
/// measurements; a window asks and is told whether more may be coming.
fn symbols_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args.clone())?;
    engine.workspace(workspace)?.wait_indexed();
    engine.index_symbols(workspace)?;
    if let Some(pass) = engine
        .symbols
        .get(&workspace)
        .map(|index| index.pass.clone())
    {
        pass.wait();
    }
    symbols_status(engine, args)
}

/// Where a name is defined: every file that defines it, the file it
/// was asked from first, then files of that file's kind, then the rest
/// by path.
fn symbols_definitions(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DefinitionsArgs {
        workspace,
        name,
        near,
    } = parse(args)?;
    let (files, indexing) = engine.defined_in(workspace)?;
    let extension = |path: &str| -> Option<String> {
        Path::new(path)
            .extension()
            .map(|extension| extension.to_string_lossy().to_lowercase())
    };
    let near_kind = near.as_deref().and_then(extension);
    let mut found: Vec<(u8, &str, &Defined)> = Vec::new();
    for (path, symbols) in &files {
        let nearness = if near.as_deref() == Some(path.as_str()) {
            0
        } else if near_kind.is_some() && extension(path) == near_kind {
            1
        } else {
            2
        };
        found.extend(
            symbols
                .iter()
                .filter(|symbol| symbol.name == name)
                .map(|symbol| (nearness, path.as_str(), symbol)),
        );
    }
    // The files are in order already, and so is each file's own list.
    found.sort_by_key(|(nearness, ..)| *nearness);
    let definitions: Vec<Value> = found
        .iter()
        .map(|(_, path, symbol)| listed(path, symbol))
        .collect();
    Ok(json!({"definitions": definitions, "indexing": indexing}))
}

/// The names that what was typed fits best, best first; with nothing
/// typed, every name in order.
fn symbols_find(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FindArgs {
        folders,
        query,
        limit,
    } = parse(args)?;
    let (workspaces, several) = match folders.asked(engine)? {
        Asked::One(workspace) => (vec![workspace], false),
        Asked::Several(workspaces) => (workspaces, true),
    };
    let mut each = Vec::new();
    let mut indexing = false;
    for workspace in &workspaces {
        let (files, still) = engine.defined_in(*workspace)?;
        indexing |= still;
        each.push(files);
    }
    let mut all: Vec<(usize, &str, &Defined)> = each
        .iter()
        .enumerate()
        .flat_map(|(order, files)| {
            files.iter().flat_map(move |(path, symbols)| {
                symbols
                    .iter()
                    .map(move |symbol| (order, path.as_str(), symbol))
            })
        })
        .collect();
    // By name, whatever its case; names that are the same, in the
    // order of their folders and then of their files. Of two that fit
    // as well, the first is listed first.
    all.sort_by_cached_key(|(order, path, symbol)| {
        (symbol.name.to_lowercase(), *order, *path, symbol.line)
    });
    let names: Vec<&str> = all
        .iter()
        .map(|(_, _, symbol)| symbol.name.as_str())
        .collect();
    let ranked = drift_workspace::rank(&names, &query, limit);
    let symbols: Vec<Value> = ranked
        .matches
        .iter()
        .map(|found| {
            let (order, path, symbol) = all[found.index];
            let mut entry = listed(path, symbol);
            entry["positions"] = json!(found.positions);
            // Across folders, each says which it is of.
            if several {
                entry["workspace"] = json!(workspaces[order]);
            }
            entry
        })
        .collect();
    Ok(json!({
        "symbols": symbols,
        "total": ranked.total,
        "indexing": indexing,
    }))
}

/// The name under the primary caret of a view: the word the caret is
/// in or at the end of; or, if something is selected on one line, that.
/// Null where there is no word.
fn symbols_word(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WordArgs {
        target,
        line,
        column,
    } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    let text = document.buffer.text();
    let range = match (line, column) {
        // At a place: the word the character there is in, whatever
        // the caret is on. Just past a word is not in it, as a pointer
        // just past it is not on it.
        (Some(line), Some(column)) => {
            let within = usize::try_from(line).is_ok_and(|line| line < text.len_lines());
            let offset = document.offset_at(line, column);
            if within {
                document
                    .buffer
                    .word_at(offset)
                    .filter(|range| range.end > offset)
            } else {
                None
            }
        }
        _ => {
            let primary = document.selections(view).primary();
            if primary.is_empty() {
                document.buffer.word_at(primary.head)
            } else {
                Some(primary.range())
            }
        }
    };
    let found = range
        .map(|range| (text.slice_to_string(range.clone()), range))
        .filter(|(word, _)| !word.is_empty() && !word.contains('\n'));
    Ok(match found {
        Some((word, range)) => json!({
            "word": word,
            "start": document.position(range.start),
            "end": document.position(range.end),
        }),
        None => json!({"word": null}),
    })
}

/// A view, and a place in its document to ask about instead of the
/// caret.
#[derive(Deserialize)]
struct WordArgs {
    #[serde(flatten)]
    target: Target,
    line: Option<u64>,
    column: Option<u64>,
}

/// The commands for the symbol index.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "symbols.definitions",
        title: "Where a Name Is Defined",
        run: symbols_definitions,
    },
    CommandSpec {
        name: "symbols.find",
        title: "Find a Symbol",
        run: symbols_find,
    },
    CommandSpec {
        name: "symbols.status",
        title: "Symbol Index Status",
        run: symbols_status,
    },
    CommandSpec {
        name: "symbols.wait",
        title: "Finish Indexing Symbols",
        run: symbols_wait,
    },
    CommandSpec {
        name: "symbols.word",
        title: "The Name Under the Caret",
        run: symbols_word,
    },
];
