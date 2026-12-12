//! What a folder's manifests say it depends on directly, and which of
//! those its effects lock does not record (docs/flow.md, "New
//! packages"). It is a lookup: the manifests' text and the lock's,
//! nothing installed and nothing read of any package. Each dependency
//! is placed at its line, so that a new one is shown where it was
//! added.

use std::collections::BTreeMap;

use drift_flow::{
    Breaks, Dependency, Edit, Left, Lock, LockedHow, NEW_PACKAGES, Project, dependencies, edit,
    is_manifest, new_package_breaks, unrecorded_dependencies,
};

/// The dependencies the folder of `files` (path, text) lists, each as
/// `language name file:line`, lines from 1.
fn listed(files: &[(&str, &str)]) -> Vec<String> {
    listed_with(files, &Left::of(None))
}

fn listed_with(files: &[(&str, &str)], left: &Left) -> Vec<String> {
    let texts: BTreeMap<String, String> = files
        .iter()
        .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
        .collect();
    let paths: Vec<String> = texts.keys().cloned().collect();
    said(&dependencies(&paths, left, &|path| {
        texts.get(path).cloned()
    }))
}

fn said(found: &[Dependency]) -> Vec<String> {
    found
        .iter()
        .map(|one| {
            format!(
                "{} {} {}:{}",
                one.language,
                one.name,
                one.file,
                one.at.line + 1
            )
        })
        .collect()
}

/// The line, from 1, of the first line of `text` that holds `needle`.
fn line(text: &str, needle: &str) -> usize {
    text.lines()
        .position(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("{needle} is not in the text"))
        + 1
}

const PACKAGE_JSON: &str = r#"{
  "name": "app",
  "version": "1.0.0",
  "dependencies": {
    "express": "^4.18.0",
    "@acme/env": "0.3.0",
    "shared": "workspace:*",
    "local": "file:../local",
    "beside": "../beside"
  },
  "optionalDependencies": { "fsevents": "2.3.0" },
  "devDependencies": {
    "jest": "29.0.0"
  },
  "peerDependencies": { "react": "18" },
  "scripts": { "dependencies": "echo not one" }
}
"#;

#[test]
fn a_package_json_lists_its_dependencies_and_optional_ones_not_dev_peer_or_local() {
    let text = PACKAGE_JSON;
    assert_eq!(
        listed(&[("package.json", text)]),
        [
            format!("javascript express package.json:{}", line(text, "express")),
            format!(
                "javascript @acme/env package.json:{}",
                line(text, "@acme/env")
            ),
            format!(
                "javascript fsevents package.json:{}",
                line(text, "fsevents")
            ),
        ]
    );
}

#[test]
fn a_package_json_further_in_counts_as_far_as_drift_reads_packages_and_not_others_code() {
    let frontend = "{\n  \"dependencies\": {\n    \"left-pad\": \"1.3.0\"\n  }\n}\n";
    let files = [
        ("frontend/package.json", frontend),
        ("node_modules/express/package.json", frontend),
        ("vendor/thing/package.json", frontend),
        ("test/fixtures/app/package.json", frontend),
        ("a/b/c/d/package.json", frontend),
        ("frontend/dist/package.json", frontend),
    ];
    assert_eq!(
        listed(&files),
        ["javascript left-pad frontend/package.json:3"]
    );
    // What the folder leaves out (ignore) is not its own.
    let project = Project::parse("ignore = [\"frontend/**\"]\n").unwrap();
    assert!(listed_with(&files, &Left::of(Some(&project))).is_empty());
}

const REQUIREMENTS: &str = "\
# what the app needs
Flask==2.2.5
PyYAML>=6 ; python_version > \"3\"
requests[security]==2.0  # trailing
-r requirements-base.txt
-e .
git+https://github.com/x/y.git#egg=yfork
./local/pkg
pkg-b @ https://example.com/pkg_b.whl
--hash=sha256:abc
";

