//! JavaScript's and TypeScript's packages: where they are installed,
//! which files of one are read, and what a file says beyond its calls
//! (its classes, what it exports and hands on). No program is run:
//! `node_modules` is a folder, a package is a folder in it with a
//! `package.json`, and what Node would load is read from that.
//!
//! **Names.** A package is named by what a file imports it as
//! (`axios`, `@scope/pkg`, `socket.io`). Its entry is the module of
//! that name, and every other file of it is a module further in,
//! named by its path (`axios.#lib/core/Axios#js`: a `#` before the
//! path and for each dot in it, so that a dot parts names alone). A
//! package found nested in another's `node_modules`, where the one at
//! the top is another version, is named by its path from the folder
//! of packages (`wrap/node_modules/logger`).
//!
//! **Default.** A module called itself (`axios(url)`,
//! `require("./client")` made with `new`) is its name `default`: what
//! `module.exports =` or `export default` puts there, or else the
//! module.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::{
    Called, ClassOutline, Environment, Held, Located, Locator, Outline, PackageBounds, Source,
    Sources, Typed, ValueOutline, imported_called,
};
use crate::{File, Import};

/// Node's own modules: what an import of one is, the runtime's
/// boundary table speaks for. Each also as `node:x`, and with what is
/// further in it (`fs/promises`).
const RUNTIME: &[&str] = &[
    "_http_agent",
    "_http_client",
    "_http_common",
    "_http_incoming",
    "_http_outgoing",
    "_http_server",
    "_stream_duplex",
    "_stream_passthrough",
    "_stream_readable",
    "_stream_transform",
    "_stream_wrap",
    "_stream_writable",
    "_tls_common",
    "_tls_wrap",
    "assert",
    "async_hooks",
    "buffer",
    "bun",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "domain",
    "events",
    "fs",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "repl",
    "stream",
    "string_decoder",
    "sys",
    "timers",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

/// Packages whose work is to load compiled code: a package that
/// imports one is native code behind what it loads.
const LOADERS: &[&str] = &[
    "@mapbox/node-pre-gyp",
    "@neon-rs/load",
    "bindings",
    "node-gyp-build",
    "node-gyp-build-optional-packages",
    "node-pre-gyp",
    "prebuild-install",
];

/// The folders of a package that are not read: what it does not run.
const LEFT_OUT: &[&str] = &[
    "node_modules",
    "test",
    "tests",
    "__tests__",
    "__mocks__",
    "__fixtures__",
    "fixtures",
    "example",
    "examples",
    "doc",
    "docs",
    "bench",
    "benchmark",
    "benchmarks",
    "coverage",
];

/// The conditions of `exports` that are taken, the first first:
/// what Node takes for an `import`, then for a `require`.
pub(crate) const CONDITIONS: &[&str] = &["import", "module", "node", "default", "require"];

/// A line longer than this is of a minified file: its names are
/// renamed short and say nothing, so it is not read, and the package
/// is cut.
pub(crate) const MINIFIED_LINE: usize = 32 * 1024;

/// A file of more than 4 KiB whose lines are this long on average is
/// minified too.
pub(crate) const MINIFIED_AVERAGE: usize = 400;

/// A minified file bigger than this is not read: the package is cut.
const MOST_MINIFIED: u64 = 1024 * 1024;

/// A file bigger than this is not read.
const MOST_FILE: u64 = 4 * 1024 * 1024;

/// The module that native code loaded by a loader is, in a package.
const NATIVE: &str = "#native";

/// The name a module is called by itself.
const DEFAULT: &str = "default";

/// What a `package.json` says, as far as it is read.
#[derive(Clone, Debug, Default)]
struct Manifest {
    name: Option<String>,
    version: Option<String>,
    /// Each subpath it exports (`.`, `./clock`, `./feature/*`) and the
    /// file the conditions taken give, from the package's top.
    exports: Option<Vec<(String, String)>>,
    module: Option<String>,
    main: Option<String>,
    /// Whether it says it builds native code, or depends on what
    /// loads some.
    native: bool,
}

/// `value`, a target of `exports`, as the conditions taken give it.
fn condition(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(target) => Some(target.clone()),
        serde_json::Value::Array(all) => all.iter().find_map(condition),
        serde_json::Value::Object(by) => CONDITIONS
            .iter()
            .find_map(|wanted| by.get(*wanted).and_then(condition)),
        _ => None,
    }
}

impl Manifest {
    fn read(dir: &Path) -> Option<Self> {
        let text = fs::read_to_string(dir.join("package.json")).ok()?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        let text_of = |key: &str| {
            json.get(key)
                .and_then(|value| value.as_str())
                .map(str::to_string)
        };
        let exports = json.get("exports").map(|exports| {
            let mut found: Vec<(String, String)> = Vec::new();
            match exports {
                serde_json::Value::Object(by)
                    if by.keys().next().is_some_and(|key| key.starts_with('.')) =>
                {
                    for (subpath, value) in by {
                        if let Some(target) = condition(value) {
                            found.push((subpath.clone(), target));
                        }
                    }
                }
                other => {
                    if let Some(target) = condition(other) {
                        found.push((".".to_string(), target));
                    }
                }
            }
            found.sort();
            found
        });
        let depends = |key: &str| {
            json.get(key)
                .and_then(|value| value.as_object())
                .is_some_and(|all| LOADERS.iter().any(|loader| all.contains_key(*loader)))
        };
        Some(Self {
            name: text_of("name"),
            version: text_of("version"),
            exports,
            module: text_of("module"),
            main: text_of("main"),
            native: json.get("gypfile").and_then(serde_json::Value::as_bool) == Some(true)
                || depends("dependencies")
                || depends("optionalDependencies")
                || dir.join("binding.gyp").is_file(),
        })
    }
}

/// `path` with `.` and `..` worked out, with `/`, from a package's
/// top. None where it leaves the package.
fn normal(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Whether `path` is a file of code that is read: `.d.ts` carries no
/// code.
fn code(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".d.ts") || lower.ends_with(".d.mts") || lower.ends_with(".d.cts") {
        return false;
    }
    [".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".tsx"]
        .iter()
        .any(|ending| lower.ends_with(ending))
}

fn typescript(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".ts", ".mts", ".cts", ".tsx"]
        .iter()
        .any(|ending| lower.ends_with(ending))
}

/// The file `wanted`, from a package's top, is, as Node finds one: as
/// written, with an ending, or as a folder's index.
fn file_at(dir: &Path, wanted: &str) -> Option<String> {
    let wanted = normal(wanted)?;
    let is = |inside: &str| !inside.is_empty() && dir.join(inside).is_file();
    if is(&wanted) && (code(&wanted) || wanted.ends_with(".node")) {
        return Some(wanted);
    }
    for ending in [
        ".js", ".cjs", ".mjs", ".ts", ".tsx", ".mts", ".cts", ".jsx", ".node",
    ] {
        let with = format!("{wanted}{ending}");
        if is(&with) {
            return Some(with);
        }
    }
    // `./x.js` written for what is `./x.ts`, as TypeScript lets one.
    if let Some(stem) = wanted
        .strip_suffix(".js")
        .or_else(|| wanted.strip_suffix(".mjs"))
        .or_else(|| wanted.strip_suffix(".cjs"))
    {
        for ending in [".ts", ".tsx", ".mts", ".cts"] {
            let with = format!("{stem}{ending}");
            if is(&with) {
                return Some(with);
            }
        }
    }
    if dir.join(&wanted).is_dir() {
        if let Some(inner) = Manifest::read(&dir.join(&wanted))
            .and_then(|manifest| manifest.main)
            .and_then(|main| file_at(dir, &format!("{wanted}/{main}")))
        {
            return Some(inner);
        }
        for index in [
            "index.js",
            "index.cjs",
            "index.mjs",
            "index.ts",
            "index.tsx",
            "index.node",
        ] {
            let with = if wanted.is_empty() {
                index.to_string()
            } else {
                format!("{wanted}/{index}")
            };
            if is(&with) {
                return Some(with);
            }
        }
    }
    None
}

/// What a package found is, for working out its files' names.
#[derive(Clone, Debug)]
struct Found {
    /// Its folder, as found.
    dir: PathBuf,
    /// Its folder with links followed.
    real: PathBuf,
    /// The folder of packages it was found in.
    root: PathBuf,
    /// Its entry, from its top, if one can be read.
    main: Option<String>,
    manifest: Manifest,
}

/// A path's parts, for telling where one is under another.
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// JavaScript's and TypeScript's packages.
#[derive(Default)]
pub(crate) struct JavaScript {
    /// Each package found, by its name as it is read.
    found: Mutex<HashMap<String, Found>>,
    /// The folders of packages, as last told.
    roots: Mutex<Vec<PathBuf>>,
}

