//! The families retired into capabilities: a folder that adopted the
//! gate while they were lists of libraries in the packs keeps its debt.
//!
//! `tests/fixtures/families` holds a `calls = "<family>"` requirement
//! for each family read now as its capability, and in
//! `.drift/accepted.toml` every call that broke them, by the
//! fingerprint drift 0.1.60 (32f2934, the packs' lists) gave it. Sealed
//! and committed, the gate is to find each of them accepted still and
//! nothing new: with the packs as they are, and with packs that have
//! no list of any retired family at all, where every mark is made of
//! a capability (`drift_flow::families`).
//!
//! These need the packs' grammars built and `ssh-keygen`.

mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{Repo, checkout};
use serde_json::Value;

/// How many calls broke the assertions when they were accepted.
const ACCEPTED: usize = 28;

/// The families retired, as a pack's mark's `kind`.
const RETIRED: [&str; 8] = [
    "cipher",
    "password-hash",
    "hash",
    "token",
    "random",
    "sql-connect",
    "http-client",
    "subprocess",
];

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// The fixture, sealed by Ada and committed: the repository and Ada's
/// key.
fn adopted() -> (Repo, PathBuf) {
    let repo = Repo::new();
    copy(
        &checkout().join("engine/crates/drift-gate/tests/fixtures/families"),
        &repo.root(),
    );
    let key = repo.beside("keys").join("ada");
    fs::create_dir_all(key.parent().unwrap()).unwrap();
    let mut made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "ada", "-f"])
        .arg(&key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ssh-keygen is needed to seal the assertions");
    made.stdin.take().unwrap().write_all(b"").unwrap();
    assert!(made.wait_with_output().unwrap().status.success());
    let key_said = key.to_string_lossy().into_owned();
    let ran = repo.check(&[
        "gate",
        "seal",
        "--key",
        &key_said,
        "--yes",
        "--init",
        "--identity",
        "ada@example.com",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("adopted, as drift 0.1.60 wrote it");
    (repo, key)
}

/// The packs of this checkout with no `[[mark]]` of a retired family:
/// as they are once the lists are taken out.
fn packs_without_lists(repo: &Repo) -> PathBuf {
    let packs = repo.beside("packs");
    copy(&checkout().join("packs"), &packs);
    for entry in fs::read_dir(&packs).unwrap().flatten() {
        let flow = entry.path().join("flow.toml");
        let Ok(text) = fs::read_to_string(&flow) else {
            continue;
        };
        let mut kept = String::new();
        let mut table = String::new();
        let flush = |table: &mut String, kept: &mut String| {
            let retired = table.starts_with("[[mark]]")
                && RETIRED
                    .iter()
                    .any(|kind| table.contains(&format!("\nkind = \"{kind}\"\n")));
            if !retired {
                kept.push_str(table);
            }
            table.clear();
        };
        for line in text.split_inclusive('\n') {
            if line.starts_with("[[") || line.starts_with('[') && !line.starts_with("[ ") {
                flush(&mut table, &mut kept);
            }
            table.push_str(line);
        }
        flush(&mut table, &mut kept);
        fs::write(&flow, kept).unwrap();
    }
    packs
}

/// Each break as `status requirement file:line`, the accepted left out.
fn not_accepted(report: &Value) -> Vec<String> {
    report["breaks"]
        .as_array()
        .unwrap_or_else(|| panic!("breaks: {report}"))
        .iter()
        .filter(|broken| broken["status"] != "accepted")
        .map(|broken| {
            format!(
                "{} {} {}:{}",
                broken["status"].as_str().unwrap_or(""),
                broken["requirement"].as_str().unwrap_or(""),
                broken["file"].as_str().unwrap_or(""),
                broken["line"]
            )
        })
        .collect()
}

fn accepted(report: &Value) -> usize {
    report["breaks"].as_array().map_or(0, |breaks| {
        breaks
            .iter()
            .filter(|broken| broken["status"] == "accepted")
            .count()
    })
}

#[test]
fn debt_accepted_while_families_were_lists_is_accepted_still() {
    let (repo, _) = adopted();
    let packs = packs_without_lists(&repo);
    let packs_said = packs.to_string_lossy().into_owned();
    for env in [vec![], vec![("DRIFT_PACKS", packs_said.as_str())]] {
        for args in [
            &["check", "--json"][..],
            &["check", "--commit", "HEAD", "--json"][..],
        ] {
            let ran = repo.check_with(args, &env);
            assert_eq!(ran.code, 0, "{args:?} {env:?}: {ran:?}");
            let report = ran.json();
            assert_eq!(not_accepted(&report), Vec::<String>::new(), "{env:?}");
            assert_eq!(accepted(&report), ACCEPTED, "{env:?}: {report}");
        }
    }
}

#[test]
fn a_new_call_of_a_retired_family_is_refused_as_it_was() {
    let (repo, _) = adopted();
    let packs = packs_without_lists(&repo);
    let packs_said = packs.to_string_lossy().into_owned();
    repo.write(
        "app/export.py",
        "from cryptography.fernet import Fernet\n\n\ndef export(key, rows):\n    \
         return Fernet(key).encrypt(rows)\n",
    );
    repo.git(&["add", "app/export.py"]);
    for env in [vec![], vec![("DRIFT_PACKS", packs_said.as_str())]] {
        let ran = repo.check_with(&["check", "--staged", "--base", "HEAD", "--json"], &env);
        assert_eq!(ran.code, 1, "{env:?}: {ran:?}");
        assert_eq!(
            not_accepted(&ran.json()),
            ["blocking One way to encrypt app/export.py:5"],
            "{env:?}"
        );
    }
}
