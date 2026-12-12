//! Ways through packages: a call of a name of a package a folder
//! imports is a site of a capability as a call of the runtime's own
//! door is, its way goes through the package, and whether it counts
//! as sure is what `EffectSite::holds` says: certain (as read, or as
//! the folder's effects lock records it), or declared by a person. The packages are those of
//! `tests/apps/packages`, with one more written here whose only
//! reach of the network is by a method's name. And what a folder
//! leaves out of its ways (`ignore`, and code kept for others).

mod common;

use std::path::{Path, PathBuf};

use common::{languages, root, under};
use drift_flow::{
    Bounds, Capabilities, CapabilityCensus, CapabilityWay, CapabilityWays, Catalogs, Environment,
    File, Left, Lock, Origin, PackageBounds, Packages, PackagesAsked, Project, Readers, ViaFrom,
    capability_census_of, read_packages, summaries,
};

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

/// A folder of this test's own, gone when it is.
struct Tree(PathBuf);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Tree {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("drift-ways-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The fixture's packages and its app, with `loose` beside them:
    /// a package whose `fetch` reaches the network only through a
    /// method two classes have, and a file of the app that calls it.
    fn packages(name: &str) -> Self {
        let tree = Self::new(name);
        copy(&fixture(), &tree.0);
        tree.write(
            "site-packages/loose-0.3.dist-info/METADATA",
            "Metadata-Version: 2.1\nName: loose\nVersion: 0.3\n",
        );
        tree.write(
            "site-packages/loose/__init__.py",
            "import http.client\n\n\nclass Wire:\n    def push(self, host):\n        return http.client.HTTPConnection(host)\n\n\nclass Null:\n    def push(self, host):\n        return None\n\n\ndef fetch(wire, host):\n    return wire.push(host)\n",
        );
        tree.write(
            "app/more.py",
            "import loose\n\n\ndef pull(wire, host):\n    return loose.fetch(wire, host)\n",
        );
        tree
    }

    fn app(&self) -> PathBuf {
        self.0.join("app")
    }
}

struct Taken {
    files: Vec<File>,
    packages: Packages,
    left: Left,
}

/// The folder at `folder` read as drift reads one: its files, the
/// packages it imports by `lock` or as they are installed, made sites
/// of its files, and what it leaves out.
fn take(folder: &Path, lock: Option<&Lock>) -> Taken {
    let project = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| Project::parse(&text).expect("rules"));
    let listed = project
        .as_ref()
        .map(|project| project.dependencies().clone())
        .unwrap_or_default();
    let left = Left::of(project.as_ref());
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let mut files: Vec<File> = under(folder)
        .iter()
        .filter(|(path, _)| path.ends_with(".py") || path.ends_with(".js"))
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
    Taken {
        files,
        packages,
        left,
    }
}

fn census(taken: &Taken) -> CapabilityCensus {
    let (capabilities, problems) = Capabilities::load(languages().packs());
    assert_eq!(problems, Vec::<String>::new());
    let all = summaries(&taken.files, &[], &Bounds::default());
    capability_census_of(
        &taken.files,
        &all,
        &capabilities,
        &taken.packages,
        &taken.left,
    )
}

fn found<'a>(census: &'a CapabilityCensus, name: &str) -> &'a CapabilityWays {
    census
        .capabilities
        .iter()
        .find(|found| found.name == name)
        .unwrap_or_else(|| panic!("no capability {name}"))
}

/// A way a line: its place, what it goes through and where that is
/// from, and how many of its sites count as sure.
fn said(ways: &CapabilityWays) -> Vec<String> {
    let mut lines: Vec<String> = ways
        .ways
        .iter()
        .map(|way| {
            format!(
                "{} via {}{} ({}) {} of {} sure",
                way.place,
                way.via,
                way.version
                    .as_deref()
                    .map(|version| format!(" {version}"))
                    .unwrap_or_default(),
                way.from.word(),
                way.sure_sites,
                way.sites
            )
        })
        .collect();
    lines.sort();
    lines
}

fn way<'a>(ways: &'a CapabilityWays, place: &str) -> &'a CapabilityWay {
    ways.ways
        .iter()
        .find(|way| way.place == place)
        .unwrap_or_else(|| panic!("no way {place}"))
}

