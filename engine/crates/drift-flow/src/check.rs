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
//! do. It is still by calls and not by values, as every path is: a
//! check on the way is passed whether or not it checks the data.
//!
//! A requirement can be about where calls are instead (Only Here,
//! `crate::only`): each call of a mark it names made outside the places
//! it lists breaks it, at the call, whatever reaches it.

use serde::Serialize;

use crate::graph::{End, paths_guarded};
use crate::{Bounds, File, Known, Path, Place, Requirement, names_rule};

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
        /// The places it may be made, as the requirement lists them.
        only_in: Vec<String>,
    },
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
    /// What breaks it.
    pub breaks: Breaks,
}

impl Broken {
    /// The path that breaks it, if a path does.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match &self.breaks {
            Breaks::Path(path) => Some(path),
            Breaks::Call { .. } => None,
        }
    }

    /// Where it is broken: a path's sink, or the call.
    #[must_use]
    pub fn place(&self) -> &End {
        match &self.breaks {
            Breaks::Path(path) => &path.sink,
            Breaks::Call { site, .. } => site,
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
        if let Some(message) = &self.message {
            return format!("{}: {message}", self.requirement);
        }
        let path = match &self.breaks {
            Breaks::Path(path) => path,
            Breaks::Call {
                callee, only_in, ..
            } => {
                return format!(
                    "{}: {callee} is called here, outside {}",
                    self.requirement,
                    only_in.join(" and ")
                );
            }
        };
        let source = &path.source;
        let from = format!(
            "{}: {} at {}:{} reaches here by calls",
            self.requirement,
            source.rule,
            source.file,
            source.at.line + 1
        );
        match &self.through {
            Some(through) => format!("{from}, passing no {through}"),
            None => from,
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
    for requirement in requirements {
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
                            breaks: Breaks::Call {
                                site: outside.site,
                                calls: requirement.calls.clone().unwrap_or_default(),
                                callee: outside.callee,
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
                facts
                    .sources
                    .retain(|site| names_rule(&requirement.from, &site.rule, &site.kind));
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
        if kept.iter().all(|file| file.facts.sources.is_empty())
            || kept.iter().all(|file| file.facts.sinks.is_empty())
        {
            continue;
        }
        let found = paths_guarded(&kept, bounds, known, true);
        checked.truncated |= found.truncated;
        checked
            .broken
            .extend(found.paths.into_iter().map(|path| Broken {
                requirement: requirement.name.clone(),
                through: requirement.through.clone(),
                message: requirement.message.clone(),
                fingerprint: format!(
                    "{:016x}",
                    crate::review::fnv(&format!("{}\n{}", requirement.name, path.fingerprint))
                ),
                breaks: Breaks::Path(path),
            }));
    }
    checked
}
