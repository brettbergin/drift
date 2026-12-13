//! Only Here over a capability: a requirement that says
//! `capability = "http"` and `only_in` holds every call that carries
//! the capability across the folder's edge to those places
//! (docs/capabilities.md, "Definition" and "Enforcement").
//!
//! A site carries a capability as the census says it does
//! ([`Capabilities::carried`]: a door of the runtime's table by its
//! effect, a call of a package's name by the heaviest capability its
//! effects fit, or by the capability that claims its package). Each
//! call that carries it outside every place `only_in` lists breaks the
//! requirement, at the call: one break a call, however many of its
//! effects carry it. What a folder leaves out of its ways (`ignore`,
//! code kept for others: [`Left`]) is not its own code crossing its
//! edge, and is left out here too, as the census leaves it out
//! ([`Left::in_file`]: a file, or what a Rust file writes for its
//! tests). A file left out by a name alone (a directory called
//! `vendor`, a test) that the folder's own code reaches is not left
//! out: [`Left::judging`], `crate::reach`.
//!
//! **What blocks** is what holds ([`crate::EffectSite::holds`]): only
//! a lookup. The call is sure to be of the door, and the door is in
//! the runtime's table, or a person said what it does: declared it in
//! the folder's effects lock, confirmed there the effect drift read
//! of its package, or claimed the package for the capability. A call
//! that carries the capability and does not hold is said as not sure
//! (`uncertain`), as a path drift cannot tell of is, and never blocks;
//! one that would hold once a person confirmed what drift read of its
//! package says so, with the package and the effects to confirm
//! ([`Carrying::unconfirmed`]). A site whose door's package is a file
//! of the folder's own (`import random` beside a `random.py`) is no
//! door, and is not sure.
//!
//! A capability no effect tells, whose functions a person pointed at
//! (`functions`, with the look-alikes they confirmed), is held over
//! the calls of those functions: each call worked out to be to one of
//! them outside every place `only_in` lists breaks it, as a call of a
//! mark does under Only Here. One that is sure (by an import, or by
//! the one function of its name in its file:
//! [`crate::Summaries::calls_into`]) blocks; one worked out by its name
//! alone is said. A look-alike that was not confirmed is none of them,
//! and never breaks anything.
//!
//! With `no_unrecorded`, a call of a name of a package the folder's
//! lock does not name, where it has a lock, breaks it whatever the
//! package does: blocking where the call is sure to be of the name.
//!
//! A break is known by the requirement, the capability, the file, the
//! functions it is in, and what is called as it is written, with its
//! turn among such calls in one function: as Only Here knows a call
//! (`crate::only`), so that lines moving leave it the same, and the
//! gate pairs a call whose function was renamed with the one that was
//! there by its requirement, file, and callee.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;

use serde::Serialize;

use crate::capability::Capabilities;
use crate::census::{definition, parts, said};
use crate::check::{Breaks, Broken, Checked};
use crate::effects::held_said;
use crate::graph::{Bounds, End, File, Known, Map};
use crate::left::Left;
use crate::only::{callee, enclosing, inside, shown};
use crate::packages::Packages;
use crate::summary::{Summaries, folders_door, folders_packages, package, summaries};
use crate::ways::WayPackage;
use crate::ways::pointed_at;
use crate::{By, EffectSite, Mention, MentionKind, Origin, Place, Requirement, Site};

/// What a requirement over a capability is checked with, beside the
/// folder's files: the capabilities as the folder has them, its
/// packages (already made sites of the files: [`Packages::apply`]),
/// and what it leaves out of its ways.
#[derive(Clone, Copy)]
pub struct Holding<'a> {
    /// The capabilities: drift's, with the folder's own over them.
    pub capabilities: &'a Capabilities,
    /// The folder's packages.
    pub packages: &'a Packages,
    /// What the folder leaves out of its ways.
    pub left: &'a Left,
}

