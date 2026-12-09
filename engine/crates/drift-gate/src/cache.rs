//! What a check of a commit found, kept for the next check compared
//! with it: under git's own folder, `drift/check-cache/`, by the
//! commit's tree and by what it was checked with (the assertions, the
//! folder in the repository, drift's version). A tree is what it is, so
//! what is kept is never stale; an entry that cannot be read is checked
//! again.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::breaks::fnv;

/// What the base was found to break.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Base {
    /// The fingerprint of each break drift was sure of.
    pub fingerprints: BTreeSet<String>,
    /// The fingerprint of each it could not tell of. Kept apart: what
    /// was not sure at the base and is broken now is new.
    pub unsure: BTreeSet<String>,
    /// Whether its check stopped at a bound.
    pub truncated: bool,
}

/// Where what a check of `tree`, with `assertions`, of the folder `sub`
/// in the repository, is kept under `git_dir`.
#[must_use]
pub fn entry(git_dir: &Path, tree: &str, assertions: &str, sub: &str) -> PathBuf {
    let with = format!("{assertions}\0{sub}\0{}", drift_kernel::version());
    git_dir
        .join("drift/check-cache")
        .join(format!("{tree}-{:016x}.json", fnv(&with)))
}

/// What is kept at `entry`, if it can be read.
#[must_use]
pub fn read(entry: &Path) -> Option<Base> {
    let kept: Value = serde_json::from_str(&fs::read_to_string(entry).ok()?).ok()?;
    let all = |key: &str| -> Option<BTreeSet<String>> {
        Some(
            kept[key]
                .as_array()?
                .iter()
                .filter_map(|one| one.as_str().map(str::to_string))
                .collect(),
        )
    };
    Some(Base {
        fingerprints: all("fingerprints")?,
        // One kept without it was kept before the two were told apart:
        // checked again.
        unsure: all("unsure")?,
        truncated: kept["truncated"].as_bool()?,
    })
}

/// Keeps `base` at `entry`. What cannot be written is not kept; the
/// next check finds it again.
pub fn write(entry: &Path, base: &Base) {
    let Some(folder) = entry.parent() else {
        return;
    };
    if fs::create_dir_all(folder).is_err() {
        return;
    }
    let kept = json!({
        "drift": drift_kernel::version(),
        "fingerprints": base.fingerprints,
        "unsure": base.unsure,
        "truncated": base.truncated,
    });
    // Written beside and moved over, so that a check at the same moment
    // reads all of it or none.
    let beside = entry.with_extension(format!("{}.tmp", std::process::id()));
    if fs::write(&beside, kept.to_string()).is_ok() && fs::rename(&beside, entry).is_err() {
        let _ = fs::remove_file(&beside);
    }
}
