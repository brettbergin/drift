//! Effect summaries, as commands: what each function of a folder
//! reaches through the functions it calls (`drift_flow::summaries`),
//! worked out off to one side.
//!
//! - `flow.summary_start` sets one going and answers at once;
//!   `flow.summary_poll` says how it is getting on and, once it is
//!   done, how many functions reach each effect and a page of the
//!   functions that reach any, which a file or an effect narrows. A
//!   folder has one at a time. Text open and not saved is read as it
//!   is, and tests are left out unless the folder's own rules say
//!   `tests = true`, as a look leaves them. While it is under way
//!   `phase` says what it is doing: `reading` the files, then
//!   `following` the calls, then `done`, or `cancelled`.
//! - `flow.why` says why one place has the effects it has: of a call,
//!   what it reaches, and of the function round it, each effect with
//!   the chain of calls to its door, as steps with the lines to show.
//!   It reads what the summary read and answers at once.
//! - `flow.summary_wait` is for tests.
//!
//! Nothing here blocks anything: a summary says, and what is sure in
//! it is for a requirement to hold a folder to.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use drift_flow::{Bounds, File, Known, Reached, Readers, Scope, Spot, Summaries, summaries};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::flow::{
    KeptFiles, Progress, Shared, catalogs_for, look_wanted, read_folder, tests_wanted,
};
use crate::{CommandError, CommandSpec, Engine};

/// The most calls a chain may be asked to be kept with, the most
/// calls a summary may be told a server's answer for, and how many
/// functions a poll answers with: as asked, at most, and if not asked.
const MOST_DEPTH: usize = 32;
const MOST_CALLS: usize = 100_000;
const MOST_PAGE: usize = 500;
const USUAL_PAGE: usize = 50;

/// What a summary came to: the summaries, and the files they are of.
struct Taken {
    all: Summaries,
    files: Vec<File>,
}

/// A summary under way or over, and the folder it is of.
pub(crate) struct Summed {
    pub(crate) workspace: u64,
    root: PathBuf,
    shared: Arc<Shared>,
    taken: Arc<Mutex<Option<Arc<Taken>>>>,
}

