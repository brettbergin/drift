//! Go's packages: where a module is (the folder's `go.mod`, its
//! `vendor/`, the module cache), which of its files are read, and
//! what reading them comes to. No `go` is run: a module is a folder
//! of `.go` files.
//!
//! - **Which module.** An import whose first part has a dot
//!   (`github.com/go-resty/resty/v2`) and that is not under one of
//!   the folder's own modules is a package of a module. The module is
//!   the longest `require` (or `replace`) of the folder's `go.mod`
//!   files the path starts with; with none, it is guessed from the
//!   host (`github.com/a/b`, with a `/vN` after it).
//! - **Where.** A `replace` with a path is that folder (in the
//!   folder: the folder's own code); one with a version is that
//!   module at that version. Then `vendor/<module>` of the folder, a
//!   folder listed in `[dependencies] go` of `.drift/flow.toml` (laid
//!   out as `vendor/` or as the module cache), and the module cache:
//!   `$GOMODCACHE`, else `$GOPATH/pkg/mod`, else `~/go/pkg/mod`,
//!   where a module is `<path>@<version>` with each capital written
//!   `!` and the small letter. The version is the folder's `go.mod`'s,
//!   else one a module read so far requires, else the highest there.
//! - **What is read.** Every `.go` file of the module but its tests
//!   (`_test.go`), `testdata`, `vendor`, examples, folders that start
//!   with `.` or `_`, and modules inside it; and a file built only for
//!   another system (`_windows.go`, `//go:build js`): what is kept is
//!   built for Linux or a Mac, or for any.
//!
//! **Reading.** A module is one package of the lock (its path), and
//! each folder of it one module of [`PackageRead`] (its import path).
//! A function is a place, a method `Type.Method`, a named type a
//! class with its methods and what it embeds. Go says the type of
//! nearly every value, so a call is followed by it: a receiver, what
//! a function is handed, `x := &T{}`, `x := pkg.NewT()` by what
//! `NewT` is written to give back, `var x T`, a field of a struct, a
//! method's result in a chain (`c.R().Get`). A method of one of the
//! standard library's types is the table's door when the table names
//! it (`http.Client.Do`), and then certainly. What is called on a
//! value of no known type, or of an interface, is followed by the
//! method's name with Python's safeguards; a function in a field
//! (`cfg.DialFunc(..)`) and a method value handed on
//! (`d.DialContext`) are not followed.
//!
//! **Constructors.** A function called from outside that gives back
//! a type of its module (`func New() *Client`) has the effects of the
//! type too, all of its methods, as a class called in Python has:
//! `c := resty.New(); c.R().Get(url)` calls methods on values, which
//! are no sites, and the call of `resty.New` is the one there is.
//! What it reaches only through the type's methods is not certain
//! (`StepHow::Made`): which are called on the value is not followed.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use super::{
    Binding, ClassRead, Edge, Environment, File, Got, Held, Located, Locator, ModuleRead, Outline,
    PackageBounds, PackageRead, PlaceRead, Seed, Source, Sources, Step, StepHow, Typed,
};

// ---- Which module, and where ----

/// The first part of each of the standard library's import paths, and
/// `C` (cgo). A path that starts with one is the runtime's.
const RUNTIME: &[&str] = &[
    "C",
    "archive",
    "bufio",
    "builtin",
    "bytes",
    "cmp",
    "compress",
    "container",
    "context",
    "crypto",
    "database",
    "debug",
    "embed",
    "encoding",
    "errors",
    "expvar",
    "flag",
    "fmt",
    "go",
    "hash",
    "html",
    "image",
    "index",
    "internal",
    "io",
    "iter",
    "log",
    "maps",
    "math",
    "mime",
    "net",
    "os",
    "path",
    "plugin",
    "reflect",
    "regexp",
    "runtime",
    "slices",
    "sort",
    "strconv",
    "strings",
    "structs",
    "sync",
    "syscall",
    "testing",
    "text",
    "time",
    "unicode",
    "unique",
    "unsafe",
    "weak",
];

/// What a `go.mod` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GoMod {
    /// The module it is.
    pub(super) module: Option<String>,
    /// Each module it requires, and the version.
    pub(super) requires: Vec<(String, String)>,
    /// Each `replace`: the module (and the version, if one is said),
    /// and what it is replaced by: a module and a version, or a path
    /// with no version.
    pub(super) replaces: Vec<Replace>,
}

/// One `replace` of a `go.mod`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Replace {
    pub(super) old: String,
    pub(super) old_version: Option<String>,
    pub(super) new: String,
    pub(super) new_version: Option<String>,
}

impl Replace {
    /// Whether what it is replaced by is a folder.
    fn local(&self) -> bool {
        self.new.starts_with("./")
            || self.new.starts_with("../")
            || self.new.starts_with('/')
            || self.new == "."
            || self.new == ".."
    }
}

/// The words of a `go.mod` line, without its comment, unquoted.
fn words(line: &str) -> Vec<String> {
    let line = line.split("//").next().unwrap_or(line);
    line.split_whitespace()
        .map(|word| word.trim_matches(['"', '`']).to_string())
        .filter(|word| !word.is_empty())
        .collect()
}

impl GoMod {
    /// What `text`, a `go.mod`, says. What it does not say plainly is
    /// left out.
    pub(super) fn parse(text: &str) -> Self {
        let mut found = Self::default();
        let mut block: Option<String> = None;
        for line in text.lines() {
            let mut said = words(line);
            if said.is_empty() {
                continue;
            }
            if block.is_some() && said[0] == ")" {
                block = None;
                continue;
            }
            let verb = match &block {
                Some(verb) => verb.clone(),
                None => {
                    let verb = said.remove(0);
                    if said.first().map(String::as_str) == Some("(") {
                        block = Some(verb);
                        continue;
                    }
                    verb
                }
            };
            match verb.as_str() {
                "module" => {
                    if let Some(module) = said.first() {
                        found.module = Some(module.clone());
                    }
                }
                "require" if said.len() >= 2 => {
                    found.requires.push((said[0].clone(), said[1].clone()));
                }
                "replace" => {
                    let Some(arrow) = said.iter().position(|word| word == "=>") else {
                        continue;
                    };
                    let (before, after) = (&said[..arrow], &said[arrow + 1..]);
                    let (Some(old), Some(new)) = (before.first(), after.first()) else {
                        continue;
                    };
                    found.replaces.push(Replace {
                        old: old.clone(),
                        old_version: before.get(1).cloned(),
                        new: new.clone(),
                        new_version: after.get(1).cloned(),
                    });
                }
                _ => {}
            }
        }
        found
    }
}

/// `path` as the module cache writes it: a capital as `!` and the
/// small letter.
pub(super) fn encoded(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for character in path.chars() {
        if character.is_ascii_uppercase() {
            out.push('!');
            out.push(character.to_ascii_lowercase());
        } else {
            out.push(character);
        }
    }
    out
}

/// `path` as the module cache writes it, read back.
fn decoded(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut capital = false;
    for character in path.chars() {
        if character == '!' {
            capital = true;
        } else if capital {
            out.push(character.to_ascii_uppercase());
            capital = false;
        } else {
            out.push(character);
        }
    }
    out
}

/// A version's numbers, to tell the higher: `v1.2.3-pre` is
/// `[1, 2, 3]` and is lower than `v1.2.3`.
fn version_key(version: &str) -> (Vec<u64>, bool, String) {
    let version = version.trim_start_matches('v');
    let (core, pre) = match version.split_once(['-', '+']) {
        Some((core, rest)) => (core, !rest.starts_with("incompatible")),
        None => (version, false),
    };
    let numbers = core
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect();
    (numbers, !pre, version.to_string())
}

/// The module an import path is likely of, where nothing says: by
/// how its host lays out what it holds.
fn guessed_module(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    let take = match parts[0] {
        "github.com" | "gitlab.com" | "bitbucket.org" | "golang.org" | "codeberg.org" => 3,
        "gopkg.in" => {
            if parts.get(1).is_some_and(|part| part.contains(".v")) {
                2
            } else {
                3
            }
        }
        "google.golang.org" | "go.uber.org" | "go.opentelemetry.io" | "k8s.io" | "go.etcd.io" => 2,
        _ => parts.len(),
    };
    let mut take = take.min(parts.len());
    // A major version after it is the module's.
    if let Some(next) = parts.get(take)
        && next.len() > 1
        && next.starts_with('v')
        && next[1..].bytes().all(|byte| byte.is_ascii_digit())
    {
        take += 1;
    }
    parts[..take].join("/")
}

/// Whether `path` is `module` or a package of it.
fn under(path: &str, module: &str) -> bool {
    path.strip_prefix(module)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The `go.mod` files of the folder at `folder`, nearest first, as far
/// as a few folders in: what each says, and the folder it is in.
fn folder_mods(folder: &Path) -> Vec<(PathBuf, GoMod)> {
    let mut found = Vec::new();
    let mut level = vec![folder.to_path_buf()];
    for _ in 0..4 {
        let mut next = Vec::new();
        for at in level {
            if let Ok(text) = fs::read_to_string(at.join("go.mod")) {
                found.push((at.clone(), GoMod::parse(&text)));
            }
            let mut inside: Vec<PathBuf> = fs::read_dir(&at)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.is_dir()
                        && path.file_name().is_some_and(|name| {
                            let name = name.to_string_lossy();
                            !name.starts_with(['.', '_'])
                                && !matches!(
                                    name.as_ref(),
                                    "vendor" | "node_modules" | "testdata" | "target"
                                )
                        })
                })
                .collect();
            inside.sort();
            next.extend(inside);
        }
        if next.len() > 400 {
            break;
        }
        level = next;
    }
    found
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

/// Go's packages, for a folder or for none.
#[derive(Default)]
pub(crate) struct Go {
    /// The folder, if this is for one.
    folder: Option<PathBuf>,
    /// The modules the folder is.
    own: Vec<String>,
    /// What the folder's `go.mod` files require, the nearest first.
    requires: Vec<(String, String)>,
    /// What they replace, each with the folder its `go.mod` is in.
    replaces: Vec<(Replace, PathBuf)>,
    /// What the modules found so far require, as their `go.mod`
    /// files say: a version for one the folder's do not name.
    learned: Mutex<BTreeMap<String, String>>,
    /// The import paths of each module that are imported, by the
    /// folder or by a module read: only those packages of it, and
    /// what they import of it, are read.
    wanted: Mutex<BTreeMap<String, BTreeSet<String>>>,
}

impl Go {
    fn for_folder(folder: &Path) -> Self {
        let mut made = Self {
            folder: Some(normal(folder)),
            ..Self::default()
        };
        for (at, said) in folder_mods(folder) {
            if let Some(module) = said.module {
                made.own.push(module);
            }
            made.requires.extend(said.requires);
            made.replaces.extend(
                said.replaces
                    .into_iter()
                    .map(|replace| (replace, at.clone())),
            );
        }
        made
    }

