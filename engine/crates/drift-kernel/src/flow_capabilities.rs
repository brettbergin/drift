//! The census over capabilities, as commands: every way a folder does
//! each capability today (`drift_flow::capability_census`), worked
//! out off to one side.
//!
//! - `flow.capabilities_start` sets one going and answers at once. It
//!   reads the folder as a look does (text open and not saved as it
//!   is, tests left out unless the folder's own rules say
//!   `tests = true`), with the packages it imports as a summary reads
//!   them (`flow_summary::sum_up`: by its effects lock, or where they
//!   are installed), sums up its effects, and counts the ways. Handed
//!   a `summary` that is done (`flow.summary_start`), it reads nothing
//!   and sums nothing up again: the census is of what that summary
//!   read. A folder has one at a time.
//! - `flow.capabilities_poll` says how it is getting on and, once it
//!   is done, each capability with a way in the folder, ranked by
//!   spread, the quiet ones last; each with its ways grouped by what
//!   they go through. A folder can have thousands of ways of one
//!   capability, so each comes with at most `limit` (ten, if not
//!   said) and says how many `more` there are: `capability` and
//!   `offset` ask for the rest of one. A way's chains come only if
//!   asked for.
//! - `flow.capabilities_wait` is for tests.
//!
//! Nothing here blocks anything, and the family census
//! (`flow.census_*`) is as it was.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use drift_flow::{
    Bounds, Capabilities, CapabilityCensus, CapabilityWay, CapabilityWays, Lasting, Project,
    capability_census_of,
};
use drift_syntax::Packs;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::flow::{KeptFiles, PROJECT, Progress, Shared, look_wanted};
use crate::flow_packages::Reading;
use crate::flow_summary::{Taken, reached_json, sum_up};
use crate::{CommandError, CommandSpec, Engine};

/// The most calls a chain may be asked to be kept with, and how many
/// ways a capability is answered with: if not asked, and at most.
const MOST_DEPTH: usize = 32;
const USUAL_WAYS: usize = 10;
const MOST_WAYS: usize = 200;

/// What a census came to: the capabilities with their ways, and the
/// summaries and files they were worked out from.
struct Found {
    census: CapabilityCensus,
    taken: Arc<Taken>,
}

/// A census over capabilities under way or over, and the folder it is
/// of.
pub(crate) struct Counted {
    pub(crate) workspace: u64,
    shared: Arc<Shared>,
    /// How the read of the folder's packages is getting on.
    reading: Arc<Mutex<Reading>>,
    found: Arc<Mutex<Option<Arc<Found>>>>,
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

/// The capabilities the folder at `root` goes by: what the packs
/// ship with the folder's own over them, and what was wrong with
/// either. Rules that cannot be read at all are said where the rules
/// are read, and drift's stand alone.
fn capabilities_for(root: &Path, packs: &Packs) -> (Capabilities, Vec<String>) {
    let (shipped, mut problems) = Capabilities::load(packs);
    let Some(project) = fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
    else {
        return (shipped, problems);
    };
    let (defined, wrong) = shipped.over(&project);
    problems.extend(wrong.into_iter().map(|why| format!("{PROJECT}: {why}")));
    (defined, problems)
}

/// Counts the ways in what `taken` read, and is done.
fn count(
    root: &Path,
    packs: &Packs,
    taken: Arc<Taken>,
    mut problems: Vec<String>,
    shared: &Shared,
    found: &Mutex<Option<Arc<Found>>>,
) {
    let (capabilities, wrong) = capabilities_for(root, packs);
    problems.extend(wrong);
    let census = capability_census_of(
        &taken.files,
        &taken.all,
        &capabilities,
        &taken.packages,
        &taken.left,
    );
    problems.extend(census.problems.iter().cloned());
    *found.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(Found { census, taken }));
    shared.finish(|progress| progress.problems = problems);
}

/// Reads the folder and sums it up as a summary does
/// ([`sum_up`]: its packages' names are sites among its own), then
/// counts the ways.
#[allow(clippy::too_many_arguments)]
fn take(
    root: &Path,
    files: &[String],
    packs: Packs,
    bounds: &Bounds,
    unsaved: &HashMap<String, String>,
    kept: &KeptFiles,
    lasting: Option<Arc<dyn Lasting>>,
    shared: &Shared,
    reading: &Mutex<Reading>,
    found: &Mutex<Option<Arc<Found>>>,
) {
    let Some((taken, problems)) = sum_up(
        root,
        files,
        packs.clone(),
        bounds,
        &[],
        unsaved,
        kept,
        lasting,
        shared,
        reading,
    ) else {
        shared.finish(|progress| progress.cancelled = true);
        return;
    };
    count(root, &packs, Arc::new(taken), problems, shared, found);
}

