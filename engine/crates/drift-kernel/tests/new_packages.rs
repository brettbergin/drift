//! New packages, as commands: where a folder holds them
//! (`[packages] unrecorded = "block"` in `.drift/flow.toml`), a check
//! (`arch.start`) breaks "New packages are recorded" at the line of
//! each dependency its manifests list that `.drift/effects.lock` does
//! not record; `flow.capabilities_record` records one a person says
//! reaches nothing; and a read of packages for writing the lock
//! (`flow.packages_start` with `recording`) records each listed one
//! that is installed. What `drift-flow` finds in each manifest is
//! tested there (`tests/manifests.rs`).
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// The code a command refuses with, and what it says.
fn refused(engine: &mut Engine, name: &str, args: Value) -> (String, String) {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => (error.code.to_string(), error.message.clone()),
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of files, gone when this is dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-new-packages-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let tree = Self(drift_buffer::file::real_path(&root).unwrap());
        for (path, text) in files {
            tree.write(path, text);
        }
        tree
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    fn open(&self) -> (Engine, u64) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.0}));
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        (engine, id)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PACKAGE_JSON: &str = r#"{
  "name": "app",
  "dependencies": {
    "left-pad": "^1.3.0"
  },
  "devDependencies": {
    "jest": "^29.0.0"
  }
}
"#;

const INDEX: &str = "console.log(\"hello\");\n";

const HELD: &str = "# This folder's rules.\n\n[packages]\nunrecorded = \"block\"\n";

const EMPTY_LOCK: &str = "version = 2\n";

/// Checks the folder's requirements, waits, and gives what was found.
fn checked(engine: &mut Engine, workspace: u64) -> Value {
    let check = run(engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .expect("a number");
    run(engine, "arch.wait", json!({"check": check}));
    run(engine, "arch.poll", json!({"check": check}))
}

/// What breaks a requirement, as its name, its place, and what it says.
fn broken(found: &Value) -> Vec<String> {
    found["broken"]
        .as_array()
        .unwrap_or_else(|| panic!("broken: {found}"))
        .iter()
        .map(|broken| {
            format!(
                "{} @ {}:{}: {}",
                broken["requirement"].as_str().unwrap_or(""),
                broken["file"].as_str().unwrap_or(""),
                broken["at"]["line"].as_u64().unwrap_or(0) + 1,
                broken["said"].as_str().unwrap_or("")
            )
        })
        .collect()
}

/// The requirement of `found` called `name`, as the check sums it up.
fn requirement<'a>(found: &'a Value, name: &str) -> Option<&'a Value> {
    found["requirements"]
        .as_array()
        .unwrap_or_else(|| panic!("requirements: {found}"))
        .iter()
        .find(|requirement| requirement["name"] == name)
}

#[test]
fn a_dependency_the_lock_does_not_record_breaks_new_packages_at_its_line() {
    let tree = Tree::new(&[
        ("package.json", PACKAGE_JSON),
        ("index.js", INDEX),
        (".drift/flow.toml", HELD),
        (".drift/effects.lock", EMPTY_LOCK),
    ]);
    let (mut engine, workspace) = tree.open();
    let found = checked(&mut engine, workspace);
    assert_eq!(found["done"], json!(true), "{found}");
    assert_eq!(
        broken(&found),
        [
            "New packages are recorded @ package.json:4: new package not recorded: \
             package.json:4 adds left-pad: run drift capabilities sync, or drift capabilities \
             record left-pad --none"
        ],
        "a dev dependency is not the program's"
    );
    let one = &found["broken"][0];
    assert_eq!(
        one["package"],
        json!({"language": "javascript", "name": "left-pad"})
    );
    assert!(one["path"].is_null(), "a package is a place, not a path");
    assert_eq!(one["uncertain"], json!(false));
    assert!(
        one["fingerprint"]
            .as_str()
            .is_some_and(|known| known.len() == 16),
        "{one}"
    );
    let summed = requirement(&found, "New packages are recorded").expect("summed up");
    assert_eq!(summed["broken"], json!(1));
    assert_eq!(summed["packages"], json!("unrecorded"));
}

