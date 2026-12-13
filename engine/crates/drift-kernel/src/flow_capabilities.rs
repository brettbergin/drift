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
//! - `flow.capabilities_review` pages through the packages the census
//!   found waiting for a person: their calls reach what a capability
//!   is by what drift read, and nobody confirmed it, so they do not
//!   block (`drift_flow::unconfirmed_packages`). The poll says the
//!   first five.
//! - `flow.capabilities_record` records packages in the lock as a
//!   person's, each declared to reach nothing: for a package the
//!   folder's manifests list that is installed nowhere drift looks.
//! - `flow.capabilities_confirm` and `flow.capabilities_unconfirm`
//!   write a person's confirmation of a package's effects into
//!   `.drift/effects.lock`, or take it back: from then on, calls of it
//!   that reach those effects block, or are only said.
//! - `flow.capabilities_wait` is for tests.
//!
//! The census blocks nothing. A confirmation is a person's word, and
//! what it confirms blocks from then on. The family census
//! (`flow.census_*`) is as it was.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use drift_flow::accepted::{ACCEPTED, Accepted, AcceptedFile, append, now};
use drift_flow::{
    Bounds, Capabilities, CapabilityCensus, CapabilityEntry, CapabilityLookalikes, CapabilityWay,
    CapabilityWays, Edit, Holding, LOCK, Lasting, LookalikeIndex, Origin, Project, Requirement,
    RequirementEntry, ToConfirm, Unclaimed, capability_census_of, capability_lookalikes,
    check_capabilities, unclaimed_packages, unconfirmed_packages,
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
/// How many look-alikes a capability is answered with in the census.
const CENSUS_LOOKALIKES: usize = 5;
/// How many unclaimed packages the census is answered with, and how
/// many a page of them has: if not asked, and at most.
const CENSUS_UNCLAIMED: usize = 5;
const USUAL_UNCLAIMED: usize = 20;
const MOST_UNCLAIMED: usize = 200;
/// How many packages waiting for a confirmation the census is answered
/// with, and how many a page of them has: if not asked, and at most.
const CENSUS_UNCONFIRMED: usize = 5;
const USUAL_UNCONFIRMED: usize = 20;
const MOST_UNCONFIRMED: usize = 200;

/// What a census came to: the capabilities with their ways, and the
/// summaries and files they were worked out from; the fingerprints of
/// the folder's functions, and the look-alikes of each capability a
/// person pointed at or chose a way of (`crate::flow_lookalikes`).
pub(crate) struct Found {
    pub(crate) census: CapabilityCensus,
    pub(crate) taken: Arc<Taken>,
    /// The capabilities as the folder had them.
    pub(crate) capabilities: Capabilities,
    pub(crate) index: LookalikeIndex,
    pub(crate) lookalikes: BTreeMap<String, CapabilityLookalikes>,
    /// The packages it suggests claiming (`drift_flow::unclaimed_packages`).
    pub(crate) unclaimed: Vec<Unclaimed>,
    /// The packages whose calls wait for a person to confirm what drift
    /// read of them (`drift_flow::unconfirmed_packages`).
    pub(crate) unconfirmed: Vec<ToConfirm>,
}

/// A census over capabilities under way or over, and the folder it is
/// of.
pub(crate) struct Counted {
    pub(crate) workspace: u64,
    shared: Arc<Shared>,
    /// How the read of the folder's packages is getting on.
    reading: Arc<Mutex<Reading>>,
    pub(crate) found: Arc<Mutex<Option<Arc<Found>>>>,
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
pub(crate) fn capabilities_for(root: &Path, packs: &Packs) -> (Capabilities, Vec<String>) {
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
    // Every function's fingerprint, once: what pointing and the
    // look-alikes are asked of.
    let index = LookalikeIndex::build(&taken.files, &taken.all, &taken.left);
    let lookalikes = capability_lookalikes(&index, &taken.files, &taken.all, &capabilities);
    let unclaimed = unclaimed_packages(&taken.files, &taken.packages, &capabilities);
    let unconfirmed = unconfirmed_packages(&taken.files, &taken.packages, &capabilities);
    *found.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(Found {
        census,
        taken,
        capabilities,
        index,
        lookalikes,
        unclaimed,
        unconfirmed,
    }));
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

/// Sets a census of `workspace` going, as `flow.capabilities_start`
/// with nothing more said, and says its number.
pub(crate) fn start(engine: &mut Engine, workspace: u64) -> Result<u64, CommandError> {
    let answer = capabilities_start(engine, json!({"workspace": workspace}))?;
    Ok(answer["capabilities"].as_u64().unwrap_or_default())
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
    // The functions shaped like one pointed at or chosen: suggestions,
    // counted in nothing above.
    // Said only where there are some, so that a capability without
    // reads as it did before there were any.
    let lookalikes = found.lookalikes.get(&ways.name);
    let all = lookalikes.map_or(&[][..], |found| found.lookalikes.as_slice());
    if !all.is_empty() {
        answer["lookalikes"] = json!(all.iter().take(CENSUS_LOOKALIKES).collect::<Vec<_>>());
        answer["lookalikes_more"] = json!(all.len().saturating_sub(CENSUS_LOOKALIKES));
    }
    // Whether the function pointed at has changed shape since.
    if let Some(capability) = found.capabilities.get(&ways.name)
        && let Some(stored) = &capability.fingerprint
    {
        let now = capability
            .sanctioned
            .iter()
            .chain(&capability.functions)
            .find_map(|place| {
                found
                    .index
                    .named(&found.taken.files, &found.taken.all, place)
            })
            .map(|print| print.id.clone());
        answer["fingerprint"] = json!({
            "stored": stored,
            "now": now,
            "changed": now.as_ref().is_some_and(|now| now != stored),
        });
    }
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
    // The packages to claim: suggestions, counted in nothing above.
    // Said only where there are some, so that a census without reads
    // as it did before there were any.
    if capability.is_none() && !found.unclaimed.is_empty() {
        answer["unclaimed"] = json!(
            found
                .unclaimed
                .iter()
                .take(CENSUS_UNCLAIMED)
                .map(unclaimed_json)
                .collect::<Vec<_>>()
        );
        answer["unclaimed_more"] = json!(found.unclaimed.len().saturating_sub(CENSUS_UNCLAIMED));
    }
    // The packages waiting for a person: said, and blocking nothing
    // until one confirms them. Said only where there are some.
    if capability.is_none() && !found.unconfirmed.is_empty() {
        answer["unconfirmed"] = json!(
            found
                .unconfirmed
                .iter()
                .take(CENSUS_UNCONFIRMED)
                .collect::<Vec<_>>()
        );
        answer["unconfirmed_more"] =
            json!(found.unconfirmed.len().saturating_sub(CENSUS_UNCONFIRMED));
    }
    Ok(answer)
}

/// An unclaimed package as it is answered: a suggestion.
fn unclaimed_json(one: &Unclaimed) -> Value {
    let mut answer = json!(one);
    answer["suggested"] = json!(true);
    answer
}

/// The census it was asked of, done.
fn done_census(engine: &Engine, id: u64) -> Result<(u64, Arc<Found>), CommandError> {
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnclaimedArgs {
    capabilities: u64,
    offset: Option<usize>,
    limit: Option<usize>,
}

/// A page of the packages a census suggests claiming.
fn capabilities_unclaimed(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let UnclaimedArgs {
        capabilities,
        offset,
        limit,
    } = parse(args)?;
    let (_, found) = done_census(engine, capabilities)?;
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(USUAL_UNCLAIMED).min(MOST_UNCLAIMED);
    let page: Vec<Value> = found
        .unclaimed
        .iter()
        .skip(offset)
        .take(limit)
        .map(unclaimed_json)
        .collect();
    let more = found
        .unclaimed
        .len()
        .saturating_sub(offset.saturating_add(page.len()));
    Ok(json!({"offset": offset, "unclaimed": page, "more": more}))
}

/// A page of the packages a census says wait for a person to confirm
/// what drift read of them.
fn capabilities_review(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let UnclaimedArgs {
        capabilities,
        offset,
        limit,
    } = parse(args)?;
    let (_, found) = done_census(engine, capabilities)?;
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(USUAL_UNCONFIRMED).min(MOST_UNCONFIRMED);
    let page: Vec<&ToConfirm> = found.unconfirmed.iter().skip(offset).take(limit).collect();
    let more = found
        .unconfirmed
        .len()
        .saturating_sub(offset.saturating_add(page.len()));
    Ok(json!({"offset": offset, "unconfirmed": page, "more": more}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmArgs {
    workspace: u64,
    /// The package, by the name it is imported by.
    package: String,
    /// The effects, by their exact names. None: for a confirmation,
    /// every effect the lock records its names reach certainly; for
    /// taking one back, every one confirmed.
    #[serde(default)]
    effects: Vec<String>,
    /// The language, where two have a package of that name.
    #[serde(default)]
    language: Option<String>,
}

fn bad_confirmation(why: impl Into<String>) -> CommandError {
    CommandError::new("bad_confirmation", why)
}

/// Confirms what drift read of a package, or takes a confirmation
/// back, in `.drift/effects.lock`: the lock as it was, changed only in
/// the package's `confirmed`.
fn confirmation(engine: &mut Engine, args: Value, confirm: bool) -> Result<Value, CommandError> {
    let ConfirmArgs {
        workspace,
        package,
        effects,
        language,
    } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let path = root.join(LOCK);
    let before = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {
            return Err(bad_confirmation(format!(
                "there is no {LOCK}: drift capabilities sync records the packages the folder \
                 calls, and then what drift read of one can be confirmed"
            )));
        }
        Err(why) => return Err(not_written(format!("{LOCK}: {why}"))),
    };
    let (was, problems) = drift_flow::Lock::parse(&before);
    if let Some(why) = problems.first() {
        return Err(not_written(format!(
            "{LOCK} cannot be read as it is, and is left alone: {}",
            why.trim()
        )));
    }
    let mut lock = was.clone();
    let changed = if confirm {
        lock.confirm(language.as_deref(), &package, &effects)
    } else {
        lock.unconfirm(language.as_deref(), &package, &effects)
    }
    .map_err(bad_confirmation)?;
    let after = lock.written();
    // Written only where it changes: a lock of layout 1 is written
    // as layout 2 then, with what it counted as confirmed said.
    let written = !changed.is_empty() && after != before;
    if written {
        fs::write(&path, &after).map_err(|why| not_written(format!("{LOCK}: {why}")))?;
    }
    let entry = lock
        .packages
        .iter()
        .find(|locked| {
            locked.name == package.trim()
                && language
                    .as_deref()
                    .is_none_or(|language| locked.language == language)
        })
        .ok_or_else(|| bad_confirmation(format!("{package} is not in {LOCK}")))?;
    let changes = lock.changes(&was);
    let mut answer = json!({
        "package": entry.name,
        "language": entry.language,
        "confirmed": entry.confirmed,
        "path": LOCK,
        "written": written,
        "lines": changes.lines,
        "waits_for_seal": written && root.join(OWNERS).is_file(),
    });
    answer[if confirm { "added" } else { "removed" }] = json!(changed);
    Ok(answer)
}

/// Confirms effects of a package in the lock: a person vouches that
/// it does them, and calls of it that reach them block from then on.
fn capabilities_confirm(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    confirmation(engine, args, true)
}

/// Takes back a confirmation: calls of the package that reach those
/// effects are said, and do not block.
fn capabilities_unconfirm(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    confirmation(engine, args, false)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordArgs {
    workspace: u64,
    /// The packages, by the names the folder's manifests list them by.
    packages: Vec<String>,
    /// Their language. None: the language of the manifest that lists
    /// each.
    #[serde(default)]
    language: Option<String>,
    /// That each reaches nothing: how a person records a package drift
    /// cannot read (the only way this records one).
    #[serde(default)]
    none: bool,
}

fn bad_record(why: impl Into<String>) -> CommandError {
    CommandError::new("bad_record", why)
}

/// Records packages in `.drift/effects.lock` as a person's: each
/// declared to reach nothing (`drift capabilities record NAME --none`),
/// for a package the folder's manifests list that drift cannot read
/// because it is installed nowhere drift looks. All are recorded, or
/// none is.
fn capabilities_record(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let RecordArgs {
        workspace,
        packages,
        language,
        none,
    } = parse(args)?;
    if !none {
        return Err(bad_record(
            "a package is recorded here as reaching nothing (none: true, --none): what one              that is installed reaches is read and recorded by drift capabilities sync",
        ));
    }
    if packages.iter().all(|name| name.trim().is_empty()) {
        return Err(bad_record("name a package to record"));
    }
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let path = root.join(LOCK);
    let before = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
        Err(why) => return Err(not_written(format!("{LOCK}: {why}"))),
    };
    let was = match &before {
        Some(text) => {
            let (lock, problems) = drift_flow::Lock::parse(text);
            if let Some(why) = problems.first() {
                return Err(not_written(format!(
                    "{LOCK} cannot be read as it is, and is left alone: {}",
                    why.trim()
                )));
            }
            lock
        }
        None => drift_flow::Lock::default(),
    };
    let left = crate::flow::left_wanted(&root);
    // What the manifests name beside what they list says a package's
    // language too: one a commit added to a development file is
    // recorded as any other.
    let drift_flow::Named { listed, also } = drift_flow::Named::on_disk(&root, &left);
    let mut lock = was.clone();
    let mut recorded: Vec<Value> = Vec::new();
    for name in packages
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
    {
        let language = match &language {
            Some(language) => language.trim().to_string(),
            None => {
                let mut of: Vec<&str> = listed
                    .iter()
                    .chain(&also)
                    .filter(|one| one.named(name))
                    .map(|one| one.language.as_str())
                    .collect();
                of.sort_unstable();
                of.dedup();
                // Listed in several languages, the one whose lock
                // entry lacks is meant (a gem recorded, and a package
                // of the same name that is not).
                let lacking: Vec<&str> = of
                    .iter()
                    .copied()
                    .filter(|language| !lock.records(language, name))
                    .collect();
                if of.len() > 1 && lacking.len() == 1 {
                    of.clone_from(&lacking);
                }
                match of.as_slice() {
                    [one] => (*one).to_string(),
                    [] => {
                        return Err(bad_record(format!(
                            "no manifest of the folder lists {name}: say its language \
                             (--language javascript, python, go, rust or ruby)"
                        )));
                    }
                    many if lacking.is_empty() => {
                        return Err(bad_record(format!(
                            "the lock records {name} already, as a package of {}",
                            many.join(" and ")
                        )));
                    }
                    many => {
                        return Err(bad_record(format!(
                            "{name} is listed as a package of {}: say which (--language)",
                            many.join(" and ")
                        )));
                    }
                }
            }
        };
        lock.record_none(&language, name).map_err(bad_record)?;
        recorded.push(json!({"language": language, "name": name}));
    }
    let after = lock.written();
    let written = before.as_deref() != Some(after.as_str());
    if written {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|why| not_written(format!("{LOCK}: {why}")))?;
        }
        fs::write(&path, &after).map_err(|why| not_written(format!("{LOCK}: {why}")))?;
    }
    let changes = lock.changes(&was);
    Ok(json!({
        "recorded": recorded,
        "path": LOCK,
        "written": written,
        "lines": changes.lines,
        "not_recorded": drift_flow::unrecorded_dependencies(&listed, Some(&lock)),
        "waits_for_seal": written && root.join(OWNERS).is_file(),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimArgs {
    /// The census the package was suggested by.
    capabilities: u64,
    /// The package, by the name it is imported by.
    package: String,
    /// The capability, by its name.
    capability: String,
}

/// Claims a package for a capability: puts it among the capability's
/// `packages` in `.drift/flow.toml`, with what its calls are claimed
/// by (`claims`) where the census read that they reach a socket and
/// the capability's own claims do not cover it.
fn capabilities_claim(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ClaimArgs {
        capabilities,
        package,
        capability,
    } = parse(args)?;
    let (package, name) = (package.trim().to_string(), capability.trim().to_string());
    let (workspace, found) = done_census(engine, capabilities)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let path = root.join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let project = Project::parse(&before)
        .map_err(|why| CommandError::new("bad_rules", format!("{PROJECT}: {why}")))?;
    let packs = engine.languages.borrow().packs().clone();
    let (shipped, _) = Capabilities::load(&packs);
    let (now, _) = shipped.over(&project);
    let Some(claimed) = now.get(&name) else {
        return Err(CommandError::new(
            "no_such_capability",
            format!(
                "there is no capability called \"{name}\": the capabilities are {}",
                now.all()
                    .iter()
                    .map(|capability| capability.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    };
    if claimed.effects.is_empty() {
        return Err(CommandError::new(
            "bad_choice",
            format!(
                "the capability \"{name}\" is told by no effect: a package cannot be claimed for \
                 it"
            ),
        ));
    }
    // What its calls are to be claimed by: a socket's, where it
    // reaches one; otherwise what stands for the capability's own
    // effect where no door is reached.
    let suggested = found.unclaimed.iter().find(|one| one.package == package);
    let needed: Vec<String> = match suggested {
        Some(one) if one.reaches == drift_flow::Reaches::Socket => {
            let mut roots: Vec<String> = Vec::new();
            for effect in &one.effects {
                let root = effect.split('.').next().unwrap_or(effect).to_string();
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
            roots
        }
        _ => claimed
            .effects
            .first()
            .map(|effect| vec![effect.split('.').next().unwrap_or(effect).to_string()])
            .unwrap_or_default(),
    };
    let have = claimed.claimed();
    let covered = needed.iter().all(|one| have.contains(one));
    let claims: Vec<String> = if covered && claimed.claims.is_empty() {
        Vec::new()
    } else {
        let mut all = if claimed.claims.is_empty() {
            have
        } else {
            claimed.claims.clone()
        };
        for one in needed {
            if !all.contains(&one) {
                all.push(one);
            }
        }
        all
    };
    let edits = vec![Edit::Claim {
        capability: name.clone(),
        package: package.clone(),
        claims: claims.clone(),
    }];
    let after =
        drift_flow::edit(&before, &edits).map_err(|why| bad_choice(format!("{PROJECT}: {why}")))?;
    let written = after != before;
    if written {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|why| not_written(format!("{PROJECT}: {why}")))?;
        }
        fs::write(&path, &after).map_err(|why| not_written(format!("{PROJECT}: {why}")))?;
    }
    Ok(json!({
        "capability": name,
        "package": package,
        "claims": claims,
        "edits": edits,
        "path": path,
        "written": written,
        "waits_for_seal": root.join(OWNERS).is_file(),
    }))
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

// ---- choosing the one way ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChooseArgs {
    #[serde(default)]
    freeze: Vec<String>,
    /// The census the choice is made from.
    capabilities: u64,
    /// The capability, by its name.
    capability: String,
    /// The ways chosen: `file::function`, or files by a glob.
    sanctioned: Vec<String>,
    /// The packages that do it, said to be its own (`packages`).
    #[serde(default)]
    packages: Vec<String>,
    /// Whether a call of a package the lock does not name breaks it.
    #[serde(default)]
    no_unrecorded: Option<bool>,
    /// Whether the places chosen are sealed: held as they are once
    /// their fingerprints are taken (`drift_flow::sealed_ways`).
    #[serde(default)]
    sealed: Option<bool>,
    /// For `flow.capabilities_promote`: whether what breaks it today is
    /// accepted, as debt. True unless said.
    #[serde(default)]
    accept: Option<bool>,
    /// Who accepts it, for the entries.
    #[serde(default)]
    by: Option<String>,
}

/// The most places one capability is chosen with.
const MOST_PLACES: usize = 100;

/// A break a choice would make, as it is answered.
struct Would {
    broken: drift_flow::Broken,
    /// Whether it would block: it holds, or will once the lock records
    /// the name called of a package whose effect a person confirmed
    /// before. What drift read and records alone is not confirmed,
    /// and does not block.
    blocks: bool,
}

/// What a choice would write and break.
struct Proposal {
    root: PathBuf,
    before: String,
    after: String,
    breaks: Vec<Would>,
    /// The lock as it would be written, where package sites are
    /// involved that the lock does not record.
    lock: Option<drift_flow::Lock>,
    lock_before: Option<String>,
    answer: Value,
}

/// `s` with its first letter a capital.
fn capital(said: &str) -> String {
    let mut letters = said.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + letters.as_str()
    })
}

/// What a requirement over a capability says where it is broken: what
/// to call, or where it is done.
fn message_for(does: &str, places: &[String]) -> String {
    let functions: Vec<String> = places
        .iter()
        .filter_map(|place| {
            let (file, function) = place.split_once("::")?;
            Some(match file.trim().strip_suffix(".py") {
                Some(module) => {
                    let module = module.strip_suffix("/__init__").unwrap_or(module);
                    format!("{}.{}", module.replace('/', "."), function.trim())
                }
                None => format!("{} ({})", function.trim(), file.trim()),
            })
        })
        .collect();
    if functions.len() == places.len() {
        format!("{} with {}", capital(does), functions.join(" or "))
    } else {
        format!("{} only in {}", capital(does), places.join(", "))
    }
}

/// `more` added to `list`, each once, in the order said.
fn joined(list: &[String], more: &[String]) -> Vec<String> {
    let mut all: Vec<String> = list.to_vec();
    for one in more {
        if !all.contains(one) {
            all.push(one.clone());
        }
    }
    all
}

fn bad_choice(why: impl Into<String>) -> CommandError {
    CommandError::new("bad_choice", why)
}

fn break_json(would: &Would) -> Value {
    let broken = &would.broken;
    let place = broken.place();
    let mut answer = json!({
        "fingerprint": broken.fingerprint,
        "requirement": broken.requirement,
        "file": place.file,
        "function": place.function,
        "at": place.at,
        "text": place.text,
        "said": broken.said(),
        "where": format!("{}:{}", place.file, place.at.line + 1),
    });
    if let drift_flow::Breaks::Capability(carrying) = &broken.breaks {
        answer["callee"] = json!(carrying.callee);
        answer["door"] = json!(carrying.door);
        answer["why"] = json!(carrying.why);
        answer["holds"] = json!(carrying.holds);
        answer["origin"] = json!(carrying.origin);
    }
    answer
}

/// Whether a call that does not hold now would once `lock` is
/// written: a person confirmed, before, what it reaches of its package
/// (the lock keeps a confirmation across a rewrite), and the lock now
/// records the name called. What drift reads and records alone never
/// blocks (docs/capabilities.md, "Confirmed").
fn confirmed_once_recorded(lock: &drift_flow::Lock, carrying: &drift_flow::Carrying) -> bool {
    let Some(unconfirmed) = &carrying.unconfirmed else {
        return false;
    };
    lock.packages
        .iter()
        .filter(|locked| locked.name == unconfirmed.package)
        .any(|locked| {
            if unconfirmed.effects.is_empty() {
                !unconfirmed.recorded
            } else {
                unconfirmed
                    .effects
                    .iter()
                    .any(|effect| locked.confirms(effect))
            }
        })
}

/// What choosing `args.sanctioned` as the one way of a capability
/// would write and break. Nothing is written.
#[allow(clippy::too_many_lines)]
fn propose_of(engine: &Engine, args: &ChooseArgs) -> Result<Proposal, CommandError> {
    let name = args.capability.trim();
    let places: Vec<String> = args
        .sanctioned
        .iter()
        .map(|place| place.trim().to_string())
        .filter(|place| !place.is_empty())
        .collect();
    if places.is_empty() {
        return Err(bad_choice(format!("no place was chosen for {name}")));
    }
    if places.len() > MOST_PLACES {
        return Err(CommandError::new(
            "bad_arguments",
            format!("sanctioned: at most {MOST_PLACES}"),
        ));
    }
    let id = args.capabilities;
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
    let root = engine.workspace(counted.workspace)?.root().to_path_buf();
    let path = root.join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let project = Project::parse(&before)
        .map_err(|why| CommandError::new("bad_rules", format!("{PROJECT}: {why}")))?;
    let packs = engine.languages.borrow().packs().clone();
    let (shipped, _) = Capabilities::load(&packs);
    let (now, _) = shipped.over(&project);
    let Some(capability) = now.get(name) else {
        return Err(CommandError::new(
            "no_such_capability",
            format!(
                "there is no capability called \"{name}\": the capabilities are {}",
                now.all()
                    .iter()
                    .map(|capability| capability.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    };
    // The folder's entry, with the places and packages added to it.
    let mut entry = project
        .capabilities()
        .iter()
        .find(|entry| entry.name == name)
        .cloned()
        .unwrap_or_else(|| CapabilityEntry {
            name: name.to_string(),
            ..CapabilityEntry::default()
        });
    entry.sanctioned = joined(&entry.sanctioned, &places);
    let packages: Vec<String> = args
        .packages
        .iter()
        .map(|package| package.trim().to_string())
        .filter(|package| !package.is_empty())
        .collect();
    entry.packages = joined(&entry.packages, &packages);
    // One requirement a capability: a second choice adds its places.
    let had = project
        .requirements()
        .iter()
        .find(|requirement| requirement.capability.as_deref() == Some(name));
    if had.is_some_and(|rule| rule.scope.is_some()) {
        return Err(CommandError::new(
            "bad_rules",
            format!(
                "the standard for {name} has a scope. Edit the intended requirement in {PROJECT} and review its inherited rules"
            ),
        ));
    }
    let only_in = joined(
        had.map(|requirement| requirement.only_in.as_slice())
            .unwrap_or_default(),
        &entry.sanctioned,
    );
    // Use the very census the user reviews. Never refresh caller
    // allowances on a second choice, even if a new caller has appeared.
    let mut frozen = had.map(|rule| rule.frozen.clone()).unwrap_or_default();
    let mut legacy = Vec::new();
    let mut requested: std::collections::BTreeSet<_> =
        args.freeze.iter().map(String::as_str).collect();
    let helpers: std::collections::BTreeSet<_> = found
        .census
        .capabilities
        .iter()
        .filter(|cap| cap.name == name)
        .flat_map(|cap| &cap.ways)
        .filter(|way| {
            way.function.is_some()
                && way.sure_sites > 0
                && !way.sanctioned
                && !only_in.contains(&way.place)
                && !only_in.contains(&way.file)
        })
        .map(|way| way.place.as_str())
        .collect();
    for helper in helpers {
        let selected = requested.remove(helper);
        if frozen.iter().any(|f| f.helper == helper) {
            continue;
        }
        let Some(calls) = drift_flow::legacy::callers(&found.taken.files, &found.taken.all, helper)
        else {
            if selected {
                return Err(bad_choice(format!("no unique definition for {helper}")));
            }
            continue;
        };
        let mut callers = Vec::new();
        let mut ambiguous = Vec::new();
        let mut ids = Vec::new();
        for caller in calls {
            let file = &found.taken.files[caller.file];
            let call = &file.facts.calls[caller.call];
            let location = format!("{}:{}", file.path, call.at.line + 1);
            if caller.sure {
                callers.push(location);
                ids.push(caller.id);
            } else {
                ambiguous.push(location);
            }
        }
        legacy.push(
            json!({"helper":helper,"callers":callers,"ambiguous":ambiguous,"selected":selected}),
        );
        if selected {
            if found.taken.all.truncated {
                return Err(bad_choice(
                    "cannot freeze callers from an incomplete census",
                ));
            }
            frozen.push(drift_flow::legacy::Frozen {
                helper: helper.to_string(),
                callers: ids,
            });
        }
    }
    if let Some(unknown) = requested.first() {
        return Err(bad_choice(format!(
            "{unknown} is not a legacy helper of {name}"
        )));
    }
    let requirement = RequirementEntry {
        frozen: (!frozen.is_empty()).then_some(frozen),
        name: had.map_or_else(
            || format!("one way to {}", capability.does),
            |requirement| requirement.name.clone(),
        ),
        message: Some(message_for(&capability.does, &entry.sanctioned)),
        only_in: only_in.clone(),
        capability: Some(name.to_string()),
        no_unrecorded: args
            .no_unrecorded
            .or_else(|| had.map(|requirement| requirement.no_unrecorded))
            .filter(|on| *on),
        // Each place chosen is to be sealed, after those that are:
        // with no fingerprint yet, which a check takes
        // (`drift capabilities fingerprint`). Not asked for, the line
        // is left as the file has it.
        sealed: (args.sealed == Some(true)).then(|| {
            let mut sealed: Vec<String> = had
                .map(|requirement| requirement.sealed.clone())
                .unwrap_or_default();
            for place in &places {
                if !sealed
                    .iter()
                    .any(|had| drift_flow::sealed_entry(had).0 == place.as_str())
                {
                    sealed.push(place.clone());
                }
            }
            sealed
        }),
        ..RequirementEntry::default()
    };
    let edits = vec![
        Edit::Capability {
            capability: entry.clone(),
            was: None,
        },
        Edit::Require {
            requirement: requirement.clone(),
            was: had.map(|requirement| requirement.name.clone()),
        },
    ];
    let after =
        drift_flow::edit(&before, &edits).map_err(|why| bad_choice(format!("{PROJECT}: {why}")))?;
    let changed = Project::parse(&after)
        .map_err(|why| CommandError::new("bad_rules", format!("{PROJECT}: {why}")))?;
    let (capabilities, _) = shipped.over(&changed);
    let held = changed
        .requirements()
        .iter()
        .find(|one| one.name == requirement.name)
        .cloned()
        .ok_or_else(|| bad_choice("the requirement was not written"))?;
    let taken = &found.taken;
    let bounds = Bounds::default();
    // As a check holds it: a file a name alone leaves out that the
    // folder's own code reaches is the folder's (docs/flow.md, What
    // is left out, and what the gate still holds).
    // And so is a test it reaches: those are held with the folder's
    // own files, so that what this accepts is all a check holds.
    let with_tests: Vec<drift_flow::File>;
    let files: &[drift_flow::File] = if taken.tests_reached.is_empty() {
        &taken.files
    } else {
        with_tests = taken
            .files
            .iter()
            .chain(&taken.tests_reached)
            .cloned()
            .collect();
        &with_tests
    };
    let reach = drift_flow::left_reach(files, &taken.left, &taken.tests, &bounds);
    let left = taken.left.clone().judging(taken.tests.clone(), reach);
    let holding = Holding {
        capabilities: &capabilities,
        packages: &taken.packages,
        left: &left,
    };
    // Frozen calls have their own reviewed identities. A repeated
    // promotion cannot accept a new one as implementation debt.
    let held = Requirement {
        frozen: Vec::new(),
        ..held
    };
    let checked = check_capabilities(files, std::slice::from_ref(&held), &holding, &bounds, &[]);
    // Every call that carries it, wherever it is: what is inside the
    // places is what the choice lets be.
    let everywhere = Requirement {
        only_in: vec!["\u{0}".to_string()],
        no_unrecorded: false,
        ..held.clone()
    };
    let all = check_capabilities(
        files,
        std::slice::from_ref(&everywhere),
        &holding,
        &bounds,
        &[],
    );
    let outside = checked
        .broken
        .iter()
        .filter(|broken| matches!(&broken.breaks, drift_flow::Breaks::Capability(c) if c.unrecorded().is_none()))
        .count();
    let allowed = all.broken.len().saturating_sub(outside);
    // The places chosen now, alone: each choice is to let something be.
    let chosen = Requirement {
        only_in: places.clone(),
        no_unrecorded: false,
        ..held.clone()
    };
    let outside_chosen =
        check_capabilities(files, std::slice::from_ref(&chosen), &holding, &bounds, &[])
            .broken
            .len();
    if allowed == 0 || outside_chosen >= all.broken.len() {
        return Err(bad_choice(format!(
            "nothing that carries {name} is done in {}: every call of it would break the \
             requirement",
            places.join(" or ")
        )));
    }
    // The packages read now, which the lock is to record so that
    // their calls hold.
    let mut to_record: std::collections::BTreeMap<String, (Option<String>, Vec<String>)> =
        std::collections::BTreeMap::new();
    for broken in &all.broken {
        let drift_flow::Breaks::Capability(carrying) = &broken.breaks else {
            continue;
        };
        if carrying.origin != Origin::Read {
            continue;
        }
        let Some(package) = &carrying.package else {
            continue;
        };
        let (_, names) = to_record
            .entry(package.name.clone())
            .or_insert_with(|| (package.version.clone(), Vec::new()));
        if !names.contains(&carrying.door) {
            names.push(carrying.door.clone());
        }
    }
    let lock_path = root.join(LOCK);
    let lock_before = fs::read_to_string(&lock_path).ok();
    let lock = if to_record.is_empty() {
        None
    } else {
        let before = match &lock_before {
            Some(text) => {
                let (lock, problems) = drift_flow::Lock::parse(text);
                if let Some(why) = problems.first() {
                    return Err(CommandError::new(
                        "not_written",
                        format!(
                            "{LOCK} cannot be read as it is, and is left alone: {}",
                            why.trim()
                        ),
                    ));
                }
                Some(lock)
            }
            None => None,
        };
        Some(taken.packages.lock(before.as_ref()))
    };
    let lock_changes = lock.as_ref().map(|lock| {
        let before = lock_before
            .as_deref()
            .map(|text| drift_flow::Lock::parse(text).0)
            .unwrap_or_default();
        lock.changes(&before)
    });
    let breaks: Vec<Would> = checked
        .broken
        .into_iter()
        .map(|broken| {
            let blocks = match &broken.breaks {
                drift_flow::Breaks::Capability(carrying) => {
                    carrying.holds
                        || lock
                            .as_ref()
                            .is_some_and(|lock| confirmed_once_recorded(lock, carrying))
                }
                _ => !broken.uncertain,
            };
            Would { broken, blocks }
        })
        .collect();
    let mut files: std::collections::BTreeMap<&str, (usize, usize)> =
        std::collections::BTreeMap::new();
    for would in &breaks {
        let counts = files.entry(&would.broken.place().file).or_default();
        if would.blocks {
            counts.0 += 1;
        } else {
            counts.1 += 1;
        }
    }
    let mut by_file: Vec<(&str, (usize, usize))> = files.into_iter().collect();
    by_file.sort_by(|a, b| (b.1.0 + b.1.1).cmp(&(a.1.0 + a.1.1)).then(a.0.cmp(b.0)));
    let written = drift_flow::edit("", &edits).unwrap_or_default();
    let answer = json!({
        "capability": name,
        "title": capability.title,
        "entry": entry,
        "requirement": requirement,
        "legacy":legacy,
        "edits": edits,
        "written": written,
        "path": path,
        "allowed": allowed,
        "blocking": breaks.iter().filter(|would| would.blocks).map(break_json).collect::<Vec<_>>(),
        "not_sure": breaks.iter().filter(|would| !would.blocks).map(break_json).collect::<Vec<_>>(),
        "files": by_file.iter().map(|(file, (blocking, not_sure))| json!({
            "file": file, "blocking": blocking, "not_sure": not_sure,
        })).collect::<Vec<_>>(),
        "lock": to_record.iter().map(|(package, (version, names))| json!({
            "package": package, "version": version, "names": names,
        })).collect::<Vec<_>>(),
        "lock_changes": lock_changes.map(|changes| changes.lines).unwrap_or_default(),
        "already": had.map(|requirement| requirement.name.clone()),
        "problems": checked.problems,
    });
    Ok(Proposal {
        root,
        before,
        after,
        breaks,
        lock,
        lock_before,
        answer,
    })
}

/// What choosing the one way of a capability would write, and what
/// would break it today. Nothing is written.
fn capabilities_propose(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let args: ChooseArgs = parse(args)?;
    if args.accept.is_some() || args.by.is_some() {
        return Err(CommandError::new(
            "bad_arguments",
            "accept and by are for flow.capabilities_promote: a proposal writes nothing",
        ));
    }
    Ok(propose_of(engine, &args)?.answer)
}

/// Where a folder that seals its assertions lists whose keys count.
const OWNERS: &str = ".drift/owners";

fn not_written(why: String) -> CommandError {
    CommandError::new("not_written", why)
}

/// Chooses the one way of a capability: writes the capability and its
/// requirement into `.drift/flow.toml`, the lock where package sites
/// are involved that it does not record, and what breaks it today into
/// `.drift/accepted.toml`, as debt.
fn capabilities_promote(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let args: ChooseArgs = parse(args)?;
    let Proposal {
        root,
        before,
        after,
        breaks,
        lock,
        lock_before,
        mut answer,
    } = propose_of(engine, &args)?;
    // The rules.
    let path = root.join(PROJECT);
    let flow_written = after != before;
    if flow_written {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|why| not_written(format!("{PROJECT}: {why}")))?;
        }
        fs::write(&path, &after).map_err(|why| not_written(format!("{PROJECT}: {why}")))?;
    }
    // The lock, by the one writer of it.
    let mut lock_written = false;
    if let Some(lock) = &lock {
        let text = lock.written();
        if lock_before.as_deref() != Some(text.as_str()) {
            let path = root.join(LOCK);
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|why| not_written(format!("{LOCK}: {why}")))?;
            }
            fs::write(&path, &text).map_err(|why| not_written(format!("{LOCK}: {why}")))?;
            lock_written = true;
        }
    }
    // The debt, by the one writer of it.
    let mut accepted: Vec<Accepted> = Vec::new();
    if args.accept.unwrap_or(true) {
        let path = root.join(ACCEPTED);
        let had_text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(why) => return Err(not_written(format!("{ACCEPTED}: {why}"))),
        };
        let had = AcceptedFile::parse(&had_text)
            .map_err(|why| not_written(format!("{ACCEPTED}: {why}")))?;
        let at = now();
        let by = args
            .by
            .as_deref()
            .map(str::trim)
            .filter(|by| !by.is_empty())
            .unwrap_or("drift capabilities")
            .to_string();
        let why = format!("there when {} was given one way", args.capability.trim());
        for would in &breaks {
            let broken = &would.broken;
            if had.get(&broken.fingerprint).is_some()
                || accepted
                    .iter()
                    .any(|entry| entry.fingerprint == broken.fingerprint)
            {
                continue;
            }
            let place = broken.place();
            accepted.push(Accepted {
                fingerprint: broken.fingerprint.clone(),
                requirement: Some(broken.requirement.clone()),
                by: Some(by.clone()),
                at: Some(at.clone()),
                why: Some(why.clone()),
                place: Some(format!("{}:{}", place.file, place.at.line + 1)),
            });
        }
        let text = append(&had_text, &accepted)
            .map_err(|why| not_written(format!("{ACCEPTED}: {why}")))?;
        if text != had_text {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)
                    .map_err(|why| not_written(format!("{ACCEPTED}: {why}")))?;
            }
            fs::write(&path, &text).map_err(|why| not_written(format!("{ACCEPTED}: {why}")))?;
        }
    }
    answer["wrote"] = json!({
        "flow": flow_written,
        "lock": lock_written,
        "accepted": accepted.len(),
    });
    answer["accepted"] = json!(accepted);
    answer["waits_for_seal"] = json!(root.join(OWNERS).is_file());
    Ok(answer)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DemoteArgs {
    workspace: u64,
    capability: String,
}

/// Takes the requirement over a capability out of `.drift/flow.toml`,
/// and leaves the capability as the folder has it: its sanctioned ways
/// are still said in the census. What was accepted of it is said, as
/// no longer of any requirement.
fn capabilities_demote(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DemoteArgs {
        workspace,
        capability,
    } = parse(args)?;
    let name = capability.trim();
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let path = root.join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let project = Project::parse(&before)
        .map_err(|why| CommandError::new("bad_rules", format!("{PROJECT}: {why}")))?;
    let removed: Vec<String> = project
        .requirements()
        .iter()
        .filter(|requirement| requirement.capability.as_deref() == Some(name))
        .map(|requirement| requirement.name.clone())
        .collect();
    if removed.is_empty() {
        return Err(CommandError::new(
            "no_requirement",
            format!("no requirement here is about the capability \"{name}\""),
        ));
    }
    let edits: Vec<Edit> = removed
        .iter()
        .map(|name| Edit::Unrequire { name: name.clone() })
        .collect();
    let after = drift_flow::edit(&before, &edits)
        .map_err(|why| CommandError::new("bad_rules", format!("{PROJECT}: {why}")))?;
    fs::write(&path, &after).map_err(|why| not_written(format!("{PROJECT}: {why}")))?;
    let orphaned: Vec<Value> = fs::read_to_string(root.join(ACCEPTED))
        .ok()
        .and_then(|text| AcceptedFile::parse(&text).ok())
        .map(|accepted| {
            accepted
                .all()
                .filter(|entry| {
                    entry
                        .requirement
                        .as_ref()
                        .is_some_and(|requirement| removed.contains(requirement))
                })
                .map(|entry| json!({"fingerprint": entry.fingerprint, "where": entry.place}))
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "capability": name,
        "removed": removed,
        "edits": edits,
        "orphaned": orphaned,
        "path": path,
        "waits_for_seal": root.join(OWNERS).is_file(),
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.capabilities_cancel",
        title: "Stop Taking the Census Over Capabilities",
        run: capabilities_cancel,
    },
    CommandSpec {
        name: "flow.capabilities_claim",
        title: "Claim a Package for a Capability",
        run: capabilities_claim,
    },
    CommandSpec {
        name: "flow.capabilities_confirm",
        title: "Confirm What drift Read of a Package",
        run: capabilities_confirm,
    },
    CommandSpec {
        name: "flow.capabilities_demote",
        title: "Hold a Capability to One Way No More",
        run: capabilities_demote,
    },
    CommandSpec {
        name: "flow.capabilities_poll",
        title: "The Census Over Capabilities So Far",
        run: capabilities_poll,
    },
    CommandSpec {
        name: "flow.capabilities_promote",
        title: "Make a Way the One Way of a Capability",
        run: capabilities_promote,
    },
    CommandSpec {
        name: "flow.capabilities_propose",
        title: "What Choosing the One Way of a Capability Would Write",
        run: capabilities_propose,
    },
    CommandSpec {
        name: "flow.capabilities_record",
        title: "Record a Package as Reaching Nothing",
        run: capabilities_record,
    },
    CommandSpec {
        name: "flow.capabilities_review",
        title: "Packages Waiting for a Person to Confirm Them",
        run: capabilities_review,
    },
    CommandSpec {
        name: "flow.capabilities_start",
        title: "Take a Census of the Ways the Folder Does Each Capability",
        run: capabilities_start,
    },
    CommandSpec {
        name: "flow.capabilities_unclaimed",
        title: "Packages the Census Suggests Claiming",
        run: capabilities_unclaimed,
    },
    CommandSpec {
        name: "flow.capabilities_unconfirm",
        title: "Take Back a Confirmation of a Package",
        run: capabilities_unconfirm,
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
