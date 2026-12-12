//! `drift capabilities sync`: what recording a folder's packages in
//! `.drift/effects.lock` does to calls already in the folder. A call
//! of a package the lock did not record is not held; once recorded, it
//! is still a suggestion, said and not blocking, until a person
//! confirms what it reaches (`drift capabilities confirm`). Then a
//! certain one holds, and where it is outside a held capability's
//! places it breaks it. Sync and confirm say so, and `--accept`
//! accepts them as debt.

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
fn sync_says_which_calls_already_there_a_confirmation_makes_break_and_accept_takes_them_as_debt() {
    let repo = folder();
    // Not installed and in no lock: what it does is not known, and
    // nothing blocks.
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // Installed and recorded: what drift read is a suggestion until a
    // person confirms it. Sync says the call that would break.
    install(&repo);
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(repo.read(".drift/effects.lock").contains("fakehttp"));
    assert!(ran.out.contains("once a person confirms"), "{ran:?}");
    assert!(ran.out.contains("app/reports.py:5"), "{ran:?}");
    assert!(
        ran.out
            .contains("drift capabilities confirm fakehttp net.http"),
        "{ran:?}"
    );
    assert!(!ran.out.contains("They block"), "{ran:?}");
    assert_eq!(repo.check(&["check"]).code, 0);
    // Review lists it, with what to run.
    let ran = repo.check(&["capabilities", "review"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("fakehttp 1.2.3 (recorded in the lock)"),
        "{ran:?}"
    );
    assert!(
        ran.out
            .contains("to confirm: drift capabilities confirm fakehttp net.http"),
        "{ran:?}"
    );
    // Confirmed by a person: the call that was there holds, and breaks
    // the capability. Confirm says so.
    let ran = repo.check(&["capabilities", "confirm", "fakehttp", "net.http"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        repo.read(".drift/effects.lock")
            .contains("confirmed = [\"net.http\"]")
    );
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
    // A confirmation of what the lock does not record is refused.
    let ran = repo.check(&["capabilities", "confirm", "fakehttp", "net"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    // Taken back: said again, and blocking nothing.
    let ran = repo.check(&["capabilities", "unconfirm", "fakehttp"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("took back net.http"), "{ran:?}");
    assert!(!repo.read(".drift/effects.lock").contains("confirmed ="));
}

/// A call that would break a held capability once a person confirmed
/// what its package reaches is said apart from what is not sure, with
/// what to run, and never blocks: by `drift check`, as JSON, and by the
/// hook on a pass, which says only what the change brings.
#[test]
fn a_call_that_waits_for_a_confirmation_is_said_apart_and_never_blocks() {
    let repo = folder();
    install(&repo);
    assert_eq!(repo.check(&["capabilities", "sync"]).code, 0);
    repo.commit("record fakehttp");
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("Not confirmed (drift read what these packages do"),
        "{ran:?}"
    );
    assert!(
        ran.out.contains(
            "app/reports.py:5:12: calls fakehttp.get, would break 'http' if fakehttp net.http \
             were confirmed: drift capabilities confirm fakehttp net.http"
        ),
        "{ran:?}"
    );
    assert!(!ran.out.contains("Not sure ("), "{ran:?}");
    assert!(ran.out.contains("; 1 not confirmed."), "{ran:?}");
    let report = repo.check(&["check", "--json"]).json();
    assert_eq!(report["counts"]["not_confirmed"], 1, "{report}");
    assert_eq!(report["counts"]["blocking"], 0, "{report}");
    assert_eq!(
        report["not_sure"][0]["capability"]["unconfirmed"]["command"],
        "drift capabilities confirm fakehttp net.http",
        "{report}"
    );
    // The hook, on a pass: what the change brings, a line each, apart.
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    repo.write(
        "app/feed.py",
        "import fakehttp\n\n\ndef feed(url):\n    return fakehttp.get(url)\n",
    );
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "feed"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains(
            "drift gate: not confirmed: app/feed.py:5 calls fakehttp.get, would break 'http' if \
             fakehttp net.http were confirmed: drift capabilities confirm fakehttp net.http"
        ),
        "{ran:?}"
    );
    assert!(!ran.err.contains("app/reports.py"), "{ran:?}");
    assert!(
        ran.err
            .contains("drift gate (pre-commit): passed; 1 not confirmed in this change"),
        "{ran:?}"
    );
}

/// `drift gate status` counts the packages the lock records as drift
/// read them whose effects that carry a capability nobody confirmed:
/// their calls do not block until a person does.
#[test]
fn status_counts_the_packages_that_wait_for_a_confirmation() {
    let repo = folder();
    install(&repo);
    assert_eq!(repo.check(&["capabilities", "sync"]).code, 0);
    repo.commit("record fakehttp");
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let ran = repo.check(&["gate", "status"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains(
            "1 package the lock records as drift read it reaches what a capability is, and \
             nobody confirmed it: its calls do not block until a person does (drift \
             capabilities review)."
        ),
        "{ran:?}"
    );
    let status = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(status["unconfirmed_packages"], 1, "{status}");
    assert_eq!(status["ok"], true, "{status}");
    // Confirmed: nothing waits.
    let ran = repo.check(&["capabilities", "confirm", "fakehttp", "net.http"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let ran = repo.check(&["gate", "status"]);
    assert!(!ran.out.contains("nobody confirmed"), "{ran:?}");
    let status = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(status["unconfirmed_packages"], 0, "{status}");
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
    // Token hands what it reads out, and so reads the configuration;
    // read where it is installed, it holds once a person confirms it.
    let ran = repo.check(&["capabilities", "explain", "main.go:7"]);
    assert!(
        ran.out
            .contains("fake.example/envpkg.Token reaches env (not confirmed)\n"),
        "{ran:?}"
    );
}

/// A folder whose code calls a cipher written in JavaScript, which
/// reaches no door: the census suggests claiming it, `claim` writes the
/// claim, and the claim then holds in the gate. `dismiss` says a
/// package is not a capability's.
#[test]
fn the_census_suggests_unclaimed_packages_and_claim_and_dismiss_write_them() {
    let repo = Repo::new();
    repo.write(
        "node_modules/crypto-js/package.json",
        "{\"name\": \"crypto-js\", \"version\": \"4.2.0\", \"main\": \"index.js\"}\n",
    );
    repo.write(
        "node_modules/crypto-js/index.js",
        "function encrypt(message, key) {\n  let out = '';\n  for (let i = 0; i < message.length; i++) {\n    out += String.fromCharCode(message.charCodeAt(i) ^ key.charCodeAt(i % key.length));\n  }\n  return out;\n}\n\nfunction decrypt(message, key) {\n  return encrypt(message, key);\n}\n\nexports.encrypt = encrypt;\nexports.decrypt = decrypt;\n",
    );
    repo.write(
        "seal.js",
        "const CryptoJS = require('crypto-js');\n\nfunction seal(data, key) {\n  return CryptoJS.encrypt(data, key);\n}\n\nmodule.exports = { seal };\n",
    );
    repo.write(
        "open.js",
        "const CryptoJS = require('crypto-js');\n\nfunction unseal(data, key) {\n  return CryptoJS.decrypt(data, key);\n}\n\nmodule.exports = { unseal };\n",
    );
    repo.commit("first");
    let ran = repo.check(&["capabilities"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("Unclaimed packages"), "{}", ran.out);
    assert!(
        ran.out
            .contains("crypto-js 4.2.0: reaches no door: code of its own; 2 files, 2 calls"),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains("could be: encryption (decrypt, encrypt)"),
        "{}",
        ran.out
    );
    // Dismissed for encryption, it is suggested for nothing else.
    let ran = repo.check(&["capabilities", "dismiss", "crypto-js", "encryption"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        repo.read(".drift/flow.toml")
            .contains("dismissed_packages = [\"crypto-js\"]"),
        "{}",
        repo.read(".drift/flow.toml")
    );
    let ran = repo.check(&["capabilities"]);
    assert!(!ran.out.contains("Unclaimed packages"), "{}", ran.out);
    // Claimed: its calls are encryption, and a requirement holds them.
    let ran = repo.check(&["capabilities", "claim", "crypto-js", "encryption"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("crypto-js is claimed for encryption"),
        "{}",
        ran.out
    );
    let rules = repo.read(".drift/flow.toml");
    assert!(rules.contains("packages = [\"crypto-js\"]"), "{rules}");
    assert!(!rules.contains("dismissed_packages"), "{rules}");
    let ran = repo.check(&["capabilities", "--capability", "encryption"]);
    assert!(
        ran.out.contains("Encryption (encryption): 2 ways, 2 sure"),
        "{}",
        ran.out
    );
    repo.write(
        ".drift/flow.toml",
        &format!(
            "{rules}\n[[require]]\nname = \"one way to encrypt\"\ncapability = \"encryption\"\n\
             only_in = [\"seal.js::seal\"]\n"
        ),
    );
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("open.js:4"), "{ran:?}");
    // A word that is not one is refused.
    let ran = repo.check(&["capabilities", "claim", "crypto-js"]);
    assert_eq!(ran.code, 2, "{ran:?}");
}
