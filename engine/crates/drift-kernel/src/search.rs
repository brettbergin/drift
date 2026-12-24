//! The commands for search: across a folder's files, in one document,
//! and picked out in the text on screen.
//!
//! - `search.start` sets a search of a folder going and answers at
//!   once; `search.poll` hands over what it has found since the place
//!   asked from. A folder has one search at a time: starting another
//!   calls off the one before. Text that is open and not saved is
//!   searched as it is, not as it is on disk.
//! - `search.replace` writes the files. A file that is open with
//!   unsaved changes is left alone and named; one that is open and
//!   unchanged is read again.
//! - `search.undo` puts back the files one replace wrote, as they were,
//!   each only if it is still what the replace wrote. The last few
//!   replaces of each folder can be undone, each once.
//! - `search.stale` says which files a search found matches in are not
//!   as they were when it searched them, and, apart, which files it
//!   found nothing in have changed since.
//! - `highlight.set` picks text out in every document, in the lines a
//!   viewport hands over. Slot 0 is what is being looked for, by one
//!   scope (a window, say) and drawn only for that scope; the slots
//!   after it are pins, each drawn in a color of its own for everyone.
//! - `find.next` and `find.replace` work in one document, through one
//!   of its views; with `within`, only in what `find.within` kept of
//!   what was selected, which stays on its text through edits.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use drift_buffer::{Selection, Selections};
use drift_rope::Rope;
use drift_workspace::{Progress, Query, TextPattern, Written};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{Target, parse, reload};
use crate::document::Document;
use crate::viewport::MOST_PINS;
use crate::workspace::{Asked, Folders};
use crate::{CommandError, CommandSpec, Engine};

/// A document larger than this is not searched by `find.next` for a
/// pattern that may run across lines: its text would have to be copied
/// out whole for each key. Any other pattern is looked for a window of
/// whole lines at a time, at any size.
const MOST_FIND_BYTES: usize = 64 * 1024 * 1024;

/// How much of a document is looked through at a time, when it is not
/// copied out whole: a large document is cut into windows of about this
/// many bytes, each ending at the end of a line, and they are looked
/// through on several threads.
const FIND_WINDOW: usize = 4 * 1024 * 1024;

/// How much of a large document is looked at at a time for a pattern
/// that may run across lines. Matches are kept only from the first half
/// of each window, so one that starts there is seen whole if it is
/// shorter than half a window.
const SPAN_WINDOW: usize = 8 * 1024 * 1024;

/// How many replaces of a folder are kept to undo.
const MOST_UNDOS: usize = 8;

/// The layer of a document's tracked ranges (`Buffer::set_tracked`)
/// that holds what a find is kept to: what was selected when Find in
/// Selection was turned on, as edits have since moved it.
pub(crate) const LAYER_FIND: u32 = 2;

/// What to look for: the part of a search, a highlight, and a find that
/// is the same.
#[derive(Clone, Deserialize)]
struct Wanted {
    pattern: String,
    #[serde(default)]
    regex: bool,
    #[serde(default)]
    case_sensitive: bool,
    #[serde(default)]
    whole_word: bool,
}

impl Wanted {
    fn compile(&self) -> Result<TextPattern, CommandError> {
        TextPattern::new(
            &self.pattern,
            self.regex,
            self.case_sensitive,
            self.whole_word,
        )
        .map_err(bad_pattern)
    }
}

fn bad_pattern(why: String) -> CommandError {
    CommandError::new("bad_pattern", why)
}

/// Text picked out in every document.
pub(crate) struct Highlight {
    wanted: Wanted,
    pub(crate) pattern: TextPattern,
    /// The one document it is picked out in, and there only in what a
    /// find is kept to (`find.within`). Every document, all through,
    /// when None.
    pub(crate) within: Option<u64>,
}

#[derive(Deserialize)]
struct StartArgs {
    #[serde(flatten)]
    folders: Folders,
    #[serde(flatten)]
    wanted: Wanted,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    replacement: Option<String>,
    #[serde(default)]
    limit: usize,
}

#[derive(Deserialize)]
struct ReplaceArgs {
    search: Option<u64>,
    workspace: u64,
    #[serde(flatten)]
    wanted: Wanted,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    replacement: String,
    /// The files to change, by their paths from the root. All that
    /// match, when left out.
    files: Option<Vec<String>>,
    /// What to leave as it is: whole files, and matches by where they
    /// start.
    #[serde(default)]
    leave_out: Vec<LeftOut>,
}