/// A way a capability is to be done, as a break says it: a place as
/// `sanctioned` writes it, what to call, and where it is defined.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SanctionedWay {
    /// The place, as written: `app/net/client.py::request`.
    pub place: String,
    /// What to use, in words: `app.net.client.request`, or the place
    /// itself where it names files.
    pub said: String,
    /// The file the function is defined in, where the place is one
    /// function found in the folder.
    pub file: Option<String>,
    /// The line its name is on, from 1.
    pub line: Option<u32>,
}

/// A call that carries a capability outside every place it may be
/// done.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Carrying {
    /// Where the call is, as the end of a path says a place.
    pub site: End,
    /// The capability, by its name: `http`.
    pub capability: String,
    /// What a person calls it: "HTTP calls".
    pub title: String,
    /// What is called, as it is written: `requests.get`, `urlopen`.
    pub callee: String,
    /// What is called with what it is sent to, to show.
    pub shown: String,
    /// The places it may be done, as the requirement lists them.
    pub only_in: Vec<String>,
    /// The effects of the call that carry the capability.
    pub effects: Vec<String>,
    /// The door called, written out from its module:
    /// `http.client.HTTPSConnection`, `fakehttp.get`, `open`.
    pub door: String,
    /// Where what the door does is known from: the runtime's table, a
    /// read of its package now, the lock, or a person's entry in it.
    pub origin: Origin,
    /// Of a package's name: the package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<WayPackage>,
    /// Of a package's name: the runtime's doors it reaches, for those
    /// effects, where they are known.
    pub via: Vec<String>,
    /// Whether the call is sure to be of the door.
    pub sure: bool,
    /// Whether what the door does was worked out with no link by a
    /// name alone.
    pub certain: bool,
    /// Whether it holds, and so may block: sure, and certain or
    /// recorded.
    pub holds: bool,
    /// Why it carries the capability, in words.
    pub why: String,
    /// The ways to use instead: the capability's `sanctioned`, or the
    /// requirement's `only_in` where it has none.
    #[serde(rename = "use")]
    pub sanctioned: Vec<SanctionedWay>,
    /// Of a call of a package the lock does not name, with
    /// `no_unrecorded`: that package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unrecorded_package: Option<String>,
    /// Of a call that does not hold and would once a person confirmed
    /// what drift read of its package: what to confirm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unconfirmed: Option<Unconfirmed>,
    /// Of a place where the door is named and not called, or may be
    /// hidden ([`crate::Mention`]): what kind of mention it is. None
    /// of a call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<MentionKind>,
}

/// What a person would confirm for a call to hold: its package, the
/// effects of it drift read the call to reach, and whether the lock
/// records the name called.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unconfirmed {
    /// The package, by the name it is imported by.
    pub package: String,
    /// The effects to confirm of it, by their exact names. Empty where
    /// what the call reaches is confirmed of the package already, and
    /// the lock does not record the name called.
    pub effects: Vec<String>,
    /// Whether `.drift/effects.lock` records the name called. If not,
    /// `drift capabilities sync` records it first.
    pub recorded: bool,
    /// What to run: `drift capabilities confirm pg db`.
    pub command: String,
}

impl Unconfirmed {
    fn new(package: String, effects: Vec<String>, recorded: bool) -> Self {
        let command = if !recorded && effects.is_empty() {
            "drift capabilities sync".to_string()
        } else {
            crate::unconfirmed::confirm_command(&package, &effects, recorded)
        };
        Self {
            package,
            effects,
            recorded,
            command,
        }
    }
}

impl Carrying {
    /// The package the lock does not name, if that is what breaks.
    #[must_use]
    pub fn unrecorded(&self) -> Option<&str> {
        self.unrecorded_package.as_deref()
    }
}

/// The ways `capability`'s requirement sends a person to: the
/// capability's `sanctioned` where it says any, else the places the
/// requirement lists.
pub(crate) fn sanctioned_ways(files: &[File], places: &[String]) -> Vec<SanctionedWay> {
    places
        .iter()
        .map(|place| {
            let place = place.trim();
            let (file, function) = parts(place);
            let found = definition(files, place);
            SanctionedWay {
                place: place.to_string(),
                said: function.map_or_else(|| place.to_string(), |function| said(file, function)),
                file: found.as_ref().map(|(_, defined)| defined.file.clone()),
                line: found.as_ref().map(|(_, defined)| defined.line + 1),
            }
        })
        .collect()
}

