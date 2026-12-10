//! Rust's crates are read where they are, as Python's packages are
//! (docs/flow.md, "Dependencies"). The crates are in
//! `tests/apps/packages_rust/cargo`, laid out as a `$CARGO_HOME`'s
//! registry, and `tests/apps/packages_rust/local`, which a path
//! dependency points at; the folder that uses them is
//! `tests/apps/packages_rust/app`. Nothing is built, fetched or run.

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
    root().join("engine/crates/drift-flow/tests/apps/packages_rust")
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
        .filter(|(path, _)| path.ends_with(".rs") && !path.starts_with("vendor/"))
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
                    if effect.inside {
                        "used inside"
                    } else if effect.certain {
                        "certain"
                    } else {
                        "by name"
                    },
                    effect.via
                ));
            }
        }
    }
    lines
}

#[test]
fn each_name_a_rust_program_calls_has_what_its_crate_reaches() {
    let taken = take(None);
    assert_eq!(taken.packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&taken.packages),
        vec![
            // In the lock, and in no registry.
            "absent.call: not found",
            // The version the app's lock says it uses, of the two.
            "dual.stamp: clock (certain) via std::time::SystemTime::now",
            // A constructor: the client it gives back, all of it. What
            // its own body does is certain; what only a method of the
            // type does is not.
            "fakehttp.Client.new: env (certain) via std::env::var",
            "fakehttp.Client.new: net.raw (by name) via std::net::TcpStream::connect",
            // A module that hands on to the crate's own function.
            "fakehttp.blocking.get: env (certain) via std::env::var",
            "fakehttp.blocking.get: net.raw (certain) via std::net::TcpStream::connect",
            // A function that uses a client of its own.
            "fakehttp.get: env (certain) via std::env::var",
            "fakehttp.get: net.raw (certain) via std::net::TcpStream::connect",
            // Built for Linux, and not for Windows.
            "fakehttp.helpers.home: nothing",
            "fakehttp.helpers.quote: nothing",
            // Through a module whose file `#[cfg_attr(unix, path =
            // ..)]` names; the Windows one is not read.
            "fakehttp.hostname: fs.read (certain) via std::fs::read_to_string",
            // Through a trait object: by the method's name.
            "fakehttp.notify: net.raw (by name) via std::net::TcpStream::connect",
            // Declared in `extern \"C\"`.
            "ffi.abs: native (certain) via ffi::sys::c_abs",
            // Through a macro of its own that calls `libc::$fn`.
            "ffi.open_it: fs.write (by name) via libc::open (in syscall!)",
            "ffi.slow: nothing",
            // From git: not looked for.
            "gitdep.call: not found",
            // Where a path dependency points.
            "local.read: fs.read (certain) via std::fs::read_to_string",
            // `links`: compiled.
            "native_thing.fast: native (certain) via native_thing.fast",
            // The package `upper-case`, written `renamed`.
            // `let _ = std::env::var("LANG")`: read and dropped, and
            // no configuration of the name's (docs/flow.md, "Handed
            // out").
            "renamed.upper: env (used inside) via std::env::var",
            // Through a crate that uses another.
            // The proxy `Client::new` reads is used inside `fetch`,
            // which hands back a status.
            "wrap.fetch: env (used inside) via std::env::var",
            "wrap.fetch: net.raw (by name) via std::net::TcpStream::connect",
            "wrap.label: nothing",
        ]
    );
}

#[test]
fn a_crate_is_found_with_its_version_and_what_it_reaches() {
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
            "rust absent - unknown []",
            "rust dual 1.0.0 read [clock]",
            "rust fakehttp 1.2.0 read [env fs.read net.raw]",
            "rust ffi 0.1.0 read native [native]",
            "rust gitdep - unknown []",
            "rust local - read [fs.read]",
            "rust native_thing 0.3.0 read native [native]",
            "rust renamed 1.0.0 read [env]",
            // One version of a crate is read: the folder's, so wrap's
            // `dual` is the app's 1.0.0 and not the 1.1.0 it locks.
            "rust wrap 0.5.0 read [clock env fs.read net.raw]",
        ]
    );
    // The folder's own crates are no package (`helper`, a path
    // dependency inside it), nor is std, nor a type (`String::new`).
    assert_eq!(taken.packages.unknown, vec!["absent", "gitdep"]);
    assert!(taken.packages.package("helper").is_none());
    assert!(taken.packages.package("app").is_none());
    assert!(taken.packages.package("std").is_none());
    let wrap = taken.packages.package("wrap").expect("wrap");
    assert_eq!(wrap.imports, vec!["dual", "fakehttp"]);
    // Neither its tests, its binaries, nor what is built for another
    // system is read: lib.rs, client.rs, blocking.rs, helpers/mod.rs,
    // sys/posix.rs.
    let fakehttp = taken.packages.package("fakehttp").unwrap();
    assert_eq!(fakehttp.files, 5);
    assert_eq!(taken.packages.package("native_thing").unwrap().files, 0);
}

