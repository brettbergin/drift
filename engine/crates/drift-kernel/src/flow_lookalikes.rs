//! Define by pointing, and look-alikes, as commands
//! (docs/capabilities.md, "Definition: choosing the way" and
//! "Look-alikes"; docs/flow.md, "Fingerprints and look-alikes").
//!
//! Each answers from a census over capabilities that is done
//! (`flow.capabilities_start`): its read of the folder, its summaries,
//! and the fingerprints of every function, taken once as it counted.
//! Nothing here reads the folder a second time.
//!
//! - `flow.capability_point` says of the function at a place what it
//!   looks like (effects, shape, callees), which capabilities its
//!   effects fit, the ways of those, and its look-alikes. Handed a
//!   `workspace` whose census is not done, it sets one going (or says
//!   the one going) and answers with its number: point again once it
//!   is done.
//! - `flow.capability_lookalikes` pages through the look-alikes of a
//!   function.
//! - `flow.capability_define` makes the function the sanctioned way:
//!   of a capability its effects fit, or of a new one of the folder's
//!   own, by its name, with its fingerprint kept.
//!
//! A look-alike is a suggestion: it is never a way, never counted, and
//! never breaks a requirement.

use std::collections::HashSet;
use std::fs;
use std::sync::{Arc, PoisonError};

use drift_flow::{CapabilityEntry, Edit, Fingerprint, Project, Scope};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::flow::PROJECT;
use crate::flow_capabilities::Found;
use crate::flow_summary::{byte_at, from_root};
use crate::{CommandError, CommandSpec, Engine};

/// How many look-alikes are answered if not asked, and at most.
const USUAL_LOOKALIKES: usize = 10;
const MOST_LOOKALIKES: usize = 200;
/// How many ways of each capability that fits are said.
const WAYS_SHOWN: usize = 5;

fn no_such(id: u64) -> CommandError {
    CommandError::new(
        "no_such_capabilities",
        format!("there is no census over capabilities {id}"),
    )
}

/// The census `id`, done; or why not.
fn done(engine: &Engine, id: u64) -> Result<(u64, Arc<Found>), CommandError> {
    let counted = engine
        .capability_censuses
        .get(&id)
        .ok_or_else(|| no_such(id))?;
    let found = counted
        .found
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or_else(|| {
            CommandError::new(
                "not_done",
                format!("the census over capabilities {id} is not done, or was called off"),
            )
        })?;
    Ok((counted.workspace, found))
}

/// The census of `workspace` going, or that one, by its number, and
/// whether it is done.
fn of_workspace(engine: &Engine, workspace: u64) -> Option<(u64, bool)> {
    engine
        .capability_censuses
        .iter()
        .filter(|(_, counted)| counted.workspace == workspace)
        .map(|(id, counted)| {
            let done = counted
                .found
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_some();
            (*id, done)
        })
        .max()
}

/// The function `file` (by its whole path or from the folder's root)
/// has at `line` and `column`, among what `found` read.
fn function_at(
    engine: &Engine,
    workspace: u64,
    found: &Found,
    file: &str,
    line: u32,
    column: u32,
) -> Result<Scope, CommandError> {
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let path = from_root(&root, file);
    let files = &found.taken.files;
    let no_function = || {
        CommandError::new(
            "no_such_function",
            format!("the census read no function of {path} at line {}", line + 1),
        )
    };
    let index = files
        .iter()
        .position(|read| read.path == path)
        .ok_or_else(no_function)?;
    let byte = byte_at(&files[index].facts.text, line, column).ok_or_else(no_function)?;
    found
        .taken
        .all
        .scope_around(files, index, byte)
        .filter(|scope| scope.function.is_some())
        .ok_or_else(no_function)
}

/// A fingerprint as it is answered: what it is made of, without its
/// k-grams.
fn print_json(print: &Fingerprint) -> Value {
    let mut answer = json!(print);
    answer["body"] = json!(
        print
            .body
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    );
    answer
}

