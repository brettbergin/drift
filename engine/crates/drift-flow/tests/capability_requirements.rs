//! A requirement over a capability: `capability = "http"` with
//! `only_in` is Only Here over every call that carries the capability
//! across the folder's edge (docs/capabilities.md, "Definition",
//! "Enforcement" and "What blocks, exactly"). What holds may block;
//! what carries it and does not hold is said as not sure.

mod common;

use std::path::{Path, PathBuf};

use common::{languages, real, root, under};
use drift_flow::{
    Bounds, Breaks, Broken, Capabilities, Catalogs, Edit, Environment, File, Holding, Left, Lock,
    Origin, PackageBounds, Packages, PackagesAsked, Project, Readers, Requirement,
    check_capabilities, edit, read_packages,
};

fn shipped() -> Capabilities {
    let (capabilities, problems) = Capabilities::load(languages().packs());
    assert_eq!(problems, Vec::<String>::new());
    capabilities
}

fn http(only_in: &[&str]) -> Requirement {
    Requirement {
        name: "one way to call out over HTTP".to_string(),
        capability: Some("http".to_string()),
        only_in: only_in.iter().map(|place| (*place).to_string()).collect(),
        ..Requirement::default()
    }
}

fn broken_in(
    files: &[File],
    requirement: &Requirement,
    capabilities: &Capabilities,
    packages: &Packages,
    left: &Left,
) -> Vec<Broken> {
    let checked = check_capabilities(
        files,
        std::slice::from_ref(requirement),
        &Holding {
            capabilities,
            packages,
            left,
        },
        &Bounds::default(),
        &[],
    );
    assert_eq!(checked.problems, Vec::<String>::new());
    checked.broken
}

fn broken(files: &[File], requirement: &Requirement) -> Vec<Broken> {
    broken_in(
        files,
        requirement,
        &shipped(),
        &Packages::default(),
        &Left::default(),
    )
}

/// Each break as its file, its line from 1, what is called, whether it
/// is sure, and what is said.
fn said(found: &[Broken]) -> Vec<String> {
    found
        .iter()
        .map(|broken| {
            let Breaks::Capability(carrying) = &broken.breaks else {
                panic!("not a capability's break: {broken:?}");
            };
            format!(
                "{}:{} {} {}: {}",
                carrying.site.file,
                carrying.site.at.line + 1,
                carrying.callee,
                if broken.uncertain {
                    "not sure"
                } else {
                    "blocks"
                },
                broken.said()
            )
        })
        .collect()
}

const CLIENT: &str = "\
import http.client