    /// The module `path`, an import path, is of: one the folder says,
    /// one a module found so far says, or one guessed.
    fn module_of(&self, path: &str, also: &[(String, String)]) -> String {
        let learned = self.learned.lock().unwrap_or_else(PoisonError::into_inner);
        self.own
            .iter()
            .chain(self.requires.iter().map(|(module, _)| module))
            .chain(self.replaces.iter().map(|(replace, _)| &replace.old))
            .chain(also.iter().map(|(module, _)| module))
            .chain(learned.keys())
            .filter(|module| under(path, module))
            .max_by_key(|module| module.len())
            .cloned()
            .unwrap_or_else(|| guessed_module(path))
    }

    /// The version of `module` the folder builds with, as far as is
    /// said.
    fn version_of(&self, module: &str) -> Option<String> {
        self.requires
            .iter()
            .find(|(had, _)| had == module)
            .map(|(_, version)| version.clone())
            .or_else(|| {
                self.learned
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(module)
                    .cloned()
            })
    }

    /// Takes in what the `go.mod` of a module found says it requires.
    fn learn(&self, dir: &Path) {
        let Ok(text) = fs::read_to_string(dir.join("go.mod")) else {
            return;
        };
        let said = GoMod::parse(&text);
        let mut learned = self.learned.lock().unwrap_or_else(PoisonError::into_inner);
        for (module, version) in said.requires {
            let higher = learned
                .get(&module)
                .is_none_or(|had| version_key(&version) > version_key(had));
            if higher {
                learned.insert(module, version);
            }
        }
    }

    /// The folder of `module` at `version` in the module cache at
    /// `cache`; with no version, the highest there.
    fn in_cache(cache: &Path, module: &str, version: Option<&str>) -> Option<(PathBuf, String)> {
        let encoded_module = encoded(module);
        if let Some(version) = version {
            let dir = cache.join(format!("{encoded_module}@{}", encoded(version)));
            return dir.is_dir().then(|| (dir, version.to_string()));
        }
        let (parent, last) = match encoded_module.rsplit_once('/') {
            Some((parent, last)) => (cache.join(parent), last.to_string()),
            None => (cache.to_path_buf(), encoded_module.clone()),
        };
        fs::read_dir(parent)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let version = name.strip_prefix(&format!("{last}@"))?.to_string();
                entry
                    .path()
                    .is_dir()
                    .then(|| (entry.path(), decoded(&version)))
            })
            .max_by_key(|(_, version)| version_key(version))
    }
}

/// The module caches for `environment`, the first to look in first.
fn caches(environment: &Environment) -> Vec<PathBuf> {
    if let Some(cache) = &environment.go_mod_cache {
        return vec![cache.clone()];
    }
    if let Some(path) = &environment.go_path {
        return vec![path.join("pkg").join("mod")];
    }
    environment
        .home
        .iter()
        .map(|home| home.join("go").join("pkg").join("mod"))
        .collect()
}

/// Whether a file named `name` is built for Linux or a Mac by its
/// name: `x_GOOS.go`, `x_GOARCH.go` and `x_GOOS_GOARCH.go` for another
/// system or machine are not.
fn built_by_name(name: &str) -> bool {
    const OTHER: &[&str] = &[
        "windows",
        "js",
        "wasm",
        "wasip1",
        "plan9",
        "solaris",
        "aix",
        "android",
        "ios",
        "illumos",
        "netbsd",
        "openbsd",
        "freebsd",
        "dragonfly",
        "zos",
        "hurd",
        "nacl",
        "386",
        "arm",
        "mips",
        "mipsle",
        "mips64",
        "mips64le",
        "ppc64",
        "ppc64le",
        "riscv64",
        "s390x",
        "loong64",
        "wasm32",
    ];
    let stem = name.trim_end_matches(".go");
    let parts: Vec<&str> = stem.split('_').collect();
    if parts.len() < 2 {
        return true;
    }
    let last = parts[parts.len() - 1];
    let before = if parts.len() > 2 {
        parts[parts.len() - 2]
    } else {
        ""
    };
    const ARCHES: &[&str] = &["amd64", "arm64", "386", "arm", "wasm", "riscv64", "s390x"];
    !(OTHER.contains(&last) || (OTHER.contains(&before) && ARCHES.contains(&last)))
}

/// Whether a tag of a `//go:build` line holds where what is read is
/// built: Linux or a Mac, on a 64-bit machine, with cgo, by any Go.
fn tag(tag: &str) -> bool {
    matches!(
        tag,
        "linux" | "darwin" | "unix" | "amd64" | "arm64" | "cgo" | "gc"
    ) || tag
        .strip_prefix("go1.")
        .is_some_and(|minor| minor.parse::<u32>().is_ok_and(|minor| minor <= 40))
}

/// What a `//go:build` expression comes to.
fn constraint(expression: &str) -> bool {
    let tokens: Vec<String> = {
        let mut tokens = Vec::new();
        let mut word = String::new();
        let mut chars = expression.chars().peekable();
        while let Some(character) = chars.next() {
            let pushed = |word: &mut String, tokens: &mut Vec<String>| {
                if !word.is_empty() {
                    tokens.push(std::mem::take(word));
                }
            };
            match character {
                '(' | ')' | '!' => {
                    pushed(&mut word, &mut tokens);
                    tokens.push(character.to_string());
                }
                '&' | '|' => {
                    pushed(&mut word, &mut tokens);
                    if chars.peek() == Some(&character) {
                        chars.next();
                    }
                    tokens.push(format!("{character}{character}"));
                }
                _ if character.is_whitespace() => pushed(&mut word, &mut tokens),
                _ => word.push(character),
            }
        }
        if !word.is_empty() {
            tokens.push(word);
        }
        tokens
    };
    fn or(tokens: &[String], at: &mut usize) -> bool {
        let mut value = and(tokens, at);
        while tokens.get(*at).map(String::as_str) == Some("||") {
            *at += 1;
            value |= and(tokens, at);
        }
        value
    }
    fn and(tokens: &[String], at: &mut usize) -> bool {
        let mut value = not(tokens, at);
        while tokens.get(*at).map(String::as_str) == Some("&&") {
            *at += 1;
            value &= not(tokens, at);
        }
        value
    }
    fn not(tokens: &[String], at: &mut usize) -> bool {
        match tokens.get(*at).map(String::as_str) {
            Some("!") => {
                *at += 1;
                !not(tokens, at)
            }
            Some("(") => {
                *at += 1;
                let value = or(tokens, at);
                if tokens.get(*at).map(String::as_str) == Some(")") {
                    *at += 1;
                }
                value
            }
            Some(word) => {
                *at += 1;
                tag(word)
            }
            None => true,
        }
    }
    let mut at = 0;
    or(&tokens, &mut at)
}

/// Whether the file `text` is built where what is read is, by its
/// `//go:build` line, the one before its `package`.
fn built(text: &str) -> bool {
    for line in text.lines() {
        let line = line.trim();
        if let Some(expression) = line.strip_prefix("//go:build") {
            return constraint(expression.trim());
        }
        if line.starts_with("package ") {
            break;
        }
    }
    true
}

