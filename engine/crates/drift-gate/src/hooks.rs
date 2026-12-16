//! What each of the gate's git hooks does when git runs it
//! (`drift-check gate hook <name>`, from the scripts
//! [`crate::install`] writes).
//!
//! - `pre-commit` checks what is staged against `HEAD`: what is wrong
//!   is said early, before a message is written. `--no-verify` skips
//!   it, which is why it is not the hold.
//! - `reference-transaction` is the hold. git runs it whenever refs are
//!   about to change, whatever asked (a commit, an amend, a merge, a
//!   rebase, a cherry-pick, a reset, a pull, `update-ref`), and nothing
//!   on a command line skips it. For each branch about to move to a
//!   commit the gate has not let through, the commit is checked; a
//!   break makes this exit non-zero, and git leaves every ref of the
//!   transaction where it was.
//! - `pre-push` checks what is about to leave: every time, reading
//!   nothing kept under `.git`, whatever the ledger says of it. A line
//!   of the ledger is a note of what a check found, and whoever can
//!   commit can write one.
//!
//! A hook only reads the repository (and adds to the ledger): it moves
//! no ref, so it never sets itself off.
//!
//! A hook takes neither its owners, its language packs, nor its store
//! of findings from the environment of whoever commits
//! ([`crate::resources::as_gate`]): each such variable that is set is
//! said on standard error, and ignored.

use std::io::Read as _;

use crate::check::{self, ASSERTIONS, Options, Unreadable};
use crate::gate::{Held, How, gate_check, seal_check};
use crate::git::Repo;
use crate::output::Format;
use crate::owners::OWNERS;
use crate::{EXIT_BAD, EXIT_BLOCKED, EXIT_CLEAN, install, ledger};

/// Whether `oid` is the hash git writes for "no commit".
fn zero(oid: &str) -> bool {
    oid.bytes().all(|byte| byte == b'0')
}

/// Whether `oid` is a whole hash, and of something.
fn is_oid(oid: &str) -> bool {
    oid.len() >= 40 && oid.bytes().all(|byte| byte.is_ascii_hexdigit()) && !zero(oid)
}

fn short(oid: &str) -> &str {
    &oid[..oid.len().min(12)]
}

fn stdin() -> String {
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    text
}

/// The checkout the hook was run in. git runs a hook at the top of the
/// working copy.
fn here(hook: &str) -> Result<Repo, i32> {
    let repo = install::repo_at(None).map_err(|why| {
        eprintln!(
            "drift gate ({hook}): {why}\n\
             drift gate ({hook}): refused, since nothing could be checked. `drift gate uninstall` takes the gate out."
        );
        EXIT_BAD
    })?;
    // From here on this process is the gate: what the environment of
    // whoever commits says of owners, packs, and findings is said and
    // ignored, and the packs are the ones the install recorded or the
    // ones beside this program.
    let ignored = install::as_gate(&repo.common_dir().unwrap_or_default());
    eprint!(
        "{}",
        crate::resources::ignored_said(&format!("drift gate ({hook})"), &ignored)
    );
    Ok(repo)
}

