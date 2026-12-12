//! Ways: how a folder does each capability today, and the census
//! over capabilities.
//!
//! A **way** of a capability ([`CapabilityWay`]) is a function of the
//! folder's, or the top of a file, that has a site carrying the
//! capability itself: its own call of a door, not one it reaches
//! through the functions it calls. It is where the folder's code
//! crosses its edge for that kind of work. What it goes through is its
//! **via**: the package the door is of (`urllib` of
//! `urllib.request.urlopen`), with the language and where the door
//! comes from ([`ViaFrom`]). A call of a name of a package the folder
//! imports, which was read where it is installed or is in the
//! folder's effects lock ([`crate::Packages`]), is a site as a call
//! of one of the runtime's doors is: its way goes through that
//! package ([`ViaFrom::Package`]), by its name, with its version
//! where one is known. A function that crosses through two
//! packages is two ways, one in each group. A capability a person
//! pointed at ([`crate::Capability::functions`]) has the functions
//! listed as its ways, whatever they do.
//!
//! Each way says its own sites, how many calls there are of it and
//! from how many files ([`crate::Summaries::callers`]), and its
//! **users**: every function that reaches it through any number of
//! calls ([`crate::Summaries::users`]), which is how far it has spread
//! and what would have to change if another way were chosen.
//!
//! [`capability_census`] says each capability with a way in the
//! folder, ranked by **spread**: the ways drift is sure of (most
//! first), then how many things they go through, then how many files,
//! then every way; the quiet capabilities after all the others. Inside
//! one, the sanctioned ways come first, then the ways with a sure
//! site by how many files call each surely, then by how many sure
//! calls there are of each, and last the ways none of whose sites is
//! sure. Nothing here blocks anything.
//!
//! A site is counted as sure (`sure_sites`, `ways_sure`) where it
//! holds ([`crate::EffectSite::holds`]): it is sure to be the door,
//! and what the door does is a door of a pack's table, declared by a
//! person, or recorded in the folder's effects lock as worked out with
//! no link by a name alone and confirmed there by a person. So a way
//! through a package drift read, now or as the lock records it, is
//! said and not counted as sure until a person confirms what it
//! reaches; one worked out through a link by name is never counted,
//! confirmed or not; declared, it is. A site
//! whose door's package is a file of the folder's own is never
//! counted ([`crate::Summaries::folders_own`]).
//!
//! What a folder says to leave out ([`Left`]: `ignore` in its
//! `.drift/flow.toml`, and code that is someone else's kept in the
//! folder) is no way and is counted nowhere here. It is still read,
//! still followed by a look, and still checked by a requirement.
//!
//! It is a query over what summaries hold: no file is read again.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;

use crate::capability::Capabilities;
use crate::census::WayKind;
use crate::graph::File;
use crate::left::Left;
use crate::only::written_in;
use crate::packages::Packages;
use crate::summary::{Scope, Summaries, Users, package};
use crate::{EffectSite, Origin, Place};

/// The most of a way's own sites that are listed: the count is of all
/// of them.
const MOST_SITES: usize = 5;

/// Where what a way goes through comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ViaFrom {
    /// One of the language's own names: `open`, `print`, `fetch`.
    Own,
    /// A module of the language's runtime or standard library.
    Runtime,
    /// A compiled package the boundary table names as a door itself
    /// (`psycopg2`): it cannot be read.
    Native,
    /// A package the folder imports, by what was read of it where
    /// it is installed or by the folder's effects lock
    /// ([`crate::Packages`]).
    Package,
    /// Nothing: a person pointed at the function.
    Pointed,
}

impl ViaFrom {
    /// How it is written out.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Runtime => "runtime",
            Self::Native => "native",
            Self::Package => "package",
            Self::Pointed => "pointed",
        }
    }
}