const PYPROJECT: &str = r#"[project]
name = "x"
dependencies = [
    "Django>=5",
    'python-dateutil',
]

[project.optional-dependencies]
dev = ["ruff"]

[tool.poetry.dependencies]
python = "^3.11"
boto3 = "^1"
mylib = { path = "../mylib" }

[dependency-groups]
dev = ["pytest"]
"#;

#[test]
fn python_lists_its_requirements_and_pyproject_and_not_what_is_for_development() {
    let found = listed(&[
        ("requirements.txt", REQUIREMENTS),
        ("requirements_testing.txt", "pytest==8\n"),
        ("requirements-dev.txt", "ruff\n"),
        ("requirements/base.txt", "gunicorn\n"),
        ("requirements/docs.txt", "mkdocs\n"),
        ("pyproject.toml", PYPROJECT),
        ("app/requirements.txt", "notroot\n"),
    ]);
    let text = REQUIREMENTS;
    assert_eq!(
        found,
        [
            format!("python Django pyproject.toml:{}", line(PYPROJECT, "Django")),
            format!(
                "python python-dateutil pyproject.toml:{}",
                line(PYPROJECT, "dateutil")
            ),
            format!("python boto3 pyproject.toml:{}", line(PYPROJECT, "boto3")),
            format!("python Flask requirements.txt:{}", line(text, "Flask")),
            format!("python PyYAML requirements.txt:{}", line(text, "PyYAML")),
            format!(
                "python requests requirements.txt:{}",
                line(text, "requests")
            ),
            format!("python yfork requirements.txt:{}", line(text, "egg=yfork")),
            format!("python pkg-b requirements.txt:{}", line(text, "pkg-b")),
            "python gunicorn requirements/base.txt:1".to_string(),
        ]
    );
}

const GO_MOD: &str = "\
module example.com/app

go 1.22

require github.com/single/dep v1.0.0

require (
\tgithub.com/a/b v1.2.3
\tgithub.com/c/d v0.1.0 // indirect
\texample.com/app/tools v0.0.0
)

tool golang.org/x/tools/cmd/stringer

replace example.com/app/tools => ./tools
";

#[test]
fn go_lists_what_go_mod_requires_and_not_what_is_indirect_or_the_folders_own() {
    let found = listed(&[
        ("go.mod", GO_MOD),
        (
            "tools/go.mod",
            "module example.com/app/tools\n\nrequire github.com/e/f v1.0.0\n",
        ),
        ("vendor/github.com/a/b/go.mod", "module x\nrequire z v1\n"),
        ("testdata/go.mod", "module y\nrequire q v1\n"),
    ]);
    assert_eq!(
        found,
        [
            format!("go github.com/single/dep go.mod:{}", line(GO_MOD, "single")),
            format!(
                "go github.com/a/b go.mod:{}",
                line(GO_MOD, "github.com/a/b")
            ),
            "go github.com/e/f tools/go.mod:3".to_string(),
        ]
    );
}

const CARGO_TOML: &str = r#"[package]
name = "app"

[workspace]
members = ["crates/*"]

[workspace.dependencies]
serde = "1"
inner = { path = "crates/inner" }

[dependencies]
anyhow = "1"
serde-json = "1"
inner = { workspace = true }
local = { path = "local" }
other = { path = "../other" }

[target.'cfg(windows)'.dependencies]
winapi = "0.3"

[build-dependencies]
cc = "1"

[dev-dependencies]
proptest = "1"

[dependencies.tokio]
version = "1"
"#;

const MEMBER: &str = r#"[package]
name = "x"

[dependencies]
serde = { workspace = true }
regex = "1"
"#;

