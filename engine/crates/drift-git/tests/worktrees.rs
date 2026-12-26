//! Worktrees: listing every one of a repository's with what it is on
//! and how it stands, and making, removing, pruning, and locking them.
//! Each change is made by drift in one repository and by git itself in
//! its twin, which must end up the same.

mod common;

use std::path::Path;

use std::fs;

use common::{Fixture, twins};
use drift_git::{Error, NewWorktree, Repo, Worktree};

fn two_commits(fixture: &Fixture) {
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    fixture.write("a.txt", "two\n");
    fixture.commit("second");
}

fn named<'a>(worktrees: &'a [Worktree], folder: &str) -> &'a Worktree {
    worktrees
        .iter()
        .find(|worktree| Path::new(&worktree.path).ends_with(folder.trim_start_matches('/')))
        .unwrap_or_else(|| panic!("no worktree at {folder} in {worktrees:?}"))
}

#[test]
fn a_repository_with_no_others_lists_the_one_checkout() {
    let fixture = Fixture::new();
    two_commits(&fixture);
    let worktrees = fixture.repo().worktrees().unwrap();
    assert_eq!(worktrees.len(), 1);
    let only = &worktrees[0];
    assert_eq!(only.path, fixture.root().to_string_lossy());
    assert_eq!(only.branch.as_deref(), Some("main"));
    assert_eq!(only.head.as_deref(), Some(fixture.head().as_str()));
    assert!(only.current && !only.detached && !only.bare);
    assert_eq!((only.locked.as_ref(), only.prunable.as_ref()), (None, None));
    assert_eq!(only.changes, 0);
    assert_eq!(only.subject, "second");
}

#[test]
fn a_new_worktree_on_a_new_branch_is_git_worktree_add_b() {
    let (ours, gits) = twins(two_commits);
    ours.repo()
        .add_worktree(
            &ours.top().join("feature"),
            &NewWorktree::Branch {
                name: "feature".to_string(),
                base: Some("HEAD~1".to_string()),
            },
        )
        .unwrap();
    gits.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "feature",
        gits.top().join("feature").to_str().unwrap(),
        "HEAD~1",
    ]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("worktree TOP/feature")
            && ours.state().contains("refs/heads/feature")
    );
    assert_eq!(
        fs::read_to_string(ours.top().join("feature/a.txt")).unwrap(),
        "one\n",
        "at the commit it was started from"
    );
}

#[test]
fn a_new_worktree_with_no_base_starts_where_the_checkout_is() {
    let (ours, gits) = twins(two_commits);
    ours.repo()
        .add_worktree(
            &ours.top().join("here"),
            &NewWorktree::Branch {
                name: "here".to_string(),
                base: None,
            },
        )
        .unwrap();
    gits.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "here",
        gits.top().join("here").to_str().unwrap(),
    ]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        fs::read_to_string(ours.top().join("here/a.txt")).unwrap(),
        "two\n"
    );
}

#[test]
fn a_new_worktree_of_a_branch_there_already_is_git_worktree_add() {
    let (ours, gits) = twins(|fixture| {
        two_commits(fixture);
        fixture.git(&["branch", "waiting", "HEAD~1"]);
    });
    ours.repo()
        .add_worktree(
            &ours.top().join("w"),
            &NewWorktree::Existing("waiting".to_string()),
        )
        .unwrap();
    gits.git(&[
        "worktree",
        "add",
        "-q",
        gits.top().join("w").to_str().unwrap(),
        "waiting",
    ]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("branch refs/heads/waiting"),
        "{}",
        ours.state()
    );
}

#[test]
fn a_new_worktree_of_a_commit_has_no_branch() {
    let (ours, gits) = twins(two_commits);
    ours.repo()
        .add_worktree(
            &ours.top().join("look"),
            &NewWorktree::Detached("HEAD~1".to_string()),
        )
        .unwrap();
    gits.git(&[
        "worktree",
        "add",
        "-q",
        "--detach",
        gits.top().join("look").to_str().unwrap(),
        "HEAD~1",
    ]);
    assert_eq!(ours.state(), gits.state());
    let worktrees = ours.repo().worktrees().unwrap();
    let look = named(&worktrees, "/look");
    assert!(look.detached && look.branch.is_none());
}

#[test]
fn a_branch_that_is_checked_out_already_cannot_be_checked_out_again() {
    let (ours, gits) = twins(two_commits);
    let refused = ours.repo().add_worktree(
        &ours.top().join("again"),
        &NewWorktree::Existing("main".to_string()),
    );
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.top().join("again").exists());
}

