//! Commits, branches, stashes, and conflicts: each done by drift in one
//! repository and by git itself in its twin, which must end up the
//! same.

mod common;

use std::fs;

use common::{Fixture, twenty, twins, with_line};
use drift_git::{Error, Repo, Resolve, Take};

fn one_commit(fixture: &Fixture) {
    fixture.write("a.txt", "one\n");
    fixture.write("b.txt", "two\n");
    fixture.commit("first");
}

// Commits.

#[test]
fn a_commit_is_git_commit() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.write("a.txt", "one, changed\n");
        fixture.write("b.txt", "two, changed and left out\n");
        fixture.git(&["add", "a.txt"]);
    });
    let made = ours
        .repo()
        .commit("Change one\n\nBecause it was wrong.\n", false)
        .unwrap();
    gits.git(&[
        "commit",
        "-q",
        "-m",
        "Change one",
        "-m",
        "Because it was wrong.",
    ]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(made.id, ours.head());
    assert_eq!(made.subject, "Change one");
    assert_eq!(made.author, "Ada");
    assert_eq!(made.parents.len(), 1);
    assert_eq!(
        ours.git(&["log", "-1", "--format=%B"]).trim_end(),
        "Change one\n\nBecause it was wrong."
    );
    assert!(
        ours.state().contains(" M b.txt"),
        "what was not staged is not in it: {}",
        ours.state()
    );
}

#[test]
fn amending_replaces_the_last_commit() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.write("a.txt", "one, changed\n");
        fixture.commit("second");
        fixture.write("b.txt", "forgotten\n");
        fixture.git(&["add", "b.txt"]);
    });
    let before = ours.head();
    let made = ours
        .repo()
        .commit("second, with what was forgotten", true)
        .unwrap();
    gits.git(&[
        "commit",
        "-q",
        "--amend",
        "-m",
        "second, with what was forgotten",
    ]);
    assert_eq!(ours.state(), gits.state());
    assert_ne!(made.id, before);
    assert_eq!(
        ours.git(&["rev-list", "--count", "HEAD"]).trim(),
        "2",
        "replaced, not added to"
    );
}

#[test]
fn amending_with_no_message_keeps_the_message_the_commit_had() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.write("a.txt", "one, changed\n");
        fixture.commit("second, with a message worth keeping");
        fixture.write("b.txt", "forgotten\n");
        fixture.git(&["add", "b.txt"]);
    });
    let made = ours.repo().commit("", true).unwrap();
    gits.git(&["commit", "-q", "--amend", "--no-edit"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(made.subject, "second, with a message worth keeping");
    assert_eq!(ours.git(&["rev-list", "--count", "HEAD"]).trim(), "2");
}

#[test]
fn with_nothing_staged_there_is_nothing_to_commit_and_git_says_so() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.write("a.txt", "changed and not staged\n");
    });
    let refused = ours.repo().commit("nothing", false);
    let Err(Error::Failed(failure)) = &refused else {
        panic!("a commit of nothing was made: {refused:?}");
    };
    assert!(
        !failure.message.trim().is_empty(),
        "git's own words: {failure:?}"
    );
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn a_message_that_is_empty_is_refused_before_git_is_asked() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.write("a.txt", "changed\n");
        fixture.git(&["add", "a.txt"]);
    });
    let refused = ours.repo().commit("  \n\n", false);
    assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
    assert_eq!(ours.state(), gits.state());
}

