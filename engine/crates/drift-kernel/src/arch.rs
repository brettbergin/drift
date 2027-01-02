//! The commands for architecture rules: what a folder requires of its
//! paths, held to them off to one side.
//!
//! - A folder's `.drift/flow.toml` marks what places are for
//!   (`[[mark]]`: a check of a login, an escape) and says what it
//!   requires (`[[require]]`): that every path from some sources to
//!   some sinks passes a mark, or that there is none.
//! - `arch.start` sets a check going and answers at once; `arch.poll`
//!   says how it is getting on and, once it is done, what breaks each
//!   requirement. A folder has one check at a time. Text open and not
//!   saved is read as it is, and a file that has not changed is not
//!   read through again: a check costs little more than the search.
//! - What breaks a requirement is marked where it is, at the path's
//!   sink, in every document open on that file and in any opened
//!   later, and is said as a problem (`lsp.diagnostics`,
//!   `lsp.problems`) with `drift` as who says it. The marks stay on
//!   their text as it is written in, and are taken back by the next
//!   check that does not find them. They are taken in when a check is
//!   first polled done.
//! - `arch.wait` is for tests.
//!
//! What is found is a path by calls, as every path is: a mark on the
//! way is passed whether or not it checks the data.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::thread;

use drift_flow::accepted::{ACCEPTED, AcceptedFile};
use drift_flow::{
    Bounds, Breaks, By, File, Holding, Path as FlowPath, Project, Readers, check,
    check_capabilities, shown,
};
use drift_lsp::read::{Diagnostic, Severity, Span};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::document::Document;
use crate::flow::{
    KeptFiles, Look, PROJECT, Shared, catalogs_for, look_wanted, read_folder_with, tests_wanted,
};
use crate::{CommandError, CommandSpec, Engine};

/// The layer of a buffer's tracked ranges that holds what breaks a
/// folder's requirements.
pub(crate) const LAYER_ARCH: u32 = 5;

/// Who says what is broken, as a problem.
const SAID_BY: &str = "drift";

/// A check under way or over, the folder it is of, and whether what it
/// found has been taken in.
pub(crate) struct Check {
    workspace: u64,
    look: Look,
    taken: bool,
    simulation: Option<(String, String)>,
}

/// What breaks a folder's requirements, by the whole path of each
/// file, as problems.
pub(crate) type Broken = BTreeMap<PathBuf, Vec<Diagnostic>>;