#[test]
fn a_call_of_a_packages_name_is_a_way_through_that_package() {
    let tree = Tree::packages("via");
    let live = take(&tree.app(), None);
    assert_eq!(live.packages.problems, Vec::<String>::new());
    // Read now, what drift read of a package counts as sure of nothing
    // until a person confirms it.
    let census_live = census(&live);
    assert_eq!(
        said(found(&census_live, "http")),
        [
            "main.py::relay via wrapper 0.5 (package) 0 of 1 sure",
            "main.py::sync via fakehttp 1.2.3 (package) 0 of 2 sure",
            "more.py::pull via loose 0.3 (package) 0 of 1 sure",
        ]
    );
    let read_now = &way(found(&census_live, "http"), "main.py::sync").shown[0];
    assert_eq!(
        (read_now.origin, read_now.certain, read_now.holds),
        (Origin::Read, Some(true), Some(false))
    );
    // Recorded, and confirmed by a person.
    let mut lock = live.packages.lock(None);
    for package in ["fakehttp", "wrapper", "loose"] {
        lock.confirm(None, package, &[]).expect("confirmed");
    }
    let taken = take(&tree.app(), Some(&lock));
    assert_eq!(taken.packages.problems, Vec::<String>::new());
    let census = census(&taken);
    let http = found(&census, "http");
    assert_eq!(
        said(http),
        [
            "main.py::relay via wrapper 0.5 (package) 1 of 1 sure",
            // Two calls of the package's names in one function.
            "main.py::sync via fakehttp 1.2.3 (package) 2 of 2 sure",
            // By a name alone inside the package: a guess, said, and
            // not counted, confirmed or not.
            "more.py::pull via loose 0.3 (package) 0 of 1 sure",
        ]
    );
    assert_eq!((http.ways_total, http.ways_sure, http.vias), (3, 2, 3));
    let sync = way(http, "main.py::sync");
    assert_eq!(sync.from, ViaFrom::Package);
    let site = &sync.shown[0];
    assert_eq!(
        (
            site.module.as_str(),
            site.name.as_str(),
            site.origin,
            site.certain,
            site.holds
        ),
        ("fakehttp", "get", Origin::Lock, Some(true), Some(true))
    );
    let package = site.package.as_ref().expect("its package");
    assert_eq!(
        (
            package.name.as_str(),
            package.version.as_deref(),
            package.how.as_str()
        ),
        ("fakehttp", Some("1.2.3"), "lock")
    );
    // The page groups by the package, with its version.
    let page = http.page(0, 10);
    let groups: Vec<String> = page
        .groups
        .iter()
        .map(|group| {
            format!(
                "{}:{}:{} {}",
                group.from.word(),
                group.via,
                group.version.as_deref().unwrap_or("-"),
                group.total
            )
        })
        .collect();
    assert_eq!(
        groups,
        [
            "package:fakehttp:1.2.3 1",
            "package:wrapper:0.5 1",
            "package:loose:0.3 1"
        ]
    );
    // A door of the runtime's own is as it was: no package, and what
    // is written out of it has nothing new.
    let config = found(&census, "config");
    let elsewhere = way(config, "main.py::elsewhere");
    assert_eq!(
        (elsewhere.from, elsewhere.via.as_str()),
        (ViaFrom::Runtime, "os")
    );
    let written = serde_json::to_value(&elsewhere.shown[0]).unwrap();
    for key in ["origin", "certain", "holds", "package"] {
        assert!(written.get(key).is_none(), "{key} in {written}");
    }
    assert!(
        serde_json::to_value(elsewhere)
            .unwrap()
            .get("version")
            .is_none()
    );
}

