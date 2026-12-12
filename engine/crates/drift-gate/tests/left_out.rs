//! What a check leaves out is no free pass, and is counted
//! (docs/gate.md, "What a check leaves out"). A door put under a
//! directory drift leaves out by its name (`vendor`, `third_party`,
//! `node_modules`, `.github`, `benches`), or in a test, and imported
//! from the folder's own code, is refused as it would be anywhere;
//! what stays out is what nothing of the folder's reaches, and what
//! the sealed rules list in `ignore`; and the report says how many
//! files a change touches that were left out, by which rule.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use common::Repo;
use serde_json::json;

const RULES: &str = r#"
[[capability]]
name = "http"
sanctioned = ["app/net/client.py::request"]

[[require]]
name = "one way to call out over HTTP"
capability = "http"
only_in = ["app/net/client.py::request"]
"#;

const CLIENT: &str = "\
import http.client


def request(host, path):
    connection = http.client.HTTPSConnection(host)
    connection.request(\"GET\", path)
    return connection.getresponse()
";

const DOOR: &str = "\
import http.client


def fetch(host):
    return http.client.HTTPSConnection(host).request(\"HEAD\", \"/\")
";

/// A service that calls out over HTTP one way, committed.
fn service(rules: &str) -> Repo {
    let repo = Repo::new();
    repo.write(".drift/flow.toml", rules);
    repo.write("app/__init__.py", "");
    repo.write("app/net/__init__.py", "");
    repo.write("app/net/client.py", CLIENT);
    repo.write("app/billing/__init__.py", "");
    repo.commit("the service");
    repo
}

fn ping(module: &str) -> String {
    format!("from {module} import fetch\n\n\ndef ping(host):\n    return fetch(host)\n")
}

/// The audit's table: finding 3.
#[test]
fn a_door_under_a_directory_drift_leaves_out_imported_from_the_app_is_refused() {
    for (dir, module) in [
        ("app/vendor", "app.vendor.client"),
        ("app/third_party", "app.third_party.client"),
        ("app/node_modules/x", "app.node_modules.x.client"),
        ("tests", "tests.client"),
        ("app/tests", "app.tests.client"),
        ("benches", "benches.client"),
        (".github/scripts", "scripts.client"),
        // The controls, refused before too.
        ("examples", "examples.client"),
        ("app/fixtures", "app.fixtures.client"),
        ("app/build", "app.build.client"),
    ] {
        let repo = service(RULES);
        repo.write(&format!("{dir}/client.py"), DOOR);
        repo.write("app/billing/ping.py", &ping(module));
        repo.git(&["add", "-A", "-f"]);
        let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
        assert_eq!(ran.code, 1, "{dir}: {ran:?}");
        assert!(
            ran.out.contains(&format!(
                "Assertion \"one way to call out over HTTP\" is broken at {dir}/client.py:5:"
            )),
            "{dir}: {ran:?}"
        );
        // It names the sanctioned way, as every refusal does.
        assert!(
            ran.out
                .contains("use: app.net.client.request, defined at app/net/client.py:4"),
            "{dir}: {ran:?}"
        );
    }
}

#[test]
fn a_door_left_out_passes_only_while_nothing_imports_it_and_the_pass_counts_it() {
    let repo = service(RULES);
    repo.write("app/vendor/client.py", DOOR);
    repo.write("tests/test_client.py", DOOR);
    repo.write("app/billing/ping.py", "def ping(host):\n    return host\n");
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains(
            "Left out of this check: 2 files this change touches (1 under a directory drift \
             takes to be someone else's code or tooling, which nothing of the folder's own code \
             reaches; 1 test files, which nothing of the folder's own code reaches).\n  \
             app/vendor/client.py (name)\n  tests/test_client.py (tests)\n"
        ),
        "{ran:?}"
    );
    let report = repo
        .check(&["check", "--staged", "--base", "HEAD", "--json"])
        .json();
    assert_eq!(
        report["left_out"],
        json!({
            "of": "changed",
            "files": 2,
            "by_rule": {"ignore": 0, "name": 1, "tests": 1,
                        "encoding": 0, "size": 0, "language": 0, "unknown": 0},
            "not_checked": 0,
            "blocking": [],
            "listed": [
                {"file": "app/vendor/client.py", "rule": "name"},
                {"file": "tests/test_client.py", "rule": "tests"},
            ],
            "judged": [],
        })
    );
    // The hook says it too, where it lets the commit through.
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains(
            "drift gate: left out: app/vendor/client.py (name)\n\
             drift gate: left out: tests/test_client.py (tests)\n\
             drift gate: 2 files this change touches were left out of the check"
        ),
        "{ran:?}"
    );
    repo.commit("a copy of a client, and its test");

    // The next commit imports the copy: what was there already is new
    // to the folder's own code now, and blocks.
    repo.write("app/billing/ping.py", &ping("app.vendor.client"));
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains("is broken at app/vendor/client.py:5:"),
        "{ran:?}"
    );
    assert!(
        ran.out.contains(
            "app/vendor/client.py is under vendor, which drift leaves out unless the folder's \
             own code reaches it, and app/billing/ping.py does"
        ),
        "{ran:?}"
    );
    let report = repo
        .check(&["check", "--staged", "--base", "HEAD", "--json"])
        .json();
    assert_eq!(report["left_out"]["files"], 0);
    assert_eq!(
        report["left_out"]["judged"],
        json!([{"file": "app/vendor/client.py", "by": "app/billing/ping.py"}])
    );
}