fn check_folder(
    root: &Path,
    files: &[String],
    packs: Packs,
    unsaved: &HashMap<String, String>,
    kept: &KeptFiles,
    lasting: Option<Arc<dyn drift_flow::Lasting>>,
    shared: &Shared,
) {
    let (requirements, unrecorded_blocks, imports, hold_suspected) =
        match fs::read_to_string(root.join(PROJECT)) {
            Err(_) => (Vec::new(), false, drift_flow::Imports::Allow, false),
            Ok(text) => match Project::parse(&text) {
                Ok(project) => (
                    project.requirements().to_vec(),
                    project.unrecorded_blocks(),
                    project.imports(),
                    project.holds().suspected == Some(true),
                ),
                Err(why) => {
                    shared.finish(|progress| progress.problems.push(format!("{PROJECT}: {why}")));
                    return;
                }
            },
        };
    // New packages, where the folder holds them: a lookup of its
    // manifests' text against its lock's, with nothing read.
    let mut new_packages: Vec<drift_flow::Broken> = Vec::new();
    let mut lock_problems: Vec<String> = Vec::new();
    if unrecorded_blocks {
        let left = crate::flow::left_wanted(root);
        let read = |path: &str| {
            unsaved
                .get(path)
                .cloned()
                .or_else(|| fs::read_to_string(root.join(path)).ok())
        };
        let listed = drift_flow::dependencies(files, &left, &read);
        let (lock, problems) = crate::flow_packages::lock_of(root);
        lock_problems = problems;
        new_packages = drift_flow::new_package_breaks(&listed, lock.as_ref());
    }
    // Where the folder holds its imports, its files are read though it
    // requires nothing else.
    if requirements.is_empty() && !imports.holds() {
        let summary: Vec<Value> = if unrecorded_blocks {
            vec![new_packages_summary(new_packages.len())]
        } else {
            Vec::new()
        };
        shared.finish(|progress| {
            progress.checked.broken = new_packages;
            progress.requirements = summary;
            progress.problems = lock_problems;
        });
        return;
    }
    let mut languages = Languages::new(packs);
    let (catalogs, mut problems) = catalogs_for(root, languages.packs());
    let every: Vec<&drift_flow::Catalog> = catalogs
        .packs()
        .into_iter()
        .filter_map(|pack| catalogs.get(pack))
        .collect();
    for requirement in &requirements {
        problems.extend(requirement.unknown(&every));
    }
    let mut readers = Readers::new(catalogs.clone());
    let tests = tests_wanted(root);
    // Where a capability is done, and the calls of a family retired
    // into one (`drift_flow::families`): by the folder's packages too,
    // read as a summary reads them (by the lock, or where installed),
    // and made sites of its files.
    let over_capabilities = requirements
        .iter()
        .any(|requirement| requirement.capability.is_some());
    let of_families = drift_flow::families::wanted(&requirements);
    // Under a requirement over a capability the tests are read too:
    // one the folder's own code reaches is held with it.
    let Some((all, left_tests)) = read_folder_with(
        root,
        files,
        tests,
        over_capabilities,
        &mut languages,
        &mut readers,
        unsaved,
        kept,
        shared,
    ) else {
        shared.finish(|progress| progress.cancelled = true);
        return;
    };
    let bounds = look_wanted(root).over(Bounds::default());
    // What is left out of a requirement over a capability: what the
    // folder's sealed rules list, and what a name alone leaves out
    // (a directory called `vendor`, a test) while nothing of the
    // folder's own code reaches it (`drift_flow::left_reach`). Of any
    // other requirement, only the tests.
    let mut left = crate::flow::left_wanted(root);
    let mut left_out: Vec<(String, &'static str)> = Vec::new();
    let mut read: Vec<File>;
    // How many of `read` are the folder's own whatever reaches them:
    // the rest are tests its own code reaches.
    let own: usize;
    if over_capabilities {
        let reach = drift_flow::left_reach(&all, &left, &left_tests, &bounds);
        left = left.judging(left_tests.clone(), reach);
        let (reached, rest): (Vec<File>, Vec<File>) = all
            .into_iter()
            .partition(|file| left_tests.contains(&file.path));
        read = rest;
        own = read.len();
        for file in &read {
            if let Some(by) = left.by(&file.path) {
                left_out.push((file.path.clone(), by.word()));
            }
        }
        for file in reached {
            if left.judged(&file.path).is_some() {
                read.push(file);
            } else {
                let by = if left.listed(&file.path) {
                    drift_flow::LeftBy::Ignore
                } else {
                    drift_flow::LeftBy::Tests
                };
                left_out.push((file.path, by.word()));
            }
        }
    } else {
        read = all;
        own = read.len();
        left_out.extend(
            left_tests
                .iter()
                .map(|path| (path.clone(), drift_flow::LeftBy::Tests.word())),
        );
    }
    // What no requirement was held in, and why: a file that could
    // not be read, or is of a language drift has no table for
    // (`drift_flow::not_read`).
    left_out.extend(not_read_of(
        root,
        files,
        &read,
        &left_out,
        (&languages, &readers),
        &left,
        &requirements,
        unsaved,
    ));
    left_out.sort();
    let judged: Vec<(String, String)> = left
        .all_judged()
        .map(|(path, by)| (path.to_string(), by.to_string()))
        .collect();
    let mut checked: drift_flow::Checked;
    if !over_capabilities && !of_families {
        checked = check(&read[..own], &requirements, &bounds, &[]);
    } else {
        let reading = std::sync::Mutex::new(crate::flow_packages::Reading::default());
        let mut packages = crate::flow_packages::packages_of_with(
            root,
            &read,
            &mut languages,
            lasting,
            &left,
            shared,
            &reading,
        );
        if shared.cancelled.load(Ordering::Relaxed) {
            shared.finish(|progress| progress.cancelled = true);
            return;
        }
        let (capabilities, wrong) =
            crate::flow_capabilities::capabilities_for(root, languages.packs());
        problems.extend(wrong);
        // A package the folder claims that reaches no door is the
        // capability where it says so.
        packages.claim(&read, &capabilities);
        packages.apply(&mut read);
        problems.append(&mut packages.problems);
        if of_families {
            drift_flow::families::apply(&mut read, &capabilities);
        }
        checked = check(&read[..own], &requirements, &bounds, &[]);
        let held = check_capabilities(
            &read,
            &requirements,
            &Holding {
                capabilities: &capabilities,
                packages: &packages,
                left: &left,
            },
            &bounds,
            &[],
        );
        // What may carry a capability though no table says it does (a
        // socket, a program that is run): said, as not sure.
        let may = drift_flow::may_carry(
            &read,
            &requirements,
            &Holding {
                capabilities: &capabilities,
                packages: &packages,
                left: &left,
            },
        );
        // In the order the requirements are written.
        let mut broken = std::mem::take(&mut checked.broken);
        broken.extend(held.broken);
        // And the places a requirement seals that are not as an owner
        // sealed them (docs/capabilities.md, "Sealing the way itself").
        broken.extend(drift_flow::sealed_ways(&read, &requirements));
        broken.extend(may);
        let order = |name: &str| {
            requirements
                .iter()
                .position(|requirement| requirement.name == name)
                .unwrap_or(usize::MAX)
        };
        broken.sort_by_key(|one| order(&one.requirement));
        checked.broken = broken;
        checked.problems.extend(held.problems);
    }
    // The packages imported where they may not be, where the folder
    // holds its imports (`drift_flow::imports`): a lookup of each
    // file's imports in the lock and the requirements' places, with no
    // package read. One a requirement's places hold breaks that
    // requirement, and is counted with it.
    let mut import_breaks: Vec<drift_flow::Broken> = Vec::new();
    if imports.holds() {
        let (lock, wrong) = crate::flow_packages::lock_of(root);
        for problem in wrong {
            if !lock_problems.contains(&problem) && !problems.contains(&problem) {
                problems.push(problem);
            }
        }
        // The packages the runtime's table speaks for.
        let tabled: std::collections::BTreeSet<String> = every
            .iter()
            .flat_map(|catalog| &catalog.effects)
            .filter(|door| door.native && !door.module.is_empty())
            .map(|door| door.module.clone())
            .collect();
        let found = drift_flow::check_imports(
            &read,
            &drift_flow::imports::Holding {
                hold: imports,
                lock: lock.as_ref(),
                requirements: &requirements,
                left: &left,
                folder: Some(root),
                tabled: &tabled,
                read: &|path| {
                    unsaved
                        .get(path)
                        .cloned()
                        .or_else(|| fs::read_to_string(root.join(path)).ok())
                },
            },
        );
        for one in found {
            if one.requirement == drift_flow::PACKAGE_IMPORTS {
                import_breaks.push(one);
            } else {
                // After the requirement's other breaks.
                let after = checked
                    .broken
                    .iter()
                    .rposition(|had| had.requirement == one.requirement)
                    .map_or(checked.broken.len(), |at| at + 1);
                checked.broken.insert(after, one);
            }
        }
        if !over_capabilities && !of_families {
            // In the order the requirements are written.
            let order = |name: &str| {
                requirements
                    .iter()
                    .position(|requirement| requirement.name == name)
                    .unwrap_or(usize::MAX)
            };
            checked.broken.sort_by_key(|one| order(&one.requirement));
        }
    }
    // The line of each hop, from the few files the paths go through.
    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    for hop in checked
        .broken
        .iter_mut()
        .filter_map(|broken| match &mut broken.breaks {
            Breaks::Path(path) => Some(&mut path.hops),
            Breaks::Call { .. }
            | Breaks::Capability(_)
            | Breaks::Package(_)
            | Breaks::Import(_)
            | Breaks::Way(_) => None,
        })
        .flatten()
    {
        let text = texts.entry(hop.file.clone()).or_insert_with(|| {
            unsaved
                .get(&hop.file)
                .cloned()
                .or_else(|| fs::read_to_string(root.join(&hop.file)).ok())
        });
        if let Some(line) = text
            .as_deref()
            .and_then(|text| text.lines().nth(hop.at.line as usize))
        {
            hop.text = shown(line);
            hop.indent = drift_flow::indent(line);
        }
    }
    let mut summary: Vec<Value> = requirements
        .iter()
        .map(|requirement| {
            let of_it = |uncertain: bool| {
                checked
                    .broken
                    .iter()
                    .filter(|broken| {
                        broken.requirement == requirement.name && broken.uncertain == uncertain
                    })
                    .count()
            };
            let mut said = json!({
                "name": requirement.name,
                "from": requirement.from,
                "to": requirement.to,
                "through": requirement.through,
                "calls": requirement.calls,
                "only_in": requirement.only_in,
                "broken": of_it(false),
            });
            if let Some((defined, symbol)) = &requirement.secure {
                said["secure"] = json!(true);
                said["helper"] = json!(format!("{}::{symbol}", defined.file));
            }
            // Said only of one about a capability.
            if let Some(capability) = &requirement.capability {
                said["capability"] = json!(capability);
                if let Some(scope) = &requirement.scope {
                    said["scope"] = json!(scope.layer);
                    said["root"] = json!(scope.root);
                }
                said["no_unrecorded"] = json!(requirement.no_unrecorded);
                // Said only where it seals a place.
                if !requirement.sealed.is_empty() {
                    said["sealed"] = json!(requirement.sealed);
                }
            }
            // Said only where they are not the usual.
            if requirement.by == By::Value {
                said["by"] = json!(requirement.by);
            }
            if of_it(true) > 0 {
                said["uncertain"] = json!(of_it(true));
            }
            said
        })
        .collect();
    // What the folder's requirements say, then its new packages.
    if unrecorded_blocks {
        summary.push(new_packages_summary(new_packages.len()));
        checked.broken.append(&mut new_packages);
        problems.append(&mut lock_problems);
    }
    // Then the packages imported where no requirement's places hold
    // them.
    if imports.holds() {
        summary.push(json!({
            "name": drift_flow::PACKAGE_IMPORTS,
            "packages": "imports",
            "imports": imports.word(),
            "broken": import_breaks.len(),
        }));
        checked.broken.append(&mut import_breaks);
    }
    problems.extend(readers.take_problems());
    problems.extend(languages.take_problems());
    problems.extend(std::mem::take(&mut checked.problems));
    shared.finish(|progress| {
        progress.hold_suspected = hold_suspected;
        progress.checked = checked;
        progress.requirements = summary;
        progress.problems = problems;
        progress.left_out = left_out;
        progress.judged = judged;
    });
}

/// Each of `files` that no requirement was held in, with the word for
/// why (`drift_flow::NotRead::word`): `read` are the files that were
/// read, and `left_out` those the check already says it left out.
#[allow(clippy::too_many_arguments)]
fn not_read_of(
    root: &Path,
    files: &[String],
    read: &[File],
    left_out: &[(String, &'static str)],
    (languages, readers): (&Languages, &Readers),
    left: &drift_flow::Left,
    requirements: &[drift_flow::Requirement],
    unsaved: &HashMap<String, String>,
) -> Vec<(String, &'static str)> {
    use std::io::Read as _;
    let read: std::collections::BTreeSet<&str> =
        read.iter().map(|file| file.path.as_str()).collect();
    let out: std::collections::BTreeSet<&str> =
        left_out.iter().map(|(path, _)| path.as_str()).collect();
    let len = |path: &str| match unsaved.get(path) {
        Some(text) => Some(text.len() as u64),
        None => fs::metadata(root.join(path)).ok().map(|file| file.len()),
    };
    let start = |path: &str| match unsaved.get(path) {
        Some(text) => Some(text.as_bytes()[..text.len().min(drift_flow::SNIFFED)].to_vec()),
        None => {
            let mut bytes = Vec::with_capacity(drift_flow::SNIFFED);
            fs::File::open(root.join(path))
                .ok()?
                .take(drift_flow::SNIFFED as u64)
                .read_to_end(&mut bytes)
                .ok()?;
            Some(bytes)
        }
    };
    let utf8 = |path: &str| {
        unsaved.contains_key(path)
            || fs::read(root.join(path)).is_ok_and(|bytes| std::str::from_utf8(&bytes).is_ok())
    };
    drift_flow::not_read(
        files,
        &read,
        &out,
        languages,
        readers,
        left,
        requirements,
        &drift_flow::Looked {
            len: &len,
            start: &start,
            utf8: &utf8,
        },
    )
    .into_iter()
    .map(|(path, why)| (path, why.word()))
    .collect()
}

/// "New packages are recorded", summed up as a requirement is: what
/// the folder's `[packages] unrecorded = "block"` holds it to.
fn new_packages_summary(broken: usize) -> Value {
    json!({
        "name": drift_flow::NEW_PACKAGES,
        "packages": "unrecorded",
        "broken": broken,
    })
}

#[derive(Deserialize)]
struct StartArgs {
    workspace: u64,
    #[serde(default)]
    preview: Option<String>,
}

#[derive(Deserialize)]
struct CheckArgs {
    check: u64,
}

#[derive(Deserialize)]
struct PollArgs {
    check: u64,
    /// Whether each file left out is listed, and not only counted.
    #[serde(default)]
    left_out: bool,
}

fn no_such_check(id: u64) -> CommandError {
    CommandError::new("no_such_check", format!("there is no check {id}"))
}

/// A local, read-only simulation of a call through a sanctioned function.
/// Only evidence from a completed real check can supply either side.
/// The preview deliberately does not infer imports or argument changes.
fn preview_call(
    engine: &Engine,
    workspace: u64,
    fingerprint: &str,
    text: &mut HashMap<String, String>,
) -> Result<Value, CommandError> {
    let stale = || {
        CommandError::new(
            "stale_finding",
            "Refresh the rules check. This finding or its source line has changed.",
        )
    };
    let unsupported = || {
        CommandError::new(
            "no_repair",
            "No unambiguous call replacement is available. Inspect the approved example and edit the source manually.",
        )
    };
    let check = engine
        .checks
        .values()
        .find(|c| c.workspace == workspace && c.simulation.is_none())
        .ok_or_else(stale)?;
    let (carrying, rule) = {
        let p = check
            .look
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !p.done || p.cancelled || fingerprint.is_empty() {
            return Err(stale());
        }
        let found = p
            .checked
            .broken
            .iter()
            .find(|b| b.fingerprint == fingerprint && !b.uncertain)
            .ok_or_else(stale)?;
        let Breaks::Capability(c) = &found.breaks else {
            return Err(unsupported());
        };
        (c.clone(), found.requirement.clone())
    };
    let name = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'))
    };
    let Some(way) = carrying
        .sanctioned
        .iter()
        .find(|u| u.file.is_some() && u.line.is_some() && name(&u.said))
    else {
        return Err(unsupported());
    };
    let file = &carrying.site.file;
    let n = carrying.site.at.line as usize;
    let old = &carrying.callee;
    let new = &way.said;
    if !name(old) || new == old || !carrying.holds {
        return Err(unsupported());
    }
    let read = |file: &str| -> Option<String> {
        if let Some(buffer) = text.get(file) {
            return Some(buffer.clone());
        }
        let root = check.look.root.canonicalize().ok()?;
        let path = root.join(file);
        if !path.starts_with(&root) || path.canonicalize().ok()? != path {
            return None;
        }
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() > 2_000_000 {
            return None;
        }
        fs::read_to_string(path).ok()
    };
    let mut source = read(file).ok_or_else(stale)?;
    let before = source.lines().nth(n).ok_or_else(stale)?.to_owned();
    if before.trim() != carrying.site.text.trim() {
        return Err(stale());
    }
    let offset = before.find(old).ok_or_else(unsupported)?;
    if before.rfind(old) != Some(offset)
        || before[..offset]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'))
        || !before[offset + old.len()..].trim_start().starts_with('(')
    {
        return Err(unsupported());
    }
    let approved = way.file.as_deref().ok_or_else(unsupported)?;
    let line = way
        .line
        .and_then(|l| l.checked_sub(1))
        .ok_or_else(unsupported)?;
    let example = read(approved)
        .and_then(|s| s.lines().nth(line as usize).map(str::to_owned))
        .ok_or_else(stale)?;
    let after = before.replacen(old, new, 1);
    let at = source
        .split_inclusive('\n')
        .take(n)
        .map(str::len)
        .sum::<usize>();
    source.replace_range(at..at + before.len(), &after);
    text.insert(file.clone(), source);
    Ok(
        json!({"rule":rule, "file":file, "line":n,"before":before,"after":after,"approved":approved,"definition":line,"example":example,"call":new}),
    )
}

/// Sets a check of a folder's requirements going. Whatever check that
/// folder had is called off.
fn arch_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs { workspace, preview } = parse(args)?;
    let mut unsaved: HashMap<String, String> = engine
        .open_under(workspace)?
        .into_iter()
        .filter(|(_, document)| document.buffer.is_dirty())
        .map(|(path, document)| {
            let text = document.buffer.text();
            (path, text.slice_to_string(0..text.len_bytes()))
        })
        .collect();
    let proposed = preview
        .as_deref()
        .map(|id| preview_call(engine, workspace, id, &mut unsaved))
        .transpose()?;
    let simulation = proposed.is_some();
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
        .name("drift-arch".to_owned())
        .spawn(move || {
            let shared = running.clone();
            shared.run("check", || {
                check_folder(&from, &files, packs, &unsaved, &kept, lasting, &running);
            });
        });
    if spawned.is_err() {
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to check".to_string());
        });
    }
    engine.checks.retain(|_, check| {
        check.workspace != workspace || simulation && check.simulation.is_none()
    });
    let id = engine.next_id();
    let bounds = look_wanted(&root).over(drift_flow::Bounds::default());
    engine.checks.insert(
        id,
        Check {
            workspace,
            look: Look {
                root,
                shared,
                tests: None,
                bounds,
                servers: None,
            },
            taken: simulation,
            simulation: proposed.as_ref().map(|p| {
                (
                    p["rule"].as_str().unwrap_or_default().to_owned(),
                    p["file"].as_str().unwrap_or_default().to_owned(),
                )
            }),
        },
    );
    let mut reply = json!({"check": id, "listing": listing});
    if let Some(data) = proposed {
        reply["preview"] = data;
    }
    Ok(reply)
}

