//! The window's header, held to the gate's JSON as docs/gate.md writes
//! it and to git's head as the engine gives it. The same cases as the
//! Mac's (`Tests/DriftCoreTests/WindowHeaderTests.swift`).

use super::*;

const REQUIREMENT: &str = r#"{"name": "One way to encrypt", "from": "", "to": "", "through": null, "message": null, "broken": 1,
 "calls": "cipher", "only_in": ["app/security/crypto.py"]}"#;
const SAID: &str = "One way to encrypt: Fernet is called outside its one way";

fn report(exit: i32, requirements: &str, breaks: &str, seal: &str) -> String {
    format!(
        r#"{{"schema": 1, "drift": "0.1.62", "folder": "/r", "mode": "worktree", "commit": null,
 "base": {{"rev": "HEAD", "commit": "4f1e", "kept": true}},
 "requirements": [{requirements}],
 "counts": {{"broken": 1, "reported": 1, "blocking": 1, "existing": 0, "accepted": 0, "not_sure": 0}},
 "breaks": {breaks}, "not_sure": [], "truncated": false, "seal": {seal},
 "problems": [], "notes": [], "exit": {exit}}}"#
    )
}

fn broken(status: &str, file: &str, line: u64) -> String {
    format!(
        r#"{{"requirement": "One way to encrypt", "message": null, "said": "{SAID}",
 "fingerprint": "b81b", "status": "{status}", "uncertain": false, "by": "call", "only_here": null,
 "file": "{file}", "line": {line}, "column": 12, "end_line": {line}, "end_column": 18,
 "steps": [], "sanctioned": null, "accepted": null}}"#
    )
}

fn reason(file: &str, line: u64) -> Reason {
    Reason {
        said: SAID.to_owned(),
        file: Some(file.to_owned()),
        line: Some(line),
        column: Some(12),
    }
}

#[test]
fn a_tree_that_breaks_nothing_new_passes() {
    let breaks = format!(
        "[{}, {}]",
        broken("existing", "app/billing/export.py", 5),
        broken("accepted", "app/billing/export.py", 5)
    );
    let gate = gate(0, &report(0, REQUIREMENT, &breaks, "null"), "");
    assert_eq!(gate, Gate::Passes);
    let light = gate.light();
    assert_eq!(light.tone, Tone::Good);
    assert_eq!(light.label, "passes");
    assert_eq!(
        light.tip,
        "Every rule holds: a commit of the working tree would pass the commit check"
    );
}

#[test]
fn what_a_commit_would_be_refused_for_is_counted_and_listed() {
    let breaks = format!(
        "[{}, {}, {}]",
        broken("blocking", "app/billing/export.py", 5),
        broken("existing", "app/billing/export.py", 5),
        broken("blocking", "app/x.py", 9)
    );
    let gate = gate(1, &report(1, REQUIREMENT, &breaks, "null"), "");
    let reasons = vec![reason("app/billing/export.py", 5), reason("app/x.py", 9)];
    assert_eq!(gate, Gate::Refused(reasons.clone()));
    assert_eq!(gate.light().tone, Tone::Bad);
    assert_eq!(gate.light().label, "2 refused");
    assert_eq!(
        gate.light().tip,
        "A commit of the working tree would be refused, for 2 things: click to see them"
    );
    assert_eq!(
        reasons[0].place().as_deref(),
        Some("app/billing/export.py:5")
    );
}

#[test]
fn assertions_that_are_not_sealed_refuse_a_commit_too() {
    let seal = r#"{"state": "unsealed", "signer": null, "at": null, "serial": null, "blocks": false,
 "why": "the assertions changed since they were sealed", "files": [".drift/flow.toml"], "changes": [],
 "since": null, "first_use": false, "pinned": false, "how": "drift gate seal"}"#;
    let gate_now = gate(0, &report(0, REQUIREMENT, "[]", seal), "");
    assert_eq!(
        gate_now,
        Gate::Refused(vec![Reason {
            said: "Not signed off: the assertions changed since they were sealed (drift gate seal)"
                .to_owned(),
            file: Some(".drift/flow.toml".to_owned()),
            line: None,
            column: None,
        }])
    );
    assert_eq!(gate_now.light().label, "1 refused");
    assert_eq!(
        gate_now.light().tip,
        "A commit of the working tree would be refused, for 1 thing: click to see it"
    );
    for state in ["sealed", "none"] {
        let seal = seal.replace("\"unsealed\"", &format!("\"{state}\""));
        assert_eq!(
            gate(0, &report(0, REQUIREMENT, "[]", &seal), ""),
            Gate::Passes
        );
    }
}

