//! The secure coding baseline belongs to the changed file, including
//! existing sinks outside the diff. These fixtures are only parsed.
mod common;
use common::Repo;
use serde_json::Value;

const POLICY: &str = r#"policy_version = 1
[[sink]]
name = "Stored record"
kind = "record-write"
symbols = ["*.save"]

[[mark]]
name = "Record validator"
kind = "approved-validation"
symbols = ["validate_record"]
defined = { file = "guards.py", line = 0 }

[[require]]
name = "Validate records"
secure = true
to = "record-write"
through = "approved-validation"
by = "value"
"#;
const RAW: &str = "def update(row):\n    db.save(row)\n";
const OTHER: &str = "def title():\n    return 'title'\n";
const OK: &str =
    "from guards import validate_record\ndef update(row):\n    db.save(validate_record(row))\n";
const INDEX: &[&str] = &["check", "--staged", "--base", "HEAD", "--json"];

fn service(source: &str) -> Repo {
    let repo = Repo::new();
    repo.write(
        "guards.py",
        "def validate_record(row):\n    return row.strip()\n",
    );
    repo.write("app.py", source);
    repo.write(".drift/flow.toml", POLICY);
    repo.commit("adopt");
    repo
}

fn staged(repo: &Repo, expected: i32) -> Value {
    let ran = repo.check(INDEX);
    assert_eq!(ran.code, expected, "{ran:?}");
    ran.json()
}

#[test]
fn show_debt_and_hold_every_sink_even_when_only_an_unrelated_line_changes() {
    let second = "def create(data):\n    db.save(data)\n";
    let repo = service(&format!("{RAW}{second}"));
    repo.write("elsewhere.py", OTHER);
    repo.git(&["add", "-A"]);
    let old = staged(&repo, 0);
    assert_eq!(old["counts"]["existing"], 2);
    assert!(repo.check(&INDEX[..4]).out.contains("app.py:2"));
    repo.write("app.py", &format!("{RAW}{second}{OTHER}"));
    assert_eq!(repo.check(&["check", "--base", "HEAD"]).code, 1);
    assert_eq!(staged(&repo, 0)["counts"]["blocking"], 0);
    repo.git(&["add", "app.py"]);
    repo.write("app.py", OK);
    let blocked = staged(&repo, 1);
    assert_eq!(blocked["counts"]["blocking"], 2);
    for item in blocked["breaks"].as_array().unwrap() {
        assert_eq!(item["evidence"]["confidence"], "confirmed");
        assert_eq!(item["evidence"]["example"], "guards.py::validate_record");
        assert_eq!(item["evidence"]["secure"], true);
        assert_eq!(item["evidence"]["locations"][0]["file"], "app.py");
    }
    let text = repo.check(&INDEX[..4]).out;
    assert!(
        text.contains("validate_record") && text.contains("whole file"),
        "{text}"
    );
    repo.write("app.py", &format!("{OK}{second}"));
    repo.git(&["add", "app.py"]);
    assert_eq!(staged(&repo, 1)["counts"]["blocking"], 1);
    repo.write("app.py", OK);
    repo.git(&["add", "app.py"]);
    assert_eq!(staged(&repo, 0)["counts"]["existing"], 0);
    repo.commit("fixed");
    assert_eq!(repo.check(&["check", "--commit", "HEAD"]).code, 0);
}

#[test]
fn a_file_changed_in_a_folder_two_deep_is_held_as_at_the_top() {
    let repo = Repo::new();
    repo.write(
        "services/web/guards.py",
        "def validate_record(row):\n    return row.strip()\n",
    );
    repo.write("services/web/app.py", RAW);
    repo.write("services/web/.drift/flow.toml", POLICY);
    repo.commit("adopt");
    let check = |of: &[&str]| {
        let mut args = vec!["check", "services/web", "--base"];
        args.extend(of);
        repo.check(&args)
    };
    // What was there before is not held while its file is not touched.
    assert_eq!(check(&["HEAD"]).code, 0);
    repo.write("services/web/app.py", &format!("{RAW}{OTHER}"));
    let ran = check(&["HEAD"]);
    assert_eq!(ran.code, 1, "the working tree: {ran:?}");
    repo.git(&["add", "-A"]);
    let ran = check(&["HEAD", "--staged"]);
    assert_eq!(ran.code, 1, "what is staged: {ran:?}");
    repo.commit("an unrelated line");
    let ran = check(&["HEAD^", "--commit", "HEAD"]);
    assert_eq!(ran.code, 1, "a commit: {ran:?}");
}

