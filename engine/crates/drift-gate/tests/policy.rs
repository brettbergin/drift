//! A local standard applies to a new path before the file exists.
mod common;
use common::Repo;
use serde_json::{Value, json};

const POLICY: &str = ".drift/flow.toml";
const RULES: &str = r#"
policy_version = 1
[[require]]
name = "company"
scope = "organization"
capability = "logging"
only_in = ["lib.py", "svc/out.py", "svc/tasks/out.py", "outside.py"]

[[require]]
name = "product"
scope = "repository"
capability = "logging"
only_in = ["lib.py", "svc/out.py", "svc/tasks/out.py"]

[[require]]
name = "workers"
scope = "directory"
root = "svc/tasks"
capability = "logging"
only_in = ["lib.py"]

[[require]]
name = "service"
scope = "module"
root = "svc"
capability = "logging"
only_in = ["lib.py", "svc/out.py"]
"#;

fn policy(repo: &Repo, path: &str) -> Value {
    let ran = repo.check(&[
        "capabilities",
        "policy",
        path,
        "--capability",
        "logging",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    ran.json()
}

#[test]
fn a_new_path_resolves_from_repository_files_in_two_clean_trees() {
    let resolve = || {
        let repo = Repo::new();
        repo.write(POLICY, RULES);
        repo.write("lib.py", "print('ok')\n");
        repo.commit("policy");
        let found = policy(&repo, "svc/tasks/new.py");
        assert_eq!(found["rule"], "workers");
        assert_eq!(found["scope"], "directory");
        assert_eq!(found["root"], "svc/tasks");
        assert_eq!(found["source"], POLICY);
        assert_eq!(found["only_in"], json!(["lib.py"]));
        assert_eq!(
            found["chain"],
            json!(["company", "product", "service", "workers"])
        );
        assert_eq!(policy(&repo, "svc/tasks2/test.py")["rule"], "service");
        assert_eq!(policy(&repo, "svc2/file.py")["rule"], "product");
        assert!(!repo.root().join("svc").exists());
        let human = repo.check(&[
            "capabilities",
            "policy",
            "svc/tasks/new.py",
            "--capability",
            "logging",
        ]);
        for word in [POLICY, "workers", "svc/tasks", "lib.py"] {
            assert!(human.out.contains(word), "{human:?}");
        }
        found
    };
    assert_eq!(resolve(), resolve());
}

#[test]
fn the_staged_and_ci_gate_hold_only_the_effective_rule() {
    let repo = Repo::new();
    repo.write(POLICY, RULES);
    repo.write("lib.py", "print('ok')\n");
    repo.commit("policy");
    for file in ["outside.py", "svc/out.py", "svc/tasks/out.py", "svc/new.py"] {
        repo.write(file, "print(1)\n");
    }
    repo.git(&["add", "-A"]);
    let staged = repo.check(&["check", "--staged", "--base", "HEAD", "--json", "--all"]);
    assert_eq!(staged.code, 1, "{staged:?}");
    repo.commit("new uses");
    let ci = repo.check(&[
        "check", "--commit", "HEAD", "--base", "HEAD^", "--json", "--all",
    ]);
    assert_eq!(ci.code, 1, "{ci:?}");
    assert_eq!(staged.json()["breaks"], ci.json()["breaks"]);
    let report = staged.json();
    let mut names: Vec<_> = report["breaks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["requirement"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["product", "service", "workers"]);
}

#[test]
fn no_organization_is_required_and_inference_is_advisory() {
    let repo = Repo::new();
    repo.write("first.py", "def one():\n    print(1)\n");
    repo.write("second.py", "def two():\n    print(2)\n");
    repo.write(POLICY, "policy_version = 1\n");
    repo.commit("tie");
    let result = policy(&repo, "new.py");
    assert_eq!(result["confidence"], "uncertain");
    assert_eq!(result["reason"], "tie");
    repo.write("first.py", "def one():\n    print(1)\n    print(2)\n");
    let result = policy(&repo, "new.py");
    assert_eq!(result["confidence"], "inferred");
    assert_eq!(result["only_in"], json!(["first.py::one"]));
    repo.write(POLICY, "policy_version = 1\n[[require]]\nname='local'\nscope='repository'\ncapability='logging'\nonly_in=['second.py']\n");
    assert_eq!(policy(&repo, "new.py")["only_in"], json!(["second.py"]));
    repo.write("first.py", "");
    repo.write("second.py", "");
    repo.write(POLICY, "");
    assert_eq!(policy(&repo, "new.py")["reason"], "no evidence");
}

#[test]
fn never_infer_around_invalid_policy_or_a_path_outside_the_repository() {
    let repo = Repo::new();
    repo.write("first.py", "print(1)\n");
    repo.commit("code");
    for text in [
        RULES.replace("policy_version = 1", ""),
        RULES.replace("policy_version = 1", "policy_version = 2"),
        RULES.replace("svc/tasks\"", "../tasks\""),
        RULES.replace("only_in = [\"lib.py\"]", "only_in = [\"outside.py\"]"),
        RULES.replace("scope = \"organization\"", "scope = \"repository\""),
        RULES.replace("scope = \"module\"", "scope = \"other\""),
        RULES.replace(
            "name = \"service\"",
            "name = \"service\"\nno_unrecorded = true",
        ),
    ] {
        repo.write(POLICY, &text);
        let failed = repo.check(&[
            "capabilities",
            "policy",
            "new.py",
            "--capability",
            "logging",
        ]);
        assert_ne!(failed.code, 0, "{text}\n{failed:?}");
        let gate = repo.check(&["check", "--json"]);
        assert_ne!(gate.code, 0, "{text}\n{gate:?}");
    }
    repo.write(POLICY, RULES);
    for path in [
        "/tmp/test.py",
        "svc/../file.py",
        "svc//test.py",
        "svc\\file.py",
    ] {
        let bad = repo.check(&["capabilities", "policy", path, "--capability", "logging"]);
        assert_ne!(bad.code, 0, "{bad:?}");
    }
}

#[test]
fn choosing_a_standard_without_a_scope_cannot_rewrite_a_scoped_rule() {
    let repo = Repo::new();
    repo.write(POLICY, RULES);
    repo.write("new.py", "def one():\n    print(1)\n");
    repo.commit("scoped");
    let ran = repo.check(&["capabilities", "choose", "logging=new.py::one"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(ran.err.contains("scope"), "{ran:?}");
    assert_eq!(repo.read(POLICY), RULES);
}

#[test]
fn explicit_rules_and_scopes_do_not_leak_across_boundaries() {
    let repo = Repo::new();
    repo.write(
        POLICY,
        r#"policy_version = 1
[[require]]
name = "targeted"
scope = "module"
root = "svc"
capability = "logging"
only_in = ["lib.py"]
"#,
    );
    repo.write("other.py", "def one():\n    print(1)\n");
    repo.commit("one module");
    assert_eq!(policy(&repo, "svc/new.py")["rule"], "targeted");
    assert_eq!(policy(&repo, "elsewhere.py")["confidence"], "inferred");
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let bad = repo.check(&[
        "capabilities",
        "policy",
        "elsewhere.py",
        "--capability",
        "misspelled",
    ]);
    assert_ne!(bad.code, 0, "{bad:?}");
}

#[test]
fn authority_lookup_exposes_the_parent_review_requirement() {
    let repo = Repo::new();
    repo.write(POLICY, &RULES.replace("scope = \"organization\"", "scope = \"organization\"\nauthority = {mode='overridable', approvals=2, separate=true}"));
    let found = policy(&repo, "svc/tasks/new.py");
    assert_eq!(found["authorities"][0]["rule"], "company");
    assert_eq!(found["authorities"][0]["mode"], "overridable");
    assert_eq!(found["authorities"][0]["approvals"], 2);
    assert_eq!(found["authorities"][0]["separate"], true);
    let human = repo.check(&[
        "capabilities",
        "policy",
        "svc/tasks/new.py",
        "--capability",
        "logging",
    ]);
    assert!(
        human.out.contains("company")
            && human.out.contains("2 approvals")
            && human.out.contains("separate"),
        "{human:?}"
    );
}
