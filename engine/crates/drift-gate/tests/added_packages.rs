//! New packages a commit adds beside what the manifests list
//! (docs/flow.md, "What a commit adds"): where a folder holds new
//! packages, a commit that names a package in a development
//! requirements file, among optional dependencies, in `setup.py`,
//! `setup.cfg`, a `Pipfile`, or a manifest below the top is refused at
//! its line unless the lock records it or a manifest of the commit
//! before named it. What stood when the folder was adopted is not held
//! against it: an untouched commit passes, and a check with no commit
//! to compare with says nothing of it.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use common::Repo;
use serde_json::json;

const DEV_BEFORE: &str = "mypy==1.10\nblack\n";

/// A Python folder adopted with a development file whose packages no
/// lock records, committed, with the hooks installed.
fn adopted() -> Repo {
    let repo = Repo::new();
    for (path, text) in [
        (
            ".drift/flow.toml",
            "[dependencies]\npython = [\"site-packages\"]\n",
        ),
        (".gitignore", "site-packages/\n"),
        ("main.py", "print(\"hello\")\n"),
        (
            "site-packages/PyYAML-6.0.1.dist-info/METADATA",
            "Metadata-Version: 2.1\nName: PyYAML\nVersion: 6.0.1\n\n",
        ),
        (
            "site-packages/PyYAML-6.0.1.dist-info/top_level.txt",
            "_yaml\nyaml\n",
        ),
        (
            "site-packages/yaml/__init__.py",
            "def load(text):\n    return text\n",
        ),
        // setup.py imports setuptools: installed as it is wherever pip
        // is, so that the lock records it and the import is held
        // against nothing (`[packages] imports`, which `gate init`
        // writes; docs/capabilities.md, Imports of a package).
        (
            "site-packages/setuptools-69.0.0.dist-info/METADATA",
            "Metadata-Version: 2.1\nName: setuptools\nVersion: 69.0.0\n\n",
        ),
        (
            "site-packages/setuptools/__init__.py",
            "def setup(**said):\n    return said\n",
        ),
        ("requirements.txt", "PyYAML==6.0.1\n"),
        ("requirements-dev.txt", DEV_BEFORE),
        (
            "setup.py",
            "from setuptools import setup\n\nsetup(\n    name=\"shop\",\n    \
             install_requires=[\"PyYAML==6.0.1\", \"click\"],\n)\n",
        ),
    ] {
        repo.write(path, text);
    }
    repo.commit("first");
    assert_eq!(repo.check(&["gate", "init"]).code, 0);
    assert_eq!(repo.check(&["capabilities", "sync"]).code, 0);
    // Adopted: what the development file and setup.py name that no
    // lock records (mypy, black, click) is not held against it.
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["counts"]["blocking"], json!(0));
    repo.commit("adopted");
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let status = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(status["unrecorded_dependencies"], json!(0), "{status}");
    repo
}

fn said(file: &str, line: u32, name: &str) -> String {
    format!(
        "new package not recorded: {file}:{line} adds {name}: run drift capabilities sync, or \
         drift capabilities record {name} --none"
    )
}

/// A commit that writes `text` to `file` is refused for adding `name`
/// at `line`, and nothing else.
fn refused(file: &str, text: &str, line: u32, name: &str) {
    let repo = adopted();
    let before = repo.git(&["rev-parse", "HEAD"]);
    repo.write(file, text);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "a new package"]);
    assert_ne!(ran.code, 0, "{file}: {ran:?}");
    assert!(ran.err.contains(&said(file, line, name)), "{file}: {ran:?}");
    assert!(
        ran.err.contains("Assertion \"New packages are recorded\""),
        "{file}: {ran:?}"
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before, "{file}");
    let report = repo
        .check(&["check", "--staged", "--base", "HEAD", "--json"])
        .json();
    assert_eq!(report["counts"]["blocking"], json!(1), "{file}: {report}");
}

