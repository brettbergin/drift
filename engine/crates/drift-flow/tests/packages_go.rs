//! Go's modules are read where they are, as Python's packages are
//! (docs/flow.md, "Dependencies"). The modules are
//! `tests/apps/packages_go/gomod`, laid out as Go's module cache, and
//! `tests/apps/packages_go/local`, which a `replace` points at; the
//! folder that uses them is `tests/apps/packages_go/app`. Nothing is
//! built, fetched or run.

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
    root().join("engine/crates/drift-flow/tests/apps/packages_go")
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

fn folder_files(folder: &Path) -> Vec<File> {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    under(folder)
        .iter()
        .filter(|(path, _)| path.ends_with(".go") && !path.starts_with("vendor/"))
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

#[test]
fn each_name_a_go_program_calls_has_what_its_module_reaches() {
    let taken = take(None);
    assert_eq!(taken.packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&taken.packages),
        vec![
            // A capital, written `!u` in the cache.
            "fake.example/Upper.Now: clock (certain) via time.Now",
            // Required, and in no cache.
            "fake.example/absent.Call: not found",
            // The version go.mod requires, of the two in the cache.
            "fake.example/dual.Stamp: random (certain) via math/rand.Int",
            // A function that uses a client of its own.
            "fake.example/fakehttp.Get: env (certain) via os.Getenv",
            "fake.example/fakehttp.Get: net.http (certain) via net/http.Client.Do",
            // A constructor: the client it gives back, all of it. What
            // its own body does is certain; what only a method of the
            // type does is not: which are called on the value is not
            // followed.
            "fake.example/fakehttp.New: env (certain) via os.Getenv",
            "fake.example/fakehttp.New: net.http (by name) via net/http.Client.Do",
            // By an interface's method: by name.
            "fake.example/fakehttp.Notify: net.smtp (by name) via net/smtp.SendMail",
            // Built for Linux, and not for Windows or a browser.
            "fake.example/fakehttp/helpers.Home: nothing",
            "fake.example/fakehttp/helpers.Quote: nothing",
            // Where a replace points.
            "fake.example/local.Read: fs.read (certain) via os.ReadFile",
            "fake.example/native.Fast: native (certain) via C.abs",
            "fake.example/native.Slow: nothing",
            // Through a module that requires another.
            "fake.example/wrap.Fetch: env (certain) via os.Getenv",
            "fake.example/wrap.Fetch: net.http (certain) via net/http.Client.Do",
            "fake.example/wrap.Label: nothing",
        ]
    );
}