/// The package `specifier`, as an import writes it, is of: `@a/b` of
/// `@a/b/c`, `x` of `x/y`. None for a file of the folder's.
fn bare(specifier: &str) -> Option<&str> {
    if specifier.is_empty() || specifier.starts_with(['.', '/', '#', '~']) {
        return None;
    }
    if let Some(rest) = specifier.strip_prefix('@') {
        let (scope, after) = rest.split_once('/')?;
        let name = after.split('/').next().unwrap_or(after);
        if scope.is_empty() || name.is_empty() {
            return None;
        }
        return Some(&specifier[..scope.len() + 2 + name.len()]);
    }
    Some(specifier.split('/').next().unwrap_or(specifier))
}

/// What a module of `package` at `path` in it is named.
fn module_name(package: &str, path: &str, main: Option<&str>) -> String {
    if main == Some(path) {
        package.to_string()
    } else {
        format!("{package}.#{}", path.replace('.', "#"))
    }
}

/// The name a package is read as, and the path in it, of a module's
/// name: `axios` and `lib/x.js` of `axios.#lib/x#js`.
fn split_module(module: &str) -> (&str, Option<String>) {
    match module.split_once(".#") {
        Some((package, path)) => (package, Some(path.replace('#', "."))),
        None => (module, None),
    }
}

impl JavaScript {
    /// What is known of the package read as `key`, found under one of
    /// `roots`.
    fn find(&self, roots: &[PathBuf], key: &str) -> Option<Found> {
        if let Some(found) = self
            .found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
        {
            return Some(found.clone());
        }
        for root in roots {
            let dir = root.join(key);
            if !dir.join("package.json").is_file() {
                continue;
            }
            let manifest = Manifest::read(&dir).unwrap_or_default();
            let main = entry(&dir, &manifest);
            let found = Found {
                real: real(&dir),
                dir,
                root: root.clone(),
                main,
                manifest,
            };
            self.found
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key.to_string(), found.clone());
            return Some(found);
        }
        None
    }

    fn roots(&self) -> Vec<PathBuf> {
        self.roots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The name the package `wanted` is read as, imported from the
    /// package read as `from`: the nearest installed, as Node finds
    /// it, walking up from where `from` is.
    fn nearest(&self, from: &str, wanted: &str) -> String {
        let roots = self.roots();
        let Some(found) = self.find(&roots, from) else {
            return wanted.to_string();
        };
        let top = real(&found.root.join(wanted));
        let mut at = Some(found.real.as_path());
        while let Some(dir) = at {
            if dir.file_name().is_some_and(|name| name == "node_modules") {
                at = dir.parent();
                continue;
            }
            let here = dir.join("node_modules").join(wanted);
            if here.join("package.json").is_file() {
                let here = real(&here);
                if here == top {
                    return wanted.to_string();
                }
                for root in &roots {
                    let base = real(root);
                    if let Ok(inside) = here.strip_prefix(&base) {
                        let key = inside.to_string_lossy().replace('\\', "/");
                        self.found
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .entry(key.clone())
                            .or_insert_with(|| {
                                let manifest = Manifest::read(&here).unwrap_or_default();
                                Found {
                                    main: entry(&here, &manifest),
                                    dir: here.clone(),
                                    real: here.clone(),
                                    root: root.clone(),
                                    manifest,
                                }
                            });
                        return key;
                    }
                }
                return wanted.to_string();
            }
            at = dir.parent();
        }
        wanted.to_string()
    }

    /// The module `specifier` is, from the module `from` of the
    /// package read as `package`, written out.
    fn resolve(&self, package: &str, from: Option<&str>, specifier: &str) -> Option<String> {
        if specifier == NATIVE || LOADERS.contains(&specifier) {
            return Some(format!("{package}.{NATIVE}"));
        }
        if let Some(rest) = specifier.strip_prefix("node:") {
            return Some(format!("node:{rest}"));
        }
        let roots = self.roots();
        if specifier.starts_with('.') {
            let found = self.find(&roots, package)?;
            let dir = from
                .map(|from| from.rsplit_once('/').map_or("", |(dir, _)| dir))
                .unwrap_or_default();
            let joined = normal(&format!("{dir}/{specifier}"))?;
            let path = file_at(&found.dir, &joined).unwrap_or(joined);
            return Some(module_name(package, &path, found.main.as_deref()));
        }
        let name = bare(specifier)?;
        if runtime(name) {
            return Some(specifier.to_string());
        }
        let key = self.nearest(package, name);
        let subpath = &specifier[name.len()..];
        if subpath.is_empty() {
            return Some(key);
        }
        Some(self.subpath(&roots, &key, subpath).unwrap_or(key))
    }

    /// The module of `subpath` (`/feature/x`) of the package read as
    /// `key`: by its `exports`, or by its files.
    fn subpath(&self, roots: &[PathBuf], key: &str, subpath: &str) -> Option<String> {
        let found = self.find(roots, key)?;
        let wanted = format!(".{subpath}");
        let path = match &found.manifest.exports {
            Some(exports) => exports.iter().find_map(|(from, to)| {
                if *from == wanted {
                    return file_at(&found.dir, to);
                }
                let (before, after) = from.split_once('*')?;
                let middle = wanted.strip_prefix(before)?.strip_suffix(after)?;
                file_at(&found.dir, &to.replace('*', middle))
            })?,
            None => file_at(&found.dir, subpath.trim_start_matches('/'))?,
        };
        Some(module_name(key, &path, found.main.as_deref()))
    }

    /// What `name`, written out from what the folder's file `file`
    /// imports, is said and read as. None where it is of no package:
    /// a module of the runtime's, or one the file writes from itself.
    fn called_name(&self, name: &str, file: &File, roots: &[PathBuf]) -> Option<Called> {
        // The module of the file's imports that is the most of it.
        let module = file
            .facts
            .imports
            .iter()
            .map(|import| import.module.as_str())
            .filter(|module| {
                bare(module).is_some()
                    && (name == *module
                        || name
                            .strip_prefix(*module)
                            .is_some_and(|rest| rest.starts_with('.')))
            })
            .max_by_key(|module| module.len())?;
        let package = bare(module)?;
        if runtime(package) {
            return None;
        }
        let rest = &name[module.len()..];
        let rest = if rest.is_empty() {
            format!(".{DEFAULT}")
        } else {
            rest.to_string()
        };
        let said = format!("{module}{rest}");
        let subpath = &module[package.len()..];
        let read = if subpath.is_empty() {
            format!("{package}{rest}")
        } else {
            match self.subpath(roots, package, subpath) {
                Some(inner) => format!("{inner}{rest}"),
                None => said.clone(),
            }
        };
        Some(Called { said, read })
    }
}

/// The entry of the package at `dir`: `exports` (`.`, by the
/// conditions taken), then `module`, then `main`, then `index.js`.
fn entry(dir: &Path, manifest: &Manifest) -> Option<String> {
    if let Some(exports) = &manifest.exports
        && let Some((_, target)) = exports.iter().find(|(from, _)| from == ".")
        && let Some(found) = file_at(dir, target)
    {
        return Some(found);
    }
    for field in [&manifest.module, &manifest.main].into_iter().flatten() {
        if let Some(found) = file_at(dir, field) {
            return Some(found);
        }
    }
    file_at(dir, "index")
}

/// Whether `name` is one of Node's own modules.
fn runtime(name: &str) -> bool {
    if name.starts_with("node:") || name.starts_with("bun:") {
        return true;
    }
    let top = name.split('/').next().unwrap_or(name);
    RUNTIME.binary_search(&top).is_ok()
}