/// What the folder at `root` has accepted (`.drift/accepted.toml`), as
/// the gate reads it; and, if the file is there and cannot be read,
/// why: nothing is accepted then, and every break is marked.
fn accepted_in(root: &Path) -> (AcceptedFile, Option<String>) {
    match fs::read_to_string(root.join(ACCEPTED)) {
        Err(_) => (AcceptedFile::default(), None),
        Ok(text) => match AcceptedFile::parse(&text) {
            Ok(accepted) => (accepted, None),
            Err(why) => (AcceptedFile::default(), Some(format!("{ACCEPTED}: {why}"))),
        },
    }
}

/// What a check found so far, as it is said and as it is marked: each
/// break, what is marked in each file, and each requirement with how
/// many break it. A break the folder has accepted is said, with
/// `accepted: true`, and is not marked nor counted as broken: it is
/// counted as accepted, as the gate counts it.
fn found(
    progress: &crate::flow::Progress,
    root: &Path,
    accepted: &AcceptedFile,
) -> (Vec<Value>, Broken, Vec<Value>) {
    let mut marked: Broken = BTreeMap::new();
    // How many breaks of each requirement are accepted: of those drift
    // is sure of, and of those it could not tell of.
    let mut let_through: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    let broken: Vec<Value> = progress
        .checked
        .broken
        .iter()
        .map(|broken| {
            let place = broken.place();
            let said = broken.said();
            // A break known by another name too (a family's call, by
            // each rule its family had) is accepted under any, and is
            // said by the one it was accepted under.
            let fingerprint = std::iter::once(&broken.fingerprint)
                .chain(&broken.also)
                .find(|known| accepted.get(known).is_some())
                .unwrap_or(&broken.fingerprint);
            // File debt covers only confirmed implementations. Keep the
            // site fingerprint intact for exact exceptions and diagnostics.
            let implementation = match &broken.breaks {
                Breaks::Capability(carrying) if !broken.uncertain => {
                    Some(drift_flow::accepted::implementation(
                        &broken.requirement,
                        &carrying.capability,
                        &place.file,
                    ))
                }
                _ => None,
            };
            let confidence = broken.confidence();
            let held =
                confidence == "confirmed" || (confidence == "suspected" && progress.hold_suspected);
            let requirement = progress
                .requirements
                .iter()
                .find(|r| r["name"] == broken.requirement);
            let secure = requirement.is_some_and(|rule| rule["secure"] == true);
            let is_accepted = !secure && !broken.uncertain && accepted.get(fingerprint).is_some()
                || implementation
                    .as_deref()
                    .is_some_and(|key| accepted.get(key).is_some());
            if is_accepted {
                let counts = let_through.entry(&broken.requirement).or_default();
                if broken.uncertain {
                    counts.1 += 1;
                } else {
                    counts.0 += 1;
                }
            } else {
                marked
                    .entry(crate::flow_summary::whole(root, &place.file))
                    .or_default()
                    .push(Diagnostic {
                        span: Span {
                            line: u64::from(place.at.line),
                            column: u64::from(place.at.column),
                            end_line: u64::from(place.at.end_line),
                            end_column: u64::from(place.at.end_column),
                        },
                        // What drift could not tell is said, not warned of.
                        severity: if !held {
                            Severity::Info
                        } else {
                            Severity::Warning
                        },
                        message: said.clone(),
                        source: Some(SAID_BY.to_string()),
                        code: Some(broken.requirement.clone()),
                    });
            }
            let mut entry = json!({
                "evidence":broken.evidence(requirement),
                "would_block":held && !is_accepted,
                "requirement": broken.requirement,
                "through": broken.through,
                "by": broken.by,
                "uncertain": broken.uncertain,
                "said": said,
                "file": place.file,
                "at": place.at,
                "fingerprint": fingerprint,
            });
            if let Some(key) = implementation {
                entry["implementation"] = json!(key);
            }
            // Said only where it is so.
            if is_accepted {
                entry["accepted"] = json!(true);
            }
            match &broken.breaks {
                Breaks::Path(path) => {
                    entry["path"] = json!(path);
                }
                Breaks::Call {
                    site,
                    calls,
                    callee,
                    shown,
                    only_in,
                } => {
                    // The call alone, at both ends, for what reads
                    // only paths.
                    let alone = FlowPath {
                        source: site.clone(),
                        hops: Vec::new(),
                        sink: site.clone(),
                        confidence: 1.0,
                        fingerprint: fingerprint.clone(),
                        review: None,
                        changed: None,
                    };
                    entry["path"] = json!(alone);
                    entry["calls"] = json!(calls);
                    entry["callee"] = json!(callee);
                    entry["shown"] = json!(shown);
                    entry["only_in"] = json!(only_in);
                }
                Breaks::Capability(carrying) => {
                    let alone = FlowPath {
                        source: carrying.site.clone(),
                        hops: Vec::new(),
                        sink: carrying.site.clone(),
                        confidence: 1.0,
                        fingerprint: broken.fingerprint.clone(),
                        review: None,
                        changed: None,
                    };
                    entry["path"] = json!(alone);
                    // As a call made where it may not be is said, for
                    // what reads those, and all of it as `capability`.
                    entry["calls"] = json!(carrying.capability);
                    entry["callee"] = json!(carrying.callee);
                    entry["shown"] = json!(carrying.shown);
                    entry["only_in"] = json!(carrying.only_in);
                    entry["capability"] = json!(carrying);
                }
                Breaks::Way(way) => {
                    // One place, what is there now: alone at both
                    // ends, for what reads only paths.
                    let alone = FlowPath {
                        source: way.site.clone(),
                        hops: Vec::new(),
                        sink: way.site.clone(),
                        confidence: 1.0,
                        fingerprint: broken.fingerprint.clone(),
                        review: None,
                        changed: None,
                    };
                    entry["path"] = json!(alone);
                    entry["way"] = json!({
                        "place": way.place,
                        "stored": way.stored,
                        "now": way.now,
                        "definitions": way.definitions,
                    });
                }
                Breaks::Package(package) => {
                    // A place, with no path: the manifest's line.
                    entry["package"] = json!({
                        "language": package.language,
                        "name": package.name,
                    });
                }
                Breaks::Import(import) => {
                    // A place, with no path: the import's line. As a
                    // new package is said, and why it may not be here.
                    entry["package"] = json!({
                        "language": import.language,
                        "name": import.name,
                        "import": import.kind,
                        "places": import.places,
                        "loaded": import.loaded,
                    });
                }
            }
            entry
        })
        .collect();
    let requirements: Vec<Value> = progress
        .requirements
        .iter()
        .map(|requirement| {
            let mut said = requirement.clone();
            let Some(&(sure, unsure)) = requirement["name"]
                .as_str()
                .and_then(|name| let_through.get(name))
            else {
                return said;
            };
            let less = |count: &Value, by: u64| count.as_u64().unwrap_or(0).saturating_sub(by);
            said["broken"] = json!(less(&requirement["broken"], sure));
            if !requirement["uncertain"].is_null() {
                said["uncertain"] = json!(less(&requirement["uncertain"], unsure));
            }
            said["accepted"] = json!(sure + unsure);
            said
        })
        .collect();
    (broken, marked, requirements)
}

