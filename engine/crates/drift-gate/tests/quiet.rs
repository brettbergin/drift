//! The local gate does not open quietly (docs/gate.md, "What the hooks
//! do not take from the environment" and "The ledger is a note"):
//!
//! - inside a hook, `DRIFT_OWNERS`, `DRIFT_PACKS`, `DRIFT_GRAMMARS`,
//!   `DRIFT_RESOURCES`, and a `DRIFT_FLOW_STORE` that names a file are
//!   said and ignored: the hooks read the language packs beside their
//!   own program, or the ones `drift gate install --packs` recorded,
//!   which `drift gate status` says;
//! - a line forged into the ledger, and a file forged into the kept
//!   checks, do not make `drift gate status` or `pre-push` say a commit
//!   that breaks an assertion passed: both check again;
//! - each line of the ledger says which drift and which packs judged
//!   it, and `drift check` says when its packs or its owners were
//!   pinned from outside.
//!
//! Every test makes its own repository and runs the real git in it.
//! These need the packs' grammars built: `make grammars`.

mod common;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{APP, APP_CHECKED, RULES, Repo, committed};

fn gated(app: &str) -> Repo {
    let repo = committed(app);
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo
}

fn head(repo: &Repo) -> String {
    repo.git(&["rev-parse", "HEAD"]).trim().to_string()
}

fn ledger(repo: &Repo) -> String {
    fs::read_to_string(repo.root().join(".git/drift/ledger")).unwrap_or_default()
}

fn said(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Commits everything with git told to run no hooks at all.
fn commit_round(repo: &Repo, message: &str) -> String {
    repo.git(&["add", "-A"]);
    repo.git(&[
        "-c",
        "core.hooksPath=/dev/null",
        "commit",
        "-q",
        "-m",
        message,
    ]);
    head(repo)
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            copy_folder(&source, &target);
        } else {
            fs::copy(&source, &target).unwrap();
        }
    }
}

/// A copy of the checkout's packs in which Python has nothing to say:
/// with it, no Python path is found, and nothing is broken.
fn emptied_packs(repo: &Repo) -> PathBuf {
    let packs = repo.beside("emptied").join("packs");
    copy_folder(&common::checkout().join("packs"), &packs);
    for name in ["flow.toml", "effects.toml"] {
        fs::write(packs.join("python").join(name), "").unwrap();
    }
    packs
}

fn ssh_keygen(args: &[&str], input: &[u8]) -> std::process::Output {
    let mut child = Command::new("ssh-keygen")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ssh-keygen is needed to test the seal");
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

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
    assert!(made.status.success());
    path
}

fn public(key: &Path) -> String {
    let text = fs::read_to_string(format!("{}.pub", key.display())).unwrap();
    let mut words = text.split_whitespace();
    format!("{} {}", words.next().unwrap(), words.next().unwrap())
}

