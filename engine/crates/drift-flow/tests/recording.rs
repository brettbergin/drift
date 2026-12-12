//! What a lock written from a read records of what the folder's
//! manifests list (`crate::manifests`): a package listed and
//! installed is read and recorded though nothing of it is called, so
//! that once `drift capabilities sync` has written the lock no
//! dependency is new; one installed nowhere is not, and is recorded by
//! a person (`Lock::record_none`). A plain read (a check) reads no
//! more than the folder calls, and keeps what the lock records of what
//! the manifests list. Each folder is written by the test; nothing is
//! installed or run.

mod common;

use std::path::Path;

use common::{Tree, languages, under};
use drift_flow::{
    Catalogs, Environment, File, Left, Lock, LockedHow, PackageBounds, Packages, PackagesAsked,
    Project, Readers, read_packages, read_packages_recording, unrecorded_dependencies,
};

/// The packages of `folder` as a check reads them, or as a lock is
/// written (`recording`), with `lock` as the folder's.
fn read(folder: &Path, lock: Option<&Lock>, recording: bool) -> Packages {
    let project = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| Project::parse(&text).expect("the folder's rules read"));
    let listed = project
        .as_ref()
        .map(|project| project.dependencies().clone())
        .unwrap_or_default();
    let left = Left::of(project.as_ref());
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let files: Vec<File> = under(folder)
        .iter()
        .filter(|(path, _)| {
            !path.starts_with("vendor/")
                && !path.starts_with(".drift/")
                && !path.contains("node_modules")
        })
        .filter_map(|(path, text)| readers.read(&mut languages, path, text))
        .collect();
    let environment = Environment::default();
    let asked = PackagesAsked {
        folder,
        listed: &listed,
        environment: &environment,
        lock,
        live: false,
        bounds: PackageBounds::default(),
        lasting: None,
        left: &left,
    };
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let how = if recording {
        read_packages_recording
    } else {
        read_packages
    };
    how(
        &asked,
        &files,
        &mut languages,
        &mut readers,
        &|| true,
        &|_, _, _| {},
    )
}

/// Each entry of `lock`: its language, its name, how it is recorded,
/// and of Python what it was installed as.
fn entries(lock: &Lock) -> Vec<String> {
    lock.packages
        .iter()
        .map(|package| {
            format!(
                "{} {} {}{}{}",
                package.language,
                package.name,
                package.how.word(),
                package
                    .version
                    .as_deref()
                    .map(|version| format!(" {version}"))
                    .unwrap_or_default(),
                if package.distributions.is_empty() {
                    String::new()
                } else {
                    format!(" (installed as {})", package.distributions.join(", "))
                }
            )
        })
        .collect()
}

/// What the folder's manifests list that `lock` does not record, as
/// `file:line name`.
fn not_recorded(packages: &Packages, lock: Option<&Lock>) -> Vec<String> {
    unrecorded_dependencies(&packages.listed, lock)
        .iter()
        .map(|one| format!("{}:{} {}", one.file, one.at.line + 1, one.name))
        .collect()
}

fn javascript() -> Tree {
    let tree = Tree::new("recording-js");
    tree.write(
        "app/package.json",
        r#"{
  "name": "app",
  "dependencies": {
    "used": "1.0.0",
    "left-pad": "^1.3.0",
    "absent": "2.0.0"
  }
}
"#,
    );
    tree.write(
        "app/index.js",
        "const used = require(\"used\");\nused.go();\n",
    );
    tree.write(
        "app/node_modules/used/package.json",
        r#"{"name": "used", "version": "1.0.0", "main": "index.js"}"#,
    );
    tree.write(
        "app/node_modules/used/index.js",
        "exports.go = function () { return 1; };\n",
    );
    tree.write(
        "app/node_modules/left-pad/package.json",
        r#"{"name": "left-pad", "version": "1.3.0", "main": "index.js"}"#,
    );
    tree.write(
        "app/node_modules/left-pad/index.js",
        "module.exports = function (text) { return \" \" + text; };\n",
    );
    tree
}