impl Drop for Summed {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Summed {
    fn taken(&self) -> Option<Arc<Taken>> {
        self.taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[allow(clippy::too_many_arguments)]
fn take(
    root: &Path,
    files: &[String],
    packs: Packs,
    bounds: &Bounds,
    known: &[Known],
    unsaved: &HashMap<String, String>,
    kept: &KeptFiles,
    shared: &Shared,
    taken: &Mutex<Option<Arc<Taken>>>,
) {
    let mut languages = Languages::new(packs);
    let (catalogs, mut problems) = catalogs_for(root, languages.packs());
    let mut readers = Readers::new(catalogs);
    let Some(read) = read_folder(
        root,
        files,
        tests_wanted(root),
        &mut languages,
        &mut readers,
        unsaved,
        kept,
        shared,
    ) else {
        shared.finish(|progress| progress.cancelled = true);
        return;
    };
    shared.change(|progress| progress.counting = true);
    let all = summaries(&read, known, bounds);
    problems.extend(readers.take_problems());
    problems.extend(languages.take_problems());
    *taken.lock().unwrap_or_else(PoisonError::into_inner) =
        Some(Arc::new(Taken { all, files: read }));
    shared.finish(|progress| progress.problems = problems);
}

/// A place a server named, as `flow.start` takes one.
#[derive(Deserialize)]
struct SpotArgs {
    path: String,
    line: u32,
    column: u32,
}

/// What a server said a call reaches, as `flow.start` takes it.
#[derive(Deserialize)]
struct CallArgs {
    #[serde(flatten)]
    at: SpotArgs,
    to: Option<SpotArgs>,
}

/// `path`, by its whole path or its path from `root`, as it is from
/// `root`.
fn from_root(root: &Path, path: &str) -> String {
    Path::new(path).strip_prefix(root).map_or_else(
        |_| path.to_string(),
        |from| from.to_string_lossy().into_owned(),
    )
}

impl SpotArgs {
    fn spot(self, root: &Path) -> Spot {
        Spot {
            file: from_root(root, &self.path),
            line: self.line,
            column: self.column,
        }
    }
}

#[derive(Deserialize)]
struct StartArgs {
    workspace: u64,
    /// The most calls a chain is kept with.
    depth: Option<usize>,
    /// What a language server said calls reach.
    calls: Option<Vec<CallArgs>>,
}

#[derive(Deserialize)]
struct SummaryArgs {
    summary: u64,
}

fn no_such_summary(id: u64) -> CommandError {
    CommandError::new("no_such_summary", format!("there is no summary {id}"))
}

fn not_done(id: u64) -> CommandError {
    CommandError::new(
        "not_done",
        format!("summary {id} is not done, or was called off"),
    )
}

/// Sets the summaries of a folder going. Whatever summary that folder
/// had is called off.
fn summary_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs {
        workspace,
        depth,
        calls,
    } = parse(args)?;
    let calls = calls.unwrap_or_default();
    if calls.len() > MOST_CALLS {
        return Err(CommandError::new(
            "bad_arguments",
            format!("calls: a summary is told of at most {MOST_CALLS}"),
        ));
    }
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
    let usual = look_wanted(&root).over(Bounds::default());
    let bounds = Bounds {
        depth: depth.unwrap_or(usual.depth).min(MOST_DEPTH),
        ..usual
    };
    let known: Vec<Known> = calls
        .into_iter()
        .map(|call| Known {
            at: call.at.spot(&root),
            to: call.to.map(|to| to.spot(&root)),
        })
        .collect();
    let packs = engine.languages.borrow().packs().clone();
    let kept = engine.kept_for(workspace);
    let shared = Arc::new(Shared::new());
    let taken = Arc::new(Mutex::new(None));
    let (running, from, into) = (shared.clone(), root.clone(), taken.clone());
    let spawned = thread::Builder::new()
        .name("drift-summary".to_owned())
        .spawn(move || {
            let shared = running.clone();
            shared.run("summary", || {
                take(
                    &from, &files, packs, &bounds, &known, &unsaved, &kept, &running, &into,
                );
            });
        });
    if spawned.is_err() {
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to sum the folder up".to_string());
        });
    }
    engine
        .summaries
        .retain(|_, summed| summed.workspace != workspace);
    let id = engine.next_id();
    engine.summaries.insert(
        id,
        Summed {
            workspace,
            root,
            shared,
            taken,
        },
    );
    Ok(json!({"summary": id, "listing": listing}))
}

/// What a summary is doing: `reading` the folder's files, `following`
/// the calls once they are read, `done`, or `cancelled`.
fn phase(progress: &Progress) -> &'static str {
    if progress.cancelled {
        "cancelled"
    } else if progress.done {
        "done"
    } else if progress.counting {
        "following"
    } else {
        "reading"
    }
}

#[derive(Deserialize)]
struct PollArgs {
    summary: u64,
    /// Only the functions of this file.
    file: Option<String>,
    /// Only this effect, or the effects under it (`net`).
    effect: Option<String>,
    /// Only what is sure, or only what is not.
    sure: Option<bool>,
    /// Whether each effect comes with its chain.
    chains: Option<bool>,
    offset: Option<usize>,
    limit: Option<usize>,
}

/// Whether `effect` is the one `wanted`, or one under it: `net.http`
/// under `net`.
fn names(wanted: &str, effect: &str) -> bool {
    effect == wanted
        || effect
            .strip_prefix(wanted)
            .is_some_and(|rest| rest.starts_with('.'))
}

/// An effect with its chain, as it is answered: with the lines to
/// show.
fn reached_json(reached: &Reached) -> Value {
    let mut answer = json!(reached);
    answer["lines"] = json!(reached.lines());
    answer
}