#[cfg(unix)]
#[test]
fn a_hook_that_says_no_stops_the_commit_and_its_words_are_passed_on() {
    use std::os::unix::fs::PermissionsExt;
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.write("a.txt", "changed\n");
        fixture.git(&["add", "a.txt"]);
        let hook = fixture.root().join(".git/hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(
            &hook,
            "#!/bin/sh\necho 'no commits on a Friday' >&2\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    });
    let refused = ours.repo().commit("on a Friday", false);
    let Err(Error::Failed(failure)) = &refused else {
        panic!("the hook was not heeded: {refused:?}");
    };
    assert!(
        failure.message.contains("no commits on a Friday"),
        "{failure:?}"
    );
    assert_eq!(ours.state(), gits.state());
}

// Branches.

#[test]
fn branches_are_listed_with_the_one_checked_out_marked() {
    let fixture = Fixture::new();
    one_commit(&fixture);
    let first = fixture.head();
    fixture.git(&["branch", "feature/login"]);
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("a.txt", "on the side\n");
    let second = fixture.commit("a commit on the side");
    let branches = fixture.repo().branches().unwrap();
    let names: Vec<&str> = branches.iter().map(|branch| branch.name.as_str()).collect();
    assert_eq!(names, vec!["feature/login", "main", "side"]);
    assert_eq!(
        branches
            .iter()
            .map(|branch| branch.current)
            .collect::<Vec<_>>(),
        vec![false, false, true]
    );
    assert_eq!(branches[1].commit, first);
    assert_eq!(branches[2].commit, second);
    assert_eq!(branches[2].subject, "a commit on the side");
    assert!(
        branches
            .iter()
            .all(|branch| !branch.remote && branch.upstream.is_none())
    );
    assert!(
        branches[2].time > 1_700_000_000,
        "when its last commit was made: {}",
        branches[2].time
    );
}

#[test]
fn a_new_branch_is_git_branch_and_can_be_switched_to_at_once() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.write("a.txt", "second\n");
        fixture.commit("second");
    });
    ours.repo().create_branch("topic", None, false).unwrap();
    gits.git(&["branch", "topic"]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("refs/heads/topic") && ours.state().contains("head: refs/heads/main")
    );

    ours.repo()
        .create_branch("from-first", Some("HEAD~1"), true)
        .unwrap();
    gits.git(&["switch", "-q", "-c", "from-first", "HEAD~1"]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("head: refs/heads/from-first"),
        "{}",
        ours.state()
    );
    assert_eq!(
        ours.read("a.txt"),
        "one\n",
        "at the commit it was started from"
    );
}

#[test]
fn switching_is_git_switch_and_is_refused_when_it_would_lose_changes() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.git(&["switch", "-q", "-c", "side"]);
        fixture.write("a.txt", "on the side\n");
        fixture.commit("side");
        fixture.git(&["switch", "-q", "main"]);
    });
    ours.repo().switch("side").unwrap();
    gits.git(&["switch", "-q", "side"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("a.txt"), "on the side\n");

    // A change here that the other branch would overwrite.
    for fixture in [&ours, &gits] {
        fixture.write("a.txt", "not yet committed\n");
    }
    let refused = ours.repo().switch("main");
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(ours.state(), gits.state(), "refused, nothing moved");
    assert_eq!(ours.read("a.txt"), "not yet committed\n");
}

#[test]
fn deleting_a_branch_whose_commits_are_elsewhere_is_git_branch_d() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.git(&["branch", "done"]);
    });
    assert_eq!(ours.repo().unmerged_commits("done").unwrap(), 0);
    ours.repo().delete_branch("done", false).unwrap();
    gits.git(&["branch", "-d", "done"]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.state().contains("refs/heads/done"));
}

#[test]
fn deleting_a_branch_with_commits_of_its_own_is_refused_unless_it_is_meant() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.git(&["switch", "-q", "-c", "side"]);
        fixture.write("a.txt", "one more\n");
        fixture.commit("one");
        fixture.write("a.txt", "two more\n");
        fixture.commit("two");
        fixture.git(&["switch", "-q", "main"]);
    });
    // What would be lost can be asked first.
    assert_eq!(ours.repo().unmerged_commits("side").unwrap(), 2);
    let refused = ours.repo().delete_branch("side", false);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(ours.state(), gits.state(), "refused, it is still there");
    ours.repo().delete_branch("side", true).unwrap();
    gits.git(&["branch", "-D", "side"]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.state().contains("refs/heads/side"));
}