#[test]
fn what_is_by_name_inside_a_package_counts_only_once_a_person_declares_it() {
    let tree = Tree::packages("lock");
    // Read where it is installed: said, never counted.
    let live = take(&tree.app(), None);
    let before = census(&live);
    let pull = way(found(&before, "http"), "more.py::pull").clone();
    assert_eq!((pull.sites, pull.sure_sites, pull.sure), (1, 0, false));
    assert!(pull.unsure_only());
    let site = &pull.shown[0];
    assert_eq!(
        (site.sure, site.origin, site.certain, site.holds),
        (true, Origin::Read, Some(false), Some(false))
    );
    // The same of a program started by a method's name.
    let workers = way(found(&before, "subprocess"), "main.py::workers");
    assert_eq!((workers.sites, workers.sure_sites), (1, 0));

    // The lock written, the folder read by it: the lock records that
    // what the name does was worked out by a method's name
    // (`certain = false`), and a guess recorded is still a guess. It
    // is said, and does not count.
    let mut lock = live.packages.lock(None);
    // A person confirmed what drift read certainly; of `loose`, a
    // guess, there is nothing to confirm.
    for package in ["fakehttp", "wrapper", "loose"] {
        lock.confirm(None, package, &[]).expect("confirmed");
    }
    assert!(
        lock.package("python", "loose")
            .is_some_and(|loose| !loose.confirms("net.http"))
    );
    let locked = take(&tree.app(), Some(&lock));
    let after = census(&locked);
    let http = found(&after, "http");
    let pull = way(http, "more.py::pull");
    assert_eq!((pull.sites, pull.sure_sites, pull.sure), (1, 0, false));
    assert!(pull.unsure_only());
    let site = &pull.shown[0];
    assert_eq!(
        (site.sure, site.origin, site.certain, site.holds),
        (true, Origin::Lock, Some(false), Some(false))
    );
    assert_eq!(site.package.as_ref().unwrap().how, "lock");
    assert_eq!((http.ways_total, http.ways_sure), (3, 2));
    let workers = way(found(&after, "subprocess"), "main.py::workers");
    assert_eq!((workers.sites, workers.sure_sites), (1, 0));

    // A person who knows what `loose` does declares it: theirs, and
    // it counts.
    for package in &mut lock.packages {
        if package.name == "loose" {
            package.how = drift_flow::LockedHow::Declared;
        }
    }
    let declared = take(&tree.app(), Some(&lock));
    let after = census(&declared);
    let http = found(&after, "http");
    let pull = way(http, "more.py::pull");
    assert_eq!((pull.sites, pull.sure_sites, pull.sure), (1, 1, true));
    let site = &pull.shown[0];
    assert_eq!(
        (site.sure, site.origin, site.holds),
        (true, Origin::Declared, Some(true))
    );
    assert_eq!((http.ways_total, http.ways_sure), (3, 3));

    // The summary's own rule for a chain inside the folder is not the
    // lock's to change: what `pull` reaches is still not sure there.
    let all = summaries(&locked.files, &[], &Bounds::default());
    let more = locked
        .files
        .iter()
        .position(|file| file.path == "more.py")
        .unwrap();
    let scope = all
        .scopes()
        .find(|scope| {
            scope.file == more
                && all.summary(&locked.files, *scope).function.as_deref() == Some("pull")
        })
        .expect("pull");
    let reached = all
        .chain(&locked.files, scope, "net.http")
        .expect("net.http");
    assert!(!reached.sure);
}

#[test]
fn a_site_holds_where_it_is_sure_and_of_the_table_confirmed_or_declared() {
    let tree = Tree::packages("holds");
    let live = take(&tree.app(), None);
    let site = |taken: &Taken, file: &str, name: &str| {
        taken
            .files
            .iter()
            .find(|read| read.path == file)
            .expect("the file")
            .facts
            .effects
            .iter()
            .find(|site| site.name == name)
            .expect("the site")
            .clone()
    };
    // A table's door: as it is sure.
    let getenv = site(&live, "main.py", "getenv");
    assert_eq!((getenv.origin, getenv.holds()), (Origin::Table, true));
    assert!(
        !drift_flow::EffectSite {
            sure: false,
            ..getenv.clone()
        }
        .holds()
    );
    // Read now: never, certain or not. What drift read is said until
    // a person confirms it.
    let get = site(&live, "main.py", "get");
    assert_eq!(
        (get.origin, get.certain, get.holds()),
        (Origin::Read, true, false)
    );
    assert!(get.awaits_confirmation());
    let fetch = site(&live, "more.py", "fetch");
    assert_eq!(
        (fetch.origin, fetch.certain, fetch.holds()),
        (Origin::Read, false, false)
    );
    assert!(!fetch.awaits_confirmation());
    // By the lock: as the lock records it, once a person confirmed its
    // effect of its package. What was worked out by a method's name is
    // recorded as not certain, and a guess recorded is still a guess,
    // confirmed or not; what was certain when it was read holds once
    // confirmed.
    let locked = drift_flow::EffectSite {
        origin: Origin::Lock,
        ..fetch.clone()
    };
    assert!(!locked.holds());
    assert!(
        !drift_flow::EffectSite {
            confirmed: true,
            ..locked.clone()
        }
        .holds()
    );
    let unconfirmed = drift_flow::EffectSite {
        certain: true,
        ..locked.clone()
    };
    assert!(!unconfirmed.holds() && unconfirmed.awaits_confirmation());
    let certain = drift_flow::EffectSite {
        confirmed: true,
        ..unconfirmed
    };
    assert!(certain.holds());
    // Declared by a person: theirs, certain or not.
    let declared = drift_flow::EffectSite {
        origin: Origin::Declared,
        ..fetch.clone()
    };
    assert!(declared.holds());
    // Never where the call is not sure to be of the name.
    for recorded in [certain, declared] {
        assert!(
            !drift_flow::EffectSite {
                sure: false,
                ..recorded
            }
            .holds()
        );
    }
}

