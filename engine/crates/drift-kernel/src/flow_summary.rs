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

use drift_flow::{
    Arrival, Bounds, File, Known, Lasting, Left, Origin, Packages, Reached, Readers, Scope, Spot,
    Summaries, summaries,
};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::flow::{
    KeptFiles, Progress, Shared, catalogs_for, left_wanted, look_wanted, read_folder_with,
    tests_wanted,
};
use crate::flow_packages::{Reading, packages_of};
use crate::{CommandError, CommandSpec, Engine};

/// The most calls a chain may be asked to be kept with, the most
/// calls a summary may be told a server's answer for, and how many
/// functions a poll answers with: as asked, at most, and if not asked.
const MOST_DEPTH: usize = 32;
const MOST_CALLS: usize = 100_000;
const MOST_PAGE: usize = 500;
const USUAL_PAGE: usize = 50;

/// What a summary came to: the summaries, and the files they are of.
pub(crate) struct Taken {
    pub(crate) all: Summaries,
    pub(crate) files: Vec<File>,
    /// The packages the folder uses: a call of a name of one is an
    /// effect site among the files'.
    pub(crate) packages: Packages,
    /// What the folder leaves out of its ways: files that are read
    /// and followed like any other, and listed and counted nowhere.
    pub(crate) left: Left,
    /// The files a pack calls tests that the folder's own code
    /// reaches (`drift_flow::left_reach`), read as the rest are. They
    /// are in no summary and are no way of anything; a check of a
    /// requirement over a capability holds them as the folder's own,
    /// so what a choice of a capability's one way would break counts
    /// their sites too (`flow.capabilities_propose`): what an adoption
    /// accepts is then all a check holds. Empty where the folder says
    /// its tests are looked through: they are among `files` then.
    pub(crate) tests_reached: Vec<File>,
    /// Every file a pack calls a test that was left out, by its path.
    pub(crate) tests: std::collections::BTreeSet<String>,
}

/// A summary under way or over, and the folder it is of.
pub(crate) struct Summed {
    pub(crate) workspace: u64,
    root: PathBuf,
    shared: Arc<Shared>,
    /// How the read of the folder's packages is getting on.
    reading: Arc<Mutex<Reading>>,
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

/// Reads the folder at `root` and sums it up: its files as a look
/// reads them, the packages it uses (by its effects lock, or as they
/// are installed) made effect sites among the files' own, and what
/// each function then reaches. This is the one way a folder is read
/// for its effects, whoever asks: a summary, and a census over
/// capabilities that was handed none. None if `shared` was called
/// off; otherwise what it came to, and what was wrong on the way.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sum_up(
    root: &Path,
    files: &[String],
    packs: Packs,
    bounds: &Bounds,
    known: &[Known],
    unsaved: &HashMap<String, String>,
    kept: &KeptFiles,
    lasting: Option<Arc<dyn Lasting>>,
    shared: &Shared,
    reading: &Mutex<Reading>,
) -> Option<(Taken, Vec<String>)> {
    let mut languages = Languages::new(packs);
    let (catalogs, mut problems) = catalogs_for(root, languages.packs());
    let mut readers = Readers::new(catalogs);
    // The tests are read too, and kept apart: only to tell which of
    // them the folder's own code reaches.
    let (all_read, tests) = read_folder_with(
        root,
        files,
        tests_wanted(root),
        true,
        &mut languages,
        &mut readers,
        unsaved,
        kept,
        shared,
    )?;
    let (mut tests_read, mut read): (Vec<File>, Vec<File>) = all_read
        .into_iter()
        .partition(|file| tests.contains(&file.path));
    // What the folder's packages reach, by its lock or as they are
    // installed: a call of one's name is then a site, as a call of
    // one of the runtime's doors is.
    let mut packages = packages_of(root, &read, &mut languages, lasting, false, shared, reading);
    if shared.cancelled.load(Ordering::Relaxed) {
        return None;
    }
    // A package the folder claims that reaches no door is the
    // capability where it says so (what was wrong with the
    // capabilities is said where they are counted).
    let (capabilities, _) = crate::flow_capabilities::capabilities_for(root, languages.packs());
    packages.claim(&read, &capabilities);
    packages.apply(&mut read);
    shared.change(|progress| progress.counting = true);
    let all = summaries(&read, known, bounds);
    let left = left_wanted(root);
    // Of the tests, those the folder's own code reaches, as a check
    // of a requirement over a capability works it out.
    let tests_reached = if tests_read.is_empty() {
        Vec::new()
    } else {
        packages.apply(&mut tests_read);
        let own = read.len();
        read.append(&mut tests_read);
        let reach = drift_flow::left_reach(&read, &left, &tests, bounds);
        let mut reached = read.split_off(own);
        reached.retain(|file| reach.contains_key(&file.path));
        reached
    };
    if shared.cancelled.load(Ordering::Relaxed) {
        return None;
    }
    problems.extend(readers.take_problems());
    problems.append(&mut packages.problems);
    problems.extend(languages.take_problems());
    Some((
        Taken {
            all,
            files: read,
            packages,
            left,
            tests_reached,
            tests,
        },
        problems,
    ))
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
    lasting: Option<Arc<dyn Lasting>>,
    shared: &Shared,
    reading: &Mutex<Reading>,
    taken: &Mutex<Option<Arc<Taken>>>,
) {
    let Some((summed, problems)) = sum_up(
        root, files, packs, bounds, known, unsaved, kept, lasting, shared, reading,
    ) else {
        shared.finish(|progress| progress.cancelled = true);
        return;
    };
    *taken.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(summed));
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