/// A file a replace leaves as it is, or some of its matches.
#[derive(Deserialize)]
struct LeftOut {
    /// The file, by its path from the root.
    path: String,
    /// The matches to leave, by where each starts as a search said.
    /// The whole file, when left out.
    hits: Option<Vec<Place>>,
}

/// Where a match starts: its line, counted from 0, and where on it in
/// UTF-16 units.
#[derive(Deserialize)]
struct Place {
    line: usize,
    column: usize,
}

#[derive(Deserialize)]
struct UndoArgs {
    undo: u64,
}

#[derive(Deserialize)]
struct SearchArgs {
    search: u64,
    #[serde(default)]
    after: Option<After>,
}

/// Where to ask a search from: after this many files with matches; or,
/// of a search across folders, after this many of each folder's, in
/// the folders' order.
#[derive(Deserialize)]
#[serde(untagged)]
enum After {
    One(usize),
    Each(Vec<usize>),
}

/// Where to ask the folder at `place` among a search's from.
fn after_of(after: Option<&After>, place: usize) -> usize {
    match after {
        None => 0,
        Some(After::One(after)) => *after,
        Some(After::Each(each)) => each.get(place).copied().unwrap_or(0),
    }
}

impl Engine {
    /// The documents open on files under the folder `workspace`, by
    /// each file's path from the folder's root.
    pub(crate) fn open_under(
        &self,
        workspace: u64,
    ) -> Result<Vec<(String, &Document)>, CommandError> {
        let root = self.workspace(workspace)?.root().to_path_buf();
        Ok(self
            .documents
            .values()
            .filter_map(|document| {
                let rest = document.path()?.strip_prefix(&root).ok()?;
                let parts: Vec<String> = rest
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                Some((parts.join("/"), document))
            })
            .collect())
    }

    /// What is open under the folder `workspace` with unsaved changes,
    /// as it is now, by each file's path from the folder's root.
    fn unsaved_under(&self, workspace: u64) -> Result<HashMap<String, String>, CommandError> {
        Ok(self
            .open_under(workspace)?
            .into_iter()
            .filter(|(_, document)| document.buffer.is_dirty())
            .map(|(path, document)| {
                let text = document.buffer.text();
                (path, text.slice_to_string(0..text.len_bytes()))
            })
            .collect())
    }

    /// The files open under `workspace`, as those with unsaved changes,
    /// which are not to be written, and the rest, by the document open
    /// on each.
    fn dirty_and_clean_under(
        &self,
        workspace: u64,
    ) -> Result<(HashSet<String>, HashMap<PathBuf, u64>), CommandError> {
        let mut dirty = HashSet::new();
        let mut clean = HashMap::new();
        for (path, document) in self.open_under(workspace)? {
            if document.buffer.is_dirty() {
                dirty.insert(path);
            } else if let Some(target) = document.path() {
                clean.insert(target.to_path_buf(), document.id);
            }
        }
        Ok((dirty, clean))
    }

    /// Reads again the documents in `clean` (from
    /// [`Self::dirty_and_clean_under`]) on the files in `paths`, and
    /// answers with the ids of those read.
    fn reload_written(
        &mut self,
        paths: &[String],
        written: &[Written],
        clean: &HashMap<PathBuf, u64>,
    ) -> Vec<u64> {
        let mut reloaded = Vec::new();
        // Only successful writes count. Use the recorded destination so
        // following a link again cannot reload a different document.
        let changed: HashSet<_> = paths.iter().collect();
        for file in written {
            if changed.contains(&file.path)
                && let Some(id) = clean.get(file.target())
                && let Some(document) = self.documents.get_mut(id)
                && reload(document).is_ok()
            {
                reloaded.push(*id);
            }
        }
        reloaded
    }
}

/// Sets a search of a folder going, or of each of several folders at
/// once. Whatever search a folder had is called off.
fn search_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs {
        folders,
        wanted,
        include,
        exclude,
        replacement,
        limit,
    } = parse(args)?;
    let query = |unsaved| Query {
        pattern: wanted.pattern.clone(),
        regex: wanted.regex,
        case_sensitive: wanted.case_sensitive,
        whole_word: wanted.whole_word,
        include: include.clone(),
        exclude: exclude.clone(),
        replacement: replacement.clone(),
        unsaved,
        limit,
        ..Query::default()
    };
    match folders.asked(engine)? {
        Asked::One(workspace) => {
            let id = start_in(engine, workspace, query)?;
            Ok(json!({"search": id}))
        }
        Asked::Several(workspaces) => {
            let mut each = Vec::new();
            for workspace in workspaces {
                each.push((workspace, start_in(engine, workspace, query)?));
            }
            let id = engine.next_id();
            let folders: Vec<Value> = each
                .iter()
                .map(|(workspace, search)| json!({"workspace": workspace, "search": search}))
                .collect();
            engine.search_groups.insert(id, each);
            Ok(json!({"search": id, "folders": folders}))
        }
    }
}

