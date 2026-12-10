//! Dependencies are read, not listed, for JavaScript and TypeScript:
//! what the packages a folder imports reach, worked out by reading
//! them in `node_modules`, and written to and read from the folder's
//! lock. The packages are `tests/apps/packages_js/app/node_modules`
//! (and one in `vendor`, which the folder lists), written to look like
//! what npm leaves; the folder that uses them is
//! `tests/apps/packages_js/app`. Nothing is installed or run.

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{languages, root, under};
use drift_flow::{
    Catalogs, Environment, File, Lasting, Lock, PackageBounds, Packages, PackagesAsked, Project,
    Readers, read_packages,
};

fn fixture() -> PathBuf {
    root().join("engine/crates/drift-flow/tests/apps/packages_js")
}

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

/// The folder's own files, read by the packs' catalogs.
fn folder_files(folder: &Path) -> Vec<File> {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    under(folder)
        .iter()
        .filter(|(path, _)| {
            (path.ends_with(".js") || path.ends_with(".ts")) && !path.contains("node_modules")
        })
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
    bounds: PackageBounds,
) -> Taken {
    let mut files = folder_files(folder);
    let listed = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| Project::parse(&text).expect("rules").dependencies().clone())
        .unwrap_or_default();
    let mut languages = languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let environment = Environment::default();
    let asked = PackagesAsked {
        folder,
        listed: &listed,
        environment: &environment,
        lock,
        live,
        bounds,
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
        PackageBounds::default(),
    )
}

/// What each name the folder calls reaches, a line each.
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

/// The effect sites of one of the folder's files, a line each.
fn sites(taken: &Taken, path: &str) -> Vec<String> {
    let file = taken
        .files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("{path}"));
    file.facts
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
fn each_name_a_folder_calls_has_what_its_package_reaches() {
    let taken = take(None);
    assert_eq!(taken.packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&taken.packages),
        vec![
            // A package of a scope.
            "@acme/env.load: env (certain) via process.env",
            "@acme/env.set: env.write (certain) via process.env",
            // Not installed: its name is said, and nothing of it.
            "absent.call: not found",
            // ESM: `export { default } from`, `export { a as b }
            // from`, `export *`, by the `import` condition.
            "esmy.default: fs.read (certain) via fs.readFileSync",
            "esmy.load: fs.read (certain) via fs.readFileSync",
            "esmy.now: clock (certain) via Date.now",
            // Subpaths it exports, and one by a pattern.
            "esmy/clock.now: clock (certain) via Date.now",
            "esmy/feature/shout.shout: stream (certain) via console.log",
            // Native code a loader loads, beside JavaScript of its own.
            "fasthash.hash: native (certain) via fasthash.#native.hash",
            "fasthash.version: nothing",
            // CommonJS: the package called (`default`), a class, and
            // a function put on the default.
            "fetchy.Client: net.http (certain) via https.request",
            "fetchy.default: net.http (certain) via https.request",
            "fetchy.get: net.http (certain) via https.request",
            // A method of what it is handed, by its name alone.
            "fetchy.later: proc (by name) via child_process.spawn",
            "fetchy.quote: nothing",
            // The one at the top: version 1, which writes nothing.
            "logger.log: nothing",
            // Cut: its bundle is minified, so what all of it reaches.
            "minibundle.go: net.http (by name) via minibundle",
            "minibundle.ping: net.http (certain) via https.get",
            // Its entry is compiled.
            "nativeonly.run: native (certain) via nativeonly.run",
            // Pure helpers stay clean, a class with a `get` and a
            // `send` of its own among them.
            "tidy.Store: nothing",
            "tidy.pad: nothing",
            "tidy.trim: nothing",
            // Found where the folder's rules say.
            "vendored.spawn: proc (certain) via child_process.spawn",
            // Through a package it imports, and the version of
            // `logger` nearest it (2, which writes).
            "wrapfetch.label: nothing",
            "wrapfetch.note: stream (certain) via process.stdout.write",
            "wrapfetch.pull: net.http (certain) via https.request",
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
                "{} {} {}{}{} [{}]",
                package.name,
                package.version.as_deref().unwrap_or("-"),
                package.how,
                if package.direct { "" } else { " indirect" },
                if package.native { " native" } else { "" },
                package.reaches.join(" ")
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            "@acme/env 0.3.0 read [env env.write]",
            "absent - unknown []",
            // What the `browser` and `require` conditions give is not
            // read: no `net.http`, no `proc`.
            "esmy 1.0.0 read [clock fs.read fs.write stream]",
            "fasthash 1.4.0 read native [native]",
            "fetchy 2.1.0 read [net.http proc]",
            "logger 1.0.0 read []",
            "minibundle 5.0.0 read [net.http]",
            "nativeonly 0.1.0 read native [native]",
            "tidy 3.0.0 read []",
            "vendored 1.0.0 read [proc]",
            "wrapfetch 0.5.0 read [net.http proc stream]",
            "wrapfetch/node_modules/logger 2.0.0 read indirect [stream]",
        ]
    );
    assert_eq!(taken.packages.unknown, vec!["absent"]);
    // Node's own modules and the folder's own files are no packages.
    for name in ["fs", "node:fs", "util", "./util"] {
        assert!(taken.packages.package(name).is_none(), "{name}");
    }
    let wrapfetch = taken.packages.package("wrapfetch").unwrap();
    assert_eq!(
        wrapfetch.imports,
        vec!["fetchy", "wrapfetch/node_modules/logger"]
    );
    let minibundle = taken.packages.package("minibundle").unwrap();
    assert!(
        minibundle.cut.as_deref().unwrap().contains("minified"),
        "{:?}",
        minibundle.cut
    );
    assert!(taken.packages.truncated);
    // What is read of a package is its code: a `.d.ts` is none, and
    // what `exports` does not lead to is not read.
    let esmy = taken.packages.package("esmy").unwrap();
    assert_eq!(esmy.files, 4);
    let fetchy = taken.packages.package("fetchy").unwrap();
    assert_eq!(fetchy.files, 4);
}