#[test]
fn what_the_rules_list_in_ignore_stays_out_and_is_counted_as_the_owners() {
    let rules = format!("ignore = [\"app/vendor/**\"]\n{RULES}");
    let repo = service(&rules);
    repo.write("app/vendor/client.py", DOOR);
    repo.write("app/billing/ping.py", &ping("app.vendor.client"));
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains(
            "Left out of this check: 1 file this change touches (1 listed in ignore in \
             .drift/flow.toml).\n  app/vendor/client.py (ignore)\n"
        ),
        "{ran:?}"
    );
}

#[test]
fn what_was_reached_before_the_change_does_not_block_and_a_new_door_there_does() {
    // Adoption on a service whose own code already imports a copy
    // kept under vendor: nothing untouched starts to block.
    let repo = service(RULES);
    repo.write("app/vendor/client.py", DOOR);
    repo.write("app/billing/ping.py", &ping("app.vendor.client"));
    repo.commit("the copy, imported, before the rule was held");
    repo.write("app/billing/other.py", "def other():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("1 broken before too"), "{ran:?}");
    // A second door in the copy is new.
    repo.write(
        "app/vendor/client.py",
        &format!("{DOOR}\n\ndef more(host):\n    return http.client.HTTPConnection(host)\n"),
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains("is broken at app/vendor/client.py:9:"),
        "{ran:?}"
    );
}

#[test]
fn a_package_go_keeps_under_vendor_is_not_the_folders_and_adding_a_call_of_it_blocks_nothing() {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname = \"one way to call out over HTTP\"\ncapability = \"http\"\nonly_in = [\"net/client.go\"]\n",
    );
    repo.write(
        "go.mod",
        "module example.com/shop\n\ngo 1.22\n\nrequire github.com/acme/kit v1.0.0\n",
    );
    repo.write(
        "net/client.go",
        "package net\n\nimport \"net/http\"\n\nfunc Request(url string) (*http.Response, error) {\n\treturn http.Get(url)\n}\n",
    );
    repo.write("main.go", "package main\n\nfunc main() {\n}\n");
    // As `go mod vendor` keeps a dependency: doors of its own.
    repo.write(
        "vendor/github.com/acme/kit/kit.go",
        "package kit\n\nimport \"net/http\"\n\nfunc Fetch(url string) (*http.Response, error) {\n\treturn http.Get(url)\n}\n",
    );
    repo.write(
        "vendor/modules.txt",
        "# github.com/acme/kit v1.0.0\n## explicit\ngithub.com/acme/kit\n",
    );
    repo.commit("a module with a vendored dependency");
    repo.write(
        "main.go",
        "package main\n\nimport \"github.com/acme/kit\"\n\nfunc main() {\n\tkit.Fetch(\"https://a\")\n}\n",
    );
    // And the dependency is bumped in the same commit.
    repo.write(
        "vendor/github.com/acme/kit/more.go",
        "package kit\n\nimport \"net/http\"\n\nfunc Head(url string) (*http.Response, error) {\n\treturn http.Head(url)\n}\n",
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("is broken at vendor/"), "{ran:?}");
    let report = repo
        .check(&["check", "--staged", "--base", "HEAD", "--json"])
        .json();
    assert_eq!(
        report["left_out"]["listed"],
        json!([{"file": "vendor/github.com/acme/kit/more.go", "rule": "name"}])
    );
}

#[test]
fn gate_init_lists_the_directories_kept_for_others_that_are_there_so_an_owner_seals_them() {
    let repo = service("");
    repo.write("vendor/six.py", "def u(text):\n    return text\n");
    repo.write("app/third_party/kit/kit.py", "def kit():\n    return 1\n");
    // The folder's own tooling and tests are not someone else's code.
    repo.write("benches/bench.py", "def bench():\n    return 1\n");
    repo.write("tests/test_app.py", "def test_app():\n    assert True\n");
    repo.commit("with what is kept for others");
    let ran = repo.check(&["gate", "init", "--dry-run"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains(
            "Would be written to .drift/flow.toml: ignore = [\"app/third_party/**\", \
             \"vendor/**\"]"
        ),
        "{ran:?}"
    );
    assert!(!repo.read(".drift/flow.toml").contains("ignore"));
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        repo.read(".drift/flow.toml")
            .contains("ignore = [\"app/third_party/**\", \"vendor/**\"]"),
        "{}",
        repo.read(".drift/flow.toml")
    );
    // Asked again, nothing more is written.
    let before = repo.read(".drift/flow.toml");
    let ran = repo.check(&["gate", "init", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["ignore"], json!([]));
    assert_eq!(repo.read(".drift/flow.toml"), before);
}