/// Sets a search of the folder `workspace` going, calling off whatever
/// search it had, and any search across folders that was of it.
fn start_in(
    engine: &mut Engine,
    workspace: u64,
    query: impl Fn(HashMap<String, String>) -> Query,
) -> Result<u64, CommandError> {
    // What is open and not saved is searched as it is now.
    let unsaved = engine.unsaved_under(workspace)?;
    let search = engine
        .workspace(workspace)?
        .search(query(unsaved))
        .map_err(bad_pattern)?;
    engine.searches.retain(|_, (of, _)| *of != workspace);
    engine
        .search_groups
        .retain(|_, each| each.iter().all(|(of, _)| *of != workspace));
    let id = engine.next_id();
    engine.searches.insert(id, (workspace, search));
    Ok(id)
}

/// The folders and searches of the search across folders `id`; None if
/// it is not one. A part that has been let go of lets the whole go.
fn group(engine: &Engine, id: u64) -> Option<Result<Vec<(u64, u64)>, CommandError>> {
    let each = engine.search_groups.get(&id)?;
    if each
        .iter()
        .any(|(_, search)| !engine.searches.contains_key(search))
    {
        return Some(Err(no_such_search(id)));
    }
    Some(Ok(each.clone()))
}

fn no_such_search(id: u64) -> CommandError {
    CommandError::new("no_such_search", format!("there is no search {id}"))
}

fn progress(found: &Progress) -> Value {
    let files: Vec<Value> = found
        .files
        .iter()
        .map(|file| {
            let hits: Vec<Value> = file
                .hits
                .iter()
                .map(|hit| {
                    let mut shown = json!({
                        "line": hit.line,
                        "column": hit.column,
                        "length": hit.length,
                        "text": hit.text,
                        "text_column": hit.text_column,
                        "replaced": hit.replaced,
                    });
                    // Only a match that runs on past its line says
                    // where it ends.
                    if let Some((line, column)) = hit.end {
                        shown["end_line"] = json!(line);
                        shown["end_column"] = json!(column);
                    }
                    shown
                })
                .collect();
            json!({"path": file.path, "hits": hits})
        })
        .collect();
    json!({
        "files": files,
        "done": found.done,
        "cancelled": found.cancelled,
        "truncated": found.truncated,
        "searched_files": found.searched_files,
        "matched_files": found.matched_files,
        "matches": found.matches,
    })
}

/// What a search has found: the files with matches after the first
/// `after` of them, and how far it has got.
fn search_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SearchArgs { search, after } = parse(args)?;
    if let Some(each) = group(engine, search) {
        let mut folders = Vec::new();
        let (mut done, mut cancelled, mut truncated) = (true, false, false);
        let (mut searched, mut matched, mut matches) = (0, 0, 0);
        for (place, (workspace, part)) in each?.into_iter().enumerate() {
            let found = engine.searches[&part]
                .1
                .poll(after_of(after.as_ref(), place));
            done &= found.done;
            cancelled |= found.cancelled;
            truncated |= found.truncated;
            searched += found.searched_files;
            matched += found.matched_files;
            matches += found.matches;
            let mut shown = progress(&found);
            shown["workspace"] = json!(workspace);
            folders.push(shown);
        }
        return Ok(json!({
            "folders": folders,
            "done": done,
            "cancelled": cancelled,
            "truncated": truncated,
            "searched_files": searched,
            "matched_files": matched,
            "matches": matches,
        }));
    }
    let (_, running) = engine
        .searches
        .get(&search)
        .ok_or_else(|| no_such_search(search))?;
    Ok(progress(&running.poll(after_of(after.as_ref(), 0))))
}

/// Does not answer until a search is over. For tests and measurements.
fn search_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SearchArgs { search, .. } = parse(args)?;
    if let Some(each) = group(engine, search) {
        for (_, part) in each? {
            engine.searches[&part].1.wait();
        }
        return Ok(Value::Null);
    }
    let (_, running) = engine
        .searches
        .get(&search)
        .ok_or_else(|| no_such_search(search))?;
    running.wait();
    Ok(Value::Null)
}