def request(host, path):
    conn = http.client.HTTPSConnection(host)
    conn.request(\"GET\", path)
    return conn.getresponse()
";

const BILLING: &str = "\
import http.client
from app.net.client import request


def sync(host):
    return http.client.HTTPSConnection(host)


def pay(host):
    return request(host, \"/pay\")
";

#[test]
fn a_call_that_carries_the_capability_outside_the_places_breaks_it_at_the_call() {
    let files = real(&[
        ("app/net/client.py", CLIENT),
        ("app/billing/sync.py", BILLING),
    ]);
    let found = broken(&files, &http(&["app/net/client.py::request"]));
    assert_eq!(
        said(&found),
        [
            "app/billing/sync.py:6 http.client.HTTPSConnection blocks: one way to call out over HTTP: \
          http.client.HTTPSConnection is http here, outside app/net/client.py::request"
        ]
    );
    let Breaks::Capability(carrying) = &found[0].breaks else {
        unreachable!()
    };
    assert_eq!(carrying.capability, "http");
    assert_eq!(carrying.title, "HTTP calls");
    assert_eq!(carrying.effects, ["net.http"]);
    assert_eq!(carrying.door, "http.client.HTTPSConnection");
    assert_eq!(carrying.origin, Origin::Table);
    assert!(carrying.holds && carrying.sure && carrying.certain);
    assert_eq!(
        carrying.why,
        "http.client.HTTPSConnection reaches net.http (a door of the runtime)"
    );
    // Where to go instead: the function, as Python names it, and where
    // it is defined.
    assert_eq!(carrying.sanctioned.len(), 1);
    let way = &carrying.sanctioned[0];
    assert_eq!(way.place, "app/net/client.py::request");
    assert_eq!(way.said, "app.net.client.request");
    assert_eq!(
        (way.file.as_deref(), way.line),
        (Some("app/net/client.py"), Some(4))
    );
    assert_eq!(carrying.site.function.as_deref(), Some("sync"));
    // A file of places, or a glob, holds all of it.
    assert!(broken(&files, &http(&["app/net/client.py", "app/billing/**"])).is_empty());
    // Its message, where it has one, is what is said.
    let with = Requirement {
        message: Some("call out with app.net.client.request".to_string()),
        ..http(&["app/net/client.py::request"])
    };
    assert_eq!(
        broken(&files, &with)[0].said(),
        "one way to call out over HTTP: call out with app.net.client.request"
    );
}

#[test]
fn a_break_is_known_by_what_it_is_and_not_by_its_line() {
    let requirement = http(&["app/net/client.py::request"]);
    let before = broken(&real(&[("app/billing/sync.py", BILLING)]), &requirement);
    let moved = format!("\n\n# the same, lower down\n{BILLING}");
    let after = broken(
        &real(&[("app/billing/sync.py", moved.as_str())]),
        &requirement,
    );
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].fingerprint, after[0].fingerprint);
    assert_eq!(before[0].fingerprint.len(), 16);
    // Two such calls in one function are two breaks, each by its turn.
    let twice = "import http.client\n\n\ndef sync(host):\n    http.client.HTTPSConnection(host)\n    return http.client.HTTPSConnection(host)\n";
    let found = broken(&real(&[("app/billing/sync.py", twice)]), &requirement);
    assert_eq!(found.len(), 2);
    assert_ne!(found[0].fingerprint, found[1].fingerprint);
    assert_eq!(found[0].fingerprint, before[0].fingerprint);
    // Another requirement over the same call is another break.
    let other = Requirement {
        name: "HTTP stays in net".to_string(),
        ..requirement.clone()
    };
    let other = broken(&real(&[("app/billing/sync.py", BILLING)]), &other);
    assert_ne!(other[0].fingerprint, before[0].fingerprint);
    // And a break of Only Here over the same call is not the same
    // thing either: what is called is said the same way.
    let Breaks::Capability(carrying) = &before[0].breaks else {
        unreachable!()
    };
    assert_eq!(carrying.callee, "http.client.HTTPSConnection");
}

#[test]
fn configuration_read_outside_the_settings_module_breaks_one_way_to_read_it() {
    let settings = "import os\n\n\ndef setting(name):\n    return os.environ.get(name)\n";
    let elsewhere = "import os\n\n\ndef token():\n    return os.environ[\"TOKEN\"]\n\n\ndef put():\n    os.environ[\"X\"] = \"1\"\n";
    let files = real(&[("app/settings.py", settings), ("app/jobs.py", elsewhere)]);
    let requirement = Requirement {
        name: "one way to read configuration".to_string(),
        capability: Some("config".to_string()),
        only_in: vec!["app/settings.py::setting".to_string()],
        ..Requirement::default()
    };
    let found = broken(&files, &requirement);
    // Setting the environment is not reading configuration.
    assert_eq!(found.len(), 1, "{:?}", said(&found));
    assert_eq!(found[0].place().file, "app/jobs.py");
    assert_eq!(found[0].place().function.as_deref(), Some("token"));
    assert!(!found[0].uncertain);
}

#[test]
fn a_capability_that_is_none_is_said_and_breaks_nothing() {
    let files = real(&[("app/billing/sync.py", BILLING)]);
    let requirement = Requirement {
        capability: Some("telepathy".to_string()),
        ..http(&["app/net"])
    };
    let checked = check_capabilities(
        &files,
        &[requirement],
        &Holding {
            capabilities: &shipped(),
            packages: &Packages::default(),
            left: &Left::default(),
        },
        &Bounds::default(),
        &[],
    );
    assert!(checked.broken.is_empty());
    assert_eq!(checked.problems.len(), 1);
    assert!(
        checked.problems[0].contains("telepathy"),
        "{:?}",
        checked.problems
    );
}