/// What a check left out, summed up: how many files, by the rule
/// that left each out (`ignore`: the folder's sealed rules list it;
/// `name`: under a directory of a usual name, and nothing of the
/// folder's own code reaches it; `tests`: a test, the same), and each
/// file held though a name alone would leave it out, with the file
/// that reaches it. With `listed`, each file left out too.
fn left_out_said(progress: &crate::flow::Progress, listed: bool) -> Value {
    let count = |rule: &str| {
        progress
            .left_out
            .iter()
            .filter(|(_, by)| *by == rule)
            .count()
    };
    let mut said = json!({
        "files": progress.left_out.len(),
        "ignore": count("ignore"),
        "name": count("name"),
        "tests": count("tests"),
        "encoding": count("encoding"),
        "size": count("size"),
        "language": count("language"),
        "unknown": count("unknown"),
        "judged": progress
            .judged
            .iter()
            .map(|(file, by)| json!({"file": file, "by": by}))
            .collect::<Vec<Value>>(),
    });
    if listed {
        said["listed"] = progress
            .left_out
            .iter()
            .map(|(file, rule)| json!({"file": file, "rule": rule}))
            .collect();
    }
    said
}

/// How a check is getting on; and, once it is done, what breaks each
/// requirement. The first time it is found done, what breaks them is
/// marked in what is open.
fn arch_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PollArgs {
        check: id,
        left_out: listed,
    } = parse(args)?;
    let check = engine.checks.get(&id).ok_or_else(|| no_such_check(id))?;
    let (answer, broken) = {
        let progress = check
            .look
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (accepted, unread) = accepted_in(&check.look.root);
        let (broken, marked, requirements) = found(&progress, &check.look.root, &accepted);
        let mut problems = progress.problems.clone();
        if progress.done {
            problems.extend(unread);
        }
        let incomplete = progress.cancelled
            || progress.checked.truncated
            || !problems.is_empty()
            || progress
                .left_out
                .iter()
                .any(|(_, reason)| matches!(*reason, "encoding" | "size" | "language" | "unknown"));
        let mut answer = json!({
            "done": progress.done,
            "cancelled": progress.cancelled,
            "files": progress.files,
            "read": progress.read,
            "requirements": requirements,
            "broken": broken,
            "truncated": progress.checked.truncated,
            "analysis": if !progress.done { "running" } else if incomplete { "incomplete" } else { "complete" },
            "problems": problems,
            "left_out": left_out_said(&progress, listed),
        });
        if let Some((rule, file)) = &check.simulation
            && progress.done
        {
            // Absence of the old fingerprint alone is not evidence of a fix.
            let status = if incomplete || !requirements.iter().any(|r| r["name"] == *rule) {
                "incomplete"
            } else if broken
                .iter()
                .any(|b| b["requirement"] == *rule && b["file"] == *file)
            {
                "reported"
            } else {
                "cleared"
            };
            answer["verification"] = json!(status);
        }
        let take = progress.done && !progress.cancelled && !check.taken;
        (answer, take.then_some(marked))
    };
    if let Some(marked) = broken {
        let workspace = check.workspace;
        if let Some(check) = engine.checks.get_mut(&id) {
            check.taken = true;
        }
        engine.arch_found.insert(workspace, marked);
        engine.mark_arch(workspace);
    }
    Ok(answer)
}