/// Calls a search off and forgets it.
fn search_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SearchArgs { search, .. } = parse(args)?;
    if let Some(each) = engine.search_groups.remove(&search) {
        for (_, part) in each {
            engine.searches.remove(&part);
        }
        return Ok(Value::Null);
    }
    engine
        .searches
        .remove(&search)
        .map(|_| Value::Null)
        .ok_or_else(|| no_such_search(search))
}

/// Replaces every match in a folder's files with something else, in
/// the files themselves.
fn search_replace(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ReplaceArgs {
        search,
        workspace,
        wanted,
        include,
        exclude,
        replacement,
        files,
        leave_out,
    } = parse(args)?;
    // A file open with unsaved changes is not written under them; one
    // open and unchanged is read again afterwards.
    let (leave, unchanged) = engine.dirty_and_clean_under(workspace)?;
    let query = Query {
        pattern: wanted.pattern,
        regex: wanted.regex,
        case_sensitive: wanted.case_sensitive,
        whole_word: wanted.whole_word,
        include,
        exclude,
        replacement: Some(replacement),
        left_out: leave_out
            .into_iter()
            .map(|left| {
                let places = left
                    .hits
                    .map(|hits| hits.iter().map(|hit| (hit.line, hit.column)).collect());
                (left.path, places)
            })
            .collect(),
        ..Query::default()
    };
    let mut done = if let Some(id) = search {
        let missing = || {
            CommandError::new(
                "stale_preview",
                "the preview is no longer available; search again",
            )
        };
        let part = if let Some(group) = group(engine, id) {
            group?
                .into_iter()
                .find(|(of, _)| *of == workspace)
                .ok_or_else(missing)?
                .1
        } else {
            id
        };
        let (_, preview) = engine
            .searches
            .get(&part)
            .filter(|(of, _)| *of == workspace)
            .ok_or_else(missing)?;
        preview
            .replace_preview(query, files.as_deref(), &leave)
            .map_err(|why| CommandError::new("stale_preview", why))?
    } else {
        engine
            .workspace(workspace)?
            .replace(query, files.as_deref(), &leave)
            .map_err(bad_pattern)?
    };
    let reloaded = engine.reload_written(&done.files, &done.undo, &unchanged);
    // What it wrote is kept to undo, for the last few of the folder's.
    let undo = (!done.undo.is_empty()).then(|| {
        let id = engine.next_id();
        engine
            .replaces
            .push((id, workspace, std::mem::take(&mut done.undo)));
        let kept = engine
            .replaces
            .iter()
            .filter(|(_, of, _)| *of == workspace)
            .count();
        if kept > MOST_UNDOS
            && let Some(oldest) = engine
                .replaces
                .iter()
                .position(|(_, of, _)| *of == workspace)
        {
            engine.replaces.remove(oldest);
        }
        id
    });
    Ok(json!({
        "files": done.files,
        "replacements": done.replacements,
        "skipped": done.skipped,
        "failed": failures(&done.failed),
        "reloaded": reloaded,
        "undo": undo,
    }))
}

fn failures(failed: &[(String, String)]) -> Vec<Value> {
    failed
        .iter()
        .map(|(path, why)| json!({"path": path, "why": why}))
        .collect()
}

/// Undoes a replace across files: puts back each file it wrote as it
/// was, unless it has changed since or is open with unsaved changes.
/// Keep only transiently skipped paths for another guarded attempt.
fn search_undo(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let UndoArgs { undo } = parse(args)?;
    let at = engine
        .replaces
        .iter()
        .position(|(id, _, _)| *id == undo)
        .ok_or_else(|| {
            CommandError::new(
                "no_such_undo",
                format!("there is no replace {undo} to undo"),
            )
        })?;
    let workspace = engine.replaces[at].1;
    let (leave, unchanged) = engine.dirty_and_clean_under(workspace)?;
    let (_, _, mut written) = engine.replaces.remove(at);
    let done = engine.workspace(workspace)?.restore(&written, &leave);
    let reloaded = engine.reload_written(&done.files, &written, &unchanged);
    let retry: std::collections::HashSet<_> = done.skipped.iter().collect();
    written.retain(|entry| retry.contains(&entry.path));
    if !written.is_empty() {
        engine.replaces.insert(at, (undo, workspace, written));
    }
    Ok(json!({
        "files": done.files,
        "skipped": done.skipped,
        "changed": done.changed,
        "failed": failures(&done.failed),
        "reloaded": reloaded,
    }))
}

