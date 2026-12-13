//! For a secure write, a mark must resolve to the named definition.
//! Reuse the census resolver for aliases, shadowing and local bindings.
use crate::{Checked, Defined, File, Scope, Site, Summaries};
use std::collections::BTreeSet;

/// Calls whose value could have been validated but cannot be resolved.
/// Keep them out of both the approved spans and confirmed findings.
pub(crate) type Unknown = BTreeSet<(usize, usize)>;

pub(crate) fn resolve(
    files: &mut [File],
    summaries: &Summaries,
    defined: &Defined,
    symbol: &str,
    checked: &mut Checked,
) -> Unknown {
    let mut targets = Vec::new();
    for (file, read) in files
        .iter()
        .enumerate()
        .filter(|(_, read)| read.path == defined.file)
    {
        for (index, f) in read.facts.functions.iter().enumerate() {
            if f.at.line == defined.line && f.name == symbol {
                targets.push(Scope {
                    file,
                    function: Some(index),
                });
            }
        }
    }
    if targets.len() != 1 {
        checked.problems.push(format!(
            "secure helper {}::{symbol} does not resolve uniquely at line {}",
            defined.file,
            u64::from(defined.line) + 1
        ));
    }
    let mut approved = BTreeSet::new();
    let mut other = BTreeSet::new();
    let mut possible = BTreeSet::new();
    for (from, index, to, sure) in summaries.calls_worked_out() {
        let key = (from.file, index);
        if targets.as_slice() == [to] {
            if sure {
                approved.insert(key);
            } else {
                possible.insert(key);
            }
        } else if sure {
            other.insert(key);
        }
    }
    let mut unknown = Unknown::new();
    for (file, read) in files.iter_mut().enumerate() {
        let facts = &mut read.facts;
        facts.marks.clear();
        for (index, call) in facts.calls.iter().enumerate() {
            let key = (file, index);
            if approved.contains(&key) && !other.contains(&key) && !possible.contains(&key) {
                facts.marks.push(Site {
                    bytes: call.bytes.clone(),
                    at: call.at,
                    ..Site::default()
                });
            } else if possible.contains(&key)
                || (!other.contains(&key) && call.callee.rsplit('.').next() == Some(symbol))
            {
                unknown.insert((file, call.bytes.start));
            }
        }
    }
    unknown
}