/// A call worked out to be to a function a capability's `functions`
/// lists: which of its file's calls, whether sure, and the function.
struct PointedCall {
    call: usize,
    sure: bool,
    place: String,
}

/// The sites of one call, as `facts.effects` holds them.
struct OneCall<'a> {
    bytes: Range<usize>,
    sites: Vec<&'a EffectSite>,
    /// Whether a site of it holds as what it carries.
    holding: bool,
    /// Whether a heavier guess sits beside what it certainly does
    /// ([`crate::CarriedBy::outweighed`]).
    outweighed: bool,
    /// Whether a site of it would hold once a person confirmed what
    /// drift read of its package.
    would: bool,
    /// The effects of its sites that would hold once confirmed and are
    /// not.
    awaiting: BTreeSet<String>,
    /// Whether such a site is of a name the lock does not record.
    unrecorded: bool,
}

/// What a requirement over a capability is broken by in `files`, and
/// what was wrong: a capability that is none.
#[must_use]
pub fn check_capabilities(
    files: &[File],
    requirements: &[Requirement],
    holding: &Holding<'_>,
    bounds: &Bounds,
    known: &[Known],
) -> Checked {
    let mut checked = Checked::default();
    // Which files' imports are files of the folder's, worked out only
    // where a door's package could be one.
    let mut map: Option<Map<'_>> = None;
    let names: HashSet<&str> = files
        .iter()
        .flat_map(|file| {
            file.path
                .split('/')
                .map(|part| part.split_once('.').map_or(part, |(stem, _)| stem))
        })
        .collect();
    let mut carried: BTreeMap<usize, crate::CarriedBy> = BTreeMap::new();
    // The summaries, worked out only where a capability no effect
    // tells is required.
    let mut summed: Option<Summaries> = None;
    for requirement in requirements {
        let Some(name) = &requirement.capability else {
            continue;
        };
        let Some(wanted) = holding
            .capabilities
            .all()
            .iter()
            .position(|capability| capability.name == *name)
        else {
            checked.problems.push(format!(
                "the requirement \"{}\" is about the capability \"{name}\", which is none: the \
                 capabilities are {}",
                requirement.name,
                holding
                    .capabilities
                    .all()
                    .iter()
                    .map(|capability| capability.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            continue;
        };
        let capability = &holding.capabilities.all()[wanted];
        if !requirement.frozen.is_empty() {
            let all = summed.get_or_insert_with(|| summaries(files, known, bounds));
            crate::legacy::check(
                files,
                all,
                requirement,
                requirements,
                holding.left,
                &mut checked,
            );
        }
        // Of a capability no effect tells, the calls of the functions
        // a person pointed at: each worked out to be to one of them,
        // by file.
        let mut pointed: BTreeMap<usize, Vec<PointedCall>> = BTreeMap::new();
        if capability.effects.is_empty() && !capability.functions.is_empty() {
            let all = summed.get_or_insert_with(|| summaries(files, known, bounds));
            for place in &capability.functions {
                let Some(scope) = pointed_at(files, all, place) else {
                    continue;
                };
                for (from, call, sure) in all.calls_into(scope) {
                    let calls = pointed.entry(from.file).or_default();
                    match calls.iter_mut().find(|had| had.call == call) {
                        // Two functions a call may be to: sure of
                        // neither.
                        Some(had) => had.sure = false,
                        None => calls.push(PointedCall {
                            call,
                            sure,
                            place: place.trim().to_string(),
                        }),
                    }
                }
            }
        }
        let ways = if requirement.scope.is_some() || capability.sanctioned.is_empty() {
            sanctioned_ways(files, &requirement.only_in)
        } else {
            sanctioned_ways(files, &capability.sanctioned)
        };
        for (index, file) in files.iter().enumerate() {
            if !crate::policy::applies(requirement, requirements, &file.path) {
                continue;
            }
            // What the census leaves out: a file, or what a Rust file
            // writes for its tests.
            let left_in = holding.left.in_file(&file.path, &file.facts.text);
            if left_in.all() {
                continue;
            }
            let outside = |bytes: &Range<usize>, at: Place| {
                if left_in.at(bytes.start) {
                    return false;
                }
                let site = Site {
                    bytes: bytes.clone(),
                    at,
                    ..Site::default()
                };
                !requirement
                    .only_in
                    .iter()
                    .any(|place| inside(file, &site, place))
            };
            // The calls of packages the lock does not name.
            let mut unrecorded: Vec<(Range<usize>, &str, &str, Place, bool)> = Vec::new();
            if requirement.no_unrecorded {
                for call in holding
                    .packages
                    .unrecorded_calls
                    .iter()
                    .filter(|call| call.file == index)
                {
                    if outside(&call.bytes, call.at) {
                        unrecorded.push((
                            call.bytes.clone(),
                            call.package.as_str(),
                            call.name.as_str(),
                            call.at,
                            call.sure,
                        ));
                    }
                }
            }
            // The calls that carry the capability, each with its sites.
            let effects = &file.facts.effects;
            let mut calls: Vec<OneCall<'_>> = Vec::new();
            if !effects.is_empty() {
                let of_file = carried
                    .entry(index)
                    .or_insert_with(|| holding.capabilities.carried(effects));
                for (at, site) in effects.iter().enumerate() {
                    if !of_file[at].contains(&wanted) || !outside(&site.bytes, site.at) {
                        continue;
                    }
                    if unrecorded.iter().any(|(bytes, ..)| *bytes == site.bytes) {
                        continue;
                    }
                    let holding = of_file.holds(effects, at);
                    let outweighed = of_file.outweighed[at];
                    let would = of_file.would_hold(effects, at);
                    let awaits = would && !holding;
                    let call = match calls.iter_mut().position(|call| call.bytes == site.bytes) {
                        Some(found) => {
                            let call = &mut calls[found];
                            call.sites.push(site);
                            call.holding |= holding;
                            call.outweighed |= outweighed;
                            call.would |= would;
                            call
                        }
                        None => {
                            calls.push(OneCall {
                                bytes: site.bytes.clone(),
                                sites: vec![site],
                                holding,
                                outweighed,
                                would,
                                awaiting: BTreeSet::new(),
                                unrecorded: false,
                            });
                            calls.last_mut().expect("just pushed")
                        }
                    };
                    if awaits {
                        if !site.confirmed {
                            call.awaiting.insert(site.effect.clone());
                        }
                        call.unrecorded |= site.origin == Origin::Read;
                    }
                }
            }
            let pointed_calls: Vec<&PointedCall> = pointed
                .get(&index)
                .into_iter()
                .flatten()
                .filter(|pointed| {
                    let call = &file.facts.calls[pointed.call];
                    outside(&call.bytes, call.at)
                })
                .collect();
            // The places the capability's doors are named and not
            // called, or may be hidden (`crate::Mention`): each with
            // the effects of it that carry the capability.
            let mut named: Vec<(&Mention, Vec<EffectSite>)> = Vec::new();
            for mention in &file.facts.mentions {
                if !outside(&mention.bytes, mention.at) {
                    continue;
                }
                let sites = mention_sites(mention);
                let of = holding.capabilities.carried(&sites);
                let carrying: Vec<EffectSite> = sites
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| of[*at].contains(&wanted))
                    .map(|(_, site)| site.clone())
                    .collect();
                if !carrying.is_empty() || mention.kind == MentionKind::Hidden {
                    named.push((mention, carrying));
                }
            }
            if calls.is_empty()
                && unrecorded.is_empty()
                && pointed_calls.is_empty()
                && named.is_empty()
            {
                continue;
            }
            // Whether a door's package is a file of the folder's.
            let shadowed: HashSet<&str> = {
                let maybe = calls
                    .iter()
                    .flat_map(|call| call.sites.iter().copied())
                    .chain(named.iter().flat_map(|(_, sites)| sites))
                    .any(|site| {
                        site.how == crate::EffectHow::Import
                            && names.contains(package(&site.module))
                    });
                if maybe {
                    let map = map.get_or_insert_with(|| Map::new(files, bounds, known));
                    folders_packages(map, index, file)
                } else {
                    HashSet::new()
                }
            };
            let mut found: Vec<(usize, Broken)> = Vec::new();
            for (bytes, package_name, written, at, sure) in &unrecorded {
                let site = Site {
                    rule: capability.name.clone(),
                    kind: "capability".to_string(),
                    bytes: bytes.clone(),
                    at: *at,
                    ..Site::default()
                };
                let used = holding.packages.package(package_name);
                let carrying = Carrying {
                    site: end(file, &site, capability.name.as_str()),
                    capability: capability.name.clone(),
                    title: capability.title.clone(),
                    callee: callee(file, &site),
                    shown: shown(file, &site),
                    only_in: requirement.only_in.clone(),
                    effects: Vec::new(),
                    door: (*written).to_string(),
                    origin: Origin::Read,
                    package: used.map(|used| WayPackage {
                        name: used.name.clone(),
                        version: used.version.clone(),
                        how: used.how.clone(),
                    }),
                    via: Vec::new(),
                    sure: *sure,
                    certain: false,
                    holds: *sure,
                    why: format!(
                        "{written} is of {package_name}, which .drift/effects.lock does not name{}",
                        if *sure {
                            ""
                        } else {
                            "; the call is matched by its name alone"
                        }
                    ),
                    sanctioned: ways.clone(),
                    unrecorded_package: Some((*package_name).to_string()),
                    unconfirmed: None,
                    mention: None,
                };
                found.push((bytes.start, broken(requirement, file, &site, carrying)));
            }
            for call in calls {
                let first = call.sites[0];
                let own = call.sites.iter().any(|site| folders_door(&shadowed, site));
                let sure = call.sites.iter().any(|site| site.sure) && !own;
                let holds = call.holding && !own;
                let certain = call.sites.iter().all(|site| site.certain);
                let effects: Vec<String> = call
                    .sites
                    .iter()
                    .map(|site| site.effect.clone())
                    .collect::<BTreeSet<String>>()
                    .into_iter()
                    .collect();
                let door = if first.module.is_empty() {
                    first.name.clone()
                } else {
                    format!("{}.{}", first.module, first.name)
                };
                let (used, via) = if first.origin == Origin::Table {
                    (None, Vec::new())
                } else {
                    // Of a package read, the one whose entry has the
                    // name; else the one its module is of, whose name
                    // may be a path (Go's); else by its first name.
                    let used = holding.packages.of_site(&first.module, &first.name);
                    let via: Vec<String> = holding
                        .packages
                        .name(&door)
                        .map(|(_, name)| {
                            name.effects
                                .iter()
                                .filter(|effect| effects.contains(&effect.effect))
                                .map(|effect| effect.via.clone())
                                .filter(|via| !via.is_empty())
                                .collect::<BTreeSet<String>>()
                                .into_iter()
                                .collect()
                        })
                        .unwrap_or_default();
                    (used, via)
                };
                let site = Site {
                    rule: capability.name.clone(),
                    kind: "capability".to_string(),
                    bytes: call.bytes.clone(),
                    at: first.at,
                    text: first.text.clone(),
                    indent: first.indent,
                    ..Site::default()
                };
                // What a person would confirm for it to hold.
                let unconfirmed = (call.would && !call.holding && sure && !own).then(|| {
                    Unconfirmed::new(
                        used.map_or_else(
                            || package(&first.module).to_string(),
                            |used| used.name.clone(),
                        ),
                        call.awaiting.iter().cloned().collect(),
                        !call.unrecorded,
                    )
                });
                let mut why = why(&door, &effects, first, used, &via, sure, certain, own);
                if let Some(unconfirmed) = &unconfirmed {
                    why.push_str(&awaiting_said(unconfirmed));
                }
                if call.outweighed && sure && !own {
                    why.push_str(
                        "; and it reaches more by a method's name, which may be its work and this \
                         incidental to it: not sure",
                    );
                }
                let carrying = Carrying {
                    site: end(file, &site, capability.name.as_str()),
                    capability: capability.name.clone(),
                    title: capability.title.clone(),
                    callee: callee(file, &site),
                    shown: shown(file, &site),
                    only_in: requirement.only_in.clone(),
                    effects,
                    door,
                    origin: first.origin,
                    package: used.map(|used| WayPackage {
                        name: used.name.clone(),
                        version: used.version.clone(),
                        how: used.how.clone(),
                    }),
                    via,
                    sure,
                    certain,
                    holds,
                    why,
                    sanctioned: ways.clone(),
                    unrecorded_package: None,
                    unconfirmed,
                    mention: None,
                };
                found.push((call.bytes.start, broken(requirement, file, &site, carrying)));
            }
            for pointed in pointed_calls {
                let call = &file.facts.calls[pointed.call];
                let site = Site {
                    rule: capability.name.clone(),
                    kind: "capability".to_string(),
                    bytes: call.bytes.clone(),
                    at: call.at,
                    ..Site::default()
                };
                let called = callee(file, &site);
                let carrying = Carrying {
                    site: end(file, &site, capability.name.as_str()),
                    capability: capability.name.clone(),
                    title: capability.title.clone(),
                    shown: shown(file, &site),
                    only_in: requirement.only_in.clone(),
                    effects: Vec::new(),
                    door: pointed.place.clone(),
                    origin: Origin::Table,
                    package: None,
                    via: Vec::new(),
                    sure: pointed.sure,
                    certain: true,
                    holds: pointed.sure,
                    why: format!(
                        "{called} is {}, one of the functions {} is pointed at{}",
                        pointed.place,
                        capability.name,
                        if pointed.sure {
                            ""
                        } else {
                            "; the call is not sure to be of it"
                        }
                    ),
                    callee: called,
                    sanctioned: ways.clone(),
                    unrecorded_package: None,
                    unconfirmed: None,
                    mention: None,
                };
                found.push((call.bytes.start, broken(requirement, file, &site, carrying)));
            }
            for (mention, sites) in named {
                let own = sites.iter().any(|site| folders_door(&shadowed, site));
                let sure = mention.sure && !own;
                let effects: Vec<String> = sites
                    .iter()
                    .map(|site| site.effect.clone())
                    .collect::<BTreeSet<String>>()
                    .into_iter()
                    .collect();
                let site = Site {
                    rule: capability.name.clone(),
                    kind: "capability".to_string(),
                    bytes: mention.bytes.clone(),
                    at: mention.at,
                    text: mention.text.clone(),
                    indent: mention.indent,
                    ..Site::default()
                };
                let mut why = mention_why(mention, &effects, &capability.title);
                if own {
                    why.push_str(&format!(
                        "; but {} is a file of this folder's, not the door: not sure",
                        package(&mention.module)
                    ));
                } else if !mention.sure {
                    why.push_str(&format!("; not sure: {}", mention.unsure));
                }
                let carrying = Carrying {
                    site: end(file, &site, capability.name.as_str()),
                    capability: capability.name.clone(),
                    title: capability.title.clone(),
                    callee: callee(file, &site),
                    shown: shown(file, &site),
                    only_in: requirement.only_in.clone(),
                    effects,
                    door: mention.door(),
                    origin: Origin::Table,
                    package: None,
                    via: Vec::new(),
                    sure,
                    certain: true,
                    holds: sure,
                    why,
                    sanctioned: ways.clone(),
                    unrecorded_package: None,
                    unconfirmed: None,
                    mention: Some(mention.kind),
                };
                found.push((
                    mention.bytes.start,
                    broken(requirement, file, &site, carrying),
                ));
            }
            found.sort_by_key(|(start, _)| *start);
            // Two such calls in one function are two breaks, each known
            // by its turn.
            let mut seen: Vec<String> = Vec::new();
            // Of a file held though a name alone would leave it out:
            // why it is held, and how an owner opens it.
            let reached = holding.left.judged(&file.path).map(|by| {
                let what = match holding.left.named(&file.path) {
                    Some(named) if !holding.left.is_test(&file.path) => format!("under {named}"),
                    _ => "a test file".to_string(),
                };
                format!(
                    "; {} is {what}, which drift leaves out unless the folder's own code reaches \
                     it, and {by} does: do it the sanctioned way, or an owner lists the file under \
                     ignore in .drift/flow.toml and seals it",
                    file.path
                )
            });
            for (_, mut one) in found {
                if let (Some(reached), Breaks::Capability(carrying)) = (&reached, &mut one.breaks) {
                    carrying.why.push_str(reached);
                }
                let said = one.fingerprint.clone();
                let turn = seen.iter().filter(|had| **had == said).count();
                seen.push(said.clone());
                let said = if turn == 0 {
                    said
                } else {
                    format!("{said}\n#{turn}")
                };
                one.fingerprint = format!("{:016x}", crate::review::fnv(&said));
                checked.broken.push(one);
            }
        }
    }
    checked
}

/// Where `site` of `file` is, as the end of a path says a place.
pub(crate) fn end(file: &File, site: &Site, capability: &str) -> End {
    let within = enclosing(file, site);
    let innermost = within.last().copied();
    let (text, indent) = if site.text.is_empty() {
        let line = file
            .facts
            .text
            .split('\n')
            .nth(site.at.line as usize)
            .unwrap_or_default();
        (crate::shown(line), crate::indent(line))
    } else {
        (site.text.clone(), site.indent)
    };
    End {
        rule: capability.to_string(),
        kind: "capability".to_string(),
        file: file.path.clone(),
        function: innermost.map(|function| function.name.clone()),
        function_at: innermost.map(|function| function.at),
        at: site.at,
        text,
        indent,
    }
}

/// The break of `requirement` that `carrying` is, at `site` of `file`,
/// known by what it is and not where (its turn is added after).
pub(crate) fn broken(
    requirement: &Requirement,
    file: &File,
    site: &Site,
    carrying: Carrying,
) -> Broken {
    let names: Vec<&str> = enclosing(file, site)
        .iter()
        .map(|function| function.name.as_str())
        .collect();
    // A mention is known apart from a call of the same door, so
    // that one beside the other moves neither's turn.
    let known_by = format!(
        "capability\n{}\n{}\n{}\n{}\n{}{}",
        requirement.name,
        carrying.capability,
        file.path,
        names.join("/"),
        carrying.callee,
        carrying
            .mention
            .map_or_else(String::new, |kind| format!("\nmention {}", kind.word()))
    );
    Broken {
        requirement: requirement.name.clone(),
        through: None,
        message: requirement.message.clone(),
        // The text it is made of: made a number once its turn is known.
        fingerprint: known_by,
        also: Vec::new(),
        by: By::Call,
        uncertain: !carrying.holds,
        breaks: Breaks::Capability(Box::new(carrying)),
    }
}

/// `mention` as effect sites, one an effect of what it names: what
/// says which capabilities it carries, as a call of the door would
/// ([`Capabilities::carried`]).
pub(crate) fn mention_sites(mention: &Mention) -> Vec<EffectSite> {
    mention
        .effects
        .iter()
        .map(|effect| EffectSite {
            effect: effect.clone(),
            module: mention.module.clone(),
            name: mention.name.clone(),
            bytes: mention.bytes.clone(),
            at: mention.at,
            text: mention.text.clone(),
            indent: mention.indent,
            sure: mention.sure,
            how: if mention.module.is_empty() {
                crate::EffectHow::Global
            } else {
                crate::EffectHow::Import
            },
            call: false,
            native: false,
            origin: Origin::Table,
            certain: true,
            inside: false,
            confirmed: false,
        })
        .collect()
}

/// Why a mention breaks a requirement over the capability called
/// `title`, in words: what is named, what is done with it, and the
/// effects of it that carry the capability.
fn mention_why(mention: &Mention, effects: &[String], title: &str) -> String {
    let door = mention.door();
    let reach = effects.join(", ");
    let held = held_said(mention, effects);
    let holds = if held.is_empty() {
        format!("it holds the runtime's doors that reach {reach}")
    } else {
        format!("it holds the runtime's doors that reach {reach} ({held})")
    };
    match mention.kind {
        MentionKind::Door => format!(
            "{door} is named here and not called: a door of the runtime that reaches {reach}, \
             handed on as a value where drift cannot follow it"
        ),
        MentionKind::Holder => format!(
            "{door} is handed on here as a value: {holds}, and drift cannot follow where it goes"
        ),
        MentionKind::Member => format!(
            "{door} is handed on here as a value: {holds}, and drift cannot follow where it goes"
        ),
        MentionKind::Made => format!(
            "{door} is made here: a type of the runtime whose methods are its doors that reach \
             {reach} ({held})"
        ),
        MentionKind::Imported => format!(
            "{door} is imported here by name and used nowhere in this file: a door of the \
             runtime that reaches {reach}, there for whatever imports it from this file"
        ),
        MentionKind::Loaded => format!(
            "{door} is taken in here by a call of {}: {holds}, and drift cannot follow where \
             it goes",
            mention.by
        ),
        MentionKind::Hidden if mention.by == "run" => format!(
            "{door} runs text as code here: drift cannot read what it runs, which may be {title}"
        ),
        MentionKind::Hidden => format!(
            "{door} takes a module in here by a name worked out as the program runs: drift \
             cannot tell which, and it may hold the doors of {title}"
        ),
    }
}

/// What a call that would hold once confirmed says of it: that drift
/// read it, nobody confirmed it, and what to run.
fn awaiting_said(unconfirmed: &Unconfirmed) -> String {
    let what = if unconfirmed.effects.is_empty() {
        format!(
            "what it reaches is confirmed of {}, and .drift/effects.lock does not record the \
             name called",
            unconfirmed.package
        )
    } else if unconfirmed.recorded {
        format!(
            "drift read it, and no person confirmed {} of {} in .drift/effects.lock",
            unconfirmed.effects.join(", "),
            unconfirmed.package
        )
    } else {
        format!(
            "drift read it where the package is installed, and .drift/effects.lock neither \
             records nor confirms {} of {}",
            unconfirmed.effects.join(", "),
            unconfirmed.package
        )
    };
    format!(
        "; not confirmed: {what}, so it does not block until a person confirms it ({})",
        unconfirmed.command
    )
}

/// Why a call carries a capability, in words: the door and the
/// effects, and how what the door does is known.
#[allow(clippy::too_many_arguments)]
fn why(
    door: &str,
    effects: &[String],
    site: &EffectSite,
    used: Option<&crate::Used>,
    via: &[String],
    sure: bool,
    certain: bool,
    own: bool,
) -> String {
    let mut said = format!("{door} reaches {}", effects.join(", "));
    let from = match site.origin {
        Origin::Table if site.module.is_empty() => "one of the language's own doors".to_string(),
        Origin::Table => "a door of the runtime".to_string(),
        origin => {
            let mut from = String::new();
            if let Some(used) = used {
                from.push_str(&used.name);
                if let Some(version) = &used.version {
                    from.push(' ');
                    from.push_str(version);
                }
                from.push_str(", ");
            }
            from.push_str(origin.word());
            if !via.is_empty() {
                from.push_str("; through ");
                from.push_str(&via.join(", "));
            }
            from
        }
    };
    said.push_str(&format!(" ({from})"));
    if own {
        said.push_str(&format!(
            "; but {} is a file of this folder's, not the door",
            package(&site.module)
        ));
    } else if !sure {
        said.push_str("; the call is not sure to be of it");
    } else if !certain && site.inside && site.origin != Origin::Declared {
        said.push_str(
            "; used inside, not handed out: the package reads it for itself (a switch of its \
             own) and does not hand it out of the name, so it is not configuration and never \
             holds",
        );
    } else if !certain && site.origin == Origin::Lock {
        said.push_str(
            "; by a method's name inside the package, as .drift/effects.lock records it \
             (certain = false): a guess, not sure until a person declares it",
        );
    } else if !certain && site.origin != Origin::Declared {
        said.push_str(
            "; by a method's name inside the package, and read only where it is installed: \
             a guess, not sure until a person declares it in .drift/effects.lock",
        );
    }
    said
}