/// The whole path of `inside`, which has `/` between its parts, in the
/// folder `root`, written as this system writes one: the same file told
/// of by a language server or git is then the same text.
pub(crate) fn whole(root: &Path, inside: &str) -> std::path::PathBuf {
    root.join(inside.replace('/', std::path::MAIN_SEPARATOR_STR))
}

/// `path`, by its whole path or its path from `root`, as it is from
/// `root`: with `/` between its parts, as every file read is named.
pub(crate) fn from_root(root: &Path, path: &str) -> String {
    drift_workspace::from_root(root, Path::new(path)).unwrap_or_else(|| path.to_string())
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

/// How many files a summary had to read, how many it read, and how
/// many tests it left out.
pub(crate) type ReadCounts = (usize, usize, usize);

impl Engine {
    /// What summary `id` came to, for a census of folder `workspace`
    /// to count the ways of, with how many files it had to read, how
    /// many it read, and how many tests it left out.
    pub(crate) fn summary_taken(
        &self,
        id: u64,
        workspace: u64,
    ) -> Result<(Arc<Taken>, ReadCounts), CommandError> {
        let summed = self.summaries.get(&id).ok_or_else(|| no_such_summary(id))?;
        if summed.workspace != workspace {
            return Err(CommandError::new(
                "bad_arguments",
                format!("summary {id} is of another folder"),
            ));
        }
        let taken = summed.taken().ok_or_else(|| not_done(id))?;
        let progress = summed
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Ok((
            taken,
            (progress.files, progress.read, progress.tests_left_out),
        ))
    }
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
    let lasting = engine.lasting();
    let shared = Arc::new(Shared::new());
    let reading = Arc::new(Mutex::new(Reading::default()));
    let taken = Arc::new(Mutex::new(None));
    let (running, from, into) = (shared.clone(), root.clone(), taken.clone());
    let told = reading.clone();
    let spawned = thread::Builder::new()
        .name("drift-summary".to_owned())
        .spawn(move || {
            let shared = running.clone();
            shared.run("summary", || {
                take(
                    &from, &files, packs, &bounds, &known, &unsaved, &kept, lasting, &running,
                    &told, &into,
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
            reading,
            taken,
        },
    );
    Ok(json!({"summary": id, "listing": listing}))
}

/// What a summary is doing: `reading` the folder's files, reading
/// its `packages` once a package is being read, `following` the
/// calls once all is read, `done`, or `cancelled`.
fn phase(progress: &Progress, reading: &Reading) -> &'static str {
    if progress.cancelled {
        "cancelled"
    } else if progress.done {
        "done"
    } else if progress.counting {
        "following"
    } else if !reading.package.is_empty() {
        "packages"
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

/// A door as it is answered. One that is a name of a package says
/// where it comes from (`origin`) and whether what the package does
/// behind it is `certain`; one of a pack's table is as it always was.
fn door_json(door: &Arrival) -> Value {
    let mut answer = json!(door);
    if door.origin != Origin::Table {
        answer["origin"] = json!(door.origin);
        answer["certain"] = json!(door.certain);
    }
    answer
}

/// An effect with its chain, as it is answered: with the lines to
/// show.
pub(crate) fn reached_json(reached: &Reached, packages: &Packages) -> Value {
    let mut answer = json!(reached);
    if let Some(door) = &reached.door {
        answer["door"] = door_json(door);
    }
    let mut lines = reached.lines();
    // A door that is a name of a package: the package, and the calls
    // from the name to the runtime's door, where it was read now.
    if let Some(door) = &reached.door
        && door.origin != Origin::Table
        && let Some((package, name)) = packages.name(&format!("{}.{}", door.module, door.name))
    {
        let effect = name
            .effects
            .iter()
            .find(|effect| effect.effect == door.effect);
        answer["door"]["package"] = json!({
            "name": package.name,
            "version": package.version,
            "how": package.how,
            "via": effect.map(|effect| effect.via.as_str()),
        });
        if let Some(effect) = effect {
            if effect.chain.is_empty() && !effect.via.is_empty() {
                lines.push(format!(
                    "{} {} reaches {}: {} ({})",
                    package.name,
                    package.version.as_deref().unwrap_or_default(),
                    effect.via,
                    effect.effect,
                    package.how
                ));
            }
            lines.extend(effect.chain.iter().cloned());
        }
    }
    answer["lines"] = json!(lines);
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
    let reading = summed
        .reading
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let mut answer = {
        let progress = summed
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        json!({
            "done": progress.done,
            "cancelled": progress.cancelled,
            "phase": phase(&progress, &reading),
            "files": progress.files,
            "read": progress.read,
            "tests_left_out": progress.tests_left_out,
            "problems": progress.problems,
            "truncated": false,
            "unfinished": [],
            "places": 0,
            "counts": [],
            "left_out": 0,
            "total": 0,
            "offset": offset,
            "functions": [],
        })
    };
    let Some(taken) = taken else {
        return Ok(answer);
    };
    let (all, files) = (&taken.all, &taken.files);
    // What the folder leaves out is listed and counted nowhere here,
    // unless it is the one file asked for.
    let left = &taken.left;
    let left_out = files.iter().filter(|file| left.out(&file.path)).count();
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
        match file.as_deref() {
            Some(path) if files[scope.file].path != path => continue,
            None if left_out > 0 && left.out(&files[scope.file].path) => continue,
            _ => {}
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
                .map(|(reached, _)| reached_json(reached, &taken.packages))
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
    answer["counts"] = json!(if left_out == 0 {
        all.counts()
    } else {
        all.counts_where(|scope| !left.out(&files[scope.file].path))
    });
    answer["left_out"] = json!(left_out);
    answer["total"] = json!(total);
    answer["functions"] = json!(functions);
    answer["packages"] = json!({
        "locked": taken.packages.locked,
        "used": taken.packages.packages.iter().filter(|package| package.direct).count(),
        "sites": taken.packages.sites(),
        "unrecorded": taken.packages.unrecorded,
        "unknown": taken.packages.unknown,
        "stale": taken.packages.stale,
    });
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
pub(crate) fn byte_at(text: &str, line: u32, column: u32) -> Option<usize> {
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
            .map(|reached| reached_json(reached, &taken.packages))
            .collect();
        json!({
            "file": carried.file,
            "function": carried.function,
            "at": carried.at,
            "callee": carried.callee,
            "text": carried.text,
            "indent": carried.indent,
            "door": carried.door.as_ref().map(door_json),
            "effects": effects,
        })
    });
    let effects: Vec<Value> = summary
        .effects
        .iter()
        .filter(wanted)
        .map(|reached| reached_json(reached, &taken.packages))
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
        let none = Reading::default();
        assert_eq!(phase(&progress, &none), "reading");
        let some = Reading {
            package: "requests".to_string(),
            read: 0,
            wanted: 1,
        };
        assert_eq!(phase(&progress, &some), "packages");
        progress.counting = true;
        assert_eq!(phase(&progress, &none), "following");
        assert_eq!(phase(&progress, &some), "following");
        progress.done = true;
        assert_eq!(phase(&progress, &none), "done");
        progress.cancelled = true;
        assert_eq!(phase(&progress, &none), "cancelled");
    }

    #[test]
    fn an_effect_names_itself_and_those_under_it() {
        assert!(names("net", "net.http"));
        assert!(names("net.http", "net.http"));
        assert!(!names("net", "native"));
        assert!(!names("net.http", "net"));
    }
    #[test]
    fn a_whole_path_is_named_from_the_root_as_the_files_read_are() {
        let root = std::env::temp_dir().join("app");
        let whole = root.join("src").join("db.py");
        assert_eq!(
            super::from_root(&root, whole.to_str().unwrap()),
            "src/db.py"
        );
        assert_eq!(super::from_root(&root, "src/db.py"), "src/db.py");
    }
}