#[test]
fn a_module_is_found_with_its_version_and_what_it_reaches() {
    let taken = take(None);
    let said: Vec<String> = taken
        .packages
        .packages
        .iter()
        .map(|package| {
            format!(
                "{} {} {} {}{} [{}]",
                package.language,
                package.name,
                package.version.as_deref().unwrap_or("-"),
                package.how,
                if package.native { " native" } else { "" },
                package.reaches.join(" ")
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            "go fake.example/Upper v1.0.0 read [clock]",
            "go fake.example/absent - unknown []",
            "go fake.example/dual v1.1.0 read [random]",
            "go fake.example/fakehttp v1.2.0 read [env net.http net.smtp]",
            "go fake.example/local - read [fs.read]",
            "go fake.example/native v0.3.0 read native [native]",
            "go fake.example/wrap v0.5.0 read [env net.http net.smtp]",
        ]
    );
    // The folder's own module is no package, nor is the standard
    // library.
    assert_eq!(taken.packages.unknown, vec!["fake.example/absent"]);
    assert!(taken.packages.package("example.com/app").is_none());
    assert!(taken.packages.package("os").is_none());
    let wrap = taken.packages.package("fake.example/wrap").expect("wrap");
    assert_eq!(wrap.imports, vec!["fake.example/fakehttp"]);
    // Neither its tests nor what is built for another system is read.
    let fakehttp = taken.packages.package("fake.example/fakehttp").unwrap();
    assert_eq!(fakehttp.files, 5);
}

/// The effect sites of the app's `main.go`, a line each.
fn sites(taken: &Taken) -> Vec<String> {
    let main = taken
        .files
        .iter()
        .find(|file| file.path == "main.go")
        .expect("main.go");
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
fn a_call_of_a_module_is_a_site_where_it_is_written() {
    let taken = take(None);
    assert_eq!(
        sites(&taken),
        vec![
            "19: env fake.example/fakehttp.New read",
            "19: net.http fake.example/fakehttp.New read by-name",
            "21: env fake.example/fakehttp.Get read",
            "21: net.http fake.example/fakehttp.Get read",
            "22: net.smtp fake.example/fakehttp.Notify read by-name",
            "25: env fake.example/wrap.Fetch read",
            "25: net.http fake.example/wrap.Fetch read",
            "27: native fake.example/native.Fast read",
            "29: random fake.example/dual.Stamp read",
            "30: fs.read fake.example/local.Read read",
            "31: clock fake.example/Upper.Now read",
            "33: stream fmt.Println table",
            "33: env os.Getenv table",
        ]
    );
    // The chain from a constructor says why.
    let (_, new) = taken
        .packages
        .name("fake.example/fakehttp.New")
        .expect("used");
    let http = new
        .effects
        .iter()
        .find(|effect| effect.effect == "net.http")
        .unwrap();
    assert_eq!(
        http.chain,
        vec![
            "fake.example/fakehttp@v1.2.0/client.go:15  New calls Client.send (of the Client it \
             gives back) (not sure)",
            "fake.example/fakehttp@v1.2.0/client.go:26  Client.send reaches net/http.Client.Do: \
             net.http",
        ]
    );
}

#[test]
fn a_go_lock_is_written_the_same_and_stands_over_what_is_installed() {
    let taken = take(None);
    let lock = taken.packages.lock(None);
    let written = lock.written();
    let (read, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(read, lock);
    assert_eq!(take(None).packages.lock(None).written(), written);
    assert!(
        written
            .contains("language = \"go\"\nname = \"fake.example/fakehttp\"\nversion = \"v1.2.0\"")
    );
    assert!(written.contains("name = \"fake.example/fakehttp/helpers.Quote\"\neffects = []"));
    assert!(!written.contains(fixture().to_str().unwrap()));
    // A lock that says otherwise is the answer, live.
    let mut other = lock.clone();
    for package in &mut other.packages {
        if package.name == "fake.example/dual" {
            for name in &mut package.names {
                for effect in &mut name.effects {
                    effect.effect = "clock".to_string();
                }
            }
        }
    }
    let locked = take(Some(&other));
    assert!(sites(&locked).contains(&"29: clock fake.example/dual.Stamp lock".to_string()));
    assert!(locked.packages.unrecorded.is_empty() && locked.packages.stale.is_empty());
    // An older version in the lock is stale, and still used.
    let mut older = lock.clone();
    for package in &mut older.packages {
        if package.name == "fake.example/dual" {
            package.version = Some("v1.0.0".to_string());
        }
    }
    let stale = take(Some(&older));
    assert_eq!(
        stale
            .packages
            .stale
            .iter()
            .map(|stale| stale.why.as_str())
            .collect::<Vec<_>>(),
        vec!["the lock has fake.example/dual v1.0.0 and v1.1.0 is installed"]
    );
    // A module the lock does not name is unrecorded.
    let mut fewer = lock.clone();
    fewer
        .packages
        .retain(|package| package.name != "fake.example/wrap");
    let unrecorded = take(Some(&fewer));
    assert_eq!(unrecorded.packages.unrecorded, vec!["fake.example/wrap"]);
}

#[test]
fn with_a_go_lock_and_no_module_cache_the_answer_is_the_same() {
    let lock = take(None).packages.lock(None);
    let elsewhere = std::env::temp_dir().join(format!("drift-packages-go-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&elsewhere);
    std::fs::create_dir_all(elsewhere.join("internal/text")).unwrap();
    for file in ["main.go", "go.mod", "internal/text/text.go"] {
        std::fs::copy(fixture().join("app").join(file), elsewhere.join(file)).unwrap();
    }
    let bare = take_with(&elsewhere, None, false, None, &Environment::default());
    assert_eq!(
        bare.packages.unknown.len(),
        7,
        "{:?}",
        bare.packages.unknown
    );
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
    // The module cache is told, never looked for.
    let cache = Environment {
        go_mod_cache: Some(fixture().join("gomod")),
        ..Environment::default()
    };
    let found = take_with(&elsewhere, None, false, None, &cache);
    // What the replace points at is not beside this copy.
    assert_eq!(
        found.packages.unknown,
        vec!["fake.example/absent", "fake.example/local"]
    );
    let gopath = std::env::temp_dir().join(format!("drift-gopath-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&gopath);
    copy(&fixture().join("gomod"), &gopath.join("pkg/mod"));
    let by_gopath = take_with(
        &elsewhere,
        None,
        false,
        None,
        &Environment {
            go_path: Some(gopath.clone()),
            ..Environment::default()
        },
    );
    assert_eq!(told_lines(&by_gopath), told_lines(&found));
    // And vendor/ in the folder, first.
    copy(
        &fixture().join("gomod/fake.example/fakehttp@v1.2.0"),
        &elsewhere.join("vendor/fake.example/fakehttp"),
    );
    std::fs::write(
        elsewhere.join("vendor/modules.txt"),
        "# fake.example/fakehttp v1.2.0\n## explicit\nfake.example/fakehttp\n",
    )
    .unwrap();
    let vendored = take_with(&elsewhere, None, false, None, &Environment::default());
    let fakehttp = vendored.packages.package("fake.example/fakehttp").unwrap();
    assert_eq!(fakehttp.version.as_deref(), Some("v1.2.0"));
    assert!(told(&vendored.packages).contains(
        &"fake.example/fakehttp.New: net.http (by name) via net/http.Client.Do".to_string()
    ));
    let _ = std::fs::remove_dir_all(&elsewhere);
    let _ = std::fs::remove_dir_all(&gopath);
}

fn told_lines(taken: &Taken) -> Vec<String> {
    told(&taken.packages)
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
fn a_go_module_read_once_is_not_read_through_again() {
    let store: Arc<dyn Lasting> = Arc::new(Store::default());
    let app = fixture().join("app");
    let first = take_with(
        &app,
        None,
        false,
        Some(store.clone()),
        &Environment::default(),
    );
    assert!(first.packages.parsed > 0);
    let second = take_with(&app, None, false, Some(store), &Environment::default());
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
}

#[test]
fn a_declared_go_module_stands() {
    let text = r#"
version = 1

[[package]]
language = "go"
name = "fake.example/absent"
how = "declared"
effects = ["db"]
"#;
    let (lock, problems) = Lock::parse(text);
    assert_eq!(problems, Vec::<String>::new());
    let taken = take_with(
        &fixture().join("app"),
        Some(&lock),
        true,
        None,
        &Environment::default(),
    );
    assert!(sites(&taken).contains(&"32: db fake.example/absent.Call declared".to_string()));
    assert!(taken.packages.unknown.is_empty());
}

/// Real modules, read where Go put them, to be read by eye: with
/// `DRIFT_GO_FOLDER` naming a folder with a `go.mod` whose modules are
/// in the module cache (`GOMODCACHE`, `GOPATH`, or `~/go/pkg/mod`),
/// `cargo test -p drift-flow --test packages_go -- --ignored
/// --nocapture` reads them cold and then from what that kept, and
/// prints what each name the folder calls reaches.
#[test]
#[ignore = "reads modules that are installed: say where with DRIFT_GO_FOLDER"]
fn real_go_modules_by_eye() {
    let Some(folder) = std::env::var_os("DRIFT_GO_FOLDER") else {
        eprintln!("DRIFT_GO_FOLDER is not set: nothing is read");
        return;
    };
    let folder = PathBuf::from(folder);
    let path = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let environment = Environment {
        go_mod_cache: path("GOMODCACHE"),
        go_path: path("GOPATH"),
        home: path("HOME"),
        ..Environment::default()
    };
    let store: Arc<dyn Lasting> = Arc::new(Store::default());
    let started = std::time::Instant::now();
    let cold = take_with(&folder, None, false, Some(store.clone()), &environment);
    let cold_took = started.elapsed().as_secs_f64();
    let started = std::time::Instant::now();
    let warm = take_with(&folder, None, false, Some(store), &environment);
    let warm_took = started.elapsed().as_secs_f64();
    let files: usize = cold
        .packages
        .packages
        .iter()
        .map(|package| package.files)
        .sum();
    println!(
        "cold {cold_took:.2}s ({} files read through, {files} files of {} modules), warm \
         {warm_took:.2}s ({} read through); truncated {}",
        cold.packages.parsed,
        cold.packages.packages.len(),
        warm.packages.parsed,
        cold.packages.truncated
    );
    println!("unknown: {:?}", cold.packages.unknown);
    println!("problems: {:?}", cold.packages.problems);
    println!("\nmodule | version | direct | files | ms | dropped | reaches");
    for package in &cold.packages.packages {
        println!(
            "{} | {} | {} | {} | {} | {} | {}{}",
            package.name,
            package.version.as_deref().unwrap_or("-"),
            package.direct,
            package.files,
            package.millis,
            package.dropped,
            package.reaches.join(" "),
            package
                .cut
                .as_deref()
                .map(|cut| format!(" CUT: {cut}"))
                .unwrap_or_default()
        );
    }
    println!();
    for line in told(&cold.packages) {
        println!("{line}");
    }
    if std::env::var_os("DRIFT_PACKAGES_CHAINS").is_some() {
        for package in &cold.packages.packages {
            for name in &package.names {
                for effect in &name.effects {
                    println!("\n{}: {}", name.name, effect.effect);
                    for line in &effect.chain {
                        println!("  {line}");
                    }
                }
            }
        }
    }
}
