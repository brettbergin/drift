//! An opt-in restriction on callers is independent of the exception
//! for the helper's own implementation. A new call is a new occurrence
//! even in a file that used the helper before.

use crate::{Breaks, Broken, By, File, Requirement, Site, Summaries, ways::pointed_at};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What an owner reviewed for one legacy helper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frozen {
    /// The helper's file and qualified function name.
    pub helper: String,
    /// Stable identities of the resolved calls present at adoption.
    pub callers: Vec<String>,
}

/// A call and the definition to which the local resolver tied it.
pub struct Caller {
    /// The file holding the call.
    pub file: usize,
    /// The call in that file.
    pub call: usize,
    /// Whether the link is unambiguous.
    pub sure: bool,
    /// The identity used by the rule, independent of line numbers.
    pub id: String,
}

/// Resolve one helper with the same summaries as the capability census.
/// None means there is no unique definition.
#[must_use]
pub fn callers(files: &[File], all: &Summaries, helper: &str) -> Option<Vec<Caller>> {
    let target = pointed_at(files, all, helper)?;
    let mut calls = all.calls_into(target);
    calls.sort_by_key(|(from, index, _)| {
        (
            &files[from.file].path,
            files[from.file].facts.calls[*index].bytes.start,
        )
    });
    let mut seen = BTreeMap::new();
    Some(
        calls
            .into_iter()
            .map(|(from, index, sure)| {
                let file = &files[from.file];
                let call = &file.facts.calls[index];
                let site = Site {
                    bytes: call.bytes.clone(),
                    at: call.at,
                    ..Site::default()
                };
                let functions = crate::only::enclosing(file, &site)
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect::<Vec<_>>()
                    .join("/");
                // Inserting a different call above the original must
                // identify the new expression, even in the same function.
                let expression = file
                    .facts
                    .text
                    .get(call.bytes.clone())
                    .unwrap_or(&call.callee);
                let key = format!("{helper}\n{}\n{functions}\n{sure}\n{expression}", file.path);
                let n = seen.entry(key.clone()).or_insert(0usize);
                *n += 1;
                let id = format!(
                    "{:016x}",
                    crate::review::fnv(&format!("legacy\n{key}\n{n}"))
                );
                Caller {
                    file: from.file,
                    call: index,
                    sure,
                    id,
                }
            })
            .collect(),
    )
}

pub(crate) fn check(
    files: &[File],
    all: &Summaries,
    requirement: &Requirement,
    rules: &[Requirement],
    left: &crate::Left,
    checked: &mut crate::Checked,
) {
    for frozen in &requirement.frozen {
        let Some(calls) = callers(files, all, &frozen.helper) else {
            checked.problems.push(format!(
                "{}: no unique legacy helper {}. Review the frozen callers",
                requirement.name, frozen.helper
            ));
            continue;
        };
        for caller in calls {
            if caller.sure && frozen.callers.contains(&caller.id) {
                continue;
            }
            let file = &files[caller.file];
            let call = &file.facts.calls[caller.call];
            if !crate::policy::applies(requirement, rules, &file.path)
                || left
                    .in_file(&file.path, &file.facts.text)
                    .at(call.bytes.start)
            {
                continue;
            }
            let site = Site {
                bytes: call.bytes.clone(),
                at: call.at,
                ..Site::default()
            };
            let reason = if caller.sure {
                "new call to"
            } else {
                "unresolved call possibly targeting"
            };
            checked.broken.push(Broken {
                requirement: requirement.name.clone(),
                message: Some(format!(
                    "{reason} {}. Use {} instead",
                    frozen.helper,
                    requirement.only_in.join(" or ")
                )),
                through: None,
                by: By::Call,
                fingerprint: caller.id,
                also: Vec::new(),
                uncertain: !caller.sure,
                breaks: Breaks::Call {
                    site: crate::held::end(file, &site, &frozen.helper),
                    calls: format!("frozen helper {}", frozen.helper),
                    callee: call.callee.clone(),
                    shown: crate::only::shown(file, &site),
                    only_in: requirement.only_in.clone(),
                },
            });
        }
    }
}
