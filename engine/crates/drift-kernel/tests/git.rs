//! The engine's git commands (`git.*`): every one answers at once with
//! a number, and what git said comes later as an event, so nothing the
//! shell does waits on git. What cannot be undone is not done until it
//! has been asked about.
//!
//! How git is run and read is `drift-git`'s, and tested there against
//! git itself. These are about the commands: that each reaches git,
//! what comes back, and what is asked first.
// What only its Unix tests use.
#![cfg_attr(windows, allow(dead_code))]

use std::fs;
use std::path::{Path, PathBuf};

use drift_kernel::Engine;
use serde_json::{Value, json};

#[path = "support/repo.rs"]
mod support;
use support::{Fixture, ask, asked, run, twenty, with_line};

// Asking and answering.

#[test]
fn a_question_is_answered_at_once_with_a_number_and_later_with_what_git_said() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    let first = run(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_eq!(
        first.as_object().map(|object| object.len()),
        Some(1),
        "a number and nothing else: {first}"
    );
    let request = first["request"].as_u64().expect("a number");
    let second = run(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_ne!(
        second["request"].as_u64(),
        Some(request),
        "each asking has its own"
    );
    // The answers are events, taken in when events are asked for.
    let mut answered = Vec::new();
    for _ in 0..2000 {
        let polled = run(&mut engine, "git.poll", json!({}));
        for event in polled["events"].as_array().expect("events") {
            if event["type"] == "answer" {
                answered.push(event["request"].as_u64().unwrap());
                assert_eq!(event["result"]["repository"], true);
            }
        }
        if answered.len() == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        answered,
        vec![request, second["request"].as_u64().unwrap()],
        "in the order they were asked"
    );
    // And only once.
    let again = run(&mut engine, "git.poll", json!({}));
    assert_eq!(again["events"], json!([]));
}

#[test]
fn status_says_where_the_checkout_is_and_what_has_changed() {
    let fixture = Fixture::new();
    fixture.write("f.txt", &with_line(&twenty(), 2, "line two"));
    fixture.write("new.txt", "new\n");
    fixture.write("other.txt", "other, staged\n");
    fixture.git(&["add", "other.txt"]);
    let (mut engine, workspace) = fixture.engine();
    let status = ask(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_eq!(status["repository"], true);
    assert_eq!(status["root"], json!(fixture.root()));
    assert_eq!(status["head"]["branch"], "main");
    assert_eq!(status["head"]["commit"], json!(fixture.head()));
    assert_eq!(status["head"]["upstream"], Value::Null);
    let mut entries: Vec<(String, String, String)> = status["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|entry| {
            (
                entry["path"].as_str().unwrap().to_string(),
                entry["index"].as_str().unwrap().to_string(),
                entry["worktree"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    entries.sort();
    let named = |path: &str, index: &str, worktree: &str| {
        (path.to_string(), index.to_string(), worktree.to_string())
    };
    assert_eq!(
        entries,
        vec![
            named("f.txt", "none", "modified"),
            named("new.txt", "untracked", "untracked"),
            named("other.txt", "modified", "none"),
        ]
    );
}

#[test]
fn a_folder_that_is_in_no_repository_is_said_to_be_and_is_not_an_error() {
    let fixture = Fixture::folder();
    fixture.write("a.txt", "one\n");
    let (mut engine, workspace) = fixture.engine();
    let status = ask(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_eq!(status, json!({"repository": false}));
    // Anything else asked of it is refused, with why.
    let (refused, _) = asked(&mut engine, "git.branches", json!({"workspace": workspace}));
    assert_eq!(refused.unwrap_err()["code"], "not_a_repository");
}

#[test]
fn a_folder_inside_a_repository_is_answered_for_the_whole_repository() {
    let fixture = Fixture::new();
    fixture.write("sub/inner.txt", "inner\n");
    fixture.write("f.txt", &with_line(&twenty(), 2, "line two"));
    let (mut engine, workspace) = fixture.engine_on(&fixture.root().join("sub"));
    let status = ask(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_eq!(status["root"], json!(fixture.root()));
    let mut paths: Vec<&str> = status["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        vec!["f.txt", "sub/inner.txt"],
        "from the repository's top, not the folder's"
    );
}

#[test]
fn with_no_git_to_run_every_answer_says_so() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    run(
        &mut engine,
        "git.configure",
        json!({"program": "/nonexistent/folder/git"}),
    );
    let (refused, _) = asked(&mut engine, "git.status", json!({"workspace": workspace}));
    let error = refused.unwrap_err();
    assert_eq!(error["code"], "no_git");
    assert!(
        error["message"].as_str().unwrap().contains("git"),
        "{error}"
    );
}

#[test]
fn what_git_refuses_is_an_answer_in_gits_own_words() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    let (refused, _) = asked(
        &mut engine,
        "git.switch",
        json!({"workspace": workspace, "name": "no-such-branch"}),
    );
    let error = refused.unwrap_err();
    assert_eq!(error["code"], "git_failed");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("no-such-branch"),
        "{error}"
    );
}

#[test]
fn a_folder_that_is_not_open_cannot_be_asked_about() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    run(
        &mut engine,
        "workspace.close",
        json!({"workspace": workspace}),
    );
    let refused = engine
        .run("git.status", json!({"workspace": workspace}))
        .unwrap_err();
    assert_eq!(refused.code, "no_such_workspace");
}

// Staging and committing.

#[test]
fn files_are_staged_and_unstaged_and_whoever_listens_is_told_the_repository_changed() {
    let fixture = Fixture::new();
    fixture.write("f.txt", &with_line(&twenty(), 2, "line two"));
    fixture.write("new.txt", "new\n");
    let (mut engine, workspace) = fixture.engine();
    let (staged, events) = asked(
        &mut engine,
        "git.stage",
        json!({"workspace": workspace, "paths": ["f.txt", "new.txt"]}),
    );
    staged.expect("staged");
    assert_eq!(fixture.short(), vec!["M  f.txt", "A  new.txt"]);
    assert!(
        events
            .iter()
            .any(|event| event["type"] == "changed" && event["workspace"] == workspace),
        "{events:?}"
    );
    ask(
        &mut engine,
        "git.unstage",
        json!({"workspace": workspace, "paths": ["new.txt"]}),
    );
    assert_eq!(fixture.short(), vec!["M  f.txt", "?? new.txt"]);
    ask(
        &mut engine,
        "git.unstage_all",
        json!({"workspace": workspace}),
    );
    assert_eq!(fixture.short(), vec![" M f.txt", "?? new.txt"]);
    ask(
        &mut engine,
        "git.stage_all",
        json!({"workspace": workspace}),
    );
    assert_eq!(fixture.short(), vec!["M  f.txt", "A  new.txt"]);
    // Looking changes nothing, and says nothing changed.
    for looking in ["git.branches", "git.stashes", "git.worktrees", "git.log"] {
        let (_, events) = asked(&mut engine, looking, json!({"workspace": workspace}));
        assert!(
            events.iter().all(|event| event["type"] != "changed"),
            "{looking}: {events:?}"
        );
    }
    let (_, events) = asked(&mut engine, "git.status", json!({"workspace": workspace}));
    assert!(
        events.iter().all(|event| event["type"] != "changed"),
        "{events:?}"
    );
}

#[test]
fn a_rename_is_shown_and_unstaged_whole_from_its_one_row() {
    // The reproduction of #235: a pure rename, staged, asked of and
    // unstaged by the path its status row shows.
    let fixture = Fixture::new();
    fixture.write("old.txt", &twenty());
    fixture.write("other.txt", "other\n");
    fixture.commit("first");
    fixture.write("other.txt", "other, changed\n");
    fixture.git(&["add", "other.txt"]);
    fixture.git(&["mv", "old.txt", "new.txt"]);
    let (mut engine, workspace) = fixture.engine();
    let diff = ask(
        &mut engine,
        "git.diff",
        json!({"workspace": workspace, "path": "new.txt", "staged": true}),
    );
    assert_eq!(diff["from"], "old.txt", "{diff}");
    assert_eq!(diff["hunks"], json!([]), "{diff}");
    ask(
        &mut engine,
        "git.unstage",
        json!({"workspace": workspace, "paths": ["new.txt"]}),
    );
    assert_eq!(
        fixture.short(),
        vec![" D old.txt", "M  other.txt", "?? new.txt"]
    );
    assert_eq!(
        fixture.git(&["diff", "--cached", "--name-only"]),
        "other.txt\n"
    );
    assert_eq!(fixture.read("new.txt"), twenty());
}

fn changed_in_two_places(fixture: &Fixture) {
    fixture.write(
        "f.txt",
        &with_line(&with_line(&twenty(), 2, "line two"), 18, "line eighteen"),
    );
}

#[test]
fn the_changes_to_a_file_come_as_hunks_of_lines() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let diff = ask(
        &mut engine,
        "git.diff",
        json!({"workspace": workspace, "path": "f.txt"}),
    );
    assert_eq!(diff["path"], "f.txt");
    let hunks = diff["hunks"].as_array().expect("hunks");
    assert_eq!(hunks.len(), 2);
    assert_eq!(hunks[0]["old_start"], 1);
    let lines: Vec<(&str, &str)> = hunks[0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["kind"].as_str().unwrap(),
                line["text"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        lines,
        vec![
            ("context", "line 1"),
            ("removed", "line 2"),
            ("added", "line two"),
            ("context", "line 3"),
            ("context", "line 4"),
            ("context", "line 5"),
        ]
    );
    // What is staged is asked for by name; there is none yet.
    let staged = ask(
        &mut engine,
        "git.diff",
        json!({"workspace": workspace, "path": "f.txt", "staged": true}),
    );
    assert_eq!(staged["hunks"], json!([]));
}

#[test]
fn a_hunk_and_some_of_its_lines_are_staged_and_unstaged_by_number() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let only_second = with_line(&twenty(), 18, "line eighteen");
    ask(
        &mut engine,
        "git.stage_hunk",
        json!({"workspace": workspace, "path": "f.txt", "hunk": 1}),
    );
    assert_eq!(
        fixture.git(&["show", ":f.txt"]),
        only_second,
        "the index has the second change alone"
    );
    ask(
        &mut engine,
        "git.unstage_hunk",
        json!({"workspace": workspace, "path": "f.txt", "hunk": 0}),
    );
    assert_eq!(fixture.git(&["show", ":f.txt"]), twenty());
    // Of the first hunk (` 1`, `-2`, `+two`, ...), the removal alone.
    ask(
        &mut engine,
        "git.stage_lines",
        json!({"workspace": workspace, "path": "f.txt", "hunk": 0, "lines": [1]}),
    );
    let without_two: String = twenty().replace("line 2\n", "");
    assert_eq!(fixture.git(&["show", ":f.txt"]), without_two);
    ask(
        &mut engine,
        "git.unstage_lines",
        json!({"workspace": workspace, "path": "f.txt", "hunk": 0, "lines": [1]}),
    );
    assert_eq!(fixture.git(&["show", ":f.txt"]), twenty());
    // A hunk that is not there is refused by drift, not by git.
    let (refused, _) = asked(
        &mut engine,
        "git.stage_hunk",
        json!({"workspace": workspace, "path": "f.txt", "hunk": 9}),
    );
    assert_eq!(refused.unwrap_err()["code"], "refused");
}

#[test]
fn a_commit_is_made_of_what_is_staged_and_comes_back_as_itself() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let before = fixture.head();
    // Asked one after the other with no waiting between: done in the
    // order asked.
    run(
        &mut engine,
        "git.stage",
        json!({"workspace": workspace, "paths": ["f.txt"]}),
    );
    let made = ask(
        &mut engine,
        "git.commit",
        json!({"workspace": workspace, "message": "Say two in words\n"}),
    );
    assert_eq!(made["id"], json!(fixture.head()));
    assert_eq!(made["subject"], "Say two in words");
    assert_eq!(
        made["author"], "Ada",
        "git was run as the test said to run it, not as this machine is set up"
    );
    assert_eq!(made["parents"], json!([before]));
    assert_eq!(fixture.short(), Vec::<String>::new());
    // And amended.
    fixture.write("other.txt", "other, forgotten\n");
    run(
        &mut engine,
        "git.stage_all",
        json!({"workspace": workspace}),
    );
    let amended = ask(
        &mut engine,
        "git.commit",
        json!({"workspace": workspace, "message": "Say two in words, and more", "amend": true}),
    );
    assert_eq!(amended["id"], json!(fixture.head()));
    assert_eq!(
        amended["parents"],
        json!([before]),
        "in place of the last, not after it"
    );
}

// What cannot be undone is asked about first.

/// What asking `name` with `args` came to: a question to put to the
/// person. Fails the test if it was anything else.
fn question(engine: &mut Engine, name: &str, args: Value) -> (String, String) {
    let answer = ask(engine, name, args);
    let confirm = &answer["confirm"];
    assert!(confirm.is_object(), "{name} did not ask first: {answer}");
    let (message, detail) = (
        confirm["message"].as_str().unwrap_or(""),
        confirm["detail"].as_str().unwrap_or(""),
    );
    assert!(
        message.ends_with('?'),
        "{name} asks a question: {message:?}"
    );
    assert!(!detail.is_empty(), "{name} says what would be lost");
    (message.to_string(), detail.to_string())
}

/// `args` with `"confirmed": true` added.
fn confirmed(mut args: Value) -> Value {
    args["confirmed"] = json!(true);
    args
}

#[test]
fn discarding_changes_asks_first_saying_what_goes() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    fixture.write("new.txt", "new\n");
    let (mut engine, workspace) = fixture.engine();
    let args = json!({"workspace": workspace, "paths": ["f.txt", "new.txt"]});
    // Asking changes nothing, and nobody is told that anything did.
    let (_, events) = asked(&mut engine, "git.discard", args.clone());
    assert!(
        events.iter().all(|event| event["type"] != "changed"),
        "{events:?}"
    );
    let (message, detail) = question(&mut engine, "git.discard", args.clone());
    assert_eq!(message, "Discard the changes to 2 files?");
    assert!(
        detail.contains("new.txt") && detail.contains("deleted"),
        "{detail}"
    );
    assert!(detail.contains("cannot be undone"), "{detail}");
    assert_eq!(
        fixture.short(),
        vec![" M f.txt", "?? new.txt"],
        "asked, nothing has gone"
    );
    // One file is named.
    let (message, _) = question(
        &mut engine,
        "git.discard",
        json!({"workspace": workspace, "paths": ["f.txt"]}),
    );
    assert_eq!(message, "Discard the changes to f.txt?");

    let done = ask(&mut engine, "git.discard", confirmed(args));
    assert!(done["confirm"].is_null(), "{done}");
    assert_eq!(fixture.short(), Vec::<String>::new());
    assert_eq!(fixture.read("f.txt"), twenty());
}