#[derive(Deserialize)]
struct StartArgs {
    workspace: u64,
    /// A summary of the folder that is done, to count the ways of.
    summary: Option<u64>,
    /// The most calls a chain is kept with, for a census that sums the
    /// folder up itself.
    depth: Option<usize>,
}

#[derive(Deserialize)]
struct CountedArgs {
    capabilities: u64,
}

fn no_such(id: u64) -> CommandError {
    CommandError::new(
        "no_such_capabilities",
        format!("there is no census over capabilities {id}"),
    )
}

/// Sets a census over a folder's capabilities going. Whatever such
/// census that folder had is called off.
fn capabilities_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs {
        workspace,
        summary,
        depth,
    } = parse(args)?;
    let folder = engine.workspace(workspace)?;
    let (root, files, listing) = (
        folder.root().to_path_buf(),
        folder.files(),
        folder.is_indexing(),
    );
    let packs = engine.languages.borrow().packs().clone();
    let shared = Arc::new(Shared::new());
    let found = Arc::new(Mutex::new(None));
    let reading = Arc::new(Mutex::new(Reading::default()));
    let (running, from, into) = (shared.clone(), root.clone(), found.clone());
    let spawned = if let Some(id) = summary {
        let (taken, said) = engine.summary_taken(id, workspace)?;
        shared.change(|progress| {
            progress.files = said.0;
            progress.read = said.1;
            progress.tests_left_out = said.2;
            progress.counting = true;
        });
        thread::Builder::new()
            .name("drift-capabilities".to_owned())
            .spawn(move || {
                let shared = running.clone();
                shared.run("census over capabilities", || {
                    count(&from, &packs, taken, Vec::new(), &running, &into);
                });
            })
    } else {
        let unsaved: HashMap<String, String> = engine
            .open_under(workspace)?
            .into_iter()
            .filter(|(_, document)| document.buffer.is_dirty())
            .map(|(path, document)| {
                let text = document.buffer.text();
                (path, text.slice_to_string(0..text.len_bytes()))
            })
            .collect();
        let usual = look_wanted(&root).over(Bounds::default());
        let bounds = Bounds {
            depth: depth.unwrap_or(usual.depth).min(MOST_DEPTH),
            ..usual
        };
        let kept = engine.kept_for(workspace);
        let lasting = engine.lasting();
        let told = reading.clone();
        thread::Builder::new()
            .name("drift-capabilities".to_owned())
            .spawn(move || {
                let shared = running.clone();
                shared.run("census over capabilities", || {
                    take(
                        &from, &files, packs, &bounds, &unsaved, &kept, lasting, &running, &told,
                        &into,
                    );
                });
            })
    };
    if spawned.is_err() {
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to take the census".to_string());
        });
    }
    engine
        .capability_censuses
        .retain(|_, counted| counted.workspace != workspace);
    let id = engine.next_id();
    engine.capability_censuses.insert(
        id,
        Counted {
            workspace,
            shared,
            reading,
            found,
        },
    );
    Ok(json!({"capabilities": id, "listing": listing}))
}

/// What a census is doing: `reading` the folder's files, reading its
/// `packages` once a package is being read, `counting` (summing up
/// what each function reaches, then the ways) once all is read,
/// `done`, or `cancelled`.
fn phase(progress: &Progress, reading: &Reading) -> &'static str {
    if progress.cancelled {
        "cancelled"
    } else if progress.done {
        "done"
    } else if progress.counting {
        "counting"
    } else if !reading.package.is_empty() {
        "packages"
    } else {
        "reading"
    }
}

#[derive(Deserialize)]
struct PollArgs {
    capabilities: u64,
    /// Only this capability, by its name.
    capability: Option<String>,
    /// From which of its ways, and at most how many.
    offset: Option<usize>,
    limit: Option<usize>,
    /// Whether each way comes with its chains.
    chains: Option<bool>,
}

/// A way as it is answered: with its chains, if they are asked for.
fn way_json(way: &CapabilityWay, found: &Found, chains: bool) -> Value {
    let mut answer = json!(way);
    if chains {
        let (all, files) = (&found.taken.all, &found.taken.files);
        let reached: Vec<Value> = way
            .effects
            .iter()
            .filter_map(|effect| all.chain(files, way.scope, effect))
            .map(|reached| reached_json(&reached, &found.taken.packages))
            .collect();
        answer["chains"] = json!(reached);
    }
    answer
}

