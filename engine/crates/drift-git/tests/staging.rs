//! Staging, unstaging, and discarding: a file, a hunk, some lines.
//!
//! Each is done by drift in one repository and by git itself in its
//! twin, and the two must end up the same: the same index, the same
//! files, the same everything `Fixture::state` writes down. Where git
//! has no one command for it (a hunk, some lines), the twin is put in
//! the state by hand: the index is given the text it should hold.

mod common;

use common::{Fixture, twenty, twins, with_line};
use drift_git::{Error, Side};

/// A committed file of twenty lines, since changed on lines 2 and 18.
fn changed_in_two_places(fixture: &Fixture) {
    fixture.write("f.txt", &twenty());
    fixture.write("other.txt", "other\n");
    fixture.commit("first");
    fixture.write("f.txt", &both_changes());
}

fn first_change() -> String {
    with_line(&twenty(), 2, "line two")
}

fn second_change() -> String {
    with_line(&twenty(), 18, "line eighteen")
}

fn both_changes() -> String {
    with_line(&first_change(), 18, "line eighteen")
}

/// Gives the twin's index `text` for `path`, and leaves the file in the
/// folder as it was.
fn index_holds(fixture: &Fixture, path: &str, text: &str) {
    let now = fixture.read(path);
    fixture.write(path, text);
    fixture.git(&["add", path]);
    fixture.write(path, &now);
}

// Whole files.

#[test]
fn staging_a_file_is_git_add() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        fixture.write("other.txt", "other, changed\n");
        fixture.write("new.txt", "new\n");
    });
    ours.repo().stage(&["f.txt", "new.txt"]).unwrap();
    gits.git(&["add", "f.txt", "new.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("M  f.txt") && ours.state().contains("A  new.txt"),
        "{}",
        ours.state()
    );
}

#[test]
fn staging_a_file_that_was_removed_stages_its_removal() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        fixture.remove("other.txt");
    });
    ours.repo().stage(&["other.txt"]).unwrap();
    gits.git(&["rm", "-q", "--cached", "other.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("D  other.txt"), "{}", ours.state());
}

#[test]
fn unstaging_a_file_is_git_restore_staged() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        fixture.write("new.txt", "new\n");
        fixture.git(&["add", "-A"]);
    });
    ours.repo().unstage(&["f.txt", "new.txt"]).unwrap();
    gits.git(&["restore", "--staged", "f.txt", "new.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains(" M f.txt") && ours.state().contains("?? new.txt"),
        "{}",
        ours.state()
    );
}

#[test]
fn before_the_first_commit_a_file_can_be_unstaged_all_the_same() {
    let (ours, gits) = twins(|fixture| {
        fixture.write("a.txt", "a\n");
        fixture.write("b.txt", "b\n");
        fixture.git(&["add", "-A"]);
    });
    ours.repo().unstage(&["a.txt"]).unwrap();
    gits.git(&["rm", "-q", "--cached", "a.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("?? a.txt") && ours.state().contains("A  b.txt"),
        "{}",
        ours.state()
    );
}

#[test]
fn everything_can_be_staged_and_unstaged_at_once() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        fixture.remove("other.txt");
        fixture.write("new/file.txt", "new\n");
    });
    ours.repo().stage_all().unwrap();
    gits.git(&["add", "-A"]);
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("A  new/file.txt"), "{}", ours.state());
    ours.repo().unstage_all().unwrap();
    gits.git(&["reset", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("?? new/file.txt"), "{}", ours.state());
}

// A hunk.

#[test]
fn staging_one_hunk_leaves_the_other_where_it_was() {
    let (ours, gits) = twins(changed_in_two_places);
    ours.repo().stage_hunk("f.txt", 1).unwrap();
    index_holds(&gits, "f.txt", &second_change());
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("MM f.txt"), "{}", ours.state());
    // And the first, after it: now all of it is staged.
    ours.repo().stage_hunk("f.txt", 0).unwrap();
    gits.git(&["add", "f.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("M  f.txt"), "{}", ours.state());
}

#[test]
fn unstaging_one_hunk_leaves_the_other_staged() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        fixture.git(&["add", "f.txt"]);
    });
    ours.repo().unstage_hunk("f.txt", 0).unwrap();
    index_holds(&gits, "f.txt", &second_change());
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("MM f.txt"), "{}", ours.state());
}