#[test]
fn discarding_one_hunk_asks_first() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let args = json!({"workspace": workspace, "path": "f.txt", "hunk": 0});
    let (message, _) = question(&mut engine, "git.discard_hunk", args.clone());
    assert_eq!(message, "Discard this change to f.txt?");
    assert_eq!(
        fixture.read("f.txt").lines().nth(1),
        Some("line two"),
        "asked, it is still there"
    );
    ask(&mut engine, "git.discard_hunk", confirmed(args));
    assert_eq!(
        fixture.read("f.txt"),
        with_line(&twenty(), 18, "line eighteen")
    );
}

#[test]
fn discarding_some_lines_of_a_hunk_asks_first() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    let (mut engine, workspace) = fixture.engine();
    // Of the first hunk (` 1`, `-2`, `+two`, ...), both its changed
    // lines.
    let args = json!({"workspace": workspace, "path": "f.txt", "hunk": 0, "lines": [1, 2]});
    let (message, detail) = question(&mut engine, "git.discard_lines", args.clone());
    assert_eq!(message, "Discard this change to f.txt?");
    assert!(detail.contains("cannot be undone"), "{detail}");
    assert_eq!(
        fixture.read("f.txt").lines().nth(1),
        Some("line two"),
        "asked, it is still there"
    );
    ask(&mut engine, "git.discard_lines", confirmed(args));
    assert_eq!(
        fixture.read("f.txt"),
        with_line(&twenty(), 18, "line eighteen")
    );
}

