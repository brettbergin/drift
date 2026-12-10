//! Ruby's gems, read where they are installed: which gem a constant
//! the folder calls is of, what each name of a gem reaches, and the
//! lock. The gems are `tests/apps/packages_ruby/app/vendor/bundle`,
//! written to look like what bundler leaves, beside the folder's
//! `Gemfile.lock`. Nothing is installed or run.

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
    root().join("engine/crates/drift-flow/tests/apps/packages_ruby")
}

fn app() -> PathBuf {
    fixture().join("app")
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

/// The folder's own files of Ruby, read by the packs' catalogs.
fn folder_files(folder: &Path) -> Vec<File> {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    under(folder)
        .iter()
        .filter(|(path, _)| path.ends_with(".rb") && !path.starts_with("vendor/"))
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
    take_with(&app(), lock, false, None, &Environment::default())
}

/// What each name the folder calls reaches, a line each.
fn told(packages: &Packages) -> Vec<String> {
    let mut lines = Vec::new();
    for package in &packages.packages {
        for name in &package.names {
            if name.effects.is_empty() {
                lines.push(format!(
                    "{} {}: {}",
                    package.name,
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
                    "{} {}: {} ({}) via {}",
                    package.name,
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

/// The effect sites of the app's `app/client.rb`, a line each.
fn sites(taken: &Taken) -> Vec<String> {
    let client = taken
        .files
        .iter()
        .find(|file| file.path == "app/client.rb")
        .expect("client.rb");
    client
        .facts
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
fn each_name_a_folder_calls_has_what_its_gem_reaches() {
    let taken = take(None);
    assert_eq!(taken.packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&taken.packages),
        vec![
            // Two gems open `Shared`, neither in the file of its name:
            // the call is of each, and sure of neither.
            "alpha Shared.run: proc (certain) via system",
            "beta Shared.run: nothing",
            // Handed on with `def_delegators`: by name.
            "forward Forward.fetch: fs.read (by name) via File.read",
            "forward Forward.store: fs.write (by name) via File.write",
            // In the lock, not installed.
            "ghost Ghost.haunt: not found",
            // Installed from git.
            "gitty Gitty.clone_repo: proc (certain) via system",
            // Its C extension's: not read.
            "quickjson QuickJson.dump: native (by name) via QuickJson.dump",
            "quickjson QuickJson.pretty: nothing",
            // Through another gem's constant.
            "relay Relay.label: nothing",
            "relay Relay.ping: net.http (certain) via Net::HTTP.start",
            // Made from another gem's class, and `super` to it.
            "relay Relay::Pinger.fetch: net.http (certain) via Net::HTTP.start",
            // Pure, beside methods named like an HTTP library's.
            "tidy Tidy.squish: nothing",
            "tidy Tidy::Box.new: nothing",
            // One module two gems open: the file of its name decides.
            "toolkit Toolkit.now: clock (certain) via Time.now",
            "toolkit-extras Toolkit::Extras.env_name: env (certain) via ENV",
            // `Client.new(..).get`, `new.get`, a class made, and one
            // made from it. What a class made reaches only through
            // its methods other than `initialize` is not certain:
            // which are called on it is not followed.
            "webby Webby.get: net.http (certain) via Net::HTTP.start",
            "webby Webby::Client.get: net.http (certain) via Net::HTTP.start",
            "webby Webby::Client.new: net.http (by name) via Net::HTTP.start",
            "webby Webby::SecureClient.new: net.http (by name) via Net::HTTP.start",
        ]
    );
}

#[test]
fn a_gem_is_found_with_its_version_and_what_it_reaches_at_all() {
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
            "alpha 1.0.0 read [proc]",
            "beta 1.0.0 read []",
            "forward 0.2.0 read [fs.read fs.write]",
            "ghost 1.0.0 unknown []",
            "gitty 0.9.0 read [proc]",
            "quickjson 1.4.0 read native [native]",
            "relay 0.5.0 read [net.http]",
            "tidy 0.3.0 read []",
            "toolkit 2.0.0 read [clock]",
            "toolkit-extras 1.1.0 read [env]",
            "webby 1.0.0 read [net.http]",
        ]
    );
    assert_eq!(taken.packages.unknown, vec!["ghost"]);
    assert_eq!(
        taken.packages.package("relay").unwrap().imports,
        vec!["webby"]
    );
    // A constant the folder opens itself is its own (`Ledger`, and
    // `Inhouse` of a gem it holds); Ruby's own is no gem's, though
    // the lock names `json`; the lock's gem `ledger` is not read.
    for name in ["ledger", "inhouse", "json"] {
        assert!(taken.packages.package(name).is_none(), "{name}");
    }
    // A gem is found by its constant too.
    assert_eq!(taken.packages.package("Webby").unwrap().name, "webby");
    let (gem, name) = taken.packages.name("Relay.ping").expect("Relay.ping");
    assert_eq!((gem.name.as_str(), name.calls), ("relay", 1));
}

#[test]
fn a_chain_is_kept_from_the_name_to_the_door_across_gems() {
    let taken = take(None);
    let (_, name) = taken.packages.name("Relay.ping").unwrap();
    assert_eq!(
        name.effects[0].chain,
        vec![
            "relay/lib/relay.rb:6  Relay.ping calls Webby::Client.get",
            "webby/lib/webby/client.rb:3  Webby::Client.get calls new.get",
            // A method called with no brackets, handed nothing.
            "webby/lib/webby/client.rb:15  Webby::Client#get calls perform",
            "webby/lib/webby/client.rb:19  Webby::Client#perform calls request",
            "webby/lib/webby/client.rb:30  Webby::Client#request reaches Net::HTTP.start: net.http",
        ]
    );
    let (_, pinger) = taken.packages.name("Relay::Pinger.fetch").unwrap();
    assert_eq!(
        pinger.effects[0].chain[..3],
        [
            "relay/lib/relay.rb:15  Relay::Pinger.fetch calls new.get",
            "relay/lib/relay.rb:18  Relay::Pinger#get calls super",
            "webby/lib/webby/client.rb:15  Webby::Client#get calls perform",
        ]
    );
    // A class made reaches its initialize certainly, and the methods
    // the folder may call on what it made by a guess; the shortest
    // way is kept.
    let (_, made) = taken.packages.name("Webby::Client.new").unwrap();
    assert_eq!(
        made.effects[0].chain[..2],
        [
            "Webby::Client.new calls Webby::Client#request (of the Webby::Client it makes, not sure)",
            "webby/lib/webby/client.rb:30  Webby::Client#request reaches Net::HTTP.start: net.http",
        ]
    );
    let (_, fetch) = taken.packages.name("Forward.fetch").unwrap();
    assert_eq!(
        fetch.effects[0].chain,
        vec![
            "forward/lib/forward.rb:8  Forward.fetch calls session.fetch (by name, not sure)",
            "forward/lib/forward/session.rb:4  Forward::Session#fetch reaches File.read: fs.read",
        ]
    );
}

#[test]
fn a_call_of_a_gem_is_an_effect_site_with_where_it_comes_from() {
    let taken = take(None);
    assert_eq!(
        sites(&taken),
        vec![
            "7: net.http Webby::Client.get read",
            "8: net.http Webby.get read",
            "9: net.http Webby::Client.new read by-name",
            "10: net.http Webby::SecureClient.new read by-name",
            "15: fs.read Forward.fetch read by-name",
            "16: fs.write Forward.store read by-name",
            "20: net.http Relay.ping read",
            "20: net.http Relay::Pinger.fetch read",
            "24: clock Toolkit.now read",
            "24: env Toolkit::Extras.env_name read",
            "28: proc Shared.run read unsure",
            "37: native QuickJson.dump read by-name",
            "45: proc Gitty.clone_repo read",
            // The runtime's own door, by the pack's table.
            "45: net.http Net::HTTP.get table",
        ]
    );
}

#[test]
fn a_lock_of_gems_is_written_the_same_every_time_and_read_back() {
    let taken = take(None);
    let lock = taken.packages.lock(None);
    let written = lock.written();
    let (read, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(read, lock);
    assert!(
        lock.packages
            .iter()
            .all(|package| package.language == "ruby")
    );
    assert_eq!(take(None).packages.lock(None).written(), written);
    assert!(written.is_ascii() && !written.contains(fixture().to_str().unwrap()));
    if std::env::var_os("DRIFT_WRITE_EXPECTED").is_some() {
        std::fs::write(fixture().join("expected.lock"), &written).unwrap();
    }
    let expected = std::fs::read_to_string(fixture().join("expected.lock")).unwrap();
    assert_eq!(written, expected);
    // A name of a gem is its constant's, and nothing else is.
    let (_, problems) = Lock::parse(
        "version = 1\n\n[[package]]\nlanguage = \"ruby\"\nname = \"webby\"\n\n\
         [[package.name_used]]\nname = \"webby.get\"\n",
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
}

#[test]
fn what_the_lock_says_stands_over_what_is_installed() {
    let text = r#"
version = 1

[[package]]
language = "ruby"
name = "webby"
version = "1.0.0"
how = "read"
reaches = ["db"]

[[package.name_used]]
name = "Webby.get"
effects = [{ effect = "db", certain = true, via = "PG.connect" }]

[[package]]
language = "ruby"
name = "ghost"
how = "declared"
effects = ["net.raw"]
"#;
    let (lock, problems) = Lock::parse(text);
    assert_eq!(problems, Vec::<String>::new());
    let taken = take(Some(&lock));
    let lines = sites(&taken);
    assert!(
        lines.contains(&"8: db Webby.get lock".to_string()),
        "{lines:?}"
    );
    assert!(!lines.contains(&"8: net.http Webby.get read".to_string()));
    // Names the lock's gem lacks are read, and said.
    assert_eq!(
        taken.packages.unrecorded_names,
        vec![
            "Webby::Client.get",
            "Webby::Client.new",
            "Webby::SecureClient.new"
        ]
    );
    assert!(lines.contains(&"7: net.http Webby::Client.get read".to_string()));
    // A person's word for a gem not installed.
    assert!(
        lines.contains(&"45: net.raw Ghost.haunt declared".to_string()),
        "{lines:?}"
    );
    assert!(taken.packages.unknown.is_empty());
    assert_eq!(
        taken.packages.unrecorded,
        vec![
            "alpha",
            "beta",
            "forward",
            "gitty",
            "quickjson",
            "relay",
            "tidy",
            "toolkit",
            "toolkit-extras"
        ]
    );
}

#[test]
fn a_lock_that_is_not_what_is_installed_is_stale_and_still_used() {
    let lock = take(None).packages.lock(None);
    let mut older = lock.clone();
    for package in &mut older.packages {
        if package.name == "webby" {
            package.version = Some("0.9.0".to_string());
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
            (
                "tidy",
                "the lock has other files of tidy than are installed, of the same version"
            ),
            ("webby", "the lock has webby 0.9.0 and 1.0.0 is installed"),
        ]
    );
    assert!(taken.packages.unrecorded.is_empty());
    let read: Vec<String> = sites(&take(None));
    let locked: Vec<String> = sites(&taken)
        .iter()
        .map(|line| line.replace(" lock", " read"))
        .collect();
    assert_eq!(locked, read);
}

/// A copy of the app with none of its gems: its own files and its
/// `Gemfile.lock`.
fn bare(name: &str) -> PathBuf {
    let elsewhere = std::env::temp_dir().join(format!("drift-gems-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&elsewhere);
    for file in [
        "Gemfile.lock",
        "app/client.rb",
        "lib/ledger.rb",
        "engines/inhouse/lib/inhouse.rb",
    ] {
        let to = elsewhere.join(file);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(app().join(file), to).unwrap();
    }
    elsewhere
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
fn with_a_lock_and_no_gem_installed_the_answer_is_the_same() {
    let lock = take(None).packages.lock(None);
    let elsewhere = bare("none");
    let nothing = take_with(&elsewhere, None, false, None, &Environment::default());
    // What is not installed is said by the gem its name guesses, or
    // by its constant where none does; nothing of what it reaches.
    assert_eq!(
        nothing.packages.unknown,
        vec![
            "Shared",
            "forward",
            "ghost",
            "gitty",
            "quickjson",
            "relay",
            "tidy",
            "toolkit",
            "toolkit-extras",
            "webby"
        ]
    );
    assert_eq!(sites(&nothing), vec!["45: net.http Net::HTTP.get table"]);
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
    assert_eq!(locked.packages.unknown, vec!["ghost"]);
    assert!(locked.packages.stale.is_empty() && locked.packages.unrecorded.is_empty());
    let _ = std::fs::remove_dir_all(&elsewhere);
}

#[test]
fn gems_are_found_where_the_environment_says_and_nowhere_else() {
    let elsewhere = bare("told");
    let gems = std::env::temp_dir().join(format!("drift-gems-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&gems);
    copy(&app().join("vendor/bundle/ruby/3.3.0"), &gems.join("3.3.0"));
    let read = sites(&take(None));
    // `$GEM_HOME`.
    let told = Environment {
        variables: [("GEM_HOME".to_string(), gems.join("3.3.0").into_os_string())].into(),
        ..Environment::default()
    };
    assert_eq!(
        sites(&take_with(&elsewhere, None, false, None, &told)),
        read
    );
    // A person's own gems, under their home.
    let home = gems.join("home");
    std::fs::create_dir_all(home.join(".gem/ruby")).unwrap();
    std::fs::rename(gems.join("3.3.0"), home.join(".gem/ruby/3.3.0")).unwrap();
    let mine = Environment {
        home: Some(home.clone()),
        ..Environment::default()
    };
    assert_eq!(
        sites(&take_with(&elsewhere, None, false, None, &mine)),
        read
    );
    // Not told: not looked for.
    assert_eq!(
        sites(&take_with(
            &elsewhere,
            None,
            false,
            None,
            &Environment::default()
        )),
        vec!["45: net.http Net::HTTP.get table"]
    );
    // Listed in the folder's rules, with no Gemfile.lock: each gem at
    // its highest version, and that is said.
    std::fs::remove_file(elsewhere.join("Gemfile.lock")).unwrap();
    std::fs::create_dir_all(elsewhere.join(".drift")).unwrap();
    std::fs::write(
        elsewhere.join(".drift/flow.toml"),
        format!(
            "[dependencies]\nruby = [{:?}]\n",
            home.join(".gem/ruby/3.3.0/gems").to_string_lossy()
        ),
    )
    .unwrap();
    let listed = take_with(&elsewhere, None, false, None, &Environment::default());
    assert_eq!(listed.packages.problems.len(), 1);
    assert!(listed.packages.problems[0].contains("no Gemfile.lock"));
    let lines = sites(&listed);
    assert!(
        lines.contains(&"8: net.http Webby.get read".to_string()),
        "{lines:?}"
    );
    // No lock: the gem from git is not known as one.
    assert!(!lines.iter().any(|line| line.contains("Gitty")));
    let _ = std::fs::remove_dir_all(&elsewhere);
    let _ = std::fs::remove_dir_all(&gems);
}

#[test]
fn a_gem_read_once_is_not_read_through_again() {
    let store: Arc<dyn Lasting> = Arc::new(Store::default());
    let first = take_with(
        &app(),
        None,
        false,
        Some(store.clone()),
        &Environment::default(),
    );
    assert_eq!(first.packages.parsed, 13);
    let second = take_with(&app(), None, false, Some(store), &Environment::default());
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

/// The folder's files of Ruby under `folder`, from the folders
/// `DRIFT_GEMS_UNDER` names (all of it if none), leaving out tests
/// and what is vendored.
fn ruby_files(top: &Path, folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.starts_with('.')
                && !["vendor", "spec", "test", "node_modules", "tmp"].contains(&name.as_str())
            {
                ruby_files(top, &path, found);
            }
        } else if name.ends_with(".rb") {
            found.push(path.strip_prefix(top).unwrap().to_path_buf());
        }
    }
}

/// Real gems, read where they are installed: with `DRIFT_GEMS_FOLDER`
/// naming a folder with a `Gemfile.lock` (and its gems installed, or
/// not), `cargo test -p drift-flow --test packages_ruby -- --ignored
/// --nocapture` reads them twice, cold and then from what the first
/// read kept, and prints what each name the folder calls reaches.
#[test]
#[ignore = "reads a folder named by DRIFT_GEMS_FOLDER"]
fn real_gems() {
    let Some(folder) = std::env::var_os("DRIFT_GEMS_FOLDER").map(PathBuf::from) else {
        return;
    };
    let under: Vec<String> = std::env::var("DRIFT_GEMS_UNDER")
        .map(|list| list.split(',').map(str::to_string).collect())
        .unwrap_or_default();
    let mut paths = Vec::new();
    if under.is_empty() {
        ruby_files(&folder, &folder, &mut paths);
    } else {
        for one in &under {
            ruby_files(&folder, &folder.join(one), &mut paths);
        }
    }
    let started = std::time::Instant::now();
    let mut languages = languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let files: Vec<File> = paths
        .iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(folder.join(path)).ok()?;
            readers.read(&mut languages, &path.to_string_lossy(), &text)
        })
        .collect();
    println!(
        "{} files of the folder read in {:.1} s",
        files.len(),
        started.elapsed().as_secs_f64()
    );
    let store: Arc<dyn Lasting> = Arc::new(Store::default());
    let environment = Environment::default();
    let listed = std::collections::BTreeMap::new();
    for round in ["cold", "warm"] {
        let mut languages = common::languages();
        let (catalogs, _) = Catalogs::load(languages.packs());
        let mut readers = Readers::new(catalogs);
        let asked = PackagesAsked {
            folder: &folder,
            listed: &listed,
            environment: &environment,
            lock: None,
            live: false,
            bounds: PackageBounds::default(),
            lasting: Some(store.clone()),
            left: &drift_flow::Left::default(),
        };
        let started = std::time::Instant::now();
        let packages = read_packages(
            &asked,
            &files,
            &mut languages,
            &mut readers,
            &|| true,
            &|_, _, _| {},
        );
        let read: Vec<&str> = packages
            .packages
            .iter()
            .filter(|package| package.how == "read")
            .map(|package| package.name.as_str())
            .collect();
        println!(
            "{round}: {:.2} s, {} files of gems parsed, {} gems read ({}), {} sites, problems {:?}",
            started.elapsed().as_secs_f64(),
            packages.parsed,
            read.len(),
            read.join(" "),
            packages.sites(),
            packages.problems
        );
        if round == "warm" {
            continue;
        }
        let tops: std::collections::BTreeSet<&str> = packages
            .packages
            .iter()
            .flat_map(|package| &package.names)
            .map(|name| name.name.split(['.', ':']).next().unwrap_or_default())
            .collect();
        println!(
            "{} distinct constants at the top called, of no folder's",
            tops.len()
        );
        if std::env::var_os("DRIFT_GEMS_BRIEF").is_some() {
            for package in &packages.packages {
                let calls: usize = package.names.iter().map(|name| name.calls).sum();
                let some: Vec<&str> = package
                    .names
                    .iter()
                    .take(3)
                    .map(|name| name.name.as_str())
                    .collect();
                println!(
                    "  {} {} {}: {} names, {} calls ({})",
                    package.name,
                    package.version.as_deref().unwrap_or("-"),
                    package.how,
                    package.names.len(),
                    calls,
                    some.join(", ")
                );
            }
            println!("unknown: {:?}", packages.unknown);
            continue;
        }
        for package in &packages.packages {
            println!(
                "{} {} {} [{}]{}",
                package.name,
                package.version.as_deref().unwrap_or("-"),
                package.how,
                package.reaches.join(" "),
                if package.direct { "" } else { " (indirect)" }
            );
            for name in &package.names {
                let effects: Vec<String> = name
                    .effects
                    .iter()
                    .map(|effect| {
                        format!(
                            "{}{} via {}",
                            effect.effect,
                            if effect.certain { "" } else { " (by name)" },
                            effect.via
                        )
                    })
                    .collect();
                println!(
                    "    {} x{}: {}",
                    name.name,
                    name.calls,
                    if name.unresolved {
                        "not found".to_string()
                    } else {
                        effects.join(", ")
                    }
                );
                if std::env::var_os("DRIFT_GEMS_CHAINS").is_some() {
                    for effect in &name.effects {
                        for line in &effect.chain {
                            println!("        {line}");
                        }
                    }
                }
            }
        }
        println!("unknown: {:?}", packages.unknown);
    }
}
