//! Submodules: listing a repository's with where each is and how it
//! stands, and checking them out as the repository records them. The
//! update is made by drift in one repository and by git itself in its
//! twin, which must end up the same.
//!
//! A submodule here is a repository in a folder beside the fixture's,
//! reached by a relative path, so cloning it is git's file transport.
//! git refuses that unless told otherwise; the tests tell it through
//! the environment, and drift itself never overrides the setting.

mod common;

use std::fs;
use std::path::Path;

use common::{Fixture, twins};
use drift_git::{Entry, Repo, Submodule, SubmoduleChanges, SubmoduleState};

/// What lets git clone from a folder, for the fixture's own git.
const ALLOW: [&str; 2] = ["-c", "protocol.file.allow=always"];

/// The fixture's git, told to allow the file transport.
fn git(fixture: &Fixture, dir: &Path, args: &[&str]) -> String {
    let mut all = ALLOW.to_vec();
    all.extend_from_slice(args);
    fixture.git_in(dir, &all)
}

/// The repository as drift sees it, with the file transport allowed
/// through the environment, as a person's settings would.
fn repo(fixture: &Fixture) -> Repo {
    let git = fixture
        .drift()
        .with_env("GIT_CONFIG_COUNT", "1")
        .with_env("GIT_CONFIG_KEY_0", "protocol.file.allow")
        .with_env("GIT_CONFIG_VALUE_0", "always");
    Repo::discover(&git, &fixture.root()).unwrap()
}

/// `lib`, a repository of two commits beside the fixture's.
fn library(fixture: &Fixture) {
    let lib = fixture.top().join("lib");
    fs::create_dir_all(&lib).unwrap();
    fixture.git_in(&lib, &["init", "-q", "-b", "main"]);
    fs::write(lib.join("a.txt"), "one\n").unwrap();
    fixture.git_in(&lib, &["add", "-A"]);
    fixture.git_in(&lib, &["commit", "-q", "-m", "lib one"]);
    fs::write(lib.join("a.txt"), "two\n").unwrap();
    fixture.git_in(&lib, &["commit", "-q", "-am", "lib two"]);
}

/// A repository with `lib` as a submodule at `deps/lib`, checked out
/// at lib's second commit, and committed.
fn with_a_submodule(fixture: &Fixture) {
    library(fixture);
    fixture.write("x.txt", "x\n");
    fixture.commit("first");
    git(
        fixture,
        &fixture.root(),
        &["submodule", "add", "-q", "../lib", "deps/lib"],
    );
    fixture.commit("with lib");
}

/// The same, but as it is just after cloning: the submodule is
/// recorded and not checked out. The repository is filled from a
/// `source` beside it with no remote set, so its relative URL still
/// reaches `lib`.
fn not_yet_initialized(fixture: &Fixture) {
    library(fixture);
    let source = fixture.top().join("source");
    fs::create_dir_all(&source).unwrap();
    fixture.git_in(&source, &["init", "-q", "-b", "main"]);
    fs::write(source.join("x.txt"), "x\n").unwrap();
    git(
        fixture,
        &source,
        &["submodule", "add", "-q", "../lib", "deps/lib"],
    );
    fixture.git_in(&source, &["add", "-A"]);
    fixture.git_in(&source, &["commit", "-q", "-m", "with lib"]);
    fixture.git(&["fetch", "-q", source.to_str().unwrap(), "main"]);
    fixture.git(&["reset", "-q", "--hard", "FETCH_HEAD"]);
}

fn only(submodules: &[Submodule]) -> &Submodule {
    assert_eq!(submodules.len(), 1, "{submodules:?}");
    &submodules[0]
}

fn lib_head(fixture: &Fixture) -> String {
    fixture
        .git_in(&fixture.root().join("deps/lib"), &["rev-parse", "HEAD"])
        .trim()
        .to_string()
}

#[test]
fn a_repository_with_none_lists_none() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    assert_eq!(fixture.repo().submodules().unwrap(), vec![]);
}

#[test]
fn a_submodule_checked_out_where_it_is_recorded_is_up_to_date() {
    let fixture = Fixture::new();
    with_a_submodule(&fixture);
    let second = lib_head(&fixture);
    let listed = fixture.repo().submodules().unwrap();
    let lib = only(&listed);
    assert_eq!(lib.name, "deps/lib");
    assert_eq!(lib.path, "deps/lib");
    assert_eq!(lib.url.as_deref(), Some("../lib"));
    assert_eq!(lib.recorded, second);
    assert_eq!(lib.checked_out.as_deref(), Some(second.as_str()));
    assert_eq!(lib.state, SubmoduleState::UpToDate);
}

#[test]
fn a_submodule_not_yet_checked_out_is_not_initialized() {
    let fixture = Fixture::new();
    not_yet_initialized(&fixture);
    let listed = fixture.repo().submodules().unwrap();
    let lib = only(&listed);
    assert_eq!(lib.path, "deps/lib");
    assert_eq!(lib.url.as_deref(), Some("../lib"));
    assert_eq!(lib.recorded.len(), 40);
    assert_eq!(lib.checked_out, None, "not the repository around it");
    assert_eq!(lib.state, SubmoduleState::NotInitialized);
}

#[test]
fn a_submodule_at_another_commit_has_moved() {
    let fixture = Fixture::new();
    with_a_submodule(&fixture);
    let recorded = lib_head(&fixture);
    fixture.git_in(
        &fixture.root().join("deps/lib"),
        &["checkout", "-q", "HEAD~1"],
    );
    let moved = lib_head(&fixture);
    let listed = fixture.repo().submodules().unwrap();
    let lib = only(&listed);
    assert_eq!(lib.recorded, recorded);
    assert_eq!(lib.checked_out.as_deref(), Some(moved.as_str()));
    assert_eq!(lib.state, SubmoduleState::Moved);
}

