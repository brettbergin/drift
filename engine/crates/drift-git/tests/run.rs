//! Running git: finding the program and a repository, and what comes
//! back when git says no.
// What only its Unix tests use.
#![cfg_attr(windows, allow(unused_imports))]

mod common;

use std::fs;
use std::path::PathBuf;

use common::Fixture;
use drift_git::{Error, Git, Repo};

#[test]
fn git_is_found_and_says_which_it_is() {
    let git = Git::find(&[]).expect("there is a git on this machine");
    let version = git.version().expect("it answers");
    let first = version.split('.').next().unwrap_or("");
    assert!(
        version.contains('.') && !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()),
        "a version is numbers with dots between: {version:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_git_in_a_folder_that_is_named_is_found_before_any_other() {
    let fixture = Fixture::folder();
    let tools = fixture.top().join("tools");
    fs::create_dir_all(&tools).unwrap();
    let program = tools.join("git");
    fs::write(&program, "#!/bin/sh\necho 'git version 99.1.2 (a test)'\n").unwrap();
    make_runnable(&program);
    let git = Git::find(&[PathBuf::from("/nonexistent/folder"), tools]).expect("it is there");
    assert_eq!(git.program(), program.as_path());
    assert_eq!(git.version().expect("it answers"), "99.1.2");
}

#[cfg(unix)]
fn make_runnable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_program_that_is_not_there_is_no_git() {
    let git = Git::at("/nonexistent/folder/git");
    assert!(
        matches!(git.version(), Err(Error::NoGit)),
        "{:?}",
        git.version()
    );
}

#[test]
fn a_repository_is_found_from_any_folder_inside_it() {
    let fixture = Fixture::new();
    fixture.write("src/deep/file.txt", "x\n");
    let repo =
        Repo::discover(&fixture.drift(), &fixture.root().join("src/deep")).expect("it is in one");
    assert_eq!(repo.root(), fixture.root().as_path());
}

#[test]
fn a_folder_that_is_in_no_repository_says_so() {
    let fixture = Fixture::folder();
    let found = Repo::discover(&fixture.drift(), &fixture.root());
    assert!(
        matches!(&found, Err(Error::NotARepository(path)) if path == &fixture.root()),
        "{found:?}"
    );
}

#[test]
fn what_git_refuses_comes_back_in_gits_own_words() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    let refused = fixture.repo().switch("no-such-branch");
    let Err(Error::Failed(failure)) = &refused else {
        panic!("switching to a branch that is not there was not refused: {refused:?}");
    };
    assert!(failure.message.contains("no-such-branch"), "{failure:?}");
    assert!(failure.command.starts_with("git switch"), "{failure:?}");
    assert!(
        failure.status.is_some_and(|status| status != 0),
        "{failure:?}"
    );
    // And said to a person, it is what git said.
    assert!(refused.unwrap_err().to_string().contains("no-such-branch"));
}

#[test]
fn only_the_lines_git_writes_to_say_how_far_it_has_got_are_read() {
    use drift_git::Progress;
    let read = |line: &str| {
        Progress::read(line).map(|progress| (progress.phase, progress.done, progress.total))
    };
    let said = |phase: &str, done: u64, total: Option<u64>| Some((phase.to_string(), done, total));
    assert_eq!(
        read("Receiving objects:  45% (9/20), 1.20 MiB | 2.00 MiB/s"),
        said("Receiving objects", 9, Some(20))
    );
    assert_eq!(
        read("remote: Counting objects: 100% (32/32), done.        "),
        said("Counting objects", 32, Some(32))
    );
    assert_eq!(
        read("remote: Enumerating objects: 5, done."),
        said("Enumerating objects", 5, None)
    );
    assert_eq!(
        read("Resolving deltas:   0% (0/7)"),
        said("Resolving deltas", 0, Some(7))
    );
    assert_eq!(
        read("Enumerating objects: 3"),
        said("Enumerating objects", 3, None)
    );
    // In whatever language git speaks.
    assert_eq!(
        read("Empfange Objekte:  50% (1/2)"),
        said("Empfange Objekte", 1, Some(2))
    );
    for other in [
        "",
        "fatal: could not read from remote repository.",
        "error: failed to push some refs to '/tmp/origin.git'",
        "hint: Updates were rejected because the remote contains work",
        "warning: 3 refs were not fetched",
        "To /tmp/origin.git",
        " ! [rejected]        main -> main (fetch first)",
        "From /tmp/origin",
        "   1234567..89abcde  main       -> origin/main",
        "remote: ",
        "Receiving objects: lots",
        "Receiving objects:  45% (9 of 20)",
        "error: 12",
        "branch 'main' set up to track 'origin/main'.",
    ] {
        assert_eq!(read(other), None, "{other:?}");
    }
    let progress = |done, total| Progress {
        phase: "Writing objects".to_string(),
        done,
        total,
    };
    assert_eq!(progress(9, Some(20)).percent(), Some(45));
    assert_eq!(progress(20, Some(20)).percent(), Some(100));
    assert_eq!(progress(0, Some(0)).percent(), Some(100));
    assert_eq!(progress(5, None).percent(), None);
}
