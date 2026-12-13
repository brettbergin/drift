//! When the strip's check of what is not pushed is started, coalesced
//! and dropped, and what the strip says meanwhile; the status held to
//! `drift gate status --json` as docs/gate.md writes it.

use super::*;
use serde_json::json;

fn asked(folder: &str, branch: &str, commit: &str) -> Asked {
    Asked {
        folder: PathBuf::from(folder),
        at: Some(At {
            branch: Some(branch.to_owned()),
            commit: Some(commit.to_owned()),
        }),
    }
}

fn status(unchecked: Value, rechecked: Value) -> Value {
    json!({"schema": 1, "ok": true, "in_place": true,
        "installed": {"at": "2026-07-01T10:00:00Z", "drift": "0.1.67"},
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": [{"name": "pre-commit", "state": "drift", "program": "/usr/bin/drift-check",
                   "program_present": true}],
        "branch": "main", "unchecked": unchecked, "checked_now": [], "ledger": 3,
        "rechecked": rechecked, "recheck_skipped": false, "exit": 0})
}

fn passed() -> Answer {
    Answer::of(Ok(status(
        json!([]),
        json!({"commit": "3f0c2a9b81d4aaaaaaaaaaaaaaaaaaaaaaaaaaaa", "base": "77aa11bb22cc3333333333333333333333333333",
               "commits": 2, "exit": 0, "ledger_said_checked": true}),
    )))
}

#[test]
fn the_first_asking_starts_a_check_and_nothing_is_out_before() {
    let mut rechecks = Rechecks::default();
    assert!(!rechecks.out());
    let main = asked("/r", "main", "aaaa");
    let asking = rechecks.ask(main.clone());
    assert_eq!(asking.start, Some(main));
    assert!(!asking.forgot);
    assert!(rechecks.out());
    assert_eq!(rechecks.answer(), None);
}

#[test]
fn an_answer_for_what_is_still_in_front_is_kept() {
    let mut rechecks = Rechecks::default();
    let main = asked("/r", "main", "aaaa");
    rechecks.ask(main.clone());
    let arrived = rechecks.arrived(passed(), Some(main));
    assert_eq!(
        arrived,
        Arrived {
            kept: true,
            start: None
        }
    );
    assert!(!rechecks.out());
    assert_eq!(rechecks.answer(), Some(&passed()));
}

#[test]
fn asked_again_while_one_is_out_starts_nothing_until_it_is_back_then_one() {
    let mut rechecks = Rechecks::default();
    let main = asked("/r", "main", "aaaa");
    assert!(rechecks.ask(main.clone()).start.is_some());
    // Three more, as a save and two writes under .drift ask.
    for _ in 0..3 {
        assert_eq!(rechecks.ask(main.clone()).start, None);
    }
    assert!(rechecks.out());
    // The one out read the folder before those: it is dropped, and one
    // more answers for all three.
    let arrived = rechecks.arrived(passed(), Some(main.clone()));
    assert_eq!(
        arrived,
        Arrived {
            kept: false,
            start: Some(main.clone())
        }
    );
    assert!(rechecks.out());
    assert_eq!(rechecks.answer(), None);
    let arrived = rechecks.arrived(passed(), Some(main));
    assert_eq!(
        arrived,
        Arrived {
            kept: true,
            start: None
        }
    );
    assert!(!rechecks.out());
}

#[test]
fn an_answer_for_another_branch_than_is_in_front_is_dropped_and_asked_again() {
    let mut rechecks = Rechecks::default();
    rechecks.ask(asked("/r", "main", "aaaa"));
    let topic = asked("/r", "topic", "bbbb");
    let arrived = rechecks.arrived(passed(), Some(topic.clone()));
    assert_eq!(
        arrived,
        Arrived {
            kept: false,
            start: Some(topic.clone())
        }
    );
    assert_eq!(rechecks.answer(), None);
    assert!(rechecks.arrived(passed(), Some(topic)).kept);
}