impl Locator for Go {
    fn language(&self) -> &'static str {
        "go"
    }

    fn family(&self) -> &'static str {
        "go"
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
        for cache in caches(environment) {
            add(cache);
        }
        roots
    }

    fn locate(&self, roots: &[PathBuf], name: &str) -> Option<Located> {
        if name.is_empty() || self.runtime(name) {
            return None;
        }
        // What the folder replaces it with.
        let replaced = self.replaces.iter().find(|(replace, _)| {
            replace.old == name
                && replace
                    .old_version
                    .as_ref()
                    .is_none_or(|version| self.version_of(name).as_ref() == Some(version))
        });
        let mut wanted_module = name.to_string();
        let mut wanted_version = self.version_of(name);
        if let Some((replace, at)) = replaced {
            if replace.local() {
                let dir = normal(&at.join(&replace.new));
                let inside = self
                    .folder
                    .as_ref()
                    .is_some_and(|folder| dir.starts_with(folder));
                if inside || !dir.is_dir() {
                    return None;
                }
                self.learn(&dir);
                return Some(Located {
                    name: name.to_string(),
                    version: None,
                    distribution: None,
                    root: dir.clone(),
                    held: Held::Folder(dir),
                });
            }
            wanted_module = replace.new.clone();
            wanted_version = replace.new_version.clone().or(wanted_version);
        }
        for root in roots {
            // Laid out as `vendor/`: the module's packages by path.
            let vendored = root.join(&wanted_module);
            if vendored.is_dir() && !root.join(encoded(&wanted_module)).ends_with("@") {
                let listed = fs::read_to_string(root.join("modules.txt")).unwrap_or_default();
                let version = listed.lines().find_map(|line| {
                    let said = words(line.strip_prefix("# ")?);
                    (said.first() == Some(&wanted_module))
                        .then(|| said.get(1).cloned())
                        .flatten()
                });
                if version.is_some() || dir_holds_go(&vendored) {
                    return Some(Located {
                        name: name.to_string(),
                        version: version.or(wanted_version),
                        distribution: (wanted_module != name).then(|| wanted_module.clone()),
                        root: root.clone(),
                        held: Held::Folder(vendored),
                    });
                }
            }
            // Laid out as the module cache.
            if let Some((dir, version)) =
                Self::in_cache(root, &wanted_module, wanted_version.as_deref())
            {
                self.learn(&dir);
                return Some(Located {
                    name: name.to_string(),
                    version: Some(version),
                    distribution: (wanted_module != name).then(|| wanted_module.clone()),
                    root: root.clone(),
                    held: Held::Folder(dir),
                });
            }
        }
        None
    }

    fn package_of(&self, module: &str) -> Option<String> {
        let first = module.split('/').next()?;
        if first.is_empty() || module.starts_with('.') {
            return None;
        }
        if self.runtime(first) {
            return Some(first.to_string());
        }
        let found = self.module_of(module, &[]);
        self.wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(found.clone())
            .or_default()
            .insert(module.to_string());
        Some(found)
    }

    fn runtime(&self, name: &str) -> bool {
        let first = name.split('/').next().unwrap_or(name);
        let first = first.split('.').next().unwrap_or(first);
        // A path whose first part has no dot is the standard
        // library's, or the toolchain's own.
        RUNTIME.contains(&first) && !name.split('/').next().unwrap_or("").contains('.')
    }

    fn own(&self, name: &str, _paths: &mut dyn Iterator<Item = &str>) -> (bool, bool) {
        let own = self.own.iter().any(|module| under(name, module))
            || self.replaces.iter().any(|(replace, at)| {
                replace.old == name
                    && replace.local()
                    && self
                        .folder
                        .as_ref()
                        .is_some_and(|folder| normal(&at.join(&replace.new)).starts_with(folder))
            });
        (own, own)
    }

    fn sources(&self, located: &Located, bounds: &PackageBounds) -> Sources {
        let mut sources = Sources::default();
        let Held::Folder(top) = &located.held else {
            return sources;
        };
        let shown = match &located.version {
            Some(version) => format!("{}@{version}", located.name),
            None => located.name.clone(),
        };
        // Each package of the module: its folder from the top, and
        // its files that are built here, each with its head.
        let mut packages: BTreeMap<String, Vec<(PathBuf, String, String)>> = BTreeMap::new();
        let mut level: Vec<PathBuf> = vec![top.clone()];
        while !level.is_empty() {
            let mut next: Vec<PathBuf> = Vec::new();
            for folder in &level {
                let mut entries: Vec<PathBuf> = fs::read_dir(folder)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .collect();
                entries.sort();
                for path in entries {
                    let Some(last) = path.file_name().map(|name| name.to_string_lossy()) else {
                        continue;
                    };
                    let inside = path
                        .strip_prefix(top)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    if path.is_dir() {
                        let skipped = last.starts_with(['.', '_'])
                            || matches!(
                                last.as_ref(),
                                "testdata" | "vendor" | "examples" | "example"
                            )
                            // A module inside the module is another.
                            || path.join("go.mod").is_file();
                        if !skipped {
                            next.push(path);
                        }
                        continue;
                    }
                    if !last.ends_with(".go") || last.ends_with("_test.go") || !built_by_name(&last)
                    {
                        continue;
                    }
                    // The `//go:build` line and the imports are near
                    // the top.
                    let head = read_head(&path);
                    if !built(&head) {
                        continue;
                    }
                    let folder = inside.rsplit_once('/').map_or("", |(folder, _)| folder);
                    packages.entry(folder.to_string()).or_default().push((
                        path.clone(),
                        inside.clone(),
                        head,
                    ));
                }
            }
            level = next;
        }
        let path_of = |folder: &str| {
            if folder.is_empty() {
                located.name.clone()
            } else {
                format!("{}/{folder}", located.name)
            }
        };
        // Only the packages imported, and what they import of the
        // module; all of it where nothing says which are.
        let said = fs::read_to_string(top.join("go.mod"))
            .map(|text| GoMod::parse(&text))
            .unwrap_or_default();
        let asked: BTreeSet<String> = self
            .wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&located.name)
            .cloned()
            .unwrap_or_default();
        let mut queue: Vec<String> = asked
            .iter()
            .filter_map(|path| {
                let folder = path.strip_prefix(&located.name)?.trim_start_matches('/');
                packages.contains_key(folder).then(|| folder.to_string())
            })
            .collect();
        if queue.is_empty() {
            queue = packages.keys().cloned().collect();
        }
        let mut taken: BTreeSet<String> = BTreeSet::new();
        while let Some(folder) = queue.pop() {
            if !taken.insert(folder.clone()) {
                continue;
            }
            for (_, _, head) in &packages[&folder] {
                for import in imports_of(head) {
                    if under(&import, &located.name) {
                        let inner = import[located.name.len()..].trim_start_matches('/');
                        if packages.contains_key(inner) && !taken.contains(inner) {
                            queue.push(inner.to_string());
                        }
                    } else if !self.runtime(&import) {
                        let module = self.module_of(&import, &said.requires);
                        self.wanted
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .entry(module)
                            .or_default()
                            .insert(import);
                    }
                }
            }
        }
        let (mut bytes, mut left_out) = (0u64, 0usize);
        for folder in taken {
            for (path, inside, _) in &packages[&folder] {
                let size = fs::metadata(path).map_or(0, |data| data.len());
                if sources.files.len() >= bounds.files || bytes + size > bounds.bytes {
                    left_out += 1;
                    continue;
                }
                bytes += size;
                sources.files.push(Source {
                    path: format!("{shown}/{inside}"),
                    module: path_of(&folder),
                    package: true,
                    file: path.clone(),
                });
            }
        }
        if left_out > 0 {
            sources.cut = Some(format!(
                "{left_out} files of {} were not read: at most {} files and {} bytes of one \
                 package are",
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
        let said = fs::read_to_string(dir.join("go.mod"))
            .map(|text| GoMod::parse(&text))
            .unwrap_or_default();
        let module_of = |path: &str| self.module_of(path, &said.requires);
        Some(read_module(
            &located.name,
            sources,
            files,
            doors,
            bounds,
            &module_of,
        ))
    }
}

/// The start of the file at `path`, as far as its `package` line
/// is likely to be.
fn read_head(path: &Path) -> String {
    use std::io::Read;
    let Ok(mut file) = fs::File::open(path) else {
        return String::new();
    };
    let mut head: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 8192];
    // To the first declaration after the imports, or 64 KiB.
    while head.len() < 64 * 1024 {
        let read = file.read(&mut chunk).unwrap_or(0);
        if read == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..read]);
        let text = String::from_utf8_lossy(&head);
        if ["\nfunc ", "\ntype ", "\nvar ", "\nconst "]
            .iter()
            .any(|lead| text.contains(lead))
        {
            break;
        }
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// The paths `head`, the start of a file of Go, imports.
fn imports_of(head: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut block = false;
    let quoted = |line: &str| -> Option<String> {
        let start = line.find('"')?;
        let end = line[start + 1..].find('"')?;
        Some(line[start + 1..start + 1 + end].to_string())
    };
    for line in head.lines() {
        let line = line.split("//").next().unwrap_or(line).trim();
        if block {
            if line.starts_with(')') {
                block = false;
            } else if let Some(path) = quoted(line) {
                found.push(path);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("import") {
            let rest = rest.trim_start();
            if rest.starts_with('(') {
                block = true;
                if let Some(path) = quoted(rest) {
                    found.push(path);
                }
            } else if let Some(path) = quoted(rest) {
                found.push(path);
            }
        } else if ["func ", "type ", "var ", "const "]
            .iter()
            .any(|lead| line.starts_with(lead))
        {
            break;
        }
    }
    found
}

/// Whether `dir` holds a `.go` file, itself or a few folders in.
fn dir_holds_go(dir: &Path) -> bool {
    fn holds(dir: &Path, depth: usize) -> bool {
        let Ok(entries) = fs::read_dir(dir) else {
            return false;
        };
        let mut folders = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ending| ending == "go") {
                return true;
            }
            if path.is_dir() {
                folders.push(path);
            }
        }
        depth > 0 && folders.iter().any(|path| holds(path, depth - 1))
    }
    holds(dir, 3)
}

// ---- What a file of Go says, read from its text ----

