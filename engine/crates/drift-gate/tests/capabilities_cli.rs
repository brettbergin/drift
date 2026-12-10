//! `drift capabilities sync`: what recording a folder's packages in
//! `.drift/effects.lock` does to calls already in the folder. A call
//! of a package the lock did not record is not held; once recorded, a
//! certain one holds, and where it is outside a held capability's
//! places it breaks it. Sync says so, and `--accept` accepts them as
//! debt.

mod common;

use std::fs;
use std::path::Path;

use common::{Repo, checkout};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

const RULES: &str = r#"
[[capability]]
name = "http"
sanctioned = ["app/net.py::request"]

[[require]]
name = "one way to call out over HTTP"
capability = "http"
only_in = ["app/net.py::request"]

[dependencies]
python = ["../site-packages"]
"#;

/// A folder that calls out over HTTP one way, and through fakehttp
/// too, written where fakehttp was not installed.
fn folder() -> Repo {
    let repo = Repo::new();
    repo.beside("site-packages");
    repo.write(".drift/flow.toml", RULES);
    // A lock written before fakehttp was installed: it records nothing.
    repo.write(".drift/effects.lock", "version = 1\n");
    repo.write("app/__init__.py", "");
    repo.write(
        "app/net.py",
        "import http.client\n\n\ndef request(host):\n    return http.client.HTTPSConnection(host)\n",
    );
    repo.write(
        "app/reports.py",
        "import fakehttp\n\n\ndef weekly(url):\n    return fakehttp.get(url)\n",
    );
    repo.commit("first");
    repo
}

/// fakehttp installed beside the folder, as pip would put it.
fn install(repo: &Repo) {
    let fixture = checkout().join("engine/crates/drift-flow/tests/apps/packages/site-packages");
    let packages = repo.beside("site-packages");
    copy(&fixture.join("fakehttp"), &packages.join("fakehttp"));
    copy(
        &fixture.join("fakehttp-1.2.3.dist-info"),
        &packages.join("fakehttp-1.2.3.dist-info"),
    );
}

#[test]
fn sync_says_which_calls_already_there_its_record_makes_break_and_accept_takes_them_as_debt() {
    let repo = folder();
    // Not installed and in no lock: what it does is not known, and
    // nothing blocks.
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // Installed and recorded: the call that was there holds, and
    // breaks the capability. Sync says so.
    install(&repo);
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(repo.read(".drift/effects.lock").contains("fakehttp"));
    assert!(ran.out.contains("app/reports.py:5"), "{ran:?}");
    assert!(ran.out.contains("one way to call out over HTTP"), "{ran:?}");
    assert!(
        ran.out.contains("drift capabilities sync --accept"),
        "{ran:?}"
    );
    // Said, and not accepted: they block now.
    assert!(!repo.root().join(".drift/accepted.toml").exists());
    assert_eq!(repo.check(&["check"]).code, 1);
    // Accepted as debt.
    let ran = repo.check(&["capabilities", "sync", "--accept"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("accepted 1"), "{ran:?}");
    let accepted = repo.read(".drift/accepted.toml");
    assert!(accepted.contains("app/reports.py:5"), "{accepted}");
    assert_eq!(repo.check(&["check"]).code, 0);
    // Nothing more to say, or to accept.
    let ran = repo.check(&["capabilities", "sync", "--accept"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("app/reports.py:5"), "{ran:?}");
}

#[test]
fn a_folder_with_nothing_to_record_and_no_lock_is_as_its_packages_are() {
    let repo = Repo::new();
    repo.write(
        "app.py",
        "import os\n\n\ndef home():\n    return os.getenv(\"HOME\")\n",
    );
    repo.commit("first");
    let ran = repo.check(&["capabilities", "sync", "--check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!repo.root().join(".drift/effects.lock").exists(), "{ran:?}");
}

/// A function pointed at on its first line is that function, though
/// the line starts with a word that is not in it (`export`).
#[test]
fn point_at_the_first_line_of_an_exported_function_is_that_function() {
    let repo = Repo::new();
    repo.write(
        "lib/utils.ts",
        "import * as crypto from \"crypto\";\n\nexport const randomHexString = (length: number): string => {\n  return crypto.randomBytes(Math.ceil(length / 2)).toString(\"hex\").slice(0, length);\n};\n",
    );
    repo.commit("first");
    for line in ["3", "4"] {
        let ran = repo.check(&["capabilities", "point", &format!("lib/utils.ts:{line}")]);
        assert_eq!(ran.code, 0, "{ran:?}");
        assert!(ran.out.contains("randomHexString"), "{ran:?}");
    }
}

/// `capabilities --json` counts lines from 1, as `drift check --json`
/// does (docs/gate.md).
#[test]
fn the_census_as_json_counts_lines_from_one() {
    let repo = Repo::new();
    repo.write(
        "app.py",
        "import os\n\n\ndef home():\n    return os.getenv(\"HOME\")\n",
    );
    repo.commit("first");
    let ran = repo.check(&["capabilities", "--json", "--capability", "config"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report: serde_json::Value = serde_json::from_str(&ran.out).expect("json");
    let way = &report["capabilities"][0]["groups"][0]["ways"][0];
    assert_eq!(way["place"], "app.py::home", "{report}");
    assert_eq!(way["shown"][0]["at"]["line"], 5, "{way}");
}

/// `capabilities explain` on a call of go-md2man's kind of name, one
/// whose package reads the environment only for itself: it says the
/// package uses what it reads inside, and it is not sure
/// (docs/flow.md, "Handed out").
#[test]
fn explain_says_a_package_reads_the_environment_only_for_itself() {
    let repo = Repo::new();
    let fixture = checkout().join("engine/crates/drift-flow/tests/apps/env_handed/go");
    copy(&fixture.join("gomod"), &repo.beside("gomod"));
    for file in ["go.mod", "main.go", ".drift/flow.toml"] {
        repo.write(
            file,
            &fs::read_to_string(fixture.join("app").join(file)).unwrap(),
        );
    }
    repo.commit("first");
    let ran = repo.check(&["capabilities", "explain", "main.go:6"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("fake.example/envpkg.Render reaches env (not sure)"),
        "{ran:?}"
    );
    assert!(
        ran.out.contains("uses inside, and does not hand out"),
        "{ran:?}"
    );
    let ran = repo.check(&["capabilities", "explain", "main.go:7"]);
    assert!(
        ran.out.contains("fake.example/envpkg.Token reaches env\n"),
        "{ran:?}"
    );
}
