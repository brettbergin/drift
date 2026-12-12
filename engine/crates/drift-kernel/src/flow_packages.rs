//! A folder's packages, as commands: what the packages its files
//! import reach, read where they are installed or taken from the
//! folder's lock (`drift_flow::read_packages`, docs/flow.md
//! "Dependencies"), and the lock itself (`.drift/effects.lock`).
//!
//! - `flow.packages_start` sets a read going and answers at once;
//!   `flow.packages_poll` says how it is getting on and, once it is
//!   done, each package with how it is known, what it reaches, and
//!   the names of it the folder calls; and the packages that are
//!   `unrecorded` (used, and not in the folder's lock), `unknown` (in
//!   no lock and not installed here), and `stale` (in the lock, and
//!   not as installed). A folder has one at a time.
//!   `flow.packages_wait` is for tests.
//! - `flow.lock_write` writes the folder's lock from a read that is
//!   done, and says what changed in words. `flow.lock_read` answers
//!   with the lock as it is.
//!
//! No interpreter is run and nothing is installed: a package is
//! files, read. Where packages are looked for is the folder's own
//! virtualenv or bundle, what its `.drift/flow.toml` lists
//! (`[dependencies]`), the home folder, the system's folders, Go's
//! module cache (`$GOMODCACHE`, `$GOPATH`) and cargo's
//! (`$CARGO_HOME`), and the variables a locator names
//! (`$VIRTUAL_ENV`, `$GEM_HOME`, ...), which
//! are read here and nowhere deeper.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use drift_flow::{
    Catalogs, Environment, File, LOCK, Lasting, Left, Lock, PackageBounds, Packages, PackagesAsked,
    Project, Readers, read_packages, read_packages_recording,
};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::flow::{KeptFiles, PROJECT, Shared, catalogs_for, read_folder, tests_wanted};
use crate::{CommandError, CommandSpec, Engine};

/// Where drift runs, as far as packages go: `$VIRTUAL_ENV`,
/// `$GOMODCACHE`, the first folder of `$GOPATH`, `$CARGO_HOME`, the
/// home folder and the variables each locator names, each if it is set
/// to something, and the top of the file system.
pub(crate) fn environment() -> Environment {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    Environment {
        virtual_env: set("VIRTUAL_ENV").map(PathBuf::from),
        go_mod_cache: set("GOMODCACHE").map(PathBuf::from),
        go_path: std::env::var_os("GOPATH").and_then(|paths| {
            std::env::split_paths(&paths).find(|path| !path.as_os_str().is_empty())
        }),
        cargo_home: set("CARGO_HOME").map(PathBuf::from),
        home: set("HOME").map(PathBuf::from),
        // What each language's locator asks for: `GEM_HOME`, ...
        variables: drift_flow::locators()
            .iter()
            .flat_map(|locator| locator.variables().iter())
            .filter_map(|name| Some((name.to_string(), set(name)?)))
            .collect(),
        system: Some(PathBuf::from("/")),
    }
}

/// The lock of the folder at `root`, if it has one, and what is
/// wrong with it. A lock with something wrong in it is used as far
/// as it can be read.
pub(crate) fn lock_of(root: &Path) -> (Option<Lock>, Vec<String>) {
    match fs::read_to_string(root.join(LOCK)) {
        Ok(text) => {
            let (lock, problems) = Lock::parse(&text);
            (
                Some(lock),
                problems
                    .into_iter()
                    .map(|why| format!("{LOCK}: {}", why.trim()))
                    .collect(),
            )
        }
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => (None, Vec::new()),
        Err(why) => (None, vec![format!("{LOCK}: {why}")]),
    }
}

/// How a read of packages is getting on.
#[derive(Clone, Default)]
pub(crate) struct Reading {
    /// The package being read.
    pub(crate) package: String,
    /// How many are read, and how many are known to be wanted.
    pub(crate) read: usize,
    pub(crate) wanted: usize,
}