#[test]
fn a_file_git_does_not_know_yet_is_staged_whole_by_its_one_hunk() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        fixture.write("new.txt", "first\nsecond\n");
    });
    ours.repo().stage_hunk("new.txt", 0).unwrap();
    gits.git(&["add", "new.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("A  new.txt"), "{}", ours.state());
}

#[test]
fn a_hunk_that_is_not_there_is_refused_and_nothing_changes() {
    let (ours, gits) = twins(changed_in_two_places);
    let refused = ours.repo().stage_hunk("f.txt", 2);
    assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
    let refused = ours.repo().unstage_hunk("f.txt", 0);
    assert!(
        matches!(refused, Err(Error::Refused(_))),
        "nothing is staged: {refused:?}"
    );
    assert_eq!(ours.state(), gits.state());
}

// Some lines of a hunk.

/// A committed file of five lines, of which the second has since been
/// replaced by two and the fourth removed, all near enough to be one
/// hunk: ` a`, `-b`, `+B1`, `+B2`, ` c`, `-d`, ` e`.
fn one_hunk_of_several_changes(fixture: &Fixture) {
    fixture.write("f.txt", "a\nb\nc\nd\ne\n");
    fixture.commit("first");
    fixture.write("f.txt", "a\nB1\nB2\nc\ne\n");
}

#[test]
fn staging_some_lines_of_a_hunk_stages_those_and_no_others() {
    let (ours, gits) = twins(one_hunk_of_several_changes);
    let hunk = &ours.repo().diff("f.txt", Side::Worktree).unwrap().hunks[0];
    let lines: Vec<String> = hunk.lines.iter().map(|line| line.text.clone()).collect();
    assert_eq!(
        lines,
        vec!["a", "b", "B1", "B2", "c", "d", "e"],
        "the hunk these numbers count in"
    );
    // `+B2` and `-d`: the index gains B2 after b, and loses d.
    ours.repo().stage_lines("f.txt", 0, &[3, 5]).unwrap();
    index_holds(&gits, "f.txt", "a\nb\nB2\nc\ne\n");
    assert_eq!(ours.state(), gits.state());
    assert!(ours.state().contains("MM f.txt"), "{}", ours.state());
}

#[test]
fn unstaging_some_lines_of_a_hunk_takes_those_back_and_no_others() {
    let (ours, gits) = twins(|fixture| {
        one_hunk_of_several_changes(fixture);
        fixture.git(&["add", "f.txt"]);
    });
    // Of what is staged, take back `-b` and `+B1`: the index has b
    // again and no B1, and still has B2 and no d.
    ours.repo().unstage_lines("f.txt", 0, &[1, 2]).unwrap();
    index_holds(&gits, "f.txt", "a\nb\nB2\nc\ne\n");
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn lines_that_are_not_changes_are_refused() {
    let (ours, gits) = twins(one_hunk_of_several_changes);
    let refused = ours.repo().stage_lines("f.txt", 0, &[0, 4]);
    assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
    assert_eq!(ours.state(), gits.state());
}

// Discarding.

#[test]
fn discarding_a_files_changes_puts_back_what_the_index_holds() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        // The first change is staged; the second is not.
        index_holds(fixture, "f.txt", &first_change());
    });
    ours.repo().discard(&["f.txt"]).unwrap();
    gits.git(&["restore", "--worktree", "f.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        ours.read("f.txt"),
        first_change(),
        "what was staged is kept"
    );
}

#[test]
fn discarding_a_file_git_does_not_know_removes_it() {
    let (ours, gits) = twins(|fixture| {
        changed_in_two_places(fixture);
        fixture.write("new/file.txt", "new\n");
    });
    ours.repo().discard(&["new/file.txt", "f.txt"]).unwrap();
    gits.remove("new/file.txt");
    std::fs::remove_dir(gits.root().join("new")).unwrap();
    gits.git(&["restore", "--worktree", "f.txt"]);
    assert_eq!(ours.state(), gits.state());
    assert!(!ours.root().join("new/file.txt").exists());
    assert_eq!(ours.read("f.txt"), twenty());
}

#[test]
fn discarding_some_lines_of_a_hunk_leaves_its_other_changes_in_the_file() {
    let (ours, gits) = twins(one_hunk_of_several_changes);
    // The hunk is ` a`, `-b`, `+B1`, `+B2`, ` c`, `-d`, ` e`. Taking
    // back the removal of d: d is in the file again, and the rest
    // stays changed.
    ours.repo().discard_lines("f.txt", 0, &[5]).unwrap();
    gits.write("f.txt", "a\nB1\nB2\nc\nd\ne\n");
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("f.txt"), "a\nB1\nB2\nc\nd\ne\n");
    // And of what is left (` a`, `-b`, `+B1`, `+B2`, ` c`, ...), the
    // removal of b and the first line put in its place.
    ours.repo().discard_lines("f.txt", 0, &[1, 2]).unwrap();
    gits.write("f.txt", "a\nb\nB2\nc\nd\ne\n");
    assert_eq!(ours.state(), gits.state());
    // Lines that are not changes are refused, and nothing goes.
    let refused = ours.repo().discard_lines("f.txt", 0, &[0]);
    assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn discarding_one_hunk_leaves_the_other_change_in_the_file() {
    let (ours, gits) = twins(changed_in_two_places);
    ours.repo().discard_hunk("f.txt", 0).unwrap();
    gits.write("f.txt", &second_change());
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("f.txt"), second_change());
}

