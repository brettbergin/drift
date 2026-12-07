//! A function's history: each version of a stretch of lines, newest
//! first, through the commits that changed it, a file's new name, and
//! a move from one file to another.

mod common;

use common::Fixture;
use drift_git::Version;

const ONE: &str = "\
import os

def helper():
    return 1

def handle(x):
    y = x
    return y

def other():
    pass
";

/// Each version as (the first line of its commit's message, or `now`,
/// its path, its first line, its text).
fn told(versions: &[Version]) -> Vec<(String, String, u32, String)> {
    versions
        .iter()
        .map(|version| {
            (
                version
                    .commit
                    .as_ref()
                    .map_or("now".to_string(), |commit| commit.subject.clone()),
                version.path.clone(),
                version.line,
                version
                    .lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })
        .collect()
}

/// The lines of `version` that came with it.
fn came(version: &Version) -> Vec<&str> {
    version
        .lines
        .iter()
        .filter(|line| line.came)
        .map(|line| line.text.as_str())
        .collect()
}

#[test]
fn each_commit_that_changed_the_function_is_a_version_newest_first() {
    let fixture = Fixture::new();
    fixture.write("app.py", ONE);
    fixture.commit("one");
    fixture.write("app.py", &ONE.replace("    y = x\n", "    y = x + 1\n"));
    fixture.commit("two");
    // Not the function: no version.
    fixture.write(
        "app.py",
        &ONE.replace("    y = x\n", "    y = x + 1\n")
            .replace("pass", "return 2"),
    );
    fixture.commit("elsewhere");
    let text = fixture.read("app.py");
    let versions = fixture
        .repo()
        .history_of("app.py", 5, 7, Some(&text), Some("handle"))
        .unwrap();
    assert_eq!(
        told(&versions),
        vec![
            (
                "two".into(),
                "app.py".into(),
                5,
                "def handle(x):\n    y = x + 1\n    return y".into()
            ),
            (
                "one".into(),
                "app.py".into(),
                5,
                "def handle(x):\n    y = x\n    return y".into()
            ),
        ]
    );
    assert_eq!(came(&versions[0]), vec!["    y = x + 1"]);
    assert_eq!(versions[0].gone, 1);
    assert!(!versions[0].born);
    assert!(versions[1].born, "the first version is where it was born");
    assert_eq!(came(&versions[1]).len(), 3);
    let commit = versions[0].commit.as_ref().unwrap();
    assert_eq!(commit.author, "Ada");
}

#[test]
fn a_file_that_is_renamed_is_followed() {
    let fixture = Fixture::new();
    fixture.write("app.py", ONE);
    fixture.commit("one");
    fixture.git(&["mv", "app.py", "web.py"]);
    fixture.commit("renamed");
    fixture.write(
        "web.py",
        &format!("# top\n{}", ONE.replace("return y", "return y * 2")),
    );
    fixture.commit("three");
    let text = fixture.read("web.py");
    let versions = fixture
        .repo()
        .history_of("web.py", 6, 8, Some(&text), None)
        .unwrap();
    let said = told(&versions);
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(
        (said[0].0.as_str(), said[0].1.as_str(), said[0].2),
        ("three", "web.py", 6)
    );
    assert_eq!(
        (said[1].0.as_str(), said[1].1.as_str(), said[1].2),
        ("one", "app.py", 5)
    );
}

#[test]
fn a_function_moved_to_another_file_is_followed_there() {
    let fixture = Fixture::new();
    fixture.write("app.py", ONE);
    fixture.commit("one");
    fixture.write("app.py", &ONE.replace("    y = x\n", "    y = x + 1\n"));
    fixture.commit("two");
    // Cut from app.py and put in handlers.py.
    let moved = "def handle(x):\n    y = x + 1\n    return y\n";
    fixture.write(
        "app.py",
        &ONE.replace("def handle(x):\n    y = x\n    return y\n\n", ""),
    );
    fixture.write("handlers.py", &format!("import sys\n\n{moved}"));
    fixture.commit("moved");
    fixture.write(
        "handlers.py",
        &format!("import sys\n\n{}", moved.replace("return y", "return -y")),
    );
    fixture.commit("four");
    let text = fixture.read("handlers.py");
    let versions = fixture
        .repo()
        .history_of("handlers.py", 2, 4, Some(&text), Some("handle"))
        .unwrap();
    let said = told(&versions);
    let names: Vec<(&str, &str)> = said
        .iter()
        .map(|(subject, path, _, _)| (subject.as_str(), path.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("four", "handlers.py"),
            ("moved", "handlers.py"),
            ("two", "app.py"),
            ("one", "app.py"),
        ]
    );
    let moved_from = versions[1].moved_from.as_ref().expect("the move is said");
    assert_eq!((moved_from.path.as_str(), moved_from.line), ("app.py", 5));
    assert!(!versions[1].born, "it was not born where it moved to");
    assert!(versions[3].born);
}

#[test]
fn text_not_committed_is_the_newest_version_and_its_lines_are_found_in_the_last_commit() {
    let fixture = Fixture::new();
    fixture.write("app.py", ONE);
    fixture.commit("one");
    // Two lines above it, and a change in it, not committed.
    let text = format!("# a\n# b\n{}", ONE.replace("return y", "return y or 0"));
    let versions = fixture
        .repo()
        .history_of("app.py", 7, 9, Some(&text), Some("handle"))
        .unwrap();
    let said = told(&versions);
    assert_eq!(
        said,
        vec![
            (
                "now".into(),
                "app.py".into(),
                7,
                "def handle(x):\n    y = x\n    return y or 0".into()
            ),
            (
                "one".into(),
                "app.py".into(),
                5,
                "def handle(x):\n    y = x\n    return y".into()
            ),
        ]
    );
    assert_eq!(came(&versions[0]), vec!["    return y or 0"]);
    assert_eq!(versions[0].gone, 1);
}

#[test]
fn a_function_written_since_the_last_commit_has_only_its_text_now() {
    let fixture = Fixture::new();
    fixture.write("app.py", ONE);
    fixture.commit("one");
    let text = format!("{ONE}\ndef fresh():\n    return 3\n");
    let versions = fixture
        .repo()
        .history_of("app.py", 12, 13, Some(&text), Some("fresh"))
        .unwrap();
    assert_eq!(
        told(&versions),
        vec![(
            "now".into(),
            "app.py".into(),
            12,
            "def fresh():\n    return 3".into()
        )]
    );
    assert!(versions[0].born);
}

#[test]
fn a_file_git_has_never_had_has_only_its_text_now() {
    let fixture = Fixture::new();
    fixture.write("app.py", ONE);
    fixture.commit("one");
    let versions = fixture
        .repo()
        .history_of("new.py", 0, 1, Some("def a():\n    pass\n"), None)
        .unwrap();
    assert_eq!(versions.len(), 1);
    assert!(versions[0].commit.is_none());
}

#[test]
fn a_range_that_is_no_range_is_refused() {
    let fixture = Fixture::new();
    fixture.write("app.py", ONE);
    fixture.commit("one");
    assert!(
        fixture
            .repo()
            .history_of("app.py", 4, 2, None, None)
            .is_err()
    );
    assert!(fixture.repo().history_of("-x", 0, 1, None, None).is_err());
}