#[test]
fn rust_lists_the_dependencies_of_its_crates_and_not_dev_ones_or_its_own() {
    let found = listed(&[
        ("Cargo.toml", CARGO_TOML),
        ("crates/x/Cargo.toml", MEMBER),
        (
            "crates/inner/Cargo.toml",
            "[package]\nname = \"inner\"\n\n[dependencies]\nlog = \"0.4\"\n",
        ),
        (
            "local/Cargo.toml",
            "[package]\nname = \"local\"\n\n[dependencies]\nmemchr = \"2\"\n",
        ),
        (
            "fuzz/Cargo.toml",
            "[package]\nname = \"fuzz\"\n\n[dependencies]\nlibfuzzer-sys = \"0.4\"\n",
        ),
    ]);
    let text = CARGO_TOML;
    assert_eq!(
        found,
        [
            format!("rust anyhow Cargo.toml:{}", line(text, "anyhow")),
            format!("rust serde_json Cargo.toml:{}", line(text, "serde-json")),
            format!("rust other Cargo.toml:{}", line(text, "other =")),
            format!("rust winapi Cargo.toml:{}", line(text, "winapi")),
            format!("rust cc Cargo.toml:{}", line(text, "cc =")),
            format!(
                "rust tokio Cargo.toml:{}",
                line(text, "[dependencies.tokio]")
            ),
            "rust log crates/inner/Cargo.toml:5".to_string(),
            format!("rust serde crates/x/Cargo.toml:{}", line(MEMBER, "serde")),
            format!("rust regex crates/x/Cargo.toml:{}", line(MEMBER, "regex")),
            "rust memchr local/Cargo.toml:5".to_string(),
        ]
    );
}

const GEMFILE: &str = "\
source 'https://rubygems.org'

gem 'rails', '~> 7.1'
gem \"pg\"
gem 'webpush', github: 'mastodon/webpush'
gem 'localgem', path: 'vendor/localgem'
gem 'rspec-rails', group: :test
gem 'debug-tools', groups: [:development, :test]

group :development, :test do
  gem 'rubocop'
end

group :pam, optional: true do
  gem 'pam'
end

group :production do
  gem 'lograge'
end

if ENV['X']
  gem 'conditional'
end

gem 'notlocked'
gem 'json', '< 3'
gem 'net-http'
";

const GEMFILE_LOCK: &str = "\
PATH
  remote: vendor/localgem
  specs:
    localgem (0.1)

GIT
  remote: https://github.com/mastodon/webpush.git
  revision: abc
  specs:
    webpush (1.1.0)

GEM
  remote: https://rubygems.org/
  specs:
    pg (1.5)
    rails (7.1.0)

PLATFORMS
  ruby

DEPENDENCIES
  conditional
  debug-tools
  fromgemspec
  json (< 3)
  localgem!
  lograge
  net-http
  pam
  pg
  rails (~> 7.1)
  rspec-rails
  rubocop
  webpush!

BUNDLED WITH
   2.5.0
";

#[test]
fn ruby_lists_its_gems_by_the_gemfile_and_its_lock_and_not_development_test_or_optional_ones() {
    let found = listed(&[("Gemfile", GEMFILE), ("Gemfile.lock", GEMFILE_LOCK)]);
    let text = GEMFILE;
    assert_eq!(
        found,
        [
            format!("ruby rails Gemfile:{}", line(text, "rails")),
            format!("ruby pg Gemfile:{}", line(text, "\"pg\"")),
            format!("ruby webpush Gemfile:{}", line(text, "webpush")),
            format!("ruby lograge Gemfile:{}", line(text, "lograge")),
            format!("ruby conditional Gemfile:{}", line(text, "conditional")),
            format!("ruby notlocked Gemfile:{}", line(text, "notlocked")),
            format!(
                "ruby fromgemspec Gemfile.lock:{}",
                line(GEMFILE_LOCK, "fromgemspec")
            ),
        ]
    );
    // json and net-http are Ruby's own (default and bundled gems):
    // what they define is the runtime's, whatever the lock says, so
    // they are no new package. A Gemfile further in is not the
    // folder's: drift reads the gems of the one at its top.
    assert!(listed(&[("engines/x/Gemfile", "gem 'other'\n")]).is_empty());
}