/// One of a way's own sites.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WaySite {
    /// The effect.
    pub effect: String,
    /// The door's module. Empty for one of the language's own names.
    pub module: String,
    /// The door's name in it.
    pub name: String,
    /// Where it is.
    pub at: Place,
    /// Its line, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// Whether it is a call, and not a mention.
    pub call: bool,
    /// Whether the door is a package that cannot be read.
    pub native: bool,
    /// Whether it is sure to be the door.
    pub sure: bool,
    /// Where the door comes from. Not written out for a door of a
    /// pack's table, which is as it always was.
    #[serde(skip_serializing_if = "from_table")]
    pub origin: Origin,
    /// Of a name of a package: whether what the package does behind
    /// it was worked out with no link by a name alone. Not written
    /// out for a door of a pack's table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certain: Option<bool>,
    /// Of a name of a package: what it reads of the environment the
    /// package uses inside and does not hand out of the name
    /// (docs/flow.md, "Handed out"). Written out only where so.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
    /// Of a name of a package: whether the site counts as sure
    /// ([`crate::EffectSite::holds`]): `sure`, and declared by a
    /// person, or `certain` and confirmed by a person in the lock.
    /// What drift read alone never counts. A door of a pack's table
    /// counts where it is `sure`, and this is not written out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holds: Option<bool>,
    /// Of a name of a package: whether a person confirmed, in the
    /// lock, the effect it reaches (docs/capabilities.md,
    /// "Confirmed"). Written out only where so.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
    /// Of a name of a package: the package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<WayPackage>,
}

fn from_table(origin: &Origin) -> bool {
    *origin == Origin::Table
}

/// The package a way goes through.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WayPackage {
    /// The name it is imported by.
    pub name: String,
    /// Its version, where one is known.
    pub version: Option<String>,
    /// How it is known: `lock`, `declared`, `read`, or `unknown`.
    pub how: String,
}

/// One way a folder does a capability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CapabilityWay {
    /// Whether calls elsewhere in the folder are worked out to be to
    /// it (a wrapper), or it is a use where it stands.
    pub kind: WayKind,
    /// The function, with what it is written in (`Vault.seal`). None
    /// for the top of a file.
    pub function: Option<String>,
    /// The file it is in, from the folder.
    pub file: String,
    /// The place as `sanctioned` and a requirement's `only_in` write
    /// it: `file::function`, or the file for the top of one.
    pub place: String,
    /// Where the function's name is. None for the top of a file.
    pub at: Option<Place>,
    /// What it goes through: the package its doors are of. Empty for
    /// the language's own names, and for a function pointed at.
    pub via: String,
    /// The language its file is of, by its family (`javascript` for
    /// TypeScript too).
    pub language: String,
    /// Where what it goes through comes from.
    pub from: ViaFrom,
    /// The version of the package it goes through, where it goes
    /// through one whose version is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The effects of its sites, by name.
    pub effects: Vec<String>,
    /// How many sites of the capability it has itself, through this.
    pub sites: usize,
    /// How many of them are sure and hold
    /// ([`crate::EffectSite::holds`]).
    pub sure_sites: usize,
    /// Whether every one of them is: a function pointed at, which has
    /// none, is what a person said.
    pub sure: bool,
    /// The first few of them.
    pub shown: Vec<WaySite>,
    /// How many calls there are of it elsewhere in the folder.
    pub callers: usize,
    /// How many of those are not sure to be to it.
    pub unsure_callers: usize,
    /// How many files those calls are in.
    pub caller_files: usize,
    /// How many files have a call of it that is sure: what its ways
    /// are ordered by first.
    #[serde(skip)]
    pub sure_caller_files: usize,
    /// How many functions (and tops of files) reach it through any
    /// number of calls.
    pub users: usize,
    /// How many of those only through a call that is not sure.
    pub unsure_users: usize,
    /// How many files they are in.
    pub user_files: usize,
    /// Whether the folder says it is a sanctioned way.
    pub sanctioned: bool,
    /// Whether it is one of the functions a person pointed at.
    pub pointed: bool,
    /// The place it is, among the summaries it was worked out from.
    #[serde(skip)]
    pub scope: Scope,
}

