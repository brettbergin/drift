//! What has been: the log, the shape of its graph, who last changed
//! each line, and where the checkout has been.

mod common;

use common::Fixture;
use drift_git::{Change, Commit, Error, GraphRow, LineKind, graph, graph_from};

fn three_commits(fixture: &Fixture) -> Vec<String> {
    fixture.write("a.txt", "one\n");
    fixture.write("b.txt", "kept\n");
    let first = fixture.commit("first");
    fixture.write("a.txt", "one\ntwo\n");
    let second = fixture.commit("second: a line added");
    fixture.write("b.txt", "kept, and changed\n");
    let third = fixture.commit("third");
    vec![third, second, first]
}

// The log.

#[test]
fn the_log_is_newest_first_with_each_commits_parents_and_names() {
    let fixture = Fixture::new();
    let ids = three_commits(&fixture);
    fixture.git(&["tag", "v1", &ids[1]]);
    let log = fixture.repo().log(50, 0, false, None).unwrap();
    assert_eq!(
        log.iter()
            .map(|commit| commit.id.as_str())
            .collect::<Vec<_>>(),
        ids
    );
    assert_eq!(log[0].parents, vec![ids[1].clone()]);
    assert_eq!(log[2].parents, Vec::<String>::new());
    assert_eq!(log[1].subject, "second: a line added");
    assert_eq!(
        (log[0].author.as_str(), log[0].email.as_str()),
        ("Ada", "ada@example.com")
    );
    let when: i64 = fixture
        .git(&["log", "-1", "--format=%at"])
        .trim()
        .parse()
        .unwrap();
    assert_eq!(log[0].time, when);
    assert_eq!(log[0].refs, vec!["HEAD -> main"]);
    assert_eq!(log[1].refs, vec!["tag: v1"]);
    assert_eq!(log[2].refs, Vec::<String>::new());
}

#[test]
fn the_log_can_be_some_of_it_and_of_one_file() {
    let fixture = Fixture::new();
    let ids = three_commits(&fixture);
    let repo = fixture.repo();
    let some: Vec<String> = repo
        .log(1, 1, false, None)
        .unwrap()
        .into_iter()
        .map(|commit| commit.id)
        .collect();
    assert_eq!(some, vec![ids[1].clone()], "one, after the first");
    let of_a: Vec<String> = repo
        .log(50, 0, false, Some("a.txt"))
        .unwrap()
        .into_iter()
        .map(|commit| commit.id)
        .collect();
    assert_eq!(
        of_a,
        vec![ids[1].clone(), ids[2].clone()],
        "the commits that changed a.txt"
    );
}

#[test]
fn the_log_of_every_branch_has_what_the_one_checked_out_does_not() {
    let fixture = Fixture::new();
    three_commits(&fixture);
    fixture.git(&["switch", "-q", "-c", "side", "HEAD~1"]);
    fixture.write("c.txt", "side\n");
    let side = fixture.commit("on the side");
    fixture.git(&["switch", "-q", "main"]);
    let repo = fixture.repo();
    let here: Vec<String> = repo
        .log(50, 0, false, None)
        .unwrap()
        .into_iter()
        .map(|commit| commit.id)
        .collect();
    assert!(!here.contains(&side));
    let everywhere = repo.log(50, 0, true, None).unwrap();
    assert_eq!(everywhere.len(), 4);
    assert!(
        everywhere
            .iter()
            .any(|commit| commit.id == side && commit.refs == vec!["side"])
    );
}

#[test]
fn a_subject_with_marks_git_uses_itself_comes_whole() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("fix: 100% of \"it\" | tabs\tand, commas (HEAD -> main)");
    let log = fixture.repo().log(5, 0, false, None).unwrap();
    assert_eq!(
        log[0].subject,
        "fix: 100% of \"it\" | tabs\tand, commas (HEAD -> main)"
    );
}

#[test]
fn before_the_first_commit_the_log_is_empty() {
    let fixture = Fixture::new();
    assert_eq!(fixture.repo().log(50, 0, false, None).unwrap(), vec![]);
}

// The graph: for each commit, which column it is in, which lines come
// down into it, which pass it by, and which go on down from it.

fn commit(id: &str, parents: &[&str]) -> Commit {
    Commit {
        id: id.to_string(),
        parents: parents.iter().map(|parent| (*parent).to_string()).collect(),
        ..Commit::default()
    }
}

