//! `drift check`: the folder's assertions held as the editor holds
//! them, against the working tree, what is staged, or what is new
//! since a commit, with what a person accepted let through.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use common::{ANOTHER, APP, APP_CHECKED, AUTH, DB, RULES, Repo, committed};
use serde_json::{Value, json};

#[path = "../../drift-flow/tests/schemas/check.rs"]
mod sarif_schema;

/// The breaks a JSON report lists, as `requirement at file:line status`.
fn breaks(report: &Value) -> Vec<String> {
    report["breaks"]
        .as_array()
        .unwrap_or_else(|| panic!("breaks: {report}"))
        .iter()
        .map(|broken| {
            format!(
                "{} at {}:{} {}",
                broken["requirement"].as_str().unwrap(),
                broken["file"].as_str().unwrap(),
                broken["line"],
                broken["status"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn a_break_in_the_working_tree_blocks_and_says_where() {
    let repo = committed(APP);
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("Logins are checked"), "{ran:?}");
    assert!(ran.out.contains("db.py:2:5"), "{ran:?}");
    assert!(ran.out.contains("call require_login first"), "{ran:?}");
}

#[test]
fn nothing_broken_is_exit_zero() {
    let repo = committed(APP_CHECKED);
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn a_folder_that_asserts_nothing_passes_and_says_so() {
    let repo = Repo::new();
    repo.write("app.py", APP);
    repo.write("db.py", DB);
    repo.commit("first");
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("no assertions"), "{ran:?}");
    let report = repo.check(&["--format", "json"]).json();
    assert_eq!(report["requirements"], json!([]));
    assert_eq!(report["exit"], json!(0));
}

#[test]
fn a_folder_outside_any_repository_is_checked_where_it_is() {
    let repo = Repo::folder();
    repo.write("app.py", APP);
    repo.write("db.py", DB);
    repo.write("auth.py", AUTH);
    repo.write(".drift/flow.toml", RULES);
    assert_eq!(repo.check(&[]).code, 1);
    // What needs git says it does.
    let ran = repo.check(&["--staged"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("git"), "{ran:?}");
}

#[test]
fn a_subfolder_is_checked_from_the_top_of_its_repository_unless_named() {
    let repo = committed(APP);
    std::fs::create_dir_all(repo.root().join("deep/er")).unwrap();
    let ran = repo.check_in(&repo.root().join("deep/er"), &[], &[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let named = repo.check(&["deep"]);
    assert_eq!(named.code, 0, "{named:?}");
}

#[test]
fn what_cannot_be_read_is_exit_two() {
    let repo = committed(APP);
    repo.write(".drift/flow.toml", "[[require]]\nname = \n");
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains(".drift/flow.toml"), "{ran:?}");

    let repo = committed(APP);
    repo.write(".drift/accepted.toml", "[[accepted]]\nfingerprint = 3\n");
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains(".drift/accepted.toml"), "{ran:?}");

    let ran = repo.check(&["--no-such-flag"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    let ran = repo.check(&["--format", "poetry"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    let ran = repo.check(&["no/such/folder"]);
    assert_eq!(ran.code, 2, "{ran:?}");
}

#[test]
fn grammars_that_are_not_there_are_said_and_exit_two() {
    let repo = committed(APP);
    let ran = repo.check(&["--grammars", "/no/such/grammars"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("grammars"), "{ran:?}");
    let ran = repo.check_with(&[], &[("DRIFT_GRAMMARS", "/no/such/grammars")]);
    assert_eq!(ran.code, 2, "{ran:?}");
}

#[test]
fn staged_is_what_will_be_committed_not_what_is_on_disk() {
    let repo = committed(APP_CHECKED);
    // Broken on disk, not staged.
    repo.write("app.py", APP);
    assert_eq!(repo.check(&[]).code, 1);
    let staged = repo.check(&["--staged"]);
    assert_eq!(staged.code, 0, "{staged:?}");

    // Staged broken, then mended on disk only.
    repo.git(&["add", "app.py"]);
    repo.write("app.py", APP_CHECKED);
    assert_eq!(repo.check(&[]).code, 0);
    let staged = repo.check(&["--staged", "--format", "json"]);
    assert_eq!(staged.code, 1, "{staged:?}");
    let report = staged.json();
    assert_eq!(report["mode"], json!("staged"));
    assert_eq!(
        breaks(&report),
        ["Logins are checked at db.py:2 blocking"],
        "paths are the repository's, not the scratch folder's"
    );
    assert!(!staged.out.contains("drift-check-"), "{staged:?}");
}

#[test]
fn a_file_not_yet_added_is_not_part_of_what_is_staged() {
    let repo = committed(APP_CHECKED);
    repo.write("other.py", &format!("{APP}{ANOTHER}"));
    assert_eq!(repo.check(&[]).code, 1);
    assert_eq!(repo.check(&["--staged"]).code, 0);
}

#[test]
fn base_reports_only_what_is_new() {
    let repo = committed(APP);
    // Broken at the commit, and still: not new.
    let ran = repo.check(&["--base", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        breaks(&ran.json()),
        ["Logins are checked at db.py:2 existing"]
    );
    // A second way past the check is.
    repo.write("app.py", &format!("{APP}{ANOTHER}"));
    let ran = repo.check(&["--base", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let report = ran.json();
    let mut found = breaks(&report);
    found.sort();
    assert_eq!(
        found,
        [
            "Logins are checked at db.py:2 existing",
            "Logins are checked at db.py:6 blocking"
        ]
    );
    assert_eq!(report["counts"]["blocking"], json!(1));
    assert_eq!(report["counts"]["existing"], json!(1));
    assert!(
        report["base"]["commit"]
            .as_str()
            .is_some_and(|c| c.len() == 40)
    );
    // And staged against the commit, as a hook runs it.
    repo.git(&["add", "app.py"]);
    let ran = repo.check(&["--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
}

#[test]
fn lines_that_moved_are_not_new() {
    let repo = committed(APP);
    repo.write(
        "app.py",
        &APP.replace("import db\n", "import db\nimport os\n\n# A note.\n\n"),
    );
    repo.write("db.py", &format!("import sqlite3\n\n\n{DB}"));
    let ran = repo.check(&["--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn a_new_assertion_does_not_make_what_already_broke_it_new() {
    let repo = Repo::new();
    repo.write("app.py", APP);
    repo.write("db.py", DB);
    repo.write("auth.py", AUTH);
    repo.commit("before any assertion");
    repo.write(".drift/flow.toml", RULES);
    let ran = repo.check(&["--base", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        breaks(&ran.json()),
        ["Logins are checked at db.py:2 existing"]
    );
    // Without a base it is broken all the same.
    assert_eq!(repo.check(&[]).code, 1);
}

#[test]
fn a_branch_is_compared_from_where_it_left() {
    let repo = committed(APP);
    repo.git(&["checkout", "-q", "-b", "feature"]);
    repo.write("README", "a feature\n");
    repo.commit("feature work");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("app.py", APP_CHECKED);
    repo.commit("mended on main");
    repo.git(&["checkout", "-q", "feature"]);
    // Main mended it since the feature left; that is not the feature's.
    let ran = repo.check(&["--base", "main"]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn the_first_commit_has_nothing_before_it() {
    let repo = Repo::new();
    repo.write("app.py", APP);
    repo.write("db.py", DB);
    repo.write("auth.py", AUTH);
    repo.write(".drift/flow.toml", RULES);
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let ran = repo.check(&["--base", "nonsense"]);
    assert_eq!(ran.code, 2, "{ran:?}");
}

#[test]
fn what_the_base_found_is_kept_for_the_next_check() {
    let repo = committed(APP);
    let first = repo.check(&["--base", "HEAD", "--verbose"]);
    assert_eq!(first.code, 0, "{first:?}");
    let git_dir = repo.root().join(".git/drift/check-cache");
    let kept: Vec<_> = std::fs::read_dir(&git_dir)
        .unwrap_or_else(|why| panic!("{git_dir:?}: {why}"))
        .collect();
    assert_eq!(kept.len(), 1);
    let second = repo.check(&["--base", "HEAD", "--verbose"]);
    assert_eq!(second.code, 0, "{second:?}");
    assert!(second.err.contains("base: kept"), "{second:?}");
    assert!(second.err.contains("ms"), "timings: {second:?}");
    // Other assertions are another entry.
    repo.write(
        ".drift/flow.toml",
        &RULES.replace("call require_login first", "log in first"),
    );
    let third = repo.check(&["--base", "HEAD", "--verbose"]);
    assert!(!third.err.contains("base: kept"), "{third:?}");
}

#[test]
fn an_accepted_break_does_not_block_and_is_counted() {
    let repo = committed(APP);
    let report = repo.check(&["--format", "json"]).json();
    let fingerprint = report["breaks"][0]["fingerprint"]
        .as_str()
        .expect("a fingerprint")
        .to_string();
    assert_eq!(fingerprint.len(), 16, "{fingerprint}");
    repo.write(
        ".drift/accepted.toml",
        &format!(
            "# Breaks the owner let through.\n\n[[accepted]]\nfingerprint = \"{fingerprint}\"\n\
             requirement = \"Logins are checked\"\nby = \"Ada\"\nat = 2026-01-02T03:04:05Z\n\
             why = \"search is public\"\nwhere = \"db.py:2\"\n"
        ),
    );
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("1 accepted"), "{ran:?}");
    let report = repo.check(&["--format", "json"]).json();
    assert_eq!(breaks(&report), ["Logins are checked at db.py:2 accepted"]);
    assert_eq!(report["breaks"][0]["accepted"]["by"], json!("Ada"));
    assert_eq!(
        report["breaks"][0]["accepted"]["why"],
        json!("search is public")
    );
    assert_eq!(report["counts"]["accepted"], json!(1));
    // A second break is not accepted with it.
    repo.write("app.py", &format!("{APP}{ANOTHER}"));
    assert_eq!(repo.check(&[]).code, 1);
}

#[test]
fn text_says_what_to_fix_and_how_step_by_step() {
    let repo = committed(APP);
    let ran = repo.check(&["--format", "text"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let out = &ran.out;
    for said in [
        "Logins are checked",
        "call require_login first",
        "db.py:2:5",
        "app.py:8:9",
        "q = request.args.get('q')",
        "return db.run_query(q)",
        "cursor.execute(q)",
        "use require_login, defined at auth.py:1",
        "Fingerprint: ",
        "the owner's to change",
    ] {
        assert!(out.contains(said), "{said:?} in {ran:?}");
    }
    // The steps are in order.
    let source = out.find("q = request.args.get('q')").unwrap();
    let hop = out.find("return db.run_query(q)").unwrap();
    let sink = out.find("cursor.execute(q)").unwrap();
    assert!(source < hop && hop < sink, "{ran:?}");
}

#[test]
fn the_text_is_the_same_whoever_runs_it() {
    let repo = committed(APP);
    let plain = repo.check(&[]);
    assert_eq!(plain.code, 1, "{plain:?}");
    // Text is what is said when no format is asked for.
    assert_eq!(plain.out, repo.check(&["--format", "text"]).out);
    // What an agent's program sets in its environment changes nothing:
    // the gate does not look at who runs it.
    for var in ["CLAUDECODE", "DRIFT_AGENT", "CURSOR_AGENT", "CODEX_SANDBOX"] {
        let ran = repo.check_with(&[], &[(var, "1")]);
        assert_eq!(ran.code, 1, "{ran:?}");
        assert_eq!(ran.out, plain.out, "{var}");
    }
    // There is no format for one kind of reader.
    let ran = repo.check(&["--format", "agent"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert_eq!(repo.check(&["--agent"]).code, 2);
}

/// One module that may call a cipher, and one that does anyway.
const CRYPTO: &str = "\
from cryptography.fernet import Fernet


def encrypt(key, data):
    return Fernet(key).encrypt(data)
";
const BILLING: &str = "\
from cryptography.fernet import Fernet


def export(key, rows):
    return Fernet(key).encrypt(rows)
";
const ONLY_RULES: &str = r#"
[[require]]
name = "One way to encrypt"
calls = "cipher"
only_in = ["app/security/crypto.py", "app/legacy.py::seal"]
"#;

fn only_here() -> Repo {
    let repo = Repo::new();
    repo.write("app/security/crypto.py", CRYPTO);
    repo.write(".drift/flow.toml", ONLY_RULES);
    repo.commit("first");
    repo
}

#[test]
fn a_call_made_where_it_may_not_be_blocks_and_says_where_it_may() {
    let repo = only_here();
    assert_eq!(repo.check(&[]).code, 0);
    repo.write("app/billing/export.py", BILLING);
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    for said in [
        "Assertion \"One way to encrypt\" is broken at app/billing/export.py:5:12",
        "The call: Fernet, one of the calls of \"cipher\"",
        "Allowed only in: app/security/crypto.py, app/legacy.py::seal",
        "return Fernet(key).encrypt(rows)",
        "Fingerprint: ",
    ] {
        assert!(ran.out.contains(said), "{said:?} in {ran:?}");
    }
    // It is a call, not a path: nothing is said of one.
    assert!(!ran.out.contains("step by step"), "{ran:?}");

    let report = repo.check(&["--format", "json"]).json();
    assert_eq!(report["exit"], json!(1));
    assert_eq!(
        report["requirements"],
        json!([{"name": "One way to encrypt", "from": "", "to": "", "through": null,
                "message": null, "broken": 1, "calls": "cipher",
                "only_in": ["app/security/crypto.py", "app/legacy.py::seal"]}])
    );
    let broken = &report["breaks"][0];
    assert_eq!(broken["status"], json!("blocking"));
    assert_eq!(
        broken["only_here"],
        // `shown` is what is called as it is said: the same here.
        json!({"calls": "cipher", "callee": "Fernet", "shown": "Fernet",
               "only_in": ["app/security/crypto.py", "app/legacy.py::seal"]})
    );
    // One place, not a path with the call at both ends.
    let steps = broken["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 1, "{broken}");
    assert_eq!(steps[0]["kind"], json!("site"));
    assert_eq!(steps[0]["to"], json!("Fernet"));
    assert_eq!(steps[0]["code"], json!("return Fernet(key).encrypt(rows)"));
    // The fingerprint is the engine's, and lines moving leave it.
    let fingerprint = broken["fingerprint"].as_str().unwrap().to_string();
    assert_eq!(fingerprint.len(), 16);
    repo.write("app/billing/export.py", &format!("import os\n\n{BILLING}"));
    let moved = repo.check(&["--format", "json"]).json();
    assert_eq!(moved["breaks"][0]["line"], json!(7));
    assert_eq!(moved["breaks"][0]["fingerprint"], json!(fingerprint));

    let log = repo.check(&["--format", "sarif"]).json();
    assert_eq!(sarif_schema::problems(&log), Vec::<String>::new());
    let result = &log["runs"][0]["results"][0];
    assert_eq!(result["level"], json!("error"));
    assert_eq!(result["properties"]["callee"], json!("Fernet"));
    assert_eq!(result["properties"]["calls"], json!("cipher"));
    assert_eq!(
        result["properties"]["only_in"],
        json!(["app/security/crypto.py", "app/legacy.py::seal"])
    );
    assert!(
        result["message"]["text"]
            .as_str()
            .unwrap()
            .contains("outside app/security/crypto.py"),
        "{result}"
    );
    assert_eq!(
        result["codeFlows"][0]["threadFlows"][0]["locations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Accepted, or there before, it does not block, as any break.
    assert_eq!(repo.check(&["--base", "HEAD"]).code, 1);
    repo.commit("billing");
    assert_eq!(repo.check(&["--base", "HEAD"]).code, 0);
    // With words of its own, where it may be made is still said.
    repo.write(
        ".drift/flow.toml",
        &format!("{ONLY_RULES}message = \"use app.security.crypto.encrypt\"\n"),
    );
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out
            .contains("Its message: use app.security.crypto.encrypt"),
        "{ran:?}"
    );
    assert!(
        ran.out.contains("Allowed only in: app/security/crypto.py"),
        "{ran:?}"
    );
    let log = repo.check(&["--sarif"]).json();
    assert!(
        log["runs"][0]["results"][0]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("allowed only in app/security/crypto.py, app/legacy.py::seal"),
        "{log}"
    );
}

/// Every write to the datastore is to be handed what encrypt made.
const SEALED_RULES: &str = r#"
[[sink]]
name = "Datastore"
kind = "datastore"
symbols = ["*.save"]

[[mark]]
name = "Encryption"
kind = "encrypt"
symbols = ["*.encrypt"]

[[require]]
name = "Encrypted"
to = "datastore"
through = "encrypt"
by = "value"
"#;
const SEALED: &str = "\
from flask import request

from app import crypto


def create():
    row = request.form
    db.save(crypto.encrypt(row))
";
/// A write of something else, with encrypt called above it all the same.
const UNSEALED: &str = "

def update():
    row = request.form
    crypto.encrypt(other)
    db.save(row)
";
/// A write of what drift cannot tell of: a field of an object.
const UNSURE: &str = "

class Cache:
    def flush(self):
        db.save(self.pending)
";

fn sealed(app: &str) -> Repo {
    let repo = Repo::new();
    repo.write("app.py", app);
    repo.write(".drift/flow.toml", SEALED_RULES);
    repo.commit("first");
    repo
}

#[test]
fn a_write_not_handed_what_the_mark_made_blocks() {
    let repo = sealed(SEALED);
    assert_eq!(repo.check(&[]).code, 0);
    repo.write("app.py", &format!("{SEALED}{UNSEALED}"));
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    for said in [
        "Assertion \"Encrypted\" is broken at app.py:14:5",
        "handed here from app.py:12, not as what encrypt made",
        "By value",
        "row = request.form",
        "db.save(row)",
    ] {
        assert!(ran.out.contains(said), "{said:?} in {ran:?}");
    }
    let ran = repo.check(&["--format", "json", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let report = ran.json();
    assert_eq!(breaks(&report), ["Encrypted at app.py:14 blocking"]);
    assert_eq!(
        report["requirements"],
        json!([{"name": "Encrypted", "from": "", "to": "datastore", "through": "encrypt",
                "message": null, "broken": 1, "by": "value"}])
    );
    let broken = &report["breaks"][0];
    assert_eq!(broken["by"], json!("value"));
    assert_eq!(broken["uncertain"], json!(false));
    assert_eq!(broken["only_here"], Value::Null);
    assert_eq!(broken["fingerprint"].as_str().unwrap().len(), 16);
    // It has no source: the way starts where what is handed is from.
    let kinds: Vec<&str> = broken["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["origin", "sink"]);
    assert_eq!(report["not_sure"], json!([]));
    assert_eq!(report["counts"]["not_sure"], json!(0));
}

#[test]
fn what_drift_could_not_tell_of_does_not_block_and_is_said_apart() {
    let repo = sealed(&format!("{SEALED}{UNSURE}"));
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("Not sure"), "{ran:?}");
    assert!(
        ran.out
            .contains("app.py:13:9: Encrypted: drift cannot tell whether what is handed here"),
        "{ran:?}"
    );
    assert!(ran.out.contains("nothing new is broken"), "{ran:?}");
    assert!(ran.out.contains("1 not sure"), "{ran:?}");
    assert!(!ran.out.contains("is broken at"), "{ran:?}");
    // Strict is about a check cut short, not about this.
    assert_eq!(repo.check(&["--strict"]).code, 0);
    assert_eq!(repo.check(&["--base", "HEAD"]).code, 0);

    let ran = repo.check(&["--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report = ran.json();
    assert_eq!(report["exit"], json!(0));
    assert_eq!(report["breaks"], json!([]));
    assert_eq!(
        report["counts"],
        json!({"broken": 0, "reported": 0, "blocking": 0, "existing": 0, "accepted": 0,
               "not_sure": 1, "not_confirmed": 0})
    );
    assert_eq!(report["requirements"][0]["broken"], json!(0));
    assert_eq!(report["requirements"][0]["uncertain"], json!(1));
    let unsure = &report["not_sure"][0];
    assert_eq!(unsure["status"], json!("not_sure"));
    assert_eq!(unsure["uncertain"], json!(true));
    assert_eq!(
        (unsure["file"].clone(), unsure["line"].clone()),
        (json!("app.py"), json!(13))
    );

    let ran = repo.check(&["--format", "sarif", "--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let log = ran.json();
    assert_eq!(sarif_schema::problems(&log), Vec::<String>::new());
    let results = log["runs"][0]["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["level"], json!("note"));
    assert_eq!(results[0]["properties"]["status"], json!("not_sure"));
    assert_eq!(results[0]["baselineState"], json!("unchanged"));

    // Beside a break drift is sure of, only that one blocks; and what
    // was not sure before and is broken now is new.
    repo.write("app.py", &format!("{SEALED}{UNSURE}{UNSEALED}"));
    let ran = repo.check(&["--format", "json", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let report = ran.json();
    assert_eq!(breaks(&report), ["Encrypted at app.py:19 blocking"]);
    assert_eq!(report["counts"]["blocking"], json!(1));
    assert_eq!(report["counts"]["not_sure"], json!(1));
    let text = repo.check(&[]);
    assert_eq!(text.code, 1, "{text:?}");
    assert!(text.out.contains("drift check: 1 break of"), "{text:?}");
    assert!(text.out.contains("Not sure"), "{text:?}");
}

/// Another write of what drift cannot tell of, in another class.
const UNSURE_TOO: &str = "

class Queue:
    def drain(self):
        db.save(self.waiting)
";

/// Against a base, what the change brings is said, and what was there
/// before is counted, not listed: `--all` lists it, and a check with no
/// base lists everything.
#[test]
fn a_check_against_a_base_lists_only_what_the_change_brings_unless_asked_for_all() {
    let repo = sealed(&format!("{SEALED}{UNSURE}"));
    repo.write("app.py", &format!("{SEALED}{UNSURE}{UNSURE_TOO}"));
    let ran = repo.check(&["--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("app.py:18:9: Encrypted"), "{ran:?}");
    assert!(!ran.out.contains("app.py:13:9"), "{ran:?}");
    assert!(
        ran.out
            .contains("1 not sure from before this change, not listed (--all lists them)"),
        "{ran:?}"
    );
    for args in [&["--base", "HEAD", "--all"][..], &[][..]] {
        let ran = repo.check(args);
        assert_eq!(ran.code, 0, "{ran:?}");
        assert!(ran.out.contains("app.py:18:9: Encrypted"), "{ran:?}");
        assert!(ran.out.contains("app.py:13:9: Encrypted"), "{ran:?}");
        assert!(!ran.out.contains("not listed"), "{ran:?}");
    }
}

/// A second write drift cannot tell of, in a function that has one
/// already, is a second break and new in the change: what is not sure
/// is known by its turn among such writes in its function, as a call
/// of Only Here is.
#[test]
fn a_second_unsure_write_in_one_function_is_new() {
    let repo = sealed(&format!("{SEALED}{UNSURE}"));
    let twice = UNSURE.replace(
        "        db.save(self.pending)\n",
        "        db.save(self.pending)\n        db.save(self.later)\n",
    );
    repo.write("app.py", &format!("{SEALED}{twice}"));
    let ran = repo.check(&["--format", "json", "--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report = ran.json();
    assert_eq!(report["counts"]["not_sure"], json!(2), "{report}");
    let ran = repo.check(&["--base", "HEAD"]);
    assert!(ran.out.contains("app.py:14:9: Encrypted"), "{ran:?}");
    assert!(!ran.out.contains("app.py:13:9"), "{ran:?}");
    assert!(
        ran.out
            .contains("1 not sure from before this change, not listed (--all lists them)"),
        "{ran:?}"
    );
}

/// The hook says what the change brings that drift is not sure of,
/// when it lets a commit through, and only that, with a line that
/// sums it up; when it refuses, the breaks in full and of what is not
/// sure only what is new, with a count of the rest.
#[test]
fn the_hook_says_what_is_new_and_not_sure_on_a_pass_and_on_a_refusal() {
    let repo = sealed(&format!("{SEALED}{UNSURE}"));
    let ran = repo.check(&["gate", "install"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // Nothing new: one line.
    repo.write("notes.py", "def notes():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "notes"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.err.contains("app.py:13:9"), "{ran:?}");
    assert_eq!(
        ran.err
            .lines()
            .filter(|line| line.contains("drift gate (pre-commit): passed"))
            .count(),
        1,
        "{ran:?}"
    );
    // A new one: said, and the commit goes in.
    repo.write("app.py", &format!("{SEALED}{UNSURE}{UNSURE_TOO}"));
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "queue"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("app.py:18:9: Encrypted"), "{ran:?}");
    assert!(!ran.err.contains("app.py:13:9"), "{ran:?}");
    assert!(
        ran.err
            .contains("drift gate (pre-commit): passed; 1 not sure in this change"),
        "{ran:?}"
    );
    // Refused: the break, and of what is not sure only what is new.
    let more = UNSURE_TOO
        .replace("Queue", "Spool")
        .replace("waiting", "spooled");
    repo.write("spool.py", &more);
    repo.write("app.py", &format!("{SEALED}{UNSURE}{UNSURE_TOO}{UNSEALED}"));
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "update"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains("Assertion \"Encrypted\" is broken at"),
        "{ran:?}"
    );
    assert!(ran.err.contains("spool.py:5:9: Encrypted"), "{ran:?}");
    assert!(!ran.err.contains("app.py:13:9"), "{ran:?}");
    assert!(!ran.err.contains("app.py:18:9"), "{ran:?}");
    assert!(
        ran.err
            .contains("2 not sure from before this change, not listed (--all lists them)"),
        "{ran:?}"
    );
}

#[test]
fn json_has_a_stable_shape() {
    let repo = committed(APP);
    let ran = repo.check(&["--format", "json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let report = ran.json();
    assert_eq!(report["schema"], json!(1));
    assert_eq!(report["drift"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(report["mode"], json!("worktree"));
    assert_eq!(report["base"], Value::Null);
    assert_eq!(report["truncated"], json!(false));
    assert_eq!(report["exit"], json!(1));
    assert_eq!(
        report["requirements"],
        json!([{"name": "Logins are checked", "from": "request", "to": "sql",
                "through": "auth", "message": "call require_login first", "broken": 1}])
    );
    assert_eq!(
        report["counts"],
        json!({"broken": 1, "reported": 1, "blocking": 1, "existing": 0, "accepted": 0,
               "not_sure": 0, "not_confirmed": 0})
    );
    let broken = &report["breaks"][0];
    assert_eq!(broken["requirement"], json!("Logins are checked"));
    assert_eq!(broken["message"], json!("call require_login first"));
    assert_eq!(broken["file"], json!("db.py"));
    assert_eq!(
        (broken["line"].clone(), broken["column"].clone()),
        (json!(2), json!(5))
    );
    assert_eq!(
        broken["sanctioned"],
        json!({"name": "require_login", "mark": "Login check", "file": "auth.py", "line": 1})
    );
    let steps: Vec<(String, String, u64, String)> = broken["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            (
                step["kind"].as_str().unwrap().to_string(),
                step["file"].as_str().unwrap().to_string(),
                step["line"].as_u64().unwrap(),
                step["code"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        steps,
        [
            (
                "source".into(),
                "app.py".into(),
                8,
                "q = request.args.get('q')".into()
            ),
            (
                "calls".into(),
                "app.py".into(),
                9,
                "return db.run_query(q)".into()
            ),
            ("sink".into(), "db.py".into(), 2, "cursor.execute(q)".into()),
        ]
    );
}

#[test]
fn sarif_is_sarif_as_the_schema_has_it() {
    let repo = committed(APP);
    repo.write("app.py", &format!("{APP}{ANOTHER}"));
    let ran = repo.check(&["--format", "sarif", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let log = ran.json();
    assert_eq!(sarif_schema::problems(&log), Vec::<String>::new());
    let results = log["runs"][0]["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert!(
        results
            .iter()
            .all(|r| r["ruleId"] == json!("Logins are checked"))
    );
    let states: Vec<&str> = results
        .iter()
        .map(|r| r["baselineState"].as_str().unwrap())
        .collect();
    assert!(
        states.contains(&"new") && states.contains(&"unchanged"),
        "{log}"
    );
    assert!(results.iter().all(|r| {
        r["codeFlows"][0]["threadFlows"][0]["locations"]
            .as_array()
            .is_some_and(|steps| steps.len() == 3)
    }));
    // Where the files are, as an address on any system.
    let root = log["runs"][0]["originalUriBaseIds"]["SRCROOT"]["uri"]
        .as_str()
        .unwrap();
    assert!(
        root.starts_with("file:///") && root.ends_with("/repo/") && !root.contains("%5C"),
        "{root}"
    );
    // --sarif and --json are the same as --format.
    assert_eq!(repo.check(&["--sarif", "--base", "HEAD"]).json(), log);
    repo.check(&["--json"]).json();
}

#[test]
fn files_name_what_is_in_a_folder_of_the_folder() {
    let repo = Repo::new();
    repo.write("app/web/app.py", APP);
    repo.write("app/web/db.py", common::DB);
    repo.write("app/web/auth.py", common::AUTH);
    repo.write("other.py", "x = 1\n");
    repo.write(
        ".drift/flow.toml",
        &RULES.replace("auth.py", "app/web/auth.py"),
    );
    repo.commit("first");
    let whole = repo.root().join("app").join("web").join("app.py");
    for file in [
        "app/web/app.py",
        "./app/web/app.py",
        whole.to_str().unwrap(),
    ] {
        let ran = repo.check(&["--files", file]);
        assert_eq!(ran.code, 1, "{file}: {ran:?}");
    }
    assert_eq!(repo.check(&["--files", "other.py"]).code, 0);
}

#[test]
fn files_narrow_what_is_reported_to_what_touches_them() {
    let repo = committed(APP);
    assert_eq!(repo.check(&["--files", "app.py"]).code, 1);
    assert_eq!(repo.check(&["--files", "db.py", "auth.py"]).code, 1);
    let ran = repo.check(&["--files", "auth.py"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // A whole path, as a hook hands one over.
    let whole = repo.root().join("app.py");
    assert_eq!(repo.check(&["--files", whole.to_str().unwrap()]).code, 1);
}

#[test]
fn a_check_cut_short_blocks_only_when_strict() {
    let repo = committed(&format!("{APP}{ANOTHER}"));
    repo.write(".drift/flow.toml", &format!("[look]\nlimit = 1\n{RULES}"));
    let ran = repo.check(&["--format", "json"]);
    assert_eq!(ran.json()["truncated"], json!(true), "{ran:?}");
    assert_eq!(ran.json()["analysis"], "incomplete");
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(repo.check(&[]).err.contains("bound"), "a warning");
    // Accept what was found: then only being cut short is left.
    let report = ran.json();
    let mut accepted = String::new();
    for broken in report["breaks"].as_array().unwrap() {
        accepted.push_str(&format!(
            "[[accepted]]\nfingerprint = \"{}\"\nby = \"Ada\"\nwhy = \"later\"\n\n",
            broken["fingerprint"].as_str().unwrap()
        ));
    }
    repo.write(".drift/accepted.toml", &accepted);
    assert_eq!(repo.check(&[]).code, 0);
    let strict = repo.check(&["--strict"]);
    assert_eq!(strict.code, 3, "{strict:?}");
}

#[test]
fn help_says_how_and_exits_zero() {
    let repo = Repo::folder();
    let ran = repo.check(&["--help"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("--staged"), "{ran:?}");
    let ran = repo.check(&["check", "--help"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let ran = repo.check(&["--version"]);
    assert!(ran.out.contains(env!("CARGO_PKG_VERSION")), "{ran:?}");
}
