//! The census, as commands: how a folder does each thing today, taken
//! off to one side, and what choosing a sanctioned way would write.
//!
//! - `flow.census_start` sets one going and answers at once;
//!   `flow.census_poll` says how it is getting on and, once it is
//!   done, each family (the marks of one kind: `cipher`) with every
//!   way the folder does it (`drift_flow::census`). A folder has one
//!   at a time. Text open and not saved is read as it is, and tests
//!   are left out unless the folder's own rules say `tests = true`, as
//!   a look leaves them.
//!   While it is under way `phase` says what it is doing: `reading`
//!   the files, then `counting` (who calls what, once every file is
//!   read), then `done`, or `cancelled`: a window says which, and
//!   guesses nothing from the numbers.
//! - `flow.census_propose` says what choosing places for a family
//!   would write, as the edits `flow.config_edit` takes, and which
//!   calls would break it today, each by the fingerprint a check gives
//!   it. It reads what the census read and writes nothing: a window
//!   shows it, and writes only when the person says.
//! - `flow.census_wait` is for tests.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::thread;

use drift_flow::{Bounds, Breaks, File, Project, Readers, census, propose};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::flow::{
    KeptFiles, PROJECT, Progress, Shared, catalogs_for, look_wanted, read_folder, tests_wanted,
};
use crate::{CommandError, CommandSpec, Engine};

/// A census under way or over, and the folder it is of.
pub(crate) struct Census {
    pub(crate) workspace: u64,
    root: std::path::PathBuf,
    shared: Arc<Shared>,
}

impl Drop for Census {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
fn take(
    root: &Path,
    files: &[String],
    packs: Packs,
    kinds: Option<&[String]>,
    unsaved: &HashMap<String, String>,
    kept: &KeptFiles,
    lasting: Option<Arc<dyn drift_flow::Lasting>>,
    shared: &Shared,
) {
    let mut languages = Languages::new(packs);
    let (catalogs, mut problems) = catalogs_for(root, languages.packs());
    let mut readers = Readers::new(catalogs);
    let Some(mut read) = read_folder(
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
    // The families retired into capabilities are made of the calls
    // that carry them (`drift_flow::families`): of the runtime's doors,
    // and of the folder's packages, read as a check reads them.
    let reading = std::sync::Mutex::new(crate::flow_packages::Reading::default());
    let mut packages = crate::flow_packages::packages_of(
        root,
        &read,
        &mut languages,
        lasting,
        false,
        shared,
        &reading,
    );
    if shared.cancelled.load(Ordering::Relaxed) {
        shared.finish(|progress| progress.cancelled = true);
        return;
    }
    let (capabilities, wrong) = crate::flow_capabilities::capabilities_for(root, languages.packs());
    problems.extend(wrong);
    packages.claim(&read, &capabilities);
    packages.apply(&mut read);
    problems.append(&mut packages.problems);
    drift_flow::families::apply(&mut read, &capabilities);
    let bounds = look_wanted(root).over(Bounds::default());
    shared.change(|progress| progress.counting = true);
    let found = census(&read, &bounds, &[], kinds);
    problems.extend(readers.take_problems());
    problems.extend(languages.take_problems());
    shared.finish(|progress| {
        progress.census = Some((found, Arc::new(read)));
        progress.problems.extend(problems);
    });
}

#[derive(Deserialize)]
struct StartArgs {
    workspace: u64,
    #[serde(default)]
    kinds: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct CensusArgs {
    census: u64,
}

fn no_such_census(id: u64) -> CommandError {
    CommandError::new("no_such_census", format!("there is no census {id}"))
}

/// Sets a census of a folder going. Whatever census that folder had is
/// called off.
fn census_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs { workspace, kinds } = parse(args)?;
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
    let kept = engine.kept_for(workspace);
    let lasting = engine.lasting();
    let shared = Arc::new(Shared::new());
    let (running, from) = (shared.clone(), root.clone());
    let spawned = thread::Builder::new()
        .name("drift-census".to_owned())
        .spawn(move || {
            let shared = running.clone();
            shared.run("census", || {
                take(
                    &from,
                    &files,
                    packs,
                    kinds.as_deref(),
                    &unsaved,
                    &kept,
                    lasting,
                    &running,
                );
            });
        });
    if spawned.is_err() {
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to take the census".to_string());
        });
    }
    engine
        .censuses
        .retain(|_, census| census.workspace != workspace);
    let id = engine.next_id();
    engine.censuses.insert(
        id,
        Census {
            workspace,
            root,
            shared,
        },
    );
    Ok(json!({"census": id, "listing": listing}))
}

/// What a census is doing: `reading` the folder's files, `counting`
/// who calls what once they are read, `done`, or `cancelled`.
fn phase(progress: &Progress) -> &'static str {
    if progress.cancelled {
        "cancelled"
    } else if progress.done {
        "done"
    } else if progress.counting {
        "counting"
    } else {
        "reading"
    }
}