#[test]
fn every_worktree_is_listed_with_what_it_is_on_and_how_it_stands() {
    let fixture = Fixture::new();
    two_commits(&fixture);
    // A remote, so that there is something to be ahead of.
    let origin = fixture.top().join("origin.git");
    fixture.git(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        origin.to_str().unwrap(),
    ]);
    fixture.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    fixture.git(&["push", "-q", "-u", "origin", "main"]);
    let side = fixture.top().join("side");
    fixture.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "side",
        side.to_str().unwrap(),
        "origin/main",
    ]);
    // In the other worktree: a commit of its own, a changed file, and
    // a new one.
    fs::write(side.join("b.txt"), "side\n").unwrap();
    fixture.git_in(&side, &["add", "-A"]);
    fixture.git_in(&side, &["commit", "-q", "-m", "work on the side"]);
    fs::write(side.join("a.txt"), "changed\n").unwrap();
    fs::write(side.join("c.txt"), "new\n").unwrap();
    fixture.git(&[
        "worktree",
        "lock",
        "--reason",
        "on a stick that is not plugged in",
        side.to_str().unwrap(),
    ]);

    let worktrees = fixture.repo().worktrees().unwrap();
    assert_eq!(worktrees.len(), 2);
    let main = named(&worktrees, "/repo");
    assert!(main.current);
    assert_eq!(main.changes, 0);
    assert_eq!(main.upstream.as_deref(), Some("origin/main"));
    let other = named(&worktrees, "/side");
    assert!(!other.current);
    assert_eq!(other.branch.as_deref(), Some("side"));
    assert_eq!(other.changes, 2, "a file changed and a file new");
    assert_eq!(other.upstream.as_deref(), Some("origin/main"));
    assert_eq!((other.ahead, other.behind), (1, 0));
    assert_eq!(other.subject, "work on the side");
    assert_eq!(
        other.locked.as_deref(),
        Some("on a stick that is not plugged in")
    );
    assert_eq!(
        other.head.as_deref(),
        Some(fixture.git_in(&side, &["rev-parse", "HEAD"]).trim())
    );

    // From inside the other, it is the other that is the current one.
    let from_side = Repo::discover(&fixture.drift(), &side).unwrap();
    assert_eq!(from_side.root(), side.as_path());
    let seen = from_side.worktrees().unwrap();
    assert!(named(&seen, "/side").current && !named(&seen, "/repo").current);
}

fn with_a_worktree(fixture: &Fixture) {
    two_commits(fixture);
    fixture.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "side",
        fixture.top().join("side").to_str().unwrap(),
    ]);
}

#[test]
fn removing_a_worktree_with_nothing_of_its_own_is_git_worktree_remove() {
    let (ours, gits) = twins(with_a_worktree);
    ours.repo()
        .remove_worktree(&ours.top().join("side"), false)
        .unwrap();
    gits.git(&[
        "worktree",
        "remove",
        gits.top().join("side").to_str().unwrap(),
    ]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.top().join("side").exists());
    assert!(
        ours.state().contains("refs/heads/side"),
        "its branch is kept: {}",
        ours.state()
    );
}

#[test]
fn removing_a_worktree_with_changes_is_refused_unless_it_is_meant() {
    let (ours, gits) = twins(|fixture| {
        with_a_worktree(fixture);
        fs::write(fixture.top().join("side/a.txt"), "not committed\n").unwrap();
        fs::write(fixture.top().join("side/new.txt"), "not known to git\n").unwrap();
    });
    let refused = ours.repo().remove_worktree(&ours.top().join("side"), false);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert!(
        ours.top().join("side/new.txt").exists(),
        "refused, it is all still there"
    );
    assert_eq!(ours.state(), gits.state());
    ours.repo()
        .remove_worktree(&ours.top().join("side"), true)
        .unwrap();
    gits.git(&[
        "worktree",
        "remove",
        "--force",
        gits.top().join("side").to_str().unwrap(),
    ]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.top().join("side").exists());
}

#[test]
fn locking_and_unlocking_are_git_worktree_lock_and_unlock() {
    let (ours, gits) = twins(with_a_worktree);
    ours.repo()
        .lock_worktree(&ours.top().join("side"), Some("do not prune"))
        .unwrap();
    gits.git(&[
        "worktree",
        "lock",
        "--reason",
        "do not prune",
        gits.top().join("side").to_str().unwrap(),
    ]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("locked do not prune"),
        "{}",
        ours.state()
    );
    let worktrees = ours.repo().worktrees().unwrap();
    assert_eq!(
        named(&worktrees, "/side").locked.as_deref(),
        Some("do not prune")
    );

    ours.repo()
        .unlock_worktree(&ours.top().join("side"))
        .unwrap();
    gits.git(&[
        "worktree",
        "unlock",
        gits.top().join("side").to_str().unwrap(),
    ]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.state().contains("locked"), "{}", ours.state());

    // Locked with no reason given is still locked.
    ours.repo()
        .lock_worktree(&ours.top().join("side"), None)
        .unwrap();
    let worktrees = ours.repo().worktrees().unwrap();
    assert_eq!(named(&worktrees, "/side").locked.as_deref(), Some(""));
}

#[test]
fn a_locked_worktree_is_removed_only_when_that_is_meant_with_git_worktree_remove_f_f() {
    let (ours, gits) = twins(|fixture| {
        with_a_worktree(fixture);
        fs::write(fixture.top().join("side/a.txt"), "not committed\n").unwrap();
        fixture.git(&[
            "worktree",
            "lock",
            "--reason",
            "on a stick",
            fixture.top().join("side").to_str().unwrap(),
        ]);
    });
    let refused = ours.repo().remove_worktree(&ours.top().join("side"), true);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert!(ours.top().join("side").exists(), "locked, so it is kept");
    assert_eq!(ours.state(), gits.state());
    ours.repo()
        .remove_locked_worktree(&ours.top().join("side"))
        .unwrap();
    gits.git(&[
        "worktree",
        "remove",
        "-f",
        "-f",
        gits.top().join("side").to_str().unwrap(),
    ]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.top().join("side").exists());
    assert!(
        ours.state().contains("refs/heads/side"),
        "its branch is kept"
    );
}

#[test]
fn a_worktree_whose_folder_has_gone_can_be_pruned() {
    let (ours, gits) = twins(|fixture| {
        with_a_worktree(fixture);
        fs::remove_dir_all(fixture.top().join("side")).unwrap();
    });
    let worktrees = ours.repo().worktrees().unwrap();
    assert!(
        named(&worktrees, "/side").prunable.is_some(),
        "{worktrees:?}"
    );
    ours.repo().prune_worktrees().unwrap();
    gits.git(&["worktree", "prune"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.repo().worktrees().unwrap().len(), 1);
}
