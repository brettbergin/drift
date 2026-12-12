//! Dependencies are read, not listed: what the packages a folder
//! imports reach, worked out by reading them where they are
//! installed, and written to and read from the folder's lock. The
//! packages are `tests/apps/packages/site-packages`, written to look
//! like what an installer leaves, and the folder that uses them is
//! `tests/apps/packages/app`. Nothing is installed or run.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{languages, root, under};
use drift_flow::{
    Bounds, Catalogs, Environment, File, Lasting, Lock, Origin, PackageBounds, Packages,
    PackagesAsked, Project, Readers, read_packages, summaries,
};

fn fixture() -> PathBuf {
    root().join("engine/crates/drift-flow/tests/apps/packages")
}

/// A store that lasts as long as a test, and counts what it is asked.
#[derive(Default)]
struct Store {
    kept: Mutex<HashMap<String, Vec<u8>>>,
}

impl Lasting for Store {
    fn find(&self, keys: &[String]) -> Vec<Option<Vec<u8>>> {
        let kept = self.kept.lock().unwrap();
        keys.iter().map(|key| kept.get(key).cloned()).collect()
    }

    fn keep(&self, entries: Vec<(String, Vec<u8>)>) {
        self.kept.lock().unwrap().extend(entries);
    }
}

/// The files of the folder at `folder`, read by the packs' own
/// catalogs.
fn folder_files(folder: &Path) -> Vec<File> {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    under(folder)
        .iter()
        .filter(|(path, _)| path.ends_with(".py") && !path.contains("site-packages"))
        .map(|(path, text)| readers.read(&mut languages, path, text).expect("read"))
        .collect()
}

struct Taken {
    files: Vec<File>,
    packages: Packages,
}

fn take_with(
    folder: &Path,
    lock: Option<&Lock>,
    live: bool,
    store: Option<Arc<dyn Lasting>>,
    environment: &Environment,
) -> Taken {
    let mut files = folder_files(folder);
    let listed = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| Project::parse(&text).expect("rules").dependencies().clone())
        .unwrap_or_default();
    let mut languages = languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let asked = PackagesAsked {
        folder,
        listed: &listed,
        environment,
        lock,
        live,
        bounds: PackageBounds::default(),
        lasting: store,
        left: &drift_flow::Left::default(),
    };
    let packages = read_packages(
        &asked,
        &files,
        &mut languages,
        &mut readers,
        &|| true,
        &|_, _, _| {},
    );
    packages.apply(&mut files);
    Taken { files, packages }
}

fn take(lock: Option<&Lock>) -> Taken {
    take_with(
        &fixture().join("app"),
        lock,
        false,
        None,
        &Environment::default(),
    )
}

/// What each name the folder calls reaches, a line each:
/// `name: effect (certain|by name) via door`, or `name: nothing`.
fn told(packages: &Packages) -> Vec<String> {
    let mut lines = Vec::new();
    for package in &packages.packages {
        for name in &package.names {
            if name.effects.is_empty() {
                lines.push(format!(
                    "{}: {}",
                    name.name,
                    if name.unresolved {
                        "not found"
                    } else {
                        "nothing"
                    }
                ));
            }
            for effect in &name.effects {
                lines.push(format!(
                    "{}: {} ({}) via {}",
                    name.name,
                    effect.effect,
                    if effect.certain { "certain" } else { "by name" },
                    effect.via
                ));
            }
        }
    }
    lines
}

#[test]
fn each_name_a_folder_calls_has_what_its_package_reaches() {
    let taken = take(None);
    assert_eq!(taken.packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&taken.packages),
        vec![
            // Not installed: its name is said, and nothing of it.
            "absent.call: not found",
            "crowd.calm: nothing",
            "crowd.pair: proc (by name) via subprocess.run",
            // Five classes have a `run`: the name says nothing.
            "crowd.start: nothing",
            "fakehttp.Session: env (certain) via os.environ",
            "fakehttp.Session: net.http (certain) via http.client.HTTPConnection",
            "fakehttp.get: env (certain) via os.environ",
            "fakehttp.get: net.http (certain) via http.client.HTTPConnection",
            // Pure helpers stay clean, beside a class that has a
            // `get` and a `send` of its own.
            "fakehttp.helpers.CaseDict: nothing",
            "fakehttp.helpers.quote: nothing",
            "mixed.fast: native (certain) via mixed._core.fast",
            "mixed.slow: nothing",
            "single.double: nothing",
            "single.stamp: clock (certain) via time.time",
            "speedy.go: native (certain) via speedy.go",
            // Through a package that imports another.
            "wrapper.fetch: env (certain) via os.environ",
            "wrapper.fetch: net.http (certain) via http.client.HTTPConnection",
            "wrapper.label: nothing",
        ]
    );
}

