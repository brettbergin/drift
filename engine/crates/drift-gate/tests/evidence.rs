//! The same observations have the same confidence and locations offline.
mod common;
use common::Repo;
use serde_json::{Value, json};

const POLICY: &str = r#"policy_version = 1
[[require]]
name = "one client"
scope = "module"
root = "app"
capability = "http"
only_in = ["app/client.py::request"]
"#;
const SURE: &str =
    "import http.client\ndef send(host):\n    return http.client.HTTPSConnection(host)\n";
const MAY: &str = "import socket\ndef connect():\n    return socket.socket()\n";
const UNKNOWN: &str =
    "import http.client\ndef make(name, host):\n    return getattr(http.client, name)(host)\n";

fn service(strict: bool) -> Repo {
    let repo = Repo::new();
    let mut policy = POLICY.to_owned();
    if strict {
        policy.push_str("\n[check]\nsuspected = 'block'\n");
    }
    repo.write(".drift/flow.toml", &policy);
    repo.write("app/client.py", &SURE.replace("send", "request"));
    repo.commit("adopt");
    repo.write("app/unresolved.py", UNKNOWN);
    repo.write("app/possible.py", MAY);
    repo
}

fn snapshot(report: &Value) -> Value {
    let mut evidence: Vec<_> = ["breaks", "not_sure"]
        .iter()
        .flat_map(|key| report[*key].as_array().unwrap())
        .map(|entry| entry["evidence"].clone())
        .collect();
    evidence.sort_by_key(|e| e["confidence"].as_str().unwrap().to_owned());
    json!(evidence)
}

#[test]
fn confidence_evidence_and_examples_are_shared_across_revisions_and_trees() {
    let read = || {
        let repo = service(false);
        let warned = repo.check(&["check", "--json"]);
        assert_eq!(warned.code, 0, "{warned:?}");
        assert_eq!(
            warned.json()["evidence_counts"],
            json!({"confirmed":0,"suspected":1,"unknown":1})
        );
        repo.write("app/send.py", SURE);
        repo.git(&["add", "-A"]);
        let staged = repo.check(&["check", "--staged", "--base", "HEAD", "--json"]);
        assert_eq!(staged.code, 1, "{staged:?}");
        let details = snapshot(&staged.json());
        for (i, confidence) in ["confirmed", "suspected", "unknown"].iter().enumerate() {
            let entry = &details[i];
            assert_eq!(entry["confidence"], *confidence);
            assert_eq!(entry["rule_id"], "one client");
            assert_eq!(entry["scope"], "module");
            assert_eq!(entry["root"], "app");
            assert_eq!(entry["capability"], "http");
            assert_eq!(entry["example"], "app/client.py::request");
            assert!(entry["reason"].as_str().is_some_and(|s| !s.is_empty()));
            assert_eq!(entry["locations"][0]["line"], 3);
        }
        assert_eq!(details[0]["locations"][0]["file"], "app/send.py");
        let human = repo.check(&["check"]);
        for term in [
            "one client",
            "module app",
            "confirmed",
            "suspected",
            "unknown",
            "app/client.py::request",
        ] {
            assert!(human.out.contains(term), "{term} absent in {human:?}");
        }
        repo.commit("new uses");
        let ci = repo.check(&["check", "--commit", "HEAD", "--base", "HEAD^", "--json"]);
        assert_eq!(ci.code, 1, "{ci:?}");
        assert_eq!(details, snapshot(&ci.json()));
        details
    };
    assert_eq!(read(), read());
}

#[test]
fn stricter_policy_can_hold_a_suspicion_without_calling_it_confirmed() {
    let repo = service(true);
    let report = repo.check(&["check", "--json"]);
    assert_eq!(report.code, 1, "{report:?}");
    assert_eq!(report.json()["counts"]["blocking"], 1);
    assert_eq!(
        report.json()["breaks"][0]["evidence"]["confidence"],
        "suspected"
    );
    assert_eq!(
        report.json()["not_sure"][0]["evidence"]["confidence"],
        "unknown"
    );
    repo.commit("existing");
    assert_eq!(repo.check(&["check", "--base", "HEAD"]).code, 0);
    repo.write("app/possible.py", "");
    assert_eq!(repo.check(&["check"]).code, 0);
    let missing = repo.check(&["check", "--packs", "nonexistent", "--json"]);
    assert_eq!(missing.code, 2, "{missing:?}");
}

#[test]
fn a_name_shared_by_two_targets_is_not_proof_of_an_execution_path() {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        r#"[[require]]
name = "guard inputs"
from = "request"
to = "sql"
"#,
    );
    repo.write(
        "app.py",
        "from flask import request\ndef show():\n    return persist(request.args.get('id'))\n",
    );
    repo.write("one.py", "def persist(q):\n    cursor.execute(q)\n");
    repo.write("two.py", "def persist(q):\n    return q\n");
    repo.commit("ambiguous");
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report = ran.json();
    assert_eq!(
        report["not_sure"][0]["evidence"]["confidence"], "suspected",
        "{report}"
    );
    assert!(
        report["not_sure"][0]["evidence"]["locations"]
            .as_array()
            .unwrap()
            .len()
            >= 2
    );
}

#[test]
fn operational_errors_and_incomplete_analysis_are_explicit() {
    let repo = service(false);
    let failed = repo.check(&["check", "--packs", "nonexistent", "--json"]);
    assert_eq!(failed.code, 2);
    assert_eq!(failed.json()["analysis"], "error");
    assert!(
        failed.json()["error"]
            .as_str()
            .is_some_and(|msg| !msg.is_empty())
    );
    assert!(failed.json().get("breaks").is_none());
}

#[test]
fn sarif_keeps_the_same_evidence_and_warns_on_a_suspicion() {
    let repo = service(false);
    let sarif = repo.check(&["check", "--format", "sarif"]).json();
    let findings = sarif["runs"][0]["results"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    for item in findings {
        match item["properties"]["evidence"]["confidence"].as_str() {
            Some("suspected") => assert_eq!(item["level"], "warning"),
            Some("unknown") => assert_eq!(item["level"], "note"),
            _ => panic!("missing confidence {item}"),
        }
    }
}

#[test]
fn a_file_that_could_not_be_read_prevents_a_complete_result() {
    let repo = service(false);
    std::fs::write(repo.root().join("app/latin.py"), b"print('\xff')\n").unwrap();
    let report = repo.check(&["check", "--json"]);
    assert_eq!(report.json()["analysis"], "incomplete");
}
