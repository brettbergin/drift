//! A capability adopted from the index can stay in a legacy file,
//! but cannot spread to another path. All fixtures are read as data.
mod common;
use common::Repo;
use serde_json::json;
use std::fs;

const HTTP: &str = "http=app/client.py::request";
const DIRECT: &str =
    "import http.client\n\ndef old(host):\n    return http.client.HTTPSConnection(host)\n";
const MORE: &str =
    "import http.client\n\ndef another(host):\n    return http.client.HTTPConnection(host)\n";
const ACCEPTED: &str = ".drift/accepted.toml";

fn service() -> Repo {
    let repo = Repo::new();
    repo.write("app/__init__.py", "");
    repo.write("app/client.py", &DIRECT.replace("old(", "request("));
    let mut approved = String::from("from app.client import request\n");
    for i in 0..47 {
        approved.push_str(&format!("\ndef job{i}(host):\n    return request(host)\n"));
    }
    repo.write("app/jobs.py", &approved);
    for i in 0..3 {
        repo.write(&format!("app/old{i}.py"), DIRECT);
    }
    repo.commit("47 sanctioned callers and three direct implementations");
    repo
}

fn adopt(repo: &Repo) {
    let ran = repo.check(&["gate", "init", "--capability", HTTP]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn preview_uses_the_index_and_repeated_adoption_only_retires_debt() {
    let repo = service();
    repo.write("app/scratch.py", DIRECT);
    repo.write("app/jobs.py", DIRECT);
    repo.write("app/old0.py", "# unstaged cleanup\n");
    let preview = || {
        repo.check(&["gate", "init", "--capability", HTTP, "--dry-run", "--json"])
            .json()["capabilities_chosen"][0]["baseline"]
            .clone()
    };
    assert_eq!(
        preview(),
        json!({"added":["app/old0.py","app/old1.py","app/old2.py"],"removed":[]})
    );
    assert!(!repo.root().join(".drift").exists());
    let text = repo.check(&["gate", "init", "--capability", HTTP, "--dry-run"]);
    assert!(text.out.contains("+ app/old0.py"), "{text:?}");
    adopt(&repo);
    let first = repo.read(ACCEPTED);
    let rules = repo.read(".drift/flow.toml");
    assert_eq!(preview(), json!({"added":[],"removed":[]}));
    adopt(&repo);
    assert_eq!(first, repo.read(ACCEPTED));
    assert_eq!(rules, repo.read(".drift/flow.toml"));
    repo.git(&["add", "-A"]);
    assert_eq!(preview(), json!({"added":[],"removed":["app/old0.py"]}));
    assert_eq!(first, repo.read(ACCEPTED));
    adopt(&repo);
    let next = repo.read(ACCEPTED);
    assert!(
        !next.contains("old0.py") && !next.contains("scratch.py") && !next.contains("jobs.py"),
        "{next}"
    );
    assert!(next.contains("old1.py"));
}

fn compare(repo: &Repo, expected: i32) {
    repo.git(&["add", "-A"]);
    let staged = repo.check(&["check", "--staged", "--base", "HEAD", "--json", "--all"]);
    assert_eq!(staged.code, expected, "{staged:?}");
    repo.commit("candidate");
    let ci = repo.check(&[
        "check", "--commit", "HEAD", "--base", "HEAD^", "--json", "--all",
    ]);
    assert_eq!(ci.code, expected, "{ci:?}");
    assert_eq!(staged.json()["counts"], ci.json()["counts"]);
    assert_eq!(staged.json()["breaks"], ci.json()["breaks"]);
}

#[test]
fn direct_implementations_can_repeat_only_in_the_same_legacy_file() {
    let repo = service();
    adopt(&repo);
    repo.commit("adopt");
    repo.write("app/old0.py", &format!("{DIRECT}\n{MORE}"));
    compare(&repo, 0);
    repo.write(
        "app/jobs.py",
        &format!("{}\n{MORE}", repo.read("app/jobs.py")),
    );
    compare(&repo, 1);
    repo.write("app/copied.py", DIRECT);
    compare(&repo, 1);
    fs::rename(
        repo.root().join("app/old1.py"),
        repo.root().join("app/moved.py"),
    )
    .unwrap();
    compare(&repo, 1);
}

#[test]
fn a_cleaned_file_cannot_reactivate_an_old_exception_after_deletion() {
    let repo = service();
    adopt(&repo);
    repo.commit("adopt");
    fs::remove_file(repo.root().join("app/old1.py")).unwrap();
    compare(&repo, 0);
    repo.write("app/old1.py", DIRECT);
    compare(&repo, 1);
}

#[test]
fn file_debt_never_excuses_a_different_capability() {
    let repo = service();
    repo.write(
        "app/settings.py",
        "import os\n\ndef setting(key):\n    return os.getenv(key)\n",
    );
    repo.commit("config");
    let ran = repo.check(&[
        "gate",
        "init",
        "--capability",
        HTTP,
        "--capability",
        "config=app/settings.py::setting",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("adopt");
    repo.write(
        "app/old0.py",
        &format!("{DIRECT}\nimport os\n\ndef leak(key):\n    return os.getenv(key)\n"),
    );
    compare(&repo, 1);
}

#[test]
fn a_proposal_and_its_application_use_the_same_tracked_source() {
    let repo = service();
    repo.write("app/client.py", "# unstaged rewrite\n");
    let preview = repo.check(&["gate", "init", "--capability", HTTP, "--dry-run", "--json"]);
    assert_eq!(preview.code, 0, "{preview:?}");
    adopt(&repo);
    assert!(repo.read(ACCEPTED).contains("app/old0.py"));
    assert_eq!(repo.read("app/client.py"), "# unstaged rewrite\n");
}
