//! What has changed since a commit, by line, and what a commit holds:
//! what is needed to say which of a folder's flows a change touches.

mod common;

use common::Fixture;
use drift_git::{Error, LinesChanged, Repo};

fn repo(fixture: &Fixture) -> Repo {
    fixture.repo()
}

fn ten() -> String {
    (1..=10).map(|n| format!("line {n}\n")).collect()
}

#[test]
fn the_lines_changed_since_a_commit_are_those_of_the_working_tree_staged_or_not() {
    let fixture = Fixture::new();
    fixture.write("a.txt", &ten());
    fixture.write("b.txt", &ten());
    fixture.write("gone.txt", "x\n");
    let first = fixture.commit("first");
    let repo = repo(&fixture);
    assert_eq!(repo.changed_since(&first).unwrap(), vec![]);

    // Line 3 changed and staged; two lines added after line 8, not staged.
    fixture.write("a.txt", &ten().replace("line 3\n", "three\n"));
    fixture.git(&["add", "a.txt"]);
    fixture.write(
        "a.txt",
        &ten()
            .replace("line 3\n", "three\n")
            .replace("line 8\n", "line 8\nnew\nnewer\n"),
    );
    // A line taken out of b: what is on either side of where it was.
    fixture.write("b.txt", &ten().replace("line 5\n", ""));
    // A file nobody has added, one that is ignored, and one deleted.
    fixture.write("sub/new file.txt", "one\ntwo\n");
    fixture.write(".gitignore", "*.log\n");
    fixture.write("build.log", "noise\n");
    fixture.remove("gone.txt");

    let mut changed = repo.changed_since(&first).unwrap();
    changed.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(
        changed,
        vec![
            LinesChanged {
                path: ".gitignore".into(),
                whole: true,
                ranges: vec![]
            },
            LinesChanged {
                path: "a.txt".into(),
                whole: false,
                ranges: vec![(2, 1), (8, 2)]
            },
            LinesChanged {
                path: "b.txt".into(),
                whole: false,
                ranges: vec![(3, 2)]
            },
            LinesChanged {
                path: "sub/new file.txt".into(),
                whole: true,
                ranges: vec![]
            },
        ]
    );
    assert!(changed[1].touches(2, 2));
    assert!(changed[1].touches(0, 2), "a stretch that reaches line 2");
    assert!(!changed[1].touches(3, 7));
    assert!(changed[1].touches(9, 9));
    assert!(changed[0].touches(40, 41), "all of a new file is changed");
}

#[test]
fn what_is_committed_since_counts_too_and_a_branch_is_compared_from_where_it_left() {
    let fixture = Fixture::new();
    fixture.write("a.txt", &ten());
    let first = fixture.commit("first");
    fixture.git(&["switch", "-q", "-c", "work"]);
    fixture.write("a.txt", &ten().replace("line 2\n", "two\n"));
    fixture.commit("on work");
    // main moves on after work left it.
    fixture.git(&["switch", "-q", "main"]);
    fixture.write("other.txt", "x\n");
    fixture.commit("on main");
    fixture.git(&["switch", "-q", "work"]);

    let repo = repo(&fixture);
    assert_eq!(repo.base_of("main").unwrap(), first, "where work left main");
    assert_eq!(repo.base_of("HEAD").unwrap(), fixture.head());
    assert!(matches!(
        repo.base_of("no-such-branch"),
        Err(Error::Failed(_))
    ));
    assert!(
        matches!(repo.base_of("--all"), Err(Error::Failed(_))),
        "a name, never an option"
    );
    assert_eq!(
        repo.changed_since(&first).unwrap(),
        vec![LinesChanged {
            path: "a.txt".into(),
            whole: false,
            ranges: vec![(1, 1)]
        }]
    );
}

#[test]
fn what_a_commit_holds_is_listed_and_read_whatever_the_working_tree_has_now() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "as committed\n");
    fixture.write("dir/b c.txt", "b\nc\n");
    fixture.write("empty.txt", "");
    let first = fixture.commit("first");
    fixture.write("a.txt", "as it is now\n");
    fixture.remove("empty.txt");
    fixture.write("later.txt", "later\n");
    fixture.commit("second");

    let repo = repo(&fixture);
    let files = repo.files_at(&first).unwrap();
    assert_eq!(files, vec!["a.txt", "dir/b c.txt", "empty.txt"]);
    let wanted: Vec<String> = vec![
        "dir/b c.txt".into(),
        "a.txt".into(),
        "nowhere.txt".into(),
        "empty.txt".into(),
    ];
    let texts = repo.texts_at(&first, &wanted).unwrap();
    assert_eq!(
        texts,
        vec![
            ("dir/b c.txt".to_string(), b"b\nc\n".to_vec()),
            ("a.txt".to_string(), b"as committed\n".to_vec()),
            ("empty.txt".to_string(), Vec::new()),
        ],
        "each that is there, in the order asked for"
    );
}
