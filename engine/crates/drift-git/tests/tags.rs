//! Tags: listed, made, deleted, and pushed. Each is done by drift in one
//! repository and by git itself in its twin, which must end up the
//! same; and a name git would read as an option never reaches git.

mod common;

use common::{Fixture, twins};
use drift_git::{Error, Tag};

/// A repository with two commits.
fn two_commits(fixture: &Fixture) {
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    fixture.write("a.txt", "two\n");
    fixture.commit("second");
}

/// A repository with two commits that follows `origin`, a bare
/// repository beside it.
fn with_a_remote(fixture: &Fixture) {
    two_commits(fixture);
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

/// The remote's tags and what each is, as git lists them.
fn remote_tags(fixture: &Fixture, remote: &str) -> String {
    fixture.git_in(
        &fixture.top().join(remote),
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/tags",
        ],
    )
}

#[test]
fn tags_are_listed_in_order_of_name_with_what_each_is_on() {
    let fixture = Fixture::new();
    two_commits(&fixture);
    let second = fixture.head();
    let first = fixture.git(&["rev-parse", "HEAD~1"]).trim().to_string();
    fixture.git(&["tag", "v1.0", "HEAD~1"]);
    fixture.git(&["tag", "-a", "-m", "The second\n\nwith more said", "v2.0"]);
    let tags = fixture.repo().tags().unwrap();
    assert_eq!(
        tags.iter().map(|tag| tag.name.as_str()).collect::<Vec<_>>(),
        vec!["v1.0", "v2.0"]
    );
    let Tag {
        commit,
        annotated,
        message,
        time,
        ..
    } = &tags[0];
    assert_eq!(commit, &first);
    assert!(!annotated);
    assert_eq!(message, &None, "a lightweight tag says nothing");
    assert!(*time > 1_700_000_000, "when its commit was made: {time}");
    assert_eq!(tags[1].commit, second, "the commit, not the tag object");
    assert_ne!(
        tags[1].commit,
        fixture.git(&["rev-parse", "v2.0"]).trim(),
        "an annotated tag is an object of its own"
    );
    assert!(tags[1].annotated);
    assert_eq!(tags[1].message.as_deref(), Some("The second"));
    assert!(tags[1].time > 1_700_000_000, "when it was tagged");
}

#[test]
fn a_repository_with_no_tags_lists_none() {
    let fixture = Fixture::new();
    two_commits(&fixture);
    assert_eq!(fixture.repo().tags().unwrap(), Vec::<Tag>::new());
}

#[test]
fn a_lightweight_tag_is_git_tag() {
    let (ours, gits) = twins(two_commits);
    ours.repo().create_tag("here", None, None).unwrap();
    gits.git(&["tag", "here"]);
    assert_eq!(ours.state(), gits.state());
    ours.repo()
        .create_tag("back", Some("HEAD~1"), None)
        .unwrap();
    gits.git(&["tag", "back", "HEAD~1"]);
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("refs/tags/back"), "{}", ours.state());
}

#[test]
fn a_tag_with_a_message_is_annotated_and_is_git_tag_m() {
    let (ours, gits) = twins(two_commits);
    ours.repo()
        .create_tag("v1.0", Some("HEAD~1"), Some("The first release"))
        .unwrap();
    gits.git(&["tag", "-a", "-m", "The first release", "v1.0", "HEAD~1"]);
    assert_eq!(ours.state(), gits.state(), "the same tag object, even");
    assert_eq!(ours.git(&["cat-file", "-t", "v1.0"]).trim(), "tag");
}

#[test]
fn a_tag_that_is_there_already_is_refused_by_git() {
    let (ours, gits) = twins(|fixture| {
        two_commits(fixture);
        fixture.git(&["tag", "v1.0", "HEAD~1"]);
    });
    let refused = ours.repo().create_tag("v1.0", None, None);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(ours.state(), gits.state(), "refused, it is where it was");
}

#[test]
fn deleting_a_tag_is_git_tag_d() {
    let (ours, gits) = twins(|fixture| {
        two_commits(fixture);
        fixture.git(&["tag", "light"]);
        fixture.git(&["tag", "-a", "-m", "said", "heavy", "HEAD~1"]);
    });
    ours.repo().delete_tag("light").unwrap();
    gits.git(&["tag", "-d", "light"]);
    assert_eq!(ours.state(), gits.state());
    ours.repo().delete_tag("heavy").unwrap();
    gits.git(&["tag", "-d", "heavy"]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.state().contains("refs/tags"), "{}", ours.state());
    let refused = ours.repo().delete_tag("never-made");
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
}

#[test]
fn a_name_git_would_read_as_an_option_is_refused_before_git_is_asked() {
    let (ours, gits) = twins(|fixture| {
        two_commits(fixture);
        fixture.git(&["tag", "kept"]);
    });
    let repo = ours.repo();
    for refused in [
        repo.create_tag("-d", None, None),
        repo.create_tag("", None, None),
        repo.create_tag("fine", Some("--points-at"), None),
        repo.delete_tag("-l"),
        repo.delete_tag(""),
        repo.push_tag("--all"),
    ] {
        assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
    }
    assert_eq!(ours.state(), gits.state(), "nothing was made or lost");
}

#[test]
fn pushing_a_tag_is_git_push_of_that_tag_to_the_remote_the_branch_follows() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        fixture.git(&["tag", "-a", "-m", "One", "v1.0", "HEAD~1"]);
        fixture.git(&["tag", "not-this-one"]);
    });
    ours.repo().push_tag("v1.0").unwrap();
    gits.git(&["push", "-q", "origin", "refs/tags/v1.0"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        remote_tags(&ours, "origin.git"),
        remote_tags(&gits, "origin.git")
    );
    assert_eq!(
        remote_tags(&ours, "origin.git"),
        format!(
            "refs/tags/v1.0 {}\n",
            ours.git(&["rev-parse", "v1.0"]).trim()
        ),
        "that tag and no other"
    );
}

#[test]
fn a_tag_is_pushed_to_the_remote_the_branch_follows_even_when_that_is_not_origin() {
    let fixture = Fixture::new();
    with_a_remote(&fixture);
    let upstream = fixture.top().join("upstream.git");
    fixture.git(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        upstream.to_str().unwrap(),
    ]);
    fixture.git(&["remote", "add", "upstream", upstream.to_str().unwrap()]);
    fixture.git(&["push", "-q", "-u", "upstream", "main"]);
    fixture.git(&["tag", "v1.0"]);
    fixture.repo().push_tag("v1.0").unwrap();
    assert!(
        remote_tags(&fixture, "upstream.git").contains("refs/tags/v1.0"),
        "to the one followed"
    );
    assert_eq!(remote_tags(&fixture, "origin.git"), "", "not to origin");
}

#[test]
fn with_no_remote_there_is_nowhere_to_push_a_tag() {
    let fixture = Fixture::new();
    two_commits(&fixture);
    fixture.git(&["tag", "v1.0"]);
    let refused = fixture.repo().push_tag("v1.0");
    assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
}