#[test]
fn dropping_a_stash_asks_first_and_the_other_stash_commands_do_what_they_say() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let put_away = ask(
        &mut engine,
        "git.stash",
        json!({"workspace": workspace, "message": "half an idea"}),
    );
    assert_eq!(put_away["stashed"], true);
    assert_eq!(fixture.read("f.txt"), twenty());
    let nothing = ask(&mut engine, "git.stash", json!({"workspace": workspace}));
    assert_eq!(
        nothing["stashed"], false,
        "there was nothing left to put away"
    );
    let stashes = ask(&mut engine, "git.stashes", json!({"workspace": workspace}));
    assert_eq!(stashes["stashes"].as_array().map(Vec::len), Some(1));
    assert_eq!(stashes["stashes"][0]["name"], "stash@{0}");
    assert!(
        stashes["stashes"][0]["message"]
            .as_str()
            .unwrap()
            .ends_with("half an idea")
    );
    assert_eq!(
        stashes["stashes"][0]["files"],
        json!(["f.txt"]),
        "what it holds"
    );

    ask(
        &mut engine,
        "git.stash_apply",
        json!({"workspace": workspace, "index": 0}),
    );
    assert_eq!(fixture.read("f.txt").lines().nth(1), Some("line two"));
    assert_eq!(
        fixture.git(&["stash", "list"]).lines().count(),
        1,
        "applied, and kept"
    );

    let args = json!({"workspace": workspace, "index": 0});
    let (message, detail) = question(&mut engine, "git.stash_drop", args.clone());
    assert!(
        message.starts_with("Drop stash@{0}") && message.contains("half an idea"),
        "{message}"
    );
    assert!(detail.contains("cannot be undone"), "{detail}");
    assert_eq!(
        fixture.git(&["stash", "list"]).lines().count(),
        1,
        "asked, it is still there"
    );
    ask(&mut engine, "git.stash_drop", confirmed(args));
    assert_eq!(fixture.git(&["stash", "list"]), "");

    // Popped: back, and let go.
    fixture.git(&["checkout", "-q", "--", "f.txt"]);
    fixture.write("other.txt", "other, changed\n");
    ask(
        &mut engine,
        "git.stash",
        json!({"workspace": workspace, "untracked": true}),
    );
    ask(
        &mut engine,
        "git.stash_pop",
        json!({"workspace": workspace, "index": 0}),
    );
    assert_eq!(fixture.read("other.txt"), "other, changed\n");
    assert_eq!(fixture.git(&["stash", "list"]), "");
}

#[test]
fn deleting_a_branch_asks_only_if_commits_would_be_lost_and_says_how_many() {
    let fixture = Fixture::new();
    fixture.git(&["branch", "merged"]);
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("other.txt", "one more\n");
    fixture.commit("one");
    fixture.write("other.txt", "two more\n");
    fixture.commit("two");
    fixture.git(&["switch", "-q", "main"]);
    let (mut engine, workspace) = fixture.engine();
    // Nothing would be lost: it is done.
    let done = ask(
        &mut engine,
        "git.branch_delete",
        json!({"workspace": workspace, "name": "merged"}),
    );
    assert!(done["confirm"].is_null(), "{done}");
    assert!(!fixture.git(&["branch", "--list"]).contains("merged"));
    // Two commits would be.
    let args = json!({"workspace": workspace, "name": "side"});
    let (message, detail) = question(&mut engine, "git.branch_delete", args.clone());
    assert_eq!(message, "Delete the branch side?");
    assert!(detail.contains("2 commits"), "{detail}");
    assert!(
        fixture.git(&["branch", "--list"]).contains("side"),
        "asked, it is still there"
    );
    ask(&mut engine, "git.branch_delete", confirmed(args));
    assert!(!fixture.git(&["branch", "--list"]).contains("side"));
}

#[test]
fn removing_a_worktree_asks_only_if_work_in_it_would_be_lost() {
    let fixture = Fixture::new();
    let (clean, dirty) = (fixture.top.join("clean"), fixture.top.join("dirty"));
    fixture.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "clean",
        clean.to_str().unwrap(),
    ]);
    fixture.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "dirty",
        dirty.to_str().unwrap(),
    ]);
    fs::write(dirty.join("f.txt"), "not committed\n").unwrap();
    fs::write(dirty.join("new.txt"), "not known to git\n").unwrap();
    let (mut engine, workspace) = fixture.engine();
    let done = ask(
        &mut engine,
        "git.worktree_remove",
        json!({"workspace": workspace, "path": clean}),
    );
    assert!(done["confirm"].is_null(), "{done}");
    assert!(!clean.exists());
    let args = json!({"workspace": workspace, "path": dirty});
    let (message, detail) = question(&mut engine, "git.worktree_remove", args.clone());
    assert!(
        message.starts_with("Remove the worktree at ") && message.contains("dirty"),
        "{message}"
    );
    assert!(detail.contains("2 files"), "{detail}");
    assert!(
        dirty.join("new.txt").exists(),
        "asked, it is all still there"
    );
    ask(&mut engine, "git.worktree_remove", confirmed(args));
    assert!(!dirty.exists());
}

#[test]
fn removing_a_locked_worktree_asks_first_and_says_why_it_was_locked() {
    let fixture = Fixture::new();
    let side = fixture.top.join("side");
    fixture.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "side",
        side.to_str().unwrap(),
    ]);
    fixture.git(&[
        "worktree",
        "lock",
        "--reason",
        "on a stick",
        side.to_str().unwrap(),
    ]);
    let (mut engine, workspace) = fixture.engine();
    let args = json!({"workspace": workspace, "path": side});
    let (message, detail) = question(&mut engine, "git.worktree_remove", args.clone());
    assert!(
        message.starts_with("Remove the worktree at ") && message.contains("side"),
        "{message}"
    );
    assert!(
        detail.contains("locked") && detail.contains("on a stick"),
        "{detail}"
    );
    assert!(side.exists(), "asked, it is still there");
    ask(&mut engine, "git.worktree_remove", confirmed(args));
    assert!(!side.exists());
}

