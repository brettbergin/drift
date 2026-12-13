//! Holding paths to what a folder requires of them.
//!
//! A requirement is about the paths from some sources to some sinks:
//! that each passes a place marked as being for something (a check of
//! a login, an escape), or, if it names no mark, that there are none.
//! A path passes a mark when, in a function it goes through, it leaves
//! that function (or reaches its sink there) by what is written after
//! the mark begins. A mark of all of a function is passed by every
//! path through it.
//!
//! The paths that break a requirement are looked for as they are, not
//! picked out of what a look found: ways that pass the mark are not
//! taken, so a way that does not is found however many shorter ones
//! do. By call, the usual, a check on the way is passed whether or not
//! it checks the data. By value, a mark that is a call is passed only
//! by what it made (`crate::value`).
//!
//! A requirement with no sources is about every call of its sinks:
//! each is to be handed what passed the mark (`crate::every`).
//!
//! A requirement can be about where calls are instead (Only Here,
//! `crate::only`): each call of a mark it names made outside the places
//! it lists breaks it, at the call, whatever reaches it.

use serde::Serialize;

use crate::every::every_write;
use crate::graph::{End, paths_guarded, paths_sealed, tied};
use crate::value::sealed;
use crate::{Bounds, By, File, Known, Path, Place, Requirement, names_rule};

/// What breaks a requirement: a path, or a call made where it may not
/// be.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Breaks {
    /// A path that does not pass the mark, or that may not go at all.
    Path(Path),
    /// A call of a mark made outside every place it may be (Only Here).
    Call {
        /// Where the call is, as the end of a path says a place.
        site: End,
        /// The marks the requirement is about, as it names them.
        calls: String,
        /// What is called, as it is written: `Fernet`, `AES.new`.
        callee: String,
        /// What is called with what it is sent to, to show: Ruby's
        /// `OpenSSL::Cipher.new`, whose `callee` is `new`. The
        /// fingerprint is made of `callee`, not of this.
        shown: String,
        /// The places it may be made, as the requirement lists them.
        only_in: Vec<String>,
    },
    /// A call that carries a capability across the folder's edge
    /// outside every place it may be done (`crate::held`).
    Capability(Box<crate::held::Carrying>),
    /// A package a manifest of the folder lists that its effects lock
    /// does not record (`crate::manifests`): at its line in the
    /// manifest.
    Package(Box<crate::manifests::NewPackage>),
    /// A place a requirement seals that is not as it was when an owner
    /// sealed it (`crate::sealed`): at what is there now.
    Way(Box<crate::sealed::SealedWay>),
    /// A package imported where it may not be (`crate::imports`): at
    /// the import.
    Import(Box<crate::imports::ImportBreak>),
}

/// What breaks a requirement, and where.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Broken {
    /// The requirement's name.
    pub requirement: String,
    /// The marks it says a path is to pass, if any.
    pub through: Option<String>,
    /// What it says to say where it is broken, if it says.
    pub message: Option<String>,
    /// What it is known by from one check to the next: the requirement
    /// and the path's fingerprint, or, for a call, the requirement, the
    /// mark, the file, the functions it is in, and what is called. Not
    /// where any of it is, so that it stays the same while lines move.
    pub fingerprint: String,
    /// What else it was known by: a call of a family the packs once
    /// listed, by each other rule of that family in its language
    /// (`crate::families`). What was accepted under any of these is
    /// accepted. Empty for everything else.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// What breaks it. For a requirement with no sources, a path whose
    /// source is where what the sink is handed is from, with no rule.
    pub breaks: Breaks,
    /// Whether the mark was to be passed by call or by value.
    pub by: By,
    /// Whether drift could not tell what the sink is handed (a field
    /// of an object, a name from elsewhere): it may be fine.
    pub uncertain: bool,
}

impl Broken {
    /// Whether it is known by `fingerprint`: its own, or one of `also`.
    #[must_use]
    pub fn known_by(&self, fingerprint: &str) -> bool {
        self.fingerprint == fingerprint || self.also.iter().any(|also| also == fingerprint)
    }