/// The effect sites of the app's `src/main.rs`, a line each.
fn sites(taken: &Taken) -> Vec<String> {
    let main = taken
        .files
        .iter()
        .find(|file| file.path == "src/main.rs")
        .expect("src/main.rs");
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
                if site.inside {
                    " inside"
                } else if site.certain {
                    ""
                } else {
                    " by-name"
                },
            )
        })
        .collect()
}

#[test]
fn a_call_of_a_crate_is_a_site_where_it_is_written() {
    let taken = take(None);
    assert_eq!(
        sites(&taken),
        vec![
            "7: env fakehttp.Client.new read",
            "7: net.raw fakehttp.Client.new read by-name",
            "9: env fakehttp.get read",
            "9: net.raw fakehttp.get read",
            "10: env fakehttp.blocking.get read",
            "10: net.raw fakehttp.blocking.get read",
            "11: net.raw fakehttp.notify read by-name",
            "14: fs.read fakehttp.hostname read",
            "15: env wrap.fetch read inside",
            "15: net.raw wrap.fetch read by-name",
            "17: native native_thing.fast read",
            "18: native ffi.abs read",
            "20: fs.write ffi.open_it read by-name",
            "21: clock dual.stamp read",
            "22: env renamed.upper read inside",
            "25: fs.read local.read read",
            "28: stream .println! table",
        ]
    );
    // The chain from a constructor says why.
    let (_, new) = taken.packages.name("fakehttp.Client.new").expect("used");
    let raw = new
        .effects
        .iter()
        .find(|effect| effect.effect == "net.raw")
        .unwrap();
    assert_eq!(
        raw.chain,
        vec![
            "fakehttp-1.2.0/src/client.rs:19  Client::new calls Client::connect (of the Client \
             it gives back) (not sure)",
            "fakehttp-1.2.0/src/client.rs:36  Client::connect reaches \
             std::net::TcpStream::connect: net.raw",
        ]
    );
    // And from a crate that uses another.
    let (_, fetch) = taken.packages.name("wrap.fetch").expect("used");
    assert_eq!(
        fetch.effects[0].chain,
        vec![
            "wrap-0.5.0/src/lib.rs:4  fetch calls Client::new",
            "fakehttp-1.2.0/src/client.rs:21  Client::new reaches std::env::var: env",
        ]
    );
}