/// The files straight in and further in `dir`, from it, each folder's
/// in order, nearest first; what is left out is not gone into.
fn all_files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut level: Vec<PathBuf> = vec![dir.to_path_buf()];
    while !level.is_empty() {
        let mut next = Vec::new();
        for folder in &level {
            let mut entries: Vec<PathBuf> = fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .collect();
            entries.sort();
            for path in entries {
                let Some(last) = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                else {
                    continue;
                };
                if path.is_dir() {
                    if !LEFT_OUT.contains(&last.as_str()) && !last.starts_with('.') {
                        next.push(path);
                    }
                } else if let Ok(inside) = path.strip_prefix(dir) {
                    found.push(inside.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        level = next;
    }
    found
}

/// The modules `text` imports or hands on, as written: what a file
/// leads to.
fn specifiers(text: &str) -> Vec<String> {
    let tokens = tokens(text);
    let mut found = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let next = |step: usize| tokens.get(index + step);
        let string = |step: usize| next(step).and_then(|token| token.string(text));
        match token.word(text) {
            Some("require") if next(1).is_some_and(|token| token.is(text, "(")) => {
                if let Some(module) = string(2) {
                    found.push(module);
                }
            }
            Some("import") => {
                if let Some(module) = string(1) {
                    found.push(module);
                } else if next(1).is_some_and(|token| token.is(text, "("))
                    && let Some(module) = string(2)
                {
                    found.push(module);
                }
            }
            Some("from") => {
                if let Some(module) = string(1) {
                    found.push(module);
                }
            }
            _ => {}
        }
    }
    found
}

/// Whether `text` is minified: a line of more than
/// [`MINIFIED_LINE`] bytes, or more than 4 KiB with lines of more
/// than [`MINIFIED_AVERAGE`] on average.
fn minified_text(text: &str) -> bool {
    let lines = text.split('\n').count();
    text.split('\n').any(|line| line.len() > MINIFIED_LINE)
        || (text.len() > 4096 && text.len() / lines.max(1) > MINIFIED_AVERAGE)
}

impl Locator for JavaScript {
    fn language(&self) -> &'static str {
        "javascript"
    }

    fn family(&self) -> &'static str {
        "javascript"
    }

    fn roots(&self, folder: &Path, listed: &[String], _environment: &Environment) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut add = |root: PathBuf| {
            if root.is_dir() && !roots.contains(&root) {
                roots.push(root);
            }
        };
        // As Node walks up from the folder.
        let mut at = Some(folder);
        while let Some(dir) = at {
            if dir.file_name().is_none_or(|name| name != "node_modules") {
                add(dir.join("node_modules"));
            }
            at = dir.parent();
        }
        // What the folder lists: a folder of packages, or one that
        // holds one.
        for path in listed {
            let path = folder.join(path);
            if path.join("node_modules").is_dir()
                && path.file_name().is_none_or(|name| name != "node_modules")
            {
                add(path.join("node_modules"));
            } else {
                add(path);
            }
        }
        // A workspace's own, further in the folder.
        let mut level: Vec<PathBuf> = vec![folder.to_path_buf()];
        for _ in 0..3 {
            let mut next = Vec::new();
            for dir in &level {
                let mut entries: Vec<PathBuf> = fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir())
                    .collect();
                entries.sort();
                for path in entries {
                    let Some(name) = path.file_name().map(|name| name.to_string_lossy()) else {
                        continue;
                    };
                    if name.starts_with('.') || name == "node_modules" {
                        continue;
                    }
                    add(path.join("node_modules"));
                    next.push(path);
                }
            }
            level = next;
        }
        *self.roots.lock().unwrap_or_else(PoisonError::into_inner) = roots.clone();
        roots
    }

    fn locate(&self, roots: &[PathBuf], name: &str) -> Option<Located> {
        if name.is_empty() || name.starts_with(['.', '/']) || name.contains("..") {
            return None;
        }
        let found = self.find(roots, name)?;
        let compiled: Vec<PathBuf> = all_files(&found.dir)
            .into_iter()
            .filter(|path| path.ends_with(".node"))
            .map(|path| found.dir.join(path))
            .collect();
        let held = match found.main.as_deref() {
            Some(main) if main.ends_with(".node") => Held::Native(compiled),
            None if !compiled.is_empty() => Held::Native(compiled),
            _ => Held::Folder(found.dir.clone()),
        };
        let package = bare(name.rsplit("/node_modules/").next().unwrap_or(name)).unwrap_or(name);
        Some(Located {
            name: name.to_string(),
            version: found.manifest.version.clone(),
            distribution: found.manifest.name.clone().filter(|said| said != package),
            root: found.root.clone(),
            held,
        })
    }

    fn package_of(&self, module: &str) -> Option<String> {
        let (module, _) = split_module(module);
        if module.starts_with("node:") || module.starts_with("bun:") {
            return Some(module.to_string());
        }
        if let Some((before, after)) = module.rsplit_once("/node_modules/") {
            return bare(after).map(|name| format!("{before}/node_modules/{name}"));
        }
        bare(module).map(str::to_string)
    }

    fn runtime(&self, name: &str) -> bool {
        runtime(name)
    }

    fn own(&self, name: &str, paths: &mut dyn Iterator<Item = &str>) -> (bool, bool) {
        let (mut top, mut deep) = (false, false);
        let folder = format!("{name}/");
        let file = |path: &str| {
            path.strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('.') && !rest[1..].contains('/'))
        };
        for path in paths {
            let from_top = path.strip_prefix("src/").unwrap_or(path);
            if from_top.starts_with(&folder) || file(from_top) {
                top = true;
            }
            if path.contains(&format!("/{folder}")) {
                deep = true;
            }
        }
        (top, deep)
    }

    fn sources(&self, located: &Located, bounds: &PackageBounds) -> Sources {
        let mut sources = Sources::default();
        let roots = self.roots();
        let mut roots_too = roots.clone();
        if !roots_too.contains(&located.root) {
            roots_too.push(located.root.clone());
        }
        let Some(found) = self.find(&roots_too, &located.name) else {
            return sources;
        };
        let key = located.name.as_str();
        let everything = all_files(&found.dir);
        let natives: Vec<&String> = everything
            .iter()
            .filter(|path| path.ends_with(".node"))
            .collect();
        for native in &natives {
            sources.natives.push(module_name(key, native, None));
        }
        if found.manifest.native || !natives.is_empty() {
            sources.natives.push(format!("{key}.{NATIVE}"));
        }
        let main = found.main.clone().filter(|main| !main.ends_with(".node"));
        if main.is_none() && !natives.is_empty() {
            // Its entry is compiled: every name of it is.
            sources.natives.push(key.to_string());
        }
        // What it leads to from its entries, nearest first; and where
        // it says nothing of what may be imported, all of it.
        let mut entries: Vec<String> = main.iter().cloned().collect();
        if let Some(exports) = &found.manifest.exports {
            for (from, to) in exports {
                if let Some((before, after)) = to.split_once('*') {
                    let before = normal(before).unwrap_or_default();
                    let after = after.to_string();
                    for path in &everything {
                        if path.starts_with(&before) && path.ends_with(&after) && code(path) {
                            entries.push(path.clone());
                        }
                    }
                } else if from != "."
                    && let Some(path) = file_at(&found.dir, to)
                {
                    entries.push(path);
                }
            }
        }
        // What its entries lead to is read first; then, where it says
        // nothing of what may be imported, the rest of it, but for a
        // minified file nothing leads to (a build for browsers, kept
        // beside the code).
        let mut rest: Vec<String> = Vec::new();
        if found.manifest.exports.is_none() {
            let any_js = everything
                .iter()
                .any(|path| code(path) && !typescript(path));
            rest.extend(
                everything
                    .iter()
                    .filter(|path| code(path) && (!any_js || !typescript(path)))
                    .cloned(),
            );
        }
        let mut queue: std::collections::VecDeque<String> = entries.into_iter().collect();
        let mut led = true;
        let mut taken: BTreeSet<String> = BTreeSet::new();
        let (mut bytes, mut left_out, mut minified) = (0u64, 0usize, 0usize);
        loop {
            let Some(path) = queue.pop_front() else {
                if !led || rest.is_empty() {
                    break;
                }
                led = false;
                queue.extend(rest.drain(..));
                continue;
            };
            if taken.contains(&path) || !code(&path) {
                continue;
            }
            if !led
                && fs::read_to_string(found.dir.join(&path)).is_ok_and(|text| minified_text(&text))
            {
                continue;
            }
            taken.insert(path.clone());
            let file = found.dir.join(&path);
            let size = fs::metadata(&file).map_or(0, |data| data.len());
            if sources.files.len() >= bounds.files
                || bytes + size > bounds.bytes
                || size > MOST_FILE
            {
                left_out += 1;
                continue;
            }
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            if minified_text(&text) {
                // Read within its own bound: its names say nothing,
                // but what it reaches is what the package does.
                if size > MOST_MINIFIED {
                    left_out += 1;
                    continue;
                }
                minified += 1;
            }
            bytes += size;
            for specifier in specifiers(&text) {
                if !specifier.starts_with('.') {
                    continue;
                }
                let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
                if let Some(next) = normal(&format!("{dir}/{specifier}"))
                    .and_then(|joined| file_at(&found.dir, &joined))
                    && code(&next)
                    && !taken.contains(&next)
                {
                    queue.push_back(next);
                }
            }
            sources.files.push(Source {
                path: format!("{key}/{path}"),
                module: module_name(key, &path, main.as_deref()),
                package: false,
                file,
            });
        }
        let mut cut = Vec::new();
        if minified > 0 {
            cut.push(format!(
                "{minified} of its files are minified (a line of more than {MINIFIED_LINE} \
                 bytes, or of {MINIFIED_AVERAGE} on average): read for what it reaches, and its \
                 names not followed"
            ));
        }
        if left_out > 0 {
            cut.push(format!(
                "{left_out} of its files were not read: a package is read up to {} files and {} \
                 bytes",
                bounds.files, bounds.bytes
            ));
        }
        if !cut.is_empty() {
            sources.cut = Some(cut.join("; "));
        }
        sources.natives.sort();
        sources.natives.dedup();
        sources
    }

    fn absolute(&self, from: &str, _package: bool, module: &str) -> Option<String> {
        let (package, path) = split_module(from);
        let path = path.or_else(|| {
            self.found
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(package)
                .and_then(|found| found.main.clone())
        });
        self.resolve(package, path.as_deref(), module)
    }

    fn outline(&self, text: &str) -> Outline {
        outline(text).0
    }

    fn typed(&self, body: &str) -> Vec<Typed> {
        typed(body)
    }

    fn called(&self, file: &File, call: usize, roots: &[PathBuf]) -> Option<(Vec<Called>, bool)> {
        let (names, sure) = imported_called(file, call)?;
        let names: Vec<Called> = names
            .iter()
            .filter_map(|name| self.called_name(name, file, roots))
            .collect();
        (!names.is_empty()).then_some((names, sure))
    }

    fn itself(&self) -> Option<&'static str> {
        Some(DEFAULT)
    }

    fn selves(&self) -> &'static [&'static str] {
        &["this"]
    }

    fn makers(&self) -> &'static [&'static str] {
        &["constructor"]
    }

    fn pack(&self, path: &str) -> &'static str {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".tsx") {
            "tsx"
        } else if typescript(&lower) {
            "typescript"
        } else {
            "javascript"
        }
    }

    fn taken(&self, text: &str) -> Vec<Import> {
        outline(text).1
    }

    fn keyed(&self, located: &Located) -> String {
        // Where what it imports is found depends on what is installed
        // in each `node_modules` from it up.
        let roots = self.roots();
        let Some(found) = self.find(&roots, &located.name) else {
            return String::new();
        };
        let mut said = String::new();
        let mut at = Some(found.real.as_path());
        let top = real(&found.root);
        while let Some(dir) = at {
            if dir == top || !dir.starts_with(&top) {
                break;
            }
            let modules = dir.join("node_modules");
            if dir.file_name().is_some_and(|name| name != "node_modules") && modules.is_dir() {
                let mut names: Vec<String> = Vec::new();
                for entry in fs::read_dir(&modules).into_iter().flatten().flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with('@') {
                        for inner in fs::read_dir(entry.path()).into_iter().flatten().flatten() {
                            names.push(format!("{name}/{}", inner.file_name().to_string_lossy()));
                        }
                    } else if !name.starts_with('.') {
                        names.push(name);
                    }
                }
                names.sort();
                said.push_str(&format!(
                    "{}:{}\n",
                    dir.strip_prefix(&top).unwrap_or(dir).to_string_lossy(),
                    names.join(",")
                ));
            }
            at = dir.parent();
        }
        said
    }
}

