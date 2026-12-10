//! The gate as a library: what a window asks of it without running
//! `drift-check` and reading what it prints (docs/gate.md): how the
//! gate stands, install and uninstall, how the seal stands, and
//! sealing with no terminal.
//!
//! These run in this process, so git reads this machine's settings
//! under the repository's own. Each repository says for itself what
//! the gate reads (`core.hooksPath`, `user.email`, `drift.sealkey`),
//! so nothing of the machine's has a say and nothing outside the
//! test's folder is written. They need the packs' grammars built:
//! `make grammars`.
//!
//! The check a window asks for runs in this process too, and finds the
//! packs as `drift-check` does: by `DRIFT_PACKS`, or in a folder above
//! the executable. The second holds only where cargo builds inside the
//! checkout, and CI builds outside it (`CARGO_TARGET_DIR`), so every
//! test here says where the packs are before anything else (`packs`).

mod common;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Once;

use common::{APP, APP_CHECKED, Repo, committed};
use drift_gate::install::{self, Missing};
use drift_gate::seal::State;
use drift_gate::sealing::{self, Sealed, Sealing};
use drift_gate::status;
use serde_json::json;

const ADA: &str = "ada@example.com";

/// Tells this process where this checkout's packs and grammars are, as
/// `common` tells each `drift-check` it runs. Every test calls this
/// first, so the environment is written once, before any test reads it
/// or starts a program that does.
fn packs() {
    static TOLD: Once = Once::new();
    TOLD.call_once(|| {
        let top = common::checkout();
        // SAFETY: the tests of this file all begin here, and `Once`
        // holds the others until this has returned, so nothing in this
        // process reads the environment while it is written.
        unsafe {
            std::env::set_var("DRIFT_PACKS", top.join("packs"));
            std::env::set_var("DRIFT_GRAMMARS", top.join("build/grammars"));
        }
    });
}

/// A repository whose one commit holds `app`, which says for itself
/// where its hooks are and who its person is.
fn own(app: &str) -> Repo {
    let repo = committed(app);
    let hooks = repo.root().join(".git/hooks");
    repo.git(&["config", "core.hooksPath", &hooks.to_string_lossy()]);
    repo.git(&["config", "user.email", ADA]);
    repo.git(&["config", "user.name", "Ada"]);
    repo
}

/// A new key with no passphrase beside the repository, which the
/// repository names as the one to seal with.
fn key(repo: &Repo) -> PathBuf {
    let path = repo.beside("keys").join("ada");
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "ada", "-f"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .expect("ssh-keygen is needed to test the seal");
    assert!(made.status.success(), "ssh-keygen made no key");
    repo.git(&["config", "drift.sealkey", &path.to_string_lossy()]);
    repo.git(&["config", "gpg.format", "openpgp"]);
    path
}

fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_drift-check"))
}

#[test]
fn a_folder_in_no_checkout_says_so() {
    packs();
    let folder = Repo::folder();
    let why = status::of(&folder.root()).unwrap_err();
    assert!(why.contains("is not in a checkout"), "{why}");
    assert!(install::install_at(&folder.root(), &program(), Missing::Block).is_err());
    assert!(install::uninstall_at(&folder.root()).is_err());
}

#[test]
fn the_gate_is_installed_asked_about_and_taken_out_without_the_command() {
    packs();
    let repo = own(APP_CHECKED);
    let before = status::of(&repo.root()).unwrap();
    assert!(before.installed.is_none());
    assert!(!before.in_place() && !before.ok());
    assert_eq!(before.json()["in_place"], json!(false));
    assert!(before.hooks.iter().all(|hook| hook.state == "missing"));

    let said = install::install_at(&repo.root(), &program(), Missing::Block).unwrap();
    assert!(said.starts_with("drift gate: installed in "), "{said}");
    let after = status::of(&repo.root()).unwrap();
    assert!(after.in_place() && after.ok(), "{}", after.text());
    assert_eq!(
        after
            .hooks
            .iter()
            .map(|hook| (hook.name, hook.state, hook.program_present))
            .collect::<Vec<_>>(),
        [
            ("pre-commit", "drift", true),
            ("reference-transaction", "drift", true),
            ("pre-push", "drift", true),
        ]
    );
    assert_eq!(
        after.hooks[0].program.as_deref(),
        Some(program().to_string_lossy().as_ref())
    );
    // The same as the command writes for programs.
    let json = after.json();
    assert_eq!(json["ok"], json!(true));
    assert_eq!(json["unchecked"], json!([]));

    // A commit made round the gate is said, and checked when asked.
    repo.write("notes.txt", "a note\n");
    repo.git(&["add", "-A"]);
    repo.git(&[
        "-c",
        "core.hooksPath=/dev/null",
        "commit",
        "-q",
        "-m",
        "round the gate",
    ]);
    let round = status::of(&repo.root()).unwrap();
    assert!(round.in_place() && !round.ok());
    assert_eq!(round.left(), 1);
    assert_eq!(round.unchecked[0].subject, "round the gate");
    assert_eq!(round.unchecked[0].checked, None);
    let checked = status::check_unchecked(&repo.root()).unwrap();
    assert_eq!(
        checked.unchecked[0].checked,
        Some(0),
        "{:?}",
        checked.unchecked
    );
    assert_eq!(checked.unchecked[0].said, None);
    assert_eq!(checked.left(), 0);
    assert!(status::of(&repo.root()).unwrap().ok());

    let said = install::uninstall_at(&repo.root()).unwrap();
    assert!(said.starts_with("drift gate: taken out of "), "{said}");
    let gone = status::of(&repo.root()).unwrap();
    assert!(gone.installed.is_none() && !gone.in_place());
}