/// The packages the folder at `root`, read into `files`, uses: from
/// its lock, or read where they are installed (all of them, if
/// `live`). `languages` is what the folder was read with. Stops when
/// `shared` is called off.
pub(crate) fn packages_of(
    root: &Path,
    files: &[File],
    languages: &mut Languages,
    lasting: Option<Arc<dyn Lasting>>,
    live: bool,
    shared: &Shared,
    reading: &Mutex<Reading>,
) -> Packages {
    packages_read(
        root, files, languages, lasting, live, false, None, shared, reading,
    )
}

/// As [`packages_of`], with what the folder leaves out as a check has
/// it (`left`): a file its own code reaches is its own, and what that
/// imports is the folder's too (`drift_flow::Left::judging`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn packages_of_with(
    root: &Path,
    files: &[File],
    languages: &mut Languages,
    lasting: Option<Arc<dyn Lasting>>,
    left: &Left,
    shared: &Shared,
    reading: &Mutex<Reading>,
) -> Packages {
    packages_read(
        root,
        files,
        languages,
        lasting,
        false,
        false,
        Some(left),
        shared,
        reading,
    )
}

/// As [`packages_of`], and where `recording`, with each package the
/// folder's manifests list read where it is installed though nothing
/// calls it (`drift_flow::read_packages_recording`): for writing the
/// lock.
#[allow(clippy::too_many_arguments)]
fn packages_read(
    root: &Path,
    files: &[File],
    languages: &mut Languages,
    lasting: Option<Arc<dyn Lasting>>,
    live: bool,
    recording: bool,
    judging: Option<&Left>,
    shared: &Shared,
    reading: &Mutex<Reading>,
) -> Packages {
    let (lock, mut problems) = lock_of(root);
    let project = fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok());
    let listed: BTreeMap<String, Vec<String>> = project
        .as_ref()
        .map(|project| project.dependencies().clone())
        .unwrap_or_default();
    // What the folder's own code imports: not what a copy of someone
    // else's kept in it does.
    let left = judging.map_or_else(|| Left::of(project.as_ref()), Left::clone);
    // The packs' catalogs alone: what is kept of a package's file is
    // then the same whatever folder asks.
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let environment = environment();
    let asked = PackagesAsked {
        folder: root,
        listed: &listed,
        environment: &environment,
        lock: lock.as_ref(),
        live,
        bounds: PackageBounds::default(),
        lasting,
        left: &left,
    };
    let how = if recording {
        read_packages_recording
    } else {
        read_packages
    };
    let mut packages = how(
        &asked,
        files,
        languages,
        &mut readers,
        &|| !shared.cancelled.load(Ordering::Relaxed),
        &|package, read, wanted| {
            *reading.lock().unwrap_or_else(PoisonError::into_inner) = Reading {
                package: package.to_string(),
                read,
                wanted,
            };
        },
    );
    problems.append(&mut packages.problems);
    packages.problems = problems;
    // Where each package is imported, for a folder that holds its
    // imports: what a lock written from this records.
    if let Some(project) = project.as_ref().filter(|project| project.imports().holds()) {
        let places = drift_flow::imports::places(files, &left, Some(root), &|path| {
            fs::read_to_string(root.join(path)).ok()
        });
        // Only of a package that is held to its places: one imported
        // about the folder is written with none.
        packages.places = Some(drift_flow::imports::held_places(
            places,
            project.imports(),
            project.requirements(),
        ));
    }
    packages
}

/// What a read came to: the packages, and the lock the folder had.
struct Taken {
    packages: Packages,
    live: bool,
    /// Each file read, from the folder's root, with the number of its
    /// text as it was read: a site of a package's name is said of a
    /// file only while its text is still that.
    texts: HashMap<String, u64>,
    /// The sites of a package's name in each file that has any.
    sites: HashMap<String, Vec<drift_flow::EffectSite>>,
}