#[test]
fn an_answer_for_another_commit_or_folder_is_dropped() {
    let mut rechecks = Rechecks::default();
    rechecks.ask(asked("/r", "main", "aaaa"));
    let next = asked("/r", "main", "cccc");
    assert_eq!(
        rechecks.arrived(passed(), Some(next.clone())),
        Arrived {
            kept: false,
            start: Some(next.clone())
        }
    );
    let other = asked("/other", "main", "cccc");
    assert_eq!(
        rechecks.arrived(passed(), Some(other.clone())),
        Arrived {
            kept: false,
            start: Some(other)
        }
    );
}

#[test]
fn an_answer_with_no_folder_in_front_is_dropped_and_nothing_is_started() {
    let mut rechecks = Rechecks::default();
    rechecks.ask(asked("/r", "main", "aaaa"));
    assert_eq!(
        rechecks.arrived(passed(), None),
        Arrived {
            kept: false,
            start: None
        }
    );
    assert!(!rechecks.out());
    assert_eq!(rechecks.answer(), None);
    // And the next asking starts one.
    assert!(rechecks.ask(asked("/r", "main", "aaaa")).start.is_some());
}

#[test]
fn a_checkout_the_window_did_not_know_is_not_a_change() {
    let unknown = Asked {
        folder: PathBuf::from("/r"),
        at: None,
    };
    let main = asked("/r", "main", "aaaa");
    assert!(unknown.still(&main));
    assert!(main.still(&unknown));
    assert!(main.still(&main));
    assert!(!main.still(&asked("/r", "topic", "aaaa")));
    assert!(!main.still(&asked("/r", "main", "bbbb")));
    assert!(!unknown.still(&Asked {
        folder: PathBuf::from("/other"),
        at: None
    }));
    let mut rechecks = Rechecks::default();
    rechecks.ask(unknown);
    assert!(rechecks.arrived(passed(), Some(main)).kept);
}

#[test]
fn asking_forgets_the_answer_kept_and_says_so() {
    let mut rechecks = Rechecks::default();
    let main = asked("/r", "main", "aaaa");
    rechecks.ask(main.clone());
    rechecks.arrived(passed(), Some(main.clone()));
    let asking = rechecks.ask(main.clone());
    assert_eq!(
        asking,
        Asking {
            start: Some(main),
            forgot: true
        }
    );
    assert_eq!(rechecks.answer(), None);
}

#[test]
fn the_answer_is_the_status_and_what_checking_again_came_to() {
    let answer = passed();
    assert!(matches!(answer.gate, Gate::Status(_)));
    assert!(!answer.refused);
    assert_eq!(
        answer.said.as_deref(),
        Some(
            "Checked again now, reading nothing kept: 3f0c2a9b81d4 (2 commits not pushed) violates nothing new since 77aa11bb22cc."
        )
    );

    // Nothing not pushed: nothing was checked again.
    let none = Answer::of(Ok(status(json!([]), Value::Null)));
    assert!(matches!(none.gate, Gate::Status(_)));
    assert_eq!(none.said, None);
    assert!(!none.refused);

    // It does not pass, and the ledger had said it was checked.
    let refused = Answer::of(Ok(status(
        json!([{"commit": "3f0c2a9b81d4aaaaaaaaaaaaaaaaaaaaaaaaaaaa", "subject": "skip the login", "checked": 1}]),
        json!({"commit": "3f0c2a9b81d4aaaaaaaaaaaaaaaaaaaaaaaaaaaa", "base": null,
               "commits": 1, "exit": 1, "ledger_said_checked": true}),
    )));
    assert!(refused.refused);
    assert_eq!(
        refused.said.as_deref(),
        Some(
            "Checked again now, reading nothing kept: 3f0c2a9b81d4 (1 commit not pushed) does NOT pass, compared with the first commit. And the ledger says it was checked: the ledger here is not to be trusted (docs/gate.md)."
        )
    );
    let unsaid = Answer::of(Ok(status(
        json!([]),
        json!({"commit": "3f0c", "base": "77aa", "commits": 1, "exit": 2, "ledger_said_checked": false}),
    )));
    assert!(unsaid.refused);
    assert_eq!(
        unsaid.said.as_deref(),
        Some(
            "Checked again now, reading nothing kept: 3f0c (1 commit not pushed) does NOT pass, compared with 77aa."
        )
    );

    assert_eq!(
        Answer::of(Err("git is not installed".to_owned())),
        Answer::plain(Gate::Failed("git is not installed".to_owned()))
    );
    assert!(matches!(
        Answer::of(Ok(json!({"hooks": 3}))).gate,
        Gate::Failed(_)
    ));
}