#[test]
fn the_names_of_manifests_are_known_for_whoever_writes_out_a_tree() {
    for name in [
        "package.json",
        "app/package.json",
        "go.mod",
        "Cargo.toml",
        "crates/x/Cargo.toml",
        "Gemfile",
        "Gemfile.lock",
        "pyproject.toml",
        "requirements.txt",
        "requirements-prod.txt",
        "requirements/base.txt",
    ] {
        assert!(is_manifest(name), "{name}");
    }
    for name in [
        "app.py",
        "package-lock.json",
        "go.sum",
        "Cargo.lock",
        "README.md",
    ] {
        assert!(!is_manifest(name), "{name}");
    }
}

const LOCK: &str = r#"version = 2

[[package]]
language = "python"
name = "yaml"
version = "6.0.4"
distributions = ["PyYAML"]
how = "read"
reaches = []

[[package]]
language = "python"
name = "flask"
version = "2.2.5"
how = "read"
reaches = []

[[package]]
language = "javascript"
name = "express"
how = "read"
reaches = []

[[package]]
language = "go"
name = "github.com/a/b"
how = "read"
reaches = []

[[package]]
language = "rust"
name = "serde_json"
how = "read"
reaches = []

[[package]]
language = "ruby"
name = "rails"
how = "declared"
"#;

#[test]
fn a_dependency_is_recorded_by_its_name_and_a_python_one_by_its_distribution_too() {
    let (lock, problems) = Lock::parse(LOCK);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        lock.package("python", "yaml")
            .map(|one| one.distributions.clone()),
        Some(vec!["PyYAML".to_string()])
    );
    let texts: BTreeMap<String, String> = [
        (
            "requirements.txt",
            "Flask==2\nPyYAML==6\npy_yaml\nrequests\n",
        ),
        (
            "package.json",
            "{\"dependencies\": {\"express\": \"4\", \"left-pad\": \"1\"}}",
        ),
        (
            "go.mod",
            "module m\nrequire (\n\tgithub.com/a/b v1\n\tgithub.com/x/y v1\n)\n",
        ),
        (
            "Cargo.toml",
            "[package]\nname = \"m\"\n[dependencies]\nserde-json = \"1\"\nregex = \"1\"\n",
        ),
        ("Gemfile", "gem 'rails'\ngem 'pg'\n"),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_string(), text.to_string()))
    .collect();
    let paths: Vec<String> = texts.keys().cloned().collect();
    let found = dependencies(&paths, &Left::of(None), &|path| texts.get(path).cloned());
    let not = unrecorded_dependencies(&found, Some(&lock));
    let names: Vec<&str> = not.iter().map(|one| one.name.as_str()).collect();
    // Flask is flask; PyYAML is yaml's distribution; py_yaml is not
    // PyYAML (a name is matched as Python matches one: case, and `-`,
    // `_` and `.` alike, and nothing more).
    assert_eq!(
        names,
        [
            "regex",
            "pg",
            "github.com/x/y",
            "left-pad",
            "py_yaml",
            "requests"
        ]
    );
    // With no lock nothing is recorded.
    assert_eq!(unrecorded_dependencies(&found, None).len(), found.len());
}

