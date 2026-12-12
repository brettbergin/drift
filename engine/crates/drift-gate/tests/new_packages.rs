//! New packages: where a folder holds them (`[packages] unrecorded =
//! "block"` in `.drift/flow.toml`, which `drift gate init` writes), a
//! commit that adds a dependency `.drift/effects.lock` does not record
//! is refused at its line of the manifest, whatever drift could read of
//! the package; `drift capabilities sync` records each one that is
//! installed, and `drift capabilities record NAME --none` one that is
//! not. A folder adopted by `gate init` and `sync` has nothing
//! unrecorded, and one without the switch is as it was. One folder per
//! language, written by the test, with its packages laid out where its
//! language installs them: read, never run.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use common::Repo;
use serde_json::{Value, json};

/// How a dependency added is recorded.
enum Recorded {
    /// By a person: `drift capabilities record NAME --none`.
    AsNone,
    /// By `drift capabilities sync`, once these files say it is
    /// installed.
    BySync(&'static [(&'static str, &'static str)]),
}

/// A folder of one language, before and after a dependency is added.
struct Language {
    name: &'static str,
    /// The folder's files, its packages installed among them.
    files: &'static [(&'static str, &'static str)],
    /// The manifest, and what it says before and after.
    manifest: &'static str,
    before: &'static str,
    after: &'static str,
    /// The dependency added, as the lock names it, and its line.
    added: &'static str,
    line: u32,
    recorded: Recorded,
}

const IGNORED: &str = "node_modules/\nvendor/\n";

const JAVASCRIPT: Language = Language {
    name: "javascript",
    files: &[
        (".gitignore", IGNORED),
        ("index.js", "console.log(\"hello\");\n"),
        (
            "node_modules/left-pad/package.json",
            r#"{"name": "left-pad", "version": "1.3.0", "main": "index.js"}"#,
        ),
        (
            "node_modules/left-pad/index.js",
            "module.exports = function (text) { return \" \" + text; };\n",
        ),
    ],
    manifest: "package.json",
    before: "{\n  \"name\": \"app\",\n  \"dependencies\": {\n    \"left-pad\": \"1.3.0\"\n  }\n}\n",
    after: "{\n  \"name\": \"app\",\n  \"dependencies\": {\n    \"left-pad\": \"1.3.0\",\n    \"is-even\": \"1.0.0\"\n  }\n}\n",
    added: "is-even",
    line: 5,
    recorded: Recorded::AsNone,
};

const PYTHON: Language = Language {
    name: "python",
    files: &[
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
    ],
    manifest: "requirements.txt",
    before: "PyYAML==6.0.1\n",
    after: "PyYAML==6.0.1\nrequests==2.32.3\n",
    added: "requests",
    line: 2,
    recorded: Recorded::BySync(&[
        (
            "site-packages/requests-2.32.3.dist-info/METADATA",
            "Metadata-Version: 2.1\nName: requests\nVersion: 2.32.3\n\n",
        ),
        (
            "site-packages/requests-2.32.3.dist-info/top_level.txt",
            "requests\n",
        ),
        (
            "site-packages/requests/__init__.py",
            "def get(url):\n    return url\n",
        ),
    ]),
};

const GO: Language = Language {
    name: "go",
    files: &[
        (".gitignore", IGNORED),
        ("main.go", "package main\n\nfunc main() {}\n"),
        (
            "vendor/modules.txt",
            "# github.com/pkg/errors v0.9.1\n## explicit\ngithub.com/pkg/errors\n",
        ),
        (
            "vendor/github.com/pkg/errors/errors.go",
            "package errors\n\nfunc New(text string) error { return nil }\n",
        ),
    ],
    manifest: "go.mod",
    before: "module example.com/app\n\ngo 1.22\n\nrequire (\n\tgithub.com/pkg/errors v0.9.1\n)\n",
    after: "module example.com/app\n\ngo 1.22\n\nrequire (\n\tgithub.com/pkg/errors v0.9.1\n\tgithub.com/google/uuid v1.6.0\n)\n",
    added: "github.com/google/uuid",
    line: 7,
    recorded: Recorded::AsNone,
};

const RUST: Language = Language {
    name: "rust",
    files: &[
        (".gitignore", IGNORED),
        ("src/main.rs", "fn main() {}\n"),
        (
            "vendor/itoa/Cargo.toml",
            "[package]\nname = \"itoa\"\nversion = \"1.0.11\"\n",
        ),
        (
            "vendor/itoa/src/lib.rs",
            "pub fn fmt(value: u64) -> u64 {\n    value\n}\n",
        ),
    ],
    manifest: "Cargo.toml",
    before: "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nitoa = \"1\"\n",
    after: "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nitoa = \"1\"\nmemchr = \"2\"\n",
    added: "memchr",
    line: 8,
    recorded: Recorded::BySync(&[
        (
            "vendor/memchr/Cargo.toml",
            "[package]\nname = \"memchr\"\nversion = \"2.7.4\"\n",
        ),
        (
            "vendor/memchr/src/lib.rs",
            "pub fn find(needle: u8, haystack: &[u8]) -> bool {\n    haystack.contains(&needle)\n}\n",
        ),
    ]),
};

const RUBY: Language = Language {
    name: "ruby",
    files: &[
        (".gitignore", IGNORED),
        ("app.rb", "class App\nend\n"),
        (
            "Gemfile.lock",
            "GEM\n  remote: https://rubygems.org/\n  specs:\n    rack (3.0.0)\n\nPLATFORMS\n  ruby\n\n\
             DEPENDENCIES\n  rack\n\nBUNDLED WITH\n   2.5.0\n",
        ),
        (
            "vendor/bundle/ruby/3.3.0/gems/rack-3.0.0/lib/rack.rb",
            "module Rack\n  def self.version\n    \"3.0.0\"\n  end\nend\n",
        ),
    ],
    manifest: "Gemfile",
    before: "source \"https://rubygems.org\"\n\ngem \"rack\"\n",
    after: "source \"https://rubygems.org\"\n\ngem \"rack\"\ngem \"faraday\"\n",
    added: "faraday",
    line: 4,
    recorded: Recorded::AsNone,
};

/// The requirement new packages break, as a check sums it up.
fn new_packages(report: &Value) -> Value {
    report["requirements"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .find(|requirement| requirement["name"] == "New packages are recorded")
        .cloned()
        .unwrap_or_else(|| panic!("no requirement of new packages: {report}"))
}

/// The folder of `language`, committed, adopted (`gate init`, then
/// `capabilities sync`), committed again, with the hooks installed.
fn adopted(language: &Language) -> Repo {
    let repo = Repo::new();
    for (path, text) in language.files {
        repo.write(path, text);
    }
    repo.write(language.manifest, language.before);
    repo.commit("first");
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{}: {ran:?}", language.name);
    assert!(
        ran.out.contains("[packages] unrecorded = \"block\""),
        "{}: {ran:?}",
        language.name
    );
    assert!(
        ran.out.contains("drift capabilities sync"),
        "{}: {ran:?}",
        language.name
    );
    assert!(
        repo.read(".drift/flow.toml")
            .contains("[packages]\nunrecorded = \"block\"\n"),
        "{}",
        language.name
    );
    // Before the lock records them, what the manifest lists is new.
    let report = repo.check(&["check", "--json"]).json();
    assert_eq!(new_packages(&report)["broken"], json!(1), "{report}");
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{}: {ran:?}", language.name);
    // Adopted: nothing unrecorded, nothing broken.
    let ran = repo.check(&["check", "--json"]);
    assert_eq!(ran.code, 0, "{}: {ran:?}", language.name);
    let report = ran.json();
    assert_eq!(new_packages(&report)["broken"], json!(0), "{report}");
    assert_eq!(report["counts"]["blocking"], json!(0), "{report}");
    repo.commit("adopted");
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let status = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(status["unrecorded_dependencies"], json!(0), "{status}");
    assert_eq!(status["new_packages"], json!("block"), "{status}");
    repo
}

/// What the hook says of a commit that adds `language`'s dependency.
fn said(language: &Language) -> String {
    format!(
        "new package not recorded: {}:{} adds {}: run drift capabilities sync, or drift \
         capabilities record {} --none",
        language.manifest, language.line, language.added, language.added
    )
}

fn added_is_refused_then_recorded_passes(language: &Language) {
    let repo = adopted(language);
    let before = repo.git(&["rev-parse", "HEAD"]);
    repo.write(language.manifest, language.after);
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "a new dependency"]);
    assert_ne!(ran.code, 0, "{}: {ran:?}", language.name);
    assert!(
        ran.err.contains(&said(language)),
        "{}: {ran:?}",
        language.name
    );
    assert!(
        ran.err.contains("Assertion \"New packages are recorded\""),
        "{}: {ran:?}",
        language.name
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    // As drift check says it, and the status counts it.
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 1, "{}: {ran:?}", language.name);
    assert!(
        ran.out.contains(&said(language)),
        "{}: {ran:?}",
        language.name
    );
    let status = repo.check(&["gate", "status", "--json"]).json();
    assert_eq!(status["unrecorded_dependencies"], json!(1), "{status}");
    // Recorded, it passes.
    match &language.recorded {
        Recorded::AsNone => {
            let ran = repo.check(&["capabilities", "record", language.added, "--none"]);
            assert_eq!(ran.code, 0, "{}: {ran:?}", language.name);
            assert!(
                ran.out.contains(&format!(
                    "{} is added, declared to reach nothing",
                    language.added
                )),
                "{}: {ran:?}",
                language.name
            );
        }
        Recorded::BySync(installed) => {
            for (path, text) in *installed {
                repo.write(path, text);
            }
            let ran = repo.check(&["capabilities", "sync"]);
            assert_eq!(ran.code, 0, "{}: {ran:?}", language.name);
        }
    }
    let lock = repo.read(".drift/effects.lock");
    assert!(
        lock.contains(&format!("name = \"{}\"", language.added)),
        "{}: {lock}",
        language.name
    );
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "a new dependency, recorded"]);
    assert_eq!(ran.code, 0, "{}: {ran:?}", language.name);
    assert_ne!(repo.git(&["rev-parse", "HEAD"]), before);
}

