//! Replacing across a folder's files: every match of a search becomes
//! something else, in the files themselves. Only what matched changes;
//! a file with no match is not written; and a file the caller says to
//! leave alone (it has unsaved changes in the editor) is left alone and
//! named.
// What only its Unix tests use.
#![cfg_attr(windows, allow(unused_variables))]

mod common;

use std::collections::HashSet;
use std::fs;
#[cfg(unix)]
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
    #[cfg(unix)]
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
    #[cfg(unix)]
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

#[test]
fn a_match_across_lines_is_replaced_whole() {
    let tree = Tree::new(&[("a.txt", "one\ntwo\nthree\n")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let query = Query {
        regex: true,
        ..replacing(r"(\w+)\n(t\w+)", "$2 $1")
    };
    let done = workspace.replace(query, None, &HashSet::new()).unwrap();
    assert_eq!(read(&tree, "a.txt"), "two one\nthree\n");
    assert_eq!(done.replacements, 1);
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

#[test]
fn a_pattern_runs_across_lines_only_where_it_says_a_line_ends() {
    let text = "x one\ntwo y\none  \n  two";
    let across = TextPattern::new(r"one\ntwo", true, true, false).unwrap();
    assert_eq!(ranges(&across, text), vec![(2, 9)]);
    let pasted = TextPattern::new("one\ntwo", false, false, false).unwrap();
    assert_eq!(ranges(&pasted, text), vec![(2, 9)]);
    // `\s` could take a line's end too, but does not say so.
    let spaces = TextPattern::new(r"one\s+", true, true, false).unwrap();
    assert_eq!(ranges(&spaces, text), vec![(12, 17)]);
    // A backslash written as itself before an `n` is not a line's end.
    let written = TextPattern::new(r"a\\n", true, true, false).unwrap();
    assert_eq!(ranges(&written, "a\\n\nb"), vec![(0, 3)]);
}

#[test]
fn a_file_or_a_match_can_be_left_out_of_a_replace() {
    let tree = Tree::new(&[
        ("a.txt", "old and old\nnothing\n\u{1d11e} old\n"),
        ("b.txt", "the old way\n"),
        ("c.txt", "old\n"),
    ]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let mut query = replacing("old", "new");
    // The second on the first line, and the one after the clef, whose
    // column is counted in UTF-16 units.
    query
        .left_out
        .insert("a.txt".to_string(), Some(vec![(0, 8), (2, 3)]));
    query.left_out.insert("b.txt".to_string(), None);
    // Every match of a file left out one by one: the file is not
    // written at all.
    query
        .left_out
        .insert("c.txt".to_string(), Some(vec![(0, 0)]));
    let before = fs::metadata(tree.path().join("c.txt"))
        .unwrap()
        .modified()
        .unwrap();
    let done = workspace.replace(query, None, &HashSet::new()).unwrap();
    assert_eq!(
        read(&tree, "a.txt"),
        "new and old\nnothing\n\u{1d11e} old\n"
    );
    assert_eq!(read(&tree, "b.txt"), "the old way\n");
    assert_eq!(done.replacements, 1);
    assert_eq!(done.files, vec!["a.txt"]);
    assert!(done.skipped.is_empty(), "left out is not skipped");
    assert_eq!(
        fs::metadata(tree.path().join("c.txt"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}

#[test]
fn a_match_that_is_not_where_it_was_left_out_is_replaced() {
    // What is left out is a place; a match that is not at one is not
    // left out for being near it.
    let tree = Tree::new(&[("a.txt", "old old\n")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let mut query = replacing("old", "new");
    query
        .left_out
        .insert("a.txt".to_string(), Some(vec![(0, 1), (1, 0)]));
    let done = workspace.replace(query, None, &HashSet::new()).unwrap();
    assert_eq!(read(&tree, "a.txt"), "new new\n");
    assert_eq!(done.replacements, 2);
}

#[test]
fn a_replace_can_be_put_back_where_its_files_have_not_changed_since() {
    let tree = Tree::new(&[
        ("a.txt", "old\n"),
        ("b.txt", "old too\n"),
        ("c.txt", "old again\n"),
    ]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let done = workspace
        .replace(replacing("old", "new"), None, &HashSet::new())
        .unwrap();
    assert_eq!(done.undo.len(), 3);
    assert_eq!(done.undo[0].before, b"old\n");
    fs::write(tree.path().join("b.txt"), "changed\n").unwrap();
    let leave: HashSet<String> = ["c.txt".to_string()].into();
    let restored = workspace.restore(&done.undo, &leave);
    assert_eq!(restored.files, ["a.txt"]);
    assert_eq!(restored.changed, ["b.txt"]);
    assert_eq!(restored.skipped, ["c.txt"]);
    assert_eq!(read(&tree, "a.txt"), "old\n");
    assert_eq!(read(&tree, "b.txt"), "changed\n");
    assert_eq!(read(&tree, "c.txt"), "new again\n");
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_is_replaced_through_and_kept_and_the_file_once() {
    // "b.txt" and the link to it, "link.txt", are both listed: the file
    // they name is rewritten once, and the link stays a link.
    let tree = Tree::new(&[("b.txt", "old\n")]);
    std::os::unix::fs::symlink(tree.path().join("b.txt"), tree.path().join("link.txt")).unwrap();
    let workspace = tree.open();
    workspace.wait_indexed();
    let done = workspace
        .replace(replacing("old", "old old"), None, &HashSet::new())
        .unwrap();
    assert_eq!(read(&tree, "b.txt"), "old old\n", "rewritten once");
    assert!(
        fs::symlink_metadata(tree.path().join("link.txt"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "still a link"
    );
    assert_eq!(read(&tree, "link.txt"), "old old\n");
    assert_eq!(done.replacements, 1);
    assert_eq!(done.files, ["b.txt"]);

    // Undone through the same file, the link kept.
    let restored = workspace.restore(&done.undo, &HashSet::new());
    assert_eq!(restored.files, ["b.txt"]);
    assert_eq!(read(&tree, "b.txt"), "old\n");
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_outside_what_is_listed_writes_the_file_it_names() {
    // Only the link is listed (its file is ignored): the file changes,
    // and the link is not replaced by a copy.
    let tree = Tree::new(&[(".gitignore", "real/\n"), ("real/b.txt", "old\n")]);
    std::os::unix::fs::symlink(tree.path().join("real/b.txt"), tree.path().join("link.txt"))
        .unwrap();
    let workspace = tree.open();
    workspace.wait_indexed();
    let done = workspace
        .replace(replacing("old", "new"), None, &HashSet::new())
        .unwrap();
    assert_eq!(done.files, ["link.txt"]);
    assert_eq!(read(&tree, "real/b.txt"), "new\n");
    assert!(
        fs::symlink_metadata(tree.path().join("link.txt"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "still a link"
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_left_alone_is_left_alone_too() {
    // The editor has unsaved changes in "b.txt": the same file reached
    // through a link is not written either, and the file is named once.
    let tree = Tree::new(&[("b.txt", "old\n")]);
    std::os::unix::fs::symlink(tree.path().join("b.txt"), tree.path().join("link.txt")).unwrap();
    let workspace = tree.open();
    workspace.wait_indexed();
    let leave: HashSet<String> = ["b.txt".to_string()].into();
    let done = workspace
        .replace(replacing("old", "new"), None, &leave)
        .unwrap();
    assert_eq!(read(&tree, "b.txt"), "old\n");
    assert!(done.files.is_empty());
    assert_eq!(done.skipped, ["b.txt"], "named once");
}

// MARK: Windows line endings and a byte order mark

/// A UTF-8 byte order mark, as a file may start with one.
const MARK: &str = "\u{feff}";

fn bytes(tree: &Tree, path: &str) -> Vec<u8> {
    fs::read(tree.path().join(path)).unwrap()
}

/// What `query` makes of a file holding `text`: its bytes afterwards
/// and how many matches were replaced. Putting the replace back leaves
/// the bytes the file had.
fn rewritten(text: &str, query: Query) -> (String, usize) {
    let tree = Tree::new(&[("a.txt", text)]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let done = workspace.replace(query, None, &HashSet::new()).unwrap();
    let after = String::from_utf8(bytes(&tree, "a.txt")).unwrap();
    let restored = workspace.restore(&done.undo, &HashSet::new());
    assert_eq!(restored.files.len(), done.files.len());
    assert_eq!(
        bytes(&tree, "a.txt"),
        text.as_bytes(),
        "put back byte for byte"
    );
    (after, done.replacements)
}

fn pattern(pattern: &str, with: &str) -> Query {
    Query {
        regex: true,
        ..replacing(pattern, with)
    }
}

#[test]
fn a_replace_across_lines_keeps_the_line_endings_a_file_has() {
    // Typed as text, the line break in what is looked for and in what
    // replaces it is the file's own kind of line break.
    assert_eq!(
        rewritten("aaa\r\nbbb\r\n", replacing("aaa\nbbb", "xx\nyy")),
        ("xx\r\nyy\r\n".to_string(), 1)
    );
    assert_eq!(
        rewritten("aaa\nbbb\n", replacing("aaa\nbbb", "xx\nyy")),
        ("xx\nyy\n".to_string(), 1)
    );
    // A match on one line that becomes two.
    assert_eq!(
        rewritten("aaa\r\nbbb\r\n", replacing("aaa", "x\ny")),
        ("x\r\ny\r\nbbb\r\n".to_string(), 1)
    );
    // With groups, across lines.
    assert_eq!(
        rewritten("aaa\r\nbbb\r\n", pattern(r"(\w+)\n(\w+)", "$2\n$1")),
        ("bbb\r\naaa\r\n".to_string(), 1)
    );
    assert_eq!(
        rewritten("aaa\nbbb\n", pattern(r"(\w+)\n(\w+)", "$2\n$1")),
        ("bbb\naaa\n".to_string(), 1)
    );
    // A group that holds a line break puts back a whole one.
    assert_eq!(
        rewritten("aaa\r\nbbb\r\n", pattern(r"aaa(\n)bbb", "x${1}y$1")),
        ("x\r\ny\r\n\r\n".to_string(), 1)
    );
}

#[test]
fn a_windows_line_end_in_what_replaces_is_not_doubled_and_not_brought_in() {
    // Pasted from a file with Windows line endings: a file that has
    // them gets no second `\r`, and a file that has none gets none.
    assert_eq!(
        rewritten("aaa\r\nbbb\r\n", replacing("aaa\nbbb", "xx\r\nyy")),
        ("xx\r\nyy\r\n".to_string(), 1)
    );
    assert_eq!(
        rewritten("aaa\nbbb\n", replacing("aaa\nbbb", "xx\r\nyy")),
        ("xx\nyy\n".to_string(), 1)
    );
    assert_eq!(
        rewritten("aaa\r\nbbb\r\n", replacing("aaa", "x\r\ny")),
        ("x\r\ny\r\nbbb\r\n".to_string(), 1)
    );
}

#[test]
fn the_start_and_end_of_a_line_are_where_they_are_seen_to_be() {
    // `$` is before a Windows line end, not between its halves.
    assert_eq!(
        rewritten("test\r\ntest\r\n", pattern("test$", "ok")),
        ("ok\r\nok\r\n".to_string(), 2)
    );
    assert_eq!(
        rewritten("test\ntest\n", pattern("test$", "ok")),
        ("ok\nok\n".to_string(), 2)
    );
    // A dot is not the `\r` of a line end.
    assert_eq!(
        rewritten("aa\r\nbb\r\n", pattern("(.+)$", "|")),
        ("|\r\n|\r\n".to_string(), 2)
    );
    assert_eq!(
        rewritten("aa\r\nbb\r\n", pattern("^(.*)$", "<$1>")),
        ("<aa>\r\n<bb>\r\n".to_string(), 2)
    );
    // `^` is after a byte order mark, which stays where it was.
    assert_eq!(
        rewritten(&format!("{MARK}abc\n"), pattern("^abc", "x")),
        (format!("{MARK}x\n"), 1)
    );
    assert_eq!(
        rewritten("abc\n", pattern("^abc", "x")),
        ("x\n".to_string(), 1)
    );
    // Both at once.
    assert_eq!(
        rewritten(&format!("{MARK}abc\r\nabc\r\n"), pattern("^abc$", "x\ny")),
        (format!("{MARK}x\r\ny\r\nx\r\ny\r\n"), 2)
    );
}

#[test]
fn a_line_end_in_a_class_is_one_line_end_whichever_kind_it_is() {
    for (text, each, joined) in [
        ("aa\r\nbb\r\n", "aa|bb|", "aa|b\r\n"),
        ("aa\nbb\n", "aa|bb|", "aa|b\n"),
    ] {
        assert_eq!(
            rewritten(text, pattern(r"[\n]", "|")),
            (each.to_string(), 2),
            "as `\\n` by itself"
        );
        assert_eq!(rewritten(text, pattern(r"\n", "|")), (each.to_string(), 2));
        // No half of a line end is left behind.
        assert_eq!(
            rewritten(text, pattern(r"[a\n]b", "|")),
            (joined.to_string(), 1)
        );
    }
    // A file with both kinds: each line end is still taken whole.
    assert_eq!(
        rewritten("aa\r\nbb\ncc\n", pattern(r"[\n]", "|")),
        ("aa|bb|cc|".to_string(), 3)
    );
    assert_eq!(
        rewritten("aa\r\nbb\n", pattern(r"[a\n]b", "|")),
        ("aa|b\n".to_string(), 1)
    );
}

#[test]
fn a_class_that_leaves_a_line_end_out_takes_no_half_of_one() {
    for (text, lines, not_a, any) in [
        ("aa\r\nbb\r\n", "|\r\n|\r\n", "aa\r\n||\r\n", "aa\r\n|\r\n"),
        ("aa\nbb\n", "|\n|\n", "aa\n||\n", "aa\n|\n"),
    ] {
        assert_eq!(
            rewritten(text, pattern(r"[^\n]+", "|")),
            (lines.to_string(), 2)
        );
        assert_eq!(
            rewritten(text, pattern(r"[^a\n]", "|")),
            (not_a.to_string(), 2)
        );
        // Without a word about line ends, a class stays on its line.
        assert_eq!(
            rewritten(text, pattern(r"[^a]+", "|")),
            (any.to_string(), 1)
        );
    }
}

#[test]
fn a_match_left_out_is_found_where_a_search_said_it_was() {
    // After a byte order mark the first line still starts at 0.
    let text = format!("{MARK}old old\r\nold\r\n");
    let tree = Tree::new(&[("a.txt", &text)]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let mut query = replacing("old", "new");
    query
        .left_out
        .insert("a.txt".to_string(), Some(vec![(0, 0), (1, 0)]));
    let done = workspace.replace(query, None, &HashSet::new()).unwrap();
    assert_eq!(done.replacements, 1);
    assert_eq!(
        bytes(&tree, "a.txt"),
        format!("{MARK}old new\r\nold\r\n").as_bytes()
    );
}

#[cfg(unix)]
#[test]
fn replace_and_undo_leave_preexisting_temporary_names_alone() {
    let tree = Tree::new(&[("notes", "old"), ("other", "unrelated")]);
    let ws = tree.open();
    ws.wait_indexed();
    let sibling = tree
        .path()
        .join(format!(".notes.drift-{}", std::process::id()));
    std::os::unix::fs::symlink("other", &sibling).unwrap();
    let done = ws
        .replace(replacing("old", "new"), None, &HashSet::new())
        .unwrap();
    assert_eq!(done.files, ["notes"]);
    assert_eq!(read(&tree, "other"), "unrelated");
    assert!(sibling.is_symlink());
    assert_eq!(ws.restore(&done.undo, &HashSet::new()).files, ["notes"]);
    assert_eq!(read(&tree, "other"), "unrelated");
    assert!(sibling.is_symlink());
}

#[cfg(unix)]
#[test]
fn undo_checks_the_actual_target_even_when_bytes_match() {
    let tree = Tree::new(&[("one", "old"), ("two", "new")]);
    let link = tree.path().join("alias");
    std::os::unix::fs::symlink("one", &link).unwrap();
    let ws = tree.open();
    ws.wait_indexed();
    let done = ws
        .replace(
            replacing("old", "new"),
            Some(&["alias".into()]),
            &HashSet::new(),
        )
        .unwrap();
    assert_eq!(done.files, ["alias"]);
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("two", &link).unwrap();
    let restored = ws.restore(&done.undo, &HashSet::new());
    assert_eq!(read(&tree, "two"), "new");
    assert_eq!(restored.changed, ["alias"]);
    assert_eq!(read(&tree, "one"), "new");
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("one", &link).unwrap();
    assert_eq!(
        ws.restore(&done.undo, &HashSet::from(["one".into()]))
            .skipped,
        ["alias"]
    );
    assert_eq!(read(&tree, "one"), "new");
    assert_eq!(ws.restore(&done.undo, &HashSet::new()).files, ["alias"]);
    assert_eq!(read(&tree, "one"), "old");
}

#[test]
fn latin1_replacement_round_trips_and_rejects_unrepresentable_text() {
    let tree = Tree::new(&[("f", "")]);
    let file = tree.path().join("f");
    let original = b"caf\xe9 tea\r\n";
    fs::write(&file, original).unwrap();
    let ws = tree.open();
    ws.wait_indexed();
    let done = ws
        .replace(replacing("tea", "thé"), None, &HashSet::new())
        .unwrap();
    let bytes = fs::read(&file).unwrap();
    assert_eq!(bytes, b"caf\xe9 th\xe9\r\n");
    assert_eq!(drift_buffer::file::decode(&bytes).text, "café thé\n");
    assert_eq!(ws.restore(&done.undo, &HashSet::new()).files, ["f"]);
    assert_eq!(fs::read(&file).unwrap(), original);
    let refused = ws
        .replace(replacing("café", "🍵"), None, &HashSet::new())
        .unwrap();
    assert_eq!(refused.failed.len(), 1);
    assert!(refused.undo.is_empty());
    assert_eq!(fs::read(&file).unwrap(), original);
}

#[test]
fn utf16_matches_characters_only_and_keeps_the_byte_order() {
    let tree = Tree::new(&[("be", ""), ("le", ""), ("broken", "")]);
    let ws = tree.open();
    ws.wait_indexed();
    let put = |name: &str, data: &[u8]| fs::write(tree.path().join(name), data).unwrap();
    let bytes = |name: &str| fs::read(tree.path().join(name)).unwrap();
    put("be", b"\xfe\xffaabb");
    put("le", b"\xff\xfeaabb");
    put("broken", b"\xff\xfeaab");
    let done = ws
        .replace(replacing("aa", "q"), None, &HashSet::new())
        .unwrap();
    assert_eq!(done.replacements, 0);
    assert_eq!(bytes("broken"), b"\xff\xfeaab");
    let done = ws
        .replace(replacing("慡", "a"), None, &HashSet::new())
        .unwrap();
    assert_eq!(done.replacements, 2);
    assert_eq!(bytes("be"), b"\xfe\xff\0abb");
    assert_eq!(bytes("le"), b"\xff\xfea\0bb");
    let again = ws
        .replace(replacing("a", "慡"), None, &HashSet::new())
        .unwrap();
    assert_eq!(again.replacements, 2);
    assert_eq!(bytes("be"), b"\xfe\xffaabb");
    assert_eq!(bytes("le"), b"\xff\xfeaabb");
}

#[cfg(unix)]
#[test]
fn aliases_share_one_preview_and_one_set_of_exclusions_in_either_order() {
    for (name, alias) in [("z", "a"), ("a", "z")] {
        let tree = Tree::new(&[(name, "old old")]);
        std::os::unix::fs::symlink(name, tree.path().join(alias)).unwrap();
        let ws = tree.open();
        ws.wait_indexed();
        for spelling in [name, alias] {
            let mut query = replacing("old", "new");
            let preview = ws.search(query.clone()).unwrap();
            preview.wait();
            let shown = preview.poll(0);
            assert_eq!((shown.matched_files, shown.matches), (1, 2));
            assert_eq!(shown.files[0].path, "a");
            query.left_out.insert(spelling.into(), None);
            let done = preview
                .replace_preview(query.clone(), None, &HashSet::new())
                .unwrap();
            assert!(done.files.is_empty());
            assert_eq!(read(&tree, name), "old old");
            query.left_out.insert(spelling.into(), Some(vec![(0, 0)]));
            let done = preview
                .replace_preview(query, None, &HashSet::new())
                .unwrap();
            assert_eq!(done.replacements, 1);
            assert_eq!(read(&tree, name), "old new");
            assert_eq!(ws.restore(&done.undo, &HashSet::new()).files, ["a"]);
        }
    }
}

#[cfg(unix)]
#[test]
fn direct_replace_combines_exclusions_for_all_names_of_one_file() {
    let tree = Tree::new(&[("z", "old old")]);
    std::os::unix::fs::symlink("z", tree.path().join("a")).unwrap();
    let ws = tree.open();
    ws.wait_indexed();
    let mut q = replacing("old", "new");
    q.left_out.insert("z".into(), None);
    assert_eq!(
        ws.replace(q.clone(), None, &HashSet::new())
            .unwrap()
            .replacements,
        0
    );
    q.left_out.insert("a".into(), Some(vec![(0, 0)]));
    q.left_out.insert("z".into(), Some(vec![(0, 4)]));
    assert_eq!(
        ws.replace(q, None, &HashSet::new()).unwrap().replacements,
        0
    );
    assert_eq!(read(&tree, "z"), "old old");
}

#[cfg(unix)]
#[test]
fn alias_preview_uses_the_open_text_and_detects_same_bytes_at_another_target() {
    let tree = Tree::new(&[("z", "old"), ("other", "old")]);
    let link = tree.path().join("a");
    std::os::unix::fs::symlink("z", &link).unwrap();
    let ws = tree.open();
    ws.wait_indexed();
    let mut q = replacing("old", "new");
    q.include = vec!["a".into()];
    q.unsaved.insert("z".into(), "local".into());
    let preview = ws.search(q.clone()).unwrap();
    preview.wait();
    assert_eq!(preview.poll(0).matches, 0);
    q.unsaved.clear();
    let preview = ws.search(q.clone()).unwrap();
    preview.wait();
    assert_eq!(preview.poll(0).matches, 1);
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("other", &link).unwrap();
    assert_eq!(preview.stale(&Default::default()), ["a"]);
    assert_eq!(
        preview
            .replace_preview(q, None, &HashSet::new())
            .unwrap()
            .failed
            .len(),
        1
    );
    assert_eq!(read(&tree, "other"), "old");
}

#[cfg(unix)]
#[cfg(unix)]
#[test]
fn workspace_integrity_external_alias_is_skipped() {
    let outside = Tree::new(&[("source", "old")]);
    let tree = Tree::new(&[("inside", "old")]);
    std::os::unix::fs::symlink(outside.path().join("source"), tree.path().join("alias")).unwrap();
    let ws = tree.open();
    ws.wait_indexed();
    let done = ws
        .replace(replacing("old", "new"), None, &HashSet::new())
        .unwrap();
    assert_eq!(read(&outside, "source"), "old");
    assert_eq!(done.skipped, ["alias"]);
    assert_eq!(done.files, ["inside"]);
    assert_eq!(ws.restore(&done.undo, &HashSet::new()).files, ["inside"]);
}