#[test]
fn stashing_some_files_puts_away_only_those() {
    let fixture = Fixture::new();
    fixture.write("g.txt", "one\n");
    fixture.git(&["add", "g.txt"]);
    fixture.git(&["commit", "-q", "-m", "g"]);
    changed_in_two_places(&fixture);
    fixture.write("g.txt", "one, changed\n");
    let (mut engine, workspace) = fixture.engine();
    let put_away = ask(
        &mut engine,
        "git.stash",
        json!({"workspace": workspace, "paths": ["g.txt"]}),
    );
    assert_eq!(put_away["stashed"], true);
    assert_eq!(fixture.read("g.txt"), "one\n");
    assert_ne!(fixture.read("f.txt"), twenty(), "the other file is left");
    let stashes = ask(&mut engine, "git.stashes", json!({"workspace": workspace}));
    assert_eq!(stashes["stashes"][0]["files"], json!(["g.txt"]));
}

/// A repository that follows a remote beside it, whose last commit
/// has been pushed, then replaced here.
fn rewritten_after_pushing(fixture: &Fixture) -> PathBuf {
    let origin = fixture.top.join("origin.git");
    fixture.git(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        origin.to_str().unwrap(),
    ]);
    fixture.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    fixture.write("other.txt", "second\n");
    fixture.commit("second");
    fixture.git(&["push", "-q", "-u", "origin", "main"]);
    fixture.write("other.txt", "second, said better\n");
    fixture.git(&["add", "-A"]);
    fixture.git(&["commit", "-q", "--amend", "-m", "second, said better"]);
    origin
}

#[test]
fn a_push_that_overwrites_asks_first_and_one_that_does_not_is_made() {
    let fixture = Fixture::new();
    let origin = rewritten_after_pushing(&fixture);
    let there = |fixture: &Fixture| {
        fixture
            .git_in(&origin, &["rev-parse", "main"])
            .trim()
            .to_string()
    };
    let was = there(&fixture);
    let (mut engine, workspace) = fixture.engine();
    // An ordinary push cannot overwrite: git refuses.
    let (refused, _) = asked(&mut engine, "git.push", json!({"workspace": workspace}));
    assert_eq!(refused.unwrap_err()["code"], "git_failed");
    assert_eq!(there(&fixture), was);
    // One told to overwrite asks first.
    let args = json!({"workspace": workspace, "force": true});
    let (message, detail) = question(&mut engine, "git.push", args.clone());
    assert_eq!(message, "Overwrite origin/main with what is here?");
    assert!(detail.contains("1 commit"), "{detail}");
    assert_eq!(there(&fixture), was, "asked, nothing was pushed");
    ask(&mut engine, "git.push", confirmed(args));
    assert_eq!(there(&fixture), fixture.head());
    // A push that only adds needs no asking.
    fixture.write("other.txt", "third\n");
    fixture.commit("third");
    let done = ask(&mut engine, "git.push", json!({"workspace": workspace}));
    assert!(done["confirm"].is_null(), "{done}");
    assert_eq!(there(&fixture), fixture.head());
}