fn row(column: usize, joins: &[usize], through: &[usize], forks: &[usize]) -> GraphRow {
    GraphRow {
        column,
        joins: joins.to_vec(),
        through: through.to_vec(),
        forks: forks.to_vec(),
    }
}

#[test]
fn a_history_with_no_branches_is_one_line() {
    let rows = graph(&[commit("c", &["b"]), commit("b", &["a"]), commit("a", &[])]);
    assert_eq!(
        rows,
        vec![
            row(0, &[], &[], &[0]),
            row(0, &[0], &[], &[0]),
            row(0, &[0], &[], &[])
        ]
    );
}

#[test]
fn a_merge_forks_into_its_parents_and_the_lines_meet_where_they_began() {
    // m merges a and b, which both come from c.
    let rows = graph(&[
        commit("m", &["a", "b"]),
        commit("a", &["c"]),
        commit("b", &["c"]),
        commit("c", &[]),
    ]);
    assert_eq!(
        rows,
        vec![
            row(0, &[], &[], &[0, 1]),
            row(0, &[0], &[1], &[0]),
            // b's line goes straight on down to where c is.
            row(1, &[1], &[0], &[1]),
            // Both lines wait for c: it is drawn in the first, and the
            // other comes into it.
            row(0, &[0, 1], &[], &[]),
        ]
    );
}

#[test]
fn two_branches_that_have_not_met_run_side_by_side() {
    // Two tips, x and y, both from r; y listed between x's commits.
    let rows = graph(&[
        commit("x2", &["x1"]),
        commit("y1", &["r"]),
        commit("x1", &["r"]),
        commit("r", &[]),
    ]);
    assert_eq!(
        rows,
        vec![
            row(0, &[], &[], &[0]),
            row(1, &[], &[0], &[1]),
            row(0, &[0], &[1], &[0]),
            row(0, &[0, 1], &[], &[]),
        ]
    );
}

#[test]
fn a_column_a_line_has_left_is_used_again() {
    // A side line that ends, and later another.
    let rows = graph(&[
        commit("m2", &["d", "s2"]),
        commit("s2", &["d"]),
        commit("d", &["m1"]),
        commit("m1", &["c", "s1"]),
        commit("s1", &["c"]),
        commit("c", &[]),
    ]);
    assert_eq!(
        rows.iter().map(|row| row.column).collect::<Vec<_>>(),
        vec![0, 1, 0, 0, 1, 0]
    );
    assert_eq!(
        rows[3],
        row(0, &[0], &[], &[0, 1]),
        "the second side line takes the column the first left"
    );
}

#[test]
fn a_second_parent_that_a_line_already_waits_for_goes_into_that_line() {
    // Two merges of the same side commit, one after the other: a and
    // then p both merge s.
    let rows = graph(&[
        commit("a", &["p", "s"]),
        commit("p", &["q", "s"]),
        commit("s", &["q"]),
        commit("q", &[]),
    ]);
    assert_eq!(
        rows,
        vec![
            row(0, &[], &[], &[0, 1]),
            // s is already waited for in the second column: no third.
            row(0, &[0], &[1], &[0, 1]),
            row(1, &[1], &[0], &[1]),
            row(0, &[0, 1], &[], &[]),
        ]
    );
}

#[test]
fn a_parent_that_is_not_among_the_commits_leaves_its_line_running_off_the_end() {
    // Only the newest two of a longer history.
    let rows = graph(&[commit("c", &["b"]), commit("b", &["a"])]);
    assert_eq!(rows, vec![row(0, &[], &[], &[0]), row(0, &[0], &[], &[0])]);
    assert_eq!(graph(&[]), vec![]);
}

#[test]
fn the_graph_of_a_real_merge_is_as_wide_as_its_branches() {
    let fixture = Fixture::new();
    three_commits(&fixture);
    fixture.git(&["switch", "-q", "-c", "side", "HEAD~1"]);
    fixture.write("c.txt", "side\n");
    fixture.commit("on the side");
    fixture.git(&["switch", "-q", "main"]);
    fixture.git(&["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
    let log = fixture.repo().log(50, 0, false, None).unwrap();
    assert_eq!(log.len(), 5);
    assert_eq!(log[0].parents.len(), 2);
    let rows = graph(&log);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].forks, vec![0, 1]);
    assert_eq!(rows.iter().map(|row| row.column).max(), Some(1));
    assert_eq!(rows[4], row(0, &[0], &[], &[]), "the first commit of all");
}

// Blame.