/// The capabilities whose effects `print`'s effects fit, heaviest
/// first, and those that name it already.
fn fits(found: &Found, print: &Fingerprint) -> Vec<Value> {
    let mut fitting: Vec<(&drift_flow::Capability, bool)> = Vec::new();
    for (effects, sure) in [(&print.effects_sure, true), (&print.effects_unsure, false)] {
        for effect in effects {
            for capability in found.capabilities.all() {
                if !capability.carries(effect) {
                    continue;
                }
                match fitting
                    .iter_mut()
                    .find(|(had, _)| had.name == capability.name)
                {
                    Some((_, was_sure)) => *was_sure |= sure,
                    None => fitting.push((capability, sure)),
                }
            }
        }
    }
    fitting.sort_by(|(a, a_sure), (b, b_sure)| {
        a.quiet
            .cmp(&b.quiet)
            .then(b_sure.cmp(a_sure))
            .then(b.weight.cmp(&a.weight))
    });
    fitting
        .into_iter()
        .map(|(capability, sure)| {
            let ways = found
                .census
                .capabilities
                .iter()
                .find(|ways| ways.name == capability.name);
            json!({
                "name": capability.name,
                "title": capability.title,
                "weight": capability.weight,
                "quiet": capability.quiet,
                "sure": sure,
                "ways_total": ways.map_or(0, |ways| ways.ways_total),
                "ways": ways
                    .map(|ways| ways.ways.iter().take(WAYS_SHOWN).map(|way| json!({
                        "place": way.place,
                        "kind": way.kind,
                        "via": way.via,
                        "from": way.from,
                        "sanctioned": way.sanctioned,
                    })).collect::<Vec<_>>())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// The capabilities whose `functions` or `sanctioned` name `place`.
fn naming(found: &Found, scope: Scope) -> Vec<String> {
    let (files, all) = (&found.taken.files, &found.taken.all);
    found
        .capabilities
        .all()
        .iter()
        .filter(|capability| {
            capability
                .functions
                .iter()
                .chain(&capability.sanctioned)
                .any(|place| {
                    found
                        .index
                        .named(files, all, place)
                        .is_some_and(|print| print.scope == scope)
                })
        })
        .map(|capability| capability.name.clone())
        .collect()
}

/// A page of the look-alikes of `scope`.
fn lookalikes_json(found: &Found, scope: Scope, offset: usize, limit: usize) -> (Value, usize) {
    let all = found.index.like(scope, &HashSet::new());
    let end = offset.saturating_add(limit).min(all.len());
    let page = all.get(offset.min(end)..end).unwrap_or_default();
    (json!(page), all.len() - end)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PointArgs {
    /// A census that is done.
    capabilities: Option<u64>,
    /// Or the folder, whose census is used, or set going.
    workspace: Option<u64>,
    file: String,
    line: u32,
    column: u32,
    /// At most how many look-alikes.
    limit: Option<usize>,
}

/// What the function at a place looks like, which capabilities it
/// fits, and the functions shaped like it.
fn capability_point(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PointArgs {
        capabilities,
        workspace,
        file,
        line,
        column,
        limit,
    } = parse(args)?;
    let id = match (capabilities, workspace) {
        (Some(id), _) => id,
        (None, Some(workspace)) => match of_workspace(engine, workspace) {
            Some((id, true)) => id,
            Some((id, false)) => {
                return Ok(json!({"capabilities": id, "done": false, "started": false}));
            }
            None => {
                let started = crate::flow_capabilities::start(engine, workspace)?;
                return Ok(json!({"capabilities": started, "done": false, "started": true}));
            }
        },
        (None, None) => {
            return Err(CommandError::new(
                "bad_arguments",
                "capabilities or workspace: which census to point in",
            ));
        }
    };
    let (workspace, found) = done(engine, id)?;
    let scope = function_at(engine, workspace, &found, &file, line, column)?;
    let print = found.index.get(scope).ok_or_else(|| {
        CommandError::new(
            "no_such_function",
            "that function is not the folder's own code (it is left out of its ways)",
        )
    })?;
    let limit = limit.unwrap_or(USUAL_LOOKALIKES).min(MOST_LOOKALIKES);
    let (lookalikes, more) = lookalikes_json(&found, scope, 0, limit);
    Ok(json!({
        "capabilities": id,
        "done": true,
        "function": {
            "file": print.file,
            "function": print.function,
            "place": print.place,
            "at": print.at,
        },
        "fingerprint": print_json(print),
        "trivial": print.tokens < drift_flow::MOST_TRIVIAL,
        "fits": fits(&found, print),
        "named_by": naming(&found, scope),
        "lookalikes": lookalikes,
        "more": more,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookalikesArgs {
    capabilities: u64,
    /// The function, `file::function`.
    place: String,
    offset: Option<usize>,
    limit: Option<usize>,
}

/// A page of the look-alikes of a function.
fn capability_lookalikes(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let LookalikesArgs {
        capabilities: id,
        place,
        offset,
        limit,
    } = parse(args)?;
    let (_, found) = done(engine, id)?;
    let print = found
        .index
        .named(&found.taken.files, &found.taken.all, &place)
        .ok_or_else(|| {
            CommandError::new(
                "no_such_function",
                format!("{place} is not one function of the folder's own code"),
            )
        })?;
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(USUAL_LOOKALIKES).min(MOST_LOOKALIKES);
    let (lookalikes, more) = lookalikes_json(&found, print.scope, offset, limit);
    Ok(json!({
        "place": print.place,
        "offset": offset,
        "lookalikes": lookalikes,
        "more": more,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DefineArgs {
    workspace: u64,
    /// A census of the folder that is done; the folder's own, if not
    /// said.
    capabilities: Option<u64>,
    /// What to call a new capability.
    name: String,
    title: Option<String>,
    does: Option<String>,
    /// The file, by its whole path or from the folder's root.
    file: String,
    /// The function in it, with what it is written in where that is
    /// needed (`Money.round`).
    function: String,
    /// A capability of its own, whatever its effects fit.
    #[serde(default)]
    new: bool,
}

/// Makes a function the sanctioned way: of the capability its effects
/// fit, or of a new capability of the folder's own.
#[allow(clippy::too_many_lines)]
fn capability_define(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DefineArgs {
        workspace,
        capabilities,
        name,
        title,
        does,
        file,
        function,
        new,
    } = parse(args)?;
    let name = name.trim().to_string();
    let id = match capabilities {
        Some(id) => id,
        None => match of_workspace(engine, workspace) {
            Some((id, _)) => id,
            None => {
                return Err(CommandError::new(
                    "not_done",
                    "no census over capabilities of the folder is done: point first \
                     (flow.capability_point), or start one (flow.capabilities_start)",
                ));
            }
        },
    };
    let (of, found) = done(engine, id)?;
    if of != workspace {
        return Err(CommandError::new(
            "bad_arguments",
            format!("census {id} is of another folder"),
        ));
    }
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let path_in = from_root(&root, &file);
    let place = format!("{path_in}::{}", function.trim());
    let print = found
        .index
        .named(&found.taken.files, &found.taken.all, &place)
        .ok_or_else(|| {
            CommandError::new(
                "no_such_function",
                format!("{place} is not one function of the folder's own code"),
            )
        })?;
    let path = root.join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let project = Project::parse(&before)
        .map_err(|why| CommandError::new("bad_rules", format!("{PROJECT}: {why}")))?;
    // The heaviest capability that is no quiet one that its effects
    // fit, the sure ones first.
    let fit = (!new)
        .then(|| {
            fits(&found, print)
                .into_iter()
                .find(|fit| fit["quiet"] == json!(false))
                .and_then(|fit| fit["name"].as_str().map(str::to_string))
        })
        .flatten();
    let (did, capability, edits) = if let Some(fit) = fit {
        let had = found
            .capabilities
            .get(&fit)
            .map(|capability| capability.sanctioned.clone())
            .unwrap_or_default();
        let mut places = had;
        if !places.contains(&place) {
            places.push(place.clone());
        }
        (
            "sanctioned",
            fit.clone(),
            vec![Edit::Sanction {
                capability: fit,
                places,
            }],
        )
    } else {
        let had = project
            .capabilities()
            .iter()
            .find(|entry| entry.name == name)
            .cloned();
        let mut entry = had.clone().unwrap_or_else(|| CapabilityEntry {
            name: name.clone(),
            ..CapabilityEntry::default()
        });
        if title.is_some() {
            entry.title = title;
        }
        if does.is_some() {
            entry.does = does;
        }
        for list in [&mut entry.functions, &mut entry.sanctioned] {
            if !list.contains(&place) {
                list.push(place.clone());
            }
        }
        entry
            .dismissed
            .retain(|dismissed| dismissed.trim() != place);
        entry.fingerprint = Some(print.id.clone());
        (
            if had.is_some() { "pointed" } else { "defined" },
            name.clone(),
            vec![Edit::Capability {
                capability: entry,
                was: None,
            }],
        )
    };
    let after = drift_flow::edit(&before, &edits)
        .map_err(|why| CommandError::new("bad_choice", format!("{PROJECT}: {why}")))?;
    let written = after != before;
    if written {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)
                .map_err(|why| CommandError::new("not_written", format!("{PROJECT}: {why}")))?;
        }
        fs::write(&path, &after)
            .map_err(|why| CommandError::new("not_written", format!("{PROJECT}: {why}")))?;
    }
    Ok(json!({
        "did": did,
        "capability": capability,
        "place": place,
        "fingerprint": print.id,
        "edits": edits,
        "path": path,
        "written": written,
        "waits_for_seal": root.join(".drift/owners").is_file(),
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.capability_define",
        title: "Make This the Sanctioned Way",
        run: capability_define,
    },
    CommandSpec {
        name: "flow.capability_lookalikes",
        title: "Functions Shaped Like This One",
        run: capability_lookalikes,
    },
    CommandSpec {
        name: "flow.capability_point",
        title: "What This Function Looks Like",
        run: capability_point,
    },
];
