//! Rust's crates: where cargo put one (the folder's `vendor/`, the
//! registry under `$CARGO_HOME`), which version (the folder's
//! `Cargo.lock`), which of its files are read, and what reading them
//! comes to. No `cargo` is run: a crate is a folder of `.rs` files.
//!
//! - **Which crate.** A path whose first name is no crate of std
//!   (`std`, `core`, `alloc`) and none of the folder's own (a package
//!   of its `Cargo.toml` files, or a path dependency inside it) is a
//!   crate the folder depends on, by the name its code writes
//!   (`serde_json`, a dash as `_`, a rename as renamed). Its package
//!   and version are the folder's `Cargo.toml` and `Cargo.lock`'s; of
//!   several versions of one package, the one the lock says the
//!   depending package uses.
//! - **Where.** A path dependency outside the folder is that folder;
//!   then `vendor/<package>` or `vendor/<package>-<version>` of the
//!   folder, a folder listed in `[dependencies] rust` of
//!   `.drift/flow.toml`, and `$CARGO_HOME/registry/src/*/` (else
//!   `~/.cargo/registry/src/*/`), as `<package>-<version>`. A git
//!   dependency is not looked for: it is unknown.
//! - **What is read.** The crate's library: the files under the
//!   folder of its root (`[lib] path`, or `src/lib.rs`), but `bin`,
//!   `tests`, `examples`, `benches` and `main.rs`, and a module its
//!   parent declares under `#[cfg(test)]`, `#[cfg(windows)]` or
//!   another system's `cfg`. Inside a file, an item or a module under
//!   such a `cfg` (or `#[test]`) is left out. Every feature is taken
//!   to be on. A `-sys` crate, and one whose `Cargo.toml` says
//!   `links`, is read as compiled: `native`.
//!
//! **Reading.** A module (`reqwest.blocking`) is a file, or a `mod
//! name { }` in one; a `struct`, `enum` or `trait` a class with the
//! methods each `impl` of it writes. A path is written out from its
//! crate by the file's `use`s (and `crate::`, `self::`, `super::`,
//! `Self::`), and is followed where it is: a function of the crate,
//! of std (whose doors are the table's), or of another crate, read on
//! demand through the crate's own `Cargo.toml` and the folder's lock.
//! A method is followed by the type of what it is called on, as far
//! as the crate writes it: `self` and its fields, what a function is
//! handed, `let x: T`, `let x = T::new()?` by what `new` is written to
//! give back (through `Result`, `Option`, `Box`, `Arc` and their
//! like), `T { .. }`, and a chain of those (`Client::builder().build()?
//! .get(url)`). Otherwise by its name, with Python's safeguards. A
//! `pub use` hands a name on; a `type` names another. A function
//! declared in an `extern "C"` block is `native` where it is called.
//!
//! **Constructors.** As in Go: a function the folder calls that gives
//! back a type of its crate (`fn new() -> Self`, `fn get(url) ->
//! Request`) has the effects of every inherent method of the type.
//!
//! **What is missed.** Whatever a macro writes or calls (`syscall!`,
//! `println!` inside a crate's own macro, an item a derive or a
//! `macro_rules!` makes), what goes through a trait object or a
//! generic (`C: Service`, `T: Read`), through a closure or a channel
//! (another thread's work), and `#[path]` modules.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::go::{blank, closing, is_word};
use super::{
    Binding, Called, ClassRead, Edge, Environment, File, Handing, Held, Located, Locator,
    ModuleRead, Outline, PackageBounds, PackageRead, PlaceRead, Seed, Source, Sources, StepHow,
    Target, Typed, Within, World, spread,
};
use crate::SpaceKind;
use crate::rust_names::{Bound, Said, path as rust_path};

/// The crates of Rust's own.
const RUNTIME: &[&str] = &["std", "core", "alloc", "proc_macro", "test"];

/// What a module of a crate is called that is built for another
/// system than what is read, most often behind a macro that says so
/// (`if_wasm! { mod wasm; }`), which is not read.
const OTHER_SYSTEMS: &[&str] = &["wasm", "wasm32", "wasi", "windows", "win32"];

/// One dependency a `Cargo.toml` lists.
#[derive(Clone, Debug)]
struct Dep {
    /// The package it is.
    package: String,
    /// Its folder, for a path dependency.
    path: Option<PathBuf>,
    /// Whether it comes from git.
    git: bool,
}

/// What a `Cargo.toml` says: its package, its library's name and
/// root, whether it links to compiled code, and its dependencies by
/// the name its code writes.
#[derive(Clone, Debug, Default)]
struct Manifest {
    package: Option<String>,
    lib_name: Option<String>,
    lib_path: Option<String>,
    links: bool,
    members: Vec<String>,
    deps: BTreeMap<String, Dep>,
}

/// Whether a `cfg(..)` holds where what is read is built: Linux or a
/// Mac, not a test, every feature on.
pub(super) fn cfg_holds(expression: &str) -> bool {
    let expression = expression.trim();
    let inner = |name: &str| {
        expression
            .strip_prefix(name)
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix('('))
            .and_then(|rest| rest.strip_suffix(')'))
    };
    if let Some(inner) = inner("not") {
        return !cfg_holds(inner);
    }
    if let Some(inner) = inner("all") {
        return split_commas(inner).iter().all(|part| cfg_holds(part));
    }
    if let Some(inner) = inner("any") {
        return split_commas(inner).iter().any(|part| cfg_holds(part));
    }
    let (key, value) = match expression.split_once('=') {
        Some((key, value)) => (key.trim(), Some(value.trim().trim_matches('"'))),
        None => (expression, None),
    };
    match (key, value) {
        ("test" | "windows" | "doc" | "doctest" | "miri" | "loom" | "fuzzing", None) => false,
        ("unix", None) => true,
        ("target_os", Some(os)) => matches!(os, "linux" | "macos"),
        ("target_family", Some(family)) => family == "unix",
        ("target_arch", Some(arch)) => matches!(arch, "x86_64" | "aarch64"),
        ("target_env", Some(env)) => matches!(env, "gnu" | ""),
        ("target_vendor", Some(vendor)) => matches!(vendor, "unknown" | "apple"),
        ("target_pointer_width", Some(width)) => width == "64",
        _ => true,
    }
}

/// `text` split at each comma outside brackets and quotes.
fn split_commas(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut deep, mut quoted, mut from) = (0i32, false, 0);
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'"' => quoted = !quoted,
            b'(' if !quoted => deep += 1,
            b')' if !quoted => deep -= 1,
            b',' if !quoted && deep == 0 => {
                parts.push(&text[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect()
}

impl Manifest {
    fn read(dir: &Path) -> Option<Self> {
        let text = fs::read_to_string(dir.join("Cargo.toml")).ok()?;
        let table: toml::Table = toml::from_str(&text).ok()?;
        let mut found = Self::default();
        if let Some(package) = table.get("package").and_then(toml::Value::as_table) {
            found.package = package
                .get("name")
                .and_then(toml::Value::as_str)
                .map(str::to_string);
            found.links = package.contains_key("links");
        }
        if let Some(lib) = table.get("lib").and_then(toml::Value::as_table) {
            found.lib_name = lib
                .get("name")
                .and_then(toml::Value::as_str)
                .map(str::to_string);
            found.lib_path = lib
                .get("path")
                .and_then(toml::Value::as_str)
                .map(str::to_string);
        }
        if let Some(members) = table
            .get("workspace")
            .and_then(|workspace| workspace.get("members"))
            .and_then(toml::Value::as_array)
        {
            found.members = members
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_string)
                .collect();
        }
        let mut tables: Vec<&toml::Table> = Vec::new();
        if let Some(deps) = table.get("dependencies").and_then(toml::Value::as_table) {
            tables.push(deps);
        }
        if let Some(deps) = table
            .get("workspace")
            .and_then(|workspace| workspace.get("dependencies"))
            .and_then(toml::Value::as_table)
        {
            tables.push(deps);
        }
        if let Some(targets) = table.get("target").and_then(toml::Value::as_table) {
            for (target, said) in targets {
                let cfg = target
                    .strip_prefix("cfg(")
                    .and_then(|rest| rest.strip_suffix(')'));
                if cfg.is_some_and(|cfg| !cfg_holds(cfg)) {
                    continue;
                }
                if let Some(deps) = said.get("dependencies").and_then(toml::Value::as_table) {
                    tables.push(deps);
                }
            }
        }
        for deps in tables {
            for (key, said) in deps {
                let (package, path, git) = match said {
                    toml::Value::Table(said) => (
                        said.get("package")
                            .and_then(toml::Value::as_str)
                            .unwrap_or(key)
                            .to_string(),
                        said.get("path")
                            .and_then(toml::Value::as_str)
                            .map(|path| normal(&dir.join(path))),
                        said.contains_key("git"),
                    ),
                    _ => (key.clone(), None, false),
                };
                found
                    .deps
                    .entry(key.replace('-', "_"))
                    .or_insert(Dep { package, path, git });
            }
        }
        Some(found)
    }

    /// The name the library is written by in code.
    fn lib(&self) -> Option<String> {
        self.lib_name
            .clone()
            .or_else(|| self.package.clone())
            .map(|name| name.replace('-', "_"))
    }
}

/// `path` with each `.` and `..` taken away, as written.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// One package of a `Cargo.lock`.
#[derive(Clone, Debug)]
struct LockedPackage {
    name: String,
    version: String,
    /// What it depends on: `name` or `name version`.
    deps: Vec<String>,
}

fn read_lock(path: &Path) -> Vec<LockedPackage> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(table) = toml::from_str::<toml::Table>(&text) else {
        return Vec::new();
    };
    table
        .get("package")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|package| {
            Some(LockedPackage {
                name: package.get("name")?.as_str()?.to_string(),
                version: package.get("version")?.as_str()?.to_string(),
                deps: package
                    .get("dependencies")
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_string)
                    .collect(),
            })
        })
        .collect()
}

/// A version's numbers, to tell the higher.
fn version_key(version: &str) -> (Vec<u64>, bool) {
    let (core, pre) = match version.split_once(['-', '+']) {
        Some((core, rest)) => (core, rest.is_empty()),
        None => (version, true),
    };
    (
        core.split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect(),
        pre,
    )
}

/// Rust's crates, for a folder or for none.
#[derive(Default)]
pub(crate) struct Rust {
    /// The names the folder's own crates are written by.
    own: BTreeSet<String>,
    /// The folder's packages, by name.
    packages: BTreeSet<String>,
    /// What the folder's crates depend on, by the name code writes.
    deps: BTreeMap<String, Dep>,
    /// The folder's `Cargo.lock`.
    lock: Vec<LockedPackage>,
    /// The version of a package that a package found so far uses.
    learned: Mutex<BTreeMap<String, String>>,
}

