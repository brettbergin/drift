//! A tool can look up a rule without seeing source text or editing the tree.
mod common;
use common::Repo;
use serde_json::json;

fn fixture() -> (Repo, String) {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        r#"
policy_version = 1
[[require]]
name = "team"
scope = "repository"
capability = "logging"
only_in = ["lib.py", "gone.py", "other.py"]

[[require]]
name = "service"
scope = "directory"
root = "svc"
capability = "logging"
only_in = ["lib.py", "gone.py"]
message = "sensitive message"
"#,
    );
    repo.write("lib.py", "def log(x):\n    print(x)\n");
    repo.write("svc/main.py", "print('sensitive credential')\n");
    repo.write("other.py", "print('sensitive unrelated')\n");
    repo.write("svc/main.zig", "pub fn main() void {}\n");
    repo.commit("first");
    let rev = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
    (repo, rev)
}

fn inspect(repo: &Repo, rev: &str, path: &str) -> common::Ran {
    repo.check(&["agent", "inspect", "--revision", rev, "--path", path])
}

#[test]
fn only_matching_evidence_from_the_named_commit_is_returned() {
    let (repo, rev) = fixture();
    repo.write(".drift/flow.toml", "bad working policy");
    repo.write("svc/main.py", "pass\n");
    repo.git(&["add", "svc/main.py"]);
    let state = || {
        (
            repo.git(&["status", "--porcelain"]),
            repo.git(&["write-tree"]),
            repo.read(".drift/flow.toml"),
        )
    };
    let before = state();
    let ran = inspect(&repo, &rev, "svc/main.py");
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("sensitive") && !ran.out.contains("other.py"));
    let result = ran.json();
    assert_eq!(result["schema"], 1);
    assert_eq!(result["revision"], rev);
    assert_eq!(result["policy"].as_str().unwrap().len(), 64);
    assert_eq!(result["path"], "svc/main.py");
    assert_eq!(result["rules"].as_array().unwrap().len(), 1);
    let rule = &result["rules"][0];
    assert_eq!(rule["name"], "service");
    assert_eq!(rule["capability"], "logging");
    assert_eq!(rule["only_in"], json!(["lib.py", "gone.py"]));
    assert_eq!(
        rule["examples"],
        json!([{"path":"lib.py","available":true},{"path":"gone.py","available":false}])
    );
    let diagnostics = result["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["rule"], "service");
    assert_eq!(diagnostics[0]["confidence"], "confirmed");
    assert_eq!(diagnostics[0]["line"], 1);
    assert_eq!(before, state());
    assert!(!repo.root().join(".git/drift").exists());
    assert!(!repo.root().join(".drift/accepted.toml").exists());
}

#[test]
fn unsupported_and_stale_are_never_a_clean_check() {
    let (repo, rev) = fixture();
    let ran = inspect(&repo, &rev, "svc/main.zig");
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["analysis"], "incomplete");
    repo.write("extra.py", "pass\n");
    repo.commit("next");
    let stale = inspect(&repo, &rev, "svc/main.py");
    assert_eq!(stale.code, 2);
    assert_eq!(stale.json()["error"], "stale_revision");
}

#[test]
fn refuse_noncanonical_and_untracked_paths_and_write_requests() {
    let (repo, rev) = fixture();
    for path in [
        "/etc/passwd",
        "a/../lib.py",
        ".git/config",
        "a//b",
        "untracked.py",
        "./lib.py",
    ] {
        let ran = inspect(&repo, &rev, path);
        assert_eq!(ran.code, 2, "{ran:?}");
        assert_eq!(ran.json()["error"], "invalid_path");
    }
    let ran = repo.check(&[
        "agent",
        "inspect",
        "--revision",
        &rev,
        "--path",
        "svc/main.py",
        "--accept",
    ]);
    assert_eq!(ran.code, 2);
    assert_eq!(ran.json()["error"], "invalid_request");
    assert!(!repo.root().join(".drift/accepted.toml").exists());
}

#[cfg(unix)]
#[test]
fn never_follow_a_link_or_run_a_checkout_filter() {
    let (repo, _) = fixture();
    repo.write(".gitattributes", "*.py filter=observe\n");
    repo.commit("configured filter");
    repo.git(&["config", "filter.observe.smudge", "touch ran-filter && cat"]);
    let rev = repo.git(&["rev-parse", "HEAD"]);
    let read = inspect(&repo, rev.trim(), "svc/main.py");
    assert_eq!(read.code, 0, "{read:?}");
    assert!(!repo.root().join("ran-filter").exists());
    std::os::unix::fs::symlink("../lib.py", repo.root().join("svc/link.py")).unwrap();
    repo.commit("link");
    let rev = repo.git(&["rev-parse", "HEAD"]);
    let ran = inspect(&repo, rev.trim(), "svc/link.py");
    assert_eq!(ran.json()["error"], "snapshot_unavailable");
}

#[test]
fn only_policy_and_analysis_inputs_change_policy_identity() {
    let (repo, rev) = fixture();
    let initial = inspect(&repo, &rev, "svc/main.py").json();
    assert_eq!(initial["analysis"], "complete");
    assert_eq!(initial["sources"][0]["access"], "read");
    repo.write("svc/main.py", "pass\n");
    repo.commit("code");
    let current = || {
        inspect(
            &repo,
            repo.git(&["rev-parse", "HEAD"]).trim(),
            "svc/main.py",
        )
        .json()
    };
    assert_eq!(current()["policy"], initial["policy"]);
    repo.write(".drift/flow.toml", "");
    repo.commit("no rules");
    let blank = current();
    assert_ne!(blank["policy"], initial["policy"]);
    assert_eq!(blank["rules"], json!([]));
    repo.write(".drift/flow.toml", "sensitive invalid policy");
    repo.commit("bad rules");
    assert_eq!(current(), json!({"schema":1,"error":"invalid_policy"}));
}

#[test]
fn oversized_results_fail_without_a_partial_answer() {
    let (repo, _) = fixture();
    let rules = repo.read(".drift/flow.toml");
    repo.write(
        ".drift/flow.toml",
        &rules.replace("service", &"x".repeat(70000)),
    );
    repo.commit("large policy");
    let rev = repo.git(&["rev-parse", "HEAD"]);
    let ran = inspect(&repo, rev.trim(), "svc/main.py");
    assert_eq!(ran.json(), json!({"schema":1,"error":"limit_exceeded"}));
}

#[test]
fn unrelated_links_are_never_followed_or_returned_as_files() {
    let (repo, rev) = fixture();
    let blob = repo.git(&["rev-parse", "HEAD:lib.py"]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "120000",
        blob.trim(),
        "gone.py",
    ]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000",
        &rev,
        "vendor",
    ]);
    repo.git(&["commit", "-qm", "links"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    let result = inspect(&repo, head.trim(), "svc/main.py");
    assert_eq!(result.code, 0, "{result:?}");
    assert_eq!(result.json()["rules"][0]["examples"][1]["available"], false);
    for path in ["gone.py", "vendor", "vendor/file.py"] {
        assert_ne!(inspect(&repo, head.trim(), path).code, 0);
    }
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "120000",
        blob.trim(),
        ".drift/flow.toml",
    ]);
    repo.git(&["commit", "-qm", "link policy"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    assert_ne!(inspect(&repo, head.trim(), "lib.py").code, 0);
}
