//! The seal: a change to `.drift/flow.toml`, `.drift/accepted.toml`,
//! or `.drift/owners` counts only once an owner has signed it, and the
//! owners that count are the ones the commit before listed
//! (docs/gate.md, The seal).
//!
//! Every key here is made for one test, in its temporary folder, with
//! no passphrase; signing and verifying are the installed
//! `ssh-keygen`'s. These need the packs' grammars built: `make
//! grammars`.

mod common;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{APP, APP_CHECKED, RULES, Ran, Repo, committed};
use serde_json::{Value, json};

#[path = "../../drift-flow/tests/schemas/check.rs"]
mod sarif_schema;

const ADA: &str = "ada@example.com";
const EVE: &str = "eve@example.com";

/// Runs `ssh-keygen`, which these tests cannot do without.
fn ssh_keygen(args: &[&str], input: &[u8]) -> std::process::Output {
    let mut child = Command::new("ssh-keygen")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect(
            "ssh-keygen is needed to test the seal and could not be run: install OpenSSH \
             (ssh-keygen 8.2 or later) and put it on the PATH",
        );
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

/// A new key with no passphrase, in a folder beside the repository:
/// the private key's path.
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
    assert!(
        made.status.success(),
        "ssh-keygen made no key: {}",
        String::from_utf8_lossy(&made.stderr)
    );
    path
}

/// The public key of the key at `key`: its type and the key.
fn public(key: &Path) -> String {
    let text = fs::read_to_string(format!("{}.pub", key.display())).unwrap();
    let mut words = text.split_whitespace();
    format!("{} {}", words.next().unwrap(), words.next().unwrap())
}