/// Does not answer until a check is over. For tests.
fn arch_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CheckArgs { check } = parse(args)?;
    let shared = engine
        .checks
        .get(&check)
        .ok_or_else(|| no_such_check(check))?
        .look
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

/// Calls a check off and forgets it. What an earlier check marked
/// stays marked.
fn arch_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CheckArgs { check } = parse(args)?;
    let gone = engine
        .checks
        .remove(&check)
        .ok_or_else(|| no_such_check(check))?;
    gone.look.shared.cancelled.store(true, Ordering::Relaxed);
    Ok(Value::Null)
}

impl Engine {
    /// Marks what breaks the requirements of the folder `workspace`, as
    /// last checked, in every document open on a file under it.
    fn mark_arch(&mut self, workspace: u64) {
        let ids: Vec<u64> = self.documents.keys().copied().collect();
        for id in ids {
            self.mark_arch_in(id, Some(workspace));
        }
    }

    /// What the last check of the folder `workspace` found broken, if
    /// one is done: each break's fingerprint, the requirement it
    /// breaks, and where it is as `file:line`, lines from 1.
    pub(crate) fn arch_broken(&self, workspace: u64) -> Vec<(String, String, String, bool)> {
        let Some(check) = self
            .checks
            .values()
            .rfind(|check| check.workspace == workspace && check.simulation.is_none())
        else {
            return Vec::new();
        };
        let progress = check
            .look
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        progress
            .checked
            .broken
            .iter()
            .map(|broken| {
                let place = broken.place();
                (
                    broken.fingerprint.clone(),
                    broken.requirement.clone(),
                    format!("{}:{}", place.file, place.at.line + 1),
                    progress
                        .requirements
                        .iter()
                        .any(|rule| rule["secure"] == true && rule["name"] == broken.requirement),
                )
            })
            .collect()
    }