#[test]
fn a_rust_lock_is_written_the_same_and_stands_over_what_is_installed() {
    let taken = take(None);
    let lock = taken.packages.lock(None);
    let written = lock.written();
    let (read, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(read, lock);
    assert_eq!(take(None).packages.lock(None).written(), written);
    assert!(written.contains("language = \"rust\"\nname = \"fakehttp\"\nversion = \"1.2.0\""));
    assert!(written.contains("name = \"fakehttp.helpers.quote\"\neffects = []"));
    assert!(!written.contains(fixture().to_str().unwrap()));
    // A lock that says otherwise is the answer, live.
    let mut other = lock.clone();
    for package in &mut other.packages {
        if package.name == "dual" {
            for name in &mut package.names {
                for effect in &mut name.effects {
                    effect.effect = "random".to_string();
                }
            }
        }
    }
    let locked = take(Some(&other));
    assert!(sites(&locked).contains(&"21: random dual.stamp lock".to_string()));
    assert!(locked.packages.unrecorded.is_empty() && locked.packages.stale.is_empty());
    // Another version in the lock is stale, and still used.
    let mut older = lock.clone();
    for package in &mut older.packages {
        if package.name == "dual" {
            package.version = Some("0.9.0".to_string());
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
        vec!["the lock has dual 0.9.0 and 1.0.0 is installed"]
    );
    // A crate the lock does not name is unrecorded.
    let mut fewer = lock.clone();
    fewer.packages.retain(|package| package.name != "wrap");
    let unrecorded = take(Some(&fewer));
    assert_eq!(unrecorded.packages.unrecorded, vec!["wrap"]);
}

#[test]
fn with_a_rust_lock_and_no_registry_the_answer_is_the_same() {
    let lock = take(None).packages.lock(None);
    let elsewhere =
        std::env::temp_dir().join(format!("drift-packages-rust-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&elsewhere);
    std::fs::create_dir_all(elsewhere.join("helper/src")).unwrap();
    std::fs::create_dir_all(elsewhere.join("src")).unwrap();
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "src/main.rs",
        "src/text.rs",
        "helper/Cargo.toml",
        "helper/src/lib.rs",
    ] {
        std::fs::copy(fixture().join("app").join(file), elsewhere.join(file)).unwrap();
    }
    let bare = take_with(&elsewhere, None, false, None, &Environment::default());
    assert_eq!(
        bare.packages.unknown,
        vec![
            "absent",
            "dual",
            "fakehttp",
            "ffi",
            "gitdep",
            "local",
            "native_thing",
            "renamed",
            "wrap"
        ]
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
    // The registry is told, never looked for: `$CARGO_HOME`, else
    // `~/.cargo`.
    let cargo_home = Environment {
        cargo_home: Some(fixture().join("cargo")),
        ..Environment::default()
    };
    let found = take_with(&elsewhere, None, false, None, &cargo_home);
    // What the path dependency points at is not beside this copy.
    assert_eq!(found.packages.unknown, vec!["absent", "gitdep", "local"]);
    let home = std::env::temp_dir().join(format!("drift-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    copy(&fixture().join("cargo"), &home.join(".cargo"));
    let by_home = take_with(
        &elsewhere,
        None,
        false,
        None,
        &Environment {
            home: Some(home.clone()),
            ..Environment::default()
        },
    );
    assert_eq!(told(&by_home.packages), told(&found.packages));
    // And vendor/ in the folder, first.
    let registry = fixture().join("cargo/registry/src/index.example-1");
    copy(
        &registry.join("fakehttp-1.2.0"),
        &elsewhere.join("vendor/fakehttp"),
    );
    let vendored = take_with(&elsewhere, None, false, None, &Environment::default());
    let fakehttp = vendored.packages.package("fakehttp").unwrap();
    assert_eq!(fakehttp.version.as_deref(), Some("1.2.0"));
    assert!(told(&vendored.packages).contains(
        &"fakehttp.Client.new: net.raw (by name) via std::net::TcpStream::connect".to_string()
    ));
    let _ = std::fs::remove_dir_all(&elsewhere);
    let _ = std::fs::remove_dir_all(&home);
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
fn a_crate_read_once_is_not_read_through_again() {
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
fn a_declared_crate_stands() {
    let text = r#"
version = 1

[[package]]
language = "rust"
name = "absent"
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
    assert!(sites(&taken).contains(&"23: db absent.call declared".to_string()));
    assert_eq!(taken.packages.unknown, vec!["gitdep"]);
}

/// Real crates, read where cargo put them, to be read by eye: with
/// `DRIFT_RUST_FOLDER` naming a folder with a `Cargo.toml` and a
/// `Cargo.lock` whose crates are in the registry (`CARGO_HOME`, or
/// `~/.cargo`), `cargo test -p drift-flow --test packages_rust --
/// --ignored --nocapture` reads them cold and then from what that
/// kept, and prints what each name the folder calls reaches.
#[test]
#[ignore = "reads crates that are installed: say where with DRIFT_RUST_FOLDER"]
fn real_crates_by_eye() {
    let Some(folder) = std::env::var_os("DRIFT_RUST_FOLDER") else {
        eprintln!("DRIFT_RUST_FOLDER is not set: nothing is read");
        return;
    };
    let folder = PathBuf::from(folder);
    let path = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let environment = Environment {
        cargo_home: path("CARGO_HOME"),
        home: path("HOME"),
        ..Environment::default()
    };
    let kept = Arc::new(Store::default());
    let store: Arc<dyn Lasting> = kept.clone();
    let started = std::time::Instant::now();
    let cold = take_with(&folder, None, false, Some(store.clone()), &environment);
    let bytes: usize = kept.kept.lock().unwrap().values().map(Vec::len).sum();
    println!(
        "kept {} entries, {bytes} bytes",
        kept.kept.lock().unwrap().len()
    );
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
        "cold {cold_took:.2}s ({} files read through, {files} files of {} crates), warm \
         {warm_took:.2}s ({} read through); truncated {}",
        cold.packages.parsed,
        cold.packages.packages.len(),
        warm.packages.parsed,
        cold.packages.truncated
    );
    println!("unknown: {:?}", cold.packages.unknown);
    println!("problems: {:?}", cold.packages.problems);
    println!("\ncrate | version | direct | files | ms | dropped | reaches | imports");
    for package in &cold.packages.packages {
        println!(
            "{} | {} | {} | {} | {} | {} | {} | {}{}",
            package.name,
            package.version.as_deref().unwrap_or("-"),
            package.direct,
            package.files,
            package.millis,
            package.dropped,
            package.reaches.join(" "),
            package.imports.join(" "),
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