#[test]
fn a_chain_is_kept_from_the_name_to_the_door() {
    let taken = take(None);
    let (_, name) = taken.packages.name("wrapfetch.pull").expect("used");
    assert_eq!(
        name.effects[0].chain,
        vec![
            "wrapfetch/index.js:5  pull calls fetchy.get",
            "fetchy/lib/index.js:13  get calls client.get",
            "fetchy/lib/client.js:18  Client.get calls this.request",
            "fetchy/lib/client.js:10  Client.request calls this.send",
            "fetchy/lib/client.js:14  Client.send calls this.transport.open",
            "fetchy/lib/transport.js:10  Transport.open reaches https.request: net.http",
        ]
    );
    let (_, later) = taken.packages.name("fetchy.later").expect("used");
    assert_eq!(
        later.effects[0].chain,
        vec![
            "fetchy/lib/index.js:18  later calls task.dispatch (by name, not sure)",
            "fetchy/lib/transport.js:16  Queue.dispatch reaches child_process.spawn: proc",
        ]
    );
}

#[test]
fn a_call_of_a_package_is_an_effect_site_with_where_it_comes_from() {
    let taken = take(None);
    assert_eq!(
        sites(&taken, "src/main.js"),
        vec![
            "16: net.http fetchy.default read",
            "17: net.http fetchy.Client read",
            "18: net.http fetchy.get read",
            "22: env.write @acme/env.set read",
            "22: env @acme/env.load read",
            // The runtime's own, by the pack's table as before.
            "23: fs.read fs.readFileSync table",
            "27: net.http wrapfetch.pull read",
            "27: stream wrapfetch.note read",
            "36: native fasthash.hash read",
            "36: native nativeonly.run read",
            "40: net.http minibundle.go read by-name",
            "40: net.http minibundle.ping read",
            "44: proc vendored.spawn read",
            "44: proc fetchy.later read by-name",
        ]
    );
}