    /// The path that breaks it, if a path does.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match &self.breaks {
            Breaks::Path(path) => Some(path),
            Breaks::Call { .. }
            | Breaks::Capability(_)
            | Breaks::Package(_)
            | Breaks::Import(_)
            | Breaks::Way(_) => None,
        }
    }

    /// Where it is broken: a path's sink, or the call.
    #[must_use]
    pub fn place(&self) -> &End {
        match &self.breaks {
            Breaks::Path(path) => &path.sink,
            Breaks::Call { site, .. } => site,
            Breaks::Capability(carrying) => &carrying.site,
            Breaks::Package(package) => &package.site,
            Breaks::Way(way) => &way.site,
            Breaks::Import(import) => &import.site,
        }
    }

    /// The file it is broken in, and where.
    #[must_use]
    pub fn at(&self) -> (&str, Place) {
        let place = self.place();
        (&place.file, place.at)
    }

    /// What to say at the place it is broken: the requirement's
    /// message, or where the path comes from and what it did not pass,
    /// or what is called and where it may be.
    #[must_use]
    pub fn said(&self) -> String {
        if let Breaks::Package(package) = &self.breaks {
            return package.said();
        }
        // What a requirement's message says is about calls made
        // elsewhere: a sealed place says what changed, and how it is
        // sealed again.
        if let Breaks::Way(way) = &self.breaks {
            return format!("{}: {}", self.requirement, way.said());
        }
        if let Breaks::Import(import) = &self.breaks {
            return import.said();
        }
        if let Breaks::Capability(carrying) = &self.breaks
            && let Some(package) = carrying.unrecorded()
        {
            return format!(
                "{}: unrecorded package {package}: run drift capabilities sync",
                self.requirement
            );
        }
        // Before the requirement's own message, which says what to
        // do about a call that is the capability: this one may be.
        if let Breaks::Capability(carrying) = &self.breaks
            && carrying.may()
        {
            return format!(
                "{}: {} may be {} here, outside {}: drift cannot tell",
                self.requirement,
                carrying.shown,
                carrying.capability,
                carrying.only_in.join(" and ")
            );
        }
        if let Some(message) = &self.message {
            return format!("{}: {message}", self.requirement);
        }
        let path = match &self.breaks {
            Breaks::Path(path) => path,
            Breaks::Call { shown, only_in, .. } => {
                return format!(
                    "{}: {shown} is called here, outside {}",
                    self.requirement,
                    only_in.join(" and ")
                );
            }
            Breaks::Package(package) => return package.said(),
            Breaks::Way(way) => return format!("{}: {}", self.requirement, way.said()),
            Breaks::Import(import) => return import.said(),
            Breaks::Capability(carrying) => {
                return format!(
                    "{}: {} is {} here, outside {}",
                    self.requirement,
                    carrying.shown,
                    carrying.capability,
                    carrying.only_in.join(" and ")
                );
            }
        };
        let source = &path.source;
        let not = match (&self.through, self.by) {
            (Some(through), By::Value) => format!(", not as what {through} made"),
            (Some(through), By::Call) => format!(", passing no {through}"),
            (None, _) => ", not written out".to_string(),
        };
        if source.rule.is_empty() {
            if self.uncertain {
                return match &self.through {
                    Some(through) => format!(
                        "{}: drift cannot tell whether what is handed here passed {through}",
                        self.requirement
                    ),
                    None => format!(
                        "{}: drift cannot tell whether what is handed here is written out",
                        self.requirement
                    ),
                };
            }
            let by_calls = if path.hops.is_empty() {
                ""
            } else {
                " by calls"
            };
            return format!(
                "{}: handed here from {}:{}{by_calls}{not}",
                self.requirement,
                source.file,
                source.at.line + 1
            );
        }
        let from = format!(
            "{}: {} at {}:{} reaches here by calls",
            self.requirement,
            source.rule,
            source.file,
            source.at.line + 1
        );
        match (&self.through, self.by) {
            (Some(_), _) => format!("{from}{not}"),
            (None, _) => from,
        }
    }
}

/// What holding paths to requirements found.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Checked {
    /// What breaks them, requirement by requirement: paths the
    /// shortest first in each, calls in the order of the files.
    pub broken: Vec<Broken>,
    /// Whether looking stopped at a bound, so that there may be more.
    pub truncated: bool,
    /// What was wrong.
    pub problems: Vec<String>,
}

