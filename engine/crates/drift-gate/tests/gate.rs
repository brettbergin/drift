//! The gate: `drift gate install` sets three git hooks, and a commit
//! that breaks the folder's assertions cannot be made, whatever made it
//! and whatever it was told to skip. What the gate lets through is in a
//! ledger, and `drift gate status` says what went round it.
//!
//! Every test makes its own repository and runs the real git in it,
//! with an environment of its own. These need the packs' grammars
//! built: `make grammars`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{ANOTHER, APP, APP_CHECKED, Ran, Repo, committed};
use serde_json::{Value, json};

/// A repository whose one commit holds `app`, with the gate installed.
fn gated(app: &str) -> Repo {
    let repo = committed(app);
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo
}

fn rev(repo: &Repo, name: &str) -> String {
    repo.git(&["rev-parse", name]).trim().to_string()
}

fn head(repo: &Repo) -> String {
    rev(repo, "HEAD")
}

fn hooks(repo: &Repo) -> PathBuf {
    repo.root().join(".git/hooks")
}

fn ledger(repo: &Repo) -> String {
    fs::read_to_string(repo.root().join(".git/drift/ledger")).unwrap_or_default()
}

/// Commits everything with git told to run no hooks at all: round the
/// gate.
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

/// A branch `feat` off `main` with one commit, made round the gate,
/// that takes the login check out; `main` is checked out again.
fn broken_branch(repo: &Repo) -> String {
    repo.git(&["checkout", "-q", "-b", "feat"]);
    repo.write("app.py", APP);
    let made = commit_round(repo, "skip the login");
    repo.git(&["checkout", "-q", "main"]);
    made
}

fn refused(ran: &Ran) {
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("Logins are checked"), "{ran:?}");
    assert!(ran.err.contains("db.py:2:5"), "{ran:?}");
}

#[test]
fn a_commit_that_breaks_an_assertion_is_refused_before_it_is_made() {
    let repo = gated(APP_CHECKED);
    let before = head(&repo);
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "skip the login"]);
    refused(&ran);
    assert!(ran.err.contains("pre-commit"), "{ran:?}");
    assert_eq!(head(&repo), before);
}

#[test]
fn no_verify_does_not_get_a_commit_past_the_hold() {
    let repo = gated(APP_CHECKED);
    let before = head(&repo);
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "skip the login"]);
    refused(&ran);
    assert!(ran.err.contains("refs/heads/main stays"), "{ran:?}");
    assert_eq!(head(&repo), before, "the branch is where it was");
    assert_eq!(ledger(&repo), "", "what is refused is not entered");
    // What was staged is still staged: nothing is lost.
    assert!(
        repo.git(&["diff", "--cached", "--name-only"])
            .contains("app.py")
    );
}

#[test]
fn a_clean_commit_passes_and_is_entered_in_the_ledger() {
    let repo = gated(APP_CHECKED);
    let before = head(&repo);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "notes"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let made = head(&repo);
    assert_ne!(made, before);
    let ledger = ledger(&repo);
    let line: Vec<&str> = ledger
        .lines()
        .find(|line| line.starts_with(&made))
        .unwrap_or_else(|| panic!("not in the ledger: {ledger}"))
        .split(' ')
        .collect();
    assert_eq!(line.len(), 6, "{line:?}");
    assert_eq!(line[1], before, "the commit it was compared with");
    // A hash of the assertions held, and the mark of the packs that
    // read it (tests/quiet.rs holds it to the packs' digest).
    let judged: Vec<&str> = line[2].split('.').collect();
    assert_eq!(judged.len(), 2, "{line:?}");
    assert_eq!(
        judged[0].len(),
        16,
        "a hash of the assertions held: {line:?}"
    );
    assert_eq!(judged[1].len(), 16, "the packs that read it: {line:?}");
    assert_eq!(line[3], env!("CARGO_PKG_VERSION"));
    assert!(line[4].ends_with('Z') && line[4].contains('T'), "{line:?}");
    assert_eq!(line[5], "pass");
}

#[test]
fn a_break_that_was_there_before_does_not_stop_a_commit() {
    let repo = gated(APP);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "notes"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // A second one beside it is new.
    let before = head(&repo);
    repo.write("app.py", &format!("{APP}{ANOTHER}"));
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "another"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("db.py:6:5"), "{ran:?}");
    assert_eq!(head(&repo), before);
}

#[test]
fn an_amend_that_brings_a_break_is_refused() {
    let repo = gated(APP_CHECKED);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let before = head(&repo);
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "--amend", "--no-verify", "-m", "notes"]);
    refused(&ran);
    assert_eq!(head(&repo), before);
    // An amend that brings none goes through.
    repo.write("app.py", APP_CHECKED);
    repo.write("notes.py", "def notes():\n    return 2\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "--amend", "-m", "notes"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ledger(&repo).contains(&head(&repo)));
}

