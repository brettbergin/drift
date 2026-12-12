//! What stands when a folder is adopted is debt, whatever the rule
//! (docs/gate.md, "After it, `drift check` exits 0"): after `drift gate
//! init` and `drift capabilities sync`, a check with nothing to compare
//! with passes, though the folder imports a package the lock does not
//! record, holds a file drift cannot read, and names a package in a
//! development manifest. Only what a commit adds blocks: a new import
//! of a package the lock does not record is refused.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use std::fs;

use common::Repo;
use serde_json::{Value, json};

/// A package as pip installs it, with one function.
fn install(repo: &Repo, name: &str, function: &str) {
    repo.write(
        &format!("site-packages/{name}-1.0.dist-info/METADATA"),
        &format!("Metadata-Version: 2.1\nName: {name}\nVersion: 1.0\n\n"),
    );
    repo.write(
        &format!("site-packages/{name}/__init__.py"),
        &format!("def {function}(*args):\n    return args\n"),
    );
}

/// A Python file that is not UTF-8.
fn latin1(repo: &Repo, path: &str) {
    let mut bytes = b"# caf\x01: a ping\ndef ping(host):\n    return host\n".to_vec();
    let at = bytes.iter().position(|byte| *byte == 1).unwrap();
    bytes[at] = 0xe9;
    assert!(std::str::from_utf8(&bytes).is_err());
    let whole = repo.root().join(path);
    fs::create_dir_all(whole.parent().unwrap()).unwrap();
    fs::write(whole, bytes).unwrap();
}

/// A service as it is before drift: structlog installed and imported,
/// three packages imported that are installed nowhere (one taken in
/// by its name), a file that is
/// not UTF-8, and a development manifest that names what no lock will
/// record.
fn service() -> Repo {
    let repo = Repo::new();
    repo.write(".gitignore", "site-packages/\n");
    repo.write(
        ".drift/flow.toml",
        "[dependencies]\npython = [\"site-packages\"]\n",
    );
    install(&repo, "structlog", "get_logger");
    repo.write("app/__init__.py", "");
    repo.write(
        "app/audit.py",
        "import structlog\n\n\ndef audit(what):\n    structlog.get_logger().info(what)\n",
    );
    repo.write(
        "app/old.py",
        "import legacything\n\n\ndef old():\n    return legacything.run()\n",
    );
    repo.write(
        "app/older.py",
        "import legacything\nfrom dusty import thing\n\n\ndef older():\n    return thing(legacything)\n",
    );
    // One taken in by its name, where it is used.
    repo.write(
        "app/lazy.py",
        "import importlib\n\n\ndef lazy():\n    return importlib.import_module(\"lazything\").run()\n",
    );
    latin1(&repo, "app/cafe.py");
    repo.write("requirements.txt", "structlog==1.0\n");
    repo.write("requirements-dev.txt", "mypy==1.10\n");
    repo.commit("the service");
    repo
}