/// What every branch, here and of a remote, is at: each as `^<hash>`,
/// for a list of commits that leaves out what they hold.
pub(crate) fn not_refs(repo: &Repo, of: &[&str]) -> Vec<String> {
    let mut args = vec!["for-each-ref", "--format=^%(objectname)"];
    args.extend_from_slice(of);
    repo.git(&args)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// Where a list of commits (each with its parents) was left from, going
/// back from `tip` by first parents: the first commit not in the list.
/// None when the list goes back to a first commit.
pub(crate) fn left_from(commits: &[(String, Vec<String>)], tip: &str) -> Option<String> {
    let mut at = tip;
    loop {
        let Some((_, parents)) = commits.iter().find(|(commit, _)| commit == at) else {
            return Some(at.to_string());
        };
        at = parents.first()?;
    }
}

/// `pre-commit`: what is staged, against `HEAD`.
fn pre_commit() -> i32 {
    let repo = match here("pre-commit") {
        Ok(repo) => repo,
        Err(exit) => return exit,
    };
    // Nothing asserted, staged or on disk: nothing to hold, and no
    // tree is written out.
    // Unless the assertions were sealed: then taking them out is a
    // change an owner seals, and the check says so.
    if !repo.root().join(ASSERTIONS).is_file()
        && !repo.root().join(OWNERS).is_file()
        && repo
            .git(&["ls-files", "--error-unmatch", "--", ASSERTIONS])
            .is_err()
        && repo
            .git(&["cat-file", "-e", &format!("HEAD:{OWNERS}")])
            .is_err()
    {
        return EXIT_CLEAN;
    }
    let options = Options {
        path: Some(repo.root().to_path_buf()),
        staged: true,
        base: Some("HEAD".into()),
        ..Options::default()
    };
    let exit = match check::run(&options) {
        Err(Unreadable(why)) => {
            eprintln!("drift check: {why}");
            EXIT_BAD
        }
        Ok((report, _)) => {
            if report.exit == EXIT_CLEAN {
                // What the change brings that drift is not sure of, and
                // nothing of what was there before.
                eprint!("{}", report.passed("pre-commit"));
            } else {
                for problem in &report.problems {
                    eprintln!("drift check: warning: {problem}");
                }
                for note in &report.notes {
                    eprintln!("drift check: {note}");
                }
                eprint!("{}", report.said(Format::Text));
            }
            report.exit
        }
    };
    if exit != EXIT_CLEAN {
        eprintln!("drift gate (pre-commit): nothing was committed.");
    }
    exit
}

/// `reference-transaction`: the hold.
fn reference_transaction(args: &[String]) -> i32 {
    // git says `prepared` when every ref is locked and nothing is
    // written; then `committed` or `aborted`, which nothing can change.
    if args.first().map(String::as_str) != Some("prepared") {
        return EXIT_CLEAN;
    }
    let input = stdin();
    // `<old> <new> <ref>`: branches about to be at another commit.
    let mut moves: Vec<(&str, &str, &str)> = Vec::new();
    for line in input.lines() {
        let mut words = line.split(' ');
        let (Some(old), Some(new), Some(name)) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        if name.starts_with("refs/heads/") && is_oid(new) && old != new {
            moves.push((old, new, name));
        }
    }
    if moves.is_empty() {
        return EXIT_CLEAN;
    }
    let repo = match here("reference-transaction") {
        Ok(repo) => repo,
        Err(exit) => return exit,
    };
    let git_dir = repo.common_dir().unwrap_or_default();
    let packs = crate::gate::packs_mark();
    let mut passed: Vec<&str> = Vec::new();
    for (old, new, name) in moves {
        // Already let through, a moment ago for another ref.
        if passed.contains(&new) {
            continue;
        }
        // Let through before by this drift with these packs, by the
        // ledger: its check is not made again, and its seal is still
        // asked about (below), for whose keys count depends on where
        // this branch is. A line of another drift, of other packs, or
        // under pinned owners is not taken: the commit is checked.
        let entered = ledger::holds(&git_dir, new, &packs);
        // What git hands over as the old value is what the caller
        // said to expect, and all zeros when it said nothing (`git
        // update-ref <ref> <new>`): where the branch is, is asked.
        let at = if is_oid(old) {
            Some(old.to_string())
        } else {
            repo.commit_of(name).ok()
        };
        let base = if let Some(old) = at.as_deref() {
            let common = repo.merge_base(old, new);
            // Back to a commit it already held: always allowed.
            if common.as_deref() == Some(new) {
                continue;
            }
            common
        } else {
            // A new branch. At a commit a branch already holds, it is
            // a new name and nothing new to check.
            let mut range = vec![new.to_string()];
            range.extend(not_refs(&repo, &["refs/heads", "refs/remotes"]));
            match ledger::listed(&repo, &range) {
                Ok(commits) if commits.is_empty() => continue,
                Ok(commits) => left_from(&commits, new),
                Err(_) => repo.first_parent(new),
            }
        };
        let held = if entered {
            seal_check(&repo, new, base.as_deref()).unwrap_or(Held {
                exit: EXIT_CLEAN,
                said: String::new(),
            })
        } else {
            gate_check(&repo, new, base.as_deref(), How::Kept)
        };
        if held.passed() {
            passed.push(new);
            continue;
        }
        eprint!("{}", held.said);
        eprintln!(
            "drift gate (reference-transaction): {name} stays {}: commit {} is not let through.",
            at.as_deref()
                .map_or_else(|| "unmade".to_string(), |old| format!("at {}", short(old))),
            short(new)
        );
        return EXIT_BLOCKED;
    }
    EXIT_CLEAN
}

/// `pre-push`: what is about to leave, checked now whatever the ledger
/// says of it, and reading nothing kept under `.git`.
fn pre_push() -> i32 {
    let input = stdin();
    let repo = match here("pre-push") {
        Ok(repo) => repo,
        Err(exit) => return exit,
    };
    let git_dir = repo.common_dir().unwrap_or_default();
    let entries = ledger::counting(&ledger::read(&git_dir), &crate::gate::packs_mark());
    // What the remote has is all that is left out. The branches the
    // install recorded (`heads` in .git/drift/gate.json) are not: that
    // file is written by whoever can commit here, and one line added to
    // it would let a commit made round the hooks leave unchecked. A
    // commit made before the gate and never pushed is checked as it
    // leaves, like any other.
    let remotes = not_refs(&repo, &["refs/remotes"]);
    // `<local ref> <local hash> <remote ref> <remote hash>`.
    for line in input.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [local, tip, _, theirs] = words.as_slice() else {
            continue;
        };
        // A ref being deleted, or one that is no commit.
        let Some(tip) = Some(*tip)
            .filter(|tip| is_oid(tip))
            .and_then(|tip| repo.commit_of(tip).ok())
        else {
            continue;
        };
        let theirs = Some(*theirs)
            .filter(|theirs| is_oid(theirs))
            .and_then(|theirs| repo.commit_of(theirs).ok());
        let mut range = vec![tip.clone()];
        range.extend(theirs.iter().map(|theirs| format!("^{theirs}")));
        range.extend(remotes.iter().cloned());
        let commits = match ledger::listed(&repo, &range) {
            Ok(commits) => commits,
            Err(why) => {
                eprintln!(
                    "drift gate (pre-push): {why}\ndrift gate (pre-push): refused, since nothing could be checked."
                );
                return EXIT_BAD;
            }
        };
        if commits.is_empty() {
            continue;
        }
        let unchecked = ledger::unspoken(&commits, &entries);
        let base = match &theirs {
            Some(theirs) => repo.merge_base(theirs, &tip),
            None => left_from(&commits, &tip),
        };
        let listed: Vec<&str> = unchecked.iter().map(|commit| short(commit)).collect();
        let count = |n: usize| match n {
            1 => "1 commit".to_string(),
            n => format!("{n} commits"),
        };
        // Checked now, as one change since what the remote has: a line
        // of the ledger is not taken for it, and nothing kept is read.
        let held = gate_check(&repo, &tip, base.as_deref(), How::Fresh);
        if !held.passed() {
            eprint!("{}", held.said);
            if unchecked.is_empty() {
                eprintln!(
                    "drift gate (pre-push): the ledger says every commit of {local} about to leave was checked, and checking {} now does not pass: the ledger here is not to be trusted (docs/gate.md).",
                    short(&tip)
                );
            } else {
                eprintln!(
                    "drift gate (pre-push): {} of {local} were never checked by the gate here: {}.",
                    count(unchecked.len()),
                    listed.join(", ")
                );
            }
            eprintln!("drift gate (pre-push): nothing was pushed.");
            return EXIT_BLOCKED;
        }
        if !unchecked.is_empty() {
            eprintln!(
                "drift gate (pre-push): {} of {local} were never checked by the gate here ({}); checked now, nothing new is broken.",
                count(unchecked.len()),
                listed.join(", ")
            );
        }
    }
    EXIT_CLEAN
}

/// `drift-check gate hook <name> [what git handed the hook]`.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("pre-commit") => pre_commit(),
        Some("reference-transaction") => reference_transaction(rest),
        Some("pre-push") => pre_push(),
        other => {
            eprintln!(
                "drift gate: {} is not a hook of the gate's",
                other.unwrap_or("nothing")
            );
            EXIT_BAD
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_told_from_what_is_not() {
        assert!(zero("0000000000000000000000000000000000000000"));
        assert!(is_oid("566932a24dd32bbfc53257d5c2ef3e8c22c94a14"));
        assert!(!is_oid("0000000000000000000000000000000000000000"));
        assert!(!is_oid("ref:refs/heads/main"));
        assert!(!is_oid("566932a"));
    }

    #[test]
    fn a_list_was_left_from_the_first_commit_outside_it() {
        let commits = vec![
            ("c".to_string(), vec!["b".to_string(), "x".to_string()]),
            ("b".to_string(), vec!["a".to_string()]),
        ];
        assert_eq!(left_from(&commits, "c").as_deref(), Some("a"));
        let whole = vec![("a".to_string(), Vec::new())];
        assert_eq!(left_from(&whole, "a"), None);
    }
}
