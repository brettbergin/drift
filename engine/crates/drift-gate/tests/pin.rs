//! The pin: a seal records the drift that made it and the digest of
//! its language packs, and a check by a drift with other packs is
//! refused, not made (docs/gate.md, The pin).
//!
//! The effects tables in the packs decide what blocks, so the same
//! commit and the same `.drift/` give the same answer only under the
//! same packs. What must match is the digest; the version is what a
//! person is told to install. A seal from before the pin, and one an
//! owner made with `--no-pin`, hold no drift to anything.
//!
//! Every key here is made for one test, in its temporary folder, with
//! no passphrase. These need the packs' grammars built: `make
//! grammars`.

mod common;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{APP_CHECKED, Ran, Repo, checkout, committed};

const ADA: &str = "ada@example.com";
/// The version of the drift these tests run.
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn ssh_keygen(args: &[&str], input: &[u8]) -> std::process::Output {
    let mut child = Command::new("ssh-keygen")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ssh-keygen is needed to test the seal and could not be run");
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

/// A new key with no passphrase, beside the repository.
fn key(repo: &Repo, name: &str) -> PathBuf {
    let path = repo.beside("keys").join(name);
    let made = ssh_keygen(
        &[
            "-q",
            "-t",
            "ed25519",
            "-N",
            "",
            "-C",
            name,
            "-f",
            &path.to_string_lossy(),
        ],
        b"",
    );
    assert!(made.status.success(), "ssh-keygen made no key");
    path
}

fn said(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `drift-check gate seal` with `args`, signing with `key`, not asked,
/// under `env`.
fn seal_with(repo: &Repo, key: &Path, args: &[&str], env: &[(&str, &str)]) -> Ran {
    let key = said(key);
    let mut all = vec!["gate", "seal", "--key", &key, "--yes"];
    all.extend(args);
    repo.check_with(&all, env)
}

/// A repository whose assertions Ada sealed with this drift and this
/// checkout's packs, committed; and Ada's key.
fn sealed(more: &[&str]) -> (Repo, PathBuf) {
    let repo = committed(APP_CHECKED);
    let ada = key(&repo, "ada");
    let mut args = vec!["--init", "--identity", ADA];
    args.extend(more);
    let ran = seal_with(&repo, &ada, &args, &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("sealed");
    (repo, ada)
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}

/// This checkout's packs.
fn packs() -> PathBuf {
    checkout().join("packs")
}

/// A copy of the packs beside the repository with one effects table
/// changed: other packs, as another release's are.
fn other_packs(repo: &Repo) -> PathBuf {
    let other = repo.beside("other-packs");
    copy(&packs(), &other);
    let table = other.join("python/effects.toml");
    let mut text = fs::read_to_string(&table).unwrap();
    text.push_str("\n# another release's table\n");
    fs::write(&table, text).unwrap();
    other
}

fn digest(packs: &Path) -> String {
    drift_gate::resources::packs_digest(packs).expect("the packs can be read")
}

#[test]
fn a_seal_records_the_drift_and_the_packs_it_was_made_with() {
    let (repo, _) = sealed(&[]);
    let seal = repo.read(".drift/seal");
    assert!(seal.contains("version = 2\n"), "{seal}");
    assert!(seal.contains(&format!("drift = \"{VERSION}\"\n")), "{seal}");
    assert!(
        seal.contains(&format!("packs = \"sha256:{}\"\n", digest(&packs()))),
        "{seal}"
    );

    // The same drift and packs: checked as ever, and the pin is said.
    let ran = repo.check(&["check", "--commit", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let json = ran.json();
    assert_eq!(json["seal"]["state"], "sealed", "{json}");
    assert_eq!(json["seal"]["pin"]["drift"], VERSION, "{json}");
    assert_eq!(
        json["seal"]["pin"]["packs"],
        format!("sha256:{}", digest(&packs())),
        "{json}"
    );
}

#[test]
fn a_drift_with_other_packs_refuses_to_check_and_says_both_and_what_to_do() {
    let (repo, _) = sealed(&[]);
    let other = other_packs(&repo);
    let other_said = said(&other);
    for args in [
        vec!["check"],
        vec!["check", "--commit", "HEAD"],
        vec!["check", "--staged"],
    ] {
        let ran = repo.check_with(&args, &[("DRIFT_PACKS", &other_said)]);
        assert_eq!(ran.code, 2, "{args:?}: {ran:?}");
        // Nothing is reported as checked.
        assert_eq!(ran.out, "", "{args:?}: {ran:?}");
        // Both drifts, both digests, and both ways out.
        for word in [
            format!("sealed with drift {VERSION}"),
            format!("sha256:{}", digest(&packs())),
            format!("sha256:{}", digest(&other)),
            format!("this is drift {VERSION}"),
            "nothing was checked".to_string(),
            format!("install drift {VERSION}"),
            "drift gate seal --pin".to_string(),
        ] {
            assert!(ran.err.contains(&word), "{args:?}: no {word:?} in {ran:?}");
        }
    }
    // A program is told the same way: no report on standard output.
    let ran = repo.check_with(
        &["check", "--commit", "HEAD", "--format", "json"],
        &[("DRIFT_PACKS", &other_said)],
    );
    assert_eq!(ran.code, 2, "{ran:?}");
    assert_eq!(ran.out, "", "{ran:?}");
}

#[test]
fn an_owner_seals_again_with_the_other_drift_and_then_it_is_the_one_that_checks() {
    let (repo, ada) = sealed(&[]);
    let other = other_packs(&repo);
    let other_said = said(&other);
    let with_other = [("DRIFT_PACKS", other_said.as_str())];

    // Nothing in the files changed, and the seal is made again: its pin
    // is another's.
    let ran = seal_with(&repo, &ada, &[], &with_other);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("sealed by"), "{ran:?}");
    assert!(!ran.out.contains("already sealed"), "{ran:?}");
    let seal = repo.read(".drift/seal");
    assert!(seal.contains("serial = 2\n"), "{seal}");
    assert!(
        seal.contains(&format!("packs = \"sha256:{}\"\n", digest(&other))),
        "{seal}"
    );
    repo.commit("sealed with the other drift");

    let ran = repo.check_with(&["check", "--commit", "HEAD"], &with_other);
    assert_eq!(ran.code, 0, "{ran:?}");
    // And the drift it was sealed with before is now the other one.
    let ran = repo.check(&["check", "--commit", "HEAD"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("nothing was checked"), "{ran:?}");

    // Sealing again with the drift it is pinned to changes nothing.
    let ran = seal_with(&repo, &ada, &[], &with_other);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("already sealed"), "{ran:?}");
    assert!(repo.read(".drift/seal").contains("serial = 2\n"));
}

/// Writes a `.drift/seal` over the files as they are as a drift from
/// before the pin did: version 1, and no word of a drift or of packs.
fn seal_as_before_the_pin(repo: &Repo, key: &Path, serial: u64) {
    let of = |name: &str| drift_gate::seal::hash(fs::read(repo.root().join(name)).ok().as_deref());
    let (flow, accepted, owners) = (
        of(".drift/flow.toml"),
        of(".drift/accepted.toml"),
        of(".drift/owners"),
    );
    let at = "2026-12-09T10:00:00Z";
    let message = format!(
        "drift-seal 1\nserial {serial}\nflow {flow}\naccepted {accepted}\nowners {owners}\n\
         signer {ADA}\nat {at}\n"
    );
    let signed = ssh_keygen(
        &["-Y", "sign", "-n", "drift-seal", "-f", &said(key)],
        message.as_bytes(),
    );
    assert!(signed.status.success(), "ssh-keygen did not sign");
    let signature = String::from_utf8_lossy(&signed.stdout).into_owned();
    repo.write(
        ".drift/seal",
        &format!(
            "version = 1\nserial = {serial}\nflow = \"{flow}\"\naccepted = \"{accepted}\"\n\
             owners = \"{owners}\"\nsigner = \"{ADA}\"\nat = \"{at}\"\n\
             signature = \"\"\"\n{}\n\"\"\"\n",
            signature.trim()
        ),
    );
}

#[test]
fn a_seal_from_before_the_pin_keeps_working_with_any_packs() {
    let (repo, ada) = sealed(&[]);
    seal_as_before_the_pin(&repo, &ada, 2);
    repo.commit("sealed as an older drift did");
    let other = other_packs(&repo);
    let other_said = said(&other);
    let with_other = [("DRIFT_PACKS", other_said.as_str())];

    for env in [&[][..], &with_other[..]] {
        let ran = repo.check_with(&["check", "--commit", "HEAD", "--format", "json"], env);
        assert_eq!(ran.code, 0, "{ran:?}");
        let json = ran.json();
        assert_eq!(json["seal"]["state"], "sealed", "{json}");
        assert!(json["seal"]["pin"].is_null(), "{json}");
    }

    // It stands: sealing signs nothing, and says how to record a drift.
    let before = repo.read(".drift/seal");
    let ran = seal_with(&repo, &ada, &[], &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("already sealed"), "{ran:?}");
    assert!(ran.out.contains("drift gate seal --pin"), "{ran:?}");
    assert_eq!(repo.read(".drift/seal"), before);

    // Asked to, an owner records this drift, and then it holds.
    let ran = seal_with(&repo, &ada, &["--pin"], &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let seal = repo.read(".drift/seal");
    assert!(seal.contains("version = 2\n"), "{seal}");
    assert!(seal.contains("serial = 3\n"), "{seal}");
    repo.commit("pinned");
    let ran = repo.check_with(&["check", "--commit", "HEAD"], &with_other);
    assert_eq!(ran.code, 2, "{ran:?}");
}

#[test]
fn an_owner_can_seal_without_a_pin_and_take_one_off() {
    let (repo, ada) = sealed(&["--no-pin"]);
    let seal = repo.read(".drift/seal");
    assert!(seal.contains("version = 1\n"), "{seal}");
    assert!(!seal.contains("drift = "), "{seal}");
    assert!(!seal.contains("packs = "), "{seal}");
    let other = other_packs(&repo);
    let other_said = said(&other);
    let ran = repo.check_with(
        &["check", "--commit", "HEAD"],
        &[("DRIFT_PACKS", &other_said)],
    );
    assert_eq!(ran.code, 0, "{ran:?}");

    // A pin put on, and taken off again: each is a seal of its own.
    let ran = seal_with(&repo, &ada, &["--pin"], &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(repo.read(".drift/seal").contains("version = 2\n"));
    let ran = seal_with(&repo, &ada, &["--no-pin"], &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let seal = repo.read(".drift/seal");
    assert!(seal.contains("version = 1\n"), "{seal}");
    assert!(seal.contains("serial = 3\n"), "{seal}");

    let ran = seal_with(&repo, &ada, &["--pin", "--no-pin"], &[]);
    assert_eq!(ran.code, 2, "{ran:?}");
}

#[test]
fn a_pin_rewritten_by_hand_is_not_a_seal() {
    let (repo, _) = sealed(&[]);
    let other = other_packs(&repo);
    let other_said = said(&other);
    // The pin moved to the packs someone would rather be checked with:
    // the signature is over the pin, so no owner signed this.
    let seal = repo.read(".drift/seal");
    let moved = seal.replace(
        &format!("sha256:{}", digest(&packs())),
        &format!("sha256:{}", digest(&other)),
    );
    assert_ne!(moved, seal);
    repo.write(".drift/seal", &moved);
    repo.commit("the pin moved");
    let ran = repo.check_with(
        &["check", "--commit", "HEAD", "--format", "json"],
        &[("DRIFT_PACKS", &other_said)],
    );
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(ran.json()["seal"]["state"], "not_owner", "{ran:?}");

    // The pin cut out, and the seal said to be of the form before it:
    // the same.
    let cut: String = seal
        .lines()
        .filter(|line| !line.starts_with("drift = ") && !line.starts_with("packs = "))
        .map(|line| format!("{line}\n"))
        .collect::<String>()
        .replace("version = 2\n", "version = 1\n");
    repo.write(".drift/seal", &cut);
    repo.commit("the pin cut out");
    let ran = repo.check_with(
        &["check", "--commit", "HEAD", "--format", "json"],
        &[("DRIFT_PACKS", &other_said)],
    );
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(ran.json()["seal"]["state"], "not_owner", "{ran:?}");
}

#[test]
fn the_hooks_of_a_drift_with_other_packs_refuse_every_commit() {
    let (repo, _) = sealed(&[]);
    let other = other_packs(&repo);
    // The gate installed as a drift with other packs would be: its
    // hooks read those, whatever the environment says.
    let grammars = said(&checkout().join("build/grammars"));
    let ran = repo.check(&[
        "gate",
        "install",
        "--packs",
        &said(&other),
        "--grammars",
        &grammars,
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let before = repo.git(&["rev-parse", "HEAD"]);

    // A change that breaks nothing: it is not checked, so it does not
    // go in, by pre-commit or (--no-verify) by the hold.
    repo.write("notes.py", "def note():\n    return 1\n");
    repo.git(&["add", "-A"]);
    for args in [
        vec!["commit", "-q", "-m", "a note"],
        vec!["commit", "-q", "--no-verify", "-m", "a note"],
    ] {
        let ran = repo.try_git(&args);
        assert_ne!(ran.code, 0, "{args:?}: {ran:?}");
        assert!(
            ran.err.contains(&format!("sealed with drift {VERSION}")),
            "{args:?}: {ran:?}"
        );
        assert!(ran.err.contains("nothing was checked"), "{args:?}: {ran:?}");
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), before, "{args:?}");
    }
}