    /// Marks again what the last check of the folder `workspace`
    /// found, if what it found was taken in: after what the folder
    /// accepts has changed, so that what is accepted now is no longer
    /// marked.
    pub(crate) fn mark_arch_again(&mut self, workspace: u64) {
        let marked = {
            let Some(check) = self.checks.values().rfind(|check| {
                check.workspace == workspace && check.taken && check.simulation.is_none()
            }) else {
                return;
            };
            let progress = check
                .look
                .shared
                .progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let (accepted, _) = accepted_in(&check.look.root);
            found(&progress, &check.look.root, &accepted).1
        };
        self.arch_found.insert(workspace, marked);
        self.mark_arch(workspace);
    }

    /// Lets go of the checks of the folder `workspace`, which was at
    /// `root`, and of what they found: nothing of it stays marked in
    /// what is open.
    pub(crate) fn forget_arch(&mut self, workspace: u64, root: &Path) {
        self.checks.retain(|_, check| check.workspace != workspace);
        if self.arch_found.remove(&workspace).is_none() {
            return;
        }
        for document in self.documents.values_mut() {
            if !document.arch.is_empty()
                && document.path().is_some_and(|path| path.starts_with(root))
            {
                document.set_arch(Vec::new());
            }
        }
    }

    /// Marks in document `id` what breaks the requirements of the
    /// folder it is under, as last checked: of the folder `only`, if
    /// one is said.
    pub(crate) fn mark_arch_in(&mut self, id: u64, only: Option<u64>) {
        let Some(path) = self
            .documents
            .get(&id)
            .and_then(|document| document.path().map(Path::to_path_buf))
        else {
            return;
        };
        let found = self
            .arch_found
            .iter()
            .filter(|(workspace, _)| only.is_none_or(|only| only == **workspace))
            .filter(|(workspace, _)| {
                self.workspaces
                    .get(workspace)
                    .is_some_and(|folder| path.starts_with(folder.root()))
            })
            .map(|(_, broken)| broken.get(&path).cloned().unwrap_or_default())
            .next();
        if let (Some(found), Some(document)) = (found, self.documents.get_mut(&id)) {
            document.set_arch(found);
        }
    }