#[test]
fn typescript_imports_each_way_come_to_the_same_package() {
    let taken = take(None);
    // `import x from`, `import * as`, `import { a }`, `require`.
    assert_eq!(
        sites(&taken, "src/api.ts"),
        vec![
            "10: net.http fetchy.default read",
            "10: net.http fetchy.get read",
            "10: net.http fetchy.get read",
            "10: net.http fetchy.get read",
            "14: fs.read esmy.default read",
            "14: fs.read esmy.load read",
            "14: clock esmy.now read",
            "14: clock esmy/clock.now read",
            "14: stream esmy/feature/shout.shout read",
        ]
    );
    let (fetchy, get) = taken.packages.name("fetchy.get").unwrap();
    assert_eq!(fetchy.name, "fetchy");
    // Three in the TypeScript file, one in the JavaScript one.
    assert_eq!(get.calls, 4);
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
    assert_eq!(take(None).packages.lock(None).written(), written);
    assert!(written.is_ascii() && !written.contains(fixture().to_str().unwrap()));
    // Packages found only because one imports them are not the
    // folder's to lock.
    assert!(!written.contains("wrapfetch/node_modules"));
    if std::env::var_os("DRIFT_WRITE_EXPECTED").is_some() {
        std::fs::write(fixture().join("expected.lock"), &written).unwrap();
    }
    let expected = std::fs::read_to_string(fixture().join("expected.lock")).unwrap();
    assert_eq!(written, expected);
}

#[test]
fn what_the_lock_says_stands_over_what_is_installed() {
    let text = r#"
version = 1

[[package]]
language = "javascript"
name = "fetchy"
version = "2.1.0"
how = "read"
reaches = ["db"]

[[package.name_used]]
name = "fetchy.default"
effects = [{ effect = "db", certain = true, via = "sqlite.open" }]

[[package.name_used]]
name = "fetchy.quote"
effects = []

[[package]]
language = "javascript"
name = "esmy"
how = "declared"
effects = ["net.raw"]
"#;
    let (lock, problems) = Lock::parse(text);
    assert_eq!(problems, Vec::<String>::new());
    let taken = take(Some(&lock));
    let lines = sites(&taken, "src/main.js");
    assert!(
        lines.contains(&"16: db fetchy.default lock".to_string()),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|line| line.starts_with("16: net.http")));
    // Names the lock lacks are read, and said.
    assert_eq!(
        taken.packages.unrecorded_names,
        vec!["fetchy.Client", "fetchy.get", "fetchy.later"]
    );
    assert!(lines.contains(&"18: net.http fetchy.get read".to_string()));
    // A declared package: every name of it, as declared.
    let api = sites(&taken, "src/api.ts");
    assert!(
        api.contains(&"14: net.raw esmy.load declared".to_string()),
        "{api:?}"
    );
    assert!(
        api.contains(&"14: net.raw esmy/clock.now declared".to_string()),
        "{api:?}"
    );
    assert_eq!(taken.packages.package("esmy").unwrap().how, "declared");
    // Packages it does not name are read, and said.
    assert_eq!(
        taken.packages.unrecorded,
        vec![
            "@acme/env",
            "fasthash",
            "logger",
            "minibundle",
            "nativeonly",
            "tidy",
            "vendored",
            "wrapfetch"
        ]
    );
    assert_eq!(taken.packages.unknown, vec!["absent"]);
}

#[test]
fn a_lock_that_is_not_what_is_installed_is_stale_and_still_used() {
    let lock = take(None).packages.lock(None);
    let mut older = lock.clone();
    for package in &mut older.packages {
        if package.name == "fetchy" {
            package.version = Some("1.0.0".to_string());
        }
        if package.name == "tidy" {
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
            ("fetchy", "the lock has fetchy 1.0.0 and 2.1.0 is installed"),
            (
                "tidy",
                "the lock has other files of tidy than are installed, of the same version"
            ),
        ]
    );
    assert!(taken.packages.unrecorded.is_empty());
    let read = sites(&take(None), "src/main.js");
    let locked: Vec<String> = sites(&taken, "src/main.js")
        .iter()
        .map(|line| line.replace(" lock", " read"))
        .collect();
    assert_eq!(locked, read);
}