/// How a summary is getting on; and, once it is done, what it found.
fn summary_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PollArgs {
        summary: id,
        file,
        effect,
        sure,
        chains,
        offset,
        limit,
    } = parse(args)?;
    let summed = engine
        .summaries
        .get(&id)
        .ok_or_else(|| no_such_summary(id))?;
    let taken = summed.taken();
    let (offset, limit) = (
        offset.unwrap_or(0),
        limit.unwrap_or(USUAL_PAGE).min(MOST_PAGE),
    );
    let mut answer = {
        let progress = summed
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        json!({
            "done": progress.done,
            "cancelled": progress.cancelled,
            "phase": phase(&progress),
            "files": progress.files,
            "read": progress.read,
            "tests_left_out": progress.tests_left_out,
            "problems": progress.problems,
            "truncated": false,
            "unfinished": [],
            "places": 0,
            "counts": [],
            "total": 0,
            "offset": offset,
            "functions": [],
        })
    };
    let Some(taken) = taken else {
        return Ok(answer);
    };
    let (all, files) = (&taken.all, &taken.files);
    let file = file.map(|path| from_root(&summed.root, &path));
    let wanted = |reach: &drift_flow::Reach| {
        effect
            .as_deref()
            .is_none_or(|wanted| names(wanted, &reach.effect))
            && sure.is_none_or(|sure| reach.sure == sure)
    };
    let mut total = 0;
    let mut functions: Vec<Value> = Vec::new();
    for scope in all.scopes() {
        if file
            .as_deref()
            .is_some_and(|path| files[scope.file].path != path)
        {
            continue;
        }
        let reached = all.reached(scope);
        if !reached.iter().any(wanted) {
            continue;
        }
        total += 1;
        if total <= offset || functions.len() >= limit {
            continue;
        }
        let summary = all.summary(files, scope);
        let effects: Vec<Value> = if chains.unwrap_or(false) {
            summary
                .effects
                .iter()
                .zip(&reached)
                .filter(|(_, reach)| wanted(reach))
                .map(|(reached, _)| reached_json(reached))
                .collect()
        } else {
            reached
                .iter()
                .filter(|reach| wanted(reach))
                .map(|reach| json!(reach))
                .collect()
        };
        functions.push(json!({
            "file": summary.file,
            "function": summary.function,
            "place": summary.place,
            "at": summary.at,
            "effects": effects,
            "crossings": summary.crossings,
            "wrapper": summary.wrapper,
            "callers": summary.callers,
            "unsure_callers": summary.unsure_callers,
        }));
    }
    answer["truncated"] = json!(all.truncated);
    answer["unfinished"] = json!(all.unfinished);
    answer["places"] = json!(all.len());
    answer["counts"] = json!(all.counts());
    answer["total"] = json!(total);
    answer["functions"] = json!(functions);
    Ok(answer)
}

/// Does not answer until a summary is over. For tests.
fn summary_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SummaryArgs { summary } = parse(args)?;
    let shared = engine
        .summaries
        .get(&summary)
        .ok_or_else(|| no_such_summary(summary))?
        .shared
        .clone();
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

/// Calls a summary off and forgets it.
fn summary_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SummaryArgs { summary } = parse(args)?;
    engine
        .summaries
        .remove(&summary)
        .ok_or_else(|| no_such_summary(summary))?;
    Ok(Value::Null)
}

#[derive(Deserialize)]
struct WhyArgs {
    summary: u64,
    /// The file, by its whole path or its path from the folder's root.
    file: String,
    /// A place in it, as an editor counts.
    line: u32,
    column: u32,
    /// Only this effect, or the effects under it.
    effect: Option<String>,
}