impl Rust {
    fn for_folder(folder: &Path) -> Self {
        let folder = normal(folder);
        let mut made = Self {
            lock: read_lock(&folder.join("Cargo.lock")),
            ..Self::default()
        };
        let mut dirs: Vec<PathBuf> = vec![folder.clone()];
        let mut seen: HashSet<PathBuf> = HashSet::new();
        while let Some(dir) = dirs.pop() {
            if !seen.insert(dir.clone()) || seen.len() > 200 {
                continue;
            }
            let Some(manifest) = Manifest::read(&dir) else {
                continue;
            };
            if let Some(lib) = manifest.lib() {
                made.own.insert(lib);
            }
            if let Some(package) = &manifest.package {
                made.packages.insert(package.clone());
                made.own.insert(package.replace('-', "_"));
            }
            for member in &manifest.members {
                // `crates/*`: each folder in it.
                if let Some(parent) = member.strip_suffix("/*") {
                    for entry in fs::read_dir(dir.join(parent))
                        .into_iter()
                        .flatten()
                        .flatten()
                    {
                        dirs.push(entry.path());
                    }
                } else {
                    dirs.push(normal(&dir.join(member)));
                }
            }
            for (key, dep) in &manifest.deps {
                if let Some(path) = &dep.path
                    && path.starts_with(&folder)
                {
                    made.own.insert(key.clone());
                    dirs.push(path.clone());
                    continue;
                }
                made.deps.entry(key.clone()).or_insert_with(|| dep.clone());
            }
        }
        made
    }

    /// The version of `package` the folder builds with.
    fn version_of(&self, package: &str) -> Option<String> {
        // What the folder's own packages say they use, then what a
        // package found so far does.
        for locked in &self.lock {
            if !self.packages.contains(&locked.name) {
                continue;
            }
            for dep in &locked.deps {
                let mut said = dep.split_whitespace();
                if said.next() == Some(package)
                    && let Some(version) = said.next()
                {
                    return Some(version.to_string());
                }
            }
        }
        if let Some(found) = self
            .learned
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(package)
        {
            return Some(found.clone());
        }
        let all: Vec<&LockedPackage> = self
            .lock
            .iter()
            .filter(|locked| locked.name == package)
            .collect();
        all.iter()
            .max_by_key(|locked| version_key(&locked.version))
            .map(|locked| locked.version.clone())
    }

    /// Takes in which versions the package `package` at `version`
    /// uses, as the lock says.
    fn learn(&self, package: &str, version: &str) {
        let Some(locked) = self
            .lock
            .iter()
            .find(|locked| locked.name == package && locked.version == version)
        else {
            return;
        };
        let mut learned = self.learned.lock().unwrap_or_else(PoisonError::into_inner);
        for dep in &locked.deps {
            let mut said = dep.split_whitespace();
            let Some(name) = said.next() else {
                continue;
            };
            let version = said.next().map(str::to_string).or_else(|| {
                self.lock
                    .iter()
                    .find(|other| other.name == name)
                    .map(|other| other.version.clone())
            });
            if let Some(version) = version {
                learned.entry(name.to_string()).or_insert(version);
            }
        }
    }

    /// Whether the folder depends on a crate its code writes `name`:
    /// by a `Cargo.toml`, or by its lock.
    fn depends_on(&self, name: &str) -> bool {
        self.deps.contains_key(name)
            || self
                .lock
                .iter()
                .any(|locked| locked.name.replace('-', "_") == name)
    }

    /// The package the name code writes, `name`, is.
    fn package_named(&self, name: &str) -> String {
        if let Some(dep) = self.deps.get(name) {
            return dep.package.clone();
        }
        self.lock
            .iter()
            .find(|locked| locked.name.replace('-', "_") == name)
            .map_or_else(|| name.to_string(), |locked| locked.name.clone())
    }
}

/// The folder in `root` of `package` at `version`, or of the highest
/// version there where none is known.
fn in_root(root: &Path, package: &str, version: Option<&str>) -> Option<(PathBuf, Option<String>)> {
    if let Some(version) = version {
        let dir = root.join(format!("{package}-{version}"));
        if dir.join("Cargo.toml").is_file() {
            return Some((dir, Some(version.to_string())));
        }
    }
    // `cargo vendor` puts the one version by its name.
    let dir = root.join(package);
    if dir.join("Cargo.toml").is_file() {
        return Some((dir, version.map(str::to_string)));
    }
    if version.is_some() {
        return None;
    }
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix(&format!("{package}-"))?;
            rest.starts_with(|c: char| c.is_ascii_digit())
                .then(|| (entry.path(), Some(rest.to_string())))
        })
        .max_by_key(|(_, version)| version_key(version.as_deref().unwrap_or("")))
}

impl Locator for Rust {
    fn language(&self) -> &'static str {
        "rust"
    }

    fn family(&self) -> &'static str {
        "rust"
    }

    fn for_folder(
        &self,
        folder: &Path,
        _listed: &[String],
        _environment: &Environment,
    ) -> Option<Box<dyn Locator>> {
        Some(Box::new(Self::for_folder(folder)))
    }

    fn roots(&self, folder: &Path, listed: &[String], environment: &Environment) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut add = |root: PathBuf| {
            if root.is_dir() && !roots.contains(&root) {
                roots.push(root);
            }
        };
        add(folder.join("vendor"));
        for path in listed {
            add(folder.join(path));
        }
        let home = environment
            .cargo_home
            .clone()
            .or_else(|| environment.home.as_ref().map(|home| home.join(".cargo")));
        if let Some(home) = home {
            let mut indexes: Vec<PathBuf> = fs::read_dir(home.join("registry").join("src"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .collect();
            indexes.sort();
            for index in indexes {
                add(index);
            }
        }
        roots
    }

    fn locate(&self, roots: &[PathBuf], name: &str) -> Option<Located> {
        if name.is_empty() || self.runtime(name) || name.contains(['.', '/']) {
            return None;
        }
        if let Some(dep) = self.deps.get(name) {
            if dep.git {
                return None;
            }
            if let Some(path) = &dep.path {
                let manifest = Manifest::read(path)?;
                return Some(Located {
                    name: name.to_string(),
                    version: None,
                    distribution: manifest.package,
                    root: path.clone(),
                    held: Held::Folder(path.clone()),
                });
            }
        }
        let package = self.package_named(name);
        let version = self.version_of(&package);
        for root in roots {
            let Some((dir, version)) = in_root(root, &package, version.as_deref()) else {
                continue;
            };
            if let Some(version) = &version {
                self.learn(&package, version);
            }
            return Some(Located {
                name: name.to_string(),
                version,
                distribution: Some(package),
                root: root.clone(),
                held: Held::Folder(dir),
            });
        }
        None
    }

    fn package_of(&self, module: &str) -> Option<String> {
        let first = module.split(['.', ':']).next()?.trim();
        (!first.is_empty() && first.bytes().all(is_word)).then(|| first.to_string())
    }

    fn runtime(&self, name: &str) -> bool {
        RUNTIME.contains(&name)
    }

    fn own(&self, name: &str, _paths: &mut dyn Iterator<Item = &str>) -> (bool, bool) {
        let own = self.own.contains(name) || matches!(name, "crate" | "self" | "super" | "Self");
        (own, own)
    }

    fn sources(&self, located: &Located, bounds: &PackageBounds) -> Sources {
        let mut sources = Sources::default();
        let Held::Folder(top) = &located.held else {
            return sources;
        };
        let manifest = Manifest::read(top).unwrap_or_default();
        let package = manifest
            .package
            .clone()
            .unwrap_or_else(|| located.name.clone());
        if package.ends_with("-sys") || manifest.links {
            // Compiled: what it does is not read.
            sources.natives.push(located.name.clone());
            return sources;
        }
        if fs::read_to_string(top.join("build.rs"))
            .is_ok_and(|text| text.contains("cc::Build") || text.contains("cmake::"))
        {
            sources.natives.push(format!("{}.(build.rs)", located.name));
        }
        let root = manifest
            .lib_path
            .clone()
            .unwrap_or_else(|| "src/lib.rs".to_string());
        let root_file = top.join(&root);
        if !root_file.is_file() {
            return sources;
        }
        let base = root_file.parent().unwrap_or(top).to_path_buf();
        let shown = match &located.version {
            Some(version) => format!("{package}-{version}"),
            None => package.clone(),
        };
        let shown_path = |path: &Path| {
            let inside = path
                .strip_prefix(top)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            format!("{shown}/{inside}")
        };
        // The root, then each folder in, its files as modules.
        let mut left_out: BTreeSet<String> = BTreeSet::new();
        let (mut bytes, mut cut) = (0u64, 0usize);
        let mut take = |file: PathBuf, module: String, sources: &mut Sources| {
            let size = fs::metadata(&file).map_or(0, |data| data.len());
            if sources.files.len() >= bounds.files || bytes + size > bounds.bytes {
                cut += 1;
                return None;
            }
            bytes += size;
            let text = fs::read_to_string(&file).unwrap_or_default();
            sources.files.push(Source {
                path: shown_path(&file),
                module,
                package: true,
                file,
            });
            Some(text)
        };
        let name = located.name.clone();
        let mut left_files: BTreeSet<PathBuf> = BTreeSet::new();
        let mut named: BTreeMap<PathBuf, String> = BTreeMap::new();
        if let Some(text) = take(root_file.clone(), name.clone(), &mut sources) {
            let said = cfg_modules(&text);
            left_out.extend(said.left_out.into_iter().map(|one| format!("{name}.{one}")));
            left_files.extend(
                said.left_files
                    .into_iter()
                    .map(|path| normal(&base.join(path))),
            );
            named.extend(
                said.named
                    .into_iter()
                    .map(|(path, one)| (normal(&base.join(path)), format!("{name}.{one}"))),
            );
        }
        let mut level: Vec<(PathBuf, String)> = vec![(base.clone(), name.clone())];
        while !level.is_empty() {
            let mut next = Vec::new();
            for (folder, module) in level {
                let mut entries: Vec<PathBuf> = fs::read_dir(&folder)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .collect();
                entries.sort();
                for path in entries {
                    if path == root_file {
                        continue;
                    }
                    let Some(last) = path
                        .file_name()
                        .map(|last| last.to_string_lossy().into_owned())
                    else {
                        continue;
                    };
                    if path.is_dir() {
                        let inner = format!("{module}.{last}");
                        let skipped =
                            matches!(last.as_str(), "bin" | "tests" | "examples" | "benches")
                                && folder == base
                                || OTHER_SYSTEMS.contains(&last.as_str())
                                || last.starts_with('.')
                                || !last.bytes().all(is_word)
                                || left_out.contains(&inner);
                        if !skipped {
                            next.push((path, inner));
                        }
                        continue;
                    }
                    let Some(stem) = last.strip_suffix(".rs") else {
                        continue;
                    };
                    if folder == base && matches!(stem, "main" | "build") {
                        continue;
                    }
                    let inner = if stem == "mod" {
                        module.clone()
                    } else {
                        format!("{module}.{stem}")
                    };
                    if left_out.contains(&inner)
                        || !stem.bytes().all(is_word)
                        || OTHER_SYSTEMS.contains(&stem)
                    {
                        continue;
                    }
                    if left_files.contains(&normal(&path)) {
                        continue;
                    }
                    if let Some(text) = take(path.clone(), inner.clone(), &mut sources) {
                        let said = cfg_modules(&text);
                        left_out.extend(
                            said.left_out
                                .into_iter()
                                .map(|one| format!("{inner}.{one}")),
                        );
                        named.extend(said.named.into_iter().map(|(path, one)| {
                            (normal(&folder.join(path)), format!("{inner}.{one}"))
                        }));
                        // `#[path]` is from the file's folder.
                        left_files.extend(
                            said.left_files
                                .into_iter()
                                .map(|one| normal(&folder.join(one))),
                        );
                    }
                }
            }
            level = next;
        }
        // A file a `#[path]` names is the module it declares.
        for source in &mut sources.files {
            if let Some(module) = named.get(&normal(&source.file)) {
                source.module.clone_from(module);
            }
        }
        // What was left out by a `cfg` that names it before it was met.
        sources.files.retain(|source| {
            !left_files.contains(&normal(&source.file))
                && !left_out.iter().any(|out| {
                    source.module == *out || source.module.starts_with(&format!("{out}."))
                })
        });
        if cut > 0 {
            sources.cut = Some(format!(
                "{cut} files of {} were not read: at most {} files and {} bytes of one package are",
                located.name, bounds.files, bounds.bytes
            ));
        }
        sources
    }

    fn absolute(&self, _from: &str, _package: bool, module: &str) -> Option<String> {
        Some(module.to_string())
    }

    fn outline(&self, _text: &str) -> Outline {
        Outline::default()
    }

    fn typed(&self, _body: &str) -> Vec<Typed> {
        Vec::new()
    }

    fn imports(&self, file: &File) -> Vec<String> {
        let mut found: BTreeSet<String> = BTreeSet::new();
        for at in 0..file.facts.calls.len() {
            if let Some((names, _)) = self.called(file, at, &[]) {
                for Called { said: name, .. } in names {
                    // A crate the folder depends on, and not a type
                    // (`String::new`, `u32::from`).
                    if let Some(first) = name.split('.').next()
                        && self.depends_on(first)
                    {
                        found.insert(first.to_string());
                    }
                }
            }
        }
        found.into_iter().collect()
    }

    fn called(&self, file: &File, call: usize, _roots: &[PathBuf]) -> Option<(Vec<Called>, bool)> {
        let call = file.facts.calls.get(call)?;
        let said = file.facts.layout.said.as_ref()?;
        let (names, top, mac) = rust_path(&call.callee)?;
        if mac {
            return None;
        }
        let whole = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        let at = call.bytes.start;
        let (all, sure): (Vec<Vec<String>>, bool) = if top {
            (vec![whole(&names)], true)
        } else if crate::rust_names::own(names[0]) {
            return None;
        } else {
            match said.bound(names[0], at, true) {
                Bound::Own => return None,
                Bound::Brought(brought, sure) => {
                    let (all, certain) = said.all(&brought, &whole(&names[1..]));
                    (all, sure && certain)
                }
                Bound::Globs(_) if names.len() > 1 => (vec![whole(&names)], true),
                Bound::Globs(_) => return None,
            }
        };
        let names: Vec<Called> = all
            .into_iter()
            .filter(|path| path.len() > 1 && !path[0].is_empty())
            .map(|path| {
                let name = path.join(".");
                Called {
                    read: name.clone(),
                    said: name,
                }
            })
            .collect();
        (!names.is_empty()).then_some((names, sure))
    }

    fn read(
        &self,
        located: &Located,
        sources: &Sources,
        files: &[Arc<File>],
        doors: &[crate::Door],
        bounds: &PackageBounds,
    ) -> Option<PackageRead> {
        let Held::Folder(dir) = &located.held else {
            return None;
        };
        let manifest = Manifest::read(dir).unwrap_or_default();
        // The crates it may name, by the name its code writes, and
        // the name each is read by.
        let mut crates: BTreeMap<String, String> = BTreeMap::new();
        for (key, dep) in &manifest.deps {
            let lib = dep
                .path
                .as_ref()
                .and_then(|path| Manifest::read(path))
                .and_then(|manifest| manifest.lib())
                .unwrap_or_else(|| dep.package.replace('-', "_"));
            crates.insert(key.clone(), lib);
        }
        Some(read_crate(
            &located.name,
            sources,
            files,
            doors,
            bounds,
            &crates,
        ))
    }
}