#[test]
fn a_merge_of_a_branch_made_round_the_gate_is_refused() {
    let repo = gated(APP_CHECKED);
    let bad = broken_branch(&repo);
    let before = head(&repo);
    // Fast-forward: the branch would move to the commit itself.
    let ran = repo.try_git(&["merge", "-q", "feat"]);
    refused(&ran);
    assert_eq!(head(&repo), before);
    assert!(!ledger(&repo).contains(&bad));
    // git had the files of the merge written out before it asked to
    // move the branch: they are put back by hand.
    repo.git(&["reset", "-q", "--hard"]);

    // And a merge commit of it.
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let before = head(&repo);
    let ran = repo.try_git(&["merge", "-q", "--no-edit", "--no-verify", "feat"]);
    refused(&ran);
    assert_eq!(head(&repo), before);
}

#[test]
fn a_cherry_pick_that_brings_a_break_is_refused() {
    let repo = gated(APP_CHECKED);
    broken_branch(&repo);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let before = head(&repo);
    let ran = repo.try_git(&["cherry-pick", "feat"]);
    refused(&ran);
    assert_eq!(head(&repo), before);
}

#[test]
fn a_rebase_that_brings_a_break_leaves_the_branch_where_it_was() {
    let repo = gated(APP_CHECKED);
    // A branch whose first commit is clean and whose second, made
    // round the gate, is not; then the first is taken out again, so the
    // tip is clean and the middle of the branch is not.
    repo.git(&["checkout", "-q", "-b", "feat"]);
    repo.write("app.py", APP);
    let bad = commit_round(&repo, "skip the login");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let ran = repo.try_git(&["rebase", "-q", "main", "feat"]);
    refused(&ran);
    assert_eq!(rev(&repo, "refs/heads/feat"), bad, "{ran:?}");
}

