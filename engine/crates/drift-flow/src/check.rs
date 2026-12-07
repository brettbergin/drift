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

use serde::Serialize;

use crate::graph::paths_guarded;
use crate::{Bounds, File, Known, Path, Requirement, names_rule};

/// A path that breaks a requirement.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Broken {
    /// The requirement's name.
    pub requirement: String,
    /// The marks it says a path is to pass, if any.
    pub through: Option<String>,
    /// What it says to say where it is broken, if it says.
    pub message: Option<String>,
    /// The path.
    pub path: Path,
}

impl Broken {
    /// What to say at the place it is broken, its sink: the
    /// requirement's message, or where the path comes from and what it
    /// did not pass.
    #[must_use]
    pub fn said(&self) -> String {
        if let Some(message) = &self.message {
            return format!("{}: {message}", self.requirement);
        }
        let source = &self.path.source;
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
    /// The paths that break them, requirement by requirement, the
    /// shortest first in each.
    pub broken: Vec<Broken>,
    /// Whether looking stopped at a bound, so that there may be more.
    pub truncated: bool,
    /// What was wrong.
    pub problems: Vec<String>,
}

/// The paths through `files`, within `bounds`, that break each of
/// `requirements`; the calls `known` is about taken to reach what a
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
                path,
            }));
    }
    checked
}