#[test]
fn a_person_records_a_package_as_reaching_nothing_and_it_no_longer_breaks() {
    let tree = Tree::new(&[
        ("package.json", PACKAGE_JSON),
        ("index.js", INDEX),
        (".drift/flow.toml", HELD),
        (".drift/effects.lock", EMPTY_LOCK),
    ]);
    let (mut engine, workspace) = tree.open();
    let recorded = run(
        &mut engine,
        "flow.capabilities_record",
        json!({"workspace": workspace, "packages": ["left-pad"], "none": true}),
    );
    assert_eq!(
        recorded["recorded"],
        json!([{"language": "javascript", "name": "left-pad"}]),
        "its language is the manifest's that lists it"
    );
    assert_eq!(
        recorded["lines"],
        json!(["left-pad is added, declared to reach nothing"])
    );
    assert_eq!(recorded["written"], json!(true));
    assert_eq!(recorded["waits_for_seal"], json!(false));
    assert_eq!(recorded["not_recorded"], json!([]));
    let lock = tree.read(".drift/effects.lock");
    assert!(
        lock.contains(
            "[[package]]\nlanguage = \"javascript\"\nname = \"left-pad\"\nhow = \"declared\"\n"
        ),
        "{lock}"
    );
    let found = checked(&mut engine, workspace);
    assert!(broken(&found).is_empty(), "{:?}", broken(&found));
    assert_eq!(
        requirement(&found, "New packages are recorded").expect("summed up")["broken"],
        json!(0)
    );
    // Recorded once: what the lock records stands.
    let (code, said) = refused(
        &mut engine,
        "flow.capabilities_record",
        json!({"workspace": workspace, "packages": ["left-pad"], "none": true}),
    );
    assert_eq!(code, "bad_record");
    assert!(said.contains("records left-pad already"), "{said}");
    // One no manifest lists is recorded by its language, said.
    let (code, said) = refused(
        &mut engine,
        "flow.capabilities_record",
        json!({"workspace": workspace, "packages": ["elsewhere"], "none": true}),
    );
    assert_eq!(code, "bad_record");
    assert!(said.contains("--language"), "{said}");
    let recorded = run(
        &mut engine,
        "flow.capabilities_record",
        json!({"workspace": workspace, "packages": ["elsewhere"], "language": "go", "none": true}),
    );
    assert_eq!(
        recorded["recorded"],
        json!([{"language": "go", "name": "elsewhere"}])
    );
    // Only as reaching nothing: what a package reaches is read.
    let (code, said) = refused(
        &mut engine,
        "flow.capabilities_record",
        json!({"workspace": workspace, "packages": ["other"], "language": "go"}),
    );
    assert_eq!(code, "bad_record");
    assert!(said.contains("sync"), "{said}");
}