/// Which files a search found matches in are not as they were when it
/// searched them: changed on disk or in the editor, or gone. Apart from
/// them, as `unmatched_changed`, the files it searched and found nothing
/// in that have changed since (by length and time written on disk, or
/// text in the editor), any of which may match now.
fn search_stale(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SearchArgs { search, .. } = parse(args)?;
    if let Some(each) = group(engine, search) {
        let mut folders = Vec::new();
        for (workspace, part) in each? {
            let mut shown = stale_of(engine, part)?;
            shown["workspace"] = json!(workspace);
            folders.push(shown);
        }
        return Ok(json!({"folders": folders}));
    }
    if !engine.searches.contains_key(&search) {
        return Err(no_such_search(search));
    }
    stale_of(engine, search)
}

/// What has changed since the search `search` of one folder looked.
fn stale_of(engine: &Engine, search: u64) -> Result<Value, CommandError> {
    let (workspace, running) = &engine.searches[&search];
    let unsaved = engine.unsaved_under(*workspace)?;
    Ok(json!({
        "files": running.stale(&unsaved),
        "unmatched_changed": running.unmatched_changed(&unsaved),
    }))
}

// MARK: Highlights

#[derive(Deserialize)]
struct SlotArgs {
    slot: u8,
    #[serde(default)]
    scope: u64,
}

#[derive(Deserialize)]
struct HighlightArgs {
    slot: u8,
    /// Who is looking, for slot 0: each window has its own.
    #[serde(default)]
    scope: u64,
    /// A document: only in it, in what its find is kept to.
    within: Option<u64>,
    #[serde(flatten)]
    wanted: Wanted,
}

#[derive(Deserialize)]
struct ListArgs {
    #[serde(default)]
    scope: u64,
}

fn check(slot: u8, scope: u64) -> Result<(), CommandError> {
    if slot > MOST_PINS {
        return Err(CommandError::new(
            "bad_arguments",
            format!("slot: there are slots 0 to {MOST_PINS}; {slot} is not one"),
        ));
    }
    if slot > 0 && scope != 0 {
        return Err(CommandError::new(
            "bad_arguments",
            "scope: a pin is picked out for everyone, so it has no scope",
        ));
    }
    Ok(())
}

/// Picks text out in every document: slot 0 is what is being looked
/// for, by the scope that is looking, and the slots after it are pins,
/// which every scope draws.
fn highlight_set(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let HighlightArgs {
        slot,
        scope,
        within,
        wanted,
    } = parse(args)?;
    check(slot, scope)?;
    let pattern = wanted.compile()?;
    let highlight = Highlight {
        wanted,
        pattern,
        within,
    };
    if slot == 0 {
        engine.looked_for.insert(scope, highlight);
    } else {
        engine.highlights.insert(slot, highlight);
    }
    Ok(Value::Null)
}

fn highlight_clear(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SlotArgs { slot, scope } = parse(args)?;
    check(slot, scope)?;
    if slot == 0 {
        engine.looked_for.remove(&scope);
    } else {
        engine.highlights.remove(&slot);
    }
    Ok(Value::Null)
}

/// What a scope draws: what it is looking for, and the pins.
fn highlight_list(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ListArgs { scope } = parse(args)?;
    let listed: Vec<Value> = engine
        .looked_for
        .get(&scope)
        .map(|looked_for| (0, looked_for))
        .into_iter()
        .chain(engine.highlights.iter().map(|(slot, pin)| (*slot, pin)))
        .map(|(slot, highlight)| {
            json!({
                "slot": slot,
                "pattern": highlight.wanted.pattern,
                "regex": highlight.wanted.regex,
                "case_sensitive": highlight.wanted.case_sensitive,
                "whole_word": highlight.wanted.whole_word,
            })
        })
        .collect();
    Ok(json!({"highlights": listed}))
}

// MARK: In one document

#[derive(Deserialize)]
struct FindArgs {
    #[serde(flatten)]
    target: Target,
    #[serde(flatten)]
    wanted: Wanted,
    /// Toward the start of the text.
    #[serde(default)]
    backward: bool,
    /// Whether the pattern is still being typed: the match is looked
    /// for from where the selection starts, so that it stays put while
    /// it grows, and not from where it ends.
    #[serde(default)]
    incremental: bool,
    /// Only in what the find is kept to (`find.within`).
    #[serde(default)]
    within: bool,
}

#[derive(Deserialize)]
struct FindReplaceArgs {
    #[serde(flatten)]
    target: Target,
    #[serde(flatten)]
    wanted: Wanted,
    replacement: String,
    /// Every match in the document, in one step to undo.
    #[serde(default)]
    all: bool,
    /// Only in what the find is kept to (`find.within`).
    #[serde(default)]
    within: bool,
}