#[test]
fn a_check_reads_what_is_called_and_says_what_the_manifests_list_unrecorded() {
    let tree = javascript();
    let folder = tree.0.join("app");
    let packages = read(&folder, None, false);
    let read: Vec<&str> = packages
        .packages
        .iter()
        .map(|used| used.name.as_str())
        .collect();
    assert_eq!(read, ["used"], "a check reads only what is called");
    let said: Vec<String> = packages
        .not_recorded
        .iter()
        .map(|one| format!("{}:{} {}", one.file, one.at.line + 1, one.name))
        .collect();
    assert_eq!(
        said,
        [
            "package.json:4 used",
            "package.json:5 left-pad",
            "package.json:6 absent"
        ],
        "with no lock, nothing is recorded"
    );
}

#[test]
fn a_lock_written_from_a_recording_read_records_each_listed_package_that_is_installed() {
    let tree = javascript();
    let folder = tree.0.join("app");
    let packages = read(&folder, None, true);
    let lock = packages.lock(None);
    assert_eq!(
        entries(&lock),
        [
            "javascript left-pad read 1.3.0",
            "javascript used read 1.0.0"
        ],
        "what is listed and installed is read, called or not"
    );
    assert_eq!(
        not_recorded(&packages, Some(&lock)),
        ["package.json:6 absent"],
        "what is installed nowhere is not recorded by a read"
    );
    let mut lock = lock;
    lock.record_none("javascript", "absent")
        .expect("a person records it");
    assert!(not_recorded(&packages, Some(&lock)).is_empty());
}

#[test]
fn a_lock_written_again_from_a_check_keeps_what_the_manifests_list_and_drops_what_they_do_not() {
    let tree = javascript();
    let folder = tree.0.join("app");
    let mut before = read(&folder, None, true).lock(None);
    before
        .record_none("javascript", "absent")
        .expect("a person records it");
    // Written again from a plain read: nothing of left-pad is called,
    // and the manifest still lists it.
    let again = read(&folder, Some(&before), false).lock(Some(&before));
    assert_eq!(
        entries(&again),
        [
            "javascript absent declared",
            "javascript left-pad read 1.3.0",
            "javascript used read 1.0.0"
        ]
    );
    // Once the manifest no longer lists it, its entry goes; a person's
    // stays as written.
    tree.write(
        "app/package.json",
        r#"{"name": "app", "dependencies": {"used": "1.0.0"}}"#,
    );
    let after = read(&folder, Some(&again), false).lock(Some(&again));
    assert_eq!(
        entries(&after),
        ["javascript absent declared", "javascript used read 1.0.0"]
    );
}

#[test]
fn a_python_requirement_is_recorded_by_what_it_installed_and_found_by_its_distribution() {
    let tree = Tree::new("recording-python");
    tree.write(
        "app/.drift/flow.toml",
        "[dependencies]\npython = [\"../site-packages\"]\n",
    );
    tree.write("app/requirements.txt", "PyYAML==6.0.1\n");
    tree.write("app/main.py", "print(\"hello\")\n");
    tree.write(
        "site-packages/PyYAML-6.0.1.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: PyYAML\nVersion: 6.0.1\n\n",
    );
    tree.write(
        "site-packages/PyYAML-6.0.1.dist-info/top_level.txt",
        "_yaml\nyaml\n",
    );
    tree.write(
        "site-packages/yaml/__init__.py",
        "def load(text):\n    return text\n",
    );
    let folder = tree.0.join("app");
    let plain = read(&folder, None, false);
    assert_eq!(
        not_recorded(&plain, None),
        ["requirements.txt:1 PyYAML"],
        "with no lock, nothing is recorded"
    );
    let packages = read(&folder, None, true);
    let lock = packages.lock(None);
    assert_eq!(
        entries(&lock),
        ["python yaml read 6.0.1 (installed as PyYAML)"]
    );
    assert!(not_recorded(&packages, Some(&lock)).is_empty());
}