#[test]
fn a_name_two_languages_list_is_recorded_in_the_one_whose_lock_entry_lacks() {
    // blurhash is a gem the lock records, and a package of the
    // package.json it does not: the one not recorded is meant.
    let tree = Tree::new(&[
        (
            "package.json",
            "{\n  \"name\": \"app\",\n  \"dependencies\": {\"blurhash\": \"^2.0.0\"}\n}\n",
        ),
        (
            "Gemfile",
            "source 'https://rubygems.org'\n\ngem 'blurhash'\n",
        ),
        (".drift/flow.toml", HELD),
        (
            ".drift/effects.lock",
            "version = 2\n\n[[package]]\nlanguage = \"ruby\"\nname = \"blurhash\"\nhow = \"declared\"\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let recorded = run(
        &mut engine,
        "flow.capabilities_record",
        json!({"workspace": workspace, "packages": ["blurhash"], "none": true}),
    );
    assert_eq!(
        recorded["recorded"],
        json!([{"language": "javascript", "name": "blurhash"}])
    );
    assert_eq!(recorded["not_recorded"], json!([]));
    // Recorded in both, the name is recorded already.
    let (code, said) = refused(
        &mut engine,
        "flow.capabilities_record",
        json!({"workspace": workspace, "packages": ["blurhash"], "none": true}),
    );
    assert_eq!(code, "bad_record");
    assert!(said.contains("already"), "{said}");
}

#[test]
fn a_folder_without_the_switch_is_not_held_to_its_new_packages() {
    for rules in ["# No switch.\n", "[packages]\nunrecorded = \"allow\"\n"] {
        let tree = Tree::new(&[
            ("package.json", PACKAGE_JSON),
            ("index.js", INDEX),
            (".drift/flow.toml", rules),
            (".drift/effects.lock", EMPTY_LOCK),
        ]);
        let (mut engine, workspace) = tree.open();
        let found = checked(&mut engine, workspace);
        assert!(broken(&found).is_empty(), "{rules}: {:?}", broken(&found));
        assert!(
            requirement(&found, "New packages are recorded").is_none(),
            "{rules}: {found}"
        );
    }
    // A value that is neither is said, and nothing is checked.
    let tree = Tree::new(&[
        ("package.json", PACKAGE_JSON),
        (
            ".drift/flow.toml",
            "[packages]\nunrecorded = \"sometimes\"\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let found = checked(&mut engine, workspace);
    let problems = found["problems"].to_string();
    assert!(problems.contains("block or allow"), "{problems}");
}

#[test]
fn a_read_for_writing_the_lock_records_each_listed_package_that_is_installed() {
    let tree = Tree::new(&[
        (
            "package.json",
            r#"{"name": "app", "dependencies": {"left-pad": "1.3.0", "absent": "2.0.0"}}"#,
        ),
        ("index.js", INDEX),
        (".drift/flow.toml", HELD),
        (
            "node_modules/left-pad/package.json",
            r#"{"name": "left-pad", "version": "1.3.0", "main": "index.js"}"#,
        ),
        (
            "node_modules/left-pad/index.js",
            "module.exports = function (text) { return \" \" + text; };\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    // A plain read reads what is called, and says what is listed.
    let id = run(
        &mut engine,
        "flow.packages_start",
        json!({"workspace": workspace}),
    )["packages"]
        .as_u64()
        .unwrap();
    run(&mut engine, "flow.packages_wait", json!({"packages": id}));
    let polled = run(&mut engine, "flow.packages_poll", json!({"packages": id}));
    let listed: Vec<&str> = polled["not_recorded"]
        .as_array()
        .unwrap_or_else(|| panic!("{polled}"))
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(listed, ["left-pad", "absent"]);
    assert_eq!(polled["packages"], json!([]));
    // Read for the lock: what is installed is recorded.
    let id = run(
        &mut engine,
        "flow.packages_start",
        json!({"workspace": workspace, "recording": true}),
    )["packages"]
        .as_u64()
        .unwrap();
    run(&mut engine, "flow.packages_wait", json!({"packages": id}));
    let written = run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id}),
    );
    assert_eq!(written["written"], json!(true));
    let left: Vec<String> = written["not_recorded"]
        .as_array()
        .unwrap_or_else(|| panic!("{written}"))
        .iter()
        .map(|one| {
            format!(
                "{}:{} {} {}",
                one["file"].as_str().unwrap_or(""),
                one["at"]["line"].as_u64().unwrap_or(0) + 1,
                one["language"].as_str().unwrap_or(""),
                one["name"].as_str().unwrap_or("")
            )
        })
        .collect();
    assert_eq!(left, ["package.json:1 javascript absent"]);
    let lock = tree.read(".drift/effects.lock");
    assert!(lock.contains("name = \"left-pad\""), "{lock}");
    assert!(!lock.contains("absent"), "{lock}");
    let found = checked(&mut engine, workspace);
    assert_eq!(
        broken(&found),
        [
            "New packages are recorded @ package.json:1: new package not recorded: \
             package.json:1 adds absent: run drift capabilities sync, or drift capabilities \
             record absent --none"
        ]
    );
}