#[test]
fn an_untouched_commit_passes_though_the_development_file_names_what_no_lock_records() {
    let repo = adopted();
    repo.write("main.py", "print(\"hello, again\")\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "no new package"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // And one that changes what a line asks of a package it named.
    repo.write("requirements-dev.txt", "mypy==1.11\nblack\n");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "a newer mypy"]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn a_package_added_to_a_development_file_is_refused_until_it_is_recorded() {
    let repo = adopted();
    let before = repo.git(&["rev-parse", "HEAD"]);
    repo.write(
        "requirements-dev.txt",
        &format!("{DEV_BEFORE}httpx==0.27.0\n"),
    );
    repo.write(
        "main.py",
        "import httpx\n\nprint(httpx.get(\"http://x\"))\n",
    );
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "httpx, for development"]);
    assert_ne!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains(&said("requirements-dev.txt", 3, "httpx")),
        "{ran:?}"
    );
    // Not what stood there.
    assert!(!ran.err.contains("adds mypy"), "{ran:?}");
    assert!(!ran.err.contains("adds click"), "{ran:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    // A check with no commit to compare with cannot say what was
    // added, and says nothing of it. What it does say is the import in
    // main.py, which is there whatever is compared with: `gate init`
    // holds the folder's imports to the lock (`[packages] imports`;
    // docs/capabilities.md, Imports of a package), and that is all
    // that breaks.
    let ran = repo.check(&["check", "--json"]);
    let report = ran.json();
    let breaks = report["breaks"].as_array().expect("breaks");
    assert!(
        !breaks
            .iter()
            .any(|one| one["requirement"] == "New packages are recorded"),
        "{report}"
    );
    assert_eq!(breaks.len(), 1, "{report}");
    assert_eq!(
        breaks[0]["requirement"],
        json!("Packages are imported where they are recorded"),
        "{report}"
    );
    assert_eq!(breaks[0]["file"], json!("main.py"), "{report}");
    assert!(
        !format!("{}{}", ran.out, ran.err).contains("adds httpx"),
        "{ran:?}"
    );
    // Recorded by a person, it passes.
    let ran = repo.check(&["capabilities", "record", "httpx", "--none"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        repo.read(".drift/effects.lock")
            .contains("name = \"httpx\""),
        "{}",
        repo.read(".drift/effects.lock")
    );
    // And the lock written again keeps what a person said.
    assert_eq!(repo.check(&["capabilities", "sync"]).code, 0);
    assert!(
        repo.read(".drift/effects.lock")
            .contains("name = \"httpx\""),
        "{}",
        repo.read(".drift/effects.lock")
    );
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "httpx, recorded"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_ne!(repo.git(&["rev-parse", "HEAD"]), before);
}

#[test]
fn a_package_added_among_optional_dependencies_is_refused() {
    refused(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"1.0\"\ndependencies = [\"PyYAML==6.0.1\"]\n\n\
         [project.optional-dependencies]\nhttp = [\"httpx==0.27.0\"]\n",
        7,
        "httpx",
    );
}

#[test]
fn a_package_added_to_setup_py_is_refused() {
    refused(
        "setup.py",
        "from setuptools import setup\n\nsetup(\n    name=\"shop\",\n    \
         install_requires=[\"PyYAML==6.0.1\", \"click\", \"httpx==0.27.0\"],\n)\n",
        5,
        "httpx",
    );
}

#[test]
fn a_package_added_to_setup_cfg_is_refused() {
    refused(
        "setup.cfg",
        "[options]\ninstall_requires =\n    PyYAML==6.0.1\n    httpx==0.27.0\n",
        4,
        "httpx",
    );
}

#[test]
fn a_package_added_to_a_pipfile_is_refused() {
    refused(
        "Pipfile",
        "[packages]\npyyaml = \"==6.0.1\"\nhttpx = \"==0.27.0\"\n",
        3,
        "httpx",
    );
}

#[test]
fn a_package_added_to_a_manifest_below_the_top_is_refused() {
    refused(
        "services/api/requirements.txt",
        "PyYAML==6.0.1\nhttpx==0.27.0\n",
        2,
        "httpx",
    );
}

#[test]
fn a_package_moved_to_another_manifest_is_not_added() {
    let repo = adopted();
    repo.git(&["rm", "-q", "requirements-dev.txt"]);
    repo.write("requirements/dev.txt", "black\nmypy==1.10\n");
    repo.write(
        "Pipfile",
        "[packages]\nclick = \"*\"\n\n[dev-packages]\nmypy = \"*\"\n",
    );
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "the development file, moved"]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn a_folder_without_the_switch_lets_one_through() {
    let repo = adopted();
    let rules = repo.read(".drift/flow.toml");
    repo.write(
        ".drift/flow.toml",
        &rules.replace("unrecorded = \"block\"", "unrecorded = \"allow\""),
    );
    repo.commit("the switch, off");
    repo.write(
        "requirements-dev.txt",
        &format!("{DEV_BEFORE}httpx==0.27.0\n"),
    );
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "httpx"]);
    assert_eq!(ran.code, 0, "{ran:?}");
}