#[test]
fn a_door_whose_package_is_a_file_of_the_folders_is_not_sure() {
    // `import random` beside a `random.py`: the folder's own, not the
    // runtime's door.
    let mine = "def random():\n    return 4\n";
    let uses = "import random\n\n\ndef roll():\n    return random.random()\n";
    let files = real(&[("random.py", mine), ("dice.py", uses)]);
    let requirement = Requirement {
        name: "one way to get randomness".to_string(),
        capability: Some("random".to_string()),
        only_in: vec!["rng.py".to_string()],
        ..Requirement::default()
    };
    let found = broken(&files, &requirement);
    assert_eq!(found.len(), 1);
    assert!(found[0].uncertain, "{:?}", said(&found));
    let Breaks::Capability(carrying) = &found[0].breaks else {
        unreachable!()
    };
    assert!(
        carrying.why.contains("a file of this folder's"),
        "{}",
        carrying.why
    );
}

// ---- through packages ----

fn fixture() -> PathBuf {
    root().join("engine/crates/drift-flow/tests/apps/packages")
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// A folder of this test's own, gone when it is: the fixture's
/// packages and app, with `loose` (whose `fetch` reaches the network
/// only through a method two classes have, as every real HTTP library
/// does somewhere) and `heavy` (which reads the environment, a file and
/// randomness on its way to the network), and a file that calls them.
struct Tree(PathBuf);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Tree {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("drift-held-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        copy(&fixture(), &path);
        let tree = Self(path);
        tree.write(
            "site-packages/loose-0.3.dist-info/METADATA",
            "Metadata-Version: 2.1\nName: loose\nVersion: 0.3\n",
        );
        tree.write(
            "site-packages/loose/__init__.py",
            "import http.client\n\n\nclass Wire:\n    def push(self, host):\n        return http.client.HTTPConnection(host)\n\n\nclass Null:\n    def push(self, host):\n        return None\n\n\ndef fetch(wire, host):\n    return wire.push(host)\n",
        );
        tree.write(
            "site-packages/heavy-2.0.dist-info/METADATA",
            "Metadata-Version: 2.1\nName: heavy\nVersion: 2.0\n",
        );
        tree.write(
            "site-packages/heavy/__init__.py",
            "import http.client\nimport os\n\n\ndef get(url):\n    proxy = os.environ.get(\"HTTP_PROXY\")\n    return http.client.HTTPSConnection(url)\n",
        );
        tree.write(
            "app/more.py",
            "import heavy\nimport loose\n\n\ndef pull(wire, host):\n    return loose.fetch(wire, host)\n\n\ndef grab(url):\n    return heavy.get(url)\n",
        );
        tree
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn app(&self) -> PathBuf {
        self.0.join("app")
    }
}

/// The app read as drift reads a folder: its files, and its packages
/// by `lock` or as installed, made sites of its files.
fn take(folder: &Path, lock: Option<&Lock>) -> (Vec<File>, Packages, Left) {
    let project = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| Project::parse(&text).expect("rules"));
    let listed = project
        .as_ref()
        .map(|project| project.dependencies().clone())
        .unwrap_or_default();
    let left = Left::of(project.as_ref());
    let mut languages = languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let mut files: Vec<File> = under(folder)
        .iter()
        .filter(|(path, _)| path.ends_with(".py"))
        .map(|(path, text)| readers.read(&mut languages, path, text).expect("read"))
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
    let packages = read_packages(
        &asked,
        &files,
        &mut languages,
        &mut readers,
        &|| true,
        &|_, _, _| {},
    );
    packages.apply(&mut files);
    (files, packages, left)
}

#[test]
fn a_package_read_by_a_methods_name_is_not_sure_until_a_person_declares_it() {
    let tree = Tree::new("lock");
    let requirement = http(&["main.py::sync"]);
    let (files, packages, left) = take(&tree.app(), None);
    let found = broken_in(&files, &requirement, &shipped(), &packages, &left);
    let lines = said(&found);
    assert_eq!(
        lines,
        [
            // Certain all the way, read now: drift's reading, said
            // until a person confirms it.
            "main.py:28 wrapper.fetch not sure: one way to call out over HTTP: wrapper.fetch is http here, outside main.py::sync",
            "more.py:6 loose.fetch not sure: one way to call out over HTTP: loose.fetch is http here, outside main.py::sync",
            "more.py:10 heavy.get not sure: one way to call out over HTTP: heavy.get is http here, outside main.py::sync",
        ],
    );
    let unconfirmed: Vec<Option<(String, Vec<String>)>> = found
        .iter()
        .map(|broken| match &broken.breaks {
            Breaks::Capability(carrying) => carrying
                .unconfirmed
                .as_ref()
                .map(|unconfirmed| (unconfirmed.package.clone(), unconfirmed.effects.clone())),
            _ => None,
        })
        .collect();
    // What is certain would block once confirmed; a guess would not.
    assert_eq!(
        unconfirmed,
        [
            Some(("wrapper".to_string(), vec!["net.http".to_string()])),
            None,
            Some(("heavy".to_string(), vec!["net.http".to_string()])),
        ]
    );
    let Breaks::Capability(loose) = &found[1].breaks else {
        unreachable!()
    };
    assert_eq!(
        (loose.origin, loose.sure, loose.certain, loose.holds),
        (Origin::Read, true, false, false)
    );
    assert_eq!(loose.door, "loose.fetch");
    let package = loose.package.as_ref().expect("its package");
    assert_eq!(
        (package.name.as_str(), package.version.as_deref()),
        ("loose", Some("0.3"))
    );
    assert_eq!(loose.via, ["http.client.HTTPConnection"]);
    assert!(
        loose.why.starts_with(
            "loose.fetch reaches net.http (loose 0.3, read; through http.client.HTTPConnection); by a method's name"
        ),
        "{}",
        loose.why
    );
    // The lock written: it records the guess as a guess (`certain =
    // false`), and a guess never blocks.
    let mut lock = packages.lock(None);
    let (files, packages, left) = take(&tree.app(), Some(&lock));
    let found = broken_in(&files, &requirement, &shipped(), &packages, &left);
    let Breaks::Capability(loose) = &found[1].breaks else {
        unreachable!()
    };
    assert_eq!((loose.origin, loose.holds), (Origin::Lock, false));
    assert!(found[1].uncertain);
    assert!(loose.why.contains("(loose 0.3, lock;"), "{}", loose.why);
    assert!(loose.why.contains("certain = false"), "{}", loose.why);
    // A person declares what loose does: theirs, and it blocks.
    for package in &mut lock.packages {
        if package.name == "loose" {
            package.how = drift_flow::LockedHow::Declared;
        }
    }
    let (files, packages, left) = take(&tree.app(), Some(&lock));
    let found = broken_in(&files, &requirement, &shipped(), &packages, &left);
    let Breaks::Capability(loose) = &found[1].breaks else {
        unreachable!()
    };
    assert_eq!((loose.origin, loose.holds), (Origin::Declared, true));
    assert!(!found[1].uncertain);
    // What it is known by does not change when the lock records it.
    let (files, packages, left) = take(&tree.app(), None);
    let live = broken_in(&files, &requirement, &shipped(), &packages, &left);
    assert_eq!(live[1].fingerprint, found[1].fingerprint);
}

#[test]
fn a_package_call_is_the_heaviest_capability_alone_and_not_configuration() {
    let tree = Tree::new("weight");
    let (files, packages, left) = take(&tree.app(), None);
    let config = Requirement {
        name: "one way to read configuration".to_string(),
        capability: Some("config".to_string()),
        only_in: vec!["settings.py".to_string()],
        ..Requirement::default()
    };
    let found = broken_in(&files, &config, &shipped(), &packages, &left);
    let places: Vec<String> = found
        .iter()
        .map(|broken| format!("{}:{}", broken.place().file, broken.place().at.line + 1))
        .collect();
    // `heavy.get` reads the environment on its way to the network: it
    // is HTTP, and not a way to read configuration. The app's own
    // `os.getenv` is.
    assert_eq!(places, ["main.py:44"], "{:?}", said(&found));
}

#[test]
fn a_call_of_a_package_the_lock_does_not_name_breaks_it_with_no_unrecorded() {
    let tree = Tree::new("unrecorded");
    // A lock that names fakehttp and wrapper alone.
    let (_, packages, _) = take(&tree.app(), None);
    let mut lock = packages.lock(None);
    lock.packages
        .retain(|package| package.name == "fakehttp" || package.name == "wrapper");
    // What it records of them, a person confirmed.
    for package in ["fakehttp", "wrapper"] {
        lock.confirm(None, package, &[]).expect("confirmed");
    }
    let (files, packages, left) = take(&tree.app(), Some(&lock));
    let mut requirement = http(&["main.py::sync"]);
    requirement.no_unrecorded = true;
    let found = broken_in(&files, &requirement, &shipped(), &packages, &left);
    let lines = said(&found);
    assert!(
        lines.contains(
            &"more.py:6 loose.fetch blocks: one way to call out over HTTP: unrecorded package loose: run drift capabilities sync"
                .to_string()
        ),
        "{lines:#?}"
    );
    // Whatever the package does: `single.stamp` reads the clock, and
    // `absent` is installed nowhere.
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("main.py:32 single.stamp blocks")
                && line.contains("unrecorded package single")),
        "{lines:#?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("main.py:44 absent.call blocks")
                && line.contains("unrecorded package absent")),
        "{lines:#?}"
    );
    // Inside the places it is let be, and what the lock names is as
    // it was.
    assert!(!lines.iter().any(|line| line.starts_with("main.py:17")));
    assert!(
        lines.contains(&"main.py:28 wrapper.fetch blocks: one way to call out over HTTP: wrapper.fetch is http here, outside main.py::sync".to_string()),
        "{lines:#?}"
    );
    // Without it, a package the lock does not name is read where it
    // is installed, and is said as it is.
    requirement.no_unrecorded = false;
    let found = broken_in(&files, &requirement, &shipped(), &packages, &left);
    let lines = said(&found);
    assert!(
        lines.contains(&"more.py:6 loose.fetch not sure: one way to call out over HTTP: loose.fetch is http here, outside main.py::sync".to_string()),
        "{lines:#?}"
    );
    assert!(!lines.iter().any(|line| line.contains("unrecorded")));
}

