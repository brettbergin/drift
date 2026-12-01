//! Fetching, pulling, and pushing, against a remote that is a folder
//! beside the repository. Each is done by drift in one repository and
//! by git itself in its twin, which must end up the same; and a push
//! never overwrites what it has not seen.

mod common;

use std::fs;
use std::path::Path;

use common::{Fixture, twins};
use drift_git::{Error, Git, Push, Repo};

/// A repository with one commit that follows `origin`, a bare
/// repository beside it.
fn with_a_remote(fixture: &Fixture) {
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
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
}

/// Someone else pushes a commit that changes `file` to `text`.
fn someone_else_pushes(fixture: &Fixture, file: &str, text: &str) {
    let other = fixture.top().join("other");
    if !other.exists() {
        let origin = fixture.top().join("origin.git");
        fixture.git_in(
            &fixture.top(),
            &[
                "clone",
                "-q",
                origin.to_str().unwrap(),
                other.to_str().unwrap(),
            ],
        );
    }
    fixture.git_in(&other, &["pull", "-q"]);
    fs::write(other.join(file), text).unwrap();
    fixture.git_in(&other, &["add", "-A"]);
    fixture.git_in(&other, &["commit", "-q", "-m", "theirs"]);
    fixture.git_in(&other, &["push", "-q"]);
}

/// What the remote's `main` is at.
fn remote_main(fixture: &Fixture) -> String {
    fixture
        .git_in(&fixture.top().join("origin.git"), &["rev-parse", "main"])
        .trim()
        .to_string()
}

#[test]
fn fetching_is_git_fetch() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        someone_else_pushes(fixture, "b.txt", "theirs\n");
    });
    ours.repo().fetch().unwrap();
    gits.git(&["fetch", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        ours.git(&["rev-parse", "origin/main"]).trim(),
        remote_main(&ours)
    );
    assert_eq!(ours.repo().status().unwrap().head.behind, 1);
    assert!(
        !ours.root().join("b.txt").exists(),
        "fetched, not yet in the folder"
    );
}

#[test]
fn pulling_is_git_pull() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        someone_else_pushes(fixture, "b.txt", "theirs\n");
    });
    ours.repo().pull().unwrap();
    gits.git(&["pull", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("b.txt"), "theirs\n");
    assert_eq!(ours.head(), remote_main(&ours));
}

#[test]
fn pushing_is_git_push() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        fixture.write("a.txt", "two\n");
        fixture.commit("second");
    });
    ours.repo().push(Push::Plain).unwrap();
    gits.git(&["push", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(remote_main(&ours), ours.head());
    assert_eq!(remote_main(&gits), gits.head());
}

#[test]
fn a_branch_that_follows_nothing_is_pushed_to_one_of_its_name_and_follows_it() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        fixture.git(&["switch", "-q", "-c", "topic"]);
        fixture.write("a.txt", "topic\n");
        fixture.commit("on topic");
    });
    ours.repo().push(Push::SetUpstream).unwrap();
    gits.git(&["push", "-q", "-u", "origin", "topic"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        ours.repo().status().unwrap().head.upstream.as_deref(),
        Some("origin/topic")
    );
}

/// The last commit here has been replaced, and meanwhile someone else
/// has pushed: the remote has a commit this repository has never seen.
fn rewritten_while_someone_else_pushed(fixture: &Fixture) {
    with_a_remote(fixture);
    fixture.write("a.txt", "two\n");
    fixture.commit("second");
    fixture.git(&["push", "-q"]);
    someone_else_pushes(fixture, "b.txt", "theirs\n");
    fixture.write("a.txt", "two, said better\n");
    fixture.git(&["add", "-A"]);
    fixture.git(&["commit", "-q", "--amend", "-m", "second, said better"]);
}

#[test]
fn a_push_that_would_overwrite_is_refused() {
    let (ours, gits) = twins(rewritten_while_someone_else_pushed);
    let theirs = remote_main(&ours);
    let refused = ours.repo().push(Push::Plain);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(remote_main(&ours), theirs);
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn even_when_told_to_overwrite_a_push_does_not_overwrite_what_it_has_not_seen() {
    let (ours, gits) = twins(rewritten_while_someone_else_pushed);
    let theirs = remote_main(&ours);
    // The remote is not where this repository last saw it: someone's
    // commit would be lost unseen.
    let refused = ours.repo().push(Push::ForceWithLease);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(remote_main(&ours), theirs, "their commit is still there");
    assert!(gits.try_git(&["push", "-q", "--force-with-lease"]).is_err());
    assert_eq!(ours.state(), gits.state());

    // Seen (fetched), it can be overwritten, on purpose.
    ours.repo().fetch().unwrap();
    gits.git(&["fetch", "-q"]);
    ours.repo().push(Push::ForceWithLease).unwrap();
    gits.git(&["push", "-q", "--force-with-lease"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(remote_main(&ours), ours.head());
}

/// A git that writes down what it is told, a line to a run, and then
/// does it.
#[cfg(unix)]
fn recording_git(fixture: &Fixture, log: &Path) -> Git {
    use std::os::unix::fs::PermissionsExt;
    let real = Git::find(&[]).unwrap().program().to_path_buf();
    let wrapper = fixture.top().join("recording-git");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let mut git = Git::at(wrapper);
    for (key, value) in common::environment(&fixture.top().join("home")) {
        git = git.with_env(&key, &value);
    }
    git
}

#[cfg(unix)]
#[test]
fn git_is_never_told_to_force_a_push_without_a_lease() {
    let fixture = Fixture::new();
    rewritten_while_someone_else_pushed(&fixture);
    let log = fixture.top().join("told.log");
    let repo = Repo::discover(&recording_git(&fixture, &log), &fixture.root()).unwrap();
    let _ = repo.push(Push::Plain);
    let _ = repo.push(Push::ForceWithLease);
    repo.fetch().unwrap();
    repo.push(Push::ForceWithLease).unwrap();
    let _ = repo.push(Push::SetUpstream);

    let told = fs::read_to_string(&log).unwrap();
    let pushes: Vec<&str> = told
        .lines()
        .filter(|line| line.split(' ').any(|word| word == "push"))
        .collect();
    assert_eq!(pushes.len(), 4, "{told}");
    for push in &pushes {
        for word in push.split(' ') {
            assert!(
                word != "--force" && word != "-f" && !word.starts_with("+"),
                "a push was forced: {push}"
            );
        }
    }
    assert_eq!(
        pushes
            .iter()
            .filter(|push| push.contains("--force-with-lease"))
            .count(),
        2,
        "{told}"
    );
}

#[test]
fn with_no_remote_there_is_nowhere_to_push_and_git_says_so() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    let refused = fixture.repo().push(Push::Plain);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
}
