//! What has changed in a checkout, read from git's second porcelain
//! format and checked against its first: two ways git says the same
//! thing, of which drift reads one.

mod common;

use common::Fixture;
use drift_git::{Change, Entry, Status};

fn letter(change: Change) -> char {
    match change {
        Change::None => ' ',
        Change::Modified => 'M',
        Change::Added => 'A',
        Change::Deleted => 'D',
        Change::Renamed => 'R',
        Change::Copied => 'C',
        Change::TypeChanged => 'T',
        Change::Unmerged => 'U',
        Change::Untracked => '?',
        Change::Ignored => '!',
    }
}

/// `status` as git's first porcelain format would say it, a file to a
/// line, in order of path.
fn as_first_format(status: &Status) -> Vec<String> {
    let mut lines: Vec<String> = status
        .entries
        .iter()
        .map(|entry| {
            let from = entry
                .from
                .as_ref()
                .map(|from| format!(" <- {from}"))
                .unwrap_or_default();
            format!(
                "{}{} {}{from}",
                letter(entry.index),
                letter(entry.worktree),
                entry.path
            )
        })
        .collect();
    lines.sort_by(|a, b| a[3..].cmp(&b[3..]));
    lines
}

/// What git's first porcelain format says, a file to a line, in order
/// of path, with what a file was renamed from after it.
fn first_format(fixture: &Fixture) -> Vec<String> {
    let printed = fixture.git(&["status", "--porcelain=v1", "-z", "--untracked-files=all"]);
    let mut fields = printed.split('\0').filter(|field| !field.is_empty());
    let mut lines = Vec::new();
    while let Some(field) = fields.next() {
        let mut line = field.to_string();
        if field.starts_with('R') || field.starts_with('C') {
            line.push_str(&format!(
                " <- {}",
                fields.next().expect("a rename says what from")
            ));
        }
        lines.push(line);
    }
    lines.sort_by(|a, b| a[3..].cmp(&b[3..]));
    lines
}

fn entry<'a>(status: &'a Status, path: &str) -> &'a Entry {
    status
        .entries
        .iter()
        .find(|entry| entry.path == path)
        .unwrap_or_else(|| panic!("{path} is not in {status:?}"))
}

#[test]
fn a_clean_checkout_has_nothing_changed_and_knows_where_it_is() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    let head = fixture.commit("first");
    let status = fixture.repo().status().unwrap();
    assert_eq!(status.entries, vec![]);
    assert_eq!(status.head.branch.as_deref(), Some("main"));
    assert_eq!(status.head.commit.as_deref(), Some(head.as_str()));
    assert_eq!(status.head.upstream, None);
    assert_eq!((status.head.ahead, status.head.behind), (0, 0));
}

#[test]
fn before_the_first_commit_there_is_a_branch_and_no_commit() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    let status = fixture.repo().status().unwrap();
    assert_eq!(status.head.branch.as_deref(), Some("main"));
    assert_eq!(status.head.commit, None);
    assert_eq!(as_first_format(&status), vec!["?? a.txt"]);
}

#[test]
fn every_kind_of_change_is_told_as_git_tells_it() {
    let fixture = Fixture::new();
    for name in ["a", "b", "c", "d", "e", "i"] {
        fixture.write(
            &format!("{name}.txt"),
            &format!("{name}\nsecond line\nthird line\n"),
        );
    }
    fixture.commit("first");
    // Changed and left; changed and staged; removed and left; removed
    // and staged; renamed; new and staged; new and left; staged and
    // then changed again.
    fixture.write("a.txt", "a, changed\n");
    fixture.write("b.txt", "b, changed\n");
    fixture.git(&["add", "b.txt"]);
    fixture.remove("c.txt");
    fixture.git(&["rm", "-q", "d.txt"]);
    fixture.git(&["mv", "e.txt", "f.txt"]);
    fixture.write("g.txt", "g\n");
    fixture.git(&["add", "g.txt"]);
    fixture.write("h.txt", "h\n");
    fixture.write("i.txt", "i, staged\n");
    fixture.git(&["add", "i.txt"]);
    fixture.write("i.txt", "i, changed again\n");

    let status = fixture.repo().status().unwrap();
    assert_eq!(as_first_format(&status), first_format(&fixture));
    // And a few of them by name, so that the comparison above cannot
    // be two empty lists.
    assert_eq!(
        (
            entry(&status, "a.txt").index,
            entry(&status, "a.txt").worktree
        ),
        (Change::None, Change::Modified)
    );
    assert_eq!(
        (
            entry(&status, "b.txt").index,
            entry(&status, "b.txt").worktree
        ),
        (Change::Modified, Change::None)
    );
    assert_eq!(entry(&status, "d.txt").index, Change::Deleted);
    assert_eq!(entry(&status, "f.txt").index, Change::Renamed);
    assert_eq!(entry(&status, "f.txt").from.as_deref(), Some("e.txt"));
    assert_eq!(entry(&status, "h.txt").worktree, Change::Untracked);
    assert_eq!(
        (
            entry(&status, "i.txt").index,
            entry(&status, "i.txt").worktree
        ),
        (Change::Modified, Change::Modified)
    );
    assert_eq!(status.entries.len(), 8);
    assert!(status.entries.iter().all(|entry| !entry.conflicted));
}