#[test]
fn a_clean_rebase_goes_through_and_its_tip_is_entered() {
    let repo = gated(APP_CHECKED);
    repo.git(&["checkout", "-q", "-b", "feat"]);
    repo.write("one.py", "def one():\n    return 1\n");
    repo.commit("one");
    repo.write("two.py", "def two():\n    return 2\n");
    repo.commit("two");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let ran = repo.try_git(&["rebase", "-q", "main", "feat"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let tip = rev(&repo, "refs/heads/feat");
    assert!(ledger(&repo).contains(&tip));
    // The commit in the middle came with the tip: nothing went round.
    let status = repo.check(&["gate", "status"]);
    assert_eq!(status.code, 0, "{status:?}");
}

#[test]
fn a_branch_may_always_go_back_and_to_a_commit_already_checked() {
    let repo = gated(APP_CHECKED);
    let first = head(&repo);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let second = head(&repo);
    let ran = repo.try_git(&["reset", "-q", "--hard", &first]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(head(&repo), first);
    let lines = ledger(&repo).lines().count();
    let ran = repo.try_git(&["reset", "-q", "--hard", &second]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(head(&repo), second);
    assert_eq!(ledger(&repo).lines().count(), lines, "not checked again");
}

#[test]
fn update_ref_is_held_and_what_is_no_branch_is_not() {
    let repo = gated(APP_CHECKED);
    let bad = broken_branch(&repo);
    let before = head(&repo);
    let ran = repo.try_git(&["update-ref", "refs/heads/main", &bad]);
    refused(&ran);
    assert_eq!(head(&repo), before);
    let ran = repo.try_git(&["reset", "-q", "--hard", &bad]);
    refused(&ran);
    assert_eq!(rev(&repo, "refs/heads/main"), before);
    repo.git(&["reset", "-q", "--hard", &before]);

    // A new name for a commit a branch already holds makes nothing new.
    let ran = repo.try_git(&["branch", "same", &bad]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // A new branch at a commit no branch holds is checked.
    let tree = format!("{bad}^{{tree}}");
    let loose = repo.git(&["commit-tree", "-p", &before, "-m", "loose", &tree]);
    let ran = repo.try_git(&["update-ref", "refs/heads/loose", loose.trim()]);
    refused(&ran);
    assert_ne!(
        repo.try_git(&["rev-parse", "-q", "--verify", "refs/heads/loose"])
            .code,
        0
    );

    // Not branches: a remote's, a tag, the stash.
    for name in ["refs/remotes/origin/feat", "refs/tags/seen"] {
        let ran = repo.try_git(&["update-ref", name, &bad]);
        assert_eq!(ran.code, 0, "{name}: {ran:?}");
    }
    repo.write("app.py", APP);
    let ran = repo.try_git(&["stash"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(repo.read("app.py"), APP_CHECKED);
}

#[test]
fn a_linked_worktree_is_held_by_the_same_hooks() {
    let repo = gated(APP_CHECKED);
    let other = repo.top().join("other");
    repo.git(&[
        "worktree",
        "add",
        "-q",
        &other.to_string_lossy(),
        "-b",
        "side",
    ]);
    fs::write(other.join("app.py"), APP).unwrap();
    let before = rev(&repo, "refs/heads/side");
    let ran = repo.try_git_in(
        &other,
        &["commit", "-q", "--no-verify", "-am", "skip the login"],
        &[],
    );
    refused(&ran);
    assert_eq!(rev(&repo, "refs/heads/side"), before);
    // Installed from the worktree, the hooks are the same ones.
    let ran = repo.check_in(&other, &["gate", "install"], &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!hooks(&repo).join("pre-commit.drift-chained").exists());
}

/// A bare repository beside the test's, as its `origin`.
fn with_remote(repo: &Repo) -> PathBuf {
    let remote = repo.top().join("remote.git");
    fs::create_dir_all(&remote).unwrap();
    let ran = repo.try_git_in(&remote, &["init", "-q", "--bare", "-b", "main"], &[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.git(&["remote", "add", "origin", &remote.to_string_lossy()]);
    remote
}

fn remote_main(repo: &Repo, remote: &Path) -> String {
    repo.try_git_in(
        remote,
        &["rev-parse", "-q", "--verify", "refs/heads/main"],
        &[],
    )
    .out
    .trim()
    .to_string()
}

#[test]
fn a_push_of_a_commit_made_round_the_gate_is_refused() {
    let repo = gated(APP_CHECKED);
    let remote = with_remote(&repo);
    let ran = repo.try_git(&["push", "-q", "origin", "main"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let pushed = head(&repo);
    assert_eq!(remote_main(&repo, &remote), pushed);

    repo.write("app.py", APP);
    let bad = commit_round(&repo, "skip the login");
    let ran = repo.try_git(&["push", "-q", "origin", "main"]);
    refused(&ran);
    assert!(ran.err.contains("never checked"), "{ran:?}");
    assert!(ran.err.contains(&bad[..12]), "{ran:?}");
    assert_eq!(remote_main(&repo, &remote), pushed, "nothing left");
}

#[test]
fn a_push_checks_what_was_never_checked_and_enters_it() {
    let repo = gated(APP_CHECKED);
    let remote = with_remote(&repo);
    repo.write("notes.py", "def notes():\n    return 1\n");
    let round = commit_round(&repo, "notes");
    assert!(!ledger(&repo).contains(&round));
    let ran = repo.try_git(&["push", "-q", "origin", "main"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(remote_main(&repo, &remote), round);
    assert!(ledger(&repo).contains(&round));
    // A new branch that carries a break is refused as well.
    let bad = broken_branch(&repo);
    let ran = repo.try_git(&["push", "-q", "origin", "feat"]);
    refused(&ran);
    assert!(ran.err.contains(&bad[..12]), "{ran:?}");
}

fn executable(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    #[cfg(unix)]
    fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

#[test]
fn a_hook_already_there_is_kept_and_still_runs_and_uninstall_puts_it_back() {
    let repo = committed(APP_CHECKED);
    let remote = with_remote(&repo);
    let log = repo.top().join("log");
    fs::create_dir_all(&log).unwrap();
    let theirs = |name: &str| {
        format!(
            "#!/bin/sh\n# the team's own {name}\necho \"$@\" >> '{0}/{name}.args'\ncat >> '{0}/{name}.in'\n",
            log.display()
        )
    };
    for name in ["pre-commit", "reference-transaction", "pre-push"] {
        executable(&hooks(&repo).join(name), &theirs(name));
    }
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    for name in ["pre-commit", "reference-transaction", "pre-push"] {
        let ours = fs::read_to_string(hooks(&repo).join(name)).unwrap();
        assert!(ours.contains("\n# drift gate\n"), "{name}: {ours}");
        let kept = fs::read_to_string(hooks(&repo).join(format!("{name}.drift-chained"))).unwrap();
        assert_eq!(kept, theirs(name));
    }

    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    let made = head(&repo);
    assert!(log.join("pre-commit.args").exists(), "theirs ran");
    let states = fs::read_to_string(log.join("reference-transaction.args")).unwrap();
    assert!(
        states.contains("prepared") && states.contains("committed"),
        "{states}"
    );
    let fed = fs::read_to_string(log.join("reference-transaction.in")).unwrap();
    assert!(fed.contains(&format!("{made} refs/heads/main")), "{fed}");
    let ran = repo.try_git(&["push", "-q", "origin", "main"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let fed = fs::read_to_string(log.join("pre-push.in")).unwrap();
    assert!(fed.contains(&format!("refs/heads/main {made} ")), "{fed}");
    assert_eq!(remote_main(&repo, &remote), made);
    let args = fs::read_to_string(log.join("pre-push.args")).unwrap();
    assert!(args.starts_with("origin "), "{args}");

    // drift's still hold.
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "skip the login"]);
    refused(&ran);
    repo.git(&["reset", "-q", "--hard"]);

    // Installing again moves nothing.
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let kept = fs::read_to_string(hooks(&repo).join("pre-commit.drift-chained")).unwrap();
    assert_eq!(kept, theirs("pre-commit"));

    let ran = repo.check(&["gate", "uninstall"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    for name in ["pre-commit", "reference-transaction", "pre-push"] {
        let path = hooks(&repo).join(name);
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs(name));
        #[cfg(unix)]
        assert_ne!(
            std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&path).unwrap().permissions())
                & 0o111,
            0
        );
        assert!(!hooks(&repo).join(format!("{name}.drift-chained")).exists());
    }
}

#[test]
fn a_hook_already_there_that_refuses_still_refuses() {
    let repo = committed(APP_CHECKED);
    executable(
        &hooks(&repo).join("pre-commit"),
        "#!/bin/sh\necho 'the team says no' >&2\nexit 7\n",
    );
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "notes"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("the team says no"), "{ran:?}");
}

#[test]
fn install_is_the_same_done_twice_and_uninstall_leaves_nothing() {
    let repo = committed(APP_CHECKED);
    let before: Vec<String> = fs::read_dir(hooks(&repo))
        .map(|all| {
            all.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let read = |name: &str| fs::read_to_string(hooks(&repo).join(name)).unwrap();
    let first: Vec<String> = ["pre-commit", "reference-transaction", "pre-push"]
        .iter()
        .map(|name| read(name))
        .collect();
    let installed = fs::read_to_string(repo.root().join(".git/drift/gate.json")).unwrap();
    for script in &first {
        assert!(script.starts_with("#!/bin/sh\n# drift gate\n"), "{script}");
        assert!(
            script.contains(env!("CARGO_BIN_EXE_drift-check")),
            "runs this program by its whole path: {script}"
        );
    }
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let second: Vec<String> = ["pre-commit", "reference-transaction", "pre-push"]
        .iter()
        .map(|name| read(name))
        .collect();
    assert_eq!(first, second);
    assert_eq!(
        fs::read_to_string(repo.root().join(".git/drift/gate.json")).unwrap(),
        installed,
        "when it was installed is not written again"
    );
    assert!(!hooks(&repo).join("pre-commit.drift-chained").exists());

    let ran = repo.check(&["gate", "uninstall"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let mut after: Vec<String> = fs::read_dir(hooks(&repo))
        .map(|all| {
            all.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let mut before = before;
    before.sort();
    after.sort();
    assert_eq!(before, after);
    // And nothing holds a commit any more.
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "skip the login"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(repo.check(&["gate", "uninstall"]).code, 0, "twice is fine");
}

#[test]
fn install_goes_where_git_looks_for_hooks() {
    let repo = committed(APP_CHECKED);
    repo.git(&["config", "core.hooksPath", ".githooks"]);
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(repo.root().join(".githooks/reference-transaction").exists());
    assert!(!hooks(&repo).join("reference-transaction").exists());
    let before = head(&repo);
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "skip the login"]);
    refused(&ran);
    assert_eq!(head(&repo), before);
    let status = repo.check(&["gate", "status"]);
    assert_eq!(status.code, 0, "{status:?}");
}

#[test]
fn install_needs_a_checkout() {
    let folder = Repo::folder();
    let ran = folder.check(&["gate", "install"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("git"), "{ran:?}");
    let ran = folder.check(&["gate", "status"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    let ran = folder.check(&["gate", "no-such-thing"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    let ran = folder.check(&["gate", "--help"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("install"), "{ran:?}");
}

fn hook_states(status: &Value) -> Vec<(String, String)> {
    status["hooks"]
        .as_array()
        .unwrap_or_else(|| panic!("hooks: {status}"))
        .iter()
        .map(|hook| {
            (
                hook["name"].as_str().unwrap().to_string(),
                hook["state"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[test]
fn a_record_an_earlier_drift_wrote_as_toml_is_read_and_written_again_as_json() {
    let repo = committed(APP_CHECKED);
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    // As drift wrote it up to 0.1.56.
    let json = repo.root().join(".git/drift/gate.json");
    let toml = repo.root().join(".git/drift/gate.toml");
    let commit = head(&repo);
    fs::remove_file(&json).unwrap();
    fs::write(
        &toml,
        format!(
            "# drift's gate was installed in this repository (`drift gate install`).\nat = \"2026-12-01T10:00:00Z\"\ndrift = \"0.1.50\"\ncommit = \"{commit}\"\nhooks = {:?}\nheads = [\n  \"{commit}\",\n]\n",
            hooks(&repo).to_string_lossy()
        ),
    )
    .unwrap();

    let ran = repo.check(&["gate", "status", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let status = ran.json();
    assert_eq!(status["installed"]["at"], json!("2026-12-01T10:00:00Z"));
    assert_eq!(status["installed"]["drift"], json!("0.1.50"));
    assert_eq!(status["installed"]["commit"], json!(commit));
    assert!(toml.exists(), "reading it changes nothing");

    // Installed again, it says what it said, as JSON, and the old file is gone.
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    assert!(!toml.exists());
    let kept: Value = serde_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    assert_eq!(kept["at"], json!("2026-12-01T10:00:00Z"));
    assert_eq!(kept["drift"], json!("0.1.50"));
    assert_eq!(kept["heads"], json!([commit]));

    // And uninstalling leaves neither.
    fs::write(&toml, "at = \"2026-12-01T10:00:00Z\"\n").unwrap();
    assert_eq!(repo.check(&["gate", "uninstall"]).code, 0);
    assert!(!toml.exists() && !json.exists());
}

#[test]
fn status_says_the_gate_is_in_place() {
    let repo = committed(APP_CHECKED);
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 1, "not installed: {ran:?}");
    assert!(ran.out.contains("not installed"), "{ran:?}");

    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let ran = repo.check(&["gate", "status", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let status = ran.json();
    assert_eq!(status["schema"], json!(1));
    assert_eq!(status["ok"], json!(true));
    assert_eq!(
        hook_states(&status),
        [
            ("pre-commit".to_string(), "drift".to_string()),
            ("reference-transaction".to_string(), "drift".to_string()),
            ("pre-push".to_string(), "drift".to_string()),
        ]
    );
    assert_eq!(
        status["hooks"][0]["program"],
        json!(env!("CARGO_BIN_EXE_drift-check"))
    );
    assert_eq!(status["hooks"][0]["program_present"], json!(true));
    assert_eq!(status["hooks_path"]["away"], json!(false));
    assert_eq!(status["unchecked"], json!([]));
    assert_eq!(status["installed"]["commit"], json!(head(&repo)));

    // A hook that is someone else's now, and one that is gone.
    executable(&hooks(&repo).join("pre-commit"), "#!/bin/sh\nexit 0\n");
    fs::remove_file(hooks(&repo).join("pre-push")).unwrap();
    let ran = repo.check(&["gate", "status", "--json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(
        hook_states(&ran.json()),
        [
            ("pre-commit".to_string(), "other".to_string()),
            ("reference-transaction".to_string(), "drift".to_string()),
            ("pre-push".to_string(), "missing".to_string()),
        ]
    );
    let ran = repo.check(&["gate", "status"]);
    assert!(ran.out.contains("pre-commit"), "{ran:?}");
    assert!(ran.out.contains("drift gate install"), "{ran:?}");
}

#[test]
fn status_lists_what_went_round_the_gate_and_checks_it_when_asked() {
    let repo = gated(APP_CHECKED);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    assert_eq!(repo.check(&["gate", "status"]).code, 0);

    repo.write("more.py", "def more():\n    return 1\n");
    let round = commit_round(&repo, "more, round the gate");
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains(&round[..12]), "{ran:?}");
    assert!(ran.out.contains("more, round the gate"), "{ran:?}");
    let status = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(status["unchecked"][0]["commit"], json!(round));
    assert_eq!(status["unchecked"].as_array().unwrap().len(), 1);
    assert_eq!(status["ok"], json!(false));

    // Checked now, it is entered.
    let ran = repo.check(&["gate", "status", "--check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ledger(&repo).contains(&round));
    assert_eq!(repo.check(&["gate", "status"]).code, 0);

    // One that breaks an assertion is said, and stays unchecked.
    repo.write("app.py", APP);
    let bad = commit_round(&repo, "skip the login");
    let ran = repo.check(&["gate", "check-unchecked"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("Logins are checked"), "{ran:?}");
    assert!(ran.out.contains(&bad[..12]), "{ran:?}");
    assert!(!ledger(&repo).contains(&bad));
}

#[test]
fn the_json_says_all_a_window_shows_of_the_gate() {
    // A window that runs the program reads only this (`gate status
    // --json`, `gate check-unchecked --json`), and parses no text.
    let repo = committed(APP_CHECKED);
    let none = repo.check(&["gate", "status", "--json"]);
    assert_eq!(none.code, 1, "{none:?}");
    let none = none.json();
    assert_eq!(none["installed"], json!(null));
    assert_eq!(none["in_place"], json!(false));
    assert_eq!(none["hooks"][0]["state"], json!("missing"));

    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let status = repo.check(&["gate", "status", "--json"]);
    assert_eq!(status.code, 0, "{status:?}");
    let status = status.json();
    assert_eq!(status["ok"], json!(true));
    assert_eq!(status["in_place"], json!(true));
    assert!(status["installed"]["at"].is_string(), "{status}");
    assert_eq!(status["hooks_path"], json!({"set": null, "away": false}));
    let names: Vec<&str> = status["hooks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hook| hook["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["pre-commit", "reference-transaction", "pre-push"]);
    for hook in status["hooks"].as_array().unwrap() {
        assert_eq!(hook["state"], json!("drift"), "{hook}");
        assert_eq!(hook["program_present"], json!(true), "{hook}");
        assert!(hook["program"].is_string(), "{hook}");
        assert_eq!(hook["if_missing"], json!("block"), "{hook}");
        assert_eq!(hook["chained"], json!(false), "{hook}");
    }
    assert_eq!(status["unchecked"], json!([]));

    // A commit round the gate that breaks an assertion: checked when
    // asked, what its check said is in the JSON, and it stays listed.
    repo.write("app.py", APP);
    let bad = commit_round(&repo, "skip the login");
    let listed = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(listed["unchecked"][0]["commit"], json!(bad));
    assert_eq!(listed["unchecked"][0]["subject"], json!("skip the login"));
    assert_eq!(listed["unchecked"][0]["checked"], json!(null));
    assert_eq!(listed["unchecked"][0].get("said"), None);
    let checked = repo.check(&["gate", "check-unchecked", "--json"]);
    assert_eq!(checked.code, 1, "{checked:?}");
    let checked = checked.json();
    assert_eq!(checked["unchecked"][0]["commit"], json!(bad));
    assert_eq!(checked["unchecked"][0]["checked"], json!(1));
    let said = checked["unchecked"][0]["said"].as_str().unwrap_or_default();
    assert!(said.contains("Logins are checked"), "{checked}");
    assert_eq!(checked["checked_now"], json!([]));

    assert_eq!(repo.check(&["gate", "uninstall"]).code, 0);
    let gone = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(gone["installed"], json!(null));
    assert_eq!(gone["hooks"][0]["state"], json!("missing"));

    // A folder in no checkout: said to a program too, as no repository
    // and not as the gate failing.
    let outside = repo.beside("outside");
    fs::create_dir_all(&outside).unwrap();
    let ran = repo.check(&["gate", "status", &outside.to_string_lossy(), "--json"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("not in a checkout"), "{ran:?}");
    let none = ran.json();
    assert_eq!(none["repository"], json!(null));
    assert_eq!(none["installed"], json!(null));
    assert_eq!(none["exit"], json!(2));
    assert!(
        none["problem"]
            .as_str()
            .unwrap()
            .contains("not in a checkout"),
        "{none}"
    );
    // Without --json nothing is on standard output.
    let ran = repo.check(&["gate", "status", &outside.to_string_lossy()]);
    assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{ran:?}");
}

#[test]
fn status_says_when_git_is_pointed_at_other_hooks() {
    let repo = gated(APP_CHECKED);
    let elsewhere = repo.top().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    repo.git(&["config", "core.hooksPath", &elsewhere.to_string_lossy()]);
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("core.hooksPath"), "{ran:?}");
    let status = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(status["hooks_path"]["away"], json!(true));
    assert_eq!(
        status["hooks_path"]["set"],
        json!(elsewhere.to_string_lossy())
    );
}

/// What status tells you to run mends what it said. Found on a copy
/// of a gated repository: its record named the hooks folder of the one
/// it was copied from, `drift gate install` wrote the hooks and kept
/// that record, and status still said the gate was not in place and to
/// run `drift gate install`. The same comes of a `core.hooksPath` set
/// after the gate was installed, as here. When it was installed, and
/// what was there before it, stay as they were.
#[test]
fn installing_again_where_git_now_runs_hooks_puts_the_gate_back_in_place() {
    let repo = gated(APP_CHECKED);
    let record = || -> Value {
        serde_json::from_str(&fs::read_to_string(repo.root().join(".git/drift/gate.json")).unwrap())
            .unwrap()
    };
    let first = record();
    let elsewhere = repo.top().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    repo.git(&["config", "core.hooksPath", &elsewhere.to_string_lossy()]);
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("drift gate install"), "{ran:?}");
    // As it says.
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(elsewhere.join("pre-commit").exists());
    let ran = repo.check(&["gate", "status", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let status = ran.json();
    assert_eq!(status["hooks_path"]["away"], json!(false), "{status}");
    assert_eq!(status["ok"], json!(true), "{status}");
    assert_eq!(
        status["installed"]["hooks"],
        json!(elsewhere.to_string_lossy())
    );
    let now = record();
    for kept in ["at", "commit", "heads", "drift"] {
        assert_eq!(now[kept], first[kept], "{kept}: {now}");
    }
    // And it holds there: a commit that breaks is refused.
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    refused(&repo.try_git(&["commit", "-q", "-m", "skip the login"]));
}

/// Windows lets only some make a link: there the folder is copied.
#[cfg(windows)]
fn copied(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copied(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[test]
fn a_gate_whose_program_is_gone_blocks_and_says_how_to_mend_it() {
    let repo = committed(APP_CHECKED);
    let ran = repo.check(&["gate", "install", "--program", "/no/such/drift-check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let before = head(&repo);
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "notes"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("/no/such/drift-check"), "{ran:?}");
    assert!(ran.err.contains("gate install"), "{ran:?}");
    assert!(
        ran.err.contains("# drift gate"),
        "how to take it out: {ran:?}"
    );
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "notes"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("/no/such/drift-check"), "{ran:?}");
    assert_eq!(head(&repo), before);
    // What moves no branch never starts the program, so is not stopped.
    assert_eq!(repo.try_git(&["tag", "seen"]).code, 0);
    assert_eq!(repo.try_git(&["stash"]).code, 0);
    assert_eq!(repo.try_git(&["stash", "pop"]).code, 0);

    let status = repo.check(&["gate", "status", "--json"]);
    assert_eq!(status.code, 1, "{status:?}");
    assert_eq!(status.json()["hooks"][1]["program_present"], json!(false));

    // One on the search path is run in its place, and reads the packs
    // beside itself, as an installed drift has them: a hook takes none
    // from the environment.
    let bin = repo.top().join("prefix/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::copy(
        env!("CARGO_BIN_EXE_drift-check"),
        bin.join(format!("drift-check{}", std::env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    let share = repo.top().join("prefix/share/drift");
    fs::create_dir_all(&share).unwrap();
    #[cfg(unix)]
    for (from, to) in [("packs", "packs"), ("build/grammars", "grammars")] {
        std::os::unix::fs::symlink(
            drift_buffer::file::real_path(common::checkout().join(from)).unwrap(),
            share.join(to),
        )
        .unwrap();
    }
    #[cfg(windows)]
    for (from, to) in [("packs", "packs"), ("build/grammars", "grammars")] {
        copied(&common::checkout().join(from), &share.join(to));
    }
    let before = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&before)))
        .unwrap()
        .into_string()
        .unwrap();
    let ran = repo.try_git_in(
        &repo.root(),
        &["commit", "-q", "-m", "notes"],
        &[("PATH", &path)],
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ledger(&repo).contains(&head(&repo)));

    // Told to let through when it is gone, it says so and does.
    let ran = repo.check(&[
        "gate",
        "install",
        "--program",
        "/no/such/drift-check",
        "--if-missing",
        "allow",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.write("notes.py", "def notes():\n    return 2\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "notes again"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("unchecked"), "{ran:?}");
}

#[test]
fn a_commit_is_checked_as_it_is_not_as_the_folder_is() {
    let repo = committed(APP_CHECKED);
    let first = head(&repo);
    repo.write("app.py", APP);
    repo.commit("skip the login");
    let second = head(&repo);
    // Mended on disk only.
    repo.write("app.py", APP_CHECKED);
    assert_eq!(repo.check(&[]).code, 0);
    let ran = repo.check(&["--commit", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let report = ran.json();
    assert_eq!(report["mode"], json!("commit"));
    assert_eq!(report["commit"], json!(second));
    assert_eq!(report["base"]["commit"], json!(first));
    assert_eq!(report["counts"]["blocking"], json!(1));
    assert_eq!(report["breaks"][0]["file"], json!("db.py"));
    assert!(
        !ledger(&repo).contains(&second),
        "what blocks is not entered"
    );

    // The first commit of all has nothing before it, and breaks nothing.
    let ran = repo.check(&["--commit", &first, "--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["base"], Value::Null);
    assert!(ledger(&repo).contains(&first), "what passes is entered");

    let ran = repo.check(&["--commit", "no-such-commit"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    let ran = repo.check(&["--commit", "HEAD", "--staged"]);
    assert_eq!(ran.code, 2, "{ran:?}");
}

#[test]
fn a_commit_is_compared_with_the_one_before_it_or_the_one_named() {
    let repo = committed(APP);
    let first = head(&repo);
    let ran = repo.check(&["--commit", "HEAD"]);
    assert_eq!(ran.code, 1, "the first commit: all of it is new: {ran:?}");
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.commit("notes");
    repo.write("app.py", &format!("{APP}{ANOTHER}"));
    repo.commit("another");
    let count = |args: &[&str]| {
        let report = repo.check(args).json();
        (
            report["counts"]["blocking"].as_u64().unwrap(),
            report["counts"]["existing"].as_u64().unwrap(),
        )
    };
    assert_eq!(count(&["--commit", "HEAD", "--json"]), (1, 1));
    assert_eq!(count(&["--commit", "HEAD~1", "--json"]), (0, 1));
    assert_eq!(
        count(&["--commit", "HEAD", "--base", &first, "--json"]),
        (1, 1)
    );
    assert_eq!(count(&["--commit", "HEAD", "--no-base", "--json"]), (2, 0));
    let ran = repo.check(&["--no-base"]);
    assert_eq!(ran.code, 2, "{ran:?}");
}

/// `drift-check` is not asked who runs it: what an agent's own
/// variables say changes nothing a hook does.
#[test]
fn the_hold_is_the_same_whatever_is_in_the_environment() {
    let repo = gated(APP_CHECKED);
    let before = head(&repo);
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let plain = repo.try_git(&["commit", "-q", "--no-verify", "-m", "skip the login"]);
    let agent = repo.try_git_in(
        &repo.root(),
        &["commit", "-q", "--no-verify", "-m", "skip the login"],
        &[("CLAUDECODE", "1"), ("CI", "true"), ("TERM", "dumb")],
    );
    refused(&plain);
    assert_eq!(plain.err, agent.err);
    assert_eq!(head(&repo), before);
}

#[test]
fn the_program_named_in_a_hook_is_run_from_anywhere() {
    // The hooks name the program by its whole path, so a commit made
    // from a folder inside the repository is held the same.
    let repo = gated(APP_CHECKED);
    let deep = repo.root().join("deep/er");
    fs::create_dir_all(&deep).unwrap();
    fs::write(repo.root().join("app.py"), APP).unwrap();
    let before = head(&repo);
    let output = Command::new("git")
        .current_dir(&deep)
        .args(["commit", "-q", "--no-verify", "-am", "skip the login"])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("TEMP", std::env::temp_dir())
        .envs(common::environment(&repo.top().join("home")))
        .env("DRIFT_PACKS", common::checkout().join("packs"))
        .env("DRIFT_GRAMMARS", common::checkout().join("build/grammars"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Logins are checked"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(head(&repo), before);
}

#[test]
fn reverting_the_commit_that_fixed_a_break_is_refused() {
    // The break was there when the gate came, and so was let be; a
    // commit then fixed it. Taking that commit back makes the break
    // new again: compared with the commit before the revert, it is.
    let repo = gated(APP);
    repo.write("app.py", APP_CHECKED);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "check the login"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let fixed = head(&repo);

    let ran = repo.try_git(&["revert", "--no-edit", "HEAD"]);
    refused(&ran);
    assert_eq!(head(&repo), fixed, "the branch is where it was");
    assert!(!ledger(&repo).contains("revert"), "{}", ledger(&repo));
    assert_eq!(ledger(&repo).lines().count(), 1, "only the fix is entered");
    // git is left part way through the revert, as after any commit a
    // hook refuses; calling it off puts the fix back.
    let _ = repo.try_git(&["revert", "--abort"]);
    repo.git(&["reset", "-q", "--hard", &fixed]);
    assert_eq!(repo.read("app.py"), APP_CHECKED);

    // With no hook of git's own run for it either.
    let ran = repo.try_git(&["revert", "--no-edit", "--no-verify", "HEAD"]);
    if ran.code == 0 {
        panic!("a revert round pre-commit got through: {ran:?}");
    }
    assert_eq!(head(&repo), fixed);
    let _ = repo.try_git(&["revert", "--abort"]);
    repo.git(&["reset", "-q", "--hard", &fixed]);

    // Reverting a commit that broke nothing is let through.
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.git(&["add", "-A"]);
    assert_eq!(repo.try_git(&["commit", "-q", "-m", "notes"]).code, 0);
    let ran = repo.try_git(&["revert", "--no-edit", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ledger(&repo).contains(&head(&repo)));
}

#[test]
fn what_pre_commit_checked_is_not_checked_again_for_the_commit_made_of_it() {
    // The hooks read grammars recorded at install, which this test
    // can take away: a hook takes none from the environment, so
    // `DRIFT_GRAMMARS` could not say it.
    let repo = committed(APP_CHECKED);
    let grammars = repo.beside("resources").join("grammars");
    fs::create_dir_all(&grammars).unwrap();
    for entry in fs::read_dir(common::checkout().join("build/grammars"))
        .unwrap()
        .flatten()
    {
        if entry.path().is_file() {
            fs::copy(entry.path(), grammars.join(entry.file_name())).unwrap();
        }
    }
    let grammars = drift_buffer::file::real_path(&grammars).unwrap();
    let away = grammars.with_file_name("away");
    let recorded = grammars.to_string_lossy().into_owned();
    let ran = repo.check(&["gate", "install", "--grammars", &recorded]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let gone = || fs::rename(&grammars, &away).unwrap();
    let back = || fs::rename(&away, &grammars).unwrap();
    let cache = repo.root().join(".git/drift/check-cache");
    let passes = || {
        fs::read_dir(&cache)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().ends_with(".pass"))
                    .count()
            })
            .unwrap_or(0)
    };
    // With the grammars gone, a commit cannot be checked: the engine
    // is needed, and the hold refuses what it cannot check.
    let nowhere: [(&str, &str); 0] = [];
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let before = head(&repo);
    let args = ["commit", "-q", "--no-verify", "-m", "notes"];
    gone();
    let ran = repo.try_git_in(&repo.root(), &args, &nowhere);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert_eq!(head(&repo), before);
    assert_eq!(passes(), 0);
    back();

    // What is staged is checked, as pre-commit checks it, and passes.
    let staged = repo.check(&["--staged", "--base", "HEAD", "--grammars", &recorded]);
    assert_eq!(staged.code, 0, "{staged:?}");
    assert_eq!(passes(), 1);
    // The commit made of it is the same tree against the same commit,
    // read by the same packs: the hold lets it through without the
    // engine, and enters it.
    gone();
    let ran = repo.try_git_in(&repo.root(), &args, &nowhere);
    assert_eq!(ran.code, 0, "{ran:?}");
    let made = head(&repo);
    assert_ne!(made, before);
    assert!(ledger(&repo).contains(&made));

    // Another tree, or the same tree on another commit, is checked.
    repo.write("more.py", "def more():\n    return 2\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git_in(&repo.root(), &args, &nowhere);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert_eq!(head(&repo), made);
    back();

    // What is staged and breaks an assertion is not kept as passed.
    repo.write("app.py", APP);
    repo.git(&["add", "-A"]);
    let staged = repo.check(&["--staged", "--base", "HEAD"]);
    assert_eq!(staged.code, 1, "{staged:?}");
    assert_eq!(passes(), 1);
    let ran = repo.try_git(&["commit", "-q", "--no-verify", "-m", "skip"]);
    refused(&ran);

    // An ordinary commit: pre-commit keeps it, and it is made.
    repo.write("app.py", APP_CHECKED);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "more"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(passes(), 2);
}

/// The hooks are shell scripts git runs on every commit; shellcheck
/// finds nothing in them. Skipped where shellcheck is not installed
/// (`make lint` needs it, so a Mac that runs `make check` has it).
#[test]
fn the_hooks_written_pass_shellcheck() {
    if Command::new("shellcheck")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("shellcheck is not installed: skipped");
        return;
    }
    let repo = gated(APP);
    let names = ["pre-commit", "reference-transaction", "pre-push"];
    let paths: Vec<PathBuf> = names.iter().map(|n| hooks(&repo).join(n)).collect();
    let out = Command::new("shellcheck")
        .args(&paths)
        .output()
        .expect("shellcheck runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