#[test]
fn a_new_javascript_dependency_is_refused_at_its_line_until_it_is_recorded() {
    added_is_refused_then_recorded_passes(&JAVASCRIPT);
}

#[test]
fn a_new_python_requirement_is_refused_at_its_line_until_sync_records_it() {
    added_is_refused_then_recorded_passes(&PYTHON);
}

#[test]
fn a_new_go_module_is_refused_at_its_line_until_it_is_recorded() {
    added_is_refused_then_recorded_passes(&GO);
}

#[test]
fn a_new_rust_crate_is_refused_at_its_line_until_sync_records_it() {
    added_is_refused_then_recorded_passes(&RUST);
}

#[test]
fn a_new_gem_is_refused_at_its_line_until_it_is_recorded() {
    added_is_refused_then_recorded_passes(&RUBY);
}

#[test]
fn a_folder_without_the_switch_lets_a_new_dependency_through() {
    for init in [
        &[
            "gate",
            "init",
            "--unrecorded",
            "allow",
            "--imports",
            "allow",
        ][..],
        &["gate", "init", "--dry-run"][..],
    ] {
        let repo = Repo::new();
        for (path, text) in JAVASCRIPT.files {
            repo.write(path, text);
        }
        repo.write(JAVASCRIPT.manifest, JAVASCRIPT.before);
        repo.commit("first");
        let ran = repo.check(init);
        assert_eq!(ran.code, 0, "{init:?}: {ran:?}");
        assert!(
            !repo.root().join(".drift/flow.toml").exists(),
            "{init:?}: nothing is written"
        );
        assert_eq!(repo.check(&["capabilities", "sync"]).code, 0);
        repo.commit("a lock, and no switch");
        assert_eq!(repo.check(&["gate", "install"]).code, 0);
        let status = repo.check(&["gate", "status", "--json"]).json();
        assert_eq!(status["new_packages"], json!("allow"), "{status}");
        repo.write(JAVASCRIPT.manifest, JAVASCRIPT.after);
        repo.git(&["add", "-A"]);
        let ran = repo.try_git(&["commit", "-q", "-m", "a new dependency"]);
        assert_eq!(ran.code, 0, "{init:?}: {ran:?}");
        let status = repo.check(&["gate", "status", "--json"]).json();
        assert_eq!(status["unrecorded_dependencies"], json!(1), "{status}");
        let ran = repo.check(&["check", "--json"]);
        assert_eq!(ran.code, 0, "{init:?}: {ran:?}");
    }
}