#[test]
fn a_package_recorded_to_reach_nothing_is_a_persons_declaration_and_is_written_so() {
    let mut lock = Lock::default();
    lock.record_none("javascript", "left-pad").unwrap();
    let entry = lock.package("javascript", "left-pad").unwrap();
    assert_eq!(entry.how, LockedHow::Declared);
    assert!(entry.effects.is_empty() && entry.names.is_empty());
    let text = lock.written();
    assert!(
        text.contains(
            "[[package]]\nlanguage = \"javascript\"\nname = \"left-pad\"\nhow = \"declared\"\n"
        ),
        "{text}"
    );
    let (read, problems) = Lock::parse(&text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(read, lock);
    // A package the lock records already is not recorded again.
    let again = lock.record_none("javascript", "left-pad");
    assert!(again.unwrap_err().contains("records left-pad already"));
    // Said as a change.
    let changes = lock.changes(&Lock::default());
    assert_eq!(
        changes.lines,
        ["left-pad is added, declared to reach nothing"]
    );
    // A Python package by another name than its distribution's is
    // written with it.
    let (with, _) = Lock::parse(LOCK);
    assert!(with.written().contains(
        "name = \"yaml\"\nversion = \"6.0.4\"\ndistributions = [\"PyYAML\"]\nhow = \"read\"\n"
    ));
}

#[test]
fn the_switch_is_a_line_of_the_folders_rules_and_is_off_without_it() {
    let on = Project::parse("[packages]\nunrecorded = \"block\"\n").unwrap();
    assert!(on.unrecorded_blocks());
    assert!(!Project::parse("").unwrap().unrecorded_blocks());
    let off = Project::parse("[packages]\nunrecorded = \"allow\"\n").unwrap();
    assert!(!off.unrecorded_blocks());
    let wrong = Project::parse("[packages]\nunrecorded = \"sometimes\"\n").unwrap_err();
    assert!(wrong.contains("block or allow"), "{wrong}");
    assert!(Project::parse("[packages]\nother = 1\n").is_err());
    // Written by an edit, comments and all kept; and taken out.
    let text = "# ours\ntests = true\n";
    let written = edit(text, &[Edit::Unrecorded { block: true }]).unwrap();
    assert_eq!(
        written,
        "# ours\ntests = true\n\n[packages]\nunrecorded = \"block\"\n"
    );
    assert_eq!(
        edit(&written, &[Edit::Unrecorded { block: true }]).unwrap(),
        written
    );
    let back = edit(&written, &[Edit::Unrecorded { block: false }]).unwrap();
    assert!(!Project::parse(&back).unwrap().unrecorded_blocks());
    assert!(!back.contains("[packages]"), "{back}");
}

#[test]
fn each_dependency_the_lock_does_not_record_breaks_new_packages_at_its_line() {
    let texts: BTreeMap<String, String> = [(
        "package.json".to_string(),
        "{\n  \"dependencies\": {\n    \"express\": \"4\",\n    \"left-pad\": \"1\"\n  }\n}\n"
            .to_string(),
    )]
    .into_iter()
    .collect();
    let paths: Vec<String> = texts.keys().cloned().collect();
    let found = dependencies(&paths, &Left::of(None), &|path| texts.get(path).cloned());
    let (lock, _) = Lock::parse(LOCK);
    let broken = new_package_breaks(&found, Some(&lock));
    assert_eq!(broken.len(), 1);
    let one = &broken[0];
    assert_eq!(one.requirement, NEW_PACKAGES);
    assert!(!one.uncertain);
    assert_eq!(
        one.said(),
        "new package not recorded: package.json:4 adds left-pad: run drift capabilities sync, \
         or drift capabilities record left-pad --none"
    );
    let (file, at) = one.at();
    assert_eq!((file, at.line, at.column), ("package.json", 3, 5));
    let Breaks::Package(package) = &one.breaks else {
        panic!("{one:?}");
    };
    assert_eq!(
        (package.language.as_str(), package.name.as_str()),
        ("javascript", "left-pad")
    );
    // Known by what it is, not by its line.
    let moved: BTreeMap<String, String> = [(
        "package.json".to_string(),
        "{\n\n\n  \"dependencies\": {\n    \"left-pad\": \"1\"\n  }\n}\n".to_string(),
    )]
    .into_iter()
    .collect();
    let paths: Vec<String> = moved.keys().cloned().collect();
    let again = dependencies(&paths, &Left::of(None), &|path| moved.get(path).cloned());
    let broken_again = new_package_breaks(&again, Some(&lock));
    assert_eq!(broken_again[0].fingerprint, one.fingerprint);
}