#[test]
fn distributions_that_install_into_one_namespace_are_each_recorded_by_it() {
    // zope.interface and zope.event both install into `zope`, which
    // has no `__init__.py`: one package of the lock, which each
    // distribution's name finds. Each is said once, as the manifest
    // spells it.
    let tree = Tree::new("recording-namespace");
    tree.write(
        "app/.drift/flow.toml",
        "[dependencies]\npython = [\"../site-packages\"]\n",
    );
    tree.write(
        "app/requirements.txt",
        "zope-interface==7.2\nzope-event==5.1.1\n",
    );
    tree.write("app/main.py", "print(\"hello\")\n");
    tree.write(
        "site-packages/zope.interface-7.2.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: zope.interface\nVersion: 7.2\n\n",
    );
    tree.write(
        "site-packages/zope.interface-7.2.dist-info/top_level.txt",
        "zope\n",
    );
    tree.write(
        "site-packages/zope_event-5.1.1.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: zope.event\nVersion: 5.1.1\n\n",
    );
    tree.write(
        "site-packages/zope_event-5.1.1.dist-info/top_level.txt",
        "zope\n",
    );
    tree.write(
        "site-packages/zope/interface/__init__.py",
        "def implementer(cls):\n    return cls\n",
    );
    tree.write(
        "site-packages/zope/event/__init__.py",
        "def notify(event):\n    return event\n",
    );
    let folder = tree.0.join("app");
    let packages = read(&folder, None, true);
    let lock = packages.lock(None);
    assert_eq!(
        entries(&lock),
        ["python zope read 7.2 (installed as zope-event, zope-interface)"]
    );
    assert!(
        not_recorded(&packages, Some(&lock)).is_empty(),
        "{:?}",
        not_recorded(&packages, Some(&lock))
    );
    // Written again from what the lock records, the names stay.
    let again = read(&folder, Some(&lock), true);
    assert_eq!(entries(&again.lock(Some(&lock))), entries(&lock));
    assert!(not_recorded(&again, Some(&lock)).is_empty());
}

#[test]
fn a_gem_the_gemfile_lists_is_recorded_though_no_constant_of_it_is_called() {
    let tree = Tree::new("recording-ruby");
    tree.write(
        "app/Gemfile",
        "source \"https://rubygems.org\"\n\ngem \"faraday\"\ngem \"idle\"\n",
    );
    tree.write(
        "app/Gemfile.lock",
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    faraday (2.0.0)\n    idle (1.0.0)\n\n\
         PLATFORMS\n  ruby\n\nDEPENDENCIES\n  faraday\n  idle\n\nBUNDLED WITH\n   2.5.0\n",
    );
    tree.write(
        "app/app/client.rb",
        "class Client\n  def get\n    Faraday.get(\"x\")\n  end\nend\n",
    );
    tree.write(
        "app/vendor/bundle/ruby/3.3.0/gems/faraday-2.0.0/lib/faraday.rb",
        "module Faraday\n  def self.get(url)\n    url\n  end\nend\n",
    );
    tree.write(
        "app/vendor/bundle/ruby/3.3.0/gems/idle-1.0.0/lib/idle.rb",
        "module Idle\n  def self.wait\n    1\n  end\nend\n",
    );
    let folder = tree.0.join("app");
    let plain = read(&folder, None, false).lock(None);
    assert_eq!(entries(&plain), ["ruby faraday read 2.0.0"]);
    let packages = read(&folder, None, true);
    let lock = packages.lock(None);
    assert_eq!(
        entries(&lock),
        ["ruby faraday read 2.0.0", "ruby idle read 1.0.0"]
    );
    assert!(not_recorded(&packages, Some(&lock)).is_empty());
    assert!(
        lock.packages
            .iter()
            .all(|package| package.how == LockedHow::Read)
    );
}