/// `text` with each comment, and what is between quotes, written as
/// spaces: the same bytes where code is, so that brackets and words
/// are found in it alone.
pub(super) fn blank(text: &str, rust: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut at = 0;
    let space = |out: &mut Vec<u8>, from: usize, to: usize| {
        for byte in &mut out[from..to] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    while at < bytes.len() {
        let byte = bytes[at];
        let next = bytes.get(at + 1).copied();
        if byte == b'/' && next == Some(b'/') {
            let end = text[at..].find('\n').map_or(bytes.len(), |end| at + end);
            space(&mut out, at, end);
            at = end;
        } else if byte == b'/' && next == Some(b'*') {
            let mut end = at + 2;
            let mut deep = 1;
            while end < bytes.len() && deep > 0 {
                if rust && bytes[end..].starts_with(b"/*") {
                    deep += 1;
                    end += 2;
                } else if bytes[end..].starts_with(b"*/") {
                    deep -= 1;
                    end += 2;
                } else {
                    end += 1;
                }
            }
            let end = end.min(bytes.len());
            space(&mut out, at, end);
            at = end;
        } else if rust
            && byte == b'r'
            && (at == 0
                || !is_word(bytes[at - 1])
                || (bytes[at - 1] == b'b' && (at < 2 || !is_word(bytes[at - 2]))))
            && matches!(next, Some(b'"' | b'#'))
        {
            // A raw string: `r"..."`, `r#"..."#`.
            let hashes = bytes[at + 1..]
                .iter()
                .take_while(|byte| **byte == b'#')
                .count();
            if bytes.get(at + 1 + hashes) != Some(&b'"') {
                at += 1;
                continue;
            }
            let close = format!("\"{}", "#".repeat(hashes));
            let from = at + 2 + hashes;
            let end = text[from..]
                .find(&close)
                .map_or(bytes.len(), |end| from + end);
            space(&mut out, from, end);
            at = (end + close.len()).min(bytes.len());
        } else if rust && byte == b'\'' {
            // A character (`'"'`, `'\''`), or a lifetime (`'a`).
            let width = text[at + 1..].chars().next().map_or(1, char::len_utf8);
            let end = if next == Some(b'\\') {
                text.get(at + 3..)
                    .and_then(|rest| rest.find('\''))
                    .map(|end| at + 3 + end)
            } else {
                (bytes.get(at + 1 + width) == Some(&b'\'')).then_some(at + 1 + width)
            };
            match end {
                Some(end) if end - at <= 12 => {
                    space(&mut out, at + 1, end);
                    at = end + 1;
                }
                _ => at += 1,
            }
        } else if byte == b'"' {
            let mut end = at + 1;
            while end < bytes.len() && bytes[end] != b'"' {
                if bytes[end] == b'\\' {
                    end += 1;
                }
                if !rust && bytes.get(end) == Some(&b'\n') {
                    break;
                }
                end += 1;
            }
            let end = end.min(bytes.len());
            space(&mut out, at + 1, end);
            at = end + 1;
        } else if byte == b'`' && !rust {
            let end = text[at + 1..]
                .find('`')
                .map_or(bytes.len(), |end| at + 1 + end);
            space(&mut out, at + 1, end);
            at = end + 1;
        } else if byte == b'\'' && !rust {
            let mut end = at + 1;
            while end < bytes.len() && bytes[end] != b'\'' && bytes[end] != b'\n' {
                if bytes[end] == b'\\' {
                    end += 1;
                }
                end += 1;
            }
            let end = end.min(bytes.len());
            space(&mut out, at + 1, end);
            at = end + 1;
        } else {
            at += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

pub(super) fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// Where the bracket that opens at `open` of `text` (blanked) closes:
/// the byte after it.
pub(super) fn closing(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut deep = 0usize;
    for (at, byte) in bytes.iter().enumerate().skip(open) {
        match byte {
            b'(' | b'[' | b'{' => deep += 1,
            b')' | b']' | b'}' => {
                deep = deep.checked_sub(1)?;
                if deep == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// `text` split at each `separator` outside brackets.
pub(super) fn split_top(text: &str, separator: u8) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut deep = 0i32;
    let mut from = 0;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'(' | b'[' | b'{' | b'<' if separator != b'<' => {
                if byte != b'<' {
                    deep += 1;
                }
            }
            b')' | b']' | b'}' => deep -= 1,
            _ if byte == separator && deep == 0 => {
                parts.push(&text[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts
}

/// The word that starts at `at` of `text`, and where it ends.
fn word_at(text: &str, at: usize) -> (&str, usize) {
    let bytes = text.as_bytes();
    let mut end = at;
    while end < bytes.len() && is_word(bytes[end]) {
        end += 1;
    }
    (&text[at..end], end)
}

fn skip_space(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    while at < bytes.len() && bytes[at].is_ascii_whitespace() {
        at += 1;
    }
    at
}

/// A type as a file writes it, with no pointer, slice or map: its
/// package as written (empty for the file's own) and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    qualifier: String,
    name: String,
}

/// The types a value of which has no methods of a package's.
const BUILTIN_TYPES: &[&str] = &[
    "bool",
    "byte",
    "rune",
    "string",
    "error",
    "any",
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
    "float32",
    "float64",
    "complex64",
    "complex128",
    "interface",
    "struct",
    "func",
    "chan",
    "map",
];

/// The named type `written` is, as far as one is: `*pkg.Client` is
/// `pkg` and `Client`; a slice, a map, a channel or a function is
/// none.
fn written_type(written: &str) -> Option<Written> {
    let mut written = written.trim();
    while let Some(rest) = written
        .strip_prefix('*')
        .or_else(|| written.strip_prefix('&'))
    {
        written = rest.trim_start();
    }
    if written.starts_with(['[', '.']) || written.is_empty() {
        return None;
    }
    // What it is made over: `List[T]`.
    let plain = match written.find('[') {
        Some(at) => &written[..at],
        None => written,
    };
    let (qualifier, name) = match plain.split_once('.') {
        Some((qualifier, name)) => (qualifier, name),
        None => ("", plain),
    };
    let named = |part: &str| !part.is_empty() && part.bytes().all(is_word);
    if !named(name) || !(qualifier.is_empty() || named(qualifier)) {
        return None;
    }
    if qualifier.is_empty() && BUILTIN_TYPES.contains(&name) {
        return None;
    }
    Some(Written {
        qualifier: qualifier.to_string(),
        name: name.to_string(),
    })
}

/// A list of what a function is handed or gives back, `(a, b int, c
/// *T)`, inside its brackets: each name (empty where none is written)
/// and its type as written.
fn fields(inside: &str) -> Vec<(String, String)> {
    let items: Vec<&str> = split_top(inside, b',')
        .into_iter()
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    let named = items.iter().any(|item| {
        let (first, end) = word_at(item, 0);
        !first.is_empty() && end < item.len() && item.as_bytes()[end].is_ascii_whitespace()
    });
    if !named {
        return items
            .into_iter()
            .map(|item| (String::new(), item.to_string()))
            .collect();
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut waiting: Vec<String> = Vec::new();
    for item in items {
        let (first, end) = word_at(item, 0);
        let rest = item[end..].trim();
        if rest.is_empty() {
            waiting.push(first.to_string());
            continue;
        }
        for name in waiting.drain(..) {
            out.push((name, rest.to_string()));
        }
        out.push((first.to_string(), rest.to_string()));
    }
    out
}

/// What a function's text (from `func`) says of it.
#[derive(Clone, Debug, Default)]
struct Signature {
    /// What it is a method of: the name the body calls it and its
    /// type as written.
    receiver: Option<(String, String)>,
    /// What it is handed: names and types as written.
    params: Vec<(String, String)>,
    /// What it gives back, as written.
    results: Vec<String>,
    /// Where its body starts, as a byte of the text it was read from.
    body: usize,
}

/// The signature of the function written from byte `at` of `text`
/// (blanked).
fn signature(text: &str, at: usize) -> Option<Signature> {
    let bytes = text.as_bytes();
    let mut here = skip_space(text, at);
    if !text[here..].starts_with("func") {
        return None;
    }
    here = skip_space(text, here + 4);
    let mut found = Signature::default();
    if bytes.get(here) == Some(&b'(') {
        let end = closing(text, here)?;
        let receiver = fields(&text[here + 1..end - 1]);
        if let Some((name, written)) = receiver.into_iter().next() {
            found.receiver = Some((name, written));
        }
        here = skip_space(text, end);
    }
    let (_, end) = word_at(text, here);
    here = skip_space(text, end);
    if bytes.get(here) == Some(&b'[') {
        here = skip_space(text, closing(text, here)?);
    }
    if bytes.get(here) != Some(&b'(') {
        return None;
    }
    let end = closing(text, here)?;
    found.params = fields(&text[here + 1..end - 1]);
    here = skip_space(text, end);
    if bytes.get(here) == Some(&b'(') {
        let end = closing(text, here)?;
        found.results = fields(&text[here + 1..end - 1])
            .into_iter()
            .map(|(_, written)| written)
            .collect();
        here = end;
    } else if bytes.get(here) != Some(&b'{') {
        let stop = text[here..]
            .find(['{', '\n'])
            .map_or(text.len(), |stop| here + stop);
        let result = text[here..stop].trim();
        if !result.is_empty() {
            found.results.push(result.to_string());
        }
        here = stop;
    }
    found.body = text[here..]
        .find('{')
        .map_or(text.len(), |open| here + open);
    Some(found)
}

/// What a type declaration says.
#[derive(Clone, Debug, Default)]
struct TypeSaid {
    name: String,
    interface: bool,
    /// Its fields: names and types as written.
    fields: Vec<(String, String)>,
    /// What it embeds, as written.
    embeds: Vec<String>,
    /// The methods an interface says it has.
    says: Vec<String>,
    /// What it is another name for, or is made as (`type A = B`,
    /// `type A B`).
    like: Option<String>,
}

/// A name the top of a file binds a value to.
#[derive(Clone, Debug, Default)]
struct VarSaid {
    name: String,
    /// The whole spec, as bytes.
    bytes: std::ops::Range<usize>,
    /// Its type as written, if written.
    written: Option<String>,
    /// What it is made by, as written, and which of what that gives.
    value: Option<(String, usize)>,
}

/// What the fields of a struct written between `from` and `to` of
/// `text` are, and what it embeds.
fn struct_fields(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let (mut named, mut embeds) = (Vec::new(), Vec::new());
    for line in text.lines().flat_map(|line| split_top(line, b';')) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('}') {
            continue;
        }
        // A tag is in quotes, already blanked.
        let line = line.split(['`', '"']).next().unwrap_or(line).trim();
        let parts: Vec<&str> = split_top(line, b' ')
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() == 1 {
            embeds.push(parts[0].to_string());
            continue;
        }
        let mut names: Vec<String> = Vec::new();
        let mut rest = line;
        loop {
            let (word, end) = word_at(rest, 0);
            if word.is_empty() {
                break;
            }
            names.push(word.to_string());
            let after = rest[end..].trim_start();
            match after.strip_prefix(',') {
                Some(more) => rest = more.trim_start(),
                None => {
                    rest = after;
                    break;
                }
            }
        }
        for name in names {
            named.push((name, rest.trim().to_string()));
        }
    }
    (named, embeds)
}

/// The declarations at the top of `text` (blanked) of types and of
/// values.
fn declarations(text: &str) -> (Vec<TypeSaid>, Vec<VarSaid>) {
    let bytes = text.as_bytes();
    let (mut types, mut vars) = (Vec::new(), Vec::new());
    let mut deep = 0i32;
    let mut at = 0;
    let mut line_start = true;
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'{' | b'(' | b'[' => deep += 1,
            b'}' | b')' | b']' => deep -= 1,
            b'\n' => {
                line_start = true;
                at += 1;
                continue;
            }
            _ => {}
        }
        if deep == 0 && line_start && is_word(byte) {
            let (word, end) = word_at(text, at);
            if word == "type" || word == "var" {
                let here = skip_space(text, end);
                let specs: Vec<(usize, usize)> = if bytes.get(here) == Some(&b'(') {
                    let close = closing(text, here).unwrap_or(text.len());
                    // A spec a line, at the group's own depth.
                    let mut found = Vec::new();
                    let mut start = here + 1;
                    let mut inner = 0i32;
                    for (offset, byte) in text[here + 1..close - 1].bytes().enumerate() {
                        let position = here + 1 + offset;
                        match byte {
                            b'{' | b'(' | b'[' => inner += 1,
                            b'}' | b')' | b']' => inner -= 1,
                            b'\n' | b';' if inner == 0 => {
                                found.push((start, position));
                                start = position + 1;
                            }
                            _ => {}
                        }
                    }
                    found.push((start, close - 1));
                    at = close;
                    found
                } else {
                    // One spec, to the end of its line outside brackets.
                    let mut inner = 0i32;
                    let mut stop = here;
                    while stop < bytes.len() {
                        match bytes[stop] {
                            b'{' | b'(' | b'[' => inner += 1,
                            b'}' | b')' | b']' => inner -= 1,
                            b'\n' | b';' if inner <= 0 => break,
                            _ => {}
                        }
                        stop += 1;
                    }
                    at = stop;
                    vec![(here, stop)]
                };
                for (from, to) in specs {
                    let spec = &text[from..to];
                    if spec.trim().is_empty() {
                        continue;
                    }
                    let lead = from + (spec.len() - spec.trim_start().len());
                    if word == "type" {
                        types.extend(type_spec(text, lead, to));
                    } else {
                        vars.extend(var_spec(text, lead, to));
                    }
                }
                line_start = false;
                continue;
            }
            line_start = false;
            at = end.max(at + 1);
            continue;
        }
        if !byte.is_ascii_whitespace() {
            line_start = false;
        }
        at += 1;
    }
    (types, vars)
}

/// One type spec, `Name [T any] struct { .. }`, from `from` to `to`.
fn type_spec(text: &str, from: usize, to: usize) -> Option<TypeSaid> {
    let (name, end) = word_at(text, from);
    if name.is_empty() {
        return None;
    }
    let mut here = skip_space(text, end);
    if text.as_bytes().get(here) == Some(&b'[') {
        // Made over types, or an array: `Name [N]T` has a number.
        let close = closing(text, here)?;
        if text[here + 1..close - 1].contains(' ') {
            here = skip_space(text, close);
        }
    }
    let mut said = TypeSaid {
        name: name.to_string(),
        ..TypeSaid::default()
    };
    let rest = text[here..to.max(here)].trim_start();
    let rest = rest.strip_prefix('=').map_or(rest, str::trim_start);
    if let Some(body) = rest.strip_prefix("struct") {
        let open = here + text[here..].find('{')?;
        let close = closing(text, open).unwrap_or(to);
        let _ = body;
        let (fields, embeds) =
            struct_fields(&text[open + 1..close.saturating_sub(1).max(open + 1)]);
        said.fields = fields;
        said.embeds = embeds;
    } else if rest.starts_with("interface") {
        said.interface = true;
        let open = here + text[here..].find('{')?;
        let close = closing(text, open).unwrap_or(to);
        for line in text[open + 1..close.saturating_sub(1).max(open + 1)].lines() {
            let line = line.trim();
            let (method, end) = word_at(line, 0);
            if !method.is_empty() && line[end..].starts_with('(') {
                said.says.push(method.to_string());
            } else if !method.is_empty() && end == line.len()
                || line.contains('.') && !line.contains('(')
            {
                said.embeds.push(line.to_string());
            }
        }
    } else {
        let like = rest.lines().next().unwrap_or("").trim();
        if !like.is_empty() {
            said.like = Some(like.to_string());
        }
    }
    Some(said)
}

/// One value spec, `a, b T = x, y`, from `from` to `to`.
fn var_spec(text: &str, from: usize, to: usize) -> Vec<VarSaid> {
    let spec = &text[from..to];
    let (left, right) = match spec.find('=') {
        Some(at) if !spec[..at].ends_with(['!', '<', '>', ':']) => {
            (&spec[..at], Some((from + at + 1, &spec[at + 1..])))
        }
        _ => (spec, None),
    };
    let mut names = Vec::new();
    let mut rest = left.trim_start();
    loop {
        let (word, end) = word_at(rest, 0);
        if word.is_empty() {
            break;
        }
        names.push(word.to_string());
        let after = rest[end..].trim_start();
        match after.strip_prefix(',') {
            Some(more) => rest = more.trim_start(),
            None => {
                rest = after;
                break;
            }
        }
    }
    let written = rest.trim();
    let values: Vec<&str> = right
        .map(|(_, right)| split_top(right, b','))
        .unwrap_or_default();
    let many = names.len();
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| VarSaid {
            name,
            bytes: from..to,
            written: (!written.is_empty()).then(|| written.to_string()),
            value: match values.len() {
                0 => None,
                1 if many > 1 => Some((values[0].trim().to_string(), index)),
                _ => values.get(index).map(|value| (value.trim().to_string(), 0)),
            },
        })
        .collect()
}

/// One part of a chain of what is called: `R()` of `c.R().Get`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    name: String,
    call: bool,
}

/// The parts of `chain`, as written; None where it is not names,
/// calls and indexes alone.
fn parts(chain: &str) -> Option<Vec<Part>> {
    let chain = blank(chain, false);
    let bytes = chain.as_bytes();
    let mut parts = Vec::new();
    let mut at = 0;
    loop {
        at = skip_space(&chain, at);
        let (name, end) = word_at(&chain, at);
        if name.is_empty() {
            return None;
        }
        let mut part = Part {
            name: name.to_string(),
            call: false,
        };
        at = skip_space(&chain, end);
        while let Some(&byte) = bytes.get(at) {
            match byte {
                b'(' => {
                    part.call = true;
                    at = skip_space(&chain, closing(&chain, at)?);
                }
                b'[' => {
                    // An index says nothing of the type it gives.
                    part.call = true;
                    part.name.clear();
                    at = skip_space(&chain, closing(&chain, at)?);
                }
                _ => break,
            }
        }
        parts.push(part);
        match bytes.get(at) {
            None => return Some(parts),
            Some(b'.') => at += 1,
            Some(_) => return None,
        }
    }
}

/// A name a function's body declares: `x := ..`, `a, b := ..`, `var
/// x T`, `var x = ..`.
#[derive(Clone, Debug)]
struct Decl {
    name: String,
    /// Where it is declared, as a byte of the file.
    at: usize,
    /// Its type as written, if one is.
    written: Option<String>,
    /// What it is made by, as written.
    right: String,
    /// Which of what that gives it is.
    which: usize,
}

/// What `text` (blanked), from `from` to `to`, declares.
fn decls(text: &str, from: usize, to: usize) -> Vec<Decl> {
    let body = &text[from..to];
    let bytes = body.as_bytes();
    let mut found = Vec::new();
    // What is on the right of `:=` or `=` at `start`: to the end of
    // its line outside brackets.
    let right_of = |start: usize| -> &str {
        let mut deep = 0i32;
        let mut end = start;
        while end < bytes.len() {
            match bytes[end] {
                b'(' | b'[' | b'{' => deep += 1,
                b')' | b']' | b'}' => {
                    deep -= 1;
                    if deep < 0 {
                        break;
                    }
                }
                b'\n' | b';' if deep == 0 => break,
                _ => {}
            }
            end += 1;
        }
        body[start..end].trim()
    };
    let mut at = 0;
    while let Some(hit) = body[at..].find(":=") {
        let here = at + hit;
        at = here + 2;
        let start = body[..here]
            .rfind(['\n', ';', '{'])
            .map_or(0, |start| start + 1);
        let mut left = body[start..here].trim();
        for lead in ["if ", "for ", "switch ", "select "] {
            if let Some(rest) = left.strip_prefix(lead) {
                left = rest.trim();
            }
        }
        let right = right_of(here + 2);
        if right.starts_with("range ") {
            continue;
        }
        let names: Vec<&str> = left.split(',').map(str::trim).collect();
        if !names
            .iter()
            .all(|name| !name.is_empty() && name.bytes().all(is_word))
        {
            continue;
        }
        let many = names.len();
        let values = split_top(right, b',');
        for (which, name) in names.into_iter().enumerate() {
            if name == "_" {
                continue;
            }
            let (right, which) = if values.len() == many && many > 1 {
                (values[which].trim().to_string(), 0)
            } else {
                (right.to_string(), which)
            };
            found.push(Decl {
                name: name.to_string(),
                at: from + here,
                written: None,
                right,
                which,
            });
        }
    }
    let mut at = 0;
    while let Some(hit) = body[at..].find("var ") {
        let here = at + hit;
        at = here + 4;
        if here > 0 && is_word(bytes[here - 1]) {
            continue;
        }
        let line_end = body[here..]
            .find(['\n', ';'])
            .map_or(body.len(), |end| here + end);
        let spec = &body[here + 4..line_end];
        let (left, right) = match spec.find('=') {
            Some(equals) => (&spec[..equals], Some(right_of(here + 4 + equals + 1))),
            None => (spec, None),
        };
        let (name, end) = word_at(left.trim_start(), 0);
        if name.is_empty() {
            continue;
        }
        let written = left.trim_start()[end..].trim();
        found.push(Decl {
            name: name.to_string(),
            at: from + here,
            written: (!written.is_empty()).then(|| written.to_string()),
            right: right.unwrap_or("").to_string(),
            which: 0,
        });
    }
    found.sort_by_key(|decl| decl.at);
    found
}

// ---- What a module comes to ----

/// A named type of the module: which package and name.
type TypeKey = (String, String);

/// A type, written out: its package's import path and its name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Ty {
    package: String,
    name: String,
}

/// Where the value of a chain is, part by part.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Is {
    /// A package, by its import path.
    Package(String),
    /// A value of the type.
    Value(Ty),
    Unknown,
}

/// A function of the module, as read.
struct Func {
    package: String,
    file: usize,
    /// Its index among its file's functions.
    function: usize,
    signature: Signature,
    /// Its type, for a method.
    of: Option<String>,
    place: u32,
    /// The place it is when called from outside, where it makes one
    /// of the module's types.
    made: Option<u32>,
}

/// A type of the module, as read.
struct TypeRead {
    file: usize,
    said: TypeSaid,
    class: u32,
}

/// One file as it is read.
struct FileRead<'a> {
    file: &'a File,
    package: String,
    /// What it calls each import.
    imports: HashMap<String, String>,
    text: String,
    /// The functions of it that are the module's, by its index.
    funcs: HashMap<usize, usize>,
    vars: Vec<(VarSaid, u32)>,
    top: u32,
}

/// The methods a value of the language's own often has, which a call
/// by name alone says nothing of.
const COMMON: &[&str] = &[
    "Get",
    "Set",
    "Close",
    "Read",
    "Write",
    "String",
    "Error",
    "Len",
    "Less",
    "Swap",
    "Add",
    "Del",
    "Delete",
    "Reset",
    "Next",
    "Value",
    "Load",
    "Store",
    "Lock",
    "Unlock",
    "RLock",
    "RUnlock",
    "Done",
    "Err",
    "Wait",
    "Unwrap",
    "Is",
    "As",
    "Format",
    "MarshalJSON",
    "UnmarshalJSON",
    "Bytes",
    "Copy",
    "Clone",
    "Flush",
];

/// The most a chain's types are worked out through one another.
const MOST_DEEP: usize = 8;

struct Module<'a> {
    reads: Vec<FileRead<'a>>,
    funcs: Vec<Func>,
    /// Functions that are no methods, by package and name.
    by_name: HashMap<(String, String), Vec<usize>>,
    /// Methods, by package, type and name.
    methods: HashMap<(String, String, String), Vec<usize>>,
    /// Methods by name alone.
    method_names: HashMap<String, Vec<usize>>,
    types: HashMap<TypeKey, TypeRead>,
    /// Values at a package's top: their file, which, and place.
    vars: HashMap<(String, String), (usize, usize)>,
    packages: BTreeSet<String>,
    doors: HashMap<String, (String, bool)>,
    /// What each function's body declares, as it is asked for.
    decls: RefCell<HashMap<usize, Rc<Vec<Decl>>>>,
    /// The type of each of those, as it is worked out.
    decl_types: RefCell<HashMap<(usize, usize), Is>>,
}

impl Module<'_> {
    /// The type `written`, as file `file` writes it.
    fn ty(&self, file: usize, written: &str) -> Option<Ty> {
        let written = written_type(written)?;
        let package = if written.qualifier.is_empty() {
            self.reads[file].package.clone()
        } else {
            self.reads[file].imports.get(&written.qualifier)?.clone()
        };
        Some(Ty {
            package,
            name: written.name,
        })
    }

    /// The type `ty` is, where it is another name for one.
    fn plain(&self, ty: Ty, deep: usize) -> Ty {
        if deep > MOST_DEEP {
            return ty;
        }
        let Some(found) = self.types.get(&(ty.package.clone(), ty.name.clone())) else {
            return ty;
        };
        if found.said.fields.is_empty()
            && found.said.embeds.is_empty()
            && !found.said.interface
            && let Some(like) = &found.said.like
            && let Some(other) = self.ty(found.file, like)
            && other != ty
        {
            // `type A = B`, or `type A B` of another of the module's
            // structs: B's fields, and with `=` its methods.
            if self
                .types
                .contains_key(&(other.package.clone(), other.name.clone()))
            {
                return self.plain(other, deep + 1);
            }
        }
        ty
    }

    /// The methods named `name` of `ty` or of what it embeds, nearest
    /// first.
    fn method(&self, ty: &Ty, name: &str, deep: usize) -> Vec<usize> {
        if deep > MOST_DEEP {
            return Vec::new();
        }
        let key = (ty.package.clone(), ty.name.clone(), name.to_string());
        if let Some(found) = self.methods.get(&key) {
            return found.clone();
        }
        let Some(found) = self.types.get(&(ty.package.clone(), ty.name.clone())) else {
            return Vec::new();
        };
        for embedded in &found.said.embeds {
            if let Some(inner) = self.ty(found.file, embedded) {
                let got = self.method(&self.plain(inner, 0), name, deep + 1);
                if !got.is_empty() {
                    return got;
                }
            }
        }
        if let Some(like) = &found.said.like
            && let Some(inner) = self.ty(found.file, like)
            && inner != *ty
        {
            return self.method(&inner, name, deep + 1);
        }
        Vec::new()
    }

    /// The type of the field `name` of `ty`, or of what it embeds.
    fn field(&self, ty: &Ty, name: &str, deep: usize) -> Option<Ty> {
        if deep > MOST_DEEP {
            return None;
        }
        let found = self.types.get(&(ty.package.clone(), ty.name.clone()))?;
        if let Some((_, written)) = found.said.fields.iter().find(|(field, _)| field == name) {
            return self.ty(found.file, written).map(|ty| self.plain(ty, 0));
        }
        for embedded in &found.said.embeds {
            let inner = self.ty(found.file, embedded)?;
            if inner.name == name {
                return Some(self.plain(inner, 0));
            }
            if let Some(got) = self.field(&self.plain(inner, 0), name, deep + 1) {
                return Some(got);
            }
        }
        None
    }

    /// What a function gives back first (or `which`), written out.
    fn result(&self, func: usize, which: usize) -> Option<Ty> {
        let func = &self.funcs[func];
        let written = func.signature.results.get(which)?;
        self.ty(func.file, written).map(|ty| self.plain(ty, 0))
    }

    /// What `name` is, written at byte `at` of file `file` in the
    /// function `func` of the module, if it is in one: its receiver,
    /// what it is handed, what its body declares before `at`, a value
    /// at the package's top, or a package the file imports.
    fn local(&self, file: usize, func: Option<usize>, name: &str, at: usize, deep: usize) -> Is {
        let read = &self.reads[file];
        if let Some(func) = func {
            let found = &self.funcs[func];
            if let Some((receiver, written)) = &found.signature.receiver
                && receiver == name
            {
                return self
                    .ty(file, written)
                    .map_or(Is::Unknown, |ty| Is::Value(self.plain(ty, 0)));
            }
            if let Some((_, written)) = found
                .signature
                .params
                .iter()
                .find(|(param, _)| param == name)
            {
                return self
                    .ty(file, written)
                    .map_or(Is::Unknown, |ty| Is::Value(self.plain(ty, 0)));
            }
            let decls = self.decls(func);
            let mut any = false;
            let mut last = None;
            for (index, decl) in decls.iter().enumerate() {
                if decl.name == name {
                    any = true;
                    if decl.at < at {
                        last = Some(index);
                    }
                }
            }
            if let Some(index) = last {
                return self.decl_type(func, index, deep);
            }
            // Declared further on, or in a way not read: a value.
            if any {
                return Is::Unknown;
            }
        }
        if let Some(&(of, index)) = self.vars.get(&(read.package.clone(), name.to_string())) {
            return self.var_type(of, index, deep);
        }
        if let Some(path) = read.imports.get(name) {
            return Is::Package(path.clone());
        }
        Is::Unknown
    }

    /// What the body of function `func` declares, in order.
    fn decls(&self, func: usize) -> Rc<Vec<Decl>> {
        if let Some(found) = self.decls.borrow().get(&func) {
            return found.clone();
        }
        let found = &self.funcs[func];
        let read = &self.reads[found.file];
        let function = &read.file.facts.functions[found.function];
        let from = found.signature.body.max(function.bytes.start);
        let to = function.bytes.end.min(read.text.len());
        let made = Rc::new(if from < to {
            decls(&read.text, from, to)
        } else {
            Vec::new()
        });
        self.decls.borrow_mut().insert(func, made.clone());
        made
    }

    /// The type of what the body of `func` declares as its `index`th.
    fn decl_type(&self, func: usize, index: usize, deep: usize) -> Is {
        if let Some(known) = self.decl_types.borrow().get(&(func, index)) {
            return known.clone();
        }
        // While it is being worked out, it is not known.
        self.decl_types
            .borrow_mut()
            .insert((func, index), Is::Unknown);
        let decls = self.decls(func);
        let decl = &decls[index];
        let file = self.funcs[func].file;
        let is = match &decl.written {
            Some(written) => self
                .ty(file, written)
                .map_or(Is::Unknown, |ty| Is::Value(self.plain(ty, 0))),
            None => self.expression(file, Some(func), &decl.right, decl.which, decl.at, deep + 1),
        };
        self.decl_types
            .borrow_mut()
            .insert((func, index), is.clone());
        is
    }

    /// The type of the value at a package's top.
    fn var_type(&self, file: usize, index: usize, deep: usize) -> Is {
        let (said, _) = &self.reads[file].vars[index];
        if let Some(written) = &said.written {
            return self
                .ty(file, written)
                .map_or(Is::Unknown, |ty| Is::Value(self.plain(ty, 0)));
        }
        match &said.value {
            Some((value, which)) => {
                self.expression(file, None, value, *which, said.bytes.end, deep + 1)
            }
            None => Is::Unknown,
        }
    }

    /// What `expression`, written in file `file` in function `func`
    /// at byte `at`, gives (its `which`th).
    fn expression(
        &self,
        file: usize,
        func: Option<usize>,
        expression: &str,
        which: usize,
        at: usize,
        deep: usize,
    ) -> Is {
        if deep > MOST_DEEP || expression.is_empty() {
            return Is::Unknown;
        }
        let expression = expression.trim();
        // `&T{..}`, `T{..}`, `pkg.T{..}`.
        let plain = expression.trim_start_matches('&').trim_start();
        if let Some(open) = plain.find('{')
            && plain[..open]
                .bytes()
                .all(|byte| is_word(byte) || byte == b'.' || byte == b'*')
            && !plain[..open].is_empty()
        {
            return self
                .ty(file, &plain[..open])
                .map_or(Is::Unknown, |ty| Is::Value(self.plain(ty, 0)));
        }
        if let Some(inner) = plain
            .strip_prefix("new(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            return self
                .ty(file, inner)
                .map_or(Is::Unknown, |ty| Is::Value(self.plain(ty, 0)));
        }
        match parts(plain) {
            Some(parts) if parts.last().is_some_and(|last| last.call) => {
                self.chain(file, func, &parts, at, which, deep + 1)
            }
            Some(parts) => self.chain(file, func, &parts, at, 0, deep + 1),
            None => Is::Unknown,
        }
    }

    /// What all of `parts` gives, its last a call giving its `which`th.
    fn chain(
        &self,
        file: usize,
        func: Option<usize>,
        parts: &[Part],
        at: usize,
        which: usize,
        deep: usize,
    ) -> Is {
        let Some(first) = parts.first() else {
            return Is::Unknown;
        };
        if first.name.is_empty() {
            return Is::Unknown;
        }
        let read = &self.reads[file];
        let mut is = if first.call {
            // A function of the package, called.
            match self
                .by_name
                .get(&(read.package.clone(), first.name.clone()))
            {
                Some(found) => self
                    .result(found[0], if parts.len() == 1 { which } else { 0 })
                    .map_or(Is::Unknown, Is::Value),
                None => Is::Unknown,
            }
        } else {
            self.local(file, func, &first.name, at, deep)
        };
        for (index, part) in parts.iter().enumerate().skip(1) {
            let last = index + 1 == parts.len();
            let pick = if last { which } else { 0 };
            if part.name.is_empty() {
                return Is::Unknown;
            }
            is = match is {
                Is::Package(path) => {
                    let key = (path.clone(), part.name.clone());
                    if part.call {
                        match self.by_name.get(&key) {
                            Some(found) => {
                                self.result(found[0], pick).map_or(Is::Unknown, Is::Value)
                            }
                            None => Is::Unknown,
                        }
                    } else if let Some(&(of, var)) = self.vars.get(&key) {
                        self.var_type(of, var, deep + 1)
                    } else {
                        Is::Unknown
                    }
                }
                Is::Value(ty) => {
                    if part.call {
                        match self.method(&ty, &part.name, 0).first() {
                            Some(found) => self.result(*found, pick).map_or(Is::Unknown, Is::Value),
                            None => Is::Unknown,
                        }
                    } else {
                        self.field(&ty, &part.name, 0)
                            .map_or(Is::Unknown, Is::Value)
                    }
                }
                Is::Unknown => Is::Unknown,
            };
        }
        is
    }

    /// The door of the table `name` is, written out, by its type too
    /// (`net/http.Client.Do`): its effect, and whether the table says
    /// it of a type's method.
    fn door(&self, name: &str) -> Option<&(String, bool)> {
        self.doors.get(name)
    }
}