fn blocking(report: &Value) -> Vec<&Value> {
    report["breaks"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .filter(|one| one["status"] == "blocking")
        .collect()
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
fn a_folder_just_adopted_checks_clean_with_nothing_to_compare_with() {
    let repo = service();
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let rules = repo.read(".drift/flow.toml");
    assert!(rules.contains("imports = \"recorded\""), "{rules}");
    assert!(rules.contains("unread = \"block\""), "{rules}");
    assert!(rules.contains("unrecorded = \"block\""), "{rules}");
    // What is imported and installed nowhere is accepted as it stands,
    // once a package, and said.
    assert!(
        ran.out.contains("legacything")
            && ran.out.contains("dusty")
            && ran.out.contains("lazything"),
        "{ran:?}"
    );
    let accepted = repo.read(".drift/accepted.toml");
    assert_eq!(
        accepted
            .matches("requirement = \"Packages are imported where they are recorded\"")
            .count(),
        3,
        "{accepted}"
    );
    // Not what is installed, which the lock is to record.
    assert!(!ran.out.contains("imports structlog"), "{ran:?}");
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        repo.read(".drift/effects.lock")
            .contains("name = \"structlog\""),
        "{}",
        repo.read(".drift/effects.lock")
    );

    // Nothing to compare with: nothing blocks, of any rule.
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report = ran.json();
    assert_eq!(report["counts"]["blocking"], json!(0), "{report}");
    assert_eq!(report["counts"]["accepted"], json!(3), "{report}");
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // And init again accepts nothing twice.
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(repo.read(".drift/accepted.toml"), accepted);

    repo.commit("adopted");
    assert_eq!(repo.check(&["gate", "install"]).code, 0);

    // What stood may be imported again: the same break, of a package.
    let (went, said) = commits(
        &repo,
        "app/oldest.py",
        "import legacything\n\n\ndef oldest():\n    return legacything.run()\n",
    );
    assert!(went, "{said}");
    // A package no lock records, imported by a commit, is refused.
    let (went, said) = commits(
        &repo,
        "app/new.py",
        "import brandnew\n\n\ndef new():\n    return brandnew.run()\n",
    );
    assert!(!went, "{said}");
    assert!(
        said.contains(
            "package not recorded: app/new.py:1 imports brandnew, which .drift/effects.lock \
             does not record"
        ),
        "{said}"
    );
    // And with nothing to compare with, that one blocks, alone.
    repo.write(
        "app/new.py",
        "import brandnew\n\n\ndef new():\n    return brandnew.run()\n",
    );
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let report = ran.json();
    let new = blocking(&report);
    assert_eq!(new.len(), 1, "{report}");
    assert_eq!(
        new[0]["package"],
        json!({"language": "python", "name": "brandnew"}),
        "{report}"
    );
    // A file that cannot be read, added by a commit, is refused too.
    fs::remove_file(repo.root().join("app/new.py")).unwrap();
    latin1(&repo, "app/creme.py");
    repo.git(&["add", "-A"]);
    let before = repo.git(&["rev-parse", "HEAD"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "not UTF-8"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
}

/// A package only the one way's place imports when the lock is written
/// is held there; one imported elsewhere too at adoption is held to no
/// place, so nothing that stands breaks the capability's rule.
#[test]
fn a_package_imported_outside_the_one_way_at_adoption_is_held_to_no_place() {
    let repo = Repo::new();
    repo.write(".gitignore", "site-packages/\n");
    install(&repo, "requests", "get");
    repo.write("app/__init__.py", "");
    repo.write("app/net/__init__.py", "");
    repo.write(
        "app/net/client.py",
        "import requests\n\n\ndef request(url):\n    return requests.get(url)\n",
    );
    repo.write(
        "app/rates.py",
        "import requests\n\n\ndef rates(url):\n    return requests.get(url)\n",
    );
    repo.write("requirements.txt", "requests==1.0\n");
    repo.commit("the service");
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname = \"one way to call out over HTTP\"\ncapability = \"http\"\n\
         only_in = [\"app/net/client.py::request\"]\nmessage = \"use app.net.client.request\"\n\n\
         [dependencies]\npython = [\"site-packages\"]\n",
    );
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        repo.read(".drift/flow.toml")
            .contains("imports = \"recorded\""),
        "{}",
        repo.read(".drift/flow.toml")
    );
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let lock = repo.read(".drift/effects.lock");
    assert!(lock.contains("name = \"requests\""), "{lock}");
    assert!(!lock.contains("imported_in"), "{lock}");
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["counts"]["blocking"], json!(0), "{ran:?}");
}

/// A way chosen as the folder is adopted, with calls that break it
/// today and imports that stand: both are accepted, in the one file,
/// and neither takes the other's entries out.
#[test]
fn a_way_chosen_at_adoption_keeps_its_debt_beside_the_imports_that_stand() {
    let repo = Repo::new();
    repo.write("app/__init__.py", "");
    repo.write("app/net/__init__.py", "");
    repo.write(
        "app/net/client.py",
        "import http.client\n\n\ndef request(host):\n    \
         return http.client.HTTPSConnection(host).request(\"GET\", \"/\")\n",
    );
    repo.write(
        "app/billing.py",
        "import http.client\n\nimport legacything\n\n\ndef charge(host):\n    legacything.run()\n    \
         return http.client.HTTPSConnection(host).request(\"POST\", \"/charge\")\n",
    );
    repo.write(
        "app/old.py",
        "import http.client\n\nfrom dusty import thing\n\n\ndef old(host):\n    thing()\n    \
         return http.client.HTTPConnection(host).request(\"HEAD\", \"/\")\n",
    );
    repo.commit("the service");
    let ran = repo.check(&[
        "gate",
        "init",
        "--capability",
        "http=app/net/client.py::request",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let rules = repo.read(".drift/flow.toml");
    assert!(rules.contains("capability = \"http\""), "{rules}");
    assert!(rules.contains("imports = \"recorded\""), "{rules}");
    let accepted = repo.read(".drift/accepted.toml");
    let of = |requirement: &str| {
        accepted
            .lines()
            .filter(|line| line.starts_with("requirement = ") && line.contains(requirement))
            .count()
    };
    assert_eq!(
        of("Packages are imported where they are recorded"),
        2,
        "{accepted}"
    );
    let entries = accepted.matches("[[accepted]]").count();
    assert!(
        entries >= 4,
        "the calls that break the way are accepted too: {accepted}"
    );
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report = ran.json();
    assert_eq!(report["counts"]["blocking"], json!(0), "{report}");
    assert_eq!(report["counts"]["accepted"], json!(entries), "{report}");
    // The same with a family chosen beside it: nothing is taken out.
    let ran = repo.check(&["gate", "init", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(repo.read(".drift/accepted.toml"), accepted);
}