#[test]
fn a_chain_is_kept_from_the_name_to_the_door() {
    let taken = take(None);
    let (_, name) = taken.packages.name("wrapper.fetch").expect("used");
    let reached = name
        .effects
        .iter()
        .find(|effect| effect.effect == "net.http")
        .expect("net.http");
    assert_eq!(
        reached.chain,
        vec![
            "wrapper/__init__.py:6  fetch calls fakehttp.get",
            "fakehttp/api.py:10  get calls request",
            "fakehttp/api.py:6  request calls session.request",
            "fakehttp/sessions.py:24  Session.request calls self.send",
            "fakehttp/sessions.py:27  Session.send calls self.adapter.send",
            "fakehttp/adapters.py:9  Adapter.send calls self.connect",
            "fakehttp/adapters.py:14  Adapter.connect reaches http.client.HTTPConnection: net.http",
        ]
    );
    // A link by name alone says so.
    let (_, pair) = taken.packages.name("crowd.pair").expect("used");
    assert_eq!(
        pair.effects[0].chain,
        vec![
            "crowd/__init__.py:40  pair calls worker.flip (by name, not sure)",
            "crowd/__init__.py:9  Shell.flip reaches subprocess.run: proc",
        ]
    );
}

#[test]
fn a_package_is_found_with_its_version_and_what_it_reaches_at_all() {
    let taken = take(None);
    let said: Vec<String> = taken
        .packages
        .packages
        .iter()
        .map(|package| {
            format!(
                "{} {} {} {}{} [{}]",
                package.name,
                package.version.as_deref().unwrap_or("-"),
                package.distribution.as_deref().unwrap_or("-"),
                package.how,
                if package.native { " native" } else { "" },
                package.reaches.join(" ")
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            "absent - - unknown []",
            "crowd 0.1 crowd read [proc]",
            "fakehttp 1.2.3 fakehttp read [env net.http]",
            "mixed 1.0 mixed read native [native]",
            // One file, installed under another name.
            "single 2.0 single-file read [clock]",
            "speedy 3.1 speedy read native [native]",
            // The backstop: what it imports reaches, it may.
            "wrapper 0.5 wrapper read [env net.http]",
        ]
    );
    // A module of the folder's own is no package; one that is not
    // installed is unknown, and said.
    assert_eq!(taken.packages.unknown, vec!["absent"]);
    assert!(taken.packages.unrecorded.is_empty() && taken.packages.stale.is_empty());
    assert!(taken.packages.package("tools").is_none());
    assert!(taken.packages.package("os").is_none());
    let wrapper = taken.packages.package("wrapper").expect("wrapper");
    assert_eq!(wrapper.imports, vec!["fakehttp"]);
}

/// The effect sites of the app's `main.py`, a line each.
fn sites(taken: &Taken) -> Vec<String> {
    let main = taken
        .files
        .iter()
        .find(|file| file.path == "main.py")
        .expect("main.py");
    main.facts
        .effects
        .iter()
        .map(|site| {
            format!(
                "{}: {} {}.{} {}{}{}",
                site.at.line + 1,
                site.effect,
                site.module,
                site.name,
                site.origin.word(),
                if site.sure { "" } else { " unsure" },
                if site.certain { "" } else { " by-name" },
            )
        })
        .collect()
}

#[test]
fn a_call_of_a_package_is_an_effect_site_with_where_it_comes_from() {
    let taken = take(None);
    assert_eq!(
        sites(&taken),
        vec![
            "16: env fakehttp.get read",
            "16: net.http fakehttp.get read",
            "17: env fakehttp.Session read",
            "17: net.http fakehttp.Session read",
            "28: env wrapper.fetch read",
            "28: net.http wrapper.fetch read",
            "32: clock single.stamp read",
            "36: native mixed.fast read",
            "36: native speedy.go read",
            "40: proc crowd.pair read by-name",
            // The runtime's own door, by the pack's table as before.
            "44: env os.getenv table",
        ]
    );
    // And a function of the folder's reaches it, surely.
    let all = summaries(&taken.files, &[], &Bounds::default());
    let main = taken
        .files
        .iter()
        .position(|file| file.path == "main.py")
        .unwrap();
    let sync = all
        .scopes()
        .find(|scope| {
            scope.file == main
                && all.summary(&taken.files, *scope).function.as_deref() == Some("sync")
        })
        .expect("sync");
    let reached = all.chain(&taken.files, sync, "net.http").expect("net.http");
    assert!(reached.sure);
    let door = reached.door.clone().expect("a door");
    assert_eq!((door.origin, door.certain), (Origin::Read, true));
    assert_eq!(
        reached.lines().last().map(String::as_str),
        Some("main.py:16  sync reaches fakehttp.get: net.http (read of its package)")
    );
}

#[test]
fn a_lock_is_written_the_same_every_time_and_read_back() {
    let taken = take(None);
    let lock = taken.packages.lock(None);
    let written = lock.written();
    let (read, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(read, lock);
    assert_eq!(read.written(), written);
    // From another read of the same packages: the same bytes.
    assert_eq!(take(None).packages.lock(None).written(), written);
    assert!(written.is_ascii() && !written.contains(fixture().to_str().unwrap()));
    // The whole file, as it is read by eye: `DRIFT_WRITE_EXPECTED=1`
    // writes it again after a change that is meant.
    if std::env::var_os("DRIFT_WRITE_EXPECTED").is_some() {
        std::fs::write(fixture().join("expected.lock"), &written).unwrap();
    }
    let expected = std::fs::read_to_string(fixture().join("expected.lock")).unwrap();
    assert_eq!(written, expected);
}

#[test]
fn what_the_lock_says_stands_over_what_is_installed() {
    // A lock that says other than a read would.
    let text = r#"
version = 1

[[package]]
language = "python"
name = "fakehttp"
version = "1.2.3"
how = "read"
reaches = ["db"]

[[package.name_used]]
name = "fakehttp.get"
effects = [{ effect = "db", certain = true, via = "sqlite3.connect" }]

[[package.name_used]]
name = "fakehttp.helpers.quote"
effects = []

[[package.name_used]]
name = "fakehttp.helpers.CaseDict"
effects = []
"#;
    let (lock, problems) = Lock::parse(text);
    assert_eq!(problems, Vec::<String>::new());
    let taken = take(Some(&lock));
    let fakehttp = taken.packages.package("fakehttp").expect("fakehttp");
    assert_eq!(fakehttp.how, "lock");
    assert_eq!(fakehttp.reaches, vec!["db"]);
    let lines = sites(&taken);
    assert!(
        lines.contains(&"16: db fakehttp.get lock".to_string()),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|line| line.starts_with("16: net.http")));
    // A name the lock's package does not have is read, and said.
    assert_eq!(taken.packages.unrecorded_names, vec!["fakehttp.Session"]);
    assert!(lines.contains(&"17: net.http fakehttp.Session read".to_string()));
    // Packages it does not name are read where they are, and said.
    assert_eq!(
        taken.packages.unrecorded,
        vec!["crowd", "mixed", "single", "speedy", "wrapper"]
    );
    assert_eq!(taken.packages.unknown, vec!["absent"]);
    assert!(lines.contains(&"32: clock single.stamp read".to_string()));
}

#[test]
fn a_lock_that_is_not_what_is_installed_is_stale_and_still_used() {
    let lock = take(None).packages.lock(None);
    let mut older = lock.clone();
    for package in &mut older.packages {
        if package.name == "fakehttp" {
            package.version = Some("1.0.0".to_string());
        }
        if package.name == "single" {
            package.digest = Some("0".repeat(32));
        }
    }
    let taken = take(Some(&older));
    let stale: Vec<(&str, &str)> = taken
        .packages
        .stale
        .iter()
        .map(|stale| (stale.name.as_str(), stale.why.as_str()))
        .collect();
    assert_eq!(
        stale,
        vec![
            (
                "fakehttp",
                "the lock has fakehttp 1.0.0 and 1.2.3 is installed"
            ),
            (
                "single",
                "the lock has other files of single than are installed, of the same version"
            ),
        ]
    );
    assert_eq!(taken.packages.package("fakehttp").unwrap().how, "lock");
    assert!(taken.packages.unrecorded.is_empty());
    // With every package in the lock, the sites are the lock's, and
    // the same as a read's.
    let read = sites(&take(None));
    let locked: Vec<String> = sites(&taken)
        .iter()
        .map(|line| line.replace(" lock", " read"))
        .collect();
    assert_eq!(locked, read);
}

#[test]
fn with_a_lock_and_nothing_installed_the_answer_is_the_same() {
    let lock = take(None).packages.lock(None);
    // The same app, somewhere its packages are not.
    let elsewhere = std::env::temp_dir().join(format!("drift-packages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&elsewhere);
    std::fs::create_dir_all(elsewhere.join("tools")).unwrap();
    for file in ["main.py", "tools/text.py", "tools/__init__.py"] {
        std::fs::copy(fixture().join("app").join(file), elsewhere.join(file)).unwrap();
    }
    let bare = take_with(&elsewhere, None, false, None, &Environment::default());
    assert_eq!(
        bare.packages.unknown,
        vec![
            "absent", "crowd", "fakehttp", "mixed", "single", "speedy", "wrapper"
        ]
    );
    assert_eq!(sites(&bare), vec!["44: env os.getenv table"]);
    let locked = take_with(
        &elsewhere,
        Some(&lock),
        false,
        None,
        &Environment::default(),
    );
    let here: Vec<String> = sites(&take(None))
        .iter()
        .map(|line| line.replace(" read", " lock"))
        .collect();
    assert_eq!(sites(&locked), here);
    assert_eq!(locked.packages.unknown, vec!["absent"]);
    assert!(locked.packages.stale.is_empty() && locked.packages.unrecorded.is_empty());
    // The environment is told, never looked for: with it, they are
    // found again.
    let venv = elsewhere.join("venv");
    std::fs::create_dir_all(venv.join("lib/python3.12")).unwrap();
    std::fs::write(venv.join("pyvenv.cfg"), "home = /nowhere\n").unwrap();
    copy(
        &fixture().join("site-packages"),
        &venv.join("lib/python3.12/site-packages"),
    );
    let outside = std::env::temp_dir().join(format!("drift-packages-venv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::rename(&venv, &outside).unwrap();
    let told = Environment {
        virtual_env: Some(outside.clone()),
        ..Environment::default()
    };
    let found = take_with(&elsewhere, None, false, None, &told);
    assert_eq!(found.packages.unknown, vec!["absent"]);
    assert_eq!(sites(&found), sites(&take(None)));
    // And one inside the folder is found with nothing told.
    std::fs::rename(&outside, elsewhere.join(".venv")).unwrap();
    let inside = take_with(&elsewhere, None, false, None, &Environment::default());
    assert_eq!(sites(&inside), sites(&take(None)));
    let _ = std::fs::remove_dir_all(&elsewhere);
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

#[test]
fn what_a_person_declares_stands_and_survives_a_rewrite() {
    let text = r#"
version = 1

[[package]]
language = "python"
name = "absent"
how = "declared"
effects = ["db"]

[[package]]
language = "python"
name = "speedy"
how = "declared"

[[package.name_used]]
name = "speedy.go"
effects = [{ effect = "crypto.cipher" }]

[[package]]
language = "python"
name = "elsewhere"
how = "declared"
effects = ["net.raw"]
"#;
    let (lock, problems) = Lock::parse(text);
    assert_eq!(problems, Vec::<String>::new());
    // Even when everything installed is read again.
    let taken = take_with(
        &fixture().join("app"),
        Some(&lock),
        true,
        None,
        &Environment::default(),
    );
    let lines = sites(&taken);
    assert!(
        lines.contains(&"36: crypto.cipher speedy.go declared".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"44: db absent.call declared".to_string()),
        "{lines:?}"
    );
    assert!(taken.packages.unknown.is_empty());
    assert_eq!(taken.packages.package("speedy").unwrap().how, "declared");
    assert_eq!(taken.packages.package("fakehttp").unwrap().how, "read");
    let rewritten = taken.packages.lock(Some(&lock));
    for name in ["absent", "speedy", "elsewhere"] {
        assert_eq!(
            rewritten.package("python", name),
            lock.package("python", name),
            "{name}"
        );
    }
    assert_eq!(
        rewritten
            .package("python", "fakehttp")
            .unwrap()
            .version
            .as_deref(),
        Some("1.2.3")
    );
    let changes = rewritten.changes(&lock);
    assert_eq!(
        changes.packages_added,
        vec!["crowd", "fakehttp", "mixed", "single", "wrapper"]
    );
    assert!(changes.packages_removed.is_empty() && changes.packages_changed.is_empty());
}

#[test]
fn what_differs_between_two_locks_is_said_in_words() {
    let lock = take(None).packages.lock(None);
    let mut before = lock.clone();
    before.packages.retain(|package| package.name != "wrapper");
    for package in &mut before.packages {
        if package.name == "fakehttp" {
            package.version = Some("1.0.0".to_string());
            package.names.retain(|name| name.name != "fakehttp.Session");
            for name in &mut package.names {
                if name.name == "fakehttp.get" {
                    name.effects.retain(|effect| effect.effect != "env");
                }
            }
        }
        if package.name == "single" {
            package.names[0].name = "single.gone".to_string();
        }
    }
    let changes = lock.changes(&before);
    assert_eq!(
        changes.lines,
        vec![
            "fakehttp was 1.0.0 and is 1.2.3",
            "fakehttp.Session is added: env, net.http",
            "fakehttp.get gains env",
            "single.double is added: no effect",
            "single.gone is removed",
            "wrapper 0.5 is added (read), with 2 of its names",
        ]
    );
    assert_eq!(changes.packages_changed, vec!["fakehttp", "single"]);
    assert_eq!(changes.effects_gained, vec!["fakehttp.get: env"]);
    assert!(lock.changes(&lock).is_empty());
}

#[test]
fn a_package_read_once_is_not_read_through_again() {
    let store: Arc<dyn Lasting> = Arc::new(Store::default());
    let app = fixture().join("app");
    let first = take_with(
        &app,
        None,
        false,
        Some(store.clone()),
        &Environment::default(),
    );
    // Nine files of five packages; the compiled one has none.
    assert_eq!(first.packages.parsed, 9);
    assert!(
        first
            .packages
            .packages
            .iter()
            .all(|package| !package.cached)
    );
    let second = take_with(
        &app,
        None,
        false,
        Some(store.clone()),
        &Environment::default(),
    );
    assert_eq!(second.packages.parsed, 0);
    assert!(
        second
            .packages
            .packages
            .iter()
            .filter(|package| package.how == "read")
            .all(|package| package.cached)
    );
    assert_eq!(told(&second.packages), told(&first.packages));
    assert_eq!(sites(&second), sites(&first));
    // And a second folder that uses the same packages reads nothing.
    let other = std::env::temp_dir().join(format!("drift-packages-other-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&other);
    copy(&fixture().join("site-packages"), &other.join("deps"));
    std::fs::create_dir_all(other.join("app/.drift")).unwrap();
    std::fs::write(
        other.join("app/.drift/flow.toml"),
        "[dependencies]\npython = [\"../deps\"]\n",
    )
    .unwrap();
    std::fs::write(
        other.join("app/job.py"),
        "import fakehttp\n\ndef run(url):\n    return fakehttp.post(url)\n",
    )
    .unwrap();
    let third = take_with(
        &other.join("app"),
        None,
        false,
        Some(store),
        &Environment::default(),
    );
    assert_eq!(third.packages.parsed, 0);
    assert_eq!(
        told(&third.packages),
        vec![
            "fakehttp.post: env (certain) via os.environ",
            "fakehttp.post: net.http (certain) via http.client.HTTPConnection",
        ]
    );
    let _ = std::fs::remove_dir_all(&other);
}

#[test]
fn a_lock_that_is_wrong_says_what_is() {
    let (lock, problems) = Lock::parse(
        "version = 1\n\n[[package]]\nlanguage = \"python\"\nname = \"a\"\nreaches = [\"web\"]\n\n\
         [[package]]\nlanguage = \"python\"\nname = \"b\"\nhow = \"guessed\"\n\n\
         [[package]]\nlanguage = \"python\"\nname = \"c\"\n\n[[package.name_used]]\nname = \"d.e\"\n\n\
         [[package]]\nlanguage = \"python\"\nname = \"ok\"\n",
    );
    assert_eq!(lock.packages.len(), 1);
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].contains("web") && problems[1].contains("guessed"));
    let (none, problems) = Lock::parse("version = 9\n");
    assert!(none.packages.is_empty());
    assert_eq!(
        problems,
        vec!["it is written in layout 9, and this drift reads layouts 1 and 2"]
    );
    // A folder's own rules say where its packages are.
    let project = Project::parse("[dependencies]\npython = [\"../deps\"]\n").unwrap();
    assert_eq!(
        project.dependencies(),
        &BTreeMap::from([("python".to_string(), vec!["../deps".to_string()])])
    );
}