/// Reads the files of the module `name` into what it comes to.
#[allow(clippy::too_many_lines)]
fn read_module(
    name: &str,
    sources: &Sources,
    files: &[Arc<File>],
    doors: &[crate::Door],
    bounds: &PackageBounds,
    module_of: &dyn Fn(&str) -> String,
) -> PackageRead {
    let mut read = PackageRead {
        cut: sources.cut.clone(),
        ..PackageRead::default()
    };
    let by_path: HashMap<&str, &File> = files
        .iter()
        .map(|file| (file.path.as_str(), file.as_ref()))
        .collect();
    let mut module = Module {
        reads: Vec::new(),
        funcs: Vec::new(),
        by_name: HashMap::new(),
        methods: HashMap::new(),
        method_names: HashMap::new(),
        types: HashMap::new(),
        vars: HashMap::new(),
        packages: BTreeSet::new(),
        doors: HashMap::new(),
        decls: RefCell::default(),
        decl_types: RefCell::default(),
    };
    for door in doors {
        if door.uses || door.module.is_empty() {
            continue;
        }
        for one in &door.names {
            if one != "*" {
                module
                    .doors
                    .entry(format!("{}.{one}", door.module))
                    .or_insert((door.effect.clone(), door.typed));
            }
        }
    }
    let mut imports: BTreeSet<String> = BTreeSet::new();
    let mut natives: BTreeSet<String> = BTreeSet::new();
    let mut reaches: BTreeSet<String> = BTreeSet::new();
    // Each file: its package, what it imports, its top and its values.
    for source in &sources.files {
        let Some(file) = by_path.get(source.path.as_str()).copied() else {
            continue;
        };
        read.files += 1;
        read.bytes += file.facts.text.len() as u64;
        let text = blank(&file.facts.text, false);
        let package = source.module.clone();
        module.packages.insert(package.clone());
        let mut named: HashMap<String, String> = HashMap::new();
        for import in &file.facts.imports {
            if import.module == "C" {
                natives.insert(package.clone());
            }
            if !import.local.is_empty() && import.local != "_" && import.local != "." {
                named.insert(import.local.clone(), import.module.clone());
            }
            let first = import.module.split('/').next().unwrap_or("");
            if first.contains('.') && !under(&import.module, name) {
                imports.insert(module_of(&import.module));
            }
        }
        let key = format!("{package}#{}", source.path.rsplit('/').next().unwrap_or(""));
        let top = read.places.len() as u32;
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
        read.modules
            .entry(package.clone())
            .or_insert_with(|| ModuleRead {
                file: source.path.clone(),
                ..ModuleRead::default()
            });
        let (types, vars) = declarations(&text);
        let index = module.reads.len();
        for said in types {
            let class = read.classes.len() as u32;
            read.classes.push(ClassRead {
                module: package.clone(),
                name: said.name.clone(),
                ..ClassRead::default()
            });
            module
                .types
                .entry((package.clone(), said.name.clone()))
                .or_insert(TypeRead {
                    file: index,
                    said,
                    class,
                });
        }
        let line_of = |byte: usize| text[..byte.min(text.len())].matches('\n').count() as u32;
        let mut kept_vars = Vec::new();
        for said in vars {
            let place = read.places.len() as u32;
            read.places.push(PlaceRead {
                module: format!("{package}#{}", source.path.rsplit('/').next().unwrap_or("")),
                name: said.name.clone(),
                line: line_of(said.bytes.start),
                ..PlaceRead::default()
            });
            module
                .vars
                .entry((package.clone(), said.name.clone()))
                .or_insert((index, kept_vars.len()));
            kept_vars.push((said, place));
        }
        module.reads.push(FileRead {
            file,
            package,
            imports: named,
            text,
            funcs: HashMap::new(),
            vars: kept_vars,
            top,
        });
    }
    // Each function, with its signature.
    for index in 0..module.reads.len() {
        let read_file = &module.reads[index];
        let functions = &read_file.file.facts.functions;
        let mut found = Vec::new();
        for (at, function) in functions.iter().enumerate() {
            if function.name.is_empty() {
                continue;
            }
            let Some(signature) = signature(&read_file.text, function.bytes.start) else {
                continue;
            };
            let of = signature
                .receiver
                .as_ref()
                .and_then(|(_, written)| written_type(written))
                .map(|written| written.name);
            found.push((at, signature, of));
        }
        let package = module.reads[index].package.clone();
        let key = module.reads[index]
            .file
            .path
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        for (at, signature, of) in found {
            let function = &module.reads[index].file.facts.functions[at];
            let place = read.places.len() as u32;
            let shown = match &of {
                Some(of) => format!("{of}.{}", function.name),
                None => function.name.clone(),
            };
            read.places.push(PlaceRead {
                module: format!("{package}#{key}"),
                name: shown,
                line: function.at.line,
                ..PlaceRead::default()
            });
            let func = module.funcs.len();
            match &of {
                Some(of) => {
                    module
                        .methods
                        .entry((package.clone(), of.clone(), function.name.clone()))
                        .or_default()
                        .push(func);
                    module
                        .method_names
                        .entry(function.name.clone())
                        .or_default()
                        .push(func);
                }
                None => module
                    .by_name
                    .entry((package.clone(), function.name.clone()))
                    .or_default()
                    .push(func),
            }
            module.reads[index].funcs.insert(at, func);
            module.funcs.push(Func {
                package: package.clone(),
                file: index,
                function: at,
                signature,
                of,
                place,
                made: None,
            });
        }
    }
    // A function that gives back one of the module's types is, called
    // from outside, the type too.
    for func in 0..module.funcs.len() {
        let found = &module.funcs[func];
        let function = &module.reads[found.file].file.facts.functions[found.function];
        let exported = function.name.starts_with(|c: char| c.is_ascii_uppercase());
        if found.of.is_some() || !exported {
            continue;
        }
        let Some(ty) = module.result(func, 0) else {
            continue;
        };
        let Some(made) = module.types.get(&(ty.package.clone(), ty.name.clone())) else {
            continue;
        };
        if made.said.interface {
            continue;
        }
        let place = read.places.len() as u32;
        let at = &read.places[found.place as usize];
        read.places.push(PlaceRead {
            module: at.module.clone(),
            name: at.name.clone(),
            line: at.line,
            ..PlaceRead::default()
        });
        module.funcs[func].made = Some(place);
    }
    // What each module binds: its functions (as made from outside),
    // its types with their methods, its values.
    for func in &module.funcs {
        let function = &module.reads[func.file].file.facts.functions[func.function];
        match &func.of {
            None => {
                if let Some(found) = read.modules.get_mut(&func.package) {
                    found
                        .names
                        .entry(function.name.clone())
                        .or_insert(Binding::Place(func.made.unwrap_or(func.place)));
                }
            }
            Some(of) => {
                if let Some(made) = module.types.get(&(func.package.clone(), of.clone())) {
                    read.classes[made.class as usize]
                        .methods
                        .entry(function.name.clone())
                        .or_insert(func.place);
                }
            }
        }
    }
    for ((package, type_name), made) in &module.types {
        let bases: Vec<String> = made
            .said
            .embeds
            .iter()
            .filter_map(|embedded| module.ty(made.file, embedded))
            .map(|ty| format!("{}.{}", ty.package, ty.name))
            .collect();
        read.classes[made.class as usize].bases = bases;
        if let Some(found) = read.modules.get_mut(package) {
            found
                .names
                .entry(type_name.clone())
                .or_insert(Binding::Class(made.class));
        }
    }
    for ((package, var), (file, index)) in &module.vars {
        let (_, place) = &module.reads[*file].vars[*index];
        let class = match module.var_type(*file, *index, 0) {
            Is::Value(ty) => Some(format!("{}.{}", ty.package, ty.name)),
            _ => None,
        };
        if let Some(found) = read.modules.get_mut(package) {
            found.names.entry(var.clone()).or_insert(Binding::Value {
                place: *place,
                class,
            });
        }
    }
    // The calls, and the sites.
    let mut edges: Vec<Edge> = Vec::new();
    let mut seeds: Vec<Seed> = Vec::new();
    let mut dropped = 0usize;
    for (index, reading) in module.reads.iter().enumerate() {
        let facts = &reading.file.facts;
        let functions = &facts.functions;
        // The named function a byte is in, and the module's own of it.
        // Go writes no named function in another: the one a byte is
        // in is the last that starts before it, if it ends after.
        let mut named: Vec<(usize, usize, usize)> = reading
            .funcs
            .iter()
            .map(|(index, func)| {
                (
                    functions[*index].bytes.start,
                    functions[*index].bytes.end,
                    *func,
                )
            })
            .collect();
        named.sort_unstable();
        let func_at = |at: usize| -> Option<usize> {
            let before = named.partition_point(|(start, _, _)| *start <= at);
            let (_, end, func) = named.get(before.checked_sub(1)?)?;
            (at < *end).then_some(*func)
        };
        // The places a byte is in: its function's, and that as made
        // from outside; or a value's at the top; or the top.
        let places_at = |at: usize| -> (Option<usize>, Vec<u32>) {
            if let Some(func) = func_at(at) {
                let found = &module.funcs[func];
                let mut places = vec![found.place];
                places.extend(found.made);
                return (Some(func), places);
            }
            let place = reading
                .vars
                .iter()
                .find(|(said, _)| said.bytes.start <= at && at < said.bytes.end)
                .map_or(reading.top, |(_, place)| *place);
            (None, vec![place])
        };
        // A call that is surely a door is that door; one that may be
        // (a method of a type, by its name) is followed as well.
        let mut own_doors: HashSet<(usize, usize)> = HashSet::new();
        for site in &facts.effects {
            if site.sure {
                reaches.insert(site.effect.clone());
            }
            if site.call && site.sure {
                own_doors.insert((site.bytes.start, site.bytes.end));
            }
            let door = if site.module.is_empty() {
                site.name.clone()
            } else {
                format!("{}.{}", site.module, site.name)
            };
            for place in places_at(site.bytes.start).1 {
                seeds.push(Seed {
                    place,
                    what: site.effect.clone(),
                    certain: site.sure,
                    door: door.clone(),
                    line: site.at.line,
                    outside: false,
                });
            }
        }
        for call in &facts.calls {
            let at = call.bytes.start;
            let (func, from) = places_at(at);
            let line = call.at.line;
            let callee: String = call.callee.chars().filter(|c| !c.is_whitespace()).collect();
            let edge = |to: u32, how: StepHow, edges: &mut Vec<Edge>| {
                for &from in &from {
                    if to != from {
                        edges.push(Edge {
                            from,
                            to,
                            line,
                            callee: callee.clone(),
                            how,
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
                    });
                }
            };
            let Some(parts) = parts(&call.callee) else {
                continue;
            };
            let Some(last) = parts.last() else {
                continue;
            };
            if last.name.is_empty() {
                continue;
            }
            // A value at the package's top that the call goes through:
            // what made it runs before, not certainly for this call.
            if let Some(first) = parts.first()
                && parts.len() > 1
                && !first.call
                && matches!(module.local(index, func, &first.name, at, 0), Is::Value(_))
                && func.is_none_or(|func| {
                    let found = &module.funcs[func];
                    found
                        .signature
                        .receiver
                        .as_ref()
                        .is_none_or(|(name, _)| *name != first.name)
                        && !found
                            .signature
                            .params
                            .iter()
                            .any(|(name, _)| *name == first.name)
                })
                && let Some(&(of, var)) = module
                    .vars
                    .get(&(reading.package.clone(), first.name.clone()))
            {
                let place = module.reads[of].vars[var].1;
                edge(place, StepHow::Value, &mut edges);
            }
            if own_doors.contains(&(call.bytes.start, call.bytes.end)) {
                continue;
            }
            let method = last.name.as_str();
            let before = if parts.len() == 1 {
                None
            } else {
                Some(module.chain(index, func, &parts[..parts.len() - 1], at, 0, 0))
            };
            match before {
                None => {
                    // A function of the package by its bare name,
                    // unless the function has a value of that name.
                    if !matches!(
                        module.local(index, func, method, at, 0),
                        Is::Unknown | Is::Package(_)
                    ) {
                        continue;
                    }
                    if let Some(found) = module
                        .by_name
                        .get(&(reading.package.clone(), method.to_string()))
                    {
                        for &target in found {
                            edge(module.funcs[target].place, StepHow::Import, &mut edges);
                        }
                    }
                }
                Some(Is::Package(path)) => {
                    if module.packages.contains(&path) {
                        if let Some(found) = module.by_name.get(&(path.clone(), method.to_string()))
                        {
                            for &target in found {
                                edge(module.funcs[target].place, StepHow::Import, &mut edges);
                            }
                        }
                    } else if path
                        .split('/')
                        .next()
                        .is_some_and(|first| first.contains('.'))
                    {
                        seed(
                            format!("{path}.{method}"),
                            callee.clone(),
                            true,
                            true,
                            &mut seeds,
                        );
                    } else if let Some((effect, _)) = module.door(&format!("{path}.{method}")) {
                        // A door the file's own sites did not have.
                        reaches.insert(effect.clone());
                        seed(
                            effect.clone(),
                            format!("{path}.{method}"),
                            false,
                            true,
                            &mut seeds,
                        );
                    }
                }
                Some(Is::Value(ty)) => {
                    if module
                        .types
                        .contains_key(&(ty.package.clone(), ty.name.clone()))
                    {
                        let interface = module.types[&(ty.package.clone(), ty.name.clone())]
                            .said
                            .interface;
                        let found = module.method(&ty, method, 0);
                        if !found.is_empty() && !interface {
                            for target in found {
                                edge(module.funcs[target].place, StepHow::Typed, &mut edges);
                            }
                            continue;
                        }
                        if interface {
                            by_name(
                                &module,
                                method,
                                &reading.package,
                                bounds,
                                &mut dropped,
                                &mut |to| {
                                    edge(to, StepHow::Name, &mut edges);
                                },
                            );
                        }
                        continue;
                    }
                    let first = ty.package.split('/').next().unwrap_or("");
                    let full = format!("{}.{}.{method}", ty.package, ty.name);
                    if first.contains('.') {
                        if !under(&ty.package, name) {
                            seed(full, callee.clone(), true, true, &mut seeds);
                        }
                    } else if let Some((effect, _)) = module.door(&full) {
                        // A type's method the table names: by its type,
                        // certainly.
                        reaches.insert(effect.clone());
                        seed(effect.clone(), full, false, true, &mut seeds);
                    }
                }
                Some(Is::Unknown) => {
                    if call.builtin || COMMON.contains(&method) {
                        continue;
                    }
                    by_name(
                        &module,
                        method,
                        &reading.package,
                        bounds,
                        &mut dropped,
                        &mut |to| {
                            edge(to, StepHow::Name, &mut edges);
                        },
                    );
                }
            }
        }
    }
    // What a function's body names and does not call: a value at a
    // package's top (what made it runs before), and a door handed on
    // as a value (`DialFunc: dialer.DialContext`), which is called
    // later, so not certainly.
    for func in 0..module.funcs.len() {
        mentions(&module, func, &mut edges, &mut seeds);
    }
    // What a function made from outside makes: every method of the
    // type it gives back, and of what that embeds in the module.
    for func in 0..module.funcs.len() {
        let Some(made) = module.funcs[func].made else {
            continue;
        };
        let Some(ty) = module.result(func, 0) else {
            continue;
        };
        let mut seen: HashSet<Ty> = HashSet::new();
        let mut queue = vec![ty];
        let line = read.places[made as usize].line;
        while let Some(ty) = queue.pop() {
            if seen.len() > MOST_DEEP || !seen.insert(ty.clone()) {
                continue;
            }
            let Some(found) = module.types.get(&(ty.package.clone(), ty.name.clone())) else {
                continue;
            };
            for embedded in &found.said.embeds {
                if let Some(inner) = module.ty(found.file, embedded) {
                    queue.push(module.plain(inner, 0));
                }
            }
            let mut methods: Vec<(&String, &u32)> =
                read.classes[found.class as usize].methods.iter().collect();
            methods.sort();
            for (method, place) in methods {
                edges.push(Edge {
                    from: made,
                    to: *place,
                    line,
                    callee: format!("{}.{method} (of the {} it gives back)", ty.name, ty.name),
                    how: StepHow::Made,
                });
            }
        }
    }
    spread(&mut read, &edges, &seeds);
    if !natives.is_empty() {
        reaches.insert("native".to_string());
    }
    read.natives = natives.into_iter().collect();
    read.reaches = reaches.into_iter().collect();
    imports.remove(name);
    read.imports = imports.into_iter().collect();
    read.dropped = dropped;
    read
}

/// What the body of `func` names without calling it: see
/// [`read_module`].
fn mentions(module: &Module<'_>, func: usize, edges: &mut Vec<Edge>, seeds: &mut Vec<Seed>) {
    let found = &module.funcs[func];
    let reading = &module.reads[found.file];
    let function = &reading.file.facts.functions[found.function];
    let from = found.signature.body.max(function.bytes.start);
    let to = function.bytes.end.min(reading.text.len());
    if from >= to {
        return;
    }
    let places: Vec<u32> = std::iter::once(found.place).chain(found.made).collect();
    let text = &reading.text;
    let bytes = text.as_bytes();
    let decls = module.decls(func);
    let own: HashSet<&str> = decls
        .iter()
        .map(|decl| decl.name.as_str())
        .chain(found.signature.params.iter().map(|(name, _)| name.as_str()))
        .chain(
            found
                .signature
                .receiver
                .iter()
                .map(|(name, _)| name.as_str()),
        )
        .collect();
    let line_of = |at: usize| text[..at].matches('\n').count() as u32;
    let mut seen: HashSet<String> = HashSet::new();
    let mut at = from;
    while at < to {
        let byte = bytes[at];
        if !is_word(byte)
            || byte.is_ascii_digit()
            || (at > from && (is_word(bytes[at - 1]) || bytes[at - 1] == b'.'))
        {
            at += 1;
            continue;
        }
        let start = at;
        let mut end = at;
        loop {
            while end < to && is_word(bytes[end]) {
                end += 1;
            }
            if end + 1 < to && bytes[end] == b'.' && is_word(bytes[end + 1]) {
                end += 1;
            } else {
                break;
            }
        }
        at = end;
        let next = skip_space(text, end);
        if bytes.get(next) == Some(&b'(') {
            continue;
        }
        let chain = &text[start..end];
        if !seen.insert(chain.to_string()) {
            continue;
        }
        let names: Vec<&str> = chain.split('.').collect();
        let head = names[0];
        let value = |place: u32, edges: &mut Vec<Edge>| {
            for &from in &places {
                if from != place {
                    edges.push(Edge {
                        from,
                        to: place,
                        line: line_of(start),
                        callee: chain.to_string(),
                        how: StepHow::Value,
                    });
                }
            }
        };
        let is = if own.contains(head) {
            None
        } else if let Some(&(of, var)) = module
            .vars
            .get(&(reading.package.clone(), head.to_string()))
        {
            value(module.reads[of].vars[var].1, edges);
            None
        } else {
            reading.imports.get(head).cloned()
        };
        if names.len() < 2 {
            continue;
        }
        if let Some(path) = &is
            && let Some(&(of, var)) = module.vars.get(&(path.clone(), names[1].to_string()))
        {
            value(module.reads[of].vars[var].1, edges);
        }
        let last = names[names.len() - 1];
        if !last.starts_with(|c: char| c.is_ascii_uppercase()) {
            continue;
        }
        let parts: Vec<Part> = names[..names.len() - 1]
            .iter()
            .map(|name| Part {
                name: (*name).to_string(),
                call: false,
            })
            .collect();
        let door = match module.chain(found.file, Some(func), &parts, start, 0, 0) {
            Is::Package(path) if !path.split('/').next().unwrap_or("").contains('.') => {
                format!("{path}.{last}")
            }
            Is::Value(ty) if !ty.package.split('/').next().unwrap_or("").contains('.') => {
                format!("{}.{}.{last}", ty.package, ty.name)
            }
            _ => continue,
        };
        if let Some((effect, _)) = module.door(&door) {
            for &place in &places {
                seeds.push(Seed {
                    place,
                    what: effect.clone(),
                    certain: false,
                    door: door.clone(),
                    line: line_of(start),
                    outside: false,
                });
            }
        }
    }
}

/// A call of `method` on a value whose type is not known (or is an
/// interface), followed by the method's name among the module's
/// types: those of the calling package first, and only where there
/// are few.
fn by_name(
    module: &Module<'_>,
    method: &str,
    package: &str,
    bounds: &PackageBounds,
    dropped: &mut usize,
    edge: &mut dyn FnMut(u32),
) {
    let Some(all) = module.method_names.get(method) else {
        return;
    };
    let near: Vec<usize> = all
        .iter()
        .copied()
        .filter(|func| module.funcs[*func].package == package)
        .collect();
    let chosen = if near.is_empty() { all.clone() } else { near };
    let families: BTreeSet<(&str, &str)> = chosen
        .iter()
        .map(|func| {
            let found = &module.funcs[*func];
            (found.package.as_str(), found.of.as_deref().unwrap_or(""))
        })
        .collect();
    if families.len() > bounds.candidates || chosen.len() > super::MOST_OF_A_NAME {
        *dropped += 1;
        return;
    }
    for func in chosen {
        edge(module.funcs[func].place);
    }
}

/// What reaches what, up the calls `edges` from what places have
/// themselves (`seeds`): by certain calls from certain seeds first,
/// then by any. Each place of `read` gets each effect and each
/// outside name it reaches, with the call towards it.
pub(super) fn spread(read: &mut PackageRead, edges: &[Edge], seeds: &[Seed]) {
    use std::collections::VecDeque;
    let count = read.places.len();
    let mut into: Vec<Vec<u32>> = vec![Vec::new(); count];
    for (index, edge) in edges.iter().enumerate() {
        into[edge.to as usize].push(index as u32);
    }
    let mut by_what: BTreeMap<(bool, &str), Vec<&Seed>> = BTreeMap::new();
    for seed in seeds {
        by_what
            .entry((seed.outside, seed.what.as_str()))
            .or_default()
            .push(seed);
    }
    let mut effects: Vec<Vec<Got>> = vec![Vec::new(); count];
    let mut refs: Vec<Vec<Got>> = vec![Vec::new(); count];
    let mut reached: Vec<u8> = vec![0; count];
    for ((outside, what), seeds) in &by_what {
        let mut touched: Vec<u32> = Vec::new();
        let mut found: HashMap<u32, Got> = HashMap::new();
        for certain in [true, false] {
            let mark = if certain { 1 } else { 2 };
            let mut queue: VecDeque<u32> = VecDeque::new();
            for seed in seeds {
                if certain && !seed.certain {
                    continue;
                }
                if reached[seed.place as usize] & mark != 0 {
                    continue;
                }
                reached[seed.place as usize] |= mark;
                touched.push(seed.place);
                queue.push_back(seed.place);
                found.entry(seed.place).or_insert_with(|| Got {
                    what: (*what).to_string(),
                    certain: certain && seed.certain,
                    step: None,
                    door: Some((seed.door.clone(), seed.line)),
                });
            }
            while let Some(at) = queue.pop_front() {
                for &index in &into[at as usize] {
                    let edge = &edges[index as usize];
                    if certain && !edge.how.certain() {
                        continue;
                    }
                    if reached[edge.from as usize] & mark != 0 {
                        continue;
                    }
                    reached[edge.from as usize] |= mark;
                    touched.push(edge.from);
                    queue.push_back(edge.from);
                    found.entry(edge.from).or_insert_with(|| Got {
                        what: (*what).to_string(),
                        certain,
                        step: Some(Step {
                            line: edge.line,
                            callee: edge.callee.clone(),
                            to: edge.to,
                            how: edge.how,
                        }),
                        door: None,
                    });
                }
            }
        }
        for place in touched {
            reached[place as usize] = 0;
        }
        let mut found: Vec<(u32, Got)> = found.into_iter().collect();
        found.sort_by_key(|(place, _)| *place);
        for (place, got) in found {
            if *outside {
                refs[place as usize].push(got);
            } else {
                effects[place as usize].push(got);
            }
        }
    }
    for (place, (effects, refs)) in effects.into_iter().zip(refs).enumerate() {
        read.places[place].effects = effects;
        read.places[place].refs = refs;
    }
}