impl CapabilityWay {
    /// Whether it has sites and none of them is sure.
    #[must_use]
    pub fn unsure_only(&self) -> bool {
        self.sites > 0 && self.sure_sites == 0
    }
}

/// The ways of one capability that go through one thing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ViaGroup {
    /// The package. Empty for the language's own names, and for
    /// functions pointed at.
    pub via: String,
    /// The language.
    pub language: String,
    /// Where it comes from.
    pub from: ViaFrom,
    /// The package's version, where it is a package whose version is
    /// known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// How many ways of the capability go through it, shown or not.
    pub total: usize,
    /// Those of them on this page.
    pub ways: Vec<CapabilityWay>,
}

/// Some of a capability's ways, grouped ([`CapabilityWays::page`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WaysPage {
    /// The ways, by what they go through, in the order of the first
    /// way of each.
    pub groups: Vec<ViaGroup>,
    /// How many ways come after these.
    pub more: usize,
}

/// One capability, and every way the folder does it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CapabilityWays {
    /// What rules call it.
    pub name: String,
    /// What a person calls it.
    pub title: String,
    /// What it is to do, after "one way to".
    pub does: String,
    /// The effects that tell it.
    pub effects: Vec<String>,
    /// The effects under those that do not.
    pub except: Vec<String>,
    /// Whether it is one a program does everywhere.
    pub quiet: bool,
    /// Whether the folder wrote it, or changed it.
    pub folder: bool,
    /// How many ways there are.
    pub ways_total: usize,
    /// How many of them have a sure site, or were pointed at.
    pub ways_sure: usize,
    /// How many things they go through.
    pub vias: usize,
    /// How many files they are in.
    pub files: usize,
    /// The ways the folder says are sanctioned, as it writes them.
    pub sanctioned: Vec<String>,
    /// Those of them that are no way of it in the folder today.
    pub sanctioned_missing: Vec<String>,
    /// Every way, in the order they are said.
    #[serde(skip)]
    pub ways: Vec<CapabilityWay>,
    /// How many places name one of its doors and do not call it
    /// ([`crate::Mention`]): a door handed on as a value, the module
    /// that holds its doors handed on, a type whose methods are its
    /// doors made. Each would break a requirement over it outside its
    /// places. Left out where there are none.
    #[serde(skip_serializing_if = "is_zero")]
    pub mentions: usize,
    /// How many of them are lookups, and so would block.
    #[serde(skip_serializing_if = "is_zero")]
    pub mentions_sure: usize,
    /// The first few of them, in the order of the files.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mentioned: Vec<MentionSeen>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // What serde calls it with.
fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// The most mentions a capability's census shows.
const MOST_MENTIONED: usize = 5;

/// A place that names a door of a capability and does not call it, as
/// a census shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MentionSeen {
    /// The file, from the folder.
    pub file: String,
    /// Where it is.
    pub at: Place,
    /// Its line, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// What kind of mention it is.
    pub kind: crate::MentionKind,
    /// What is named, written out from its module.
    pub door: String,
    /// Whether it is a lookup, and so would block outside the
    /// capability's places.
    pub sure: bool,
}

impl CapabilityWays {
    /// At most `limit` of the ways from the `offset`th, grouped by
    /// what they go through.
    #[must_use]
    pub fn page(&self, offset: usize, limit: usize) -> WaysPage {
        let key = |way: &CapabilityWay| (way.from, way.language.clone(), way.via.clone());
        let mut totals: HashMap<(ViaFrom, String, String), usize> = HashMap::new();
        for way in &self.ways {
            *totals.entry(key(way)).or_default() += 1;
        }
        let end = offset.saturating_add(limit).min(self.ways.len());
        let mut groups: Vec<ViaGroup> = Vec::new();
        for way in self.ways.get(offset..end).unwrap_or_default() {
            let at = groups.iter().position(|group| {
                (group.from, &group.language, &group.via) == (way.from, &way.language, &way.via)
            });
            let at = at.unwrap_or_else(|| {
                groups.push(ViaGroup {
                    via: way.via.clone(),
                    language: way.language.clone(),
                    from: way.from,
                    version: way.version.clone(),
                    total: totals[&key(way)],
                    ways: Vec::new(),
                });
                groups.len() - 1
            });
            groups[at].ways.push(way.clone());
        }
        WaysPage {
            groups,
            more: self.ways.len() - end,
        }
    }
}