#[derive(Deserialize)]
struct WithinArgs {
    #[serde(flatten)]
    target: Target,
    /// Keep finds to what is selected now; or, false, let go of that.
    keep: bool,
}

/// How a document's text is looked through for a find.
enum Looked {
    /// Copied out whole: a small document, or a pattern that may run
    /// from one line into the next.
    Whole(String),
    /// A window of whole lines at a time, which a match on one line
    /// never crosses.
    InLines,
    /// A pattern that may run across lines, in a large document: one
    /// overlapping window at a time, from the end of the last match.
    Spanning,
}

impl Looked {
    /// How to look through `document` for `pattern`, which `wanted`
    /// was compiled into.
    fn at(
        document: &Document,
        wanted: &Wanted,
        pattern: &TextPattern,
    ) -> Result<Looked, CommandError> {
        let text = document.buffer.text();
        let len = text.len_bytes();
        // `\A` and `\z` are the start and end of everything looked at,
        // which in a window is not the document's.
        let ends_of_text =
            wanted.regex && (wanted.pattern.contains(r"\A") || wanted.pattern.contains(r"\z"));
        if len > FIND_WINDOW && !ends_of_text {
            return Ok(if pattern.crosses_lines() {
                Looked::Spanning
            } else {
                Looked::InLines
            });
        }
        if len > MOST_FIND_BYTES {
            return Err(CommandError::new(
                "too_large",
                "this document is too large to search this way",
            ));
        }
        Ok(Looked::Whole(text.slice_to_string(0..len)))
    }

    /// Every match of `pattern` in `text`, the document's.
    fn matches(&self, text: &Rope, pattern: &TextPattern) -> Vec<(usize, usize)> {
        match self {
            Looked::Whole(whole) => pattern.matches(whole.as_bytes()),
            Looked::InLines => matches_in_windows(text, pattern),
            Looked::Spanning => matches_spanning(text, pattern),
        }
    }

    /// What the match of `pattern` at `start` of `text` is replaced
    /// by; as [`TextPattern::replacement`].
    fn replacement(
        &self,
        text: &Rope,
        pattern: &TextPattern,
        start: usize,
        replacement: &str,
        expands: bool,
    ) -> String {
        match self {
            Looked::Whole(whole) => {
                pattern.replacement(whole.as_bytes(), start, replacement, expands)
            }
            Looked::InLines => {
                // A match on one line needs only its line.
                let line = text.byte_to_line(start);
                let from = text.line_to_byte(line);
                let line_text = text.slice_to_string(from..text.line_to_byte(line + 1));
                pattern.replacement(line_text.as_bytes(), start - from, replacement, expands)
            }
            Looked::Spanning => {
                let (from, around) = around(text, start, SPAN_WINDOW / 2);
                pattern.replacement(around.as_bytes(), start - from, replacement, expands)
            }
        }
    }
}

/// Every match of `pattern`, which never runs across lines, in `text`:
/// looked through a window of whole lines at a time, the windows shared
/// out over several threads, so a document of any size can be searched
/// without copying it out whole.
fn matches_in_windows(text: &Rope, pattern: &TextPattern) -> Vec<(usize, usize)> {
    let len = text.len_bytes();
    let mut windows = Vec::with_capacity(len / FIND_WINDOW + 1);
    let mut start = 0;
    while start < len {
        let mut end = (start + FIND_WINDOW).min(len);
        if end < len {
            // On to the start of the next line.
            end = text.line_to_byte(text.byte_to_line(end) + 1).max(end);
        }
        windows.push(start..end);
        start = end;
    }
    let look = |windows: &[std::ops::Range<usize>]| -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for window in windows {
            let piece = text.slice_to_string(window.clone());
            found.extend(
                pattern
                    .matches(piece.as_bytes())
                    .into_iter()
                    .map(|(start, end)| (window.start + start, window.start + end)),
            );
        }
        found
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(1, 8)
        .min(windows.len().max(1));
    if threads <= 1 {
        return look(&windows);
    }
    let per_thread = windows.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let runs: Vec<_> = windows
            .chunks(per_thread)
            .map(|run| scope.spawn(move || look(run)))
            .collect();
        let mut found = Vec::new();
        for run in runs {
            match run.join() {
                Ok(more) => found.extend(more),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        found
    })
}

/// The text from the character before `start` (so that what a match
/// starts beside can be seen) to about `ahead` bytes past it, and where
/// it starts.
fn around(text: &Rope, start: usize, ahead: usize) -> (usize, String) {
    let from = if start == 0 {
        0
    } else {
        text.floor_char_boundary(start - 1)
    };
    let end = text.floor_char_boundary((start + ahead).min(text.len_bytes()));
    (from, text.slice_to_string(from..end.max(start)))
}