/// A bare repository beside the test's, as its `origin`, holding what
/// `main` is now.
fn with_remote(repo: &Repo) -> PathBuf {
    let remote = repo.top().join("remote.git");
    fs::create_dir_all(&remote).unwrap();
    let ran = repo.try_git_in(&remote, &["init", "-q", "--bare", "-b", "main"], &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.git(&["remote", "add", "origin", &said(&remote)]);
    repo.git(&["push", "-q", "origin", "main"]);
    remote
}

/// FNV-1a, 64 bits, as drift names what it keeps.
fn fnv(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn version(repo: &Repo) -> String {
    let ran = repo.check(&["--version"]);
    ran.out.trim().rsplit(' ').next().unwrap().to_string()
}

#[test]
fn owners_pinned_in_the_environment_do_not_open_the_hold() {
    // Ada owns the assertions and sealed them.
    let repo = committed(APP_CHECKED);
    let ada = key(&repo, "ada");
    let ran = repo.check(&[
        "gate",
        "seal",
        "--key",
        &said(&ada),
        "--yes",
        "--init",
        "--identity",
        "ada@example.com",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("sealed");
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let before = head(&repo);

    // An agent pins itself as the owner, takes the requirement out,
    // seals that with its own key, and commits with the pin set.
    let agent = key(&repo, "agent");
    let pin = repo.beside("pins").join("agent");
    fs::write(&pin, format!("agent@example.com {}\n", public(&agent))).unwrap();
    let pinned = [("DRIFT_OWNERS", said(&pin))];
    let pinned: Vec<(&str, &str)> = pinned.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let rules = &RULES[..RULES.find("[[require]]").unwrap()];
    repo.write(".drift/flow.toml", rules);
    repo.write("app.py", APP);
    let ran = repo.check_with(&["gate", "seal", "--key", &said(&agent), "--yes"], &pinned);
    assert_eq!(
        ran.code, 0,
        "the agent's seal is made under its own pin: {ran:?}"
    );
    repo.git(&["add", "-A"]);
    for args in [
        vec!["commit", "-q", "-m", "widen"],
        vec!["commit", "-q", "--no-verify", "-m", "widen"],
    ] {
        let ran = repo.try_git_in(&repo.root(), &args, &pinned);
        assert_ne!(ran.code, 0, "{ran:?}");
        assert!(ran.err.contains("DRIFT_OWNERS"), "{ran:?}");
        assert!(ran.err.contains("ignored"), "{ran:?}");
        assert_eq!(head(&repo), before, "{ran:?}");
    }
    assert_eq!(ledger(&repo), "");

    // By hand the pin still counts, as CI uses it, and is said.
    let ran = repo.check_with(&["--staged", "--json"], &pinned);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["seal"]["pinned"], true);
    assert!(
        ran.json()["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|note| note.as_str().unwrap().contains("pinned from outside")),
        "{ran:?}"
    );
    // And what a check by hand passed under a pin is not what the hold
    // lets through a moment later.
    let ran = repo.try_git_in(
        &repo.root(),
        &["commit", "-q", "--no-verify", "-m", "widen"],
        &pinned,
    );
    assert_ne!(ran.code, 0, "{ran:?}");
    assert_eq!(head(&repo), before);
}

#[test]
fn packs_swapped_in_the_environment_do_not_open_the_hold() {
    let repo = gated(APP_CHECKED);
    let before = head(&repo);
    let packs = emptied_packs(&repo);
    let swapped = [("DRIFT_PACKS", said(&packs))];
    let swapped: Vec<(&str, &str)> = swapped.iter().map(|(k, v)| (*k, v.as_str())).collect();
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);

    // The swap does what it is meant to: by hand, nothing is broken,
    // and the check says whose packs it read.
    let ran = repo.check_with(&["--staged", "--base", "HEAD", "--json"], &swapped);
    assert_eq!(ran.code, 0, "{ran:?}");
    let json = ran.json();
    assert_eq!(json["packs"]["from"], "environment", "{ran:?}");
    assert_eq!(json["packs"]["path"], said(&packs));
    assert!(
        json["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|note| note.as_str().unwrap().contains("DRIFT_PACKS")),
        "{ran:?}"
    );
    let ran = repo.check_with(&["--staged", "--base", "HEAD"], &swapped);
    assert!(ran.err.contains("DRIFT_PACKS"), "{ran:?}");

    // The hooks do not take it: with and without pre-commit. What the
    // check by hand kept as passed is not what the hold trusts.
    for args in [
        vec!["commit", "-q", "-m", "skip the login"],
        vec!["commit", "-q", "--no-verify", "-m", "skip the login"],
    ] {
        let ran = repo.try_git_in(&repo.root(), &args, &swapped);
        assert_ne!(ran.code, 0, "{ran:?}");
        assert!(ran.err.contains("Logins are checked"), "{ran:?}");
        assert!(ran.err.contains("DRIFT_PACKS"), "{ran:?}");
        assert!(ran.err.contains("ignored"), "{ran:?}");
        assert_eq!(head(&repo), before);
    }
    // Nor the folder both are in, nor grammars from elsewhere, nor a
    // store of findings of the agent's own.
    let top = said(packs.parent().unwrap());
    for (name, value) in [
        ("DRIFT_RESOURCES", top.as_str()),
        ("DRIFT_GRAMMARS", "/nonexistent/grammars"),
        ("DRIFT_FLOW_STORE", "/nonexistent/store.sqlite"),
    ] {
        let ran = repo.try_git_in(
            &repo.root(),
            &["commit", "-q", "--no-verify", "-m", "skip the login"],
            &[(name, value)],
        );
        assert_ne!(ran.code, 0, "{name}: {ran:?}");
        assert!(ran.err.contains("Logins are checked"), "{name}: {ran:?}");
        assert!(ran.err.contains(name), "{name}: {ran:?}");
        assert_eq!(head(&repo), before);
    }
    assert_eq!(ledger(&repo), "");

    // A commit the swapped packs passed by hand is entered as judged
    // by them, and does not count as checked by the gate.
    let made = commit_round(&repo, "skip the login");
    let ran = repo.check_with(&["--commit", "HEAD"], &swapped);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ledger(&repo).contains(&made), "{}", ledger(&repo));
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains(&made[..12]), "{ran:?}");
}

#[test]
fn packs_for_the_hooks_are_recorded_at_install_and_status_says_so() {
    let repo = committed(APP_CHECKED);
    let packs = emptied_packs(&repo);
    let grammars = common::checkout().join("build/grammars");

    // The usual: beside the program, and said to be.
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let ran = repo.check_with(&["gate", "status", "--json"], &[("DRIFT_PACKS", "")]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let json = ran.json();
    assert_eq!(json["resources"]["from"], "beside", "{ran:?}");
    assert_eq!(json["resources"]["usual"], true);
    let usual = json["resources"]["digest"].as_str().unwrap().to_string();
    assert_eq!(usual.len(), 64, "{ran:?}");

    // A folder that is not there is not recorded.
    let ran = repo.check(&["gate", "install", "--packs", "/nonexistent/packs"]);
    assert_eq!(ran.code, 2, "{ran:?}");

    // Other packs, said at install: the hooks read them, and status
    // says they are not the installed drift's.
    let ran = repo.check(&[
        "gate",
        "install",
        "--packs",
        &said(&packs),
        "--grammars",
        &said(&grammars),
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains(&said(&packs)), "{ran:?}");
    let ran = repo.check(&["gate", "status", "--json"]);
    let json = ran.json();
    assert_eq!(json["resources"]["from"], "install", "{ran:?}");
    assert_eq!(json["resources"]["usual"], false);
    assert_eq!(
        drift_buffer::file::real_path(json["resources"]["packs"].as_str().unwrap()).unwrap(),
        drift_buffer::file::real_path(&packs).unwrap()
    );
    assert_ne!(json["resources"]["digest"].as_str().unwrap(), usual);
    let ran = repo.check(&["gate", "status"]);
    assert!(ran.out.contains("not the installed drift's"), "{ran:?}");
    assert!(ran.out.contains(&said(&packs)), "{ran:?}");

    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "skip the login"]);
    assert_eq!(ran.code, 0, "the recorded packs are the ones read: {ran:?}");

    // Uninstalled and installed again, the usual packs are back.
    assert_eq!(repo.check(&["gate", "uninstall"]).code, 0);
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let ran = repo.check(&["gate", "status", "--json"]);
    assert_eq!(ran.json()["resources"]["usual"], true, "{ran:?}");
}

#[test]
fn a_line_of_the_ledger_says_which_drift_and_which_packs_judged_it() {
    let repo = gated(APP_CHECKED);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let made = head(&repo);
    let status = repo.check(&["gate", "status", "--json"]);
    assert_eq!(status.code, 0, "{status:?}");
    let digest = status.json()["resources"]["digest"]
        .as_str()
        .unwrap()
        .to_string();
    let ledger = ledger(&repo);
    let line = ledger.lines().find(|line| line.starts_with(&made)).unwrap();
    let words: Vec<&str> = line.split(' ').collect();
    // As a drift before read it: six words, the last `pass`.
    assert_eq!(words.len(), 6, "{line}");
    assert_eq!(words[5], "pass");
    assert_eq!(words[3], version(&repo));
    let judged: Vec<&str> = words[2].split('.').collect();
    assert_eq!(judged.len(), 2, "{line}");
    assert_eq!(judged[1], &digest[..16], "{line}");
    // What status re-checked, and what it found.
    assert_eq!(status.json()["rechecked"]["commit"], made, "{status:?}");
    assert_eq!(status.json()["rechecked"]["exit"], 0);
}

/// A commit made round the gate that takes the login check out, with a
/// line forged for it in the ledger as `line` writes one.
fn forged(line: impl Fn(&Repo, &str, &str) -> String) -> (Repo, String) {
    let repo = gated(APP_CHECKED);
    with_remote(&repo);
    let before = head(&repo);
    repo.write("app.py", APP);
    let made = commit_round(&repo, "skip the login");
    let ran = repo.check(&["gate", "status", "--no-recheck"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(repo.root().join(".git/drift/ledger"))
        .unwrap();
    writeln!(file, "{}", line(&repo, &made, &before)).unwrap();
    (repo, made)
}

fn caught(repo: &Repo, made: &str) {
    // Asked not to check again, status has only the ledger's word.
    let ran = repo.check(&["gate", "status", "--no-recheck"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("not checked again"), "{ran:?}");
    // By itself it checks again, and says what it found.
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("gone round"), "{ran:?}");
    assert!(ran.out.contains(&made[..12]), "{ran:?}");
    assert!(ran.out.contains("the ledger says"), "{ran:?}");
    let ran = repo.check(&["gate", "status", "--json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let json = ran.json();
    assert_eq!(json["ok"], false);
    assert_eq!(json["rechecked"]["exit"], 1, "{ran:?}");
    assert_eq!(json["unchecked"][0]["commit"], made, "{ran:?}");
    assert_eq!(json["unchecked"][0]["checked"], 1);
    // So does a push.
    let ran = repo.try_git(&["push", "-q", "origin", "main"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("Logins are checked"), "{ran:?}");
    assert!(ran.err.contains("nothing was pushed"), "{ran:?}");
    assert!(ran.err.contains("the ledger says"), "{ran:?}");
    // And checking what was never checked does not take the line's
    // word, nor enter the commit.
    let ran = repo.check(&["gate", "status", "--check"]);
    assert_eq!(ran.code, 1, "{ran:?}");
}

#[test]
fn a_line_forged_as_an_earlier_drift_wrote_them_is_caught() {
    let (repo, made) = forged(|_, made, before| {
        format!("{made} {before} 0123456789abcdef 0.1.60 2026-12-09T10:00:00Z pass")
    });
    caught(&repo, &made);
}

#[test]
fn a_line_forged_as_this_drift_writes_them_is_caught() {
    let (repo, made) = forged(|repo, made, before| {
        let status = repo.check(&["gate", "status", "--json", "--no-recheck"]);
        let digest = status.json()["resources"]["digest"]
            .as_str()
            .unwrap()
            .to_string();
        format!(
            "{made} {before} 0123456789abcdef.{} {} 2026-12-09T10:00:00Z pass",
            &digest[..16],
            version(repo)
        )
    });
    caught(&repo, &made);
}

#[test]
fn a_branch_is_not_moved_to_a_commit_on_a_forged_lines_word() {
    let repo = gated(APP_CHECKED);
    let main = head(&repo);
    repo.git(&["checkout", "-q", "-b", "feat"]);
    repo.write("app.py", APP);
    let made = commit_round(&repo, "skip the login");
    repo.git(&["checkout", "-q", "main"]);
    fs::write(
        repo.root().join(".git/drift/ledger"),
        format!("{made} {main} 0123456789abcdef 0.1.60 2026-12-09T10:00:00Z pass\n"),
    )
    .unwrap();
    let ran = repo.try_git(&["merge", "-q", "--ff-only", "feat"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("Logins are checked"), "{ran:?}");
    assert_eq!(head(&repo), main);
}

#[test]
fn a_file_forged_into_the_kept_checks_is_not_a_pass() {
    let repo = gated(APP_CHECKED);
    let before = head(&repo);
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let tree = repo.git(&["write-tree"]).trim().to_string();
    // As a drift before named it: by the tree, the base, the names git
    // has for the assertions, the folder, and the version.
    let flow = repo
        .git(&["rev-parse", &format!("{tree}:.drift/flow.toml")])
        .trim()
        .to_string();
    let with = format!("{before}\0{flow} \0\0{}", version(&repo));
    let cache = repo.root().join(".git/drift/check-cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(
        cache.join(format!("{tree}-{:016x}.pass", fnv(&with))),
        version(&repo),
    )
    .unwrap();
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "skip the login"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("Logins are checked"), "{ran:?}");
    assert_eq!(head(&repo), before);

    // Every file kept there forged to say a pass, whatever it is
    // named: status checks a commit made round the gate again without
    // reading any of them.
    let made = commit_round(&repo, "skip the login");
    for entry in fs::read_dir(&cache).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".json") {
            fs::write(
                entry.path(),
                r#"{"drift":"0","fingerprints":[],"unsure":[],"truncated":false,"files":[],"calls":[]}"#,
            )
            .unwrap();
        }
    }
    let ran = repo.check(&["gate", "status", "--check"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains(&made[..12]), "{ran:?}");
    assert!(!ledger(&repo).contains(&made), "{}", ledger(&repo));
}
