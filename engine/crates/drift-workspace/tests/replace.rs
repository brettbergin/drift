//! Replacing across a folder's files: every match of a search becomes
//! something else, in the files themselves. Only what matched changes;
//! a file with no match is not written; and a file the caller says to
//! leave alone (it has unsaved changes in the editor) is left alone and
//! named.

mod common;

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use common::Tree;
use drift_workspace::{Query, TextPattern};

fn replacing(pattern: &str, with: &str) -> Query {
    Query {
        pattern: pattern.to_string(),
        case_sensitive: true,
        replacement: Some(with.to_string()),
        ..Query::default()
    }
}

fn read(tree: &Tree, path: &str) -> String {
    fs::read_to_string(tree.path().join(path)).unwrap()
}

#[test]
fn every_match_in_every_file_is_replaced() {
    let tree = Tree::new(&[
        ("a.txt", "old and old\nnothing\nold\n"),
        ("src/b.txt", "the old way\n"),
        ("c.txt", "no match\n"),
    ]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let done = workspace
        .replace(replacing("old", "new"), None, &HashSet::new())
        .unwrap();
    assert_eq!(read(&tree, "a.txt"), "new and new\nnothing\nnew\n");
    assert_eq!(read(&tree, "src/b.txt"), "the new way\n");
    assert_eq!(done.replacements, 4);
    assert_eq!(done.files, vec!["a.txt", "src/b.txt"]);
    assert!(done.skipped.is_empty());
}

#[test]
fn a_regular_expression_s_groups_can_be_used_in_what_replaces_it() {
    let tree = Tree::new(&[("a.py", "get_name(user)\nget_id(user)\n")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let query = Query {
        regex: true,
        ..replacing(r"get_(\w+)\((\w+)\)", "$2.$1")
    };
    workspace.replace(query, None, &HashSet::new()).unwrap();
    assert_eq!(read(&tree, "a.py"), "user.name\nuser.id\n");
}

#[test]
fn the_same_options_as_a_search_decide_what_matches() {
    let tree = Tree::new(&[("a.txt", "cat Cat category\n"), ("b.md", "cat\n")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let query = Query {
        case_sensitive: false,
        whole_word: true,
        include: vec!["*.txt".to_string()],
        ..replacing("cat", "dog")
    };
    let done = workspace.replace(query, None, &HashSet::new()).unwrap();
    assert_eq!(read(&tree, "a.txt"), "dog dog category\n");
    assert_eq!(
        read(&tree, "b.md"),
        "cat\n",
        "not a file that was asked for"
    );
    assert_eq!(done.replacements, 2);
}

#[test]
fn only_the_files_named_are_changed() {
    let tree = Tree::new(&[("a.txt", "old\n"), ("b.txt", "old\n"), ("c.txt", "old\n")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let only = vec!["a.txt".to_string(), "c.txt".to_string()];
    let done = workspace
        .replace(replacing("old", "new"), Some(&only), &HashSet::new())
        .unwrap();
    assert_eq!(read(&tree, "a.txt"), "new\n");
    assert_eq!(read(&tree, "b.txt"), "old\n");
    assert_eq!(read(&tree, "c.txt"), "new\n");
    assert_eq!(done.files, vec!["a.txt", "c.txt"]);
}

#[test]
fn a_file_to_be_left_alone_is_left_alone_and_named() {
    let tree = Tree::new(&[("a.txt", "old\n"), ("b.txt", "old\n")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let leave = HashSet::from(["a.txt".to_string()]);
    let done = workspace
        .replace(replacing("old", "new"), None, &leave)
        .unwrap();
    assert_eq!(read(&tree, "a.txt"), "old\n");
    assert_eq!(read(&tree, "b.txt"), "new\n");
    assert_eq!(done.files, vec!["b.txt"]);
    assert_eq!(done.skipped, vec!["a.txt"]);
    // One with no match in it is not worth naming.
    let leave = HashSet::from(["b.txt".to_string()]);
    let done = workspace
        .replace(replacing("old", "newer"), None, &leave)
        .unwrap();
    assert_eq!(done.skipped, Vec::<String>::new());
}

#[test]
fn nothing_but_the_matches_changes() {
    let tree = Tree::new(&[
        ("win.txt", "old\r\nkeep\r\nold"),
        ("run.sh", "#!/bin/sh\necho old\n"),
    ]);
    let script = tree.path().join("run.sh");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let workspace = tree.open();
    workspace.wait_indexed();
    workspace
        .replace(replacing("old", "new"), None, &HashSet::new())
        .unwrap();
    assert_eq!(
        read(&tree, "win.txt"),
        "new\r\nkeep\r\nnew",
        "line endings as they were"
    );
    assert_eq!(read(&tree, "run.sh"), "#!/bin/sh\necho new\n");
    assert_eq!(
        fs::metadata(&script).unwrap().permissions().mode() & 0o777,
        0o755,
        "still a program"
    );
}

#[test]
fn a_file_with_no_match_is_not_written_and_what_git_ignores_is_not_touched() {
    let tree = Tree::new(&[
        (".gitignore", "build/\n"),
        ("build/out.txt", "old\n"),
        ("a.txt", "nothing to see\n"),
    ]);
    let before = fs::metadata(tree.path().join("a.txt"))
        .unwrap()
        .modified()
        .unwrap();
    let workspace = tree.open();
    workspace.wait_indexed();
    let done = workspace
        .replace(replacing("old", "new"), None, &HashSet::new())
        .unwrap();
    assert_eq!(done.replacements, 0);
    assert!(done.files.is_empty());
    assert_eq!(read(&tree, "build/out.txt"), "old\n");
    assert_eq!(
        fs::metadata(tree.path().join("a.txt"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}

#[test]
fn a_replace_with_nothing_to_put_in_or_nothing_to_look_for_is_refused() {
    let tree = Tree::new(&[("a.txt", "old\n")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let no_replacement = Query {
        replacement: None,
        ..replacing("old", "")
    };
    assert!(
        workspace
            .replace(no_replacement, None, &HashSet::new())
            .is_err()
    );
    assert!(
        workspace
            .replace(replacing("", "x"), None, &HashSet::new())
            .is_err()
    );
    // Replacing with nothing at all is allowed: it takes the text out.
    workspace
        .replace(replacing("old", ""), None, &HashSet::new())
        .unwrap();
    assert_eq!(read(&tree, "a.txt"), "\n");
}

// MARK: A pattern by itself

fn ranges(pattern: &TextPattern, line: &str) -> Vec<(usize, usize)> {
    pattern.matches(line.as_bytes())
}

#[test]
fn a_pattern_finds_its_matches_in_a_line() {
    let plain = TextPattern::new("needle", false, true, false).unwrap();
    assert_eq!(
        ranges(&plain, "a needle, a Needle, needles"),
        vec![(2, 8), (20, 26)]
    );
    let any_case = TextPattern::new("needle", false, false, false).unwrap();
    assert_eq!(ranges(&any_case, "a needle, a Needle").len(), 2);
    let whole = TextPattern::new("needle", false, true, true).unwrap();
    assert_eq!(ranges(&whole, "needle needles"), vec![(0, 6)]);
    let pattern = TextPattern::new(r"n\w+e\b", true, true, false).unwrap();
    assert_eq!(
        ranges(&pattern, "a needle and a noose"),
        vec![(2, 8), (15, 20)]
    );
    assert!(TextPattern::new("(", true, true, false).is_err());
    assert!(TextPattern::new("", false, true, false).is_err());
}