#[test]
fn with_a_lock_and_nothing_installed_the_answer_is_the_same() {
    let lock = take(None).packages.lock(None);
    let elsewhere = std::env::temp_dir().join(format!("drift-packages-js-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&elsewhere);
    std::fs::create_dir_all(elsewhere.join("src")).unwrap();
    for file in ["src/main.js", "src/util.js", "src/api.ts"] {
        std::fs::copy(fixture().join("app").join(file), elsewhere.join(file)).unwrap();
    }
    let bounds = PackageBounds::default();
    let bare = take_with(&elsewhere, None, false, None, bounds);
    assert_eq!(
        bare.packages.unknown.len(),
        11,
        "{:?}",
        bare.packages.unknown
    );
    assert_eq!(
        sites(&bare, "src/main.js"),
        vec!["23: fs.read fs.readFileSync table"]
    );
    let locked = take_with(&elsewhere, Some(&lock), false, None, bounds);
    for path in ["src/main.js", "src/api.ts"] {
        let here: Vec<String> = sites(&take(None), path)
            .iter()
            .map(|line| line.replace(" read", " lock"))
            .collect();
        assert_eq!(sites(&locked, path), here);
    }
    assert_eq!(locked.packages.unknown, vec!["absent"]);
    assert!(locked.packages.stale.is_empty() && locked.packages.unrecorded.is_empty());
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
fn a_package_read_once_is_not_read_through_again() {
    let store: Arc<dyn Lasting> = Arc::new(Store::default());
    let app = fixture().join("app");
    let bounds = PackageBounds::default();
    let first = take_with(&app, None, false, Some(store.clone()), bounds);
    assert!(first.packages.parsed > 0);
    let second = take_with(&app, None, false, Some(store.clone()), bounds);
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
    assert_eq!(sites(&second, "src/main.js"), sites(&first, "src/main.js"));
    // A second folder with the same packages elsewhere, listed by its
    // rules, reads nothing.
    let other =
        std::env::temp_dir().join(format!("drift-packages-js-other-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&other);
    copy(&app.join("node_modules"), &other.join("deps/node_modules"));
    std::fs::create_dir_all(other.join("app/.drift")).unwrap();
    std::fs::write(
        other.join("app/.drift/flow.toml"),
        "[dependencies]\njavascript = [\"../deps\"]\n",
    )
    .unwrap();
    std::fs::write(
        other.join("app/job.js"),
        "const fetchy = require('fetchy');\n\nfunction run(url) {\n  return fetchy.get(url);\n}\n",
    )
    .unwrap();
    let third = take_with(&other.join("app"), None, false, Some(store), bounds);
    assert_eq!(third.packages.parsed, 0);
    assert_eq!(
        told(&third.packages),
        vec!["fetchy.get: net.http (certain) via https.request"]
    );
    let _ = std::fs::remove_dir_all(&other);
}

#[test]
fn a_package_past_the_bounds_is_cut_and_says_so() {
    let taken = take_with(
        &fixture().join("app"),
        None,
        false,
        None,
        PackageBounds {
            files: 1,
            ..PackageBounds::default()
        },
    );
    let fetchy = taken.packages.package("fetchy").unwrap();
    assert_eq!(
        fetchy.cut.as_deref(),
        Some("3 of its files were not read: a package is read up to 1 files and 67108864 bytes")
    );
    assert_eq!(fetchy.files, 1);
    // Its entry is read and what it leads to is not: what is in the
    // files left out is not found.
    let told = told(&taken.packages);
    assert!(
        told.contains(&"fetchy.quote: not found".to_string()),
        "{told:?}"
    );
    assert!(
        told.contains(&"fetchy.default: nothing".to_string()),
        "{told:?}"
    );
}