#[test]
fn a_folder_that_asserts_nothing_has_nothing_to_hold() {
    let gate = gate(0, &report(0, "", "[]", "null"), "");
    assert_eq!(gate, Gate::NothingAsserted);
    assert_eq!(gate.light().tone, Tone::Quiet);
    assert_eq!(gate.light().label, "no rules");
}

#[test]
fn a_check_that_could_not_be_made_says_why() {
    let gate_now = gate(2, "", "drift check: .drift/flow.toml: expected `=`\nmore\n");
    assert_eq!(
        gate_now,
        Gate::CannotCheck("drift check: .drift/flow.toml: expected `=`".to_owned())
    );
    assert_eq!(gate_now.light().tone, Tone::Warn);
    assert_eq!(gate_now.light().label, "can't check");
    assert_eq!(
        gate_now.light().tip,
        "The commit check could not check this folder: drift check: .drift/flow.toml: expected `=`"
    );
    assert_eq!(
        gate(0, "not json", ""),
        Gate::CannotCheck("not json".to_owned())
    );
}

#[test]
fn while_it_is_checking_the_light_says_so() {
    assert_eq!(
        Gate::Checking.light(),
        Light {
            tone: Tone::Quiet,
            label: "checking".to_owned(),
            tip: "The commit check is checking the working tree".to_owned(),
        }
    );
}

#[test]
fn the_branch_and_how_far_it_is_by_arrows() {
    let head = |branch: Option<&str>, commit: Option<&str>, ahead, behind| Head {
        commit: commit.map(str::to_owned),
        branch: branch.map(str::to_owned),
        upstream: None,
        ahead,
        behind,
    };
    assert_eq!(branch(&head(Some("main"), Some("4f1e2a3b9"), 0, 0)), "main");
    assert_eq!(
        branch(&head(Some("main"), Some("4f1e2a3b9"), 2, 1)),
        "main \u{2191}2 \u{2193}1"
    );
    assert_eq!(
        branch(&head(Some("fix"), Some("4f1e2a3b9"), 0, 3)),
        "fix \u{2193}3"
    );
    assert_eq!(branch(&head(None, Some("4f1e2a3b9"), 0, 0)), "at 4f1e2a3");
    assert_eq!(branch(&head(Some("main"), None, 0, 0)), "main, no commits");
}

#[test]
fn the_folders_the_one_in_front_and_how_many_more() {
    let names = |all: &[&str]| {
        all.iter()
            .map(|each| (*each).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(folders(&[], None), None);
    assert_eq!(
        folders(&names(&["drift"]), Some("drift")).as_deref(),
        Some("drift")
    );
    assert_eq!(
        folders(&names(&["drift", "ghostgrid", "notes"]), Some("ghostgrid")).as_deref(),
        Some("ghostgrid +2")
    );
    assert_eq!(
        folders(&names(&["drift", "ghostgrid"]), None).as_deref(),
        Some("drift +1")
    );
}

#[test]
fn the_gate_is_asked_of_the_working_tree_against_head_as_json() {
    assert_eq!(
        check_arguments("/r"),
        ["check", "/r", "--base", "HEAD", "--format", "json"]
    );
}

#[test]
fn a_file_not_checked_that_the_sealed_rules_hold_refuses_a_commit_too() {
    let said = report(1, REQUIREMENT, "[]", "null").replacen(
        r#""truncated": false,"#,
        r#""truncated": false, "left_out": {"of": "folder", "files": 1, "not_checked": 1,
 "blocking": [{"file": "app/billing/ping.py", "rule": "encoding"}], "listed": [], "judged": []},"#,
        1,
    );
    let Gate::Refused(reasons) = gate(1, &said, "") else {
        panic!("not refused");
    };
    assert_eq!(reasons.len(), 1);
    assert_eq!(reasons[0].file.as_deref(), Some("app/billing/ping.py"));
    assert!(reasons[0].said.starts_with("Not checked (encoding)"));
}

#[test]
fn a_check_cut_short_that_the_sealed_rules_hold_refuses_a_commit_too() {
    let Gate::Refused(reasons) = gate(3, &report(3, REQUIREMENT, "[]", "null"), "") else {
        panic!("not refused");
    };
    assert_eq!(reasons.len(), 1);
    assert!(reasons[0].said.starts_with("The check stopped at a bound"));
}