/// What a file says of the modules it declares in files.
#[derive(Default)]
struct CfgModules {
    /// Those under a `cfg` that does not hold, and that no `mod` that
    /// holds declares.
    left_out: Vec<String>,
    /// The files a `#[path]` of one that does not hold names.
    left_files: Vec<String>,
    /// The files a `#[path]` of one that holds names, and the module
    /// each is.
    named: Vec<(String, String)>,
}

/// What `text` declares with `mod name;` under a `cfg` that does not
/// hold (`#[cfg(test)] mod tests;`, `#[cfg(windows)] mod windows;`):
/// the modules no `mod` that holds declares, and the files a `#[path]`
/// of one that does not hold names. Read by its lines, and not
/// through a blanked text: it is done for every file found.
fn cfg_modules(text: &str) -> CfgModules {
    let lines: Vec<&str> = text.lines().collect();
    let mut held: BTreeSet<&str> = BTreeSet::new();
    let mut not: Vec<&str> = Vec::new();
    let mut found = CfgModules::default();
    for (index, line) in lines.iter().enumerate() {
        let mut rest = line.trim_start();
        if let Some(after) = rest.strip_prefix("pub") {
            rest = after.trim_start();
            if rest.starts_with('(') {
                rest = rest
                    .find(')')
                    .map_or("", |close| rest[close + 1..].trim_start());
            }
        }
        let Some(after) = rest.strip_prefix("mod ") else {
            continue;
        };
        let (name, end) = word_from(after, 0);
        if name.is_empty() || !after[end..].trim_start().starts_with(';') {
            continue;
        }
        // The attributes on the lines before it.
        let mut first = index;
        while first > 0 {
            let before = lines[first - 1].trim();
            let attribute_line = before.starts_with("#[")
                || before.starts_with("//")
                || (!before.is_empty()
                    && !before.ends_with([';', '{', '}'])
                    && first >= 2
                    && lines[..first - 1]
                        .iter()
                        .rev()
                        .take(6)
                        .any(|line| line.trim_start().starts_with("#[")));
            if !attribute_line {
                break;
            }
            first -= 1;
        }
        let said: String = lines[first..index]
            .iter()
            .map(|line| line.trim())
            .filter(|line| !line.starts_with("//"))
            .collect::<Vec<_>>()
            .join(" ");
        // `#[path = "x.rs"]`, and `#[cfg_attr(unix, path = "x.rs")]`
        // where its `cfg` holds; the files of those where it does not
        // are another system's.
        let mut path = said
            .split("#[path")
            .nth(1)
            .and_then(|rest| rest.split('"').nth(1))
            .map(str::to_string);
        for rest in said.split("#[cfg_attr(").skip(1) {
            let Some(close) = closing_paren(rest) else {
                continue;
            };
            let parts = split_commas(&rest[..close]);
            let Some((predicate, said)) = parts.split_first() else {
                continue;
            };
            let Some(named) = said.iter().find_map(|part| {
                let value = part.trim().strip_prefix("path")?.trim_start();
                value.strip_prefix('=')?.trim().split('"').nth(1)
            }) else {
                continue;
            };
            if cfg_holds(predicate) {
                path.get_or_insert_with(|| named.to_string());
            } else {
                found.left_files.push(named.to_string());
            }
        }
        if attributes_hold(&said, &said, said.len()) {
            held.insert(name);
            if let Some(path) = path {
                found.named.push((path, name.to_string()));
            }
        } else {
            not.push(name);
            found.left_files.extend(path);
        }
    }
    found.left_out = not
        .into_iter()
        .filter(|name| !held.contains(name))
        .map(str::to_string)
        .collect();
    found
}

