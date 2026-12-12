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
//! `reference-transaction` is asked about the commit made of it. The
//! file holds a digest of what was checked and what checked it
//! ([`passed_entry`]); one that holds anything else is no pass.
//!
//! All of it is under `.git`, where whoever can commit can write. So
//! the checks that say what went round the gate (`drift gate status`,
//! `pre-push`) read none of it (`Options::fresh`).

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

/// That a check passed, as it is kept: where, and what the file there
/// must hold to say so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    /// The file.
    pub path: PathBuf,
    /// What it holds when the check passed: a digest of what was
    /// checked and what checked it.
    pub proof: String,
}

/// Where it is kept, under `git_dir`, that a check of `tree` compared
/// with `base` (None: nothing, all was new) passed, and what is kept
/// there: by the tree, the base, the assertions it was held to
/// (`assertions`, from [`assertions_of`]), the folder in the
/// repository, the packs that read it (`packs`,
/// [`crate::resources::packs_mark`]), and drift's version. A check
/// with other packs, or by another drift, is another entry.
#[must_use]
pub fn passed_entry(
    git_dir: &Path,
    tree: &str,
    base: Option<&str>,
    assertions: &str,
    sub: &str,
    packs: &str,
) -> Pass {
    let with = format!(
        "{}\0{assertions}\0{sub}\0{packs}\0{}",
        base.unwrap_or("-"),
        drift_kernel::version()
    );
    Pass {
        path: git_dir
            .join("drift/check-cache")
            .join(format!("{tree}-{:016x}.pass", fnv(&with))),
        proof: crate::sha256::hex(format!("drift pass\0{tree}\0{with}").as_bytes()),
    }
}

/// Whether a check kept as `pass` passed: the file is there and holds
/// what a pass of exactly this check holds. A file that is only there,
/// or holds anything else, is no pass, and the check is made.
///
/// Whoever can write under `.git` and works the digest out can still
/// write one (docs/gate.md): `drift gate status` and `pre-push` check
/// without reading any.
#[must_use]
pub fn passed(pass: &Pass) -> bool {
    fs::read_to_string(&pass.path).is_ok_and(|kept| kept.trim() == pass.proof)
}

/// Keeps that the check `pass` is of passed. What cannot be written is
/// not kept, and the check is made again.
pub fn keep_passed(pass: &Pass) {
    if let Some(folder) = pass.path.parent()
        && fs::create_dir_all(folder).is_ok()
    {
        let _ = fs::write(&pass.path, &pass.proof);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_is_kept_by_what_was_checked_and_what_checked_it() {
        let git_dir = std::env::temp_dir().join(format!("drift-gate-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&git_dir);
        let pass = passed_entry(&git_dir, "tree", Some("base"), "flow accepted", "", "packs");
        assert!(!passed(&pass));
        // A file that is only there says nothing, whatever it holds.
        fs::create_dir_all(pass.path.parent().unwrap()).unwrap();
        for forged in ["", "0.1.66", "pass", &pass.proof[1..]] {
            fs::write(&pass.path, forged).unwrap();
            assert!(!passed(&pass), "{forged:?}");
        }
        keep_passed(&pass);
        assert!(passed(&pass));
        // Other packs, another base, another tree: another entry, and
        // what is kept for one does not speak for another.
        for other in [
            passed_entry(&git_dir, "tree", Some("base"), "flow accepted", "", "other"),
            passed_entry(&git_dir, "tree", None, "flow accepted", "", "packs"),
            passed_entry(
                &git_dir,
                "tree2",
                Some("base"),
                "flow accepted",
                "",
                "packs",
            ),
        ] {
            assert_ne!(other.path, pass.path);
            assert_ne!(other.proof, pass.proof);
            assert!(!passed(&other));
            fs::write(&other.path, &pass.proof).unwrap();
            assert!(!passed(&other));
        }
        let _ = fs::remove_dir_all(&git_dir);
    }
}