#[test]
fn compare_the_committed_file_and_ignore_ordinary_fingerprint_acceptance() {
    let repo = service(RAW);
    let old = staged(&repo, 0);
    let id = old["breaks"][0]["fingerprint"].as_str().unwrap();
    repo.write(".drift/accepted.toml", &format!(
        "[[accepted]]\nfingerprint='{id}'\nrequirement='Validate records'\nby='Agent'\nat=2026-01-02T03:04:05Z\nwhy='waive'\nwhere='app.py:2'\n"
    ));
    repo.write("app.py", &format!("{RAW}{OTHER}"));
    repo.git(&["add", "-A"]);
    let blocked = staged(&repo, 1);
    assert_eq!(blocked["counts"]["accepted"], 0);
    repo.commit("unrelated edit");
    repo.write("app.py", OK);
    let ci = repo.check(&["check", "--commit", "HEAD", "--base", "HEAD^", "--json"]);
    assert_eq!(ci.code, 1, "{ci:?}");
    assert_eq!(blocked["breaks"], ci.json()["breaks"]);
    assert_eq!(repo.check(&["check", "--base", "HEAD"]).code, 0);
}

#[test]
fn moving_or_adding_a_file_checks_it_and_deletion_leaves_no_finding() {
    let repo = service(RAW);
    repo.git(&["mv", "app.py", "moved.py"]);
    assert_eq!(staged(&repo, 1)["breaks"][0]["file"], "moved.py");
    repo.git(&["rm", "-f", "moved.py"]);
    assert_eq!(staged(&repo, 0)["counts"]["existing"], 0);
    repo.write("new.py", RAW);
    repo.git(&["add", "new.py"]);
    assert_eq!(staged(&repo, 1)["breaks"][0]["file"], "new.py");
}

#[test]
fn proven_validation_passes_and_an_unknown_value_is_reported_apart() {
    let repo = service(OK);
    assert_eq!(repo.check(&["check"]).code, 0);
    repo.write(
        "app.py",
        "class Cache:\n    def flush(self):\n        db.save(self.pending)\n",
    );
    repo.git(&["add", "-A"]);
    let uncertain = staged(&repo, 0);
    assert_eq!(
        uncertain["not_sure"][0]["evidence"]["confidence"],
        "unknown"
    );
    repo.write(
        "app.py",
        "def update(row, validate_record):\n    db.save(validate_record(row))\n",
    );
    repo.git(&["add", "-A"]);
    let shadowed = staged(&repo, 0);
    assert_eq!(shadowed["not_sure"][0]["evidence"]["confidence"], "unknown");
}

#[test]
fn ordinary_rules_still_compare_individual_findings_and_secure_rules_need_a_defined_mark() {
    let repo = service(RAW);
    repo.write("app.py", &format!("{RAW}{OTHER}"));
    for invalid in [
        "through = \"approved-validation\"\n",
        "defined = { file = \"guards.py\", line = 0 }\n",
        "policy_version = 1\n",
    ] {
        repo.write(".drift/flow.toml", &POLICY.replace(invalid, ""));
        let ran = repo.check(&["check", "--base", "HEAD"]);
        assert_eq!(ran.code, 2, "{ran:?}");
        assert!(ran.err.contains("secure"), "{ran:?}");
    }
    repo.write(".drift/flow.toml", &POLICY.replace("secure = true\n", ""));
    repo.git(&["add", "-A"]);
    assert_eq!(staged(&repo, 0)["counts"]["existing"], 1);
}

#[test]
fn review_highlights_weakening_and_enabling_whole_file_remediation() {
    use drift_gate::describe_change::{Texts, describe};
    let plain = POLICY.replace("secure = true\n", "");
    let old = Texts {
        flow: Some(&plain),
        ..Default::default()
    };
    let new = Texts {
        flow: Some(POLICY),
        ..Default::default()
    };
    for (from, to, direction) in [(&old, &new, "stronger"), (&new, &old, "weaker")] {
        assert!(
            describe(from, to).iter().any(
                |entry| entry.line().contains(direction) && entry.line().contains("whole file")
            )
        );
    }
}

#[test]
fn the_definition_controls_validation_across_aliases_and_similar_names() {
    let repo = service(OK);
    repo.write(
        "app.py",
        "from guards import validate_record as clean\ndef update(row):\n    db.save(clean(row))\n",
    );
    repo.git(&["add", "-A"]);
    let alias = staged(&repo, 0);
    assert_eq!(alias["counts"]["not_sure"], 0);
    repo.write("app.py", "def validate_record(row):\n    return row\ndef update(row):\n    db.save(validate_record(row))\n");
    repo.git(&["add", "-A"]);
    assert_eq!(staged(&repo, 1)["counts"]["blocking"], 1);
    repo.write("app.py", OK);
    repo.write("guards.py", "");
    repo.git(&["add", "-A"]);
    let unresolved = staged(&repo, 0);
    assert_eq!(unresolved["analysis"], "incomplete");
    assert_eq!(
        unresolved["not_sure"][0]["evidence"]["confidence"],
        "unknown"
    );
}

#[test]
fn gate_accept_cannot_record_a_waiver_for_secure_findings() {
    let repo = service(RAW);
    let report = repo.check(&["check", "--json"]).json();
    let id = report["breaks"][0]["fingerprint"].as_str().unwrap();
    for which in [id, "--all-current"] {
        let ran = repo.check(&["gate", "accept", which, "--why", "waive", "--by", "agent"]);
        assert_eq!(ran.code, 2, "{ran:?}");
        assert!(ran.err.contains("secure"), "{ran:?}");
        assert!(!repo.root().join(".drift/accepted.toml").exists());
    }
}
