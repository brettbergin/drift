//! One folder's entries, as a file tree shows them: folders first, then
//! files, each by name; everything that is there but `.git`, with what
//! git ignores marked so it can be drawn fainter.

mod common;

use common::Tree;
use drift_workspace::{Entry, Kind};

/// Entries as (name, is a folder, is ignored).
fn listed(entries: &[Entry]) -> Vec<(&str, bool, bool)> {
    entries
        .iter()
        .map(|entry| {
            (
                entry.name.as_str(),
                entry.kind == Kind::Folder,
                entry.ignored,
            )
        })
        .collect()
}

#[test]
fn a_folder_s_entries_are_folders_first_then_by_name() {
    let tree = Tree::new(&[
        ("b.txt", ""),
        ("A.txt", ""),
        ("src/x.rs", ""),
        ("Docs/y.md", ""),
        ("empty/", ""),
        (".git/HEAD", ""),
        (".hidden-config", ""),
    ]);
    let workspace = tree.open();
    let entries = workspace.children("").unwrap();
    assert_eq!(
        listed(&entries),
        vec![
            ("Docs", true, false),
            ("empty", true, false),
            ("src", true, false),
            (".hidden-config", false, false),
            ("A.txt", false, false),
            ("b.txt", false, false),
        ]
    );
}

#[test]
fn each_entry_says_where_it_is_from_the_root() {
    let tree = Tree::new(&[("src/inner/a.rs", ""), ("src/b.rs", "")]);
    let workspace = tree.open();
    let top = workspace.children("").unwrap();
    assert_eq!(top[0].path, "src");
    let inside = workspace.children("src").unwrap();
    let paths: Vec<&str> = inside.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, vec!["src/inner", "src/b.rs"]);
    let deeper = workspace.children("src/inner").unwrap();
    assert_eq!(deeper[0].path, "src/inner/a.rs");
    // A slash on the end is the same folder.
    assert_eq!(workspace.children("src/").unwrap(), inside);
}

#[test]
fn what_git_ignores_is_listed_and_marked() {
    let tree = Tree::new(&[
        (".gitignore", "build/\n*.log\n"),
        ("build/out.o", ""),
        ("x.log", ""),
        ("a.rs", ""),
    ]);
    let workspace = tree.open();
    assert_eq!(
        listed(&workspace.children("").unwrap()),
        vec![
            ("build", true, true),
            (".gitignore", false, false),
            ("a.rs", false, false),
            ("x.log", false, true),
        ]
    );
}

#[test]
fn everything_in_an_ignored_folder_is_ignored() {
    let tree = Tree::new(&[
        (".gitignore", "build/\n"),
        ("build/out.o", ""),
        ("build/deep/x.o", ""),
    ]);
    let workspace = tree.open();
    assert_eq!(
        listed(&workspace.children("build").unwrap()),
        vec![("deep", true, true), ("out.o", false, true)]
    );
}

#[test]
fn a_rule_in_a_folder_above_reaches_down() {
    let tree = Tree::new(&[
        (".gitignore", "*.tmp\n"),
        ("src/keep.rs", ""),
        ("src/scratch.tmp", ""),
    ]);
    let workspace = tree.open();
    assert_eq!(
        listed(&workspace.children("src").unwrap()),
        vec![("keep.rs", false, false), ("scratch.tmp", false, true)]
    );
}

#[cfg(unix)]
#[test]
fn a_link_is_what_it_points_at() {
    let tree = Tree::new(&[("real/a.txt", ""), ("b.txt", "")]);
    std::os::unix::fs::symlink(tree.path().join("real"), tree.path().join("alias")).unwrap();
    std::os::unix::fs::symlink(tree.path().join("gone"), tree.path().join("broken")).unwrap();
    let workspace = tree.open();
    assert_eq!(
        listed(&workspace.children("").unwrap()),
        vec![
            ("alias", true, false),
            ("real", true, false),
            ("b.txt", false, false),
            ("broken", false, false),
        ]
    );
}

#[test]
fn nothing_outside_the_root_is_listed() {
    let tree = Tree::new(&[("in/a.txt", "")]);
    let workspace = drift_workspace::Workspace::open(&tree.path().join("in")).unwrap();
    assert!(workspace.children("..").is_err());
    assert!(workspace.children("../in").is_err());
    assert!(workspace.children("/etc").is_err());
    assert!(workspace.children("a.txt/../..").is_err());
}

#[test]
fn a_folder_that_is_not_there_is_an_error() {
    let tree = Tree::new(&[("a.txt", "")]);
    let workspace = tree.open();
    assert!(workspace.children("missing").is_err());
    assert!(workspace.children("a.txt").is_err());
}