/// How a census is getting on; and, once it is done, what it found.
fn census_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CensusArgs { census: id } = parse(args)?;
    let census = engine.censuses.get(&id).ok_or_else(|| no_such_census(id))?;
    let progress = census
        .shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let families = progress
        .census
        .as_ref()
        .map_or_else(|| json!([]), |(found, _)| json!(found.families));
    Ok(json!({
        "done": progress.done,
        "cancelled": progress.cancelled,
        "phase": phase(&progress),
        "files": progress.files,
        "read": progress.read,
        "tests_left_out": progress.tests_left_out,
        "families": families,
        "problems": progress.problems,
    }))
}

/// Does not answer until a census is over. For tests.
fn census_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CensusArgs { census } = parse(args)?;
    let shared = engine
        .censuses
        .get(&census)
        .ok_or_else(|| no_such_census(census))?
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
fn census_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CensusArgs { census } = parse(args)?;
    engine
        .censuses
        .remove(&census)
        .ok_or_else(|| no_such_census(census))?;
    Ok(Value::Null)
}

#[derive(Deserialize)]
struct ProposeArgs {
    census: u64,
    kind: String,
    places: Vec<String>,
}

/// The most places one requirement is proposed with.
const MOST_PLACES: usize = 100;

/// What choosing `places` as where a family is called would write, and
/// what would break it today. Nothing is written.
fn census_propose(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ProposeArgs {
        census: id,
        kind,
        places,
    } = parse(args)?;
    if places.len() > MOST_PLACES {
        return Err(CommandError::new(
            "bad_arguments",
            format!("places: at most {MOST_PLACES}"),
        ));
    }
    let census = engine.censuses.get(&id).ok_or_else(|| no_such_census(id))?;
    let read: Arc<Vec<File>> = {
        let progress = census
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match &progress.census {
            Some((_, read)) => read.clone(),
            None => {
                return Err(CommandError::new(
                    "not_done",
                    format!("census {id} is not done, or was called off"),
                ));
            }
        }
    };
    let path = census.root.join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    // Rules that cannot be read are said where they are read; nothing
    // could be written over them, and the edits below say so.
    let project = Project::parse(&before).unwrap_or_default();
    let proposal = propose(&read, &kind, &places, &project)
        .map_err(|why| CommandError::new("bad_choice", why))?;
    // What the edits alone say, and whether the folder's file takes them.
    let written = drift_flow::edit("", &proposal.edits).unwrap_or_default();
    let problem = drift_flow::edit(&before, &proposal.edits)
        .err()
        .map(|why| format!("{PROJECT}: {why}"));
    let breaks: Vec<Value> = proposal
        .breaks
        .iter()
        .map(|broken| {
            let place = broken.place();
            let (callee, shown) = match &broken.breaks {
                Breaks::Call { callee, shown, .. } => (callee.as_str(), shown.as_str()),
                Breaks::Path(_)
                | Breaks::Capability(_)
                | Breaks::Package(_)
                | Breaks::Import(_)
                | Breaks::Way(_) => ("", ""),
            };
            json!({
                "fingerprint": broken.fingerprint,
                "requirement": broken.requirement,
                "file": place.file,
                "function": place.function,
                "at": place.at,
                "callee": callee,
                "shown": shown,
                "text": place.text,
                "said": broken.said(),
            })
        })
        .collect();
    Ok(json!({
        "kind": kind.trim(),
        "requirement": proposal.requirement,
        "mark": proposal.mark,
        "edits": proposal.edits,
        "written": written,
        "allowed": proposal.allowed,
        "breaks": breaks,
        "already": proposal.already,
        "path": path,
        "problem": problem,
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.census_cancel",
        title: "Stop Taking the Census",
        run: census_cancel,
    },
    CommandSpec {
        name: "flow.census_poll",
        title: "The Census So Far",
        run: census_poll,
    },
    CommandSpec {
        name: "flow.census_propose",
        title: "What Choosing a Sanctioned Way Would Write",
        run: census_propose,
    },
    CommandSpec {
        name: "flow.census_start",
        title: "Take a Census of How the Folder Does Each Thing",
        run: census_start,
    },
    CommandSpec {
        name: "flow.census_wait",
        title: "Wait for the Census",
        run: census_wait,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_census_says_what_it_is_doing() {
        let mut progress = Progress::default();
        assert_eq!(phase(&progress), "reading");
        progress.files = 3;
        progress.read = 3;
        // Every file read is not yet counting: the census says when.
        assert_eq!(phase(&progress), "reading");
        progress.counting = true;
        assert_eq!(phase(&progress), "counting");
        progress.done = true;
        assert_eq!(phase(&progress), "done");
        progress.cancelled = true;
        assert_eq!(phase(&progress), "cancelled");
    }
}