#[test]
fn a_commit_round_the_gate_that_breaks_an_assertion_says_what_its_check_said() {
    packs();
    let repo = own(APP_CHECKED);
    install::install_at(&repo.root(), &program(), Missing::Block).unwrap();
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    repo.git(&[
        "-c",
        "core.hooksPath=/dev/null",
        "commit",
        "-q",
        "-m",
        "skip the login",
    ]);
    let checked = status::check_unchecked(&repo.root()).unwrap();
    assert_eq!(checked.left(), 1);
    assert_eq!(checked.unchecked[0].checked, Some(1));
    let said = checked.unchecked[0].said.as_deref().unwrap_or_default();
    assert!(said.contains("Logins are checked"), "{said}");
    assert_eq!(checked.json()["unchecked"][0]["checked"], json!(1));
    // The JSON carries it too, for a shell that runs the program.
    assert_eq!(checked.json()["unchecked"][0]["said"], json!(said));
}

#[test]
fn sealing_starts_stands_goes_stale_and_is_approved_with_no_terminal() {
    packs();
    let repo = own(APP_CHECKED);
    // Not adopted: nothing is sealed, and nothing blocks.
    let none = sealing::status_of(&repo.root()).unwrap();
    assert_eq!(none.state, State::None);
    assert!(!none.adopted());
    assert_eq!(none.json()["how"], json!("drift gate seal --init"));
    // Approve where sealing has not started says how to start.
    key(&repo);
    let why = sealing::seal_folder(&repo.root(), &Sealing::default()).unwrap_err();
    assert!(why.contains("drift gate seal --init"), "{why}");

    // Start sealing: the identity is git's user.email.
    let started = sealing::seal_folder(
        &repo.root(),
        &Sealing {
            init: true,
            ..Sealing::default()
        },
    )
    .unwrap();
    let Sealed::Made(made) = started else {
        panic!("{started:?}");
    };
    assert_eq!(made.signer, ADA);
    assert_eq!(made.serial, 1);
    assert!(made.owners_written);
    // A key in a file with no passphrase is warned of, as the command
    // warns.
    assert!(
        made.warning
            .as_deref()
            .is_some_and(|warning| warning.contains("no passphrase")),
        "{made:?}"
    );
    assert!(repo.read(".drift/owners").contains(ADA));
    let sealed = sealing::status_of(&repo.root()).unwrap();
    assert_eq!(sealed.state, State::Sealed);
    assert_eq!(sealed.signer.as_deref(), Some(ADA));
    repo.commit("sealed");

    // Nothing changed: Approve signs nothing.
    assert_eq!(
        sealing::seal_folder(&repo.root(), &Sealing::default()).unwrap(),
        Sealed::Already {
            signer: ADA.to_string(),
            at: made.at.clone(),
        }
    );

    // A requirement taken out: changed since the seal, said in words
    // and marked weaker.
    let rules = repo.read(".drift/flow.toml");
    let cut = rules
        .find("[[require]]")
        .expect("the rules require something");
    repo.write(".drift/flow.toml", &rules[..cut]);
    let stale = sealing::status_of(&repo.root()).unwrap();
    assert_eq!(stale.state, State::Stale);
    let json = stale.json();
    assert_eq!(json["state"], json!("stale"));
    assert_eq!(json["files"], json!([".drift/flow.toml"]));
    assert_eq!(json["changes"][0]["effect"], json!("weaker"));
    assert!(
        json["changes"][0]["said"]
            .as_str()
            .is_some_and(|said| said.contains("Logins are checked") && said.contains("taken out")),
        "{json}"
    );
    assert_eq!(json["since"]["signer"], json!(ADA));
    // The working tree is a person's, mid-edit: it is said, not held.
    assert_eq!(json["blocks"], json!(false));

    let approved = sealing::seal_folder(&repo.root(), &Sealing::default()).unwrap();
    let Sealed::Made(again) = approved else {
        panic!("{approved:?}");
    };
    assert_eq!(again.serial, 2);
    assert!(!again.owners_written);
    assert_eq!(
        sealing::status_of(&repo.root()).unwrap().state,
        State::Sealed
    );
}

#[test]
fn a_key_that_is_no_owners_signs_nothing() {
    packs();
    let repo = own(APP_CHECKED);
    key(&repo);
    sealing::seal_folder(
        &repo.root(),
        &Sealing {
            init: true,
            ..Sealing::default()
        },
    )
    .unwrap();
    repo.commit("sealed");
    let seal = repo.read(".drift/seal");
    // Another key, named as the one to seal with.
    let other = repo.beside("keys").join("eve");
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "eve", "-f"])
        .arg(&other)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(made.status.success());
    repo.write(".drift/flow.toml", "# nothing required\n");
    let why = sealing::seal_folder(
        &repo.root(),
        &Sealing {
            key: Some(other),
            ..Sealing::default()
        },
    )
    .unwrap_err();
    assert!(why.contains("is not an owner's"), "{why}");
    assert_eq!(repo.read(".drift/seal"), seal);
}