#[test]
fn a_new_file_in_a_new_folder_is_listed_itself_not_its_folder() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    fixture.write("new/deep/file.txt", "x\n");
    fixture.write("new/other.txt", "y\n");
    let status = fixture.repo().status().unwrap();
    assert_eq!(
        as_first_format(&status),
        vec!["?? new/deep/file.txt", "?? new/other.txt"]
    );
}

#[test]
fn names_with_spaces_and_letters_outside_ascii_come_as_they_are() {
    let fixture = Fixture::new();
    fixture.write("plain.txt", "one\n");
    fixture.commit("first");
    fixture.write("two words.txt", "x\n");
    fixture.write("na\u{ef}ve \u{2603}.txt", "y\n");
    // Windows has no file of such a name.
    let odd = if cfg!(windows) {
        "tab here.txt"
    } else {
        "tab\there.txt"
    };
    fixture.write(odd, "z\n");
    let status = fixture.repo().status().unwrap();
    let mut paths: Vec<&str> = status
        .entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    paths.sort_unstable();
    assert_eq!(paths, vec!["na\u{ef}ve \u{2603}.txt", odd, "two words.txt"]);
}

#[test]
fn what_git_is_told_to_ignore_is_left_out() {
    let fixture = Fixture::new();
    fixture.write(".gitignore", "*.log\n");
    fixture.commit("first");
    fixture.write("build.log", "noise\n");
    fixture.write("kept.txt", "x\n");
    let status = fixture.repo().status().unwrap();
    assert_eq!(as_first_format(&status), vec!["?? kept.txt"]);
}

#[test]
fn a_commit_checked_out_by_itself_has_no_branch() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    let first = fixture.commit("first");
    fixture.write("a.txt", "two\n");
    fixture.commit("second");
    fixture.git(&["checkout", "-q", &first]);
    let status = fixture.repo().status().unwrap();
    assert_eq!(status.head.branch, None);
    assert_eq!(status.head.commit.as_deref(), Some(first.as_str()));
}

#[test]
fn ahead_and_behind_are_counted_against_the_branch_it_follows() {
    let fixture = Fixture::new();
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
    // Someone else pushes one commit; two are made here.
    let other = fixture.top().join("other");
    fixture.git_in(
        &fixture.top(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    std::fs::write(other.join("b.txt"), "theirs\n").unwrap();
    fixture.git_in(&other, &["add", "-A"]);
    fixture.git_in(&other, &["commit", "-q", "-m", "theirs"]);
    fixture.git_in(&other, &["push", "-q"]);
    fixture.write("c.txt", "mine\n");
    fixture.commit("mine");
    fixture.write("c.txt", "mine again\n");
    fixture.commit("mine again");
    fixture.git(&["fetch", "-q"]);

    let status = fixture.repo().status().unwrap();
    assert_eq!(status.head.upstream.as_deref(), Some("origin/main"));
    assert_eq!((status.head.ahead, status.head.behind), (2, 1));
}

#[test]
fn a_file_two_branches_changed_differently_is_a_conflict() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.write("b.txt", "kept\n");
    fixture.commit("first");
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

    let status = fixture.repo().status().unwrap();
    assert_eq!(as_first_format(&status), first_format(&fixture));
    assert_eq!(as_first_format(&status), vec!["UU a.txt"]);
    assert!(entry(&status, "a.txt").conflicted);
}

#[test]
fn status_that_cannot_be_read_says_so_instead_of_guessing() {
    assert!(
        Status::parse(b"1 .M N... 100644 100644\0").is_err(),
        "a line cut short"
    );
    assert!(
        Status::parse(b"what is this\0").is_err(),
        "a line of no known kind"
    );
    // Nothing at all is a checkout with nothing to say.
    assert_eq!(Status::parse(b"").unwrap(), Status::default());
}