/// A capability as it is answered: what it is, and a page of its ways
/// by what they go through.
fn capability_json(
    ways: &CapabilityWays,
    found: &Found,
    offset: usize,
    limit: usize,
    chains: bool,
) -> Value {
    let page = ways.page(offset, limit);
    let groups: Vec<Value> = page
        .groups
        .iter()
        .map(|group| {
            let shown: Vec<Value> = group
                .ways
                .iter()
                .map(|way| way_json(way, found, chains))
                .collect();
            let mut answer = json!({
                "via": group.via,
                "language": group.language,
                "from": group.from,
                "total": group.total,
                "ways": shown,
            });
            // A package's version, where it is one whose version is
            // known.
            if let Some(version) = &group.version {
                answer["version"] = json!(version);
            }
            answer
        })
        .collect();
    let mut answer = json!(ways);
    answer["offset"] = json!(offset);
    answer["more"] = json!(page.more);
    answer["groups"] = json!(groups);
    answer
}

/// How a census is getting on; and, once it is done, what it found.
fn capabilities_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PollArgs {
        capabilities: id,
        capability,
        offset,
        limit,
        chains,
    } = parse(args)?;
    let counted = engine
        .capability_censuses
        .get(&id)
        .ok_or_else(|| no_such(id))?;
    let found = counted
        .found
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let reading = counted
        .reading
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let mut answer = {
        let progress = counted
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
            "total": 0,
            "capabilities": [],
        })
    };
    let Some(found) = found else {
        return Ok(answer);
    };
    let (offset, limit, chains) = (
        if capability.is_some() {
            offset.unwrap_or(0)
        } else {
            0
        },
        limit.unwrap_or(USUAL_WAYS).min(MOST_WAYS),
        chains.unwrap_or(false),
    );
    let wanted: Vec<&CapabilityWays> = match &capability {
        None => found.census.capabilities.iter().collect(),
        Some(name) => {
            let one = found
                .census
                .capabilities
                .iter()
                .find(|ways| ways.name == *name)
                .ok_or_else(|| {
                    CommandError::new(
                        "no_such_capability",
                        format!("the census found no way of a capability called \"{name}\""),
                    )
                })?;
            vec![one]
        }
    };
    let said: Vec<Value> = wanted
        .iter()
        .map(|ways| capability_json(ways, &found, offset, limit, chains))
        .collect();
    answer["truncated"] = json!(found.taken.all.truncated);
    answer["unfinished"] = json!(found.taken.all.unfinished);
    answer["total"] = json!(said.len());
    answer["capabilities"] = json!(said);
    Ok(answer)
}

/// Does not answer until a census is over. For tests.
fn capabilities_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CountedArgs { capabilities } = parse(args)?;
    let shared = engine
        .capability_censuses
        .get(&capabilities)
        .ok_or_else(|| no_such(capabilities))?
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

/// Calls a census off and forgets it.
fn capabilities_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CountedArgs { capabilities } = parse(args)?;
    engine
        .capability_censuses
        .remove(&capabilities)
        .ok_or_else(|| no_such(capabilities))?;
    Ok(Value::Null)
}

/// The capabilities a folder goes by, for `flow.config`: each as it
/// stands with the folder's own over what is shipped, and what was
/// wrong with either.
pub(crate) fn defined_for(root: &Path, packs: &Packs) -> (Value, Vec<String>) {
    let (capabilities, problems) = capabilities_for(root, packs);
    (json!(capabilities.all()), problems)
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.capabilities_cancel",
        title: "Stop Taking the Census Over Capabilities",
        run: capabilities_cancel,
    },
    CommandSpec {
        name: "flow.capabilities_poll",
        title: "The Census Over Capabilities So Far",
        run: capabilities_poll,
    },
    CommandSpec {
        name: "flow.capabilities_start",
        title: "Take a Census of the Ways the Folder Does Each Capability",
        run: capabilities_start,
    },
    CommandSpec {
        name: "flow.capabilities_wait",
        title: "Wait for the Census Over Capabilities",
        run: capabilities_wait,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_census_over_capabilities_says_what_it_is_doing() {
        let mut progress = Progress::default();
        let none = Reading::default();
        assert_eq!(phase(&progress, &none), "reading");
        let one = Reading {
            package: "requests".to_string(),
            read: 0,
            wanted: 1,
        };
        assert_eq!(phase(&progress, &one), "packages");
        progress.counting = true;
        assert_eq!(phase(&progress, &one), "counting");
        assert_eq!(phase(&progress, &none), "counting");
        progress.done = true;
        assert_eq!(phase(&progress, &none), "done");
        progress.cancelled = true;
        assert_eq!(phase(&progress, &none), "cancelled");
    }
}