/// Every match of `pattern`, which may run across lines, in `text`,
/// without copying it out whole: from the end of the last match, a
/// window of [`SPAN_WINDOW`] at a time, keeping the matches that start in
/// its first half. A match that runs to the end of a window may have been
/// cut short, so it is looked for again from a window that starts with
/// it. A match longer than half a window may be found shorter than it is.
fn matches_spanning(text: &Rope, pattern: &TextPattern) -> Vec<(usize, usize)> {
    let len = text.len_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while from < len {
        let (window_start, window) = around(text, from, SPAN_WINDOW);
        let window_end = window_start + window.len();
        let at_end = window_end >= len;
        let keep_before = if at_end { len } else { from + SPAN_WINDOW / 2 };
        let mut next = from - window_start;
        let mut resume = keep_before;
        while let Some((start, end)) = pattern.next(window.as_bytes(), next) {
            let (start, end) = (window_start + start, window_start + end);
            if start >= keep_before {
                break;
            }
            if !at_end && end >= window_end && start > from {
                // Perhaps cut short: again, from a window that starts here.
                resume = start;
                break;
            }
            found.push((start, end));
            resume = resume.max(end);
            next = end - window_start;
        }
        from = text.floor_char_boundary(resume).max(from + 1).min(len);
        // Not into the middle of a character.
        while from < len && !text.is_char_boundary(from) {
            from += 1;
        }
    }
    found
}

/// The matches of `pattern` in a document: all of them, or with
/// `within` those wholly inside what the document's find is kept to,
/// which is none when it is kept to nothing.
fn matches_in(
    document: &Document,
    pattern: &TextPattern,
    looked: &Looked,
    within: bool,
) -> Vec<(usize, usize)> {
    let matches = looked.matches(document.buffer.text(), pattern);
    if !within {
        return matches;
    }
    let kept = document.buffer.tracked(LAYER_FIND);
    matches
        .into_iter()
        .filter(|(start, end)| {
            kept.iter()
                .any(|stretch| stretch.start <= *start && *end <= stretch.end)
        })
        .collect()
}

/// Keeps the finds in a document to what is selected through one of
/// its views, every selection with something in it, from now on and
/// through the edits to come; or lets go of that. Answers with how
/// many stretches it is kept to: none, with nothing selected.
fn find_within(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WithinArgs { target, keep } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    let stretches: Vec<_> = if keep {
        document
            .selections(view)
            .items()
            .iter()
            .filter(|selection| !selection.is_empty())
            .map(drift_buffer::Selection::range)
            .collect()
    } else {
        Vec::new()
    };
    let count = stretches.len();
    document.buffer.set_tracked(LAYER_FIND, stretches);
    Ok(json!({"stretches": count}))
}

/// Selects, in view number `view` of `document`, the match of
/// `matches` that follows the selection: the first that starts at or
/// after `from`, or with `backward` the last that ends at or before
/// it, going round if there is none. Answers with what a find says.
fn select_match(
    document: &mut Document,
    view: usize,
    matches: &[(usize, usize)],
    from: usize,
    backward: bool,
) -> Value {
    let chosen = if backward {
        matches.iter().rposition(|(_, end)| *end <= from)
    } else {
        matches.iter().position(|(start, _)| *start >= from)
    };
    let (index, wrapped) = match (chosen, matches.is_empty()) {
        (_, true) => {
            let mut answer = document.change(view, false);
            answer["found"] = json!(false);
            answer["wrapped"] = json!(false);
            answer["count"] = json!(0);
            answer["index"] = json!(0);
            return answer;
        }
        (Some(index), _) => (index, false),
        (None, _) => (if backward { matches.len() - 1 } else { 0 }, true),
    };
    let (start, end) = matches[index];
    document
        .buffer
        .set_selections(Selections::single(Selection::new(start, end)));
    let mut answer = document.change(view, false);
    answer["found"] = json!(true);
    answer["wrapped"] = json!(wrapped);
    answer["count"] = json!(matches.len());
    answer["index"] = json!(index + 1);
    answer
}

/// Selects the next match of a pattern in a document, after the
/// selection or before it, going round at the ends.
fn find_next(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FindArgs {
        target,
        wanted,
        backward,
        incremental,
        within,
    } = parse(args)?;
    let pattern = wanted.compile()?;
    let (document, view) = engine.target(&target)?;
    document.buffer.set_current_view(view);
    let looked = Looked::at(document, &wanted, &pattern)?;
    let matches = matches_in(document, &pattern, &looked, within);
    let selected = document.selections(view).primary();
    let from = if backward || incremental {
        selected.start()
    } else {
        selected.end()
    };
    Ok(select_match(document, view, &matches, from, backward))
}