// ---- Reading a file's text, roughly ----

/// One token of a file: a word, a string, or a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    String,
    Template,
    Number,
    Regex,
    Mark,
}

#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    bytes: Range<usize>,
    /// How deep in brackets it is.
    depth: usize,
    /// Whether a line ends between it and the token before.
    line_before: bool,
}

impl Token {
    fn word<'a>(&self, text: &'a str) -> Option<&'a str> {
        (self.kind == Kind::Word).then(|| &text[self.bytes.clone()])
    }

    fn is(&self, text: &str, mark: &str) -> bool {
        &text[self.bytes.clone()] == mark
    }

    /// What a string written out says, with nothing put in it.
    fn string(&self, text: &str) -> Option<String> {
        if !matches!(self.kind, Kind::String | Kind::Template) {
            return None;
        }
        let inside = text.get(self.bytes.start + 1..self.bytes.end.checked_sub(1)?)?;
        (!inside.contains("${") && !inside.contains('\\')).then(|| inside.to_string())
    }
}

/// Words after which a `/` starts a regular expression.
const BEFORE_REGEX: &[&str] = &[
    "return",
    "typeof",
    "case",
    "do",
    "else",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "yield",
    "await",
    "instanceof",
];

/// The tokens of `text`, comments left out.
fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut found: Vec<Token> = Vec::new();
    let mut depth = 0usize;
    // The depth at which each `${` of a template being read opened.
    let mut templates: Vec<usize> = Vec::new();
    let mut at = 0usize;
    let mut line_before = false;
    let word =
        |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80;
    // Reads a template from `at` (after a backtick or a `}` that
    // closes what was put in it) to its end or to a `${`.
    let template = |mut at: usize| -> (usize, bool) {
        while at < bytes.len() {
            match bytes[at] {
                b'\\' => at += 2,
                b'`' => return (at + 1, false),
                b'$' if bytes.get(at + 1) == Some(&b'{') => return (at + 2, true),
                _ => at += 1,
            }
        }
        (bytes.len(), false)
    };
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'\n' {
            line_before = true;
            at += 1;
            continue;
        }
        if byte.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if byte == b'/' && bytes.get(at + 1) == Some(&b'/') {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            continue;
        }
        if byte == b'/' && bytes.get(at + 1) == Some(&b'*') {
            let end = text[at + 2..]
                .find("*/")
                .map_or(bytes.len(), |end| at + end + 4);
            if text[at..end.min(bytes.len())].contains('\n') {
                line_before = true;
            }
            at = end;
            continue;
        }
        let start = at;
        let kind;
        if word(byte) {
            while at < bytes.len() && word(bytes[at]) {
                at += 1;
            }
            kind = if byte.is_ascii_digit() {
                Kind::Number
            } else {
                Kind::Word
            };
        } else if byte == b'"' || byte == b'\'' {
            at += 1;
            while at < bytes.len() && bytes[at] != byte && bytes[at] != b'\n' {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at = (at + 1).min(bytes.len());
            kind = Kind::String;
        } else if byte == b'`' {
            let (end, opened) = template(at + 1);
            at = end;
            if opened {
                templates.push(depth);
                depth += 1;
            }
            kind = Kind::Template;
        } else if byte == b'}' && templates.last() == Some(&depth.saturating_sub(1)) {
            depth -= 1;
            templates.pop();
            let (end, opened) = template(at + 1);
            at = end;
            if opened {
                templates.push(depth);
                depth += 1;
            }
            found.push(Token {
                kind: Kind::Template,
                bytes: start..at.min(bytes.len()),
                depth,
                line_before,
            });
            line_before = false;
            continue;
        } else if byte == b'/' {
            let regex = match found.last() {
                None => true,
                Some(last) => match last.kind {
                    Kind::Word => BEFORE_REGEX.contains(&&text[last.bytes.clone()]),
                    Kind::Mark => !matches!(&text[last.bytes.clone()], ")" | "]" | "}"),
                    _ => false,
                },
            };
            if regex {
                at += 1;
                let mut class = false;
                while at < bytes.len() && bytes[at] != b'\n' {
                    match bytes[at] {
                        b'\\' => at += 1,
                        b'[' => class = true,
                        b']' => class = false,
                        b'/' if !class => break,
                        _ => {}
                    }
                    at += 1;
                }
                at = (at + 1).min(bytes.len());
                while at < bytes.len() && word(bytes[at]) {
                    at += 1;
                }
                kind = Kind::Regex;
            } else {
                at += 1;
                kind = Kind::Mark;
            }
        } else {
            at += 1;
            // `=>`, `...`, `?.`, `===`: kept as one where it matters.
            let rest = &text[start..];
            for long in ["...", "=>", "?.", "===", "!==", "==", "!="] {
                if rest.starts_with(long) {
                    at = start + long.len();
                    break;
                }
            }
            kind = Kind::Mark;
        }
        let at_depth = match &text[start..at.min(bytes.len())] {
            "(" | "[" | "{" => {
                depth += 1;
                depth - 1
            }
            ")" | "]" | "}" if kind == Kind::Mark => {
                depth = depth.saturating_sub(1);
                depth
            }
            _ => depth,
        };
        found.push(Token {
            kind,
            bytes: start..at.min(bytes.len()),
            depth: at_depth,
            line_before,
        });
        line_before = false;
    }
    found
}

