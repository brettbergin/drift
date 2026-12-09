//! What a check of a commit found, kept for the next check compared
//! with it: under git's own folder, `drift/check-cache/`, by the
//! commit's tree and by what it was checked with (the assertions, the
//! folder in the repository, drift's version). A tree is what it is, so
//! what is kept is never stale; an entry that cannot be read is checked
//! again.
//!
//! Beside them, `<tree>-<hash>.pass` says that a check of the tree,
//! compared with one base, found nothing new broken: what `pre-commit`
//! found of what was staged is not found again a moment later, when
//! `reference-transaction` is asked about the commit made of it.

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
    /// The files that held a break, sure or not, from the folder. None
    /// where that was not kept: a check compared with this one then
    /// reads every file.
    pub files: Option<BTreeSet<String>>,
    /// Each call made where it may not be: its fingerprint, and what
    /// it is known by when the function around it is renamed or it is
    /// moved to another function of its file ([`moved_key`]).
    pub calls: Vec<(String, String)>,
}

/// What a call made where it may not be is known by apart from the
/// functions it is written in: the requirement, the file, and what is
/// called.
#[must_use]
pub fn moved_key(requirement: &str, file: &str, callee: &str) -> String {
    format!("{requirement}\n{file}\n{callee}")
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
        files: all("files"),
        calls: kept["calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair[0].as_str()?.to_string(), pair[1].as_str()?.to_string())))
            .collect(),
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
        "files": base.files,
        "calls": base.calls,
    });
    // Written beside and moved over, so that a check at the same moment
    // reads all of it or none.
    let beside = entry.with_extension(format!("{}.tmp", std::process::id()));
    if fs::write(&beside, kept.to_string()).is_ok() && fs::rename(&beside, entry).is_err() {
        let _ = fs::remove_file(&beside);
    }
}

/// What says which assertions the tree `at` holds for the folder `sub`
/// (`at` as git names a tree: `HEAD`, a commit, or nothing for what is
/// staged): the names git has for `.drift/flow.toml` and
/// `.drift/accepted.toml` there.
#[must_use]
pub fn assertions_of(repo: &crate::git::Repo, at: &str, sub: &str) -> String {
    let sub = sub.trim_matches('/');
    [crate::check::ASSERTIONS, crate::accepted::ACCEPTED]
        .map(|name| {
            let path = if sub.is_empty() {
                name.to_string()
            } else {
                format!("{sub}/{name}")
            };
            repo.git(&["rev-parse", "-q", "--verify", &format!("{at}:{path}")])
                .unwrap_or_default()
        })
        .join(" ")
}

/// Where it is kept, under `git_dir`, that a check of `tree` compared
/// with `base` (None: nothing, all was new) passed: by the tree, the
/// base, the assertions it was held to (`assertions`, from
/// [`assertions_of`]), the folder in the repository, and drift's
/// version.
#[must_use]
pub fn passed_entry(
    git_dir: &Path,
    tree: &str,
    base: Option<&str>,
    assertions: &str,
    sub: &str,
) -> PathBuf {
    let with = format!(
        "{}\0{assertions}\0{sub}\0{}",
        base.unwrap_or("-"),
        drift_kernel::version()
    );
    git_dir
        .join("drift/check-cache")
        .join(format!("{tree}-{:016x}.pass", fnv(&with)))
}

/// Whether a check kept at `entry` passed.
#[must_use]
pub fn passed(entry: &Path) -> bool {
    entry.is_file()
}

/// Keeps at `entry` that the check passed. What cannot be written is
/// not kept, and the check is made again.
pub fn keep_passed(entry: &Path) {
    if let Some(folder) = entry.parent()
        && fs::create_dir_all(folder).is_ok()
    {
        let _ = fs::write(entry, drift_kernel::version());
    }
}