#[test]
fn what_the_folder_leaves_out_is_not_its_own_code_crossing_its_edge() {
    let tree = Tree::new("left");
    tree.write(
        "app/thirdparty/six.py",
        "import http.client\n\n\ndef get(host):\n    return http.client.HTTPConnection(host)\n",
    );
    let (files, packages, left) = take(&tree.app(), None);
    let found = broken_in(&files, &http(&["main.py"]), &shipped(), &packages, &left);
    assert!(
        !found
            .iter()
            .any(|broken| broken.place().file.starts_with("thirdparty/")),
        "{:?}",
        said(&found)
    );
    let found = broken_in(
        &files,
        &http(&["main.py"]),
        &shipped(),
        &packages,
        &Left::default(),
    );
    assert!(
        found
            .iter()
            .any(|broken| broken.place().file == "thirdparty/six.py")
    );
}

#[test]
fn what_a_rust_file_writes_for_its_tests_breaks_nothing_as_the_census_leaves_it_out() {
    // The census leaves out a Rust file's `#[cfg(test)]` items and its
    // `mod tests` (Left::tests_in); a requirement leaves out the same.
    let walk = "\
use std::fs;

pub fn save(path: &str) {
    fs::write(path, b\"x\").unwrap();
}

#[cfg(test)]
fn scratch(path: &str) {
    fs::write(path, b\"t\").unwrap();
}

#[cfg(test)]
mod tests {
    use std::fs;

    fn helper(path: &str) {
        fs::write(path, b\"t\").unwrap();
    }
}
";
    let files = real(&[("src/walk.rs", walk)]);
    let requirement = Requirement {
        name: "one way to write a file".to_string(),
        capability: Some("files-write".to_string()),
        only_in: vec!["src/store.rs".to_string()],
        ..Requirement::default()
    };
    let left = Left::of(None);
    let found = broken_in(
        &files,
        &requirement,
        &shipped(),
        &Packages::default(),
        &left,
    );
    assert_eq!(
        found
            .iter()
            .map(|broken| broken.place().function.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
        ["save"],
        "{:?}",
        said(&found)
    );
    // A folder that leaves nothing out has them all.
    let found = broken(&files, &requirement);
    assert_eq!(found.len(), 3, "{:?}", said(&found));
}

// ---- as a file writes it ----

#[test]
fn a_requirement_over_a_capability_is_read_and_written_as_the_file_says() {
    let project = Project::parse(
        "[[require]]\nname = \"one way to call out over HTTP\"\ncapability = \"http\"\nonly_in = [\"app/net/client.py::request\", \"app/net/**\"]\nmessage = \"Call out over HTTP with app.net.client.request\"\nno_unrecorded = true\n",
    )
    .expect("it reads");
    let requirement = &project.requirements()[0];
    assert_eq!(requirement.capability.as_deref(), Some("http"));
    assert_eq!(requirement.calls, None);
    assert!(requirement.no_unrecorded);
    assert_eq!(
        requirement.only_in,
        ["app/net/client.py::request", "app/net/**"]
    );
    let refused = |text: &str| Project::parse(text).expect_err("refused");
    let both = refused(
        "[[require]]\nname = \"x\"\ncapability = \"http\"\ncalls = \"cipher\"\nonly_in = [\"a.py\"]\n",
    );
    assert!(both.contains("capability and calls"), "{both}");
    for path in [
        "from = \"request\"",
        "to = \"sql\"",
        "through = \"auth\"",
        "by = \"value\"",
    ] {
        let said = refused(&format!(
            "[[require]]\nname = \"x\"\ncapability = \"http\"\n{path}\nonly_in = [\"a.py\"]\n"
        ));
        assert!(said.contains("goes alone"), "{said}");
    }
    let nowhere = refused("[[require]]\nname = \"x\"\ncapability = \"http\"\n");
    assert!(nowhere.contains("only_in"), "{nowhere}");
    let alone = refused(
        "[[require]]\nname = \"x\"\ncalls = \"cipher\"\nonly_in = [\"a.py\"]\nno_unrecorded = true\n",
    );
    assert!(alone.contains("no_unrecorded"), "{alone}");
    // Written by an edit, and changed back to a path's.
    let edits: Vec<Edit> = serde_json::from_value(serde_json::json!([{"op": "require",
        "requirement": {"name": "one way to call out over HTTP", "capability": "http",
                        "only_in": ["app/net/client.py::request"],
                        "message": "use app.net.client.request", "no_unrecorded": true}}]))
    .expect("edits");
    let written = edit("", &edits).expect("it applies");
    assert_eq!(
        written,
        "[[require]]\nname = \"one way to call out over HTTP\"\ncapability = \"http\"\nonly_in = [\"app/net/client.py::request\"]\nno_unrecorded = true\nmessage = \"use app.net.client.request\"\n"
    );
    let edits: Vec<Edit> = serde_json::from_value(serde_json::json!([{"op": "require",
        "requirement": {"name": "one way to call out over HTTP", "from": "request",
                        "to": "sql"}}]))
    .expect("edits");
    let back = edit(&written, &edits).expect("it applies");
    assert!(
        !back.contains("capability") && !back.contains("no_unrecorded"),
        "{back}"
    );
}