    /// What breaks a folder's requirements in each file, as last
    /// checked, for files that are not open: open ones say where their
    /// own text is now.
    pub(crate) fn arch_problems(&self) -> impl Iterator<Item = (&PathBuf, &Vec<Diagnostic>)> {
        self.arch_found.values().flatten()
    }
}

impl Document {
    /// Takes `found` as what breaks the folder's requirements in the
    /// text as it is now.
    pub(crate) fn set_arch(&mut self, found: Vec<Diagnostic>) {
        let text = self.buffer.text();
        let ranges = found
            .iter()
            .map(|found| {
                let span = &found.span;
                let start = crate::lsp::offset_in(text, span.line, span.column);
                start..crate::lsp::offset_in(text, span.end_line, span.end_column).max(start)
            })
            .collect();
        self.buffer.set_tracked(LAYER_ARCH, ranges);
        self.arch = found;
    }

    /// What breaks the folder's requirements, each with where its text
    /// is now.
    pub(crate) fn arch_here(&self) -> Vec<(std::ops::Range<usize>, &Diagnostic)> {
        let tracked = self.buffer.tracked(LAYER_ARCH);
        if tracked.len() != self.arch.len() {
            return Vec::new();
        }
        tracked.iter().cloned().zip(&self.arch).collect()
    }
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "arch.cancel",
        title: "Stop Checking Assertions",
        run: arch_cancel,
    },
    CommandSpec {
        name: "arch.poll",
        title: "Assertions Broken So Far",
        run: arch_poll,
    },
    CommandSpec {
        name: "arch.start",
        title: "Check Assertions",
        run: arch_start,
    },
    CommandSpec {
        name: "arch.wait",
        title: "Wait for the Check of Assertions",
        run: arch_wait,
    },
];