/// The paths through `files`, within `bounds`, that break each of
/// `requirements`, and the calls made outside where one says they may
/// be; the calls `known` is about taken to reach what a
/// language server said they do.
#[must_use]
pub fn check(
    files: &[File],
    requirements: &[Requirement],
    bounds: &Bounds,
    known: &[Known],
) -> Checked {
    let mut checked = Checked::default();
    let summaries = std::cell::OnceCell::new();
    for requirement in requirements {
        // Where a capability is done is `crate::held`'s to say: it
        // needs the capabilities and the folder's packages.
        if requirement.capability.is_some() {
            continue;
        }
        if requirement.calls.is_some() {
            checked
                .broken
                .extend(
                    crate::only::outside(files, requirement)
                        .into_iter()
                        .map(|outside| Broken {
                            requirement: requirement.name.clone(),
                            through: None,
                            message: requirement.message.clone(),
                            fingerprint: outside.fingerprint,
                            also: outside.also,
                            by: By::Call,
                            uncertain: outside.uncertain,
                            breaks: Breaks::Call {
                                site: outside.site,
                                calls: requirement.calls.clone().unwrap_or_default(),
                                callee: outside.callee,
                                shown: outside.shown,
                                only_in: requirement.only_in.clone(),
                            },
                        }),
                );
            continue;
        }
        let kept: Vec<File> = files
            .iter()
            .map(|file| {
                let mut file = file.clone();
                let facts = &mut file.facts;
                // With no `from`, every source is kept: what one reads is
                // from outside, and was made by no mark.
                facts.sources.retain(|site| {
                    requirement.from.is_empty()
                        || names_rule(&requirement.from, &site.rule, &site.kind)
                });
                facts
                    .sinks
                    .retain(|site| names_rule(&requirement.to, &site.rule, &site.kind));
                match &requirement.through {
                    Some(through) => facts
                        .marks
                        .retain(|site| names_rule(through, &site.rule, &site.kind)),
                    None => facts.marks.clear(),
                }
                file
            })
            .collect();
        if kept.iter().all(|file| file.facts.sinks.is_empty()) {
            continue;
        }
        let broken = |path: Path, uncertain: bool| Broken {
            requirement: requirement.name.clone(),
            through: requirement.through.clone(),
            message: requirement.message.clone(),
            fingerprint: format!(
                "{:016x}",
                crate::review::fnv(&format!("{}\n{}", requirement.name, path.fingerprint))
            ),
            also: Vec::new(),
            uncertain: uncertain || crate::evidence::possible(&path),
            breaks: Breaks::Path(path),
            by: requirement.by,
        };
        if requirement.from.is_empty() {
            // Every call of the sinks: a sink tied to one definition is
            // one only where its call is to that.
            let mut kept = tied(&kept, bounds, known).unwrap_or(kept);
            let mut unknown = crate::secure::Unknown::new();
            if let Some((defined, symbol)) = &requirement.secure {
                let all = summaries.get_or_init(|| crate::summaries(files, known, bounds));
                checked.truncated |= all.truncated;
                unknown = crate::secure::resolve(&mut kept, all, defined, symbol, &mut checked);
            }
            let made = sealed(&kept, bounds, known, requirement.by == By::Call);
            let (written, truncated) =
                every_write(&made.files, &kept, &made.spans, bounds, known, &unknown);
            checked.truncated |= truncated;
            let from = checked.broken.len();
            checked.broken.extend(
                written
                    .into_iter()
                    .map(|written| broken(written.path, written.uncertain)),
            );
            turned_unsure(&mut checked.broken[from..], &requirement.name);
            continue;
        }
        if kept.iter().all(|file| file.facts.sources.is_empty()) {
            continue;
        }
        let found = match requirement.by {
            By::Call => paths_guarded(&kept, bounds, known, true),
            By::Value => {
                let made = sealed(&kept, bounds, known, false);
                paths_sealed(&made.files, bounds, known, true, &made.spans)
            }
        };
        checked.truncated |= found.truncated;
        checked
            .broken
            .extend(found.paths.into_iter().map(|path| broken(path, false)));
    }
    checked
}

/// Gives each write drift cannot tell of after the first that is known
/// as another (`breaks`, one requirement's, in their order) its turn,
/// as a call of Only Here has its turn among such calls in one
/// function (`crate::only`): two such writes in one function are two
/// breaks, and a second is new. A write that blocks is known as it
/// always was, and is at most one of its kind (`every_write` keeps one
/// of a fingerprint); a write not sure of beside it is turned after it.
fn turned_unsure(breaks: &mut [Broken], requirement: &str) {
    let blocking: std::collections::HashSet<String> = breaks
        .iter()
        .filter(|one| !one.uncertain)
        .map(|one| one.fingerprint.clone())
        .collect();
    let mut seen: Vec<String> = Vec::new();
    for one in breaks.iter_mut().filter(|one| one.uncertain) {
        let Breaks::Path(path) = &one.breaks else {
            continue;
        };
        let turn = seen.iter().filter(|had| **had == one.fingerprint).count()
            + usize::from(blocking.contains(&one.fingerprint));
        seen.push(one.fingerprint.clone());
        if turn > 0 {
            one.fingerprint = format!(
                "{:016x}",
                crate::review::fnv(&format!("{requirement}\n{}\n#{turn}", path.fingerprint))
            );
        }
    }
}