#[test]
fn what_a_folder_leaves_out_is_no_way_and_its_imports_are_not_the_folders() {
    let tree = Tree::packages("left");
    // A copy of someone else's code kept in the folder, which reads
    // the environment and uses a package the folder's own code does
    // not; and a file the folder says to leave out.
    tree.write(
        "app/thirdparty/six.py",
        "import os\nimport single\n\n\ndef home():\n    return os.getenv(\"HOME\"), single.stamp()\n",
    );
    tree.write(
        "app/gen/stubs.py",
        "import os\n\n\ndef stub():\n    return os.getenv(\"STUB\")\n",
    );
    tree.write(
        "app/web/vendor/shim.py",
        "import os\n\n\ndef shim():\n    return os.getenv(\"SHIM\")\n",
    );
    let rules = "ignore = [\"gen/**\", \"!web/vendor/**\"]\n\n[dependencies]\npython = [\"../site-packages\"]\n";
    tree.write("app/.drift/flow.toml", rules);
    let taken = take(&tree.app(), None);
    let census = census(&taken);
    let places: Vec<&str> = found(&census, "config")
        .ways
        .iter()
        .map(|way| way.place.as_str())
        .collect();
    // `thirdparty` by its name, `gen` because the folder says so; and
    // the `vendor` the folder says is its own stays.
    assert!(places.contains(&"main.py::elsewhere"), "{places:?}");
    assert!(places.contains(&"web/vendor/shim.py::shim"), "{places:?}");
    assert!(
        !places
            .iter()
            .any(|place| place.starts_with("thirdparty/") || place.starts_with("gen/")),
        "{places:?}"
    );
    // The files are read all the same: only the ways leave them out.
    assert!(
        taken
            .files
            .iter()
            .any(|file| file.path == "thirdparty/six.py")
    );
    // What only the copy calls of a package is not asked of it.
    let single = taken
        .packages
        .package("single")
        .expect("main.py imports it");
    let names: Vec<&str> = single.names.iter().map(|name| name.name.as_str()).collect();
    assert_eq!(names, ["single.double", "single.stamp"]);
    let six = taken
        .files
        .iter()
        .find(|file| file.path == "thirdparty/six.py")
        .unwrap();
    assert!(
        six.facts
            .effects
            .iter()
            .all(|site| site.origin == Origin::Table),
        "{:?}",
        six.facts.effects
    );

    // With nothing left out, each is a way like any other.
    let whole = Taken {
        left: Left::default(),
        ..take(&tree.app(), None)
    };
    let census = self::census(&whole);
    let places: Vec<&str> = found(&census, "config")
        .ways
        .iter()
        .map(|way| way.place.as_str())
        .collect();
    assert!(places.contains(&"thirdparty/six.py::home"), "{places:?}");
    assert!(places.contains(&"gen/stubs.py::stub"), "{places:?}");
}

#[test]
fn ways_are_ordered_by_how_many_files_call_each_surely_before_how_many_calls() {
    // `one` is called five times from one file; `two` once from each
    // of two. Spread over files comes first.
    let sources = [
        (
            "net.py",
            "import urllib.request\n\n\ndef one(url):\n    return urllib.request.urlopen(url)\n\n\ndef two(url):\n    return urllib.request.urlopen(url)\n",
        ),
        (
            "a.py",
            "from net import one, two\n\n\ndef a():\n    return one(1), one(2), one(3), one(4), one(5), two(1)\n",
        ),
        (
            "b.py",
            "from net import two\n\n\ndef b():\n    return two(2)\n",
        ),
    ];
    let files = common::real(&sources);
    let taken = Taken {
        files,
        packages: Packages::default(),
        left: Left::default(),
    };
    let census = census(&taken);
    let http = found(&census, "http");
    let order: Vec<(&str, usize, usize, usize)> = http
        .ways
        .iter()
        .map(|way| {
            (
                way.place.as_str(),
                way.sure_caller_files,
                way.caller_files,
                way.callers,
            )
        })
        .collect();
    assert_eq!(order, [("net.py::two", 2, 2, 2), ("net.py::one", 1, 1, 5)]);
}