#[test]
fn settling_a_conflict_by_taking_one_side_asks_first() {
    let fixture = Fixture::new();
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("other.txt", "theirs\n");
    fixture.commit("theirs");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write("other.txt", "ours\n");
    fixture.commit("ours");
    assert!(
        fixture
            .try_git_in(&fixture.root(), &["merge", "-q", "side"])
            .is_err()
    );
    let (mut engine, workspace) = fixture.engine();
    let status = ask(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_eq!(status["entries"][0]["conflicted"], true);
    let args = json!({"workspace": workspace, "path": "other.txt", "side": "theirs"});
    let (message, detail) = question(&mut engine, "git.resolve", args.clone());
    assert_eq!(message, "Take their side of other.txt whole?");
    assert!(detail.contains("cannot be undone"), "{detail}");
    assert_eq!(
        fixture.short(),
        vec!["UU other.txt"],
        "asked, nothing is settled"
    );
    ask(&mut engine, "git.resolve", confirmed(args));
    assert_eq!(fixture.read("other.txt"), "theirs\n");
    assert_eq!(fixture.short(), vec!["M  other.txt"]);
}

/// A merge that stops on `a.txt` with two conflicts, at its line 2 and
/// its line 19.
fn merge_that_stops_twice(fixture: &Fixture) {
    fixture.write("a.txt", &twenty());
    fixture.commit("twenty");
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write(
        "a.txt",
        &with_line(&with_line(&twenty(), 2, "theirs 2"), 19, "theirs 19"),
    );
    fixture.commit("theirs");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write(
        "a.txt",
        &with_line(&with_line(&twenty(), 2, "ours 2"), 19, "ours 19"),
    );
    fixture.commit("ours");
    assert!(
        fixture
            .try_git_in(&fixture.root(), &["merge", "-q", "side"])
            .is_err()
    );
}

#[test]
fn the_conflicts_in_a_file_are_listed_with_both_sides_lines() {
    let fixture = Fixture::new();
    merge_that_stops_twice(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let found = ask(
        &mut engine,
        "git.conflicts",
        json!({"workspace": workspace, "path": "a.txt"}),
    );
    let regions = found["regions"].as_array().expect("regions");
    assert_eq!(regions.len(), 2);
    assert_eq!(regions[0]["start_line"], 1);
    assert_eq!(regions[0]["end_line"], 5);
    assert_eq!(regions[0]["ours"], json!(["ours 2\n"]));
    assert_eq!(regions[0]["theirs"], json!(["theirs 2\n"]));
    assert_eq!(regions[0]["ours_label"], "HEAD");
    assert_eq!(regions[0]["theirs_label"], "side");
    assert_eq!(regions[0]["base"], Value::Null);
    assert_eq!(regions[1]["ours"], json!(["ours 19\n"]));
}

#[test]
fn settling_one_conflict_by_taking_one_side_asks_first() {
    let fixture = Fixture::new();
    merge_that_stops_twice(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let was = fixture.read("a.txt");
    let key = block_key(&mut engine, workspace, 1);
    let args =
        json!({"workspace": workspace, "path": "a.txt", "region": 1, "key": key, "take": "theirs"});
    let (message, detail) = question(&mut engine, "git.resolve_region", args.clone());
    assert_eq!(message, "Take their side of conflict 2 in a.txt?");
    assert!(detail.contains("cannot be undone"), "{detail}");
    assert!(detail.contains("ours 19"), "says which lines go: {detail}");
    assert_eq!(fixture.read("a.txt"), was, "asked, nothing changed");

    ask(&mut engine, "git.resolve_region", confirmed(args));
    let now = fixture.read("a.txt");
    assert!(
        now.contains("theirs 19\nline 20\n") && !now.contains("ours 19"),
        "{now}"
    );
    assert!(
        now.contains("<<<<<<< HEAD\nours 2\n"),
        "the other is left: {now}"
    );
    assert_eq!(fixture.short(), vec!["UU a.txt"], "a conflict is left");

    // Both sides lose no line of either, and are not asked about. The
    // last one settled stages the file.
    let key = block_key(&mut engine, workspace, 0);
    let both = ask(
        &mut engine,
        "git.resolve_region",
        json!({"workspace": workspace, "path": "a.txt", "region": 0, "key": key, "take": "both"}),
    );
    assert!(both["confirm"].is_null(), "{both}");
    assert_eq!(
        fixture.read("a.txt"),
        with_line(
            &with_line(&twenty(), 19, "theirs 19"),
            2,
            "ours 2\ntheirs 2"
        )
    );
    assert_eq!(fixture.short(), vec!["M  a.txt"]);

    // There is no conflict left to number.
    let (refused, _) = asked(
        &mut engine,
        "git.resolve_region",
        json!({"workspace": workspace, "path": "a.txt", "region": 0, "key": key, "take": "ours", "confirmed": true}),
    );
    assert!(refused.is_err(), "{refused:?}");
}

/// The key `git.conflicts` gives block `region` of `a.txt` now.
fn block_key(engine: &mut Engine, workspace: u64, region: usize) -> String {
    let found = ask(
        engine,
        "git.conflicts",
        json!({"workspace": workspace, "path": "a.txt"}),
    );
    found["regions"][region]["key"]
        .as_str()
        .expect("a key")
        .to_string()
}

#[test]
fn a_block_whose_key_no_longer_matches_is_refused_and_not_asked_about() {
    let fixture = Fixture::new();
    merge_that_stops_twice(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let first = block_key(&mut engine, workspace, 0);

    // The first block is settled by hand after it was read: block 0 is
    // now what was block 1.
    let text = fixture.read("a.txt");
    let start = text.find("<<<<<<<").unwrap();
    let end = text.find(">>>>>>> side\n").unwrap() + ">>>>>>> side\n".len();
    let edited = format!("{}ours 2\n{}", &text[..start], &text[end..]);
    fixture.write("a.txt", &edited);

    for confirmed in [false, true] {
        let (said, _) = asked(
            &mut engine,
            "git.resolve_region",
            json!({"workspace": workspace, "path": "a.txt", "region": 0, "key": first,
                   "take": "theirs", "confirmed": confirmed}),
        );
        let error = said.expect_err("refused, not asked about");
        assert!(
            error["message"].as_str().unwrap_or("").contains("changed"),
            "{error}"
        );
    }
    assert_eq!(fixture.read("a.txt"), edited, "nothing was settled");
}

// Branches, history, worktrees, remotes.

#[test]
fn branches_are_listed_made_switched_to_and_renamed() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    ask(
        &mut engine,
        "git.branch_create",
        json!({"workspace": workspace, "name": "topic"}),
    );
    ask(
        &mut engine,
        "git.branch_create",
        json!({"workspace": workspace, "name": "now", "switch": true}),
    );
    let listed = ask(&mut engine, "git.branches", json!({"workspace": workspace}));
    let names: Vec<(&str, bool)> = listed["branches"]
        .as_array()
        .expect("branches")
        .iter()
        .map(|branch| {
            (
                branch["name"].as_str().unwrap(),
                branch["current"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        vec![("main", false), ("now", true), ("topic", false)]
    );
    ask(
        &mut engine,
        "git.switch",
        json!({"workspace": workspace, "name": "topic"}),
    );
    assert_eq!(fixture.git(&["branch", "--show-current"]).trim(), "topic");
    ask(
        &mut engine,
        "git.branch_rename",
        json!({"workspace": workspace, "from": "now", "to": "later"}),
    );
    let branches = fixture.git(&["branch", "--list"]);
    assert!(
        branches.contains("later") && !branches.contains("now"),
        "{branches}"
    );
    // From a commit that is named.
    fixture.write("other.txt", "second\n");
    let second = fixture.commit("second");
    ask(
        &mut engine,
        "git.branch_create",
        json!({"workspace": workspace, "name": "old", "base": "HEAD~1"}),
    );
    assert_ne!(fixture.git(&["rev-parse", "old"]).trim(), second);
}

#[test]
fn a_log_read_a_page_at_a_time_is_drawn_as_it_is_read_at_once() {
    let fixture = Fixture::new();
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("side.txt", "side\n");
    fixture.commit("on the side");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write("other.txt", "main\n");
    fixture.commit("on main");
    fixture.git(&["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
    let (mut engine, workspace) = fixture.engine();
    let whole = ask(
        &mut engine,
        "git.log",
        json!({"workspace": workspace, "count": 50}),
    );
    assert_eq!(
        whole["waiting"],
        json!([]),
        "nothing is waited for at the end"
    );
    let first = ask(
        &mut engine,
        "git.log",
        json!({"workspace": workspace, "count": 2}),
    );
    assert_eq!(first["waiting"].as_array().map(Vec::len), Some(2));
    let second = ask(
        &mut engine,
        "git.log",
        json!({"workspace": workspace, "count": 2, "skip": 2, "waiting": first["waiting"]}),
    );
    let rows = |log: &Value| log["graph"].as_array().expect("graph").clone();
    let paged: Vec<Value> = rows(&first).into_iter().chain(rows(&second)).collect();
    assert_eq!(paged, rows(&whole));
    assert_eq!(second["waiting"], json!([]));
}

#[test]
fn tags_are_listed_and_made_and_deleting_one_asks_first_saying_which_commit() {
    let fixture = Fixture::new();
    let first = fixture.head();
    fixture.write("other.txt", "second\n");
    let second = fixture.commit("second");
    let (mut engine, workspace) = fixture.engine();
    ask(
        &mut engine,
        "git.tag_create",
        json!({"workspace": workspace, "name": "light", "target": "HEAD~1"}),
    );
    ask(
        &mut engine,
        "git.tag_create",
        json!({"workspace": workspace, "name": "v1.0", "message": "The first release"}),
    );
    assert_eq!(fixture.git(&["cat-file", "-t", "v1.0"]).trim(), "tag");
    let listed = ask(&mut engine, "git.tags", json!({"workspace": workspace}));
    let tags = listed["tags"].as_array().expect("tags");
    assert_eq!(tags.len(), 2, "{listed}");
    assert_eq!(tags[0]["name"], "light");
    assert_eq!(tags[0]["commit"], json!(first));
    assert_eq!(tags[0]["annotated"], false);
    assert_eq!(tags[0]["message"], Value::Null);
    assert_eq!(tags[1]["name"], "v1.0");
    assert_eq!(tags[1]["commit"], json!(second));
    assert_eq!(tags[1]["annotated"], true);
    assert_eq!(tags[1]["message"], "The first release");
    assert!(tags[1]["time"].as_i64().unwrap() > 0);

    // Deleting one asks first, and says which commit it is on.
    let args = json!({"workspace": workspace, "name": "v1.0"});
    let (message, detail) = question(&mut engine, "git.tag_delete", args.clone());
    assert_eq!(message, "Delete the tag v1.0?");
    assert!(detail.contains(&second[..7]), "{detail}");
    assert!(
        fixture.git(&["tag", "--list"]).contains("v1.0"),
        "asked, it is still there"
    );
    let done = ask(&mut engine, "git.tag_delete", confirmed(args));
    assert!(done["confirm"].is_null(), "{done}");
    assert_eq!(fixture.git(&["tag", "--list"]), "light\n");
    assert_eq!(fixture.head(), second, "the commit is where it was");
    // One that is not there is refused, not asked about.
    let (refused, _) = asked(
        &mut engine,
        "git.tag_delete",
        json!({"workspace": workspace, "name": "never-made"}),
    );
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn a_tag_is_pushed_to_the_remote() {
    let fixture = Fixture::new();
    let origin = fixture.top.join("origin.git");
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
    fixture.git(&["tag", "-a", "-m", "One", "v1.0"]);
    let (mut engine, workspace) = fixture.engine();
    let done = ask(
        &mut engine,
        "git.tag_push",
        json!({"workspace": workspace, "name": "v1.0"}),
    );
    assert!(done["confirm"].is_null(), "{done}");
    assert_eq!(
        fixture.git_in(&origin, &["rev-parse", "v1.0"]).trim(),
        fixture.git(&["rev-parse", "v1.0"]).trim()
    );
}

#[test]
fn the_log_comes_with_the_shape_of_its_graph() {
    let fixture = Fixture::new();
    let first = fixture.head();
    fixture.git(&["switch", "-q", "-c", "side"]);
    fixture.write("side.txt", "side\n");
    fixture.commit("on the side");
    fixture.git(&["switch", "-q", "main"]);
    fixture.write("other.txt", "main\n");
    fixture.commit("on main");
    fixture.git(&["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
    let (mut engine, workspace) = fixture.engine();
    let log = ask(
        &mut engine,
        "git.log",
        json!({"workspace": workspace, "count": 50}),
    );
    let commits = log["commits"].as_array().expect("commits");
    let rows = log["graph"].as_array().expect("graph");
    assert_eq!(commits.len(), 4);
    assert_eq!(rows.len(), 4, "a row to a commit");
    assert_eq!(commits[0]["subject"], "merge side");
    assert_eq!(commits[0]["parents"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        rows[0],
        json!({"column": 0, "joins": [], "through": [], "forks": [0, 1]})
    );
    assert_eq!(commits[3]["id"], json!(first));
    assert_eq!(
        rows[3]["joins"],
        json!([0, 1]),
        "both lines come down into the first commit"
    );
    // Some of it, and of one file.
    let some = ask(
        &mut engine,
        "git.log",
        json!({"workspace": workspace, "count": 1, "skip": 3}),
    );
    assert_eq!(some["commits"][0]["id"], json!(first));
    let of_file = ask(
        &mut engine,
        "git.log",
        json!({"workspace": workspace, "count": 50, "path": "side.txt"}),
    );
    assert_eq!(of_file["commits"].as_array().map(Vec::len), Some(1));
    assert_eq!(of_file["commits"][0]["subject"], "on the side");
}

#[test]
fn blame_can_be_of_what_is_in_an_editor_and_not_yet_saved() {
    let fixture = Fixture::new();
    let first = fixture.head();
    let (mut engine, workspace) = fixture.engine();
    let saved = ask(
        &mut engine,
        "git.blame",
        json!({"workspace": workspace, "path": "other.txt"}),
    );
    assert_eq!(
        saved["lines"],
        json!([{
            "line": 0, "commit": first, "committed": true, "author": "Ada",
            "time": saved["lines"][0]["time"], "summary": "first",
        }])
    );
    // Open, with a line typed and not saved.
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path": fixture.root().join("other.txt")}),
    );
    let doc = opened["id"].as_u64().expect("a document");
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "typed just now\n"}),
    );
    let unsaved = ask(
        &mut engine,
        "git.blame",
        json!({"workspace": workspace, "path": "other.txt", "doc": doc}),
    );
    let committed: Vec<bool> = unsaved["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| line["committed"].as_bool().unwrap())
        .collect();
    assert_eq!(committed, vec![false, true]);
    assert_eq!(
        fixture.read("other.txt"),
        "other\n",
        "nothing was saved to ask"
    );
}

#[test]
fn where_the_checkout_has_been_is_listed() {
    let fixture = Fixture::new();
    fixture.git(&["switch", "-q", "-c", "side"]);
    let (mut engine, workspace) = fixture.engine();
    let reflog = ask(
        &mut engine,
        "git.reflog",
        json!({"workspace": workspace, "count": 10}),
    );
    let entries = reflog["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["name"], "HEAD@{0}");
    assert!(
        entries[0]["what"]
            .as_str()
            .unwrap()
            .contains("moving from main to side")
    );
}

#[test]
fn worktrees_are_listed_made_locked_unlocked_and_pruned() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    let side = fixture.top.join("side");
    ask(
        &mut engine,
        "git.worktree_add",
        json!({"workspace": workspace, "path": side, "branch": "side"}),
    );
    assert_eq!(
        fixture.git_in(&side, &["branch", "--show-current"]).trim(),
        "side"
    );
    // Of a branch there already is, and of a commit by itself.
    fixture.git(&["branch", "waiting"]);
    let waiting = fixture.top.join("waiting");
    ask(
        &mut engine,
        "git.worktree_add",
        json!({"workspace": workspace, "path": waiting, "existing": "waiting"}),
    );
    assert_eq!(
        fixture
            .git_in(&waiting, &["branch", "--show-current"])
            .trim(),
        "waiting"
    );
    let look = fixture.top.join("look");
    ask(
        &mut engine,
        "git.worktree_add",
        json!({"workspace": workspace, "path": look, "detached": "HEAD"}),
    );
    assert_eq!(
        fixture.git_in(&look, &["branch", "--show-current"]).trim(),
        ""
    );

    ask(
        &mut engine,
        "git.worktree_lock",
        json!({"workspace": workspace, "path": side, "reason": "in use"}),
    );
    fs::write(side.join("new.txt"), "new\n").unwrap();
    let listed = ask(
        &mut engine,
        "git.worktrees",
        json!({"workspace": workspace}),
    );
    let worktrees = listed["worktrees"].as_array().expect("worktrees");
    assert_eq!(worktrees.len(), 4);
    let of = |folder: &Path| {
        worktrees
            .iter()
            .find(|worktree| worktree["path"] == json!(folder))
            .unwrap_or_else(|| panic!("no worktree at {folder:?}: {worktrees:?}"))
    };
    assert_eq!(of(&fixture.root())["current"], true);
    assert_eq!(of(&side)["branch"], "side");
    assert_eq!(of(&side)["locked"], "in use");
    assert_eq!(of(&side)["changes"], 1);
    assert_eq!(of(&side)["subject"], "first");
    assert_eq!(of(&look)["detached"], true);

    ask(
        &mut engine,
        "git.worktree_unlock",
        json!({"workspace": workspace, "path": side}),
    );
    assert!(
        !fixture
            .git(&["worktree", "list", "--porcelain"])
            .contains("locked")
    );
    fs::remove_dir_all(&look).unwrap();
    ask(
        &mut engine,
        "git.worktree_prune",
        json!({"workspace": workspace}),
    );
    assert!(
        !fixture
            .git(&["worktree", "list", "--porcelain"])
            .contains("/look")
    );
}

#[test]
fn fetching_pulling_and_pushing_reach_the_remote() {
    let fixture = Fixture::new();
    let origin = fixture.top.join("origin.git");
    fixture.git(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        origin.to_str().unwrap(),
    ]);
    fixture.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    let (mut engine, workspace) = fixture.engine();
    // Nothing is followed yet: pushed to a branch of its name, which
    // it then follows.
    ask(
        &mut engine,
        "git.push",
        json!({"workspace": workspace, "set_upstream": true}),
    );
    assert_eq!(
        fixture.git_in(&origin, &["rev-parse", "main"]).trim(),
        fixture.head()
    );
    let status = ask(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_eq!(status["head"]["upstream"], "origin/main");
    // Someone else pushes.
    let other = fixture.top.join("other");
    fixture.git_in(
        &fixture.top,
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    fs::write(other.join("theirs.txt"), "theirs\n").unwrap();
    fixture.git_in(&other, &["add", "-A"]);
    fixture.git_in(&other, &["commit", "-q", "-m", "theirs"]);
    fixture.git_in(&other, &["push", "-q"]);

    ask(&mut engine, "git.fetch", json!({"workspace": workspace}));
    let status = ask(&mut engine, "git.status", json!({"workspace": workspace}));
    assert_eq!(status["head"]["behind"], 1);
    assert!(!fixture.root().join("theirs.txt").exists());
    ask(&mut engine, "git.pull", json!({"workspace": workspace}));
    assert_eq!(fixture.read("theirs.txt"), "theirs\n");
}

#[test]
fn a_command_that_is_missing_what_it_needs_is_refused_at_once() {
    let fixture = Fixture::new();
    let (mut engine, workspace) = fixture.engine();
    for (name, args) in [
        ("git.stage", json!({"workspace": workspace})),
        ("git.commit", json!({"workspace": workspace})),
        ("git.switch", json!({"workspace": workspace})),
        (
            "git.resolve",
            json!({"workspace": workspace, "path": "other.txt", "side": "both"}),
        ),
        (
            "git.resolve_region",
            json!({"workspace": workspace, "path": "other.txt", "region": 0, "key": "k", "take": "mine"}),
        ),
        (
            "git.resolve_region",
            json!({"workspace": workspace, "path": "other.txt", "region": 0, "take": "ours"}),
        ),
        (
            "git.resolve_region",
            json!({"workspace": workspace, "path": "other.txt"}),
        ),
        ("git.conflicts", json!({"workspace": workspace})),
        (
            "git.worktree_add",
            json!({"workspace": workspace, "path": "/tmp/x"}),
        ),
        ("git.tag_create", json!({"workspace": workspace})),
        ("git.tag_delete", json!({"workspace": workspace})),
        ("git.tag_push", json!({"workspace": workspace})),
    ] {
        let refused = engine.run(name, args).expect_err(name);
        assert_eq!(refused.code, "bad_arguments", "{name}: {refused:?}");
    }
}

#[test]
fn a_changed_line_comes_with_what_changed_inside_it() {
    let fixture = Fixture::new();
    fixture.write("f.txt", "let x = 1;\n");
    fixture.commit("first");
    fixture.write("f.txt", "let x = 2;\n");
    let (mut engine, workspace) = fixture.engine();
    let diff = ask(
        &mut engine,
        "git.diff",
        json!({"workspace": workspace, "path": "f.txt"}),
    );
    let lines = &diff["hunks"][0]["lines"];
    assert_eq!(lines[0]["kind"], "removed");
    assert_eq!(lines[0]["within"], json!([[8, 9]]), "in bytes of its text");
    assert_eq!(lines[1]["within"], json!([[8, 9]]));
}

#[test]
fn a_commit_is_shown_whole_and_what_it_did_to_a_file_is_a_diff() {
    let fixture = Fixture::new();
    fixture.write("f.txt", "let x = 1;\n");
    fixture.commit("first");
    fixture.write("f.txt", "let x = 2;\n");
    fixture.write("n.txt", "new\n");
    fixture.git(&["add", "-A"]);
    fixture.git(&["commit", "-q", "-m", "Two things\n\nWhy, at length."]);
    let id = fixture.head();
    let (mut engine, workspace) = fixture.engine();
    let shown = ask(
        &mut engine,
        "git.show",
        json!({"workspace": workspace, "commit": id}),
    );
    assert_eq!(shown["commit"]["id"], json!(id));
    assert_eq!(shown["message"], "Two things\n\nWhy, at length.");
    assert_eq!(
        shown["files"],
        json!([
            {"path": "f.txt", "from": null, "change": "modified"},
            {"path": "n.txt", "from": null, "change": "added"},
        ])
    );
    let diff = ask(
        &mut engine,
        "git.diff",
        json!({"workspace": workspace, "path": "f.txt", "commit": id}),
    );
    assert_eq!(diff["hunks"][0]["lines"][1]["text"], "let x = 2;");
    assert_eq!(diff["hunks"][0]["lines"][1]["within"], json!([[8, 9]]));
    // Nothing is changed by looking.
    assert!(fixture.git(&["status", "--porcelain"]).is_empty());
}

// Calling off, and hearing how far it has got.

/// A git that, asked to fetch, does `fetching` (a shell script's
/// lines) in place of fetching. Anything else it is asked, the real
/// git does.
#[cfg(unix)]
fn git_that_fetches_by(fixture: &Fixture, name: &str, fetching: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let real = String::from_utf8(
        std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let wrapper = fixture.top.join(name);
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\ncase \" $* \" in\n*' fetch '*)\n{fetching}\n;;\n*) exec '{}' \"$@\" ;;\nesac\n",
            real.trim()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    wrapper
}

/// The progress events among `events` for `request`.
fn progress_of(events: &[Value], request: u64) -> Vec<Value> {
    events
        .iter()
        .filter(|event| event["type"] == "progress" && event["request"] == request)
        .cloned()
        .collect()
}

#[cfg(unix)]
#[test]
fn a_fetch_says_how_far_it_has_got_a_little_at_a_time_and_then_answers() {
    let fixture = Fixture::new();
    let program = git_that_fetches_by(
        &fixture,
        "chatty-git",
        "i=1; while [ $i -le 3 ]; do printf 'remote: Counting objects: %d%% (%d/3)\\r' $((i * 100 / 3)) $i >&2; i=$((i + 1)); done\n\
         printf '\\n' >&2\n\
         i=1; while [ $i -le 400 ]; do printf 'Receiving objects: %d%% (%d/400)\\r' $((i / 4)) $i >&2; i=$((i + 1)); done\n\
         exit 0",
    );
    let (mut engine, workspace) = fixture.engine();
    run(&mut engine, "git.configure", json!({"program": program}));
    let request = run(&mut engine, "git.fetch", json!({"workspace": workspace}))["request"]
        .as_u64()
        .unwrap();
    let mut events = Vec::new();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !events
        .iter()
        .any(|event: &Value| event["type"] == "answer" && event["request"] == request)
    {
        assert!(
            std::time::Instant::now() < until,
            "never answered: {events:?}"
        );
        let polled = run(&mut engine, "git.poll", json!({}));
        events.extend(polled["events"].as_array().unwrap().iter().cloned());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let answer = events
        .iter()
        .position(|event| event["type"] == "answer" && event["request"] == request)
        .unwrap();
    assert_eq!(events[answer]["result"], json!({}));
    let progress = progress_of(&events, request);
    assert!(
        progress_of(&events[answer..], request).is_empty(),
        "how far it got comes before the answer: {events:?}"
    );
    assert!(
        progress.len() < 40,
        "not a line at a time: {} events",
        progress.len()
    );
    assert_eq!(
        progress[0],
        json!({"type": "progress", "request": request, "workspace": workspace,
               "phase": "Counting objects", "done": 1, "total": 3, "percent": 33})
    );
    assert!(
        progress.contains(&json!({"type": "progress", "request": request,
            "workspace": workspace, "phase": "Counting objects", "done": 3, "total": 3,
            "percent": 100})),
        "each phase's last word is heard: {progress:?}"
    );
    assert_eq!(
        progress.last().unwrap(),
        &json!({"type": "progress", "request": request, "workspace": workspace,
                "phase": "Receiving objects", "done": 400, "total": 400, "percent": 100})
    );
}

#[cfg(unix)]
#[test]
fn a_fetch_that_is_called_off_stops_and_its_answer_says_so() {
    let fixture = Fixture::new();
    let program = git_that_fetches_by(
        &fixture,
        "slow-git",
        "printf 'Receiving objects:  45%% (9/20)\\r' >&2\nexec sleep 30",
    );
    let (mut engine, workspace) = fixture.engine();
    run(&mut engine, "git.configure", json!({"program": program}));
    let first = run(&mut engine, "git.fetch", json!({"workspace": workspace}))["request"]
        .as_u64()
        .unwrap();
    // Asked after it, on the same line of work: it waits its turn.
    let second = run(&mut engine, "git.fetch", json!({"workspace": workspace}))["request"]
        .as_u64()
        .unwrap();

    let mut events = Vec::new();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while progress_of(&events, first).is_empty() {
        assert!(
            std::time::Instant::now() < until,
            "nothing heard: {events:?}"
        );
        let polled = run(&mut engine, "git.poll", json!({}));
        events.extend(polled["events"].as_array().unwrap().iter().cloned());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        progress_of(&events, first),
        vec![
            json!({"type": "progress", "request": first, "workspace": workspace,
                    "phase": "Receiving objects", "done": 9, "total": 20, "percent": 45})
        ]
    );

    // Called off before its turn, the second never starts.
    assert_eq!(
        run(&mut engine, "git.cancel", json!({"request": second})),
        json!({"cancelled": true})
    );
    let asked = std::time::Instant::now();
    assert_eq!(
        run(&mut engine, "git.cancel", json!({"request": first})),
        json!({"cancelled": true})
    );
    // Both answers may come with one handing over.
    let answered = |events: &[Value], request: u64| {
        events
            .iter()
            .any(|event| event["type"] == "answer" && event["request"] == request)
    };
    while asked.elapsed() < std::time::Duration::from_secs(10)
        && !(answered(&events, first) && answered(&events, second))
    {
        let waited = run(&mut engine, "git.wait", json!({"timeout_ms": 100}));
        events.extend(waited["events"].as_array().unwrap().iter().cloned());
    }
    assert!(
        asked.elapsed() < std::time::Duration::from_secs(5),
        "stopped at once: {:?} {events:?}",
        asked.elapsed()
    );
    for request in [first, second] {
        let answer = events
            .iter()
            .find(|event| event["type"] == "answer" && event["request"] == request)
            .unwrap_or_else(|| panic!("{request} was not answered: {events:?}"));
        assert_eq!(
            answer["error"],
            json!({"code": "cancelled", "message": "called off"})
        );
    }

    // What is over, or never was, cannot be called off.
    for request in [first, second, 999] {
        assert_eq!(
            run(&mut engine, "git.cancel", json!({"request": request})),
            json!({"cancelled": false})
        );
    }
    let refused = engine.run("git.cancel", json!({})).expect_err("no request");
    assert_eq!(refused.code, "bad_arguments");
}

#[test]
fn a_real_fetch_called_off_leaves_a_fetch_after_it_to_be_done() {
    let fixture = Fixture::new();
    let origin = fixture.top.join("origin.git");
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
    let (mut engine, workspace) = fixture.engine();
    let request = run(&mut engine, "git.fetch", json!({"workspace": workspace}))["request"]
        .as_u64()
        .unwrap();
    // It may be over before it is called off; either way, what comes
    // after it is done.
    run(&mut engine, "git.cancel", json!({"request": request}));
    let waited = run(
        &mut engine,
        "git.wait",
        json!({"request": request, "timeout_ms": 10_000}),
    );
    let answered = waited["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|event| event["type"] == "answer" && event["request"] == request);
    assert!(answered, "{waited}");
    ask(&mut engine, "git.fetch", json!({"workspace": workspace}));
}

#[test]
fn a_tag_is_checked_out_with_no_branch_only_when_that_is_asked_for() {
    let fixture = Fixture::new();
    let tagged = fixture.head();
    fixture.git(&["tag", "v1.0"]);
    fixture.write("other.txt", "later\n");
    fixture.commit("later");
    let (mut engine, workspace) = fixture.engine();
    // A switch is to a branch: git refuses a tag, in its own words.
    let (refused, _) = asked(
        &mut engine,
        "git.switch",
        json!({"workspace": workspace, "name": "v1.0"}),
    );
    assert_eq!(refused.unwrap_err()["code"], "git_failed");
    assert_ne!(fixture.head(), tagged);
    ask(
        &mut engine,
        "git.switch",
        json!({"workspace": workspace, "name": "v1.0", "detach": true}),
    );
    assert_eq!(fixture.head(), tagged);
    assert_eq!(fixture.git(&["branch", "--show-current"]).trim(), "");
    assert_eq!(fixture.read("other.txt"), "other\n");
    // What would lose changes is refused, as a switch is.
    fixture.write("other.txt", "not committed\n");
    let (refused, _) = asked(
        &mut engine,
        "git.switch",
        json!({"workspace": workspace, "name": "main", "detach": true}),
    );
    assert_eq!(refused.unwrap_err()["code"], "git_failed");
    assert_eq!(fixture.head(), tagged);
}

#[test]
fn workspace_integrity_stale_review_cannot_discard_or_stage() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    let (mut engine, workspace) = fixture.engine();
    let diff = ask(
        &mut engine,
        "git.diff",
        json!({"workspace":workspace,"path":"f.txt","staged":false}),
    );
    let review = diff["review"].as_str().expect("diff has review identity");
    fixture.write("f.txt", "unreviewed\n");
    for command in ["git.stage_hunk", "git.discard_hunk"] {
        let (result, _) = asked(
            &mut engine,
            command,
            json!({"workspace":workspace,"path":"f.txt","hunk":0,"confirmed":true,"review":review}),
        );
        assert!(result.is_err());
    }
    assert_eq!(fixture.read("f.txt"), "unreviewed\n");
}

#[test]
fn whole_discard_rechecks_every_path_even_without_a_diff_view() {
    let fixture = Fixture::new();
    changed_in_two_places(&fixture);
    fixture.write("new.txt", "\0alpha");
    let (mut engine, workspace) = fixture.engine();
    let args = json!({"workspace":workspace,"paths":["f.txt","new.txt"]});
    question(&mut engine, "git.discard", args.clone());
    let diff = json!({"workspace":workspace,"path":"new.txt"});
    let before = ask(&mut engine, "git.diff", diff.clone());
    fixture.write("new.txt", "\0bravo");
    let after = ask(&mut engine, "git.diff", diff);
    assert_ne!(before["review"], after["review"]);
    assert!(
        asked(&mut engine, "git.discard", confirmed(args))
            .0
            .is_err()
    );
    assert_eq!(fixture.short(), vec![" M f.txt", "?? new.txt"]);
}
