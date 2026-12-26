//! The files of an open folder: every file under it that git would not
//! leave out, found on a thread of its own, in an order that does not
//! change from one look to the next.
// What only its Unix tests use.
#![cfg_attr(windows, allow(unused_imports))]

mod common;

use std::fs;

use common::{Tree, files};
use drift_workspace::Workspace;

#[test]
fn every_file_under_the_root_is_listed_in_order() {
    let tree = Tree::new(&[
        ("b.txt", ""),
        ("a/z.rs", ""),
        ("a/b/c.rs", ""),
        ("Makefile", ""),
        ("empty/", ""),
    ]);
    // By path, letters compared without their case.
    assert_eq!(
        files(&tree.open()),
        vec!["a/b/c.rs", "a/z.rs", "b.txt", "Makefile"]
    );
}

#[test]
fn what_git_ignores_is_left_out() {
    let tree = Tree::new(&[
        (".gitignore", "build/\n*.log\n!keep.log\n"),
        ("build/out.o", ""),
        ("x.log", ""),
        ("keep.log", ""),
        ("src/a.rs", ""),
        ("src/.gitignore", "secret.txt\n"),
        ("src/secret.txt", ""),
        ("src/open.txt", ""),
    ]);
    assert_eq!(
        files(&tree.open()),
        vec![
            ".gitignore",
            "keep.log",
            "src/.gitignore",
            "src/a.rs",
            "src/open.txt"
        ]
    );
}

/// A tree written out of git holds only what git holds, and git
/// ignores nothing it holds: opened whole, what an ignore file names
/// is listed too, and it stays so when the folder is looked at again.
#[test]
fn a_folder_opened_whole_lists_what_an_ignore_file_names_too() {
    let tree = Tree::new(&[
        (".gitignore", "build/\n*.log\nnode_modules/\n"),
        (".ignore", "gen/\n"),
        ("build/out.py", ""),
        ("x.log", ""),
        ("gen/a.py", ""),
        ("app/node_modules/x/wire.py", ""),
        ("src/a.rs", ""),
        (".git/HEAD", "ref: refs/heads/main\n"),
    ]);
    let all = vec![
        ".gitignore",
        ".ignore",
        "app/node_modules/x/wire.py",
        "build/out.py",
        "gen/a.py",
        "src/a.rs",
        "x.log",
    ];
    let whole = Workspace::open_whole(&tree.path()).expect("the folder opens");
    assert_eq!(files(&whole), all);
    whole.refresh();
    assert_eq!(files(&whole), all);
    assert_eq!(
        files(&tree.open()),
        vec![".gitignore", ".ignore", "src/a.rs"]
    );
}

#[test]
fn the_git_folder_is_left_out_and_other_hidden_files_are_not() {
    let tree = Tree::new(&[
        (".git/HEAD", "ref: refs/heads/main\n"),
        (".git/objects/ab/cdef", ""),
        (".hidden-config", ""),
        (".github/workflows/ci.yaml", ""),
        ("a.txt", ""),
    ]);
    assert_eq!(
        files(&tree.open()),
        vec![".github/workflows/ci.yaml", ".hidden-config", "a.txt"]
    );
}

#[test]
fn an_ignore_file_is_honored_as_a_gitignore_is() {
    let tree = Tree::new(&[
        (".ignore", "vendor/\n"),
        ("vendor/lib.js", ""),
        ("app.js", ""),
    ]);
    assert_eq!(files(&tree.open()), vec![".ignore", "app.js"]);
}

#[test]
fn looking_again_sees_what_changed() {
    let tree = Tree::new(&[("a.txt", ""), ("b.txt", "")]);
    let workspace = tree.open();
    assert_eq!(files(&workspace), vec!["a.txt", "b.txt"]);
    tree.write("sub/c.txt", "");
    tree.remove("a.txt");
    // Not until it is told to look.
    assert_eq!(files(&workspace), vec!["a.txt", "b.txt"]);
    workspace.refresh();
    assert_eq!(files(&workspace), vec!["b.txt", "sub/c.txt"]);
}

#[test]
fn the_root_is_the_folder_s_real_path_and_its_name_the_last_part() {
    let tree = Tree::new(&[("sub/a.txt", "")]);
    let workspace = Workspace::open(&tree.path().join("sub/../sub")).unwrap();
    assert_eq!(workspace.root(), tree.path().join("sub"));
    assert_eq!(workspace.name(), "sub");
}

#[test]
fn what_is_not_a_folder_does_not_open() {
    let tree = Tree::new(&[("a.txt", "")]);
    assert!(Workspace::open(&tree.path().join("a.txt")).is_err());
    assert!(Workspace::open(&tree.path().join("missing")).is_err());
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_is_a_file_and_a_link_to_a_folder_is_not_followed() {
    let tree = Tree::new(&[("real/a.txt", ""), ("b.txt", "")]);
    std::os::unix::fs::symlink(tree.path().join("b.txt"), tree.path().join("link.txt")).unwrap();
    std::os::unix::fs::symlink(tree.path().join("real"), tree.path().join("loop")).unwrap();
    // A folder reached through a link is reached again by its own
    // name, and one that links to what holds it never ends.
    assert_eq!(files(&tree.open()), vec!["b.txt", "link.txt", "real/a.txt"]);
    assert!(fs::metadata(tree.path().join("loop")).unwrap().is_dir());
}

#[test]
fn the_index_says_while_it_is_still_looking() {
    let tree = Tree::new(&[("a.txt", "")]);
    let workspace = tree.open();
    workspace.wait_indexed();
    assert!(!workspace.is_indexing());
    assert_eq!(workspace.files().len(), 1);
}