/// The number a text is known by while drift runs.
fn text_number(text: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What a folder's read of its packages that is done says of the
/// file at `path` with `text`: the sites of a package's name in it
/// (each with its `package`, `{name, version, how}`), as `flow.effects`
/// says a site. None where no read of the folder that holds the file
/// is done, or the file is not as it was when it was read.
pub(crate) fn package_sites(
    engine: &Engine,
    path: &Path,
    text: &str,
    site_json: impl Fn(&drift_flow::EffectSite) -> Value,
) -> Option<Vec<Value>> {
    engine.packages.values().rev().find_map(|packaged| {
        let file = path.strip_prefix(&packaged.root).ok()?;
        let file = file.to_string_lossy();
        let taken = packaged
            .taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        if taken.texts.get(file.as_ref()) != Some(&text_number(text)) {
            return None;
        }
        Some(
            taken
                .sites
                .get(file.as_ref())
                .into_iter()
                .flatten()
                .map(|site| {
                    let mut answer = site_json(site);
                    let named = if site.module.is_empty() {
                        site.name.clone()
                    } else {
                        format!("{}.{}", site.module, site.name)
                    };
                    if let Some((package, _)) = taken.packages.name(&named) {
                        answer["package"] = json!({
                            "name": package.name,
                            "version": package.version,
                            "how": package.how,
                        });
                    }
                    answer
                })
                .collect(),
        )
    })
}

/// A read of a folder's packages, under way or over.
pub(crate) struct Packaged {
    pub(crate) workspace: u64,
    root: PathBuf,
    shared: Arc<Shared>,
    reading: Arc<Mutex<Reading>>,
    taken: Arc<Mutex<Option<Arc<Taken>>>>,
}

impl Drop for Packaged {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
fn take(
    root: &Path,
    files: &[String],
    packs: Packs,
    unsaved: &HashMap<String, String>,
    kept: &KeptFiles,
    lasting: Option<Arc<dyn Lasting>>,
    (live, recording): (bool, bool),
    shared: &Shared,
    reading: &Mutex<Reading>,
    taken: &Mutex<Option<Arc<Taken>>>,
) {
    let mut languages = Languages::new(packs);
    let (catalogs, mut problems) = catalogs_for(root, languages.packs());
    let mut readers = Readers::new(catalogs);
    let Some(read) = read_folder(
        root,
        files,
        tests_wanted(root),
        &mut languages,
        &mut readers,
        unsaved,
        kept,
        shared,
    ) else {
        shared.finish(|progress| progress.cancelled = true);
        return;
    };
    shared.change(|progress| progress.counting = true);
    let mut packages = packages_read(
        root,
        &read,
        &mut languages,
        lasting,
        live,
        recording,
        None,
        shared,
        reading,
    );
    if shared.cancelled.load(Ordering::Relaxed) {
        shared.finish(|progress| progress.cancelled = true);
        return;
    }
    problems.extend(readers.take_problems());
    problems.append(&mut packages.problems);
    problems.extend(languages.take_problems());
    let texts = read
        .iter()
        .map(|file| (file.path.clone(), text_number(&file.facts.text)))
        .collect();
    let sites = read
        .iter()
        .enumerate()
        .filter_map(|(at, file)| {
            let sites: Vec<drift_flow::EffectSite> = packages.sites_in(at).cloned().collect();
            (!sites.is_empty()).then(|| (file.path.clone(), sites))
        })
        .collect();
    *taken.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(Taken {
        packages,
        live,
        texts,
        sites,
    }));
    shared.finish(|progress| progress.problems = problems);
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartArgs {
    workspace: u64,
    /// Read every package that is installed, whatever the lock says.
    #[serde(default)]
    live: bool,
    /// Read each package the folder's manifests list where it is
    /// installed, though nothing calls it: for writing the lock.
    #[serde(default)]
    recording: bool,
}

fn no_such_read(id: u64) -> CommandError {
    CommandError::new(
        "no_such_packages",
        format!("there is no read of packages {id}"),
    )
}

/// Sets a read of a folder's packages going. Whatever read that
/// folder had is called off.
fn packages_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StartArgs {
        workspace,
        live,
        recording,
    } = parse(args)?;
    let unsaved: HashMap<String, String> = engine
        .open_under(workspace)?
        .into_iter()
        .filter(|(_, document)| document.buffer.is_dirty())
        .map(|(path, document)| {
            let text = document.buffer.text();
            (path, text.slice_to_string(0..text.len_bytes()))
        })
        .collect();
    let folder = engine.workspace(workspace)?;
    let (root, files, listing) = (
        folder.root().to_path_buf(),
        folder.files(),
        folder.is_indexing(),
    );
    let packs = engine.languages.borrow().packs().clone();
    let kept = engine.kept_for(workspace);
    let lasting = engine.lasting();
    let shared = Arc::new(Shared::new());
    let reading = Arc::new(Mutex::new(Reading::default()));
    let taken = Arc::new(Mutex::new(None));
    let (running, from, into, told) =
        (shared.clone(), root.clone(), taken.clone(), reading.clone());
    let spawned = thread::Builder::new()
        .name("drift-packages".to_owned())
        .spawn(move || {
            let shared = running.clone();
            shared.run("read of packages", || {
                take(
                    &from,
                    &files,
                    packs,
                    &unsaved,
                    &kept,
                    lasting,
                    (live, recording),
                    &running,
                    &told,
                    &into,
                );
            });
        });
    if spawned.is_err() {
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to read the folder's packages".to_string());
        });
    }
    engine
        .packages
        .retain(|_, packaged| packaged.workspace != workspace);
    let id = engine.next_id();
    engine.packages.insert(
        id,
        Packaged {
            workspace,
            root,
            shared,
            reading,
            taken,
        },
    );
    Ok(json!({"packages": id, "listing": listing}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PollArgs {
    packages: u64,
    /// Whether each effect of each name comes with the calls from
    /// the name to its door.
    #[serde(default)]
    chains: bool,
}

/// What a read came to, as it is answered.
pub(crate) fn packages_json(packages: &Packages, chains: bool) -> Value {
    let mut all = json!(packages);
    if !chains && let Some(list) = all["packages"].as_array_mut() {
        for package in list {
            for name in package["names"].as_array_mut().into_iter().flatten() {
                for effect in name["effects"].as_array_mut().into_iter().flatten() {
                    if let Some(effect) = effect.as_object_mut() {
                        effect.remove("chain");
                    }
                }
            }
        }
    }
    all["sites"] = json!(packages.sites());
    all
}

/// How a read of packages is getting on; and, once it is done, what
/// it found.
fn packages_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PollArgs {
        packages: id,
        chains,
    } = parse(args)?;
    let packaged = engine.packages.get(&id).ok_or_else(|| no_such_read(id))?;
    let taken = packaged
        .taken
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let reading = packaged
        .reading
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let mut answer = {
        let progress = packaged
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let phase = if progress.cancelled {
            "cancelled"
        } else if progress.done {
            "done"
        } else if progress.counting {
            "packages"
        } else {
            "reading"
        };
        json!({
            "done": progress.done,
            "cancelled": progress.cancelled,
            "phase": phase,
            "files": progress.files,
            "read": progress.read,
            "package": reading.package,
            "packages_read": reading.read,
            "packages_wanted": reading.wanted,
            "problems": progress.problems,
            "lock": LOCK,
        })
    };
    if let Some(taken) = taken {
        let found = packages_json(&taken.packages, chains);
        if let (Some(answer), Some(found)) = (answer.as_object_mut(), found.as_object()) {
            for (key, value) in found {
                // What was wrong is said once, with what the folder's
                // own files had wrong.
                if key != "problems" {
                    answer.insert(key.clone(), value.clone());
                }
            }
        }
        answer["live"] = json!(taken.live);
    }
    Ok(answer)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    packages: u64,
}

/// Does not answer until a read of packages is over. For tests.
fn packages_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ReadArgs { packages } = parse(args)?;
    let shared = engine
        .packages
        .get(&packages)
        .ok_or_else(|| no_such_read(packages))?
        .shared
        .clone();
    let mut progress = shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    while !progress.done {
        progress = shared
            .done
            .wait(progress)
            .unwrap_or_else(PoisonError::into_inner);
    }
    Ok(Value::Null)
}