#[test]
fn each_line_is_laid_to_the_commit_that_last_changed_it() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\ntwo\nthree\n");
    let first = fixture.commit("first");
    fixture.write("a.txt", "one\n2\nthree\n");
    let second = fixture.commit("second: two becomes 2");
    fixture.write("a.txt", "one\n2\nthree\nfour\n");
    let third = fixture.commit("third");
    let blame = fixture.repo().blame("a.txt", None).unwrap();
    assert_eq!(
        blame.iter().map(|line| line.line).collect::<Vec<_>>(),
        vec![0, 1, 2, 3]
    );
    assert_eq!(
        blame
            .iter()
            .map(|line| line.commit.as_str())
            .collect::<Vec<_>>(),
        vec![
            first.as_str(),
            second.as_str(),
            first.as_str(),
            third.as_str()
        ]
    );
    assert_eq!(blame[1].summary, "second: two becomes 2");
    assert_eq!(
        blame[2].summary, "first",
        "said again for a commit met before"
    );
    assert!(
        blame
            .iter()
            .all(|line| line.committed && line.author == "Ada")
    );
    let when: i64 = fixture
        .git(&["log", "-1", "--format=%at"])
        .trim()
        .parse()
        .unwrap();
    assert_eq!(blame[3].time, when);
}

#[test]
fn text_that_is_in_no_commit_yet_is_laid_to_none() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\ntwo\n");
    let first = fixture.commit("first");
    // As it is in an editor, not on the disk.
    let blame = fixture
        .repo()
        .blame("a.txt", Some(b"one\nbrand new\ntwo\n"))
        .unwrap();
    assert_eq!(blame.len(), 3);
    assert_eq!(
        blame.iter().map(|line| line.committed).collect::<Vec<_>>(),
        vec![true, false, true]
    );
    assert_eq!(blame[0].commit, first);
    assert_eq!(blame[2].commit, first);
}

// The reflog.

#[test]
fn where_the_checkout_has_been_is_listed_newest_first() {
    let fixture = Fixture::new();
    let ids = three_commits(&fixture);
    fixture.git(&["switch", "-q", "-c", "side"]);
    let reflog = fixture.repo().reflog(50).unwrap();
    assert_eq!(reflog.len(), 4);
    assert_eq!(reflog[0].name, "HEAD@{0}");
    assert_eq!(reflog[0].commit, ids[0]);
    assert!(
        reflog[0].what.contains("moving from main to side"),
        "{:?}",
        reflog[0]
    );
    assert!(reflog[3].what.contains("first"), "{:?}", reflog[3]);
    assert_eq!(reflog[3].commit, ids[2]);
    assert_eq!(fixture.repo().reflog(2).unwrap().len(), 2);
}

// One commit: its whole message, the files it changed, and what it did
// to each.

#[test]
fn a_commit_is_shown_with_its_whole_message_and_the_files_it_changed() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.write("b.txt", "gone soon\n");
    let long = "a line long enough that a file that has it is the same file when moved\n".repeat(4);
    fixture.write("c.txt", &long);
    fixture.commit("first");
    fixture.write("a.txt", "one, changed\n");
    fixture.remove("b.txt");
    fixture.git(&["mv", "c.txt", "d.txt"]);
    fixture.write("n.txt", "new\n");
    fixture.git(&["add", "-A"]);
    fixture.git(&[
        "commit",
        "-q",
        "-m",
        "The subject\n\nA body, of\ntwo lines.",
    ]);
    let id = fixture.head();
    let shown = fixture.repo().show(&id).unwrap();
    assert_eq!(shown.commit.id, id);
    assert_eq!(shown.commit.subject, "The subject");
    assert_eq!(shown.message, "The subject\n\nA body, of\ntwo lines.");
    let files: Vec<(String, Option<String>, Change)> = shown
        .files
        .iter()
        .map(|file| (file.path.clone(), file.from.clone(), file.change))
        .collect();
    assert_eq!(
        files,
        vec![
            ("a.txt".to_string(), None, Change::Modified),
            ("b.txt".to_string(), None, Change::Deleted),
            (
                "d.txt".to_string(),
                Some("c.txt".to_string()),
                Change::Renamed
            ),
            ("n.txt".to_string(), None, Change::Added),
        ]
    );
}