/// The byte of `text` that column `column` of its line `line` is at,
/// the column in UTF-16 units. Past the line's end is its end; None
/// past the text's.
fn byte_at(text: &str, line: u32, column: u32) -> Option<usize> {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let rest = &text[start..];
    let rest = &rest[..rest.find('\n').unwrap_or(rest.len())];
    let mut units = 0;
    for (byte, char) in rest.char_indices() {
        if units >= column as usize {
            return Some(start + byte);
        }
        units += char.len_utf16();
    }
    Some(start + rest.len())
}

/// Why a place has the effects it has: the call written there, if one
/// is, with what it reaches, and the function round it with each
/// effect's chain.
fn flow_why(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WhyArgs {
        summary: id,
        file,
        line,
        column,
        effect,
    } = parse(args)?;
    let summed = engine
        .summaries
        .get(&id)
        .ok_or_else(|| no_such_summary(id))?;
    let taken = summed.taken().ok_or_else(|| not_done(id))?;
    let (all, files) = (&taken.all, &taken.files);
    let path = from_root(&summed.root, &file);
    let no_such_place = || {
        CommandError::new(
            "no_such_place",
            format!("the summary read no {path} with a line {line}"),
        )
    };
    let index = files
        .iter()
        .position(|read| read.path == path)
        .ok_or_else(no_such_place)?;
    let wanted = |reached: &&Reached| {
        effect
            .as_deref()
            .is_none_or(|wanted| names(wanted, &reached.effect))
    };
    // A file with no function and no call has no text kept, and one
    // place: its top.
    let text = &files[index].facts.text;
    let scope = if text.is_empty() {
        Scope {
            file: index,
            function: None,
        }
    } else {
        let byte = byte_at(text, line, column).ok_or_else(no_such_place)?;
        all.scope_around(files, index, byte)
            .ok_or_else(no_such_place)?
    };
    let summary = all.summary(files, scope);
    let call = all.call_at(files, index, line, column).map(|call| {
        let carried = all.call(files, index, call);
        let effects: Vec<Value> = carried
            .effects
            .iter()
            .filter(wanted)
            .map(reached_json)
            .collect();
        json!({
            "file": carried.file,
            "function": carried.function,
            "at": carried.at,
            "callee": carried.callee,
            "text": carried.text,
            "indent": carried.indent,
            "door": carried.door,
            "effects": effects,
        })
    });
    let effects: Vec<Value> = summary
        .effects
        .iter()
        .filter(wanted)
        .map(reached_json)
        .collect();
    Ok(json!({
        "call": call,
        "function": {
            "file": summary.file,
            "function": summary.function,
            "place": summary.place,
            "at": summary.at,
            "effects": effects,
            "crossings": summary.crossings,
            "wrapper": summary.wrapper,
            "callers": summary.callers,
            "unsure_callers": summary.unsure_callers,
        },
        "truncated": all.truncated,
        "unfinished": all.unfinished,
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.summary_cancel",
        title: "Stop Summing Up the Folder's Effects",
        run: summary_cancel,
    },
    CommandSpec {
        name: "flow.summary_poll",
        title: "The Effect Summaries So Far",
        run: summary_poll,
    },
    CommandSpec {
        name: "flow.summary_start",
        title: "Sum Up What Each Function of the Folder Reaches",
        run: summary_start,
    },
    CommandSpec {
        name: "flow.summary_wait",
        title: "Wait for the Effect Summaries",
        run: summary_wait,
    },
    CommandSpec {
        name: "flow.why",
        title: "Why a Place Has the Effects It Has",
        run: flow_why,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_says_what_it_is_doing() {
        let mut progress = Progress::default();
        assert_eq!(phase(&progress), "reading");
        progress.counting = true;
        assert_eq!(phase(&progress), "following");
        progress.done = true;
        assert_eq!(phase(&progress), "done");
        progress.cancelled = true;
        assert_eq!(phase(&progress), "cancelled");
    }

    #[test]
    fn an_effect_names_itself_and_those_under_it() {
        assert!(names("net", "net.http"));
        assert!(names("net.http", "net.http"));
        assert!(!names("net", "native"));
        assert!(!names("net.http", "net"));
    }
}
