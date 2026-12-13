//! A permission review is specific to the operation and both policy layers.
mod common;
use common::Repo;
use drift_gate::permissions::{Action, Decision, Operation, execute, review};
use std::path::Path;

fn fixture(policy: &str) -> (Repo, String) {
    let repo = Repo::new();
    repo.write(".drift/flow.toml", policy);
    repo.write("main.py", "pass\n");
    repo.commit("initial");
    let revision = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
    (repo, revision)
}

#[test]
fn team_restrictions_are_enforced_before_an_editor_write() {
    for setting in ["deny", "ask"] {
        let (repo, rev) = fixture(&format!("[agent]\nedit='{setting}'\n"));
        repo.write(".drift/flow.toml", "[agent]\nedit='allow'\n");
        let result = repo.check(&[
            "agent",
            "guide",
            "--revision",
            &rev,
            "--path",
            "main.py",
            "--target",
            "AGENTS.md",
            "--write",
        ]);
        assert_eq!(result.code, 2, "{result:?}");
        assert!(result.err.contains("permission"), "{result:?}");
        assert!(!repo.root().join("AGENTS.md").exists());
    }
}

#[test]
fn a_personal_profile_can_restrict_but_never_expand_the_team_ceiling() {
    let (repo, rev) = fixture("[agent]\nedit='deny'\n");
    let profile = repo.top().join("user.toml");
    let decision = |kind| {
        let op = Operation {
            action: kind,
            path: "main.py",
            revision: &rev,
            proposed: b"one",
        };
        review(&repo.root(), &profile, &op).unwrap().decision()
    };
    assert_eq!(decision(Action::Edit), Decision::Deny);
    assert_eq!(decision(Action::Check), Decision::Allow);
    for action in [Action::Destructive, Action::External, Action::Exception] {
        assert_eq!(decision(action), Decision::Ask);
    }
    assert_eq!(decision(Action::Unknown), Decision::Deny);
    std::fs::write(&profile, "edit='allow'\ncheck='deny'\nexternal='allow'\n").unwrap();
    assert_eq!(decision(Action::Edit), Decision::Deny);
    assert_eq!(decision(Action::External), Decision::Ask);
    assert_eq!(decision(Action::Check), Decision::Deny);
    std::fs::write(&profile, "edti='allow'").unwrap();
    assert!(
        review(
            &repo.root(),
            &profile,
            &Operation {
                action: Action::Edit,
                path: "main.py",
                revision: &rev,
                proposed: b"x"
            }
        )
        .is_err()
    );
}

#[test]
fn only_the_reviewed_operation_can_run_once_and_revocation_wins() {
    let (repo, rev) = fixture("[agent]\nedit='ask'\n");
    let profile = repo.top().join("profile.toml");
    let op = Operation {
        action: Action::Edit,
        path: "main.py",
        revision: &rev,
        proposed: b"after",
    };
    let grant = || {
        review(&repo.root(), &profile, &op)
            .unwrap()
            .confirm()
            .unwrap()
    };
    let perform = |file: &Path, operation: &Operation<'_>, approval| {
        execute(&repo.root(), file, operation, approval, || 42)
    };
    assert!(perform(&profile, &op, None).is_err());
    assert_eq!(perform(&profile, &op, Some(grant())), Ok(42));
    for other in [
        Operation {
            action: Action::External,
            ..op
        },
        Operation {
            path: "other.py",
            ..op
        },
        Operation {
            path: "../other.py",
            ..op
        },
        Operation {
            proposed: b"different",
            ..op
        },
        Operation {
            revision: "HEAD",
            ..op
        },
    ] {
        assert!(perform(&profile, &other, Some(grant())).is_err());
    }
    let approved = grant();
    std::fs::write(&profile, "edit='deny'").unwrap();
    assert!(perform(&profile, &op, Some(approved)).is_err());
    assert!(
        review(&repo.root(), &profile, &op)
            .unwrap()
            .confirm()
            .is_none()
    );
    std::fs::remove_file(&profile).unwrap();
    let approved = grant();
    repo.write("main.py", "pass\npass\n");
    repo.commit("new head");
    assert!(perform(&profile, &op, Some(approved)).is_err());
}