/// The token that closes the bracket opened at `open`.
fn closing(tokens: &[Token], open: usize) -> usize {
    let depth = tokens[open].depth;
    tokens[open + 1..]
        .iter()
        .position(|token| token.depth == depth)
        .map_or(tokens.len() - 1, |found| open + 1 + found)
}

/// The tokens of one statement at the top, from `start`: to a `;` at
/// its depth, or a line's end where the statement could end.
fn statement_end(tokens: &[Token], text: &str, start: usize) -> usize {
    let depth = tokens[start].depth;
    let mut at = start;
    while at + 1 < tokens.len() {
        let next = &tokens[at + 1];
        if next.depth < depth {
            return at;
        }
        if next.depth == depth {
            let mark = &text[next.bytes.clone()];
            if mark == ";" {
                return at + 1;
            }
            if next.line_before {
                let last = &text[tokens[at].bytes.clone()];
                let goes_on = matches!(
                    last,
                    "=" | ","
                        | "."
                        | "?."
                        | "("
                        | "["
                        | "{"
                        | "+"
                        | "-"
                        | "*"
                        | "/"
                        | "?"
                        | ":"
                        | "&"
                        | "|"
                        | "=>"
                        | "!"
                        | "<"
                        | ">"
                ) || matches!(
                    mark,
                    "." | "?."
                        | "?"
                        | ":"
                        | ","
                        | "+"
                        | "-"
                        | "*"
                        | "/"
                        | "&"
                        | "|"
                        | "="
                        | ")"
                        | "]"
                        | "}"
                        | "=>"
                        | "<"
                        | ">"
                ) || (tokens[at].depth > depth);
                if !goes_on {
                    return at;
                }
            }
        }
        at += 1;
    }
    tokens.len() - 1
}

/// A chain of names written from token `start` (`a.b.c`), and the
/// token after it.
fn chain_at(tokens: &[Token], text: &str, start: usize) -> Option<(String, usize)> {
    let first = tokens.get(start)?.word(text)?;
    let mut chain = first.to_string();
    let mut at = start + 1;
    while at + 1 < tokens.len()
        && tokens[at].is(text, ".")
        && let Some(next) = tokens[at + 1].word(text)
    {
        chain.push('.');
        chain.push_str(next);
        at += 2;
    }
    Some((chain, at))
}

/// What the value of tokens `start..=end` is: a chain of names alone,
/// or one call of one (`new` or not), and what it imports, if it is a
/// `require` of a string written out (and what of it is taken).
struct Value {
    alias: Option<String>,
    made: Option<String>,
    required: Option<(String, Option<String>)>,
    /// A `require` of what is not written out: native code, in a
    /// package that loads some.
    loaded: bool,
}

fn value_of(tokens: &[Token], text: &str, start: usize, end: usize) -> Value {
    let mut value = Value {
        alias: None,
        made: None,
        required: None,
        loaded: false,
    };
    if start > end {
        return value;
    }
    let mut at = start;
    // `await`, and a cast to a type, say nothing of what it is.
    while at <= end && matches!(tokens[at].word(text), Some("await")) {
        at += 1;
    }
    let newed = tokens[at].word(text) == Some("new");
    if newed {
        at += 1;
    }
    // What wraps a `require` and hands its module on.
    if let Some((chain, after)) = chain_at(tokens, text, at)
        && after <= end
        && tokens[after].is(text, "(")
        && matches!(
            chain.rsplit('.').next(),
            Some(
                "__importDefault"
                    | "__importStar"
                    | "_interopRequireDefault"
                    | "_interopRequireWildcard"
                    | "__toESM"
                    | "__toCommonJS"
            )
        )
    {
        let inner = value_of(tokens, text, after + 1, closing(tokens, after) - 1);
        return Value {
            alias: None,
            made: None,
            required: inner.required,
            loaded: inner.loaded,
        };
    }
    let Some((chain, after)) = chain_at(tokens, text, at) else {
        return value;
    };
    if chain == "require" && after <= end && tokens[after].is(text, "(") {
        let close = closing(tokens, after);
        match tokens.get(after + 1).and_then(|token| token.string(text)) {
            Some(module) if close == after + 2 => {
                let rest = close + 1;
                let taken = if rest <= end {
                    // `require("x").y`, or `require("x")(..)`.
                    if tokens[rest].is(text, ".")
                        && let Some((name, past)) = chain_at(tokens, text, rest + 1)
                        && past > end
                    {
                        Some(Some(name))
                    } else if tokens[rest].is(text, "(") && closing(tokens, rest) == end {
                        // What a loader of native code hands back.
                        if LOADERS.contains(&module.as_str()) {
                            value.required = Some((NATIVE.to_string(), None));
                        }
                        return value;
                    } else {
                        None
                    }
                } else {
                    Some(None)
                };
                if let Some(name) = taken {
                    value.required = Some((module, name));
                }
            }
            _ => {
                if close == end {
                    value.loaded = true;
                }
            }
        }
        return value;
    }
    if after > end {
        if !newed {
            value.alias = Some(chain);
        }
        return value;
    }
    if tokens[after].is(text, "(") && closing(tokens, after) == end {
        value.made = Some(chain);
    }
    value
}

/// A class being outlined, by where it is.
struct ClassAt {
    name: String,
    bytes: Range<usize>,
    bases: Vec<String>,
    /// The names it puts for others: an object written out's `{ a,
    /// b: c }`.
    aliases: Vec<(String, String)>,
}