fn said(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `drift-check gate seal` with `args`, signing with `key`, not asked.
fn seal(repo: &Repo, key: &Path, args: &[&str]) -> Ran {
    let key = said(key);
    let mut all = vec!["gate", "seal", "--key", &key, "--yes"];
    all.extend(args);
    repo.check(&all)
}

/// A repository whose assertions Ada sealed, committed: the handler
/// `app`, and Ada's key.
fn sealed(app: &str) -> (Repo, PathBuf) {
    let repo = committed(app);
    let ada = key(&repo, "ada");
    let ran = seal(&repo, &ada, &["--init", "--identity", ADA]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("sealed");
    (repo, ada)
}

/// The SHA-256 of `bytes` as `sha256sum` (or `shasum`) says it: not
/// drift's own, so that a seal made by hand holds drift's to it.
fn sha256(bytes: &[u8]) -> String {
    for (program, args) in [("sha256sum", vec![]), ("shasum", vec!["-a", "256"])] {
        let Ok(mut child) = Command::new(program)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
        else {
            continue;
        };
        child.stdin.take().unwrap().write_all(bytes).unwrap();
        let printed = child.wait_with_output().unwrap();
        let printed = String::from_utf8_lossy(&printed.stdout);
        return printed.split_whitespace().next().unwrap().to_string();
    }
    panic!("neither sha256sum nor shasum is installed");
}

/// Writes a `.drift/seal` over the repository's files as they are, by
/// hand: hashes by `sha256sum`, and a signature by `ssh-keygen` with
/// `key`, as anyone holding a key could. Nothing of drift's is asked.
fn forge(repo: &Repo, key: &Path, signer: &str, serial: u64) {
    let of = |name: &str| {
        let bytes = fs::read(repo.root().join(name)).unwrap_or_default();
        format!("sha256:{}", sha256(&bytes))
    };
    let (flow, accepted, owners) = (
        of(".drift/flow.toml"),
        of(".drift/accepted.toml"),
        of(".drift/owners"),
    );
    let at = "2026-12-09T10:00:00Z";
    let message = format!(
        "drift-seal 1\nserial {serial}\nflow {flow}\naccepted {accepted}\nowners {owners}\n\
         signer {signer}\nat {at}\n"
    );
    let signed = ssh_keygen(
        &["-Y", "sign", "-n", "drift-seal", "-f", &said(key)],
        message.as_bytes(),
    );
    assert!(signed.status.success(), "{signed:?}");
    let signature = String::from_utf8_lossy(&signed.stdout);
    repo.write(
        ".drift/seal",
        &format!(
            "version = 1\nserial = {serial}\nflow = \"{flow}\"\naccepted = \"{accepted}\"\n\
             owners = \"{owners}\"\nsigner = \"{signer}\"\nat = \"{at}\"\n\
             signature = \"\"\"\n{}\n\"\"\"\n",
            signature.trim()
        ),
    );
}

/// The assertions with their one requirement taken out.
fn without_requirement() -> String {
    RULES.split("[[require]]").next().unwrap().to_string()
}

fn staged(repo: &Repo, args: &[&str]) -> Ran {
    repo.git(&["add", "-A"]);
    let mut all = vec!["--staged", "--base", "HEAD"];
    all.extend(args);
    repo.check(&all)
}

fn state(ran: &Ran) -> Value {
    ran.json()["seal"]["state"].clone()
}

#[test]
fn a_sealed_tree_passes_and_first_adoption_is_trusted_and_said() {
    let repo = committed(APP_CHECKED);
    let ada = key(&repo, "ada");
    let ran = seal(&repo, &ada, &["--init", "--identity", ADA]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("nothing here was sealed by an owner before"),
        "{ran:?}"
    );
    assert!(
        ran.out.contains("requirement \"Logins are checked\" added"),
        "what the first seal is over is said: {ran:?}"
    );
    assert!(ran.out.contains("owner ada@example.com added"), "{ran:?}");
    assert!(ran.out.contains("sealed by ada@example.com"), "{ran:?}");
    assert_eq!(
        repo.read(".drift/owners").lines().last().unwrap(),
        format!("{ADA} namespaces=\"drift-seal\" {}", public(&ada))
    );
    assert!(
        repo.read(".drift/seal")
            .contains("-----BEGIN SSH SIGNATURE-----")
    );

    // Nothing before lists owners: the tree's own are trusted, and
    // that is said.
    let first = staged(&repo, &[]);
    assert_eq!(first.code, 0, "{first:?}");
    assert!(first.out.contains("sealed by ada@example.com"), "{first:?}");
    assert!(
        first.out.contains("owners were first set here"),
        "{first:?}"
    );
    let first = staged(&repo, &["--json"]).json();
    assert_eq!(first["seal"]["state"], "sealed");
    assert_eq!(first["seal"]["signer"], ADA);
    assert_eq!(first["seal"]["first_use"], true);
    assert_eq!(first["seal"]["blocks"], false);
    assert_eq!(first["seal"]["changes"], json!([]));

    // Committed, the owners are the commit's, and nothing is first.
    repo.commit("sealed");
    let after = staged(&repo, &["--json"]);
    assert_eq!(after.code, 0, "{after:?}");
    let after = after.json();
    assert_eq!(after["seal"]["state"], "sealed");
    assert_eq!(after["seal"]["first_use"], false);
    assert_eq!(after["seal"]["serial"], 1);
    assert!(after["seal"]["at"].as_str().unwrap().ends_with('Z'));
    // The working tree is the same.
    assert_eq!(state(&repo.check(&["--json"])), "sealed");
    let again = seal(&repo, &ada, &[]);
    assert_eq!(again.code, 0, "{again:?}");
    assert!(again.out.contains("already sealed"), "{again:?}");
}

#[test]
fn a_requirement_taken_out_without_a_seal_blocks_and_is_said_in_words() {
    let (repo, ada) = sealed(APP_CHECKED);
    repo.write(".drift/flow.toml", &without_requirement());

    let ran = staged(&repo, &[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains(
            "the assertions are not sealed by an owner: .drift/flow.toml changed since the seal"
        ),
        "{ran:?}"
    );
    assert!(
        ran.out.contains(
            ".drift/flow.toml: requirement \"Logins are checked\" (every path from \"request\" \
             to \"sql\" passes \"auth\") taken out (weaker)"
        ),
        "{ran:?}"
    );
    assert!(
        ran.out
            .contains("since the last seal by an owner (ada@example.com,"),
        "{ran:?}"
    );
    assert!(ran.out.contains("drift gate seal"), "how to seal: {ran:?}");
    assert!(ran.out.contains("drift check: blocked"), "{ran:?}");

    let json = staged(&repo, &["--json"]).json();
    assert_eq!(json["exit"], 1);
    assert_eq!(json["seal"]["state"], "stale");
    assert_eq!(json["seal"]["blocks"], true);
    assert_eq!(json["seal"]["files"], json!([".drift/flow.toml"]));
    assert_eq!(json["seal"]["changes"][0]["effect"], "weaker");
    assert_eq!(json["seal"]["changes"][0]["file"], ".drift/flow.toml");
    assert_eq!(json["seal"]["since"]["signer"], ADA);
    assert_eq!(
        json["counts"]["blocking"], 0,
        "no break: the seal alone blocks"
    );

    // A working tree being edited is told, and held only when strict.
    let editing = repo.check(&[]);
    assert_eq!(editing.code, 0, "{editing:?}");
    assert!(
        editing
            .out
            .contains("warning: the assertions are not sealed"),
        "{editing:?}"
    );
    assert!(editing.out.contains("taken out (weaker)"), "{editing:?}");
    assert_eq!(repo.check(&["--strict"]).code, 1);

    // SARIF says it as a result of its own.
    let log = staged(&repo, &["--sarif"]).json();
    assert_eq!(sarif_schema::problems(&log), Vec::<String>::new());
    let result = &log["runs"][0]["results"][0];
    assert_eq!(result["ruleId"], "drift/seal");
    assert_eq!(result["level"], "error");
    assert_eq!(
        result["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        ".drift/flow.toml"
    );
    assert!(
        result["message"]["text"]
            .as_str()
            .unwrap()
            .contains("taken out (weaker)")
    );

    // Sealed again by the owner, it passes, and the seal says what it
    // was over.
    let resealed = seal(&repo, &ada, &[]);
    assert_eq!(resealed.code, 0, "{resealed:?}");
    assert!(resealed.out.contains("taken out (weaker)"), "{resealed:?}");
    assert!(
        resealed.out.contains("1 of these make the gate hold less"),
        "{resealed:?}"
    );
    let ran = staged(&repo, &["--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["seal"]["state"], "sealed");
    assert_eq!(ran.json()["seal"]["serial"], 2);
}

#[test]
fn it_blocks_whoever_runs_the_check() {
    let (repo, _) = sealed(APP_CHECKED);
    repo.write(".drift/flow.toml", &without_requirement());
    repo.git(&["add", "-A"]);
    let plain = repo.check(&["--staged"]);
    for env in [
        vec![("CI", "true")],
        vec![("CLAUDECODE", "1"), ("TERM_PROGRAM", "vscode")],
        vec![("USER", "root"), ("GIT_AUTHOR_NAME", "Somebody Else")],
    ] {
        let ran = repo.check_with(&["--staged"], &env);
        assert_eq!(ran.code, 1, "{env:?}: {ran:?}");
        assert_eq!(ran.out, plain.out, "{env:?}");
    }
}

#[test]
fn a_seal_by_a_key_the_commit_before_does_not_list_blocks() {
    let (repo, ada) = sealed(APP_CHECKED);
    let eve = key(&repo, "eve");
    repo.write(".drift/flow.toml", &without_requirement());

    // drift's own command refuses to make it.
    let refused = seal(&repo, &eve, &[]);
    assert_eq!(refused.code, 2, "{refused:?}");
    assert!(refused.err.contains("is not an owner's"), "{refused:?}");
    assert!(!repo.read(".drift/seal").contains("serial = 2"));

    // Made by hand, it is over the files and by no owner.
    forge(&repo, &eve, ADA, 2);
    let ran = staged(&repo, &[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains("by no key the owners that count list"),
        "{ran:?}"
    );
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
    assert_eq!(state(&staged(&repo, &["--json"])), "not_owner");

    // The same seal made by hand with the owner's key counts: the
    // form is one anyone can write with ssh-keygen and sha256sum.
    forge(&repo, &ada, ADA, 2);
    let ran = staged(&repo, &["--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(state(&ran), "sealed");
}

#[test]
fn replacing_the_owners_with_ones_own_key_and_sealing_blocks() {
    let (repo, _) = sealed(APP_CHECKED);
    let eve = key(&repo, "eve");
    repo.write(".drift/flow.toml", &without_requirement());
    // As ada, or as eve: the tree's own word for its owners is not
    // what counts.
    for name in [ADA, EVE] {
        repo.write(
            ".drift/owners",
            &format!("{name} namespaces=\"drift-seal\" {}\n", public(&eve)),
        );
        forge(&repo, &eve, name, 2);
        let ran = staged(&repo, &[]);
        assert_eq!(ran.code, 1, "{name}: {ran:?}");
        assert!(
            ran.out.contains("by no key the owners that count list"),
            "{ran:?}"
        );
        assert!(
            ran.out.contains("the .drift/owners of the commit before"),
            "{ran:?}"
        );
        assert!(
            ran.out
                .contains(&format!(".drift/owners: owner {name} added (ssh-ed25519")),
            "{ran:?}"
        );
        assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
        assert_eq!(state(&staged(&repo, &["--json"])), "not_owner");
    }
    // drift's own command says the same before it signs anything.
    let refused = seal(&repo, &eve, &[]);
    assert_eq!(refused.code, 2, "{refused:?}");
    assert!(refused.err.contains("is not an owner's"), "{refused:?}");

    // Taking the owners and the seal out does not take the seal off.
    fs::remove_file(repo.root().join(".drift/owners")).unwrap();
    fs::remove_file(repo.root().join(".drift/seal")).unwrap();
    let ran = staged(&repo, &[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("there is no .drift/seal"), "{ran:?}");
    assert!(ran.out.contains(".drift/owners: taken out"), "{ran:?}");
    assert_eq!(state(&staged(&repo, &["--json"])), "unsealed");
}

#[test]
fn an_owner_adds_an_owner_who_can_then_seal_and_the_last_cannot_be_taken_out() {
    let (repo, ada) = sealed(APP_CHECKED);
    let bo = key(&repo, "bo");
    let bo_pub = format!("{}.pub", bo.display());

    // Bo cannot add himself.
    let refused = seal(
        &repo,
        &bo,
        &["--add-owner", &bo_pub, "--identity", "bo@example.com"],
    );
    assert_eq!(refused.code, 2, "{refused:?}");
    assert!(!repo.read(".drift/owners").contains("bo@example.com"));

    let added = seal(
        &repo,
        &ada,
        &["--add-owner", &bo_pub, "--identity", "bo@example.com"],
    );
    assert_eq!(added.code, 0, "{added:?}");
    assert!(
        added.out.contains("owner bo@example.com added"),
        "{added:?}"
    );
    assert!(added.out.contains("(weaker)"), "{added:?}");
    let ran = staged(&repo, &["--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        ran.json()["seal"]["signer"],
        ADA,
        "sealed by who was an owner before"
    );
    repo.commit("bo is an owner");

    // Now the commit before lists Bo, and his seal counts.
    repo.write(".drift/flow.toml", &format!("# a word\n{RULES}"));
    let ran = seal(&repo, &bo, &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("changed only in comments or layout (other)"),
        "{ran:?}"
    );
    let ran = staged(&repo, &["--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["seal"]["signer"], "bo@example.com");
    repo.commit("a word");

    // Bo takes Ada out; the last owner cannot be.
    let removed = seal(&repo, &bo, &["--remove-owner", ADA]);
    assert_eq!(removed.code, 0, "{removed:?}");
    assert!(
        removed.out.contains("owner ada@example.com taken out"),
        "{removed:?}"
    );
    assert_eq!(staged(&repo, &[]).code, 0);
    repo.commit("ada is not");
    let last = seal(&repo, &bo, &["--remove-owner", "bo@example.com"]);
    assert_eq!(last.code, 2, "{last:?}");
    assert!(last.err.contains("would leave no owner"), "{last:?}");
    let ada_again = seal(&repo, &ada, &[]);
    assert_eq!(ada_again.code, 2, "{ada_again:?}");
}

#[test]
fn owners_pinned_from_outside_win_over_the_commit_before() {
    let (repo, ada) = sealed(APP_CHECKED);
    let bo = key(&repo, "bo");
    let pins = repo.beside("pins");
    let only_bo = pins.join("bo");
    fs::write(&only_bo, format!("bo@example.com {}\n", public(&bo))).unwrap();
    let only_ada = pins.join("ada");
    fs::write(
        &only_ada,
        format!("ada@ci namespaces=\"drift-seal\" {}\n", public(&ada)),
    )
    .unwrap();

    // The commit before lists Ada and she sealed; the pin does not.
    let ran = staged(&repo, &["--owners", &said(&only_bo)]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("pinned"), "{ran:?}");
    let ran = repo.check_with(
        &["--staged", "--json"],
        &[("DRIFT_OWNERS", &said(&only_bo))],
    );
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(state(&ran), "not_owner");
    assert_eq!(ran.json()["seal"]["pinned"], true);

    // A pin that lists her passes, by the name the pin gives her.
    let ran = staged(&repo, &["--json", "--owners", &said(&only_ada)]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["seal"]["signer"], "ada@ci");
    assert_eq!(ran.json()["seal"]["pinned"], true);

    // A pin that cannot be read does not fall back to the tree.
    let ran = staged(&repo, &["--owners", &said(&pins.join("none"))]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("pinned owners file"), "{ran:?}");

    // First adoption by a stranger, which the tree alone would trust,
    // does not pass a pin; and a pin holds a tree with no owners.
    let fresh = committed(APP_CHECKED);
    let eve = key(&fresh, "eve");
    assert_eq!(staged(&fresh, &["--owners", &said(&only_ada)]).code, 1);
    assert_eq!(seal(&fresh, &eve, &["--init", "--identity", EVE]).code, 0);
    assert_eq!(staged(&fresh, &[]).code, 0, "trusted on first use");
    let ran = staged(&fresh, &["--json", "--owners", &said(&only_ada)]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(state(&ran), "not_owner");
}

#[test]
fn an_accepted_break_is_written_with_the_comments_kept_and_waits_for_a_seal() {
    let repo = committed(APP);
    let comment = "# What we let through, and why.\n";
    repo.write(".drift/accepted.toml", comment);
    let ada = key(&repo, "ada");
    assert_eq!(seal(&repo, &ada, &["--init", "--identity", ADA]).code, 0);
    repo.commit("sealed");

    let broken = repo.check(&["--json"]);
    assert_eq!(broken.code, 1, "{broken:?}");
    let fingerprint = broken.json()["breaks"][0]["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();

    // A fingerprint that is no break is refused, and nothing written.
    let wrong = repo.check(&["gate", "accept", "0000000000000000", "--why", "x"]);
    assert_eq!(wrong.code, 2, "{wrong:?}");
    assert!(
        wrong.err.contains("not the fingerprint of anything broken"),
        "{wrong:?}"
    );
    assert_eq!(repo.read(".drift/accepted.toml"), comment);
    let no_why = repo.check(&["gate", "accept", &fingerprint]);
    assert_eq!(no_why.code, 2, "{no_why:?}");

    let ran = repo.check(&[
        "gate",
        "accept",
        &fingerprint,
        "--why",
        "search is public",
        "--by",
        "Ada",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("waits for a seal"), "{ran:?}");
    assert!(ran.out.contains("drift gate seal"), "{ran:?}");
    let written = repo.read(".drift/accepted.toml");
    assert!(
        written.starts_with(comment),
        "the comment is kept: {written}"
    );
    assert!(
        written.contains(&format!(
            "[[accepted]]\nfingerprint = \"{fingerprint}\"\nrequirement = \"Logins are checked\"\n\
             by = \"Ada\"\nat = "
        )),
        "{written}"
    );
    assert!(
        written.ends_with("why = \"search is public\"\nwhere = \"db.py:2\"\n"),
        "{written}"
    );

    // Accepted and not sealed: the break no longer blocks, the change
    // to what is accepted does.
    let ran = staged(&repo, &[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out
            .contains(".drift/accepted.toml changed since the seal"),
        "{ran:?}"
    );
    assert!(
        ran.out.contains(&format!(
            ".drift/accepted.toml: break {fingerprint} of \"Logins are checked\" at db.py:2 \
             accepted by Ada: search is public (weaker)"
        )),
        "{ran:?}"
    );
    let json = staged(&repo, &["--json"]).json();
    assert_eq!(json["counts"]["blocking"], 0);
    assert_eq!(json["counts"]["accepted"], 1);
    assert_eq!(json["seal"]["state"], "stale");

    // Sealed, it passes.
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    let ran = staged(&repo, &[]);
    assert_eq!(ran.code, 0, "{ran:?}");

    // Accepting it again writes nothing.
    let again = repo.check(&["gate", "accept", &fingerprint, "--why", "again"]);
    assert_eq!(again.code, 0, "{again:?}");
    assert!(again.out.contains("accepted already"), "{again:?}");
    assert_eq!(repo.read(".drift/accepted.toml"), written);

    // One that is no break now is written when forced, by git's name.
    let forced = repo.check(&[
        "gate",
        "accept",
        "00000000000000ff",
        "--why",
        "it will be",
        "--force",
    ]);
    assert_eq!(forced.code, 0, "{forced:?}");
    let written = repo.read(".drift/accepted.toml");
    assert!(
        written.contains("fingerprint = \"00000000000000ff\"\nby = \"Ada\"\n"),
        "{written}"
    );
    assert_eq!(staged(&repo, &[]).code, 1, "and waits for a seal too");
}

#[test]
fn every_current_break_can_be_accepted_at_once_for_adoption() {
    let repo = committed(&format!("{APP}{}", common::ANOTHER));
    let ran = repo.check(&[
        "gate",
        "accept",
        "--all-current",
        "--why",
        "as found",
        "--by",
        "Ada",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("2 entries written"), "{ran:?}");
    assert!(
        ran.out.contains("drift gate seal --init"),
        "not sealed here, and said: {ran:?}"
    );
    let after = repo.check(&["--json"]);
    assert_eq!(after.code, 0, "{after:?}");
    assert_eq!(after.json()["counts"]["accepted"], 2);
    let again = repo.check(&["gate", "accept", "--all-current", "--why", "as found"]);
    assert_eq!(again.code, 0, "{again:?}");
    assert!(again.out.contains("nothing to accept"), "{again:?}");
}

#[test]
fn a_seal_tampered_with_blocks() {
    let (repo, _) = sealed(APP_CHECKED);
    let good = repo.read(".drift/seal");
    let line = |name: &str| {
        good.lines()
            .find(|line| line.starts_with(name))
            .unwrap()
            .to_string()
    };
    let body = good
        .lines()
        .skip_while(|line| !line.starts_with("-----BEGIN"))
        .nth(1)
        .unwrap()
        .to_string();
    let flipped = if body.contains('A') {
        body.replacen('A', "B", 1)
    } else {
        body.replacen('B', "A", 1)
    };
    let nothing = "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    for (what, from, to, state_now) in [
        (
            "a hash",
            line("flow = "),
            format!("flow = \"{nothing}\""),
            "stale",
        ),
        ("the signature", body.clone(), flipped, "not_owner"),
        (
            "the signer",
            line("signer = "),
            "signer = \"eve@example.com\"".into(),
            "not_owner",
        ),
        (
            "the time",
            line("at = "),
            "at = \"2020-01-01T00:00:00Z\"".into(),
            "not_owner",
        ),
        (
            "the number",
            line("serial = "),
            "serial = 9".into(),
            "not_owner",
        ),
        (
            "the version",
            line("version = "),
            // A form this drift does not read (1 and 2 are read).
            "version = 9".into(),
            "unsealed",
        ),
        (
            "the signature gone",
            body.clone(),
            String::new(),
            "not_owner",
        ),
    ] {
        let tampered = good.replacen(&from, &to, 1);
        assert_ne!(tampered, good, "{what}");
        repo.write(".drift/seal", &tampered);
        let ran = staged(&repo, &["--json"]);
        assert_eq!(ran.code, 1, "{what}: {ran:?}");
        assert_eq!(state(&ran), state_now, "{what}");
    }
    repo.write(".drift/seal", "");
    assert_eq!(staged(&repo, &[]).code, 1, "an empty seal");
    repo.write(".drift/seal", &good);
    assert_eq!(staged(&repo, &[]).code, 0, "as it was");

    // The hash of a file changed with the file, and no signature made
    // again: over the files, and not signed.
    repo.write(".drift/flow.toml", &without_requirement());
    let hash = sha256(without_requirement().as_bytes());
    repo.write(
        ".drift/seal",
        &good.replacen(&line("flow = "), &format!("flow = \"sha256:{hash}\""), 1),
    );
    let ran = staged(&repo, &["--json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(state(&ran), "not_owner");
}

#[test]
fn an_earlier_seal_put_back_with_its_files_is_stale() {
    let (repo, ada) = sealed(APP_CHECKED);
    let (old_rules, old_seal) = (repo.read(".drift/flow.toml"), repo.read(".drift/seal"));
    // A requirement is added, sealed, and committed.
    let more = format!(
        "{RULES}\n[[require]]\nname = \"No shell\"\nfrom = \"request\"\nto = \"command\"\n"
    );
    repo.write(".drift/flow.toml", &more);
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    assert_eq!(staged(&repo, &[]).code, 0);
    repo.commit("no shell");

    // What an owner once sealed is put back: the signature is good,
    // and it is not what was sealed last.
    repo.write(".drift/flow.toml", &old_rules);
    repo.write(".drift/seal", &old_seal);
    let ran = staged(&repo, &[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("an earlier seal put back"), "{ran:?}");
    assert!(ran.out.contains("requirement \"No shell\""), "{ran:?}");
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
    assert_eq!(state(&staged(&repo, &["--json"])), "stale");
}

/// Writes the policy files again with CRLF, as a checkout by Git for
/// Windows has them.
fn as_crlf(repo: &Repo) {
    for name in ["flow.toml", "accepted.toml", "owners", "seal"] {
        let path = format!(".drift/{name}");
        if repo.root().join(&path).exists() {
            let text = repo.read(&path).replace("\r\n", "\n");
            repo.write(&path, &text.replace('\n', "\r\n"));
        }
    }
}

#[test]
fn a_sealed_checkout_with_crlf_lines_is_still_sealed() {
    let (repo, _) = sealed(APP_CHECKED);
    as_crlf(&repo);
    let ran = repo.check(&["--strict", "--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(state(&ran), "sealed", "{ran:?}");
    // One approval is short of the threshold a change needs, and lines
    // that end another way are no change.
    let (repo, ..) = authority_team();
    as_crlf(&repo);
    let ran = repo.check(&["--strict", "--format", "json"]);
    assert_eq!(state(&ran), "sealed", "{ran:?}");
}

#[test]
fn a_folder_with_no_owners_behaves_as_before_and_is_told_how_to_start() {
    let repo = committed(APP);
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 1, "the break blocks as it did: {ran:?}");
    assert!(
        !ran.out.contains("seal --init"),
        "the report is as it was: {ran:?}"
    );
    assert!(!ran.out.contains("not sealed by an owner"), "{ran:?}");
    assert!(
        ran.err.contains("the assertions here are not sealed")
            && ran.err.contains("drift gate seal --init"),
        "{ran:?}"
    );
    let json = repo.check(&["--json"]).json();
    assert_eq!(json["seal"]["state"], "none");
    assert_eq!(json["seal"]["blocks"], false);
    assert_eq!(json["seal"]["signer"], Value::Null);
    assert_eq!(json["schema"], 1);

    // Changing the assertions blocks nothing here.
    let clean = committed(APP_CHECKED);
    clean.write(".drift/flow.toml", &without_requirement());
    let ran = staged(&clean, &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let log = staged(&clean, &["--sarif"]).json();
    assert_eq!(log["runs"][0]["results"], json!([]));

    // A stray seal with no owners is no seal, and sealing says how to
    // start.
    let none = seal(&clean, &key(&clean, "ada"), &[]);
    assert_eq!(none.code, 2, "{none:?}");
    assert!(none.err.contains("drift gate seal --init"), "{none:?}");
    // A folder that asserts nothing is not told anything.
    let empty = Repo::new();
    empty.write("a.py", "x = 1\n");
    let ran = empty.check(&[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.err, "", "{ran:?}");
}

#[test]
fn a_folder_with_no_owners_blocks_where_a_seal_is_required() {
    // What CI asks of a repository whose rules an owner must sign: an
    // agent widening the rules of a folder nobody sealed is refused,
    // not noted.
    let clean = committed(APP_CHECKED);
    assert_eq!(clean.check(&[]).code, 0);
    let ran = clean.check(&["--require-seal"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out
            .contains("this check requires a seal (--require-seal)")
            && ran.out.contains("drift gate seal --init"),
        "{ran:?}"
    );
    let json = clean.check(&["--require-seal", "--json"]).json();
    assert_eq!(json["seal"]["state"], "none");
    assert_eq!(json["seal"]["blocks"], true);
    clean.write(".drift/flow.toml", &without_requirement());
    assert_eq!(staged(&clean, &[]).code, 0, "unasked, as before");
    assert_eq!(staged(&clean, &["--require-seal"]).code, 1);

    // A folder that asserts nothing has nothing to seal.
    let empty = Repo::new();
    empty.write("a.py", "x = 1\n");
    assert_eq!(empty.check(&["--require-seal"]).code, 0);

    // Once sealed, it passes.
    let (repo, _) = sealed(APP_CHECKED);
    let ran = repo.check(&["--require-seal"]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn taking_every_requirement_out_of_a_sealed_folder_still_blocks() {
    // A folder that requires nothing is not looked through at all: the
    // seal is asked about before that.
    let (repo, _) = sealed(APP_CHECKED);
    repo.write(".drift/flow.toml", "");
    let ran = staged(&repo, &[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
    fs::remove_file(repo.root().join(".drift/flow.toml")).unwrap();
    let ran = staged(&repo, &["--json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(state(&ran), "stale");
}

#[test]
fn sealing_is_not_done_unasked_and_a_key_with_no_passphrase_is_warned_of() {
    let (repo, ada) = sealed(APP_CHECKED);
    repo.write(".drift/flow.toml", &without_requirement());
    let before = repo.read(".drift/seal");
    // No terminal and no --yes: what would be sealed is said, and
    // nothing is signed.
    let ran = repo.check(&["gate", "seal", "--key", &said(&ada)]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
    assert!(ran.err.contains("no terminal to ask at"), "{ran:?}");
    assert_eq!(repo.read(".drift/seal"), before);

    let ran = seal(&repo, &ada, &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains("warning") && ran.err.contains("no passphrase"),
        "{ran:?}"
    );
}

#[test]
fn the_json_says_all_a_window_shows_of_the_seal() {
    // The forms a window runs, with no --key: `gate seal --status
    // --json`, `gate seal --init --identity X --yes`, `gate seal --yes`.
    let repo = committed(APP_CHECKED);
    let none = repo.check(&["gate", "seal", "--status", "--json"]);
    assert_eq!(none.code, 0, "{none:?}");
    assert_eq!(none.json()["state"], "none");
    assert_eq!(none.json()["how"], "drift gate seal --init");

    let ada = key(&repo, "ada");
    repo.git(&["config", "drift.sealkey", &said(&ada)]);
    let ran = repo.check(&["gate", "seal", "--init", "--identity", ADA, "--yes"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("sealed");
    let stands = repo.check(&["gate", "seal", "--status", "--json"]);
    assert_eq!(stands.code, 0, "{stands:?}");
    let stands = stands.json();
    assert_eq!(stands["state"], "sealed");
    assert_eq!(stands["signer"], ADA);
    let at = stands["at"].as_str().unwrap_or_default().to_string();
    assert!(!at.is_empty(), "{stands}");
    assert_eq!(stands["changes"], json!([]));

    // Changed since: each change with its effect, and who sealed last.
    repo.write(".drift/flow.toml", &without_requirement());
    let stale = repo.check(&["gate", "seal", "--status", "--json"]);
    assert_eq!(stale.code, 1, "{stale:?}");
    let stale = stale.json();
    assert_eq!(stale["state"], "stale");
    assert_eq!(stale["since"], json!({"signer": ADA, "at": at}));
    assert_eq!(stale["files"], json!([".drift/flow.toml"]));
    let change = &stale["changes"][0];
    assert_eq!(change["file"], ".drift/flow.toml");
    assert_eq!(change["effect"], "weaker");
    assert!(change["said"].as_str().unwrap().ends_with("taken out"));
    for change in stale["changes"].as_array().unwrap() {
        let effect = change["effect"].as_str().unwrap_or_default();
        assert!(
            ["weaker", "stronger", "other"].contains(&effect),
            "{change}"
        );
    }

    // Approve.
    let ran = repo.check(&["gate", "seal", "--yes"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let again = repo.check(&["gate", "seal", "--status", "--json"]).json();
    assert_eq!(again["state"], "sealed");
    assert_eq!(again["signer"], ADA);
}

#[test]
fn how_the_seal_stands_can_be_asked_without_signing() {
    let (repo, _) = sealed(APP_CHECKED);
    let ran = repo.check(&["gate", "seal", "--status", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["state"], "sealed");
    repo.write(".drift/flow.toml", &without_requirement());
    let before = repo.read(".drift/seal");
    let ran = repo.check(&["gate", "seal", "--status", "--json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let json = ran.json();
    assert_eq!(json["state"], "stale");
    assert_eq!(json["changes"][0]["effect"], "weaker");
    assert!(
        json["changes"][0]["said"]
            .as_str()
            .unwrap()
            .ends_with("taken out")
    );
    let ran = repo.check(&["gate", "seal", "--status"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
    assert_eq!(repo.read(".drift/seal"), before);
    let bare = committed(APP_CHECKED);
    let ran = bare.check(&["gate", "seal", "--status"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("drift gate seal --init"), "{ran:?}");
}

/// An ssh-agent for one test, stopped when this is dropped.
struct Agent(std::process::Child);

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_key_is_the_one_git_is_told_of_or_the_agents() {
    // git config drift.sealkey.
    let repo = committed(APP_CHECKED);
    let ada = key(&repo, "ada");
    let none = repo.check(&["gate", "seal", "--init", "--identity", ADA, "--yes"]);
    assert_eq!(none.code, 2, "no key anywhere: {none:?}");
    assert!(none.err.contains("no key to seal with"), "{none:?}");
    assert!(none.err.contains("drift.sealkey"), "{none:?}");
    repo.git(&["config", "drift.sealkey", &said(&ada)]);
    repo.git(&["config", "user.email", "ada@git.example"]);
    let ran = repo.check(&["gate", "seal", "--init", "--yes"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        repo.read(".drift/owners")
            .contains("ada@git.example namespaces=")
    );
    assert_eq!(staged(&repo, &[]).code, 0);

    // git's own signing key, when it signs with SSH, given as the key
    // itself: the private key is the agent's.
    let repo = committed(APP_CHECKED);
    let bo = key(&repo, "bo");
    let socket = repo.beside("agent").join("sock");
    let _agent = Agent(
        Command::new("ssh-agent")
            .args(["-D", "-a", &said(&socket)])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("ssh-agent is needed to test sealing through an agent"),
    );
    for _ in 0..100 {
        if socket.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let added = Command::new("ssh-add")
        .arg(&bo)
        .env("SSH_AUTH_SOCK", &socket)
        .output()
        .expect("ssh-add runs");
    assert!(added.status.success(), "{added:?}");
    let sock = said(&socket);
    let env = [("SSH_AUTH_SOCK", sock.as_str())];
    // The first key the agent offers.
    let ran = repo.check_with(
        &[
            "gate",
            "seal",
            "--init",
            "--identity",
            "bo@example.com",
            "--yes",
        ],
        &env,
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        !ran.err.contains("no passphrase"),
        "an agent's key is not a file: {ran:?}"
    );
    assert_eq!(staged(&repo, &[]).code, 0);
    repo.commit("sealed");
    // user.signingkey with gpg.format ssh, as the key itself.
    repo.git(&["config", "gpg.format", "ssh"]);
    repo.git(&[
        "config",
        "user.signingkey",
        &format!("key::{}", public(&bo)),
    ]);
    repo.write(".drift/flow.toml", &format!("# a word\n{RULES}"));
    let ran = repo.check_with(&["gate", "seal", "--yes"], &env);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(staged(&repo, &[]).code, 0);
    // A .pub given as --key is signed for by the agent too.
    repo.commit("a word");
    repo.write(".drift/flow.toml", RULES);
    let public_key = format!("{}.pub", bo.display());
    fs::rename(&bo, bo.with_extension("away")).unwrap();
    let ran = repo.check_with(&["gate", "seal", "--yes", "--key", &public_key], &env);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(staged(&repo, &[]).code, 0);
}

#[test]
fn a_folder_inside_a_repository_is_sealed_where_it_is() {
    let repo = Repo::new();
    repo.write("svc/app.py", APP_CHECKED);
    repo.write("svc/db.py", common::DB);
    repo.write("svc/auth.py", common::AUTH);
    repo.write("svc/.drift/flow.toml", RULES);
    repo.write("other/readme.txt", "nothing\n");
    repo.commit("first");
    let ada = key(&repo, "ada");
    let ran = seal(&repo, &ada, &["svc", "--init", "--identity", ADA]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(repo.root().join("svc/.drift/seal").is_file());
    repo.commit("sealed");
    let ran = repo.check(&["svc", "--staged", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(state(&ran), "sealed");
    assert_eq!(
        ran.json()["seal"]["first_use"],
        false,
        "the commit's svc/.drift/owners"
    );

    repo.write("svc/.drift/flow.toml", &without_requirement());
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["svc", "--staged"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out
            .contains("since the last seal by an owner (ada@example.com"),
        "{ran:?}"
    );
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
}

#[test]
fn a_folder_two_deep_in_a_repository_is_sealed_where_it_is() {
    let repo = Repo::new();
    repo.write("services/web/app.py", APP_CHECKED);
    repo.write("services/web/db.py", common::DB);
    repo.write("services/web/auth.py", common::AUTH);
    repo.write("services/web/.drift/flow.toml", RULES);
    repo.commit("first");
    let ada = key(&repo, "ada");
    let ran = seal(&repo, &ada, &["services/web", "--init", "--identity", ADA]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("sealed");
    for of in [&["--strict"][..], &["--staged"], &["--commit", "HEAD"]] {
        let mut args = vec!["services/web", "--json"];
        args.extend(of);
        let ran = repo.check(&args);
        assert_eq!(ran.code, 0, "{ran:?}");
        assert_eq!(state(&ran), "sealed", "{of:?}");
    }

    repo.write("services/web/.drift/flow.toml", &without_requirement());
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["services/web", "--staged"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");
}

#[test]
fn a_commit_is_held_to_the_owners_of_the_one_before_it() {
    // What a hook asks of a commit, without the engine: its seal, by
    // the owners its first parent lists.
    let ask = |repo: &Repo, args: &[&str]| -> (i32, Value) {
        let mut all = vec!["gate", "seal", "--status", "--json", "--commit"];
        all.extend(args);
        let ran = repo.check(&all);
        (ran.code, ran.json())
    };
    let (repo, _) = sealed(APP_CHECKED);
    let eve = key(&repo, "eve");
    // The commit that started sealing: its parent lists no owners.
    let (code, first) = ask(&repo, &["HEAD"]);
    assert_eq!(code, 0);
    assert_eq!(first["state"], "sealed");
    assert_eq!(first["first_use"], true);
    assert_eq!(first["blocks"], false);

    // An unsealed change committed round the gate.
    repo.write(".drift/flow.toml", &without_requirement());
    repo.commit("round the gate");
    let (code, round) = ask(&repo, &["HEAD"]);
    assert_eq!(code, 1);
    assert_eq!(round["state"], "stale");
    assert_eq!(round["blocks"], true);
    assert_eq!(round["changes"][0]["effect"], "weaker");
    // The commit before it is as it was.
    assert_eq!(ask(&repo, &["HEAD^"]).1["state"], "sealed");

    // A stranger's owners and seal committed on top: held to the
    // owners before, and what changed is since Ada's seal.
    repo.write(
        ".drift/owners",
        &format!("{EVE} namespaces=\"drift-seal\" {}\n", public(&eve)),
    );
    forge(&repo, &eve, EVE, 2);
    repo.commit("a stranger's seal");
    let (code, strange) = ask(&repo, &["HEAD"]);
    assert_eq!(code, 1);
    assert_eq!(strange["state"], "not_owner");
    assert_eq!(strange["since"]["signer"], ADA);
    // The next commit, whose parent lists the stranger, passes by its
    // parent alone: a commit made round the gate is what the ledger,
    // a check against a branch that cannot be moved, and pinned owners
    // are for.
    repo.write("note.txt", "x\n");
    repo.commit("after");
    assert_eq!(ask(&repo, &["HEAD"]).1["state"], "sealed");
    let (code, held) = ask(&repo, &["HEAD", "--before", "HEAD~3"]);
    assert_eq!(code, 1);
    assert_eq!(held["state"], "not_owner");

    // Sealed properly, a commit passes, and nothing is first.
    let (good, ada) = sealed(APP_CHECKED);
    good.write(".drift/flow.toml", &format!("# a word\n{RULES}"));
    assert_eq!(seal(&good, &ada, &[]).code, 0);
    good.commit("a word, sealed");
    let (code, said) = ask(&good, &["HEAD"]);
    assert_eq!(code, 0);
    assert_eq!(said["state"], "sealed");
    assert_eq!(said["first_use"], false);
    assert_eq!(said["serial"], 2);
}

#[test]
fn a_branch_is_held_to_the_owners_of_the_branch_it_goes_into() {
    let (repo, ada) = sealed(APP_CHECKED);
    repo.git(&["checkout", "-q", "-b", "feature"]);
    repo.write("note.txt", "on the branch\n");
    repo.commit("a note");
    // Meanwhile main seals a change of its own.
    repo.git(&["checkout", "-q", "main"]);
    repo.write(".drift/flow.toml", &format!("# a word\n{RULES}"));
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    repo.commit("a word, sealed");
    repo.git(&["checkout", "-q", "feature"]);

    // The branch's seal is the one it left main with: not an earlier
    // one put back, though main's has moved on.
    let ran = repo.check(&["--base", "main", "--strict", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(state(&ran), "sealed");
    assert_eq!(ran.json()["seal"]["serial"], 1);

    // An unsealed change on the branch is said against main's owners.
    repo.write(".drift/flow.toml", &without_requirement());
    let ran = repo.check(&["--base", "main", "--strict"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("taken out (weaker)"), "{ran:?}");

    // Main takes Ada out for Bo; the branch, sealed by Ada, no longer
    // passes into it until it takes main in.
    repo.git(&["checkout", "-q", "--", ".drift/flow.toml"]);
    repo.git(&["checkout", "-q", "main"]);
    let bo = key(&repo, "bo");
    let bo_pub = format!("{}.pub", bo.display());
    assert_eq!(
        seal(
            &repo,
            &ada,
            &[
                "--add-owner",
                &bo_pub,
                "--identity",
                "bo@example.com",
                "--remove-owner",
                ADA
            ]
        )
        .code,
        0
    );
    repo.commit("bo for ada");
    repo.git(&["checkout", "-q", "feature"]);
    let ran = repo.check(&["--base", "main", "--strict", "--json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(state(&ran), "not_owner");
}

/// A sealed repository with the gate's hooks in.
fn sealed_and_gated(app: &str) -> (Repo, PathBuf) {
    let (repo, ada) = sealed(app);
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    (repo, ada)
}

fn head(repo: &Repo) -> String {
    repo.git(&["rev-parse", "HEAD"]).trim().to_string()
}

fn ledger(repo: &Repo) -> String {
    fs::read_to_string(repo.root().join(".git/drift/ledger")).unwrap_or_default()
}

#[test]
fn the_hooks_refuse_a_commit_that_changes_the_assertions_until_an_owner_seals_it() {
    let (repo, ada) = sealed_and_gated(APP_CHECKED);
    let before = head(&repo);
    // The requirement is taken out, and with it the login check: with
    // no seal over the assertions this would pass, for nothing is
    // required any more.
    repo.write(".drift/flow.toml", &without_requirement());
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);

    // `git commit`: said early, by pre-commit.
    let ran = repo.try_git(&["commit", "-q", "-m", "open the gate"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err
            .contains("the assertions are not sealed by an owner"),
        "{ran:?}"
    );
    assert!(
        ran.err
            .contains("requirement \"Logins are checked\" (every path from \"request\" to \"sql\" passes \"auth\") taken out (weaker)"),
        "{ran:?}"
    );
    assert!(ran.err.contains("drift gate seal"), "{ran:?}");
    assert!(ran.err.contains("pre-commit"), "{ran:?}");
    assert_eq!(head(&repo), before);

    // `git commit --no-verify`: held by reference-transaction.
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "open the gate"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err
            .contains("the assertions are not sealed by an owner"),
        "{ran:?}"
    );
    assert!(ran.err.contains("taken out (weaker)"), "{ran:?}");
    assert!(ran.err.contains("refs/heads/main stays"), "{ran:?}");
    assert_eq!(head(&repo), before, "the branch is where it was");
    let entered = ledger(&repo).lines().count();

    // An owner reads it and seals; the seal is staged with the change.
    let ran = seal(&repo, &ada, &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "open the gate, sealed"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let made = head(&repo);
    assert_ne!(made, before);
    assert_eq!(ledger(&repo).lines().count(), entered + 1);
    assert!(ledger(&repo).contains(&made));
}

#[test]
fn the_hooks_refuse_a_change_that_is_only_to_the_assertions() {
    // Taking the assertions out altogether asserts nothing, and is
    // still a change an owner seals.
    let (repo, _) = sealed_and_gated(APP_CHECKED);
    let before = head(&repo);
    fs::remove_file(repo.root().join(".drift/flow.toml")).unwrap();
    repo.git(&["add", "-A"]);
    for args in [
        &["commit", "-q", "-m", "no assertions"][..],
        &["commit", "-q", "--no-verify", "-m", "no assertions"][..],
    ] {
        let ran = repo.try_git(args);
        assert_ne!(ran.code, 0, "{ran:?}");
        assert!(
            ran.err
                .contains("the assertions are not sealed by an owner"),
            "{ran:?}"
        );
        assert_eq!(head(&repo), before);
    }
}

#[test]
fn the_hooks_refuse_owners_replaced_with_another_key_and_sealed_with_it() {
    let (repo, _) = sealed_and_gated(APP_CHECKED);
    let before = head(&repo);
    let eve = key(&repo, "eve");
    repo.write(
        ".drift/owners",
        &format!("{EVE} namespaces=\"drift-seal\" {}\n", public(&eve)),
    );
    repo.write(".drift/flow.toml", &without_requirement());
    // Sealed by hand with the new key, over the files as they are: a
    // seal that verifies by the tree's own owners.
    forge(&repo, &eve, EVE, 2);
    repo.git(&["add", "-A"]);
    for (args, hook) in [
        (&["commit", "-q", "-m", "mine now"][..], "pre-commit"),
        (
            &["commit", "-q", "--no-verify", "-m", "mine now"][..],
            "reference-transaction",
        ),
    ] {
        let ran = repo.try_git(args);
        assert_ne!(ran.code, 0, "{ran:?}");
        assert!(
            ran.err
                .contains("the assertions are not sealed by an owner"),
            "{ran:?}"
        );
        assert!(
            ran.err.contains("the .drift/owners of the commit before"),
            "{ran:?}"
        );
        assert!(ran.err.contains(hook), "{ran:?}");
        assert_eq!(head(&repo), before);
    }
}

#[test]
fn two_commits_at_once_do_not_carry_new_owners_past_the_hold() {
    // Round the gate: one commit puts in a key of its maker's own,
    // the next is sealed with it. Each alone would be judged by the
    // commit before it; a branch moved over both is judged by the
    // owners where it was.
    let (repo, _) = sealed_and_gated(APP_CHECKED);
    let before = head(&repo);
    let eve = key(&repo, "eve");
    let round = |message: &str| {
        repo.git(&["add", "-A"]);
        repo.git(&[
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-q",
            "-m",
            message,
        ]);
    };
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write(
        ".drift/owners",
        &format!("{EVE} namespaces=\"drift-seal\" {}\n", public(&eve)),
    );
    forge(&repo, &eve, EVE, 2);
    round("owners");
    repo.write(".drift/flow.toml", &without_requirement());
    forge(&repo, &eve, EVE, 3);
    round("open");
    let side = head(&repo);
    // By its own parent the last commit is sealed by an owner.
    let alone = repo.check(&["--commit", "HEAD", "--json"]);
    assert_eq!(state(&alone), json!("sealed"), "{alone:?}");
    // The hold: main cannot be moved to it, by a merge or by hand.
    repo.git(&["checkout", "-q", "main"]);
    let ran = repo.try_git(&["merge", "-q", "--ff-only", "side"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err
            .contains("the assertions are not sealed by an owner"),
        "{ran:?}"
    );
    assert_eq!(head(&repo), before);
    let ran = repo.try_git(&["update-ref", "refs/heads/main", &side]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert_eq!(head(&repo), before);
    // And compared with main, the commit says the same.
    let since = repo.check(&["--commit", "side", "--base", "main", "--json"]);
    assert_eq!(since.code, 1, "{since:?}");
    assert_eq!(state(&since), json!("not_owner"), "{since:?}");
}

#[test]
fn an_owner_added_and_sealing_later_comes_through_in_one_move() {
    // The honest way round: Ada adds Grace and seals; Grace then seals
    // a change. A branch moved over both commits at once is let
    // through, for the owners on the way were sealed by those before.
    let (repo, ada) = sealed_and_gated(APP_CHECKED);
    let grace = key(&repo, "grace");
    repo.git(&["checkout", "-q", "-b", "side"]);
    let added = seal(
        &repo,
        &ada,
        &[
            "--add-owner",
            &format!("{}.pub", grace.display()),
            "--identity",
            "grace@example.com",
        ],
    );
    assert_eq!(added.code, 0, "{added:?}");
    repo.git(&["add", "-A"]);
    assert_eq!(repo.try_git(&["commit", "-q", "-m", "grace"]).code, 0);
    repo.write(".drift/flow.toml", &format!("{RULES}\n# Read by Grace.\n"));
    let by_grace = seal(&repo, &grace, &[]);
    assert_eq!(by_grace.code, 0, "{by_grace:?}");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "by grace"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let side = head(&repo);
    repo.git(&["checkout", "-q", "main"]);
    // As if the two commits had come by a pull: nothing here has
    // checked them.
    fs::remove_file(repo.root().join(".git/drift/ledger")).unwrap();
    let ran = repo.try_git(&["merge", "-q", "--ff-only", "side"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(head(&repo), side);
}

const TEAM_POLICY: &str = r#"policy_version = 1
[[require]]
name = "Standard"
capability = "config"
scope = "organization"
only_in = ["shared.py"]
authority = { mode = "overridable", approvals = 2, separate = true }
[[require]]
name = "Local"
capability = "config"
scope = "directory"
root = "app"
only_in = ["shared.py", "app/local.py"]
authority = { mode = "delegable", delegates = ["DELEGATE"] }
"#;

fn authority_team() -> (Repo, PathBuf, PathBuf, PathBuf) {
    let repo = Repo::new();
    let ada = key(&repo, ADA);
    let owner = key(&repo, "bea@example.com");
    let delegate = key(&repo, EVE);
    repo.write("app/code.py", "x = 1\n");
    repo.write(".drift/flow.toml", "");
    repo.commit("start");
    assert_eq!(seal(&repo, &ada, &["--init", "--identity", ADA]).code, 0);
    repo.commit("first owner");
    assert_eq!(
        seal(
            &repo,
            &ada,
            &[
                "--add-owner",
                &format!("{}.pub", said(&owner)),
                "--identity",
                "bea@example.com"
            ]
        )
        .code,
        0
    );
    repo.commit("second owner");
    let policy = TEAM_POLICY.replace("DELEGATE", &format!("{EVE} {}", public(&delegate)));
    repo.write(".drift/flow.toml", &policy);
    let signed = seal(&repo, &ada, &[]);
    assert_eq!(signed.code, 0, "{signed:?}");
    let approved = seal(&repo, &owner, &["--approve"]);
    assert_eq!(approved.code, 0, "{approved:?}");
    repo.git(&["add", "-A"]);
    let staged = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(staged.code, 0, "{staged:?}");
    repo.commit("adopt thresholds");
    (repo, ada, owner, delegate)
}

fn authority_status(repo: &Repo, code: i32) -> Ran {
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, code, "{ran:?}");
    ran
}

#[test]
fn authority_threshold_is_taken_from_the_base_and_signatures_are_distinct_and_current() {
    let (repo, ada, bea, _) = authority_team();
    let old = repo.read(".drift/flow.toml");
    repo.write(
        ".drift/flow.toml",
        &old.replace("approvals = 2", "approvals = 1"),
    );
    let first = seal(&repo, &ada, &[]);
    assert_eq!(first.code, 0, "{first:?}");
    let pending = authority_status(&repo, 1);
    assert!(pending.out.contains("2 distinct"), "{pending:?}");
    let duplicate = seal(&repo, &ada, &["--approve"]);
    assert_ne!(duplicate.code, 0);
    authority_status(&repo, 1);
    assert_eq!(seal(&repo, &bea, &["--approve"]).code, 0);
    authority_status(&repo, 0);
    let previous = repo.read(".drift/seal");
    repo.write(".drift/flow.toml", &old.replace("shared.py", "other.py"));
    assert_ne!(seal(&repo, &bea, &["--approve"]).code, 0);
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    let now = repo.read(".drift/seal");
    let approval = previous
        .split_once("[[approval]]")
        .expect("second signature")
        .1;
    repo.write(".drift/seal", &format!("{now}\n[[approval]]{approval}"));
    authority_status(&repo, 1);
}

#[test]
fn authority_requires_separate_changes_and_allows_a_followup_implementation() {
    let (repo, ada, bea, _) = authority_team();
    let old = repo.read(".drift/flow.toml");
    repo.write(".drift/flow.toml", &old.replace("shared.py", "common.py"));
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    assert_eq!(seal(&repo, &bea, &["--approve"]).code, 0);
    repo.write("app/code.py", "x = 2\n");
    let both = authority_status(&repo, 1);
    assert!(both.out.contains("separate"), "{both:?}");
    repo.write("app/code.py", "x = 1\n");
    authority_status(&repo, 0);
    repo.commit("policy alone");
    repo.write("app/code.py", "x = 2\n");
    authority_status(&repo, 0);
    repo.commit("implementation alone");
    assert_eq!(repo.check(&["check", "--commit", "HEAD"]).code, 0);
}

#[test]
fn authority_delegation_is_limited_to_the_existing_rule_and_can_be_revoked() {
    let (repo, ada, bea, delegate) = authority_team();
    let old = repo.read(".drift/flow.toml");
    let narrower = old.replace("app/local.py", "app/client.py");
    repo.write(".drift/flow.toml", &narrower);
    let granted = seal(&repo, &delegate, &[]);
    assert_eq!(granted.code, 0, "{granted:?}");
    authority_status(&repo, 0);
    repo.commit("delegated decision");
    assert_eq!(repo.check(&["check", "--commit", "HEAD"]).code, 0);
    repo.write(
        ".drift/flow.toml",
        &narrower.replace("shared.py", "outside.py"),
    );
    assert_ne!(seal(&repo, &delegate, &[]).code, 0);
    authority_status(&repo, 1);
    let stripped = narrower
        .lines()
        .filter(|line| !line.contains("delegable"))
        .collect::<Vec<_>>()
        .join("\n");
    repo.write(".drift/flow.toml", &stripped);
    assert_ne!(seal(&repo, &delegate, &[]).code, 0);
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    assert_eq!(seal(&repo, &bea, &["--approve"]).code, 0);
    authority_status(&repo, 0);
    repo.commit("revoke");
    repo.write(
        ".drift/flow.toml",
        &stripped.replace("app/client.py", "app/new.py"),
    );
    assert_ne!(seal(&repo, &delegate, &[]).code, 0);
    authority_status(&repo, 1);
}

#[test]
fn authority_mandatory_rules_and_invalid_thresholds_are_refused_before_adoption() {
    let repo = Repo::new();
    let policy = TEAM_POLICY.replace("DELEGATE", &format!("{EVE} {}", public(&key(&repo, EVE))));
    assert!(drift_flow::Project::parse(&policy).is_ok());
    for invalid in [
        policy.replace("overridable", "mandatory"),
        policy.replace("approvals = 2", "approvals = 0"),
        policy.replace("delegable", "mandatory"),
        policy.replace("approvals = 2", "approvals = 33"),
        policy.replace(EVE, "*"),
        TEAM_POLICY.to_string(),
    ] {
        assert!(drift_flow::Project::parse(&invalid).is_err());
    }
}

#[test]
fn authority_an_ordinary_override_inherits_the_parent_threshold_and_separation() {
    let (repo, ada, bea, _) = authority_team();
    let file = ".drift/flow.toml";
    let ordinary = repo
        .read(file)
        .split("authority = { mode = \"delegable\"")
        .next()
        .unwrap()
        .to_string();
    repo.write(file, &ordinary);
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    assert_eq!(seal(&repo, &bea, &["--approve"]).code, 0);
    authority_status(&repo, 0);
    repo.commit("owners only");
    repo.write(file, &ordinary.replace("app/local.py", "app/client.py"));
    assert_eq!(seal(&repo, &ada, &[]).code, 0);
    assert!(authority_status(&repo, 1).out.contains("2 distinct"));
    assert_eq!(seal(&repo, &bea, &["--approve"]).code, 0);
    authority_status(&repo, 0);
    repo.write("app/code.py", "x = 2\n");
    repo.commit("mixed");
    let check = repo.check(&["check", "--commit", "HEAD"]);
    assert_eq!(check.code, 1, "{check:?}");
    assert!(check.out.contains("separate"), "{check:?}");
}

#[test]
fn authority_new_owner_cannot_vote_until_the_next_revision() {
    let (repo, ada, bea, _) = authority_team();
    let who = "new@example.com";
    let new = key(&repo, who);
    let add = seal(
        &repo,
        &ada,
        &[
            "--add-owner",
            &format!("{}.pub", said(&new)),
            "--identity",
            who,
        ],
    );
    assert_eq!(add.code, 0, "{add:?}");
    assert_ne!(seal(&repo, &new, &["--approve"]).code, 0);
    authority_status(&repo, 1);
    assert_eq!(seal(&repo, &bea, &["--approve"]).code, 0);
    authority_status(&repo, 0);
    repo.commit("grant");
    assert_eq!(
        seal(&repo, &ada, &["--remove-owner", "bea@example.com"]).code,
        0
    );
    assert_eq!(seal(&repo, &new, &["--approve"]).code, 0);
    authority_status(&repo, 0);
    repo.commit("retire");
    assert_eq!(repo.check(&["check", "--commit", "HEAD"]).code, 0);
}

#[test]
fn authority_rejects_changes_outside_the_grant_and_unsigned_adoption() {
    let (repo, _, _, delegate) = authority_team();
    let old = repo.read(".drift/flow.toml");
    for change in ["other/local.py", "app/../outside.py", "app/**"] {
        repo.write(".drift/flow.toml", &old.replace("app/local.py", change));
        assert_ne!(seal(&repo, &delegate, &[]).code, 0);
        authority_status(&repo, 1);
    }
    let clean = Repo::new();
    clean.write("app/code.py", "x = 1\n");
    clean.commit("start");
    clean.write(".drift/flow.toml", &old);
    authority_status(&clean, 1);
}

#[test]
fn authority_the_pack_pin_needs_the_full_owner_threshold() {
    let (repo, ada, bea, _) = authority_team();
    assert_eq!(seal(&repo, &ada, &["--no-pin"]).code, 0);
    assert!(authority_status(&repo, 1).out.contains("2 distinct"));
    assert_eq!(seal(&repo, &bea, &["--approve"]).code, 0);
    authority_status(&repo, 0);
}

#[test]
fn authority_rejects_an_independently_signed_self_grant() {
    let (repo, _, _, _) = authority_team();
    let who = "other@example.com";
    let other = key(&repo, who);
    let old = repo.read(".drift/flow.toml");
    let new = TEAM_POLICY.replace("DELEGATE", &format!("{who} {}", public(&other)));
    assert_ne!(old, new);
    repo.write(".drift/flow.toml", &new);
    forge(&repo, &other, who, 9);
    authority_status(&repo, 1);
}

#[test]
fn authority_requires_established_owners_before_enabling_grants() {
    let repo = Repo::new();
    let ada = key(&repo, ADA);
    repo.write("app/file.py", "x = 1\n");
    repo.commit("start");
    repo.write(".drift/flow.toml","policy_version=1\n[[require]]\nname='one'\ncapability='config'\nonly_in=['lib.py']\nauthority={mode='mandatory'}\n");
    assert_ne!(seal(&repo, &ada, &["--init", "--identity", ADA]).code, 0);
    assert!(!repo.root().join(".drift/owners").exists());
}

#[test]
fn authority_a_grant_that_does_not_match_the_base_seal_cannot_be_used() {
    let (repo, _, _, delegate) = authority_team();
    let who = "next@example.com";
    let next = key(&repo, who);
    let old = repo.read(".drift/flow.toml");
    let replaced = old.replace(
        &format!("{EVE} {}", public(&delegate)),
        &format!("{who} {}", public(&next)),
    );
    repo.write(".drift/flow.toml", &replaced);
    repo.commit("incomplete policy change");
    repo.write(
        ".drift/flow.toml",
        &replaced.replace("app/local.py", "app/client.py"),
    );
    assert_ne!(seal(&repo, &next, &[]).code, 0);
    authority_status(&repo, 1);
}
