//! Finding a file by typing some of its path. The letters typed must
//! appear in order, not necessarily together; among the files they fit,
//! the ones a person most likely means come first: letters in the
//! file's name before letters in its folders, starts of names and words
//! before their middles, letters together before letters apart, and a
//! shorter path when all else is equal.

mod common;

use common::Tree;
use drift_workspace::rank;

/// The paths `query` finds among `paths`, best first.
fn found(paths: &[&str], query: &str) -> Vec<String> {
    rank(paths, query, 100)
        .matches
        .into_iter()
        .map(|found| found.path)
        .collect()
}

#[test]
fn nothing_typed_lists_the_files_as_they_are() {
    let paths = ["b.txt", "a/z.rs", "Makefile"];
    assert_eq!(found(&paths, ""), paths);
    assert_eq!(found(&paths, "   "), paths);
}

#[test]
fn letters_match_in_order_not_necessarily_together() {
    let paths = ["src/main.rs", "README.md"];
    assert_eq!(found(&paths, "mnrs"), vec!["src/main.rs"]);
    assert_eq!(found(&paths, "srcmain"), vec!["src/main.rs"]);
    assert_eq!(found(&paths, "xyz"), Vec::<String>::new());
    // In order: the s of rs is after the m.
    assert_eq!(found(&paths, "rsm"), Vec::<String>::new());
}

#[test]
fn case_does_not_matter() {
    let paths = ["README.md", "src/Main.rs"];
    assert_eq!(found(&paths, "readme"), vec!["README.md"]);
    assert_eq!(found(&paths, "MAIN"), vec!["src/Main.rs"]);
}

#[test]
fn letters_in_the_name_beat_letters_in_the_folders() {
    let paths = ["main/helpers/util.rs", "src/main.rs"];
    assert_eq!(found(&paths, "main")[0], "src/main.rs");
}

#[test]
fn the_start_of_a_name_beats_its_middle() {
    let paths = ["src/domain.rs", "src/main.rs"];
    assert_eq!(found(&paths, "main")[0], "src/main.rs");
    let paths = ["lib/reconfigure.py", "lib/config.py"];
    assert_eq!(found(&paths, "config")[0], "lib/config.py");
}

#[test]
fn starts_of_words_count() {
    let paths = [
        "engine/new_cache.rs",
        "Sources/Editor/EditorWindowController.swift",
    ];
    assert_eq!(
        found(&paths, "ewc")[0],
        "Sources/Editor/EditorWindowController.swift"
    );
    let paths = ["src/unpacker.rs", "src/user_profile.rs"];
    assert_eq!(found(&paths, "up")[0], "src/user_profile.rs");
}

#[test]
fn letters_together_beat_letters_apart() {
    let paths = ["src/a_b_c_view.rs", "src/abc.rs"];
    assert_eq!(found(&paths, "abc")[0], "src/abc.rs");
}

#[test]
fn a_shorter_path_wins_when_all_else_is_equal() {
    let paths = ["a/b/lib.rs", "lib.rs", "a/lib.rs"];
    assert_eq!(
        found(&paths, "lib"),
        vec!["lib.rs", "a/lib.rs", "a/b/lib.rs"]
    );
}

#[test]
fn folders_can_be_typed_too() {
    let paths = [
        "docs/kernel.md",
        "crates/drift-kernel/src/document.rs",
        "crates/drift-buffer/src/document.rs",
    ];
    assert_eq!(
        found(&paths, "kern/doc"),
        vec!["crates/drift-kernel/src/document.rs"]
    );
    assert_eq!(
        found(&paths, "buffer document")[0],
        "crates/drift-buffer/src/document.rs"
    );
}

#[test]
fn spaces_typed_are_not_letters() {
    let paths = ["src/main.rs"];
    assert_eq!(found(&paths, "main rs"), vec!["src/main.rs"]);
    assert_eq!(found(&paths, " m a i n "), vec!["src/main.rs"]);
}

#[test]
fn a_match_says_which_letters_it_is() {
    let ranked = rank(&["src/main.rs"], "mr", 10);
    // The m that starts the name and the r that starts its ending.
    assert_eq!(ranked.matches[0].positions, vec![4, 9]);
    let ranked = rank(&["src/main.rs"], "", 10);
    assert_eq!(ranked.matches[0].positions, Vec::<usize>::new());
}

#[test]
fn the_letters_are_counted_in_utf16_units() {
    // An e with an acute is one unit and the clef is two.
    let ranked = rank(&["\u{e9}\u{1d11e}/main.rs"], "main", 10);
    assert_eq!(ranked.matches[0].positions, vec![4, 5, 6, 7]);
}

#[test]
fn letters_that_are_not_ascii_can_be_typed() {
    let paths = ["notes/caf\u{e9}.md", "notes/cafe.md"];
    assert_eq!(found(&paths, "caf\u{e9}"), vec!["notes/caf\u{e9}.md"]);
}

#[test]
fn no_more_come_back_than_asked_for_and_the_total_says_how_many_fit() {
    let paths: Vec<String> = (0..50).map(|n| format!("src/file{n}.rs")).collect();
    let ranked = rank(&paths, "file", 7);
    assert_eq!(ranked.matches.len(), 7);
    assert_eq!(ranked.total, 50);
    let ranked = rank(&paths, "file49", 7);
    assert_eq!(ranked.matches.len(), 1);
    assert_eq!(ranked.total, 1);
}

#[test]
fn equal_matches_keep_the_order_of_the_list() {
    let paths = ["a/one.rs", "b/one.rs", "c/one.rs"];
    assert_eq!(found(&paths, "one"), paths);
}

#[test]
fn an_open_folder_finds_its_files() {
    let tree = Tree::new(&[
        (".gitignore", "build/\n"),
        ("build/main.o", ""),
        ("src/main.rs", ""),
        ("src/lib.rs", ""),
    ]);
    let workspace = tree.open();
    workspace.wait_indexed();
    let ranked = workspace.find("main", 10);
    let paths: Vec<&str> = ranked
        .matches
        .iter()
        .map(|found| found.path.as_str())
        .collect();
    assert_eq!(paths, vec!["src/main.rs"], "what git ignores is not found");
    assert!(!ranked.indexing);
}

#[test]
fn complete_characters_match_without_splicing_utf8_bytes() {
    let paths = ["É.txt", "èΩ.txt", "Åland.txt", "test.txt"];
    assert_eq!(found(&paths, "É"), vec!["É.txt"]);
    assert_eq!(found(&paths, "é"), vec!["É.txt"]);
    assert_eq!(found(&paths, "åLAND"), vec!["Åland.txt"]);
    assert_eq!(found(&paths, "Test"), vec!["test.txt"]);
    assert_eq!(
        rank(&["🙂/ÉÅ.txt"], "éå", 1).matches[0].positions,
        vec![3, 4]
    );
    assert_eq!(
        rank(&["İx"], "i\u{307}X", 1).matches[0].positions,
        vec![0, 1]
    );
    assert_eq!(found(&["èΩ.txt"], "é").len(), 0);
}