/// Calls a read of packages off and forgets it.
fn packages_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ReadArgs { packages } = parse(args)?;
    engine
        .packages
        .remove(&packages)
        .ok_or_else(|| no_such_read(packages))?;
    Ok(Value::Null)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteArgs {
    workspace: u64,
    /// The read to write the lock from.
    packages: u64,
    /// Whether to write nothing, and say what would change.
    #[serde(default)]
    dry_run: bool,
}

fn refused(why: String) -> CommandError {
    CommandError::new("not_written", why)
}

/// Writes the folder's lock from a read of its packages that is done.
fn lock_write(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WriteArgs {
        workspace,
        packages: id,
        dry_run,
    } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let packaged = engine.packages.get(&id).ok_or_else(|| no_such_read(id))?;
    if packaged.workspace != workspace || packaged.root != root {
        return Err(CommandError::new(
            "bad_arguments",
            format!("the read of packages {id} is of another folder"),
        ));
    }
    let Some(taken) = packaged
        .taken
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
    else {
        return Err(CommandError::new(
            "not_done",
            format!("the read of packages {id} is not done, or was called off"),
        ));
    };
    let path = root.join(LOCK);
    let before_text = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
        Err(why) => return Err(refused(format!("{LOCK}: {why}"))),
    };
    // A lock that cannot be read in full is not written over: an
    // entry a person wrote would be lost with what is wrong in it.
    let before = match &before_text {
        Some(text) => {
            let (lock, problems) = Lock::parse(text);
            if let Some(why) = problems.first() {
                return Err(refused(format!(
                    "{LOCK} cannot be read as it is, and is left alone: {}",
                    why.trim()
                )));
            }
            Some(lock)
        }
        None => None,
    };
    let after = taken.packages.lock(before.as_ref());
    let text = after.written();
    let differs = before_text.as_deref() != Some(text.as_str());
    let written = differs && !dry_run;
    if written {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|why| refused(format!("{LOCK}: {why}")))?;
        }
        fs::write(&path, &text).map_err(|why| refused(format!("{LOCK}: {why}")))?;
    }
    let changes = after.changes(&before.unwrap_or_default());
    // What the lock still cannot say.
    let unknown = &taken.packages.unknown;
    // What the folder's manifests list that it still does not record:
    // installed nowhere drift looks, for a person to record.
    let not_recorded = drift_flow::unrecorded_dependencies(&taken.packages.listed, Some(&after));
    Ok(json!({
        "path": LOCK,
        "written": written,
        "differs": differs,
        "packages": after.packages.len(),
        "bytes": text.len(),
        "changes": changes,
        "unknown": unknown,
        "not_recorded": not_recorded,
        "live": taken.live,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceArgs {
    workspace: u64,
}

/// The folder's lock, as it is.
fn lock_read(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let (lock, problems) = lock_of(&root);
    Ok(json!({
        "path": LOCK,
        "exists": lock.is_some(),
        "packages": lock.map(|lock| lock.packages).unwrap_or_default(),
        "problems": problems,
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.lock_read",
        title: "The Effects Lock",
        run: lock_read,
    },
    CommandSpec {
        name: "flow.lock_write",
        title: "Write the Effects Lock",
        run: lock_write,
    },
    CommandSpec {
        name: "flow.packages_cancel",
        title: "Call a Read of Packages Off",
        run: packages_cancel,
    },
    CommandSpec {
        name: "flow.packages_poll",
        title: "A Folder's Packages",
        run: packages_poll,
    },
    CommandSpec {
        name: "flow.packages_start",
        title: "Read a Folder's Packages",
        run: packages_start,
    },
    CommandSpec {
        name: "flow.packages_wait",
        title: "Wait for a Folder's Packages",
        run: packages_wait,
    },
];
