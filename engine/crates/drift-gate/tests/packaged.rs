//! The language packs every drift carries are the same packs: the Mac
//! app, Linux installed, and the tarball of the gate alone (issue 209,
//! docs/gate.md, The pin). A seal pins the digest of the packs its
//! owner read, so a Mac and a Linux drift of one release that carried
//! different files would refuse each other's seals, and a check in CI
//! would stop before it read one file.
//!
//! The Mac app's packs are what `Scripts/packs.sh` puts in it (which
//! `Scripts/bundle.sh` runs, and `make pack-check` holds the built app
//! to); Linux's are what `Scripts/linux-install.sh` installs, run here
//! as it is. These need the packs' grammars built: `make grammars`.
// It runs the scripts that package drift for the Mac and Linux.
#![cfg(unix)]

mod common;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{APP_CHECKED, Ran, Repo, checkout, committed};

const ADA: &str = "ada@example.com";

fn said(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn digest(packs: &Path) -> String {
    drift_gate::resources::packs_digest(packs).expect("the packs can be read")
}

fn script(name: &str) -> PathBuf {
    checkout().join("Scripts").join(name)
}

fn run(command: &mut Command) {
    let output = command
        .stdin(Stdio::null())
        .output()
        .expect("the script runs");
    assert!(
        output.status.success(),
        "{command:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The packs as the Mac app carries them, under `folder`.
fn as_the_mac_carries(folder: &Path) -> PathBuf {
    let packs = folder.join("drift.app/Contents/Resources/packs");
    run(Command::new(script("packs.sh")).arg(&packs));
    packs
}

/// The packs as Linux installs them, in a prefix under `folder`: the
/// layout the release tarball, the .deb and the Flatpak hold, and the
/// one the tarball of the gate alone copies its packs from.
fn as_linux_installs(folder: &Path) -> PathBuf {
    let prefix = folder.join("prefix");
    // Any program will do for the window's: only the packs are read.
    let drift_check = env!("CARGO_BIN_EXE_drift-check");
    run(Command::new(script("linux-install.sh"))
        .arg(drift_check)
        .arg(&prefix)
        .arg(drift_check));
    prefix.join("share/drift/packs")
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
            &said(&path),
        ],
        b"",
    );
    assert!(made.status.success(), "ssh-keygen made no key");
    path
}

/// A repository whose assertions Ada sealed reading the packs at
/// `packs`, committed.
fn sealed_with(packs: &Path) -> Repo {
    let repo = committed(APP_CHECKED);
    let ada = said(&key(&repo, "ada"));
    let packs = said(packs);
    let ran = repo.check_with(
        &[
            "gate",
            "seal",
            "--key",
            &ada,
            "--yes",
            "--init",
            "--identity",
            ADA,
        ],
        &[("DRIFT_PACKS", &packs)],
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("sealed");
    repo
}

fn check_with_packs(repo: &Repo, packs: &Path) -> Ran {
    let packs = said(packs);
    repo.check_with(&["check", "--commit", "HEAD"], &[("DRIFT_PACKS", &packs)])
}

#[test]
fn the_mac_app_and_linux_carry_packs_with_one_digest_the_checkouts() {
    let repo = Repo::new();
    let mac = as_the_mac_carries(&repo.beside("mac"));
    let linux = as_linux_installs(&repo.beside("linux"));
    let ours = digest(&checkout().join("packs"));
    assert_eq!(
        digest(&mac),
        ours,
        "the Mac app's packs are not the checkout's"
    );
    assert_eq!(digest(&linux), ours, "Linux's packs are not the checkout's");
}

#[test]
fn every_table_and_query_of_the_packs_is_carried_including_ones_added_later() {
    // The checkout's packs, with a table shared by every language at
    // the top, as packs/constants.toml is, and one more in a pack.
    let repo = Repo::new();
    let source = repo.beside("source");
    copy(&checkout().join("packs"), &source);
    fs::write(source.join("later.toml"), "# a table added later\n").unwrap();
    fs::write(source.join("python/later.toml"), "# and one in a pack\n").unwrap();
    let carried = repo.beside("carried").join("packs");
    run(Command::new(script("packs.sh")).arg(&carried).arg(&source));
    assert_eq!(digest(&carried), digest(&source));
    for table in ["later.toml", "python/later.toml", "constants.toml"] {
        assert!(carried.join(table).is_file(), "{table} is not carried");
    }
    // A pack's own tests are not: a check never reads them.
    assert!(!carried.join("python/tests").exists());
}

#[test]
fn bundle_and_linux_install_put_the_packs_in_through_the_one_script() {
    for (name, call) in [
        (
            "bundle.sh",
            "Scripts/packs.sh \"$APP/Contents/Resources/packs\"",
        ),
        (
            "linux-install.sh",
            "\"$here/Scripts/packs.sh\" \"$share/drift/packs\"",
        ),
    ] {
        let text = fs::read_to_string(script(name)).unwrap();
        assert!(text.contains(call), "{name} does not run {call}");
        // Nothing else copies from the checkout's packs (the app's own
        // may be copied on, as into the Quick Look extension).
        for line in text
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
        {
            let from_the_checkout = [" packs/", "\"packs/", "$here/packs", "$pack/"]
                .iter()
                .any(|source| line.contains(source));
            assert!(
                !(line.contains("cp ") && from_the_checkout),
                "{name} copies packs itself: {line}"
            );
        }
    }
}

#[test]
fn a_seal_made_on_either_is_checked_by_the_other() {
    let repo = Repo::new();
    let mac = as_the_mac_carries(&repo.beside("mac"));
    let linux = as_linux_installs(&repo.beside("linux"));

    let on_the_mac = sealed_with(&mac);
    let ran = check_with_packs(&on_the_mac, &linux);
    assert_eq!(ran.code, 0, "sealed on the Mac, checked on Linux: {ran:?}");

    let on_linux = sealed_with(&linux);
    let ran = check_with_packs(&on_linux, &mac);
    assert_eq!(ran.code, 0, "sealed on Linux, checked on the Mac: {ran:?}");
}

#[test]
fn a_real_change_to_a_table_still_refuses_the_seal() {
    let repo = Repo::new();
    let mac = as_the_mac_carries(&repo.beside("mac"));
    let linux = as_linux_installs(&repo.beside("linux"));
    let changed = repo.beside("changed");
    copy(&linux, &changed);
    let table = changed.join("python/effects.toml");
    let mut text = fs::read_to_string(&table).unwrap();
    text.push_str("\n# another release's table\n");
    fs::write(&table, text).unwrap();

    let sealed = sealed_with(&mac);
    let ran = check_with_packs(&sealed, &changed);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("nothing was checked"), "{ran:?}");
}

#[test]
fn drift_check_says_the_digest_of_the_packs_it_would_check_with() {
    let repo = Repo::new();
    let ours = checkout().join("packs");
    let ran = repo.check(&["check", "--packs-digest"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.out, format!("sha256:{}\n", digest(&ours)), "{ran:?}");

    let mac = as_the_mac_carries(&repo.beside("mac"));
    let ran = repo.check(&["check", "--packs-digest", "--packs", &said(&mac)]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.out, format!("sha256:{}\n", digest(&mac)), "{ran:?}");

    // Packs that cannot be read have no digest: said, and not a line.
    let empty = repo.beside("empty");
    let ran = repo.check(&["check", "--packs-digest", "--packs", &said(&empty)]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert_eq!(ran.out, "", "{ran:?}");
    assert!(ran.err.contains("no language packs"), "{ran:?}");
}

#[test]
fn the_installed_checker_and_the_package_share_the_repository_license() {
    let repo = Repo::new();
    let prefix = repo.beside("licensed");
    let packs = as_linux_installs(&prefix);
    let share = packs.parent().unwrap();
    let checker = share.join("../../bin/drift-check");
    for args in [vec!["--license"], vec!["check", "--license"]] {
        let result = Command::new(&checker)
            .args(&args)
            .current_dir(&prefix)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let license = fs::read(checkout().join("LICENSE")).unwrap();
        assert!(!license.is_empty());
        assert_eq!(result.stdout, license);
        assert_eq!(fs::read(share.join("LICENSE")).unwrap(), license);
    }
    let notices = "THIRD_PARTY_NOTICES.txt";
    assert_eq!(
        fs::read(share.join(notices)).unwrap(),
        fs::read(checkout().join(notices)).unwrap()
    );
}