/// Replaces the selected match with something else and selects the
/// next one; or, with `all`, replaces every match in the document in
/// one step. With no match selected it only finds the next.
fn find_replace(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FindReplaceArgs {
        target,
        wanted,
        replacement,
        all,
        within,
    } = parse(args)?;
    let pattern = wanted.compile()?;
    let (document, view) = engine.target(&target)?;
    crate::commands::still_loading(document, "edited")?;
    document.buffer.set_current_view(view);
    let looked = Looked::at(document, &wanted, &pattern)?;
    let matches = matches_in(document, &pattern, &looked, within);
    let selected = document.selections(view).primary();
    let chosen: Vec<(usize, usize)> = if all {
        matches.clone()
    } else {
        matches
            .iter()
            .copied()
            .filter(|found| *found == (selected.start(), selected.end()))
            .collect()
    };
    // What each becomes, all worked out from the text as it was.
    let becomes: Vec<String> = chosen
        .iter()
        .map(|(start, _)| {
            looked.replacement(
                document.buffer.text(),
                &pattern,
                *start,
                &replacement,
                wanted.regex,
            )
        })
        .collect();
    drop(looked);
    // From the last to the first, so that the places of the ones still
    // to do are not moved by the ones done.
    let mut replaced = 0;
    for ((start, end), becomes) in chosen.iter().zip(&becomes).rev() {
        let normalized = if becomes.contains("\r\n") {
            std::borrow::Cow::Owned(becomes.replace("\r\n", "\n"))
        } else {
            std::borrow::Cow::Borrowed(becomes.as_str())
        };
        if end - start == normalized.len()
            && document.buffer.text().slice_to_string(*start..*end) == normalized
        {
            continue;
        }
        if replaced == 0 {
            document.buffer.begin_undo_group();
        }
        document.buffer.replace(*start..*end, becomes);
        replaced += 1;
    }
    if replaced > 0 {
        document.buffer.end_undo_group();
    }
    // What is left to find, in the text as it is now.
    let looked = Looked::at(document, &wanted, &pattern)?;
    let matches = matches_in(document, &pattern, &looked, within);
    let mut answer = if all {
        // Every match is gone, unless what replaced one matches too;
        // the selection is left where the edits carried it.
        let mut answer = document.change(view, replaced > 0);
        answer["found"] = json!(false);
        answer["wrapped"] = json!(false);
        answer["count"] = json!(matches.len());
        answer["index"] = json!(0);
        answer
    } else {
        // The buffer normalizes CRLF in the replacement. Use its actual
        // caret, or the original selection when there was no edit.
        let after = document.selections(view).primary().end();
        let mut answer = select_match(document, view, &matches, after, false);
        answer["changed"] = json!(replaced > 0);
        answer
    };
    answer["replaced"] = json!(replaced);
    Ok(answer)
}

/// The commands for search.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "find.next",
        title: "Find Next",
        run: find_next,
    },
    CommandSpec {
        name: "find.replace",
        title: "Replace",
        run: find_replace,
    },
    CommandSpec {
        name: "find.within",
        title: "Find in Selection",
        run: find_within,
    },
    CommandSpec {
        name: "highlight.clear",
        title: "Clear a Highlight",
        run: highlight_clear,
    },
    CommandSpec {
        name: "highlight.list",
        title: "List Highlights",
        run: highlight_list,
    },
    CommandSpec {
        name: "highlight.set",
        title: "Highlight Text",
        run: highlight_set,
    },
    CommandSpec {
        name: "search.cancel",
        title: "Call Off a Search",
        run: search_cancel,
    },
    CommandSpec {
        name: "search.poll",
        title: "Search Results",
        run: search_poll,
    },
    CommandSpec {
        name: "search.replace",
        title: "Replace in Files",
        run: search_replace,
    },
    CommandSpec {
        name: "search.stale",
        title: "Out-of-Date Search Results",
        run: search_stale,
    },
    CommandSpec {
        name: "search.start",
        title: "Search in Files",
        run: search_start,
    },
    CommandSpec {
        name: "search.wait",
        title: "Finish a Search",
        run: search_wait,
    },
    CommandSpec {
        name: "search.undo",
        title: "Undo Replace in Files",
        run: search_undo,
    },
];