/// The fixture's packages with two more written here: `heavy`, which
/// on its way to the network reads the environment, a file, and
/// randomness, and writes to standard output, as a real HTTP library
/// does; and `wirey`, which speaks HTTP over a socket of its own and
/// so reaches only `net.raw`. And a file of the app that calls each.
fn heavy_and_wirey(name: &str) -> Tree {
    let tree = Tree::packages(name);
    tree.write(
        "site-packages/heavy-2.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: heavy\nVersion: 2.0\n",
    );
    tree.write(
        "site-packages/heavy/__init__.py",
        "import http.client\nimport os\nimport random\nimport sys\n\n\ndef get(url):\n    proxy = os.environ.get(\"HTTP_PROXY\")\n    nonce = random.random()\n    with open(\"/etc/hosts\") as hosts:\n        hosts.read()\n    sys.stdout.write(\"get\\n\")\n    return http.client.HTTPSConnection(url)\n",
    );
    tree.write(
        "site-packages/wirey-0.1.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: wirey\nVersion: 0.1\n",
    );
    tree.write(
        "site-packages/wirey/__init__.py",
        "import os\nimport socket\n\n\ndef get(host):\n    home = os.environ.get(\"HOME\")\n    return socket.create_connection((host, 80))\n",
    );
    tree.write(
        "app/calls.py",
        "import heavy\nimport wirey\n\n\ndef fetch(url):\n    return heavy.get(url)\n\n\ndef speak(host):\n    return wirey.get(host)\n",
    );
    tree
}

/// The capabilities `census` found `place` a way of.
fn ways_of(census: &CapabilityCensus, place: &str) -> Vec<String> {
    census
        .capabilities
        .iter()
        .filter(|found| found.ways.iter().any(|way| way.place == place))
        .map(|found| found.name.clone())
        .collect()
}

#[test]
fn a_call_of_a_packages_name_carries_only_the_heaviest_capability_it_fits() {
    let tree = heavy_and_wirey("weight");
    let taken = take(&tree.app(), None);
    // What the call reaches is all of it.
    let calls = taken
        .files
        .iter()
        .find(|file| file.path == "calls.py")
        .expect("calls.py");
    let mut effects: Vec<&str> = calls
        .facts
        .effects
        .iter()
        .filter(|site| site.name == "get" && site.module == "heavy")
        .map(|site| site.effect.as_str())
        .collect();
    effects.sort_unstable();
    assert_eq!(
        effects,
        ["env", "fs.read", "net.http", "random", "stream"],
        "{:?}",
        calls.facts.effects
    );
    // And it is one kind of work: HTTP.
    let census = census(&taken);
    assert_eq!(ways_of(&census, "calls.py::fetch"), ["http"]);
    // The socket of its own is other network, and not configuration.
    assert_eq!(ways_of(&census, "calls.py::speak"), ["network"]);
    // A door of the runtime's own is as it was: the fixture's
    // `elsewhere` reads the environment through `os.getenv`.
    assert!(ways_of(&census, "main.py::elsewhere").contains(&"config".to_string()));
}