#[test]
fn record_takes_several_packages_and_refuses_what_the_lock_records_already() {
    let repo = adopted(&JAVASCRIPT);
    repo.write(
        "package.json",
        "{\n  \"dependencies\": {\n    \"left-pad\": \"1.3.0\",\n    \"is-even\": \"1.0.0\",\n    \"is-odd\": \"3.0.1\"\n  }\n}\n",
    );
    let ran = repo.check(&["capabilities", "record", "is-even", "is-odd", "--none"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("is-even is added"), "{ran:?}");
    assert!(ran.out.contains("is-odd is added"), "{ran:?}");
    let ran = repo.check(&["capabilities", "record", "is-even", "--none"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("records is-even already"), "{ran:?}");
    // Only as reaching nothing: what an installed one reaches is read.
    let ran = repo.check(&["capabilities", "record", "left-pad"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("--none"), "{ran:?}");
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn sync_says_what_the_manifests_list_that_is_installed_nowhere_and_how_to_record_it() {
    let repo = Repo::new();
    for (path, text) in JAVASCRIPT.files {
        repo.write(path, text);
    }
    repo.write(JAVASCRIPT.manifest, JAVASCRIPT.after);
    repo.commit("first");
    let ran = repo.check(&["capabilities", "sync"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("package.json:5 is-even"),
        "what is not installed is said: {ran:?}"
    );
    assert!(
        ran.out.contains("drift capabilities record is-even --none"),
        "{ran:?}"
    );
    let report = repo.check(&["capabilities", "sync", "--json"]).json();
    assert_eq!(
        report["not_recorded"][0]["name"],
        json!("is-even"),
        "{report}"
    );
}