/// What `text` says beyond its calls, and what it takes from other
/// modules beyond what its imports say.
#[allow(clippy::too_many_lines)]
fn outline(text: &str) -> (Outline, Vec<Import>) {
    let tokens = tokens(text);
    let mut found = Outline::default();
    let mut taken: Vec<Import> = Vec::new();
    let mut classes: Vec<ClassAt> = Vec::new();
    // Prototypes: each name's statements, and what it inherits.
    let mut prototypes: BTreeMap<String, (Range<usize>, Vec<String>)> = BTreeMap::new();
    let mut bases_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut objects: BTreeMap<String, ClassAt> = BTreeMap::new();
    let value = |found: &mut Outline,
                 taken: &mut Vec<Import>,
                 name: &str,
                 bytes: Range<usize>,
                 of: Value| {
        if let Some((module, inner)) = of.required {
            taken.push(Import {
                local: name.to_string(),
                module,
                name: inner,
            });
            return;
        }
        if of.loaded {
            taken.push(Import {
                local: name.to_string(),
                module: NATIVE.to_string(),
                name: None,
            });
            return;
        }
        if of.alias.as_deref() == Some(name) {
            return;
        }
        if of
            .alias
            .as_deref()
            .is_some_and(|alias| alias == "undefined" || alias.starts_with("void"))
        {
            return;
        }
        found.values.push(ValueOutline {
            name: name.to_string(),
            bytes,
            alias: of.alias,
            made: of.made,
        });
    };
    let text_of = |token: &Token| &text[token.bytes.clone()];
    let mut at = 0usize;
    while at < tokens.len() {
        let token = &tokens[at];
        if token.depth != 0 {
            at += 1;
            continue;
        }
        let end = statement_end(&tokens, text, at);
        let bytes = token.bytes.start..tokens[end].bytes.end;
        let mut start = at;
        // What `export` and `export default` start.
        let mut exported_default = false;
        if tokens[start].word(text) == Some("export") {
            start += 1;
            if tokens.get(start).and_then(|token| token.word(text)) == Some("default") {
                exported_default = true;
                start += 1;
            }
        }
        if start > end {
            at = end + 1;
            continue;
        }
        let words: Vec<Option<&str>> = (start..=end.min(start + 4))
            .map(|index| tokens[index].word(text))
            .collect();
        let first = words.first().copied().flatten();
        let next_at = end + 1;
        // `export * from "x"`, `export * as y from "x"`, `export { a
        // as b } from "x"`, `export { a as b }`.
        if !exported_default && start > at {
            if tokens[start].is(text, "*") {
                let module = tokens[end..=end]
                    .iter()
                    .chain(tokens.get(end.saturating_sub(1)))
                    .find_map(|token| token.string(text));
                if let Some(module) = module {
                    if tokens
                        .get(start + 1)
                        .is_some_and(|token| token.word(text) == Some("as"))
                        && let Some(local) =
                            tokens.get(start + 2).and_then(|token| token.word(text))
                    {
                        taken.push(Import {
                            local: local.to_string(),
                            module,
                            name: None,
                        });
                    } else {
                        found.stars.push(module);
                    }
                }
                at = next_at;
                continue;
            }
            if tokens[start].is(text, "{") {
                let close = closing(&tokens, start);
                let from = tokens
                    .get(close + 1)
                    .filter(|token| token.word(text) == Some("from"))
                    .and_then(|_| tokens.get(close + 2))
                    .and_then(|token| token.string(text));
                let mut index = start + 1;
                while index < close {
                    let Some(name) = tokens[index].word(text) else {
                        index += 1;
                        continue;
                    };
                    let (local, past) = if tokens
                        .get(index + 1)
                        .is_some_and(|token| token.word(text) == Some("as"))
                    {
                        (
                            tokens
                                .get(index + 2)
                                .and_then(|token| token.word(text))
                                .unwrap_or(name),
                            index + 3,
                        )
                    } else {
                        (name, index + 1)
                    };
                    match &from {
                        Some(module) => taken.push(Import {
                            local: local.to_string(),
                            module: module.clone(),
                            name: Some(name.to_string()),
                        }),
                        None if local != name => found.values.push(ValueOutline {
                            name: local.to_string(),
                            bytes: bytes.clone(),
                            alias: Some(name.to_string()),
                            made: None,
                        }),
                        None => {}
                    }
                    index = past;
                }
                at = next_at;
                continue;
            }
        }
        // A class: `class X extends Y {`, after `export` or not.
        let class_at = if first == Some("class") {
            Some(start)
        } else if first == Some("abstract") && words.get(1).copied().flatten() == Some("class") {
            Some(start + 1)
        } else {
            None
        };
        if let Some(class_at) = class_at {
            let name = tokens
                .get(class_at + 1)
                .and_then(|token| token.word(text))
                .filter(|name| *name != "extends");
            if let Some(class) = class_from(&tokens, text, class_at, name.unwrap_or(DEFAULT)) {
                if exported_default && let Some(name) = name {
                    value(
                        &mut found,
                        &mut taken,
                        DEFAULT,
                        bytes.clone(),
                        Value {
                            alias: Some(name.to_string()),
                            made: None,
                            required: None,
                            loaded: false,
                        },
                    );
                }
                classes.push(class);
            }
            at = next_at;
            continue;
        }
        // `export default function f`: f, by the name `default` too.
        if exported_default {
            let mut index = start;
            if tokens[index].word(text) == Some("async") {
                index += 1;
            }
            if tokens[index].word(text) == Some("function") {
                let named = tokens
                    .get(index + 1)
                    .filter(|token| token.is(text, "*"))
                    .map_or(index + 1, |_| index + 2);
                match tokens.get(named).and_then(|token| token.word(text)) {
                    Some(name) => value(
                        &mut found,
                        &mut taken,
                        DEFAULT,
                        bytes.clone(),
                        Value {
                            alias: Some(name.to_string()),
                            made: None,
                            required: None,
                            loaded: false,
                        },
                    ),
                    None => found.values.push(ValueOutline {
                        name: DEFAULT.to_string(),
                        bytes: bytes.clone(),
                        alias: None,
                        made: None,
                    }),
                }
                at = next_at;
                continue;
            }
            let of = value_of(&tokens, text, start, end_of_value(&tokens, text, end));
            if of.alias.is_none() && of.made.is_none() && of.required.is_none() {
                found.values.push(ValueOutline {
                    name: DEFAULT.to_string(),
                    bytes: bytes.clone(),
                    alias: None,
                    made: None,
                });
            } else {
                value(&mut found, &mut taken, DEFAULT, bytes.clone(), of);
            }
            at = next_at;
            continue;
        }
        // `const x = ..`, each of several; `const X = class ..`.
        if matches!(first, Some("const" | "let" | "var")) {
            let mut index = start + 1;
            while index <= end {
                let Some(name) = tokens[index].word(text) else {
                    // A pattern: `const { a, b: c } = x`, each `x.a`.
                    if tokens[index].is(text, "{") {
                        let close = closing(&tokens, index);
                        if close < end
                            && tokens[close + 1].is(text, "=")
                            && let Some((of, after)) = chain_at(&tokens, text, close + 2)
                            && (after > end || tokens[after].is(text, ";"))
                            && of != "require"
                        {
                            let bytes_of = tokens[index].bytes.start..tokens[end].bytes.end;
                            for (first, last) in pieces(&tokens, text, index, close) {
                                let Some(key) = tokens[first].word(text) else {
                                    continue;
                                };
                                let name = if last == first + 2 && tokens[first + 1].is(text, ":") {
                                    tokens[last].word(text)
                                } else if last == first {
                                    Some(key)
                                } else {
                                    None
                                };
                                let Some(name) = name else {
                                    continue;
                                };
                                value(
                                    &mut found,
                                    &mut taken,
                                    name,
                                    bytes_of.clone(),
                                    Value {
                                        alias: Some(format!("{of}.{key}")),
                                        made: None,
                                        required: None,
                                        loaded: false,
                                    },
                                );
                            }
                        }
                    }
                    break;
                };
                if !tokens
                    .get(index + 1)
                    .is_some_and(|token| token.is(text, "="))
                {
                    // `let x;`, or `let x, y`.
                    index += 2;
                    continue;
                }
                // To the comma at this depth, or the end.
                let from = index + 2;
                let mut to = from;
                while to < end
                    && !(tokens[to + 1].is(text, ",") && tokens[to + 1].depth == token.depth)
                {
                    to += 1;
                }
                let to = end_of_value(&tokens, text, to);
                if tokens.get(from).and_then(|token| token.word(text)) == Some("class") {
                    if let Some(class) = class_from(&tokens, text, from, name) {
                        classes.push(class);
                    }
                } else {
                    // `var app = exports = module.exports = {}`.
                    let mut value_from = from;
                    let mut module_exports = false;
                    while let Some((chain, after)) = chain_at(&tokens, text, value_from) {
                        if after <= to && tokens[after].is(text, "=") {
                            if chain == "module.exports" || chain == "exports" {
                                module_exports = true;
                            }
                            value_from = after + 1;
                        } else {
                            break;
                        }
                    }
                    // An object written out is a class of its own.
                    if tokens
                        .get(value_from)
                        .is_some_and(|token| token.is(text, "{"))
                        && closing(&tokens, value_from) == to
                    {
                        objects.insert(
                            name.to_string(),
                            object_class(&tokens, text, value_from, name),
                        );
                    }
                    let of = value_of(&tokens, text, value_from, to);
                    let required = of.required.clone();
                    let bytes_of = tokens[index].bytes.start..tokens[to].bytes.end;
                    if required.is_none() || of.loaded {
                        value(&mut found, &mut taken, name, bytes_of.clone(), of);
                    } else if let Some((module, inner)) = required {
                        // `const x = require("m").y`: what the pack
                        // does not take as an import.
                        taken.push(Import {
                            local: name.to_string(),
                            module,
                            name: inner,
                        });
                    }
                    // After the name, so that it is there to be the default.
                    if module_exports {
                        value(
                            &mut found,
                            &mut taken,
                            DEFAULT,
                            bytes_of.clone(),
                            Value {
                                alias: Some(name.to_string()),
                                made: None,
                                required: None,
                                loaded: false,
                            },
                        );
                    }
                }
                index = to + 2;
            }
            at = next_at;
            continue;
        }
        // An assignment: `module.exports = ..`, `exports.x = ..`,
        // `X.prototype.y = ..`, `X.prototype = ..`.
        if let Some((chain, after)) = chain_at(&tokens, text, start)
            && after <= end
            && tokens[after].is(text, "=")
        {
            // Every name put in, then the value.
            let mut targets = vec![chain];
            let mut value_from = after + 1;
            while let Some((chain, after)) = chain_at(&tokens, text, value_from) {
                if after <= end && tokens[after].is(text, "=") {
                    targets.push(chain);
                    value_from = after + 1;
                } else {
                    break;
                }
            }
            let to = end_of_value(&tokens, text, end);
            for target in &targets {
                let exported = target
                    .strip_prefix("module.exports.")
                    .or_else(|| target.strip_prefix("exports."))
                    .filter(|name| !name.contains('.'));
                if target == "module.exports" || target == "exports" {
                    if tokens
                        .get(value_from)
                        .is_some_and(|token| token.is(text, "{"))
                        && closing(&tokens, value_from) == to
                    {
                        object(&tokens, text, value_from, &bytes, &mut found, &mut taken);
                    } else if tokens.get(value_from).and_then(|token| token.word(text))
                        == Some("class")
                    {
                        // `module.exports = class X {}`.
                        let named = tokens
                            .get(value_from + 1)
                            .and_then(|token| token.word(text))
                            .filter(|name| *name != "extends")
                            .unwrap_or(DEFAULT);
                        if let Some(class) = class_from(&tokens, text, value_from, named) {
                            classes.push(class);
                        }
                        if named != DEFAULT {
                            value(
                                &mut found,
                                &mut taken,
                                DEFAULT,
                                bytes.clone(),
                                Value {
                                    alias: Some(named.to_string()),
                                    made: None,
                                    required: None,
                                    loaded: false,
                                },
                            );
                        }
                    } else if function_at(&tokens, text, value_from, to) {
                        // `module.exports = function () {}`: the pack
                        // names the function `exports`.
                        value(
                            &mut found,
                            &mut taken,
                            DEFAULT,
                            bytes.clone(),
                            Value {
                                alias: Some("exports".to_string()),
                                made: None,
                                required: None,
                                loaded: false,
                            },
                        );
                    } else {
                        let of = value_of(&tokens, text, value_from, to);
                        if let Some((module, None)) = &of.required {
                            found.stars.push(module.clone());
                        }
                        value(&mut found, &mut taken, DEFAULT, bytes.clone(), of);
                    }
                } else if let Some(name) = exported {
                    let of = value_of(&tokens, text, value_from, to);
                    value(&mut found, &mut taken, name, bytes.clone(), of);
                } else if let Some((object, _)) = target
                    .split_once('.')
                    .filter(|(object, rest)| objects.contains_key(*object) && !rest.contains('.'))
                {
                    // `app.listen = function () {}` of `var app = {}`.
                    if let Some(class) = objects.get_mut(object) {
                        class.bytes.start = class.bytes.start.min(bytes.start);
                        class.bytes.end = class.bytes.end.max(bytes.end);
                    }
                } else if let Some((class, rest)) = target.split_once(".prototype") {
                    if class.contains('.') {
                        continue;
                    }
                    let entry = prototypes
                        .entry(class.to_string())
                        .or_insert((bytes.clone(), Vec::new()));
                    entry.0.start = entry.0.start.min(bytes.start);
                    entry.0.end = entry.0.end.max(bytes.end);
                    // `X.prototype = Object.create(Y.prototype)`.
                    if rest.is_empty() {
                        let inherits = (value_from..=to).find_map(|index| {
                            let (chain, _) = chain_at(&tokens, text, index)?;
                            chain.strip_suffix(".prototype").map(str::to_string)
                        });
                        if let Some(base) = inherits {
                            entry.1.push(base);
                        }
                    }
                }
            }
            at = next_at;
            continue;
        }
        // A call at the top: what inherits what, what a module hands
        // on, and a prototype put together.
        if let Some((chain, after)) = chain_at(&tokens, text, start)
            && after <= end
            && tokens[after].is(text, "(")
        {
            let close = closing(&tokens, after);
            let handed: Vec<(usize, usize)> = pieces(&tokens, text, after, close);
            let last = chain.rsplit('.').next().unwrap_or(&chain);
            let piece_chain = |piece: (usize, usize)| -> Option<String> {
                let (chain, past) = chain_at(&tokens, text, piece.0)?;
                (past == piece.1 + 1).then_some(chain)
            };
            match last {
                "inherits" | "inheritsLoose" | "_inherits" | "__extends" if handed.len() == 2 => {
                    if let (Some(class), Some(base)) =
                        (piece_chain(handed[0]), piece_chain(handed[1]))
                    {
                        bases_of.entry(class).or_default().push(base);
                    }
                }
                "setPrototypeOf" if handed.len() == 2 => {
                    if let (Some(class), Some(base)) =
                        (piece_chain(handed[0]), piece_chain(handed[1]))
                        && let (Some(class), Some(base)) = (
                            class.strip_suffix(".prototype"),
                            base.strip_suffix(".prototype"),
                        )
                    {
                        bases_of
                            .entry(class.to_string())
                            .or_default()
                            .push(base.to_string());
                    }
                }
                "__exportStar" | "__export" | "__reExport" if !handed.is_empty() => {
                    let of = value_of(&tokens, text, handed[0].0, handed[0].1);
                    if let Some((module, None)) = of.required {
                        found.stars.push(module);
                    } else if let Some(module) = (handed.len() > 1)
                        .then(|| value_of(&tokens, text, handed[1].0, handed[1].1).required)
                        .flatten()
                        .and_then(|(module, name)| name.is_none().then_some(module))
                    {
                        found.stars.push(module);
                    }
                }
                "defineProperty" if handed.len() == 3 => {
                    let target = piece_chain(handed[0]);
                    let name = tokens[handed[1].0].string(text);
                    if let (Some(target), Some(name)) = (target, name) {
                        if target == "exports" || target == "module.exports" {
                            // `{ get: function () { return m.x; } }`
                            // or `{ value: m.x }`.
                            let alias = (handed[2].0..=handed[2].1).find_map(|index| {
                                let word = tokens[index].word(text)?;
                                if word != "return" && word != "value" {
                                    return None;
                                }
                                let from = if word == "value" {
                                    index + 2
                                } else {
                                    index + 1
                                };
                                let (chain, past) = chain_at(&tokens, text, from)?;
                                let ends = tokens
                                    .get(past)
                                    .is_some_and(|token| matches!(text_of(token), ";" | "}" | ","));
                                ends.then_some(chain)
                            });
                            if let Some(alias) = alias {
                                value(
                                    &mut found,
                                    &mut taken,
                                    &name,
                                    bytes.clone(),
                                    Value {
                                        alias: Some(alias),
                                        made: None,
                                        required: None,
                                        loaded: false,
                                    },
                                );
                            }
                        } else if let Some(class) = target.strip_suffix(".prototype") {
                            let entry = prototypes
                                .entry(class.to_string())
                                .or_insert((bytes.clone(), Vec::new()));
                            entry.0.start = entry.0.start.min(bytes.start);
                            entry.0.end = entry.0.end.max(bytes.end);
                        }
                    }
                }
                "assign" | "extend" | "mixin" if handed.len() >= 2 => {
                    if let Some(target) = piece_chain(handed[0]) {
                        if let Some(class) = target.strip_suffix(".prototype") {
                            let entry = prototypes
                                .entry(class.to_string())
                                .or_insert((bytes.clone(), Vec::new()));
                            entry.0.start = entry.0.start.min(bytes.start);
                            entry.0.end = entry.0.end.max(bytes.end);
                        } else if target == "module.exports" || target == "exports" {
                            for piece in &handed[1..] {
                                if tokens[piece.0].is(text, "{") {
                                    object(&tokens, text, piece.0, &bytes, &mut found, &mut taken);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        at = next_at;
    }
    // Classes written out come first, in order; a class put together
    // from assignments spans from the first to the last of them, so it
    // is not written in any other: those come last, the latest first.
    classes.sort_by_key(|class| class.bytes.start);
    let written = classes.len();
    for (class, (bytes, bases)) in prototypes {
        let mut all = bases;
        all.extend(bases_of.remove(&class).unwrap_or_default());
        classes.push(ClassAt {
            name: class,
            bytes,
            bases: all,
            aliases: Vec::new(),
        });
    }
    classes.extend(objects.into_values());
    for class in &mut classes {
        if let Some(more) = bases_of.get(&class.name) {
            for base in more {
                if !class.bases.contains(base) {
                    class.bases.push(base.clone());
                }
            }
        }
    }
    classes[written..].sort_by_key(|class| std::cmp::Reverse(class.bytes.start));
    for class in classes {
        found.classes.push(ClassOutline {
            name: class.name,
            bytes: class.bytes,
            bases: class.bases,
            aliases: class.aliases,
        });
    }
    (found, taken)
}

/// Whether tokens `from..=to` are a function written out: `function
/// () {}`, `async function`, `(a) => ..`, `a => ..`.
fn function_at(tokens: &[Token], text: &str, from: usize, to: usize) -> bool {
    let mut at = from;
    if tokens.get(at).and_then(|token| token.word(text)) == Some("async") {
        at += 1;
    }
    match tokens.get(at) {
        Some(token) if token.word(text) == Some("function") => true,
        Some(token) if token.is(text, "(") => {
            let close = closing(tokens, at);
            close < to && tokens[close + 1].is(text, "=>")
        }
        Some(token) if token.kind == Kind::Word => at < to && tokens[at + 1].is(text, "=>"),
        _ => false,
    }
}

/// The last token of a value that ends at `end`: without a `;`.
fn end_of_value(tokens: &[Token], text: &str, end: usize) -> usize {
    if end > 0 && tokens[end].is(text, ";") {
        end - 1
    } else {
        end
    }
}

/// The things handed in the brackets that open at `open` and close
/// at `close`: each as its first and last token.
fn pieces(tokens: &[Token], text: &str, open: usize, close: usize) -> Vec<(usize, usize)> {
    let depth = tokens[open].depth + 1;
    let mut found = Vec::new();
    let mut start = open + 1;
    for (index, token) in tokens.iter().enumerate().take(close).skip(open + 1) {
        if token.depth == depth && token.is(text, ",") {
            if index > start {
                found.push((start, index - 1));
            }
            start = index + 1;
        }
    }
    if close > start {
        found.push((start, close - 1));
    }
    found
}

/// The names an object written out at `open` puts in what a module
/// exports: `{ a, b: c, d: require("./d"), ...require("./e") }`.
fn object(
    tokens: &[Token],
    text: &str,
    open: usize,
    bytes: &Range<usize>,
    found: &mut Outline,
    taken: &mut Vec<Import>,
) {
    let close = closing(tokens, open);
    for (first, last) in pieces(tokens, text, open, close) {
        if tokens[first].is(text, "...") {
            if let Some((module, None)) = value_of(tokens, text, first + 1, last).required {
                found.stars.push(module);
            }
            continue;
        }
        let Some(name) = tokens[first]
            .word(text)
            .map(str::to_string)
            .or_else(|| tokens[first].string(text))
        else {
            continue;
        };
        if first == last {
            continue;
        }
        if !tokens[first + 1].is(text, ":") {
            continue;
        }
        let of = value_of(tokens, text, first + 2, last);
        if let Some((module, inner)) = of.required {
            taken.push(Import {
                local: name,
                module,
                name: inner,
            });
        } else if let Some(alias) = of.alias.filter(|alias| *alias != name) {
            found.values.push(ValueOutline {
                name,
                bytes: bytes.clone(),
                alias: Some(alias),
                made: None,
            });
        }
    }
}

/// The class written at token `at` (`class`): its name, as given or
/// as `name`, and its bytes; what it extends is not kept here.
fn class_from(tokens: &[Token], text: &str, at: usize, name: &str) -> Option<ClassAt> {
    let open = (at..tokens.len())
        .find(|index| tokens[*index].is(text, "{") && tokens[*index].depth == tokens[at].depth)?;
    let close = closing(tokens, open);
    // `extends Base`, where Base is a chain of names.
    let bases = (at..open)
        .find(|index| tokens[*index].word(text) == Some("extends"))
        .and_then(|index| chain_at(tokens, text, index + 1))
        .filter(|(_, after)| *after == open || tokens[*after].is(text, "<"))
        .map(|(base, _)| vec![base])
        .unwrap_or_default();
    Some(ClassAt {
        name: name.to_string(),
        bytes: tokens[at].bytes.start..tokens[close].bytes.end,
        bases,
        aliases: Vec::new(),
    })
}

/// An object written out at `open`, at a module's top, put in `name`:
/// a class whose methods are the functions in it, and whose names
/// for others are what it puts for them (`{ a, b: c }`).
fn object_class(tokens: &[Token], text: &str, open: usize, name: &str) -> ClassAt {
    let close = closing(tokens, open);
    let mut aliases = Vec::new();
    for (first, last) in pieces(tokens, text, open, close) {
        let Some(key) = tokens[first].word(text) else {
            continue;
        };
        if first == last {
            aliases.push((key.to_string(), key.to_string()));
        } else if tokens[first + 1].is(text, ":")
            && let Some((chain, after)) = chain_at(tokens, text, first + 2)
            && after == last + 1
            && chain != key
        {
            aliases.push((key.to_string(), chain));
        }
    }
    ClassAt {
        name: name.to_string(),
        bytes: tokens[open].bytes.start..tokens[close].bytes.end,
        bases: Vec::new(),
        aliases,
    }
}

/// The names in `body` whose values are written to be made with
/// `new`: `const s = new Session()`, `this.pool = new Pool()`.
fn typed(body: &str) -> Vec<Typed> {
    let tokens = tokens(body);
    let mut found = Vec::new();
    for index in 0..tokens.len() {
        if !tokens[index].is(body, "=") || index == 0 {
            continue;
        }
        if tokens.get(index + 1).and_then(|token| token.word(body)) != Some("new") {
            continue;
        }
        let Some((made, after)) = chain_at(&tokens, body, index + 2) else {
            continue;
        };
        if !tokens.get(after).is_some_and(|token| token.is(body, "(")) {
            continue;
        }
        // The name before the `=`: `x`, or `this.x`.
        let Some(name) = tokens[index - 1].word(body) else {
            continue;
        };
        let on_self = index >= 3
            && tokens[index - 2].is(body, ".")
            && tokens[index - 3].word(body) == Some("this");
        if !on_self && index >= 2 && tokens[index - 2].is(body, ".") {
            continue;
        }
        found.push(Typed {
            name: name.to_string(),
            on_self,
            made,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_is_in_order() {
        let mut sorted = RUNTIME.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, RUNTIME);
        assert!(runtime("fs/promises") && runtime("node:test") && !runtime("axios"));
    }

    #[test]
    fn a_specifier_is_of_its_package() {
        assert_eq!(bare("axios"), Some("axios"));
        assert_eq!(bare("@scope/pkg/sub/x"), Some("@scope/pkg"));
        assert_eq!(bare("lodash/merge"), Some("lodash"));
        assert_eq!(bare("socket.io"), Some("socket.io"));
        assert_eq!(bare("./x"), None);
        let js = JavaScript::default();
        assert_eq!(
            js.package_of("a/node_modules/@s/b.#lib/x#js").as_deref(),
            Some("a/node_modules/@s/b")
        );
        assert_eq!(js.package_of("axios.#lib/x#js").as_deref(), Some("axios"));
        assert_eq!(
            split_module("axios.#lib/x#js"),
            ("axios", Some("lib/x.js".to_string()))
        );
    }

    #[test]
    fn exports_are_outlined() {
        let text = r#"'use strict';
const Client = require('./client');
const { quote } = require('./helpers');
const native = require('node-gyp-build')(__dirname);
const x_1 = __importDefault(require("axios"));
function fetchy(url) { return url; }
fetchy.get = function get(url) { return url; };
module.exports = fetchy;
module.exports.Client = Client;
exports.helper = require('./helper').help;
Object.defineProperty(exports, "bar", { enumerable: true, get: function () { return y_1.bar; } });
__exportStar(require("./z"), exports);
export { a as b, c } from './d';
export * from './e';
export * as ns from './f';
export { g as h };
export default function readAll(p) { return p; }
class Session extends Base {
  get(url) { return this.send(url); }
}
function Old() {}
Old.prototype.run = function run() {};
util.inherits(Old, EventEmitter);
"#;
        let (outline, taken) = outline(text);
        let values: Vec<String> = outline
            .values
            .iter()
            .map(|value| format!("{} {:?} {:?}", value.name, value.alias, value.made))
            .collect();
        assert_eq!(
            values,
            vec![
                "default Some(\"fetchy\") None",
                "bar Some(\"y_1.bar\") None",
                "h Some(\"g\") None",
                "default Some(\"readAll\") None",
            ]
        );
        let taken: Vec<String> = taken
            .iter()
            .map(|import| format!("{} {} {:?}", import.local, import.module, import.name))
            .collect();
        assert_eq!(
            taken,
            vec![
                "Client ./client None",
                "native #native None",
                "x_1 axios None",
                "helper ./helper Some(\"help\")",
                "b ./d Some(\"a\")",
                "c ./d Some(\"c\")",
                "ns ./f None",
            ]
        );
        assert_eq!(outline.stars, vec!["./z", "./e"]);
        let classes: Vec<String> = outline
            .classes
            .iter()
            .map(|class| format!("{} {:?}", class.name, class.bases))
            .collect();
        assert_eq!(
            classes,
            vec!["Session [\"Base\"]", "Old [\"EventEmitter\"]"]
        );
    }

    #[test]
    fn what_is_made_with_new_is_typed() {
        let typed: Vec<String> = typed(
            "function f() { const c = new Client(o); this.t = new lib.Transport(); x.y = new Z(); }",
        )
        .iter()
        .map(|one| format!("{} {} {}", one.name, one.on_self, one.made))
        .collect();
        assert_eq!(typed, vec!["c false Client", "t true lib.Transport"]);
    }

    #[test]
    fn strings_comments_and_templates_are_stepped_over() {
        let text = "const a = `x ${ { b: 1 }.b } y`; // }\n/* { */ const re = /[}]/g; class K {}";
        let (outline, _) = outline(text);
        assert_eq!(outline.classes.len(), 1);
        assert_eq!(
            specifiers("import x from './a'; require(\"./b\"); import('./c')"),
            vec!["./a", "./b", "./c"]
        );
    }
}