/// Where the `(` that `text` follows closes: the byte of its `)`.
fn closing_paren(text: &str) -> Option<usize> {
    let mut deep = 1i32;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'(' => deep += 1,
            b')' => {
                deep -= 1;
                if deep == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

fn word_from(text: &str, at: usize) -> (&str, usize) {
    let at = skip(text, at);
    let bytes = text.as_bytes();
    let mut end = at;
    while end < bytes.len() && is_word(bytes[end]) {
        end += 1;
    }
    (&text[at..end], end)
}

fn skip(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    while at < bytes.len() && bytes[at].is_ascii_whitespace() {
        at += 1;
    }
    at
}

/// Where the item whose keyword is at `at` starts: before `pub`,
/// `pub(crate)`, `unsafe`, `async`, `const`, `extern "C"`.
fn item_start(blanked: &str, at: usize) -> usize {
    let mut start = at;
    loop {
        let before = blanked[..start].trim_end();
        let end = before.len();
        if before.ends_with(')') {
            // `pub(crate)`.
            if let Some(open) = before.rfind('(')
                && before[..open].trim_end().ends_with("pub")
            {
                start = before[..open].trim_end().len() - 3;
                continue;
            }
            return start;
        }
        let word_start = before
            .bytes()
            .rposition(|byte| !is_word(byte))
            .map_or(0, |at| at + 1);
        let word = &before[word_start..end];
        if matches!(
            word,
            "pub" | "unsafe" | "async" | "const" | "extern" | "default"
        ) {
            start = word_start;
            continue;
        }
        if before.ends_with('"') {
            // `extern "C"`, blanked.
            if let Some(open) = before[..end - 1].rfind('"') {
                start = open;
                continue;
            }
        }
        return start;
    }
}

/// Whether the attributes written before byte `at` (of an item) let
/// it be built where what is read is: no `cfg` that does not hold,
/// no `#[test]`.
fn attributes_hold(text: &str, blanked: &str, at: usize) -> bool {
    let mut end = blanked[..at].trim_end().len();
    while blanked[..end].ends_with(']') {
        // The `#[` this `]` closes.
        let bytes = blanked.as_bytes();
        let mut deep = 0i32;
        let mut open = None;
        for index in (0..end).rev() {
            match bytes[index] {
                b']' => deep += 1,
                b'[' => {
                    deep -= 1;
                    if deep == 0 {
                        open = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(open) = open else {
            return true;
        };
        if open == 0 || bytes[open - 1] != b'#' {
            return true;
        }
        // The text itself: what is in quotes counts (`target_os =
        // "windows"`).
        let attribute = text[open + 1..end - 1].trim();
        if attribute == "test" || attribute.starts_with("test]") {
            return false;
        }
        if let Some(inner) = attribute
            .strip_prefix("cfg")
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix('('))
            .and_then(|rest| rest.strip_suffix(')'))
            && !cfg_holds(inner)
        {
            return false;
        }
        end = blanked[..open - 1].trim_end().len();
    }
    true
}

// ---- What a crate comes to ----

/// A type, written out: of the crate (its module and name) or of
/// another crate (its whole name).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Ty {
    Own(String, String),
    Other(String),
}

/// One file of the crate as it is read.
struct RFile<'a> {
    file: &'a File,
    text: String,
    /// Whether each scope of `said` is at a module's level: the
    /// module's own, or braces a macro is handed there
    /// (`if_hyper! { pub use .. }`, `cfg_if!`).
    level: Vec<bool>,
    module: String,
    blanked: String,
    said: Said,
    /// Its inline modules: their bytes and module.
    mods: Vec<(Range<usize>, String)>,
    /// What is left out by a `cfg`.
    out: Vec<Range<usize>>,
    top: u32,
}

/// A function of the crate.
struct RFn {
    file: usize,
    function: usize,
    module: String,
    /// The type of the `impl` it is written in, and whether that is
    /// the type's own (no trait's).
    of: Option<(Ty, bool)>,
    /// Whether it is handed `self`.
    takes_self: bool,
    params: Vec<(String, String)>,
    ret: Option<String>,
    body: usize,
    place: u32,
    made: Option<u32>,
}

/// Names, each with its type as written: a struct's fields, what a
/// function is handed.
type Fields = Vec<(String, String)>;

/// What a function is handed, whether it is handed `self`, what it
/// gives back, and where its body starts.
type Signature = (Fields, bool, Option<String>, usize);

/// A name a function's body declares with `let`.
struct Let {
    name: String,
    at: usize,
    written: Option<String>,
    right: String,
}

/// What a value of a type's own is often called on, which a call by
/// name alone says nothing of.
const COMMON: &[&str] = &[
    "new",
    "default",
    "clone",
    "fmt",
    "from",
    "into",
    "try_from",
    "try_into",
    "drop",
    "next",
    "len",
    "is_empty",
    "get",
    "get_mut",
    "set",
    "insert",
    "remove",
    "push",
    "pop",
    "read",
    "write",
    "flush",
    "close",
    "as_ref",
    "as_mut",
    "deref",
    "deref_mut",
    "borrow",
    "eq",
    "cmp",
    "partial_cmp",
    "hash",
    "poll",
    "poll_next",
    "call",
    "build",
    "with",
    "take",
    "replace",
    "contains",
    "iter",
    "send",
    "recv",
    "lock",
    "run",
    "start",
    "finish",
    "update",
    "reset",
    "parse",
    "to_string",
    "as_str",
    "as_bytes",
    "into_inner",
    "inner",
    "load",
    "store",
];

/// Wrappers whose first argument is what a value is, as far as its
/// methods go.
const WRAPPERS: &[&str] = &[
    "Result",
    "Option",
    "Box",
    "Arc",
    "Rc",
    "RefCell",
    "Cell",
    "Mutex",
    "RwLock",
    "Pin",
    "Poll",
    "MutexGuard",
    "Ready",
    "Weak",
];

const MOST_DEEP: usize = 8;

/// The most things a name brought in by globs is taken to be.
const MOST_GLOBBED: usize = 4;

/// What every module has without a `use`: never a glob's.
const PRELUDE: &[&str] = &[
    "Some",
    "None",
    "Ok",
    "Err",
    "Box",
    "Vec",
    "String",
    "Option",
    "Result",
    "Default",
    "drop",
    "Into",
    "From",
    "Iterator",
    "ToString",
    "Clone",
    "Copy",
    "Send",
    "Sync",
    "Sized",
    "Fn",
    "FnMut",
    "FnOnce",
    "AsRef",
    "AsMut",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "ToOwned",
    "IntoIterator",
    "Extend",
    "TryFrom",
    "TryInto",
];

struct Crate<'a> {
    name: &'a str,
    crates: &'a BTreeMap<String, String>,
    files: Vec<RFile<'a>>,
    fns: Vec<RFn>,
    /// The fields of each struct: by its module and name.
    fields: HashMap<(String, String), (usize, usize, Fields)>,
    /// The crate's types: by module and name.
    types: HashSet<(String, String)>,
    /// Each method by its type and name.
    methods: HashMap<(Ty, String), Vec<usize>>,
    by_method: HashMap<String, Vec<usize>>,
    /// Each function's real place, of a place that is it as made.
    real: HashMap<u32, u32>,
    lets: RefCell<HashMap<usize, std::rc::Rc<Vec<Let>>>>,
    let_types: RefCell<HashMap<(usize, usize), Option<Ty>>>,
}

impl Crate<'_> {
    /// The module byte `at` of file `file` is in.
    fn module_at(&self, file: usize, at: usize) -> &str {
        let read = &self.files[file];
        read.mods
            .iter()
            .filter(|(bytes, _)| bytes.start <= at && at < bytes.end)
            .max_by_key(|(bytes, _)| bytes.start)
            .map_or(read.module.as_str(), |(_, module)| module.as_str())
    }

    /// The type of the `impl` byte `at` of file `file` is in.
    fn self_at(&self, file: usize, at: usize) -> Option<Ty> {
        let read = &self.files[file];
        let space = read
            .file
            .facts
            .layout
            .spaces
            .iter()
            .filter(|space| {
                space.kind == SpaceKind::Type && space.bytes.start <= at && at < space.bytes.end
            })
            .max_by_key(|space| space.bytes.start)?;
        let header = impl_type(&read.blanked, space.bytes.start)?;
        self.path_type(file, space.bytes.start, &header)
    }

    /// `names`, written at byte `at` of file `file`, written out from
    /// its crate: each thing it may be.
    fn written_out(
        &self,
        file: usize,
        at: usize,
        names: &[String],
        deep: usize,
    ) -> Vec<Vec<String>> {
        if deep > 4 || names.is_empty() {
            return Vec::new();
        }
        let module = self.module_at(file, at);
        let first = names[0].as_str();
        let join = |start: Vec<String>, rest: &[String]| {
            let mut all = start;
            all.extend_from_slice(rest);
            all
        };
        let split = |module: &str| module.split('.').map(str::to_string).collect::<Vec<_>>();
        match first {
            "" => return vec![self.crate_named(&names[1..])],
            "crate" => return vec![join(vec![self.name.to_string()], &names[1..])],
            "self" => return vec![join(split(module), &names[1..])],
            "super" => {
                let mut start = split(module);
                let mut rest = names;
                while rest.first().is_some_and(|name| name == "super") {
                    start.pop();
                    rest = &rest[1..];
                }
                return vec![join(start, rest)];
            }
            "Self" => {
                return match self.self_at(file, at) {
                    Some(Ty::Own(module, name)) => {
                        vec![join(join(split(&module), &[name]), &names[1..])]
                    }
                    Some(Ty::Other(whole)) => vec![join(split(&whole), &names[1..])],
                    None => Vec::new(),
                };
            }
            _ => {}
        }
        let said = &self.files[file].said;
        match said.bound(first, at, true) {
            Bound::Own => vec![join(split(module), names)],
            Bound::Brought(brought, _) => {
                let mut all = Vec::new();
                for one in brought {
                    let mut longer = one.full.clone();
                    longer.extend_from_slice(&names[1..]);
                    all.extend(self.written_out(file, one.at, &longer, deep + 1));
                }
                all
            }
            Bound::Globs(globs) => {
                if names.len() > 1 && (self.crates.contains_key(first) || RUNTIME.contains(&first))
                {
                    return vec![self.crate_named(names)];
                }
                if names.len() == 1 && PRELUDE.contains(&first) {
                    return Vec::new();
                }
                let mut all: Vec<Vec<String>> = Vec::new();
                for (glob, glob_at, _) in globs {
                    let mut longer = glob.clone();
                    longer.extend_from_slice(names);
                    for found in self.written_out(file, glob_at, &longer, deep + 1) {
                        if !all.contains(&found) {
                            all.push(found);
                        }
                    }
                }
                all.truncate(MOST_GLOBBED);
                all
            }
        }
    }

    /// `names`, which start at a crate, with the crate as it is read.
    fn crate_named(&self, names: &[String]) -> Vec<String> {
        let mut all = names.to_vec();
        if let Some(first) = all.first_mut()
            && let Some(lib) = self.crates.get(first.as_str())
        {
            first.clone_from(lib);
        }
        all
    }

    /// The type a path written in file `file` at `at` names.
    fn path_type(&self, file: usize, at: usize, written: &str) -> Option<Ty> {
        let names: Vec<String> = type_path(written)?;
        if names.len() == 1 && names[0] == "Self" {
            return self.self_at(file, at);
        }
        for whole in self.written_out(file, at, &names, 0) {
            let Some(first) = whole.first() else {
                continue;
            };
            if first == self.name {
                if let Some(ty) = self.own_type(&whole.join(".")) {
                    return Some(ty);
                }
            } else if self.crates.values().any(|one| one == first) {
                return Some(Ty::Other(whole.join(".")));
            }
        }
        None
    }

    /// The crate's type `whole` names, written out.
    fn own_type(&self, whole: &str) -> Option<Ty> {
        let (module, name) = whole.rsplit_once('.')?;
        if self.types.contains(&(module.to_string(), name.to_string())) {
            return Some(Ty::Own(module.to_string(), name.to_string()));
        }
        None
    }

    /// What a type written in file `file` at `at` is, through the
    /// wrappers that hold one value.
    fn ty(&self, file: usize, at: usize, written: &str) -> Option<Ty> {
        let written = unwrapped(written)?;
        self.path_type(file, at, &written)
    }

    fn lets(&self, func: usize) -> std::rc::Rc<Vec<Let>> {
        if let Some(found) = self.lets.borrow().get(&func) {
            return found.clone();
        }
        let found = &self.fns[func];
        let read = &self.files[found.file];
        let function = &read.file.facts.functions[found.function];
        let to = function.bytes.end.min(read.blanked.len());
        let made = std::rc::Rc::new(if found.body < to {
            lets(&read.blanked, found.body, to)
        } else {
            Vec::new()
        });
        self.lets.borrow_mut().insert(func, made.clone());
        made
    }

    /// The type of `name`, written at `at` in function `func`.
    fn local(&self, func: usize, name: &str, at: usize, deep: usize) -> Option<Ty> {
        let found = &self.fns[func];
        if name == "self" {
            return found.of.as_ref().map(|(ty, _)| ty.clone());
        }
        let lets = self.lets(func);
        if let Some(index) = lets
            .iter()
            .enumerate()
            .filter(|(_, one)| one.name == name && one.at < at)
            .map(|(index, _)| index)
            .next_back()
        {
            if let Some(known) = self.let_types.borrow().get(&(func, index)) {
                return known.clone();
            }
            self.let_types.borrow_mut().insert((func, index), None);
            let one = &lets[index];
            let ty = match &one.written {
                Some(written) => self.ty(found.file, one.at, written),
                None => self.expression(func, &one.right, one.at, deep + 1),
            };
            self.let_types
                .borrow_mut()
                .insert((func, index), ty.clone());
            return ty;
        }
        if let Some((_, written)) = found.params.iter().find(|(param, _)| param == name) {
            return self.ty(found.file, found.body, written);
        }
        None
    }

    /// What `expression`, in function `func` at `at`, gives.
    fn expression(&self, func: usize, expression: &str, at: usize, deep: usize) -> Option<Ty> {
        if deep > MOST_DEEP {
            return None;
        }
        let expression = expression.trim().trim_start_matches('&').trim();
        let expression = expression.strip_prefix("mut ").unwrap_or(expression);
        // `Type { .. }`.
        if let Some(open) = expression.find('{')
            && !expression[..open].contains(['(', '.', '='])
            && !expression[..open].trim().is_empty()
        {
            return self.ty(self.fns[func].file, at, expression[..open].trim());
        }
        let parts = rust_parts(expression)?;
        self.chain(func, &parts, at, deep + 1)
    }

    /// What a chain gives.
    fn chain(&self, func: usize, parts: &[RPart], at: usize, deep: usize) -> Option<Ty> {
        let first = parts.first()?;
        let file = self.fns[func].file;
        let mut ty = if first.path.len() == 1 && !first.call {
            self.local(func, &first.path[0], at, deep)
        } else if first.call {
            // `Arc::new(x)` is what it holds.
            let last = first.path.last()?;
            if first.path.len() == 2
                && WRAPPERS.contains(&first.path[0].as_str())
                && matches!(last.as_str(), "new" | "pin" | "from")
            {
                first
                    .argument
                    .as_ref()
                    .and_then(|argument| self.expression(func, argument, at, deep + 1))
            } else {
                self.path_result(file, at, &first.path)
            }
        } else {
            None
        };
        for part in &parts[1..] {
            let current = ty;
            let name = part.path.last()?;
            ty = if part.call && name == "parse" && part.generic.is_some() {
                // `s.parse::<Config>()` gives a `Config`.
                part.generic
                    .as_ref()
                    .and_then(|generic| self.ty(file, at, generic))
            } else if part.call {
                let current = current?;
                match self.method(&current, name).first() {
                    Some(found) => self.result(*found),
                    // A method of a wrapper or of std: the same value.
                    None if matches!(
                        name.as_str(),
                        "unwrap"
                            | "expect"
                            | "clone"
                            | "lock"
                            | "read"
                            | "write"
                            | "borrow"
                            | "borrow_mut"
                            | "as_ref"
                            | "as_mut"
                            | "to_owned"
                            | "unwrap_or_default"
                    ) =>
                    {
                        Some(current)
                    }
                    None => None,
                }
            } else {
                self.field(&current?, name)
            };
        }
        ty
    }

    /// What the function a path called names gives back.
    fn path_result(&self, file: usize, at: usize, path: &[String]) -> Option<Ty> {
        for whole in self.written_out(file, at, path, 0) {
            if whole.first().map(String::as_str) != Some(self.name) {
                continue;
            }
            if let Some(found) = self.function(&whole.join(".")) {
                return self.result(found);
            }
        }
        None
    }

    /// The function of the crate `whole` names.
    fn function(&self, whole: &str) -> Option<usize> {
        let (before, name) = whole.rsplit_once('.')?;
        if let Some(ty) = self.own_type(before)
            && let Some(found) = self.method(&ty, name).first()
        {
            return Some(*found);
        }
        self.fns.iter().position(|one| {
            one.of.is_none()
                && one.module == before
                && self.files[one.file].file.facts.functions[one.function].name == name
        })
    }

    fn result(&self, func: usize) -> Option<Ty> {
        let found = &self.fns[func];
        let written = found.ret.as_ref()?;
        if written.trim() == "Self" || unwrapped(written).as_deref() == Some("Self") {
            return found.of.as_ref().map(|(ty, _)| ty.clone());
        }
        self.ty(found.file, found.body, written)
    }

    fn method(&self, ty: &Ty, name: &str) -> Vec<usize> {
        self.methods
            .get(&(ty.clone(), name.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    fn field(&self, ty: &Ty, name: &str) -> Option<Ty> {
        let Ty::Own(module, type_name) = ty else {
            return None;
        };
        let (file, at, fields) = self.fields.get(&(module.clone(), type_name.clone()))?;
        let (_, written) = fields.iter().find(|(field, _)| field == name)?;
        // Written out where the struct is.
        self.ty(*file, *at, written)
    }
}

/// The type an `impl` written at `at` of `blanked` is of, as written:
/// `Client` of `impl<T> Trait for Client<T>`.
fn impl_type(blanked: &str, at: usize) -> Option<String> {
    let open = at + blanked[at..].find('{')?;
    let mut header = blanked[at..open].trim();
    header = header
        .strip_prefix("unsafe")
        .map_or(header, str::trim_start);
    header = header.strip_prefix("impl")?.trim_start();
    if header.starts_with('<') {
        let close = angle_close(header, 0)?;
        header = header[close..].trim_start();
    }
    if let Some((_, after)) = split_for(header) {
        header = after;
    }
    let header = header.split(" where").next().unwrap_or(header).trim();
    Some(header.to_string())
}

/// Whether an `impl` written at `at` is the type's own, and no trait's.
fn inherent(blanked: &str, at: usize) -> bool {
    let Some(open) = blanked[at..].find('{') else {
        return false;
    };
    split_for(&blanked[at..at + open]).is_none()
}

/// `Trait for Type`, apart.
fn split_for(header: &str) -> Option<(&str, &str)> {
    let bytes = header.as_bytes();
    let mut deep = 0i32;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'<' | b'(' | b'[' => deep += 1,
            b'>' if at > 0 && bytes[at - 1] != b'-' => deep -= 1,
            b')' | b']' => deep -= 1,
            b'f' if deep == 0
                && header[at..].starts_with("for ")
                && (at == 0 || !is_word(bytes[at - 1])) =>
            {
                // `for<'a>` is a bound's.
                return Some((header[..at].trim(), header[at + 4..].trim()));
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// Where the `<` at `open` of `text` closes: the byte after it.
fn angle_close(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut deep = 0i32;
    for (at, byte) in bytes.iter().enumerate().skip(open) {
        match byte {
            b'<' => deep += 1,
            b'>' if at > 0 && bytes[at - 1] != b'-' => {
                deep -= 1;
                if deep == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// `text` split at each comma outside brackets of any kind.
fn split_rust(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let (mut deep, mut from) = (0i32, 0);
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'(' | b'[' | b'{' | b'<' => deep += 1,
            b'>' if at > 0 && bytes[at - 1] != b'-' => deep -= 1,
            b')' | b']' | b'}' => deep -= 1,
            b',' if deep == 0 => {
                parts.push(&text[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect()
}

/// A type as written, with what holds one value of another taken
/// off: `Result<Arc<Client>, Error>` is `Client`. None for a
/// reference to a trait (`impl Read`, `dyn Read`), a tuple, a slice.
fn unwrapped(written: &str) -> Option<String> {
    let mut written = written.trim();
    for _ in 0..MOST_DEEP {
        written = written.trim_start_matches('&').trim_start();
        if written.starts_with('\'') {
            written = written
                .split_once(char::is_whitespace)
                .map_or("", |(_, rest)| rest)
                .trim_start();
        }
        written = written.strip_prefix("mut ").unwrap_or(written).trim_start();
        if written.starts_with("impl ")
            || written.starts_with("dyn ")
            || written.starts_with(['(', '['])
        {
            return None;
        }
        let Some(open) = written.find('<') else {
            break;
        };
        let head = written[..open].trim();
        let last = head.rsplit("::").next().unwrap_or(head);
        // `io::Result<T>`, `RedisResult<T>`: a `Result` named again.
        if !WRAPPERS.contains(&last) && !last.ends_with("Result") {
            return Some(head.to_string());
        }
        let close = angle_close(written, open)?;
        let inner = &written[open + 1..close - 1];
        written = split_rust(inner).first().copied()?.trim();
    }
    let written = written.trim();
    (!written.is_empty()).then(|| written.to_string())
}

/// The names of a type's path as written: `crate::a::Client`.
fn type_path(written: &str) -> Option<Vec<String>> {
    let plain = written.split('<').next().unwrap_or(written).trim();
    let names: Vec<String> = plain
        .split("::")
        .map(|name| name.trim().to_string())
        .collect();
    (names.iter().enumerate().all(|(index, name)| {
        (index == 0 && name.is_empty()) || (!name.is_empty() && name.bytes().all(is_word))
    }))
    .then_some(names)
}

/// One part of a chain of what is called: a path (`Client::builder`)
/// or a name (`get`), and whether it is called, with what it is
/// handed first.
#[derive(Clone, Debug)]
struct RPart {
    path: Vec<String>,
    call: bool,
    argument: Option<String>,
    /// What a turbofish says: `Config` of `parse::<Config>()`.
    generic: Option<String>,
}

/// The parts of `chain` (Rust), or None where it is not paths, calls,
/// `?` and `.await` alone.
fn rust_parts(chain: &str) -> Option<Vec<RPart>> {
    let text = blank(chain, true);
    let bytes = text.as_bytes();
    let mut parts: Vec<RPart> = Vec::new();
    let mut at = skip(&text, 0);
    let mut first = true;
    loop {
        // A path: names apart by `::`, a turbofish left out.
        let mut path = Vec::new();
        let mut generic = None;
        loop {
            at = skip(&text, at);
            if bytes.get(at) == Some(&b'<') {
                at = angle_close(&text, at)?;
                at = skip(&text, at);
            }
            let (name, end) = word_from(&text, at);
            if name.is_empty() {
                return None;
            }
            path.push(name.to_string());
            at = skip(&text, end);
            if text[at..].starts_with("::") && first {
                at += 2;
                continue;
            }
            if text[at..].starts_with("::<") {
                let close = angle_close(&text, at + 2)?;
                generic = Some(chain[at + 3..close - 1].trim().to_string());
                at = skip(&text, close);
            }
            break;
        }
        if bytes.get(at) == Some(&b'!') {
            return None;
        }
        let mut part = RPart {
            path,
            call: false,
            argument: None,
            generic,
        };
        loop {
            match bytes.get(at) {
                Some(b'(') => {
                    let close = closing(&text, at)?;
                    if part.call {
                        // What a call gives, called: not followed.
                        return None;
                    }
                    part.call = true;
                    let inside = &chain[at + 1..close - 1];
                    part.argument = split_rust(inside).first().map(|one| one.trim().to_string());
                    at = skip(&text, close);
                }
                Some(b'?') => at = skip(&text, at + 1),
                Some(b'[') => {
                    let close = closing(&text, at)?;
                    part.path.push(String::new());
                    at = skip(&text, close);
                }
                _ => break,
            }
        }
        let awaited = part.path.len() == 1 && part.path[0] == "await" && !first;
        if !awaited {
            parts.push(part);
        }
        first = false;
        match bytes.get(at) {
            None => return Some(parts),
            Some(b'.') => at += 1,
            Some(_) => return None,
        }
    }
}

/// What `blanked`, from `from` to `to`, declares with `let`.
fn lets(blanked: &str, from: usize, to: usize) -> Vec<Let> {
    let body = &blanked[from..to];
    let bytes = body.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(hit) = body[at..].find("let ") {
        let here = at + hit;
        at = here + 4;
        if here > 0 && is_word(bytes[here - 1]) {
            continue;
        }
        let mut rest = body[here + 4..].trim_start();
        rest = rest.strip_prefix("mut ").map_or(rest, str::trim_start);
        // `Some(x)`, `Ok(x)` of `if let`: the value inside.
        for wrapper in ["Some(", "Ok("] {
            if let Some(inner) = rest.strip_prefix(wrapper) {
                rest = inner.trim_start();
            }
        }
        let (name, end) = word_from(rest, 0);
        if name.is_empty() || name == "_" {
            continue;
        }
        let after = rest[end..]
            .trim_start()
            .trim_start_matches(')')
            .trim_start();
        let (written, right) = if let Some(typed) = after.strip_prefix(':') {
            let stop = typed.find(['=', ';']).unwrap_or(typed.len());
            (
                Some(typed[..stop].trim().to_string()),
                typed[stop..].strip_prefix('='),
            )
        } else {
            (None, after.strip_prefix('='))
        };
        let right = right.map_or(String::new(), value_of);
        found.push(Let {
            name: name.to_string(),
            at: from + here,
            written,
            right,
        });
    }
    found
}

/// The value a `let` is given, from the text after its `=`: up to
/// its `;`, or the block of an `if let` (a `{` that follows no type's
/// name).
fn value_of(right: &str) -> String {
    let bytes = right.as_bytes();
    let mut deep = 0i32;
    let mut end = 0;
    while end < bytes.len() {
        match bytes[end] {
            b'{' if deep == 0 => {
                let before = right[..end].trim_end();
                let last = before
                    .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
                    .unwrap_or("");
                if !last.starts_with(|c: char| c.is_ascii_uppercase()) {
                    break;
                }
                deep += 1;
            }
            b'(' | b'[' | b'{' => deep += 1,
            b')' | b']' | b'}' => {
                deep -= 1;
                if deep < 0 {
                    break;
                }
            }
            b';' if deep == 0 => break,
            _ => {}
        }
        end += 1;
    }
    right[..end].trim().to_string()
}

/// What a function written at `at` of `blanked` is handed (names and
/// types as written), whether it is handed `self`, what it gives
/// back, and where its body starts.
fn rust_signature(blanked: &str, at: usize) -> Option<Signature> {
    let start = at + blanked[at..].find("fn")?;
    let (_, end) = word_from(blanked, start + 2);
    let mut here = skip(blanked, end);
    if blanked.as_bytes().get(here) == Some(&b'<') {
        here = skip(blanked, angle_close(blanked, here)?);
    }
    if blanked.as_bytes().get(here) != Some(&b'(') {
        return None;
    }
    let close = closing(blanked, here)?;
    let mut params = Vec::new();
    let mut takes_self = false;
    for param in split_rust(&blanked[here + 1..close - 1]) {
        let param = param.trim();
        let plain = param.trim_start_matches('&').trim_start();
        let plain = if plain.starts_with('\'') {
            plain.split_once(' ').map_or(plain, |(_, rest)| rest)
        } else {
            plain
        };
        let plain = plain.strip_prefix("mut ").unwrap_or(plain).trim_start();
        if plain == "self" || plain.starts_with("self:") || plain.starts_with("self ") {
            takes_self = true;
            continue;
        }
        if let Some((name, written)) = param.split_once(':') {
            let name = name.trim().trim_start_matches("mut ").trim();
            if name.bytes().all(is_word) {
                params.push((name.to_string(), written.trim().to_string()));
            }
        }
    }
    let after = blanked[close..].trim_start();
    let body = close
        + blanked[close..]
            .find(['{', ';'])
            .unwrap_or(blanked.len() - close);
    let ret = after.strip_prefix("->").map(|ret| {
        let stop = ret.find('{').unwrap_or(ret.len());
        let stop = ret[..stop].find(" where").unwrap_or(stop);
        let stop = ret[..stop].find(';').unwrap_or(stop);
        ret[..stop].trim().to_string()
    });
    Some((params, takes_self, ret, body))
}

/// The declarations of `blanked` that are items of a module: their
/// kind, name, and bytes. A struct's fields too.
struct Item {
    kind: &'static str,
    name: String,
    at: usize,
    /// For a struct, its fields; for a `type`, what it is.
    fields: Vec<(String, String)>,
    alias: Option<String>,
}

fn items(text: &str, blanked: &str, said: &Said, level: &[bool]) -> Vec<Item> {
    let bytes = blanked.as_bytes();
    let mut found = Vec::new();
    for kind in ["struct", "enum", "union", "trait", "type"] {
        let mut at = 0;
        let lead = format!("{kind} ");
        while let Some(hit) = blanked[at..].find(&lead) {
            let here = at + hit;
            at = here + lead.len();
            if here > 0
                && (is_word(bytes[here - 1]) || bytes[here - 1] == b'.' || bytes[here - 1] == b':')
            {
                continue;
            }
            let scope = said.around(here);
            if !level[scope] {
                continue;
            }
            let (name, end) = word_from(blanked, here + lead.len());
            if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                continue;
            }
            if !attributes_hold(text, blanked, item_start(blanked, here)) {
                continue;
            }
            let mut item = Item {
                kind: match kind {
                    "struct" => "struct",
                    "enum" => "enum",
                    "union" => "union",
                    "trait" => "trait",
                    _ => "type",
                },
                name: name.to_string(),
                at: here,
                fields: Vec::new(),
                alias: None,
            };
            let mut rest = skip(blanked, end);
            if bytes.get(rest) == Some(&b'<') {
                rest = angle_close(blanked, rest).map_or(rest, |close| skip(blanked, close));
            }
            if kind == "type" {
                if let Some(equals) = blanked[rest..].strip_prefix('=') {
                    let stop = equals.find(';').unwrap_or(equals.len());
                    item.alias = Some(equals[..stop].trim().to_string());
                }
            } else if kind == "struct" {
                let header_end = blanked[rest..]
                    .find(['{', '(', ';'])
                    .map(|stop| rest + stop);
                if let Some(open) = header_end
                    && let Some(close) = closing(blanked, open)
                    && bytes[open] != b';'
                {
                    let inside = &blanked[open + 1..close - 1];
                    for (index, field) in split_rust(inside).into_iter().enumerate() {
                        let field = field.trim();
                        let field = field
                            .rsplit_once(']')
                            .filter(|_| field.starts_with('#'))
                            .map_or(field, |(_, rest)| rest)
                            .trim();
                        let field = field.strip_prefix("pub").map_or(field, |rest| {
                            let rest = rest.trim_start();
                            if rest.starts_with('(') {
                                rest.find(')').map_or(rest, |close| &rest[close + 1..])
                            } else {
                                rest
                            }
                        });
                        if bytes[open] == b'(' {
                            item.fields
                                .push((index.to_string(), field.trim().to_string()));
                        } else if let Some((name, written)) = field.split_once(':') {
                            item.fields
                                .push((name.trim().to_string(), written.trim().to_string()));
                        }
                    }
                }
            }
            found.push(item);
        }
    }
    found
}

/// Whether each scope of `said` is at a module's level: the module's
/// own braces, or braces a macro is handed there (`if_hyper! { .. }`),
/// and in those, a branch of `cfg_if!` whose `cfg` holds.
fn module_level(text: &str, blanked: &str, said: &Said) -> Vec<bool> {
    let mut level = vec![false; said.scopes.len()];
    for (index, scope) in said.scopes.iter().enumerate() {
        if scope.module {
            level[index] = true;
            continue;
        }
        let Some(parent) = scope.parent.filter(|parent| level[*parent]) else {
            continue;
        };
        let start = scope.bytes.start.min(blanked.len());
        let before = blanked[..start].trim_end();
        level[index] = if before.ends_with('!') {
            true
        } else if said.scopes[parent].module {
            false
        } else if before.ends_with(']') {
            attributes_hold(text, blanked, start)
        } else {
            before.ends_with("else")
        };
    }
    level
}

/// What `extern "C"` blocks of `text` declare: each function's name
/// and where it is.
fn externs(text: &str, blanked: &str) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(hit) = text[at..].find("extern \"") {
        let here = at + hit;
        at = here + 8;
        let Some(open) = blanked[here..]
            .find(['{', ';', '('])
            .map(|stop| here + stop)
        else {
            continue;
        };
        if blanked.as_bytes()[open] != b'{' || blanked[here..open].contains("fn ") {
            continue;
        }
        let Some(close) = closing(blanked, open) else {
            continue;
        };
        if !attributes_hold(text, blanked, item_start(blanked, here)) {
            at = close;
            continue;
        }
        let inside = &blanked[open..close];
        let mut from = 0;
        while let Some(hit) = inside[from..].find("fn ") {
            let fn_at = from + hit;
            from = fn_at + 3;
            let (name, _) = word_from(inside, fn_at + 3);
            if !name.is_empty() {
                found.push((name.to_string(), open + fn_at));
            }
        }
        at = close;
    }
    found
}

/// Reads the files of the crate `name` into what it comes to.
#[allow(clippy::too_many_lines)]
fn read_crate(
    name: &str,
    sources: &Sources,
    files: &[Arc<File>],
    doors: &[crate::Door],
    bounds: &PackageBounds,
    crates: &BTreeMap<String, String>,
) -> PackageRead {
    let mut read = PackageRead {
        cut: sources.cut.clone(),
        natives: sources.natives.clone(),
        ..PackageRead::default()
    };
    // Crates that are all a door of the table's (`libc`, `rusqlite`)
    // are not read: their calls are the table's sites.
    let door_crates: BTreeSet<String> = doors
        .iter()
        .map(|door| door.module.as_str())
        .filter(|module| !module.is_empty() && !module.contains("::"))
        .chain(RUNTIME.iter().copied())
        .map(str::to_string)
        .collect();
    let by_path: HashMap<&str, &File> = files
        .iter()
        .map(|file| (file.path.as_str(), file.as_ref()))
        .collect();
    let mut krate = Crate {
        name,
        crates,
        files: Vec::new(),
        fns: Vec::new(),
        fields: HashMap::new(),
        types: HashSet::new(),
        methods: HashMap::new(),
        by_method: HashMap::new(),
        real: HashMap::new(),
        lets: RefCell::default(),
        let_types: RefCell::default(),
    };
    let mut reaches: BTreeSet<String> = BTreeSet::new();
    let mut imports: BTreeSet<String> = BTreeSet::new();
    let mut all_items: Vec<(usize, Item)> = Vec::new();
    let mut natives: Vec<(String, String)> = Vec::new();
    for source in &sources.files {
        let Some(file) = by_path.get(source.path.as_str()).copied() else {
            continue;
        };
        read.files += 1;
        // A file with no function and no call keeps no text.
        let owned: String = if file.facts.text.is_empty() {
            fs::read_to_string(&source.file).unwrap_or_default()
        } else {
            file.facts.text.to_string()
        };
        read.bytes += owned.len() as u64;
        let text: &str = &owned;
        let blanked = blank(text, true);
        let said = file
            .facts
            .layout
            .said
            .clone()
            .unwrap_or_else(|| Said::new(text));
        let index = krate.files.len();
        // Its inline modules, and what a `cfg` leaves out.
        let mut mods: Vec<(Range<usize>, String)> = Vec::new();
        let mut out: Vec<Range<usize>> = Vec::new();
        for space in &file.facts.layout.spaces {
            if !attributes_hold(text, &blanked, item_start(&blanked, space.bytes.start)) {
                out.push(space.bytes.clone());
                continue;
            }
            if space.kind == SpaceKind::Module {
                let outer = mods
                    .iter()
                    .filter(|(bytes, _)| {
                        bytes.start <= space.bytes.start && space.bytes.end <= bytes.end
                    })
                    .max_by_key(|(bytes, _)| bytes.start)
                    .map_or(source.module.clone(), |(_, module)| module.clone());
                mods.push((space.bytes.clone(), format!("{outer}.{}", space.name)));
            }
        }
        for function in &file.facts.functions {
            if !attributes_hold(text, &blanked, item_start(&blanked, function.bytes.start)) {
                out.push(function.bytes.clone());
            }
        }
        let level = module_level(text, &blanked, &said);
        let top = read.places.len() as u32;
        let key = format!("{}#{}", source.module, source.path);
        read.places.push(PlaceRead {
            module: key.clone(),
            ..PlaceRead::default()
        });
        read.modules.insert(
            key,
            ModuleRead {
                file: source.path.clone(),
                ..ModuleRead::default()
            },
        );
        for module in std::iter::once(source.module.clone())
            .chain(mods.iter().map(|(_, module)| module.clone()))
        {
            read.modules.entry(module).or_insert_with(|| ModuleRead {
                file: source.path.clone(),
                ..ModuleRead::default()
            });
        }
        for (extern_name, at) in externs(text, &blanked) {
            if out.iter().any(|bytes| bytes.start <= at && at < bytes.end) {
                continue;
            }
            let module = mods
                .iter()
                .filter(|(bytes, _)| bytes.start <= at && at < bytes.end)
                .max_by_key(|(bytes, _)| bytes.start)
                .map_or(source.module.clone(), |(_, module)| module.clone());
            natives.push((module, extern_name));
        }
        for item in items(text, &blanked, &said, &level) {
            all_items.push((index, item));
        }
        krate.files.push(RFile {
            file,
            text: owned.clone(),
            level,
            module: source.module.clone(),
            blanked,
            said,
            mods,
            out,
            top,
        });
    }
    // Its types, and the names its modules bind.
    for (file, item) in &all_items {
        let module = krate.module_at(*file, item.at).to_string();
        if item.kind == "type" {
            continue;
        }
        let class = read.classes.len() as u32;
        read.classes.push(ClassRead {
            module: module.clone(),
            name: item.name.clone(),
            ..ClassRead::default()
        });
        if let Some(found) = read.modules.get_mut(&module) {
            found
                .names
                .entry(item.name.clone())
                .or_insert(Binding::Class(class));
        }
        krate.types.insert((module.clone(), item.name.clone()));
        if item.kind == "struct" || item.kind == "enum" || item.kind == "union" {
            krate.fields.entry((module, item.name.clone())).or_insert((
                *file,
                item.at,
                item.fields.clone(),
            ));
        }
    }
    for (module, extern_name) in &natives {
        read.natives.push(format!("{module}.{extern_name}"));
    }
    // Its functions.
    let mut pending_methods: Vec<(usize, Option<String>, bool)> = Vec::new();
    for index in 0..krate.files.len() {
        let functions = &krate.files[index].file.facts.functions;
        for (at, function) in functions.iter().enumerate() {
            if function.name.is_empty() {
                continue;
            }
            let read_file = &krate.files[index];
            if read_file.out.iter().any(|bytes| {
                bytes.start <= function.bytes.start && function.bytes.start < bytes.end
            }) || !attributes_hold(
                &read_file.text,
                &read_file.blanked,
                item_start(&read_file.blanked, function.bytes.start),
            ) {
                continue;
            }
            let Some((params, takes_self, ret, body)) =
                rust_signature(&read_file.blanked, function.bytes.start)
            else {
                continue;
            };
            let module = krate.module_at(index, function.bytes.start).to_string();
            // The `impl` or trait it is written in.
            let space = read_file
                .file
                .facts
                .layout
                .spaces
                .iter()
                .filter(|space| {
                    space.kind == SpaceKind::Type
                        && space.bytes.start <= function.bytes.start
                        && function.bytes.start < space.bytes.end
                })
                .max_by_key(|space| space.bytes.start);
            let of = space.map(|space| {
                let own = read_file.blanked[space.bytes.start..]
                    .trim_start()
                    .starts_with("impl")
                    && inherent(&read_file.blanked, space.bytes.start);
                (space.bytes.start, own, space.name.clone())
            });
            let place = read.places.len() as u32;
            let shown = match &of {
                Some((_, _, type_name)) => format!("{type_name}::{}", function.name),
                None => function.name.clone(),
            };
            read.places.push(PlaceRead {
                module: read.places[krate.files[index].top as usize].module.clone(),
                name: shown,
                line: function.at.line,
                ..PlaceRead::default()
            });
            let func = krate.fns.len();
            krate.fns.push(RFn {
                file: index,
                function: at,
                module: module.clone(),
                of: None,
                takes_self,
                params,
                ret,
                body,
                place,
                made: None,
            });
            match of {
                Some((space_at, own, _)) => {
                    pending_methods.push((func, Some(space_at.to_string()), own))
                }
                None => {
                    if let Some(found) = read.modules.get_mut(&module) {
                        found
                            .names
                            .entry(function.name.clone())
                            .or_insert(Binding::Place(place));
                    }
                }
            }
        }
    }
    // What `use` brings in and `type` names: names of the module.
    for index in 0..krate.files.len() {
        let read_file = &krate.files[index];
        for (scope_at, scope) in read_file.said.scopes.iter().enumerate() {
            if !read_file.level[scope_at] {
                continue;
            }
            let module = krate.module_at(index, scope.bytes.start).to_string();
            let module = if scope.parent.is_none() {
                read_file.module.clone()
            } else {
                // The braces of a `mod name { }` are inside its space.
                module
            };
            // Only what a `pub use` hands on is a name of the module
            // from outside it; a path inside is written out by the
            // file's own `use`s.
            let public = |at: usize| {
                let blanked = &read_file.blanked;
                at <= blanked.len() && blanked[item_start(blanked, at)..at].contains("pub")
            };
            for brought in scope.brought.iter().filter(|one| public(one.at)) {
                let whole = krate.written_out(index, brought.at, &brought.full, 0);
                if let Some(first) = whole.into_iter().next()
                    && first.len() > 1
                {
                    let target = first.join(".");
                    if let Some(found) = read.modules.get_mut(&module)
                        && target != format!("{module}.{}", brought.local)
                    {
                        found
                            .names
                            .entry(brought.local.clone())
                            .or_insert(Binding::Name(target));
                    }
                }
            }
            for (glob, at) in scope.globs.iter().filter(|(_, at)| public(*at)) {
                for whole in krate.written_out(index, *at, glob, 0) {
                    let star = whole.join(".");
                    // Itself, or a module it is in: never a name it
                    // does not have already.
                    if module == star || module.starts_with(&format!("{star}.")) {
                        continue;
                    }
                    if let Some(found) = read.modules.get_mut(&module)
                        && !found.stars.contains(&star)
                    {
                        found.stars.push(star);
                    }
                }
            }
        }
    }
    for (file, item) in &all_items {
        if let Some(alias) = &item.alias
            && let Some(written) = unwrapped(alias)
            && let Some(names) = type_path(&written)
            && let Some(whole) = krate
                .written_out(*file, item.at, &names, 0)
                .into_iter()
                .next()
        {
            let module = krate.module_at(*file, item.at).to_string();
            if let Some(found) = read.modules.get_mut(&module) {
                found
                    .names
                    .entry(item.name.clone())
                    .or_insert(Binding::Name(whole.join(".")));
            }
        }
    }
    // Each method, now that types can be told.
    for (func, space_at, own) in pending_methods {
        let Some(space_at) = space_at.and_then(|at| at.parse::<usize>().ok()) else {
            continue;
        };
        let file = krate.fns[func].file;
        let ty = {
            let world = World {
                packages: BTreeMap::from([(name, &read)]),
                itself: None,
                steps: std::cell::Cell::default(),
            };
            let header = impl_type(&krate.files[file].blanked, space_at);
            header.and_then(|header| {
                let names = type_path(&unwrapped(&header).unwrap_or(header))?;
                krate
                    .written_out(file, space_at, &names, 0)
                    .into_iter()
                    .find_map(|whole| {
                        let joined = whole.join(".");
                        match world.resolve(&joined, 0) {
                            Target::Class(_, class) => {
                                let found = &read.classes[class as usize];
                                Some(Ty::Own(found.module.clone(), found.name.clone()))
                            }
                            _ if whole.first().is_some_and(|first| first != name) => {
                                Some(Ty::Other(joined))
                            }
                            _ => None,
                        }
                    })
            })
        };
        let Some(ty) = ty else {
            continue;
        };
        let function_name = krate.files[file].file.facts.functions[krate.fns[func].function]
            .name
            .clone();
        krate.fns[func].of = Some((ty.clone(), own));
        krate
            .methods
            .entry((ty.clone(), function_name.clone()))
            .or_default()
            .push(func);
        krate
            .by_method
            .entry(function_name.clone())
            .or_default()
            .push(func);
        if let Ty::Own(module, type_name) = &ty
            && let Some(class) = read
                .classes
                .iter()
                .position(|class| class.module == *module && class.name == *type_name)
        {
            read.classes[class]
                .methods
                .entry(function_name)
                .or_insert(krate.fns[func].place);
        }
    }
    // A function that gives back one of the crate's types is, called
    // from outside, all of the type too.
    for func in 0..krate.fns.len() {
        if krate.fns[func].takes_self {
            continue;
        }
        let Some(Ty::Own(module, type_name)) = krate.result(func) else {
            continue;
        };
        if !krate
            .fields
            .contains_key(&(module.clone(), type_name.clone()))
        {
            continue;
        }
        let at = &read.places[krate.fns[func].place as usize];
        let place = read.places.len() as u32;
        read.places.push(PlaceRead {
            module: at.module.clone(),
            name: at.name.clone(),
            line: at.line,
            ..PlaceRead::default()
        });
        krate.fns[func].made = Some(place);
        krate.real.insert(place, krate.fns[func].place);
        let function_name =
            &krate.files[krate.fns[func].file].file.facts.functions[krate.fns[func].function].name;
        match &krate.fns[func].of {
            Some((Ty::Own(of_module, of_name), _)) => {
                if let Some(class) = read
                    .classes
                    .iter()
                    .position(|class| class.module == *of_module && class.name == *of_name)
                {
                    read.classes[class]
                        .methods
                        .insert(function_name.clone(), place);
                }
            }
            Some(_) => {}
            None => {
                if let Some(found) = read.modules.get_mut(&krate.fns[func].module)
                    && found.names.get(function_name)
                        == Some(&Binding::Place(krate.fns[func].place))
                {
                    found
                        .names
                        .insert(function_name.clone(), Binding::Place(place));
                }
            }
        }
    }
    // The calls, and the sites.
    let mut edges: Vec<Edge> = Vec::new();
    let mut seeds: Vec<Seed> = Vec::new();
    let mut dropped = 0usize;
    let world = World {
        packages: BTreeMap::from([(name, &read)]),
        itself: None,
        steps: std::cell::Cell::default(),
    };
    // Macros of the crate's that call a path with the name they are
    // handed (`syscall!(socket(..))` is `libc::socket(..)`).
    let handing: HashMap<String, String> = krate
        .files
        .iter()
        .flat_map(|reading| handing_macros(&reading.text, &reading.blanked))
        .collect();
    let native_names: HashSet<String> = natives
        .iter()
        .map(|(module, extern_name)| format!("{module}.{extern_name}"))
        .collect();
    for (index, reading) in krate.files.iter().enumerate() {
        let facts = &reading.file.facts;
        let mut named: Vec<(usize, usize, usize)> = krate
            .fns
            .iter()
            .enumerate()
            .filter(|(_, one)| one.file == index)
            .map(|(func, one)| {
                let function = &facts.functions[one.function];
                (function.bytes.start, function.bytes.end, func)
            })
            .collect();
        named.sort_unstable();
        // The innermost named function a byte is in.
        let func_at = |at: usize| -> Option<usize> {
            let before = named.partition_point(|(start, _, _)| *start <= at);
            named[..before]
                .iter()
                .rev()
                .take(64)
                .find(|(_, end, _)| at < *end)
                .map(|(_, _, func)| *func)
        };
        let places_at = |at: usize| -> (Option<usize>, Vec<u32>) {
            match func_at(at) {
                Some(func) => {
                    let found = &krate.fns[func];
                    let mut places = vec![found.place];
                    places.extend(found.made);
                    (Some(func), places)
                }
                None => (None, vec![reading.top]),
            }
        };
        let left_out = |at: usize| {
            reading
                .out
                .iter()
                .any(|bytes| bytes.start <= at && at < bytes.end)
        };
        for (macro_name, path) in &handing {
            for (at, called) in macro_calls(&reading.blanked, macro_name) {
                if left_out(at) {
                    continue;
                }
                let line = line_of(&reading.text, at);
                for door in doors.iter().filter(|door| {
                    door.module == *path
                        && door.names.iter().any(|name| name == &called || name == "*")
                }) {
                    // A door that may be another effect is never sure.
                    if !door.unsure {
                        reaches.insert(door.effect.clone());
                    }
                    for place in places_at(at).1 {
                        seeds.push(Seed {
                            place,
                            what: door.effect.clone(),
                            certain: !door.unsure,
                            door: format!("{path}::{called} (in {macro_name}!)"),
                            line,
                            outside: false,
                            within: None,
                        });
                    }
                }
            }
        }
        // Where a door or a call is written, in the function it is in.
        let within_of = |func: Option<usize>, bytes: &std::ops::Range<usize>| -> Option<Within> {
            let func = func?;
            Some(Within {
                file: index as u32,
                bytes: bytes.clone(),
                scope: facts.functions[krate.fns[func].function].bytes.clone(),
            })
        };
        let mut own_doors: HashSet<(usize, usize)> = HashSet::new();
        for site in &facts.effects {
            if left_out(site.bytes.start) {
                continue;
            }
            if site.sure {
                reaches.insert(site.effect.clone());
            }
            if site.call && site.sure {
                own_doors.insert((site.bytes.start, site.bytes.end));
            }
            let door = if site.module.is_empty() {
                site.name.clone()
            } else {
                format!("{}::{}", site.module, site.name)
            };
            let (func, places) = places_at(site.bytes.start);
            let within = within_of(func, &site.bytes);
            for place in places {
                seeds.push(Seed {
                    place,
                    what: site.effect.clone(),
                    certain: site.sure,
                    door: door.clone(),
                    line: site.at.line,
                    outside: false,
                    within: within.clone(),
                });
            }
        }
        for call in &facts.calls {
            let at = call.bytes.start;
            if left_out(at) || own_doors.contains(&(call.bytes.start, call.bytes.end)) {
                continue;
            }
            let (func, from) = places_at(at);
            let line = call.at.line;
            let callee: String = call.callee.chars().filter(|c| !c.is_whitespace()).collect();
            let within = within_of(func, &call.bytes);
            let edge = |to: u32, how: StepHow, edges: &mut Vec<Edge>| {
                let to = krate.real.get(&to).copied().unwrap_or(to);
                for &from in &from {
                    if to != from {
                        edges.push(Edge {
                            from,
                            to,
                            line,
                            callee: callee.clone(),
                            how,
                            within: within.clone(),
                        });
                    }
                }
            };
            let seed = |what: String,
                        door: String,
                        outside: bool,
                        certain: bool,
                        seeds: &mut Vec<Seed>| {
                for &place in &from {
                    seeds.push(Seed {
                        place,
                        what: what.clone(),
                        certain,
                        door: door.clone(),
                        line,
                        outside,
                        within: within.clone(),
                    });
                }
            };
            let Some(parts) = rust_parts(&call.callee) else {
                continue;
            };
            if parts.len() == 1 {
                // A path: written out by the file's `use`s.
                let path = &parts[0].path;
                if path.iter().any(String::is_empty) {
                    continue;
                }
                // One bare name a function is handed is a value.
                if path.len() == 1
                    && let Some(func) = func
                    && (krate.fns[func]
                        .params
                        .iter()
                        .any(|(param, _)| *param == path[0])
                        || krate.lets(func).iter().any(|one| one.name == path[0]))
                {
                    continue;
                }
                let all = krate.written_out(index, at, path, 0);
                let how = if all.len() == 1 {
                    StepHow::Import
                } else {
                    StepHow::Name
                };
                for whole in all {
                    let Some(first) = whole.first() else {
                        continue;
                    };
                    let joined = whole.join(".");
                    if first == name {
                        if native_names.contains(&joined) {
                            seed(
                                "native".to_string(),
                                whole.join("::"),
                                false,
                                how.certain(),
                                &mut seeds,
                            );
                            continue;
                        }
                        match world.resolve(&joined, 0) {
                            Target::Place(_, place) => edge(place, how, &mut edges),
                            Target::Native(native) => {
                                seed(
                                    "native".to_string(),
                                    native,
                                    false,
                                    how.certain(),
                                    &mut seeds,
                                );
                            }
                            _ => {}
                        }
                    } else if RUNTIME.contains(&first.as_str()) || door_crates.contains(first) {
                        // The table's: its sites are the file's.
                    } else if whole.len() > 1 && krate.crates.values().any(|lib| lib == first) {
                        imports.insert(first.clone());
                        seed(joined, callee.clone(), true, how.certain(), &mut seeds);
                    }
                }
                continue;
            }
            // A method of a value: by its type, or by its name.
            let Some(method) = parts.last().and_then(|part| part.path.last()).cloned() else {
                continue;
            };
            if method.is_empty() {
                continue;
            }
            let ty = func.and_then(|func| krate.chain(func, &parts[..parts.len() - 1], at, 0));
            match ty {
                Some(Ty::Own(module, type_name)) => {
                    let found = krate.method(&Ty::Own(module.clone(), type_name.clone()), &method);
                    if found.is_empty() {
                        // A trait's: by name.
                        by_name(&krate, &method, func, bounds, &mut dropped, &mut |to| {
                            edge(to, StepHow::Name, &mut edges);
                        });
                    }
                    for target in found {
                        edge(krate.fns[target].place, StepHow::Typed, &mut edges);
                    }
                }
                Some(Ty::Other(whole)) => {
                    let first = whole.split('.').next().unwrap_or("").to_string();
                    if !door_crates.contains(&first) {
                        imports.insert(first);
                        seed(
                            format!("{whole}.{method}"),
                            callee.clone(),
                            true,
                            true,
                            &mut seeds,
                        );
                    }
                }
                None => {
                    if call.builtin || COMMON.contains(&method.as_str()) {
                        continue;
                    }
                    by_name(&krate, &method, func, bounds, &mut dropped, &mut |to| {
                        edge(to, StepHow::Name, &mut edges);
                    });
                }
            }
        }
    }
    // What a function made from outside makes: every method of the
    // type's own that it gives back.
    for func in 0..krate.fns.len() {
        let Some(made) = krate.fns[func].made else {
            continue;
        };
        let Some(ty) = krate.result(func) else {
            continue;
        };
        let type_name = match &ty {
            Ty::Own(_, type_name) => type_name.clone(),
            Ty::Other(whole) => whole.clone(),
        };
        let line = read.places[made as usize].line;
        let mut methods: Vec<(String, usize)> = krate
            .methods
            .iter()
            .filter(|((of, _), _)| *of == ty)
            .flat_map(|((_, method), all)| all.iter().map(move |one| (method.clone(), *one)))
            .filter(|(_, one)| krate.fns[*one].of.as_ref().is_some_and(|(_, own)| *own))
            .collect();
        methods.sort();
        for (method, one) in methods {
            edges.push(Edge {
                from: made,
                to: krate.fns[one].place,
                line,
                callee: format!("{type_name}::{method} (of the {type_name} it gives back)"),
                how: StepHow::Made,
                within: None,
            });
        }
        // What the function itself does.
        edges.push(Edge {
            from: made,
            to: krate.fns[func].place,
            line,
            callee: "itself".to_string(),
            how: StepHow::Import,
            within: None,
        });
    }
    let texts: Vec<&str> = krate
        .files
        .iter()
        .map(|reading| &reading.file.facts.text[..])
        .collect();
    let handout = Handing::new(texts, &["self"], true);
    spread(&mut read.places, &edges, &seeds, &handout);
    forget_unreached(&mut read);
    if !read.natives.is_empty() {
        reaches.insert("native".to_string());
    }
    read.reaches = reaches.into_iter().collect();
    imports.remove(name);
    for runtime in RUNTIME {
        imports.remove(*runtime);
    }
    for door in &door_crates {
        imports.remove(door);
    }
    read.imports = imports.into_iter().collect();
    read.dropped = dropped;
    read
}

/// A call of `method` on a value whose type is not known, followed
/// by the method's name among the crate's types: those of the calling
/// module first, and only where there are few.
fn by_name(
    krate: &Crate<'_>,
    method: &str,
    func: Option<usize>,
    bounds: &PackageBounds,
    dropped: &mut usize,
    edge: &mut dyn FnMut(u32),
) {
    let Some(all) = krate.by_method.get(method) else {
        return;
    };
    let module = func.map(|func| krate.fns[func].module.as_str());
    let near: Vec<usize> = all
        .iter()
        .copied()
        .filter(|one| Some(krate.fns[*one].module.as_str()) == module)
        .collect();
    let chosen = if near.is_empty() { all.clone() } else { near };
    let families: BTreeSet<String> = chosen
        .iter()
        .map(|one| format!("{:?}", krate.fns[*one].of.as_ref().map(|(ty, _)| ty)))
        .collect();
    if families.len() > bounds.candidates || chosen.len() > super::MOST_OF_A_NAME {
        *dropped += 1;
        return;
    }
    for one in chosen {
        edge(krate.fns[one].place);
    }
}

/// Empties what each place reaches where no name of the crate leads
/// to it: a crate is looked into only by its names, and what is kept
/// of one is read back each time it is used.
fn forget_unreached(read: &mut PackageRead) {
    let mut reached = vec![false; read.places.len()];
    let mut left: Vec<u32> = Vec::new();
    for module in read.modules.values() {
        for binding in module.names.values() {
            match binding {
                Binding::Place(place) | Binding::Value { place, .. } => left.push(*place),
                _ => {}
            }
        }
    }
    for class in &read.classes {
        left.extend(class.methods.values().copied());
    }
    while let Some(place) = left.pop() {
        let Some(seen) = reached.get_mut(place as usize) else {
            continue;
        };
        if *seen {
            continue;
        }
        *seen = true;
        let at = &read.places[place as usize];
        for got in at.effects.iter().chain(&at.refs) {
            if let Some(step) = &got.step {
                left.push(step.to);
            }
        }
    }
    for (place, seen) in read.places.iter_mut().zip(reached) {
        if !seen {
            place.effects.clear();
            place.refs.clear();
        }
    }
}

/// The macros `text` makes that call a path with the name they are
/// handed: `macro_rules! syscall { ($fn: ident (..)) => { libc::$fn(..) } }`
/// is `syscall` and `libc`.
fn handing_macros(text: &str, blanked: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(hit) = blanked[at..].find("macro_rules!") {
        let here = at + hit;
        at = here + 12;
        let (name, end) = word_from(blanked, here + 12);
        let Some(open) = blanked[end..].find('{').map(|open| end + open) else {
            continue;
        };
        let Some(close) = closing(blanked, open) else {
            continue;
        };
        if !attributes_hold(text, blanked, item_start(blanked, here)) {
            at = close;
            continue;
        }
        let body = &blanked[open..close];
        if let Some(call) = body.find("::$") {
            let before = &body[..call];
            let start = before
                .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
                .map_or(0, |stop| stop + 1);
            let path = before[start..].trim_start_matches("::");
            if !name.is_empty() && !path.is_empty() && !path.contains('$') {
                found.push((name.to_string(), path.to_string()));
            }
        }
        at = close;
    }
    found
}

/// Each call of the macro `name` in `blanked` that is handed a call
/// (`name!(socket(..))`): where it is, and the name it is handed.
fn macro_calls(blanked: &str, name: &str) -> Vec<(usize, String)> {
    let lead = format!("{name}!");
    let bytes = blanked.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(hit) = blanked[at..].find(&lead) {
        let here = at + hit;
        at = here + lead.len();
        if here > 0 && (is_word(bytes[here - 1]) || bytes[here - 1] == b':') {
            continue;
        }
        let open = skip(blanked, at);
        if bytes.get(open) != Some(&b'(') {
            continue;
        }
        let (called, end) = word_from(blanked, open + 1);
        if !called.is_empty() && bytes.get(skip(blanked, end)) == Some(&b'(') {
            found.push((here, called.to_string()));
        }
    }
    found
}

/// The line byte `at` of `text` is on, from 0.
fn line_of(text: &str, at: usize) -> u32 {
    text.as_bytes()[..at.min(text.len())]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count() as u32
}
