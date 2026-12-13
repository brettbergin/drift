//! Packages held to where they are imported, through the hooks
//! (docs/capabilities.md, "Imports of a package"): in a folder that
//! says `[packages] imports`, a commit is refused that imports a
//! package `.drift/effects.lock` does not record, or one the lock
//! records only in the places of a capability's one way outside them,
//! whatever the package does and whether or not drift is sure of it.
//! What was imported before stands, a sanctioned file's everyday
//! imports forbid nothing, and a folder that does not say `imports` is
//! as it was. The packages are written by the test where pip would
//! install them: read, never run.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use common::Repo;
use serde_json::json;

const RULES: &str = "\
[[require]]
name = \"one way to call out over HTTP\"
capability = \"http\"
only_in = [\"app/net/client.py::request\"]
message = \"use app.net.client.request\"

[dependencies]
python = [\"site-packages\"]
";

const CLIENT: &str = "\
import json
import logging

import requests
import structlog


def request(url):
    structlog.get_logger().info(json.dumps({\"url\": url}))
    logging.info(url)
    return requests.get(url)
";

/// A package as pip installs it, with one function.
fn install(repo: &Repo, name: &str, function: &str) {
    repo.write(
        &format!("site-packages/{name}-1.0.dist-info/METADATA"),
        &format!("Metadata-Version: 2.1\nName: {name}\nVersion: 1.0\n\n"),
    );
    repo.write(
        &format!("site-packages/{name}/__init__.py"),
        &format!(
            "def {function}(*args):\n    return args\n\n\ndef post(*args):\n    return args\n"
        ),
    );
}

/// A service whose one way to call out is made with requests, which
/// nothing else imports; structlog, which the client and another file
/// import; and an old file that imports a package installed nowhere.
fn service(imports: Option<&str>) -> Repo {
    let repo = Repo::new();
    repo.write(".gitignore", "site-packages/\n");
    install(&repo, "requests", "get");
    install(&repo, "structlog", "get_logger");
    install(&repo, "urllib3", "request");
    repo.write("app/__init__.py", "");
    repo.write("app/net/__init__.py", "");
    repo.write("app/net/client.py", CLIENT);
    repo.write(
        "app/audit.py",
        "import structlog\n\n\ndef audit(what):\n    structlog.get_logger().info(what)\n",
    );
    repo.write(
        "app/old.py",
        "import legacything\n\n\ndef old():\n    return legacything.run()\n",
    );
    repo.write("requirements.txt", "requests==1.0\nstructlog==1.0\n");
    repo.commit("the service");
    let rules = match imports {
        Some(hold) => format!("{RULES}\n[packages]\nimports = \"{hold}\"\n"),
        None => RULES.to_string(),
    };
    repo.write(".drift/flow.toml", &rules);
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("adopted");
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    repo
}

/// Commits `text` as `path`; whether it went in, and what was said.
fn commits(repo: &Repo, path: &str, text: &str) -> (bool, String) {
    let before = repo.git(&["rev-parse", "HEAD"]);
    repo.write(path, text);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", path]);
    let moved = repo.git(&["rev-parse", "HEAD"]) != before;
    assert_eq!(ran.code == 0, moved, "{ran:?}");
    if !moved {
        repo.git(&["reset", "-q", "--hard"]);
        repo.git(&["clean", "-fdq", "app"]);
    }
    (moved, format!("{}{}", ran.out, ran.err))
}

#[test]
fn the_one_ways_own_package_is_refused_outside_it_and_what_it_shares_is_not() {
    let repo = service(Some("recorded"));
    // The lock says where each package is imported.
    let lock = repo.read(".drift/effects.lock");
    assert!(
        lock.contains("imported_in = [\"app/net/client.py\"]"),
        "{lock}"
    );
    // Only of the package that is held: structlog, which another
    // file imports too, is written with no places.
    assert_eq!(lock.matches("imported_in").count(), 1, "{lock}");
    // Any name of the package, called any way: refused at the import.
    for body in [
        "import requests\n\n\ndef charge(url, body):\n    return requests.post(url, body)\n",
        "import requests\n\n\ndef charge(url, body):\n    return requests.Session().post(url, body)\n",
        "from requests import post as send\n\n\ndef charge(url, body):\n    return send(url, body)\n",
        "import requests as r\n\nSEND = r.post\n",
    ] {
        let (went, said) = commits(&repo, "app/billing.py", body);
        assert!(!went, "{body}\n{said}");
        assert!(
            said.contains(
                "Assertion \"one way to call out over HTTP\" is broken at app/billing.py:1:1"
            ) && said.contains(
                "app/billing.py:1 imports requests, which .drift/effects.lock records only \
                     in app/net/client.py, the places of this assertion: use \
                     app.net.client.request"
            ),
            "{body}\n{said}"
        );
    }
    // A package in no lock, though it is installed: refused, by name.
    let (went, said) = commits(
        &repo,
        "app/pool.py",
        "import urllib3\n\n\ndef ping(url):\n    return urllib3.request(\"GET\", url)\n",
    );
    assert!(!went, "{said}");
    assert!(
        said.contains(
            "package not recorded: app/pool.py:1 imports urllib3, which .drift/effects.lock \
             does not record: run drift capabilities sync, or drift capabilities record urllib3 \
             --none"
        ),
        "{said}"
    );
    // What the sanctioned file shares with the folder forbids nothing:
    // the runtime's modules, a package another file imports too, the
    // folder's own modules, and the sanctioned way itself.
    let (went, said) = commits(
        &repo,
        "app/report.py",
        "import json\nimport logging\n\nimport structlog\n\nfrom app.net.client import request\n\n\n\
         def report(url):\n    logging.info(json.dumps(url))\n    structlog.get_logger().info(url)\n    \
         return request(url)\n",
    );
    assert!(went, "{said}");
    // What was imported before the rule stands, in the file it was in
    // and in a new one; and a commit that touches no import passes.
    let (went, said) = commits(
        &repo,
        "app/older.py",
        "import legacything\n\n\ndef older():\n    return legacything.run()\n",
    );
    assert!(went, "{said}");
    let (went, said) = commits(&repo, "README.md", "A service.\n");
    assert!(went, "{said}");
    // As a check says it, with what a window reads.
    repo.write("app/billing.py", "import requests\n");
    let report = repo.check(&["check", "--json", "--base", "HEAD"]).json();
    let new: Vec<&serde_json::Value> = report["breaks"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .filter(|one| one["status"] == "blocking")
        .collect();
    assert_eq!(new.len(), 1, "{report}");
    assert_eq!(
        new[0]["requirement"],
        json!("one way to call out over HTTP")
    );
    assert_eq!(
        new[0]["package"],
        json!({"language": "python", "name": "requests"}),
        "{report}"
    );
    // The owner opens it: recorded again, the package is in two files,
    // one outside the requirement's places, and is held to none.
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("requests was imported in app/net/client.py and is held to no place"),
        "{ran:?}"
    );
    let (went, said) = commits(&repo, "app/billing.py", "import requests\n");
    assert!(went, "{said}");
}

#[test]
fn a_package_recorded_in_one_file_is_refused_in_another_only_where_the_folder_says_places() {
    let body = "import structlog\n\n\ndef note(what):\n    structlog.get_logger().info(what)\n";
    // structlog, in two files, is free either way; make it one.
    for (hold, refused) in [("places", true), ("recorded", false)] {
        let repo = service(Some(hold));
        repo.git(&["rm", "-q", "app/audit.py"]);
        let ran = repo.check(&["capabilities", "sync"]);
        assert_eq!(ran.code, 0, "{ran:?}");
        repo.commit("the audit is gone");
        // structlog is now imported in the client alone, which is the
        // requirement's place: it is that one way's own.
        let (went, said) = commits(&repo, "app/notes.py", body);
        assert!(!went, "{hold}: {said}");
        assert!(
            said.contains("Assertion \"one way to call out over HTTP\""),
            "{hold}: {said}"
        );
        // A package in one file that is no requirement's place.
        repo.write(
            "app/rates.py",
            "import urllib3\n\n\ndef rates(url):\n    return urllib3.request(\"GET\", url)\n",
        );
        let ran = repo.check(&["capabilities", "sync"]);
        assert_eq!(ran.code, 0, "{ran:?}");
        repo.commit("rates, recorded");
        let (went, said) = commits(
            &repo,
            "app/fx.py",
            "import urllib3\n\n\ndef fx(url):\n    return urllib3.request(\"GET\", url)\n",
        );
        assert_eq!(!went, refused, "{hold}: {said}");
        if refused {
            assert!(
                said.contains(
                    "Packages are imported where they are recorded: app/fx.py:1 imports \
                     urllib3, which .drift/effects.lock records only in app/rates.py"
                ),
                "{said}"
            );
        }
    }
}

#[test]
fn a_folder_that_does_not_say_imports_is_as_it_was() {
    let repo = service(None);
    let lock = repo.read(".drift/effects.lock");
    assert!(!lock.contains("imported_in"), "{lock}");
    for (path, body) in [
        (
            "app/billing.py",
            "import requests\n\n\ndef charge(url, body):\n    return requests.post(url, body)\n",
        ),
        (
            "app/pool.py",
            "import urllib3\n\n\ndef ping(url):\n    return urllib3.request(\"GET\", url)\n",
        ),
    ] {
        let (went, said) = commits(&repo, path, body);
        assert!(went, "{said}");
    }
}

#[test]
fn gate_init_writes_what_is_held_of_imports_unless_told_not_to() {
    let repo = Repo::new();
    repo.write("main.py", "print(\"hello\")\n");
    repo.commit("first");
    let ran = repo.check(&["gate", "init", "--dry-run"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("Would be written to .drift/flow.toml: [packages] imports = \"recorded\""),
        "{ran:?}"
    );
    let ran = repo.check(&["gate", "init", "--imports", "allow", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["imports"], json!("allow"));
    assert!(!repo.read(".drift/flow.toml").contains("imports"));
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("drift gate init: wrote [packages] imports = \"recorded\""),
        "{ran:?}"
    );
    assert!(
        repo.read(".drift/flow.toml")
            .contains("unrecorded = \"block\"\nimports = \"recorded\"\n")
    );
    // Said once: what the folder says stands.
    let ran = repo.check(&["gate", "init"]);
    assert!(!ran.out.contains("[packages] imports"), "{ran:?}");
    // Places is the owner's to opt into.
    let ran = repo.check(&["gate", "init", "--imports", "places", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["imports"], json!("places"));
    assert!(
        repo.read(".drift/flow.toml")
            .contains("imports = \"places\"\n")
    );
    let ran = repo.check(&["gate", "init", "--imports", "sometimes"]);
    assert_ne!(ran.code, 0, "{ran:?}");
}

#[test]
fn a_scoped_rule_only_restricts_recorded_imports_in_its_own_module() {
    let repo = service(Some("recorded"));
    let scoped = format!(
        "policy_version = 1\n{}",
        repo.read(".drift/flow.toml")
            .replace("[[require]]", "[[require]]\nscope = 'module'\nroot = 'app'")
    );
    repo.write(".drift/flow.toml", &scoped);
    repo.write("elsewhere.py", "import requests\n");
    repo.write("app/extra.py", "import requests\n");
    let report = repo.check(&["check", "--json", "--base", "HEAD"]).json();
    let new: Vec<_> = report["breaks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["status"] == "blocking")
        .collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(new[0]["requirement"], "one way to call out over HTTP");
    assert!(new[0].to_string().contains("app/extra.py"));
}