/// How a folder does each capability today.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CapabilityCensus {
    /// Each capability with a way in the folder, ranked by spread, the
    /// quiet ones last.
    pub capabilities: Vec<CapabilityWays>,
    /// What a capability names that the folder does not have: a
    /// function pointed at that is not there.
    pub problems: Vec<String>,
}

/// What is gathered of one way before it is counted: its sites, as
/// which of its file's each is, whether sure to be the door, and
/// whether it holds.
#[derive(Default)]
struct Gathered {
    sites: Vec<(u32, bool, bool)>,
    pointed: bool,
}

/// What is counted of one place, whichever capabilities it is a way
/// of: what it is called, where its name is, the calls of it (and how
/// many are not sure), the files they are in, and who reaches it.
struct Counted {
    function: Option<String>,
    at: Option<Place>,
    callers: (usize, usize),
    caller_files: (usize, usize),
    users: Users,
}

/// The one function `place` (`file::function`) names in `files`.
pub(crate) fn pointed_at(files: &[File], all: &Summaries, place: &str) -> Option<Scope> {
    let (path, function) = place.split_once("::")?;
    let index = files.iter().position(|file| file.path == path.trim())?;
    let file = &files[index];
    let function = function.trim().replace("::", ".");
    let mut outer: Vec<&str> = function.split('.').map(str::trim).collect();
    let name = outer.pop()?;
    let mut found = file
        .facts
        .functions
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            if candidate.name != name {
                return false;
            }
            let written = written_in(&file.facts.text, candidate);
            written.len() >= outer.len() && written[written.len() - outer.len()..] == outer[..]
        });
    let (one, _) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    all.scope_of(index, Some(one))
}

/// Whether `entry`, a place a folder wrote, names the way at `file`
/// and `function`: the file, and the function by its whole name or the
/// end of it (`request` for `Client.request`).
fn names_way(entry: &str, file: &str, function: Option<&str>) -> bool {
    let (path, wanted) = match entry.split_once("::") {
        None => (entry.trim(), None),
        Some((path, wanted)) => (path.trim(), Some(wanted.trim().replace("::", "."))),
    };
    if path != file {
        return false;
    }
    match (wanted, function) {
        (None, None) => true,
        (Some(wanted), Some(function)) => {
            function == wanted
                || function
                    .strip_suffix(wanted.as_str())
                    .is_some_and(|before| before.ends_with('.'))
        }
        _ => false,
    }
}

/// What `scope` is called: its function with what it is written in,
/// and where its name is.
fn named(files: &[File], scope: Scope) -> (Option<String>, Option<Place>) {
    let Some(index) = scope.function else {
        return (None, None);
    };
    let file = &files[scope.file];
    let function = &file.facts.functions[index];
    let mut dotted = written_in(&file.facts.text, function);
    dotted.push(function.name.clone());
    (Some(dotted.join(".")), Some(function.at))
}