#[test]
fn a_submodule_with_changes_of_its_own_has_changed() {
    let fixture = Fixture::new();
    with_a_submodule(&fixture);
    fs::write(fixture.root().join("deps/lib/a.txt"), "changed\n").unwrap();
    assert_eq!(
        only(&fixture.repo().submodules().unwrap()).state,
        SubmoduleState::Changed
    );
}

#[test]
fn a_submodule_with_only_new_files_has_changed() {
    let fixture = Fixture::new();
    with_a_submodule(&fixture);
    fs::write(fixture.root().join("deps/lib/new.txt"), "new\n").unwrap();
    assert_eq!(
        only(&fixture.repo().submodules().unwrap()).state,
        SubmoduleState::Changed
    );
}

#[test]
fn changes_a_person_told_git_to_ignore_are_still_seen() {
    let fixture = Fixture::new();
    with_a_submodule(&fixture);
    fixture.git(&["config", "submodule.deps/lib.ignore", "all"]);
    fs::write(fixture.root().join("deps/lib/a.txt"), "changed\n").unwrap();
    assert_eq!(
        only(&fixture.repo().submodules().unwrap()).state,
        SubmoduleState::Changed,
        "what update could lose is not hidden by a setting about what status shows"
    );
}

fn entry<'a>(entries: &'a [Entry], path: &str) -> &'a Entry {
    entries
        .iter()
        .find(|entry| entry.path == path)
        .unwrap_or_else(|| panic!("no entry for {path} in {entries:?}"))
}

#[test]
fn status_keeps_what_has_changed_in_a_submodule() {
    let fixture = Fixture::new();
    with_a_submodule(&fixture);
    fixture.write("x.txt", "changed\n");
    let status = fixture.repo().status().unwrap();
    assert_eq!(
        entry(&status.entries, "x.txt").submodule,
        None,
        "a file is no submodule"
    );
    let lib = fixture.root().join("deps/lib");
    fixture.git_in(&lib, &["checkout", "-q", "HEAD~1"]);
    let status = fixture.repo().status().unwrap();
    assert_eq!(
        entry(&status.entries, "deps/lib").submodule,
        Some(SubmoduleChanges {
            commit_changed: true,
            modified: false,
            untracked: false,
        })
    );
    fs::write(lib.join("a.txt"), "changed\n").unwrap();
    fs::write(lib.join("new.txt"), "new\n").unwrap();
    let status = fixture.repo().status().unwrap();
    assert_eq!(
        entry(&status.entries, "deps/lib").submodule,
        Some(SubmoduleChanges {
            commit_changed: true,
            modified: true,
            untracked: true,
        })
    );
}

/// What two repositories' submodules must agree on, beyond what
/// [`Fixture::state`] already compares.
fn submodule_state(fixture: &Fixture) -> String {
    let lib = fixture.root().join("deps/lib");
    let head = fixture
        .try_git_in(&lib, &["rev-parse", "HEAD"])
        .unwrap_or_default();
    let status = fixture
        .try_git_in(&lib, &["status", "--porcelain=v1"])
        .unwrap_or_default();
    format!("{}{head}{status}", fixture.state())
}

#[test]
fn updating_with_init_is_git_submodule_update_init() {
    let (ours, gits) = twins(not_yet_initialized);
    repo(&ours).update_submodules(true, &[]).unwrap();
    git(
        &gits,
        &gits.root(),
        &["submodule", "update", "--init", "-q"],
    );
    assert_eq!(submodule_state(&ours), submodule_state(&gits));
    let listed = repo(&ours).submodules().unwrap();
    assert_eq!(only(&listed).state, SubmoduleState::UpToDate);
    assert_eq!(ours.read("deps/lib/a.txt"), "two\n");
}

#[test]
fn updating_a_moved_submodule_checks_out_what_is_recorded() {
    let (ours, gits) = twins(|fixture| {
        with_a_submodule(fixture);
        fixture.git_in(
            &fixture.root().join("deps/lib"),
            &["checkout", "-q", "HEAD~1"],
        );
    });
    repo(&ours).update_submodules(false, &["deps/lib"]).unwrap();
    git(
        &gits,
        &gits.root(),
        &["submodule", "update", "-q", "--", "deps/lib"],
    );
    assert_eq!(submodule_state(&ours), submodule_state(&gits));
    assert_eq!(
        only(&repo(&ours).submodules().unwrap()).state,
        SubmoduleState::UpToDate
    );
}

#[test]
fn updating_without_init_leaves_one_not_initialized_as_it_is() {
    let (ours, gits) = twins(not_yet_initialized);
    repo(&ours).update_submodules(false, &[]).unwrap();
    git(&gits, &gits.root(), &["submodule", "update", "-q"]);
    assert_eq!(submodule_state(&ours), submodule_state(&gits));
    assert_eq!(
        only(&repo(&ours).submodules().unwrap()).state,
        SubmoduleState::NotInitialized
    );
}

#[test]
fn updating_over_changes_git_would_lose_is_refused_by_git() {
    let fixture = Fixture::new();
    with_a_submodule(&fixture);
    let lib = fixture.root().join("deps/lib");
    fixture.git_in(&lib, &["checkout", "-q", "HEAD~1"]);
    fs::write(lib.join("a.txt"), "mine\n").unwrap();
    assert!(repo(&fixture).update_submodules(false, &[]).is_err());
    assert_eq!(
        fs::read_to_string(lib.join("a.txt")).unwrap(),
        "mine\n",
        "nothing is lost"
    );
}