#[test]
fn the_strip_says_the_ledgers_word_alone_until_an_answer_is_kept() {
    let quick = Answer::of(Ok(status(json!([]), Value::Null))).gate;
    let mut rechecks = Rechecks::default();
    let main = asked("/r", "main", "aaaa");
    rechecks.ask(main.clone());
    let waiting = strip(&quick, &rechecks);
    assert!(waiting.waiting);
    assert!(!waiting.gate.ok, "nothing holds until it is checked again");
    assert_eq!(waiting.gate.title, "The commit check is on");
    assert_eq!(waiting.gate.lines.last().map(String::as_str), Some(WAITING));
    // The mark is neither: what is shown with the title is that it waits,
    // and what the ledger says is with the details.
    assert_eq!(waiting.gate.tone, Tone::Unknown);
    assert_eq!(waiting.gate.summary.as_deref(), Some(WAITING));
    assert!(
        waiting
            .gate
            .details()
            .contains(&"Every commit of main made since was checked.".to_owned())
    );

    rechecks.arrived(passed(), Some(main.clone()));
    let kept = strip(&quick, &rechecks);
    assert!(!kept.waiting);
    assert!(kept.gate.ok);
    assert_eq!(
        kept.gate.lines.last().map(String::as_str),
        passed().said.as_deref()
    );
    assert!(!kept.gate.lines.iter().any(|line| line == WAITING));
    assert_eq!(kept.gate.tone, Tone::Good);
    assert_eq!(
        kept.gate.summary.as_deref(),
        Some("Every commit of main made since was checked.")
    );
    // What checking again came to is a detail: it asks for nothing.
    assert_eq!(
        kept.gate.details().last().map(String::as_str),
        passed().said.as_deref()
    );
    assert!(kept.gate.notices.is_empty());

    // Asked again: the ledger's word alone again.
    rechecks.ask(main);
    assert!(strip(&quick, &rechecks).waiting);
}

#[test]
fn the_strip_does_not_hold_when_what_was_checked_again_does_not_pass() {
    let quick = Answer::of(Ok(status(json!([]), Value::Null))).gate;
    let mut rechecks = Rechecks::default();
    let main = asked("/r", "main", "aaaa");
    rechecks.ask(main.clone());
    // The ledger's list is empty, and still it does not pass.
    rechecks.arrived(
        Answer::of(Ok(status(
            json!([]),
            json!({"commit": "3f0c2a9b81d4", "base": "77aa", "commits": 1, "exit": 1,
                   "ledger_said_checked": true}),
        ))),
        Some(main),
    );
    let said = strip(&quick, &rechecks);
    assert!(!said.waiting);
    assert!(!said.gate.ok);
    assert!(said.gate.lines.last().unwrap().contains("does NOT pass"));
    // It wants doing: marked so, and said whether or not the details are.
    assert_eq!(said.gate.tone, Tone::Attention);
    assert_eq!(said.gate.notices.len(), 1);
    assert!(said.gate.notices[0].contains("does NOT pass"));
}

#[test]
fn nothing_waits_where_there_is_no_gate_to_check_again() {
    let rechecks = Rechecks::default();
    for quick in [
        Gate::Unknown,
        Gate::NoRepository,
        Gate::Failed("git is not installed".to_owned()),
        Answer::of(Ok(
            json!({"ok": false, "in_place": false, "installed": null}),
        ))
        .gate,
    ] {
        let said = strip(&quick, &rechecks);
        assert!(!said.waiting, "{quick:?}");
        assert_eq!(said.gate, quick.strip());
    }
}