/// A package's name that reads a file certainly and reaches a digest
/// only through a method's name (werkzeug's `send_file`, whose ETag
/// is by `generate_etag` reached by name) carries the capability of
/// what it certainly does: it reads files, and is no way to hash. A
/// name that reaches only guesses carries the heaviest of them, and
/// never holds. And a certain effect lighter than a guess beside it
/// (`requests.get` reads `HTTP_PROXY` for certain, and reaches the
/// network by a method's name) may be incidental to the guess: it
/// carries its capability, and does not hold.
#[test]
fn a_package_call_carries_a_capability_through_its_certain_effects_first() {
    let tree = Tree::packages("certain-first");
    tree.write(
        "site-packages/sender-1.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: sender\nVersion: 1.0\n",
    );
    tree.write(
        "site-packages/sender/__init__.py",
        "import hashlib\nimport http.client\nimport os\n\n\nclass Etagger:\n    def stamp(self, data):\n        return hashlib.sha1(data).hexdigest()\n\n\nclass Plain:\n    def stamp(self, data):\n        return None\n\n\nclass Wire:\n    def push(self, host):\n        return http.client.HTTPConnection(host)\n\n\nclass Null:\n    def push(self, host):\n        return None\n\n\ndef send_file(path, maker):\n    with open(path) as handle:\n        data = handle.read()\n    return maker.stamp(data)\n\n\ndef tag(data, maker):\n    return maker.stamp(data)\n\n\ndef get(wire, host):\n    proxy = os.environ.get(\"HTTP_PROXY\")\n    return wire.push(proxy or host)\n",
    );
    tree.write(
        "app/serve.py",
        "import sender\n\n\ndef serve(path, maker):\n    return sender.send_file(path, maker)\n\n\ndef label(data, maker):\n    return sender.tag(data, maker)\n\n\ndef fetch(wire, host):\n    return sender.get(wire, host)\n",
    );
    for lock in [false, true] {
        let live = take(&tree.app(), None);
        let taken = if lock {
            let lock = live.packages.lock(None);
            take(&tree.app(), Some(&lock))
        } else {
            live
        };
        let serve = taken
            .files
            .iter()
            .find(|file| file.path == "serve.py")
            .expect("serve.py");
        let mut reached: Vec<(&str, bool)> = serve
            .facts
            .effects
            .iter()
            .filter(|site| site.name == "send_file")
            .map(|site| (site.effect.as_str(), site.certain))
            .collect();
        reached.sort_unstable();
        assert_eq!(reached, [("crypto.digest", false), ("fs.read", true)]);
        let census = census(&taken);
        assert_eq!(ways_of(&census, "serve.py::serve"), ["files-read"]);
        // It is certain, and a heavier guess sits beside it: which is
        // the call's work cannot be told, so it is said and not sure.
        let read = way(found(&census, "files-read"), "serve.py::serve");
        assert_eq!((read.sites, read.sure_sites), (1, 0));
        // Only a guess: the heaviest of the guesses, said and not sure.
        assert_eq!(ways_of(&census, "serve.py::label"), ["hashing"]);
        let label = way(found(&census, "hashing"), "serve.py::label");
        assert_eq!((label.sites, label.sure_sites), (1, 0));
        // Certain, and outweighed by a guess: said, not sure.
        assert_eq!(ways_of(&census, "serve.py::fetch"), ["config"]);
        let fetch = way(found(&census, "config"), "serve.py::fetch");
        assert_eq!((fetch.sites, fetch.sure_sites), (1, 0));
    }
}

#[test]
fn a_folder_says_a_package_is_http_and_its_calls_are_http_and_no_other_network() {
    let tree = heavy_and_wirey("claims");
    let taken = take(&tree.app(), None);
    let project = Project::parse(
        "[[capability]]\nname = \"http\"\npackages = [\"wirey\"]\n\n[dependencies]\npython = [\"../site-packages\"]\n",
    )
    .expect("rules");
    let (shipped, _) = Capabilities::load(languages().packs());
    let (capabilities, problems) = shipped.over(&project);
    assert_eq!(problems, Vec::<String>::new());
    let http = capabilities.get("http").expect("http");
    assert_eq!(http.packages, ["wirey"]);
    assert_eq!(http.claimed(), ["net"]);
    let all = summaries(&taken.files, &[], &Bounds::default());
    let census = capability_census_of(
        &taken.files,
        &all,
        &capabilities,
        &taken.packages,
        &taken.left,
    );
    assert_eq!(ways_of(&census, "calls.py::speak"), ["http"]);
    assert_eq!(ways_of(&census, "calls.py::fetch"), ["http"]);
    let speak = way(found(&census, "http"), "calls.py::speak");
    assert_eq!(
        (speak.via.as_str(), speak.from),
        ("wirey", ViaFrom::Package)
    );
    // Claims that name what the package does not reach claim nothing.
    let project = Project::parse(
        "[[capability]]\nname = \"http\"\npackages = [\"wirey\"]\nclaims = [\"db\"]\n",
    )
    .expect("rules");
    let (capabilities, _) = shipped.over(&project);
    let census = capability_census_of(
        &taken.files,
        &all,
        &capabilities,
        &taken.packages,
        &taken.left,
    );
    assert_eq!(ways_of(&census, "calls.py::speak"), ["network"]);
}