fn way_site(site: &EffectSite, sure: bool, holds: bool, packages: &Packages) -> WaySite {
    let of_package = site.origin != Origin::Table;
    WaySite {
        origin: site.origin,
        certain: of_package.then_some(site.certain),
        inside: site.inside,
        holds: of_package.then_some(holds),
        confirmed: site.confirmed,
        package: of_package
            .then(|| {
                packages
                    .owner(&site.module)
                    .or_else(|| packages.package(package(&site.module)))
            })
            .flatten()
            .map(|used| WayPackage {
                name: used.name.clone(),
                version: used.version.clone(),
                how: used.how.clone(),
            }),
        effect: site.effect.clone(),
        module: site.module.clone(),
        name: site.name.clone(),
        at: site.at,
        text: site.text.clone(),
        indent: site.indent,
        call: site.call,
        native: site.native,
        sure,
    }
}

/// How the folder read into `files`, whose summaries are `all`, does
/// each of `capabilities`: every way of each that has one.
#[must_use]
pub fn capability_census(
    files: &[File],
    all: &Summaries,
    capabilities: &Capabilities,
) -> CapabilityCensus {
    capability_census_of(
        files,
        all,
        capabilities,
        &Packages::default(),
        &Left::default(),
    )
}

/// As [`capability_census`], of a folder whose packages are
/// `packages` (already made sites of `files`:
/// [`crate::Packages::apply`]), leaving out what `left` says.
#[must_use]
pub fn capability_census_of(
    files: &[File],
    all: &Summaries,
    capabilities: &Capabilities,
    packages: &Packages,
    left: &Left,
) -> CapabilityCensus {
    let defined = capabilities.all();
    // For each capability, its ways by place and what they go through.
    type Key = (Scope, ViaFrom, String);
    let mut gathered: Vec<BTreeMap<Key, Gathered>> = Vec::new();
    gathered.resize_with(defined.len(), BTreeMap::new);
    // Which capabilities each site of a file carries, worked out once
    // for each file ([`Capabilities::carried`]: a call of a package's
    // name carries only the heaviest it fits).
    let mut carried: HashMap<usize, crate::CarriedBy> = HashMap::new();
    let mut left_in: HashMap<usize, crate::left::LeftIn> = HashMap::new();
    for scope in all.scopes() {
        let own = all.sites(scope);
        if own.is_empty() {
            continue;
        }
        // What the folder leaves out: a file, or what a Rust file
        // writes for its tests.
        let out = left_in.entry(scope.file).or_insert_with(|| {
            left.in_file(&files[scope.file].path, &files[scope.file].facts.text)
        });
        if out.all() {
            continue;
        }
        let effects = &files[scope.file].facts.effects;
        let of_file = carried
            .entry(scope.file)
            .or_insert_with(|| capabilities.carried(effects));
        for (index, _) in own {
            let site = &effects[*index as usize];
            if out.at(site.bytes.start) {
                continue;
            }
            let by = &of_file[*index as usize];
            if by.is_empty() {
                continue;
            }
            // Of a package read, its name, which may be a path (Go's)
            // or not what the call writes (Ruby's `Webby` of `webby`).
            let of_package = (site.origin != Origin::Table)
                .then(|| {
                    packages
                        .owner(&site.module)
                        .or_else(|| packages.package(package(&site.module)))
                })
                .flatten();
            let via = match of_package {
                Some(used) => used.name.as_str(),
                None => package(&site.module),
            };
            // Sure to be the door, and whether it counts: neither
            // where the folder has a file of the package's name.
            let folders_own = all.folders_own(scope.file, *index);
            let sure = site.sure && !folders_own;
            let holds = of_file.holds(effects, *index as usize) && !folders_own;
            let from = if site.origin != Origin::Table {
                ViaFrom::Package
            } else if site.native {
                ViaFrom::Native
            } else if via.is_empty() {
                ViaFrom::Own
            } else {
                ViaFrom::Runtime
            };
            for at in by.iter() {
                gathered[*at]
                    .entry((scope, from, via.to_string()))
                    .or_default()
                    .sites
                    .push((*index, sure, holds));
            }
        }
    }
    // The functions a person pointed at.
    let mut problems = Vec::new();
    for (at, capability) in defined.iter().enumerate() {
        for place in &capability.functions {
            let Some(scope) = pointed_at(files, all, place) else {
                problems.push(format!(
                    "the capability \"{}\" names {}, which is not one function of the folder's",
                    capability.name,
                    place.trim()
                ));
                continue;
            };
            let mut any = false;
            for ((had, _, _), way) in &mut gathered[at] {
                if *had == scope {
                    way.pointed = true;
                    any = true;
                }
            }
            if !any {
                gathered[at]
                    .entry((scope, ViaFrom::Pointed, String::new()))
                    .or_default()
                    .pointed = true;
            }
        }
    }
    // The places a capability's doors are named and not called, by
    // capability: what the folder leaves out is left out, as its
    // ways are.
    let mut mentioned: Vec<Vec<MentionSeen>> = vec![Vec::new(); defined.len()];
    for (index, file) in files.iter().enumerate() {
        if file.facts.mentions.is_empty() {
            continue;
        }
        let out = left_in
            .entry(index)
            .or_insert_with(|| left.in_file(&file.path, &file.facts.text));
        if out.all() {
            continue;
        }
        for mention in &file.facts.mentions {
            if out.at(mention.bytes.start) {
                continue;
            }
            let sites = crate::held::mention_sites(mention);
            let of = capabilities.carried(&sites);
            let by: BTreeSet<usize> = (0..sites.len())
                .flat_map(|site| of[site].iter().copied())
                .collect();
            for at in by {
                mentioned[at].push(MentionSeen {
                    file: file.path.clone(),
                    at: mention.at,
                    text: mention.text.clone(),
                    indent: mention.indent,
                    kind: mention.kind,
                    door: mention.door(),
                    sure: mention.sure,
                });
            }
        }
    }
    // A place is in several capabilities, and is counted once.
    let mut counted: HashMap<Scope, Counted> = HashMap::new();
    let mut found: Vec<(usize, CapabilityWays)> = Vec::new();
    for (at, (capability, gathered)) in defined.iter().zip(gathered).enumerate() {
        if gathered.is_empty() {
            continue;
        }
        let mut ways: Vec<CapabilityWay> = gathered
            .into_iter()
            .map(|((scope, from, via), way)| {
                let Counted {
                    function,
                    at: name_at,
                    callers,
                    caller_files,
                    users,
                } = counted.entry(scope).or_insert_with(|| {
                    let (function, at) = named(files, scope);
                    let callers = all.callers(scope);
                    let (caller_files, users) = if callers.0 == 0 {
                        ((0, 0), Users::default())
                    } else {
                        (all.caller_files(scope), all.users(scope))
                    };
                    Counted {
                        function,
                        at,
                        callers,
                        caller_files,
                        users,
                    }
                });
                let file = &files[scope.file];
                let place = match function {
                    Some(function) => format!("{}::{function}", file.path),
                    None => file.path.clone(),
                };
                let sure_sites = way.sites.iter().filter(|(_, _, holds)| *holds).count();
                let version = (from == ViaFrom::Package)
                    .then(|| packages.package(&via))
                    .flatten()
                    .and_then(|used| used.version.clone());
                let effects: BTreeSet<&str> = way
                    .sites
                    .iter()
                    .map(|(index, _, _)| file.facts.effects[*index as usize].effect.as_str())
                    .collect();
                CapabilityWay {
                    kind: if callers.0 > 0 {
                        WayKind::Wrapper
                    } else {
                        WayKind::Direct
                    },
                    sanctioned: capability
                        .sanctioned
                        .iter()
                        .any(|entry| names_way(entry, &file.path, function.as_deref())),
                    function: function.clone(),
                    file: file.path.clone(),
                    place,
                    at: *name_at,
                    via,
                    language: file.family.clone(),
                    from,
                    version,
                    effects: effects.into_iter().map(str::to_string).collect(),
                    sites: way.sites.len(),
                    sure_sites,
                    sure: sure_sites == way.sites.len(),
                    shown: way
                        .sites
                        .iter()
                        .take(MOST_SITES)
                        .map(|(index, sure, holds)| {
                            way_site(
                                &file.facts.effects[*index as usize],
                                *sure,
                                *holds,
                                packages,
                            )
                        })
                        .collect(),
                    callers: callers.0,
                    unsure_callers: callers.1,
                    caller_files: caller_files.0,
                    sure_caller_files: caller_files.1,
                    users: users.users,
                    unsure_users: users.unsure,
                    user_files: users.files,
                    pointed: way.pointed,
                    scope,
                }
            })
            .collect();
        // Tooling folders are listed last, after the program's own.
        ways.sort_by(|a, b| {
            (!a.sanctioned, left.listed_last(&a.file), a.unsure_only())
                .cmp(&(!b.sanctioned, left.listed_last(&b.file), b.unsure_only()))
                .then_with(|| b.sure_caller_files.cmp(&a.sure_caller_files))
                .then_with(|| (b.callers - b.unsure_callers).cmp(&(a.callers - a.unsure_callers)))
                .then_with(|| b.callers.cmp(&a.callers))
                .then_with(|| b.users.cmp(&a.users))
                .then_with(|| b.sites.cmp(&a.sites))
                .then_with(|| a.file.cmp(&b.file))
                .then_with(|| a.scope.cmp(&b.scope))
                .then_with(|| (a.from, &a.via).cmp(&(b.from, &b.via)))
        });
        let vias: BTreeSet<(ViaFrom, &str, &str)> = ways
            .iter()
            .map(|way| (way.from, way.language.as_str(), way.via.as_str()))
            .collect();
        let in_files: BTreeSet<&str> = ways.iter().map(|way| way.file.as_str()).collect();
        let sanctioned_missing = capability
            .sanctioned
            .iter()
            .filter(|entry| {
                !ways
                    .iter()
                    .any(|way| names_way(entry, &way.file, way.function.as_deref()))
            })
            .map(|entry| entry.trim().to_string())
            .collect();
        found.push((
            at,
            CapabilityWays {
                name: capability.name.clone(),
                title: capability.title.clone(),
                does: capability.does.clone(),
                effects: capability.effects.clone(),
                except: capability.except.clone(),
                quiet: capability.quiet,
                folder: capability.folder,
                ways_total: ways.len(),
                ways_sure: ways.iter().filter(|way| !way.unsure_only()).count(),
                vias: vias.len(),
                files: in_files.len(),
                sanctioned: capability.sanctioned.clone(),
                sanctioned_missing,
                ways,
                mentions: mentioned[at].len(),
                mentions_sure: mentioned[at].iter().filter(|seen| seen.sure).count(),
                mentioned: mentioned[at].iter().take(MOST_MENTIONED).cloned().collect(),
            },
        ));
    }
    found.sort_by(|(at, a), (bt, b)| {
        a.quiet
            .cmp(&b.quiet)
            .then_with(|| b.ways_sure.cmp(&a.ways_sure))
            .then_with(|| b.vias.cmp(&a.vias))
            .then_with(|| b.files.cmp(&a.files))
            .then_with(|| b.ways_total.cmp(&a.ways_total))
            .then_with(|| at.cmp(bt))
    });
    CapabilityCensus {
        capabilities: found.into_iter().map(|(_, found)| found).collect(),
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_a_folder_wrote_names_a_way_by_its_file_and_the_end_of_its_name() {
        assert!(names_way("a.py::get", "a.py", Some("get")));
        assert!(names_way("a.py::get", "a.py", Some("Client.get")));
        assert!(names_way("a.py::Client.get", "a.py", Some("Client.get")));
        assert!(!names_way("a.py::get", "a.py", Some("forget")));
        assert!(!names_way("a.py::get", "b.py", Some("get")));
        assert!(names_way("a.py", "a.py", None));
        assert!(!names_way("a.py", "a.py", Some("get")));
        assert!(!names_way("a.py::get", "a.py", None));
    }
}