#[test]
fn commits_another_branch_also_has_would_not_be_lost_with_this_one() {
    let fixture = Fixture::new();
    one_commit(&fixture);
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("a.txt", "one more\n");
    fixture.commit("one");
    // Another name for the same commit, which is not the one checked
    // out.
    fixture.git(&["branch", "keeps-it"]);
    fixture.git(&["switch", "-q", "main"]);
    let repo = fixture.repo();
    assert_eq!(repo.unmerged_commits("side").unwrap(), 0);
    fixture.git(&["branch", "-D", "keeps-it"]);
    assert_eq!(repo.unmerged_commits("side").unwrap(), 1);
}

#[test]
fn a_remotes_branches_are_listed_as_a_remotes_and_its_own_pointer_is_not_one() {
    let fixture = Fixture::new();
    one_commit(&fixture);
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
    // A clone has the remote's own pointer at its main branch.
    let clone = fixture.top().join("clone");
    fixture.git_in(
        &fixture.top(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    assert!(
        fixture
            .git_in(&clone, &["for-each-ref"])
            .contains("refs/remotes/origin/HEAD"),
        "the pointer this is about is there"
    );
    let branches = Repo::discover(&fixture.drift(), &clone)
        .unwrap()
        .branches()
        .unwrap();
    let listed: Vec<(&str, bool)> = branches
        .iter()
        .map(|branch| (branch.name.as_str(), branch.remote))
        .collect();
    assert_eq!(listed, vec![("main", false), ("origin/main", true)]);
    assert_eq!(branches[0].upstream.as_deref(), Some("origin/main"));
    assert!(branches[0].current && !branches[1].current);
}

#[test]
fn a_remotes_branch_is_told_from_the_remotes_own_name_when_that_has_a_slash_in_it() {
    let fixture = Fixture::new();
    one_commit(&fixture);
    fixture.git(&["branch", "feature/x"]);
    // git refuses a remote whose name is the start of another's, so
    // there is only ever one that can be meant.
    for remote in ["upstream", "team/origin"] {
        let bare = fixture
            .top()
            .join(format!("{}.git", remote.replace('/', "-")));
        fixture.git(&["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
        fixture.git(&["remote", "add", remote, bare.to_str().unwrap()]);
    }
    fixture.git(&["push", "-q", "upstream", "main"]);
    fixture.git(&["push", "-q", "team/origin", "main", "feature/x"]);
    let branches = fixture.repo().branches().unwrap();
    let remotes: Vec<(&str, Option<&str>)> = branches
        .iter()
        .filter(|branch| branch.remote)
        .map(|branch| (branch.name.as_str(), branch.remote_name.as_deref()))
        .collect();
    assert_eq!(
        remotes,
        vec![
            ("team/origin/feature/x", Some("team/origin")),
            ("team/origin/main", Some("team/origin")),
            ("upstream/main", Some("upstream")),
        ]
    );
    assert!(
        branches
            .iter()
            .filter(|branch| !branch.remote)
            .all(|branch| branch.remote_name.is_none()),
        "a branch here is on no remote"
    );
}

#[test]
fn renaming_a_branch_is_git_branch_m() {
    let (ours, gits) = twins(|fixture| {
        one_commit(fixture);
        fixture.git(&["branch", "old-name"]);
    });
    ours.repo().rename_branch("old-name", "new-name").unwrap();
    gits.git(&["branch", "-m", "old-name", "new-name"]);
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("refs/heads/new-name") && !ours.state().contains("old-name"));
}

// Stashes.

fn with_changes(fixture: &Fixture) {
    one_commit(fixture);
    fixture.write("a.txt", "one, changed\n");
    fixture.write("new.txt", "not yet known to git\n");
}

#[test]
fn stashing_is_git_stash_push_and_what_is_put_away_is_listed() {
    let (ours, gits) = twins(with_changes);
    assert!(ours.repo().stash(Some("half an idea"), false).unwrap());
    gits.git(&["stash", "push", "-q", "-m", "half an idea"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("a.txt"), "one\n", "the change is put away");
    assert!(
        ours.root().join("new.txt").exists(),
        "what git does not know is left"
    );

    let stashes = ours.repo().stashes().unwrap();
    assert_eq!(stashes.len(), 1);
    assert_eq!(stashes[0].index, 0);
    assert_eq!(stashes[0].name, "stash@{0}");
    assert!(
        stashes[0].message.ends_with("half an idea"),
        "{:?}",
        stashes[0]
    );
    assert_eq!(
        stashes[0].commit,
        ours.git(&["rev-parse", "stash@{0}"]).trim()
    );
}

#[test]
fn stashing_can_take_what_git_does_not_know_too() {
    let (ours, gits) = twins(with_changes);
    assert!(ours.repo().stash(None, true).unwrap());
    gits.git(&["stash", "push", "-q", "-u"]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.root().join("new.txt").exists());
}

#[test]
fn a_stash_of_some_files_is_git_stash_push_with_those_paths() {
    let (ours, gits) = twins(|fixture| {
        with_changes(fixture);
        fixture.write("b.txt", "two, changed\n");
    });
    assert!(
        ours.repo()
            .stash_some(Some("just a"), false, &["a.txt".to_string()])
            .unwrap()
    );
    gits.git(&["stash", "push", "-q", "-m", "just a", "--", "a.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("a.txt"), "one\n", "the file named is put away");
    assert_eq!(ours.read("b.txt"), "two, changed\n", "the other is left");
    assert_eq!(ours.repo().stashes().unwrap()[0].files, vec!["a.txt"]);
}

#[test]
fn a_stash_of_some_files_can_take_a_new_file_and_leave_the_rest() {
    let (ours, gits) = twins(|fixture| {
        with_changes(fixture);
        fixture.write("other.txt", "also new\n");
    });
    assert!(
        ours.repo()
            .stash_some(None, true, &["new.txt".to_string()])
            .unwrap()
    );
    gits.git(&["stash", "push", "-q", "-u", "--", "new.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.root().join("new.txt").exists());
    assert!(ours.root().join("other.txt").exists());
    assert_eq!(ours.read("a.txt"), "one, changed\n");
}

#[test]
fn a_stash_of_files_with_nothing_changed_in_them_puts_nothing_away() {
    let (ours, gits) = twins(with_changes);
    assert!(
        !ours
            .repo()
            .stash_some(None, false, &["b.txt".to_string()])
            .unwrap()
    );
    assert_eq!(ours.repo().stashes().unwrap(), vec![]);
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn with_nothing_changed_there_is_nothing_to_stash() {
    let (ours, gits) = twins(one_commit);
    assert!(!ours.repo().stash(Some("nothing"), false).unwrap());
    assert_eq!(ours.repo().stashes().unwrap(), vec![]);
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn each_stash_is_listed_with_the_files_it_holds_known_to_git_or_not() {
    let (ours, _) = twins(one_commit);
    // Staged, changed, and gone, in a folder too.
    ours.write("a.txt", "one, changed\n");
    ours.write("dir/c.txt", "three\n");
    ours.git(&["add", "dir/c.txt"]);
    ours.git(&["rm", "-q", "b.txt"]);
    assert!(ours.repo().stash(Some("tracked"), false).unwrap());
    // A file git does not know, alone, and with one a name could be
    // confused by.
    ours.write("only new.txt", "new\n");
    // Windows has no file of such a name.
    let odd = if cfg!(windows) {
        "line break.txt"
    } else {
        "line\nbreak.txt"
    };
    ours.write(odd, "odd\n");
    assert!(ours.repo().stash(Some("untracked"), true).unwrap());
    // Both kinds at once.
    ours.write("a.txt", "one, again\n");
    ours.write("fresh.txt", "fresh\n");
    assert!(ours.repo().stash(None, true).unwrap());

    let stashes = ours.repo().stashes().unwrap();
    let files: Vec<Vec<&str>> = stashes
        .iter()
        .map(|stash| stash.files.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(
        files,
        vec![
            vec!["a.txt", "fresh.txt"],
            vec![odd, "only new.txt"],
            vec!["a.txt", "b.txt", "dir/c.txt"],
        ]
    );
    assert_eq!(
        stashes.iter().map(|stash| stash.index).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert!(stashes[2].message.ends_with("tracked"), "{:?}", stashes[2]);
}

fn two_stashes(fixture: &Fixture) {
    one_commit(fixture);
    fixture.write("a.txt", "the older idea\n");
    fixture.git(&["stash", "push", "-q", "-m", "older"]);
    fixture.write("b.txt", "the newer idea\n");
    fixture.git(&["stash", "push", "-q", "-m", "newer"]);
}

#[test]
fn applying_a_stash_brings_it_back_and_keeps_it() {
    let (ours, gits) = twins(two_stashes);
    ours.repo().stash_apply(1).unwrap();
    gits.git(&["stash", "apply", "-q", "stash@{1}"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("a.txt"), "the older idea\n");
    assert_eq!(ours.repo().stashes().unwrap().len(), 2);
}

#[test]
fn popping_a_stash_brings_it_back_and_lets_it_go() {
    let (ours, gits) = twins(two_stashes);
    ours.repo().stash_pop(0).unwrap();
    gits.git(&["stash", "pop", "-q", "stash@{0}"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("b.txt"), "the newer idea\n");
    let left = ours.repo().stashes().unwrap();
    assert_eq!(left.len(), 1);
    assert!(left[0].message.ends_with("older"), "{left:?}");
}

#[test]
fn dropping_a_stash_lets_it_go_without_bringing_it_back() {
    let (ours, gits) = twins(two_stashes);
    ours.repo().stash_drop(1).unwrap();
    gits.git(&["stash", "drop", "-q", "stash@{1}"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("a.txt"), "one\n");
    assert_eq!(ours.repo().stashes().unwrap().len(), 1);
    // One that is not there is refused in git's words.
    assert!(matches!(ours.repo().stash_drop(5), Err(Error::Failed(_))));
}

// Conflicts.

fn merge_that_stops(fixture: &Fixture) {
    one_commit(fixture);
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("a.txt", "theirs\n");
    fixture.commit("theirs");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write("a.txt", "ours\n");
    fixture.commit("ours");
    assert!(
        fixture.try_git(&["merge", "-q", "side"]).is_err(),
        "the merge stops"
    );
}

#[test]
fn a_conflict_is_settled_by_taking_one_side_whole() {
    let (ours, gits) = twins(merge_that_stops);
    ours.repo().resolve("a.txt", Resolve::Theirs).unwrap();
    gits.git(&["checkout", "--theirs", "--", "a.txt"]);
    gits.git(&["add", "a.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("a.txt"), "theirs\n");
    assert!(
        !ours
            .repo()
            .status()
            .unwrap()
            .entries
            .iter()
            .any(|entry| entry.conflicted)
    );

    let (ours, gits) = twins(merge_that_stops);
    ours.repo().resolve("a.txt", Resolve::Ours).unwrap();
    gits.git(&["checkout", "--ours", "--", "a.txt"]);
    gits.git(&["add", "a.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("a.txt"), "ours\n");
}

/// A merge that stops on one file with two conflicts far apart: line 2
/// and line 19 of twenty, each changed one way here and another way on
/// `side`.
fn merge_that_stops_twice(fixture: &Fixture) {
    fixture.write("a.txt", &twenty());
    fixture.write("b.txt", "two\n");
    fixture.commit("first");
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write(
        "a.txt",
        &with_line(&with_line(&twenty(), 2, "theirs 2"), 19, "theirs 19"),
    );
    fixture.commit("theirs");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write(
        "a.txt",
        &with_line(&with_line(&twenty(), 2, "ours 2"), 19, "ours 19"),
    );
    fixture.commit("ours");
    assert!(
        fixture.try_git(&["merge", "-q", "side"]).is_err(),
        "the merge stops"
    );
}

fn conflicted(fixture: &Fixture) -> bool {
    fixture
        .repo()
        .status()
        .unwrap()
        .entries
        .iter()
        .any(|entry| entry.conflicted)
}

#[test]
fn the_conflicts_in_a_file_are_the_blocks_git_marked() {
    let fixture = Fixture::new();
    merge_that_stops_twice(&fixture);
    let found = fixture.repo().conflicts("a.txt").unwrap();
    assert_eq!(found.regions.len(), 2);
    let [first, second] = found.regions.as_slice() else {
        unreachable!()
    };
    assert_eq!((first.start_line, first.end_line), (1, 5));
    assert_eq!(first.ours, ["ours 2\n"]);
    assert_eq!(first.theirs, ["theirs 2\n"]);
    assert_eq!(first.ours_label, "HEAD");
    assert_eq!(first.theirs_label, "side");
    assert_eq!(first.base, None);
    assert_eq!((second.start_line, second.end_line), (22, 26));
    assert_eq!(second.ours, ["ours 19\n"]);
    assert_eq!(second.theirs, ["theirs 19\n"]);
    // A file with none has none.
    assert!(
        fixture
            .repo()
            .conflicts("b.txt")
            .unwrap()
            .regions
            .is_empty()
    );
}

#[test]
fn conflicts_are_settled_one_at_a_time_and_the_file_is_staged_when_none_are_left() {
    let (ours, gits) = twins(merge_that_stops_twice);
    let expected = with_line(&with_line(&twenty(), 2, "ours 2"), 19, "theirs 19");

    ours.repo()
        .resolve_region("a.txt", 0, None, Take::Ours)
        .unwrap();
    let left = ours.repo().conflicts("a.txt").unwrap();
    assert_eq!(left.regions.len(), 1, "the other is as it was");
    assert_eq!(left.regions[0].theirs, ["theirs 19\n"]);
    assert!(
        ours.read("a.txt")
            .starts_with(&expected[..expected.find("line 18").unwrap()]),
        "{}",
        ours.read("a.txt")
    );
    assert!(conflicted(&ours), "not staged while a conflict is left");

    // What was the second is now the first.
    assert!(matches!(
        ours.repo().resolve_region("a.txt", 1, None, Take::Ours),
        Err(Error::Refused(_))
    ));
    ours.repo()
        .resolve_region("a.txt", 0, None, Take::Theirs)
        .unwrap();
    assert_eq!(ours.read("a.txt"), expected);
    assert!(!conflicted(&ours));

    // A person who made the same edit and added the file.
    gits.write("a.txt", &expected);
    gits.git(&["add", "a.txt"]);
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn both_sides_can_be_taken_and_with_diff3_the_base() {
    let steps = |fixture: &Fixture| {
        fixture.git(&["config", "merge.conflictStyle", "diff3"]);
        merge_that_stops_twice(fixture);
    };
    let (ours, gits) = twins(steps);
    let found = ours.repo().conflicts("a.txt").unwrap();
    assert_eq!(
        found.regions[0].base.as_deref(),
        Some(&["line 2\n".to_string()][..])
    );
    assert!(found.regions[0].base_label.is_some());

    ours.repo()
        .resolve_region("a.txt", 0, None, Take::Base)
        .unwrap();
    ours.repo()
        .resolve_region("a.txt", 0, None, Take::Both)
        .unwrap();
    let expected = with_line(&twenty(), 19, "ours 19\ntheirs 19");
    assert_eq!(ours.read("a.txt"), expected);
    gits.write("a.txt", &expected);
    gits.git(&["add", "a.txt"]);
    assert_eq!(ours.state(), gits.state());

    // Without diff3 there is no base to take, and nothing changes.
    let fixture = Fixture::new();
    merge_that_stops_twice(&fixture);
    let was = fixture.read("a.txt");
    assert!(matches!(
        fixture.repo().resolve_region("a.txt", 0, None, Take::Base),
        Err(Error::Refused(_))
    ));
    assert_eq!(fixture.read("a.txt"), was);
}

#[test]
fn a_marker_size_the_attributes_set_is_the_one_read() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "a.txt conflict-marker-size=10\n");
    merge_that_stops_twice(&fixture);
    assert!(fixture.read("a.txt").contains("<<<<<<<<<< HEAD\n"));
    let found = fixture.repo().conflicts("a.txt").unwrap();
    assert_eq!(found.regions.len(), 2);
    fixture
        .repo()
        .resolve_region("a.txt", 1, None, Take::Ours)
        .unwrap();
    fixture
        .repo()
        .resolve_region("a.txt", 0, None, Take::Ours)
        .unwrap();
    assert_eq!(
        fixture.read("a.txt"),
        with_line(&with_line(&twenty(), 2, "ours 2"), 19, "ours 19")
    );
    assert!(!conflicted(&fixture));
}

#[test]
fn line_endings_of_crlf_are_kept() {
    let fixture = Fixture::new();
    let crlf = |text: String| text.replace('\n', "\r\n");
    fixture.write("a.txt", &crlf(twenty()));
    fixture.commit("first");
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("a.txt", &crlf(with_line(&twenty(), 2, "theirs 2")));
    fixture.commit("theirs");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write("a.txt", &crlf(with_line(&twenty(), 2, "ours 2")));
    fixture.commit("ours");
    assert!(fixture.try_git(&["merge", "-q", "side"]).is_err());
    let found = fixture.repo().conflicts("a.txt").unwrap();
    assert_eq!(found.regions[0].theirs, ["theirs 2\r\n"]);
    fixture
        .repo()
        .resolve_region("a.txt", 0, None, Take::Theirs)
        .unwrap();
    assert_eq!(
        fs::read(fixture.root().join("a.txt")).unwrap(),
        crlf(with_line(&twenty(), 2, "theirs 2")).into_bytes()
    );
}

#[test]
fn a_block_named_by_a_key_that_no_longer_matches_is_refused_and_nothing_changes() {
    let fixture = Fixture::new();
    merge_that_stops_twice(&fixture);
    let read = fixture.repo().conflicts("a.txt").unwrap();
    let (first, second) = (&read.regions[0], &read.regions[1]);
    assert_ne!(first.key, second.key, "each block has a key of its own");
    assert_eq!(
        fixture.repo().conflicts("a.txt").unwrap().regions[0].key,
        first.key,
        "and the same block read again has the same key"
    );

    // Someone settles the first block in the file after it was read:
    // what was the second is now numbered 0.
    let text = fixture.read("a.txt");
    let start = text.find("<<<<<<<").unwrap();
    let end = text.find(">>>>>>> side\n").unwrap() + ">>>>>>> side\n".len();
    let edited = format!("{}ours 2\n{}", &text[..start], &text[end..]);
    fixture.write("a.txt", &edited);

    assert!(matches!(
        fixture
            .repo()
            .resolve_region("a.txt", 0, Some(&first.key), Take::Theirs),
        Err(Error::Refused(_))
    ));
    assert_eq!(fixture.read("a.txt"), edited, "nothing was settled");

    // Its own key still names it, at the number it has now... no: its
    // line moved, so its key changed too, and the old one is refused.
    assert!(matches!(
        fixture
            .repo()
            .resolve_region("a.txt", 0, Some(&second.key), Take::Theirs),
        Err(Error::Refused(_))
    ));
    let now = fixture.repo().conflicts("a.txt").unwrap();
    fixture
        .repo()
        .resolve_region("a.txt", 0, Some(&now.regions[0].key), Take::Theirs)
        .unwrap();
    assert_eq!(
        fixture.read("a.txt"),
        with_line(&with_line(&twenty(), 2, "ours 2"), 19, "theirs 19")
    );
}