// Some lines of a hunk at a file's last line, where a line has no line
// ending. A line that ends its file and has no ending cannot stay so
// once a line comes after it: it takes the ending it has on the other
// side, whether it was chosen or not.

/// A committed file whose last line `b` has no line ending, since
/// given one and followed by `c`, which has none: ` a`, `-b` (no
/// ending), `+b`, `+c` (no ending).
fn a_line_added_after_a_last_line_with_no_ending(fixture: &Fixture) {
    fixture.write("f.txt", "a\nb");
    fixture.commit("first");
    fixture.write("f.txt", "a\nb\nc");
}

fn kinds_of(fixture: &Fixture, side: Side) -> Vec<(String, bool)> {
    fixture.repo().diff("f.txt", side).unwrap().hunks[0]
        .lines
        .iter()
        .map(|line| (line.text.clone(), line.no_newline))
        .collect()
}

#[test]
fn staging_a_line_added_after_a_last_line_with_no_ending_gives_that_line_its_ending() {
    let (ours, gits) = twins(a_line_added_after_a_last_line_with_no_ending);
    assert_eq!(
        kinds_of(&ours, Side::Worktree),
        vec![
            ("a".to_string(), false),
            ("b".to_string(), true),
            ("b".to_string(), false),
            ("c".to_string(), true)
        ],
        "the hunk these numbers count in"
    );
    // `+c` alone: b cannot stay with no ending before it.
    ours.repo().stage_lines("f.txt", 0, &[3]).unwrap();
    index_holds(&gits, "f.txt", "a\nb\nc");
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn staging_a_line_before_a_new_last_line_with_no_ending_leaves_that_one_out() {
    let (ours, gits) = twins(a_line_added_after_a_last_line_with_no_ending);
    // `+b` alone, after the old b, which now needs its ending.
    ours.repo().stage_lines("f.txt", 0, &[2]).unwrap();
    index_holds(&gits, "f.txt", "a\nb\nb\n");
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn staging_only_a_new_last_line_that_has_no_ending_keeps_the_old_one_before_it() {
    let (ours, gits) = twins(|fixture| {
        fixture.write("f.txt", "a\nb");
        fixture.commit("first");
        fixture.write("f.txt", "a\nz");
    });
    // ` a`, `-b`, `+z`, neither with an ending: `+z` alone.
    ours.repo().stage_lines("f.txt", 0, &[2]).unwrap();
    index_holds(&gits, "f.txt", "a\nb\nz");
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn unstaging_the_loss_of_a_last_line_with_no_ending_puts_it_back_before_what_came() {
    let (ours, gits) = twins(|fixture| {
        a_line_added_after_a_last_line_with_no_ending(fixture);
        fixture.git(&["add", "f.txt"]);
    });
    // Of what is staged, take back `-b`: the index has the old b
    // again, with an ending now that lines come after it.
    ours.repo().unstage_lines("f.txt", 0, &[1]).unwrap();
    index_holds(&gits, "f.txt", "a\nb\nb\nc");
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn unstaging_a_new_last_line_with_no_ending_leaves_the_one_before_it_ended() {
    let (ours, gits) = twins(|fixture| {
        a_line_added_after_a_last_line_with_no_ending(fixture);
        fixture.git(&["add", "f.txt"]);
    });
    // Take back `+c`: what is left staged is b's line ending.
    ours.repo().unstage_lines("f.txt", 0, &[3]).unwrap();
    index_holds(&gits, "f.txt", "a\nb\n");
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn discarding_a_line_added_after_a_last_line_leaves_the_file_ending_as_it_did_before_it() {
    let (ours, gits) = twins(a_line_added_after_a_last_line_with_no_ending);
    ours.repo().discard_lines("f.txt", 0, &[3]).unwrap();
    gits.write("f.txt", "a\nb\n");
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("f.txt"), "a\nb\n");
}

// A file staged as renamed: one row, two paths.

/// `old.txt` committed and since staged as renamed to `new.txt` (with
/// its line 10 changed too if `edited`), beside an unrelated change to
/// `other.txt` that is staged as well.
fn renamed(fixture: &Fixture, edited: bool) {
    fixture.write("old.txt", &twenty());
    fixture.write("other.txt", "other\n");
    fixture.commit("first");
    fixture.write("other.txt", "other, changed\n");
    fixture.git(&["add", "other.txt"]);
    fixture.git(&["mv", "old.txt", "new.txt"]);
    if edited {
        fixture.write("new.txt", &with_line(&twenty(), 10, "line ten"));
        fixture.git(&["add", "new.txt"]);
    }
}

#[test]
fn unstaging_a_renamed_file_by_its_new_name_unstages_both_of_its_sides() {
    let (ours, gits) = twins(|fixture| renamed(fixture, false));
    assert!(
        ours.state().contains("R  old.txt -> new.txt"),
        "{}",
        ours.state()
    );
    ours.repo().unstage(&["new.txt"]).unwrap();
    gits.git(&["restore", "--staged", "old.txt", "new.txt"]);
    assert_eq!(ours.state(), gits.state());
    let state = ours.state();
    assert!(
        state.contains(" D old.txt") && state.contains("?? new.txt"),
        "{state}"
    );
    assert!(
        !state.contains("D  old.txt"),
        "the removal is still staged: {state}"
    );
    assert!(state.contains("M  other.txt"), "{state}");
    assert_eq!(ours.read("new.txt"), twenty());
}

#[test]
fn unstaging_a_renamed_and_changed_file_unstages_both_of_its_sides() {
    let (ours, gits) = twins(|fixture| renamed(fixture, true));
    ours.repo().unstage(&["new.txt"]).unwrap();
    gits.git(&["restore", "--staged", "old.txt", "new.txt"]);
    assert_eq!(ours.state(), gits.state());
    let state = ours.state();
    assert!(
        state.contains(" D old.txt") && state.contains("?? new.txt"),
        "{state}"
    );
    assert!(state.contains("M  other.txt"), "{state}");
    assert_eq!(ours.read("new.txt"), with_line(&twenty(), 10, "line ten"));
}

#[test]
fn unstaging_the_one_hunk_of_a_renamed_file_leaves_it_renamed() {
    let (ours, gits) = twins(|fixture| renamed(fixture, true));
    ours.repo().unstage_hunk("new.txt", 0).unwrap();
    index_holds(&gits, "new.txt", &twenty());
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("RM old.txt -> new.txt"),
        "{}",
        ours.state()
    );
}

#[test]
fn unstaging_lines_of_a_renamed_file_leaves_it_renamed() {
    let (ours, gits) = twins(|fixture| renamed(fixture, true));
    // The hunk is lines 7 to 13: three before, `-line 10`, `+line ten`,
    // three after.
    ours.repo().unstage_lines("new.txt", 0, &[3, 4]).unwrap();
    index_holds(&gits, "new.txt", &twenty());
    assert_eq!(ours.state(), gits.state());
    assert!(
        ours.state().contains("RM old.txt -> new.txt"),
        "{}",
        ours.state()
    );
}

#[test]
fn selected_paths_are_literal_even_when_a_sibling_matches_as_a_pattern() {
    for (selected, other) in [
        ("file[1].txt", "file1.txt"),
        ("text?.md", "text2.md"),
        ("a*b", "axb"),
        (":!other", "other"),
        ("nested/[id].ts", "nested/i.ts"),
    ] {
        // Windows has no file of such a name.
        if cfg!(windows) && selected.contains(['?', '*', ':']) {
            continue;
        }
        let f = Fixture::new();
        for name in [selected, other] {
            f.write(name, "old\n");
        }
        f.commit("base");
        for name in [selected, other] {
            f.write(name, "changed\n");
        }
        let repo = f.repo();
        assert_eq!(repo.diff(selected, Side::Worktree).unwrap().path, selected);
        repo.stage(&[selected]).unwrap();
        assert_eq!(
            f.git(&["diff", "--cached", "--name-only", "-z"]),
            format!("{selected}\0")
        );
        repo.stage(&[other]).unwrap();
        repo.unstage(&[selected]).unwrap();
        assert_eq!(
            f.git(&["diff", "--cached", "--name-only", "-z"]),
            format!("{other}\0")
        );
        repo.unstage(&[other]).unwrap();
        repo.discard(&[selected]).unwrap();
        assert_eq!(f.read(selected), "old\n");
        assert_eq!(f.read(other), "changed\n");
        f.write(selected, "again\n");
        assert!(
            repo.stash_some(Some("one"), false, &[selected.to_owned()])
                .unwrap()
        );
        assert_eq!(f.read(selected), "old\n");
        assert_eq!(f.read(other), "changed\n");
    }
}