#[test]
fn the_first_commit_adds_every_file_and_a_merge_is_shown_against_its_first_parent() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    let first = fixture.commit("first");
    let repo = fixture.repo();
    let shown = repo.show(&first).unwrap();
    assert_eq!(shown.files.len(), 1);
    assert_eq!(shown.files[0].change, Change::Added);
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("side.txt", "side\n");
    fixture.commit("on the side");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write("main.txt", "main\n");
    fixture.commit("on main");
    fixture.git(&["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
    let merge = repo.show(&fixture.head()).unwrap();
    assert_eq!(merge.commit.parents.len(), 2);
    assert_eq!(
        merge
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        vec!["side.txt"],
        "what the merge brought onto main"
    );
}

#[test]
fn what_a_commit_did_to_one_file_is_its_hunks_marked_within_their_lines() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "let x = 1;\nkept\n");
    let first = fixture.commit("first");
    fixture.write("a.txt", "let x = 2;\nkept\n");
    let second = fixture.commit("second");
    let repo = fixture.repo();
    let diff = repo.commit_diff(&second, "a.txt", None).unwrap();
    assert_eq!(diff.path, "a.txt");
    assert_eq!(diff.hunks.len(), 1);
    let lines = &diff.hunks[0].lines;
    assert_eq!(
        lines
            .iter()
            .map(|line| (line.kind, line.text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (LineKind::Removed, "let x = 1;"),
            (LineKind::Added, "let x = 2;"),
            (LineKind::Context, "kept"),
        ]
    );
    assert_eq!(lines[1].within, vec![(8, 9)]);
    // The first commit has nothing before it: all of it is new.
    let made = repo.commit_diff(&first, "a.txt", None).unwrap();
    assert_eq!(made.hunks.len(), 1);
    assert!(
        made.hunks[0]
            .lines
            .iter()
            .all(|line| line.kind == LineKind::Added)
    );
}

#[test]
fn a_renamed_file_is_shown_as_renamed_when_its_old_name_is_given() {
    let fixture = Fixture::new();
    let long = "a line long enough that a file that has it is the same file when moved\n".repeat(4);
    fixture.write("c.txt", &long);
    fixture.commit("first");
    fixture.git(&["mv", "c.txt", "d.txt"]);
    fixture.write("d.txt", &format!("{long}and one more\n"));
    let moved = fixture.commit("moved");
    let diff = fixture
        .repo()
        .commit_diff(&moved, "d.txt", Some("c.txt"))
        .unwrap();
    assert_eq!(diff.from.as_deref(), Some("c.txt"));
    assert_eq!(diff.hunks.len(), 1);
    assert_eq!(
        diff.hunks[0]
            .lines
            .iter()
            .filter(|line| line.kind != LineKind::Context)
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        vec!["and one more"]
    );
}

#[test]
fn a_commit_that_reads_as_an_option_is_refused_and_one_that_is_not_there_is_an_error() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    let repo = fixture.repo();
    assert!(matches!(repo.show("--all"), Err(Error::Refused(_))));
    assert!(matches!(
        repo.commit_diff("--output=x", "a.txt", None),
        Err(Error::Refused(_))
    ));
    assert!(!fixture.root().join("x").exists());
    assert!(
        repo.show("0123456789abcdef0123456789abcdef01234567")
            .is_err()
    );
}

// The graph a page at a time: the lines still waiting at the end of
// one page are where the next page's lines start.

#[test]
fn a_graph_drawn_a_page_at_a_time_is_the_graph_drawn_at_once() {
    // m merges s into the main line; s and b both come from a.
    let commits = [
        commit("m", &["b", "s"]),
        commit("t", &["s"]),
        commit("b", &["a"]),
        commit("s", &["a"]),
        commit("a", &["root"]),
        commit("root", &[]),
    ];
    let whole = graph(&commits);
    for cut in 0..=commits.len() {
        let (first, waiting) = graph_from(&[], &commits[..cut]);
        let (second, left) = graph_from(&waiting, &commits[cut..]);
        let paged: Vec<GraphRow> = first.into_iter().chain(second).collect();
        assert_eq!(paged, whole, "cut after {cut}");
        assert!(
            left.iter().all(Option::is_none),
            "nothing is waited for at the end"
        );
    }
}

#[test]
fn what_a_page_leaves_waiting_is_the_commit_each_column_goes_on_to() {
    let (rows, waiting) = graph_from(&[], &[commit("m", &["b", "s"]), commit("b", &["a"])]);
    assert_eq!(rows.len(), 2);
    assert_eq!(waiting, vec![Some("a".to_string()), Some("s".to_string())]);
}
