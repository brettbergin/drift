//! Dependencies are read, not listed: what a package a folder imports
//! reaches, worked out by reading the package where it is installed.
//!
//! - A [`Locator`] is one language's way of finding packages: where
//!   they are installed for a folder, which files of one are read,
//!   and what a file says beyond its calls. Python has one
//!   (`packages_python.rs`); another language adds its own to
//!   [`locators`].
//! - [`PackageRead`] is what reading one package came to: its
//!   modules with the names each binds, its functions with what each
//!   reaches inside the package (effects, and names of other
//!   packages), and its classes. It is worked out from the package's
//!   files alone, so it is kept by their content ([`crate::Lasting`])
//!   and a second folder that uses the same version reads nothing.
//! - [`read`] does it for a folder: the packages its files import,
//!   each from the folder's lock if it names it ([`crate::Lock`]) or
//!   read where it is installed, then what each name the folder
//!   calls reaches ([`Packages`]). [`Packages::apply`] makes each
//!   such call an effect site of its file, as a call of one of the
//!   runtime's doors is, with where the door comes from
//!   ([`crate::Origin`]).
//!
//! **Inside a package** most calls are methods of values, which only
//! a name says anything of. So a package is read by another standard
//! than a folder: a call is followed where the file's imports say
//! what it is, where it is a call on the function's own (`self.x()`,
//! to the class or what it inherits), where the value's class is
//! written beside it (`conn = Pool()`, `self.pool = Pool()`, `with
//! Session() as s`), and otherwise by the method's name alone, among
//! the package's classes, the calling module's first, and only where
//! at most [`PackageBounds::candidates`] have it. A link by name
//! alone makes what it reaches not `certain`. A name is never
//! followed out of the package: another package is reached only
//! through an import.
//!
//! **A class** called from outside is taken hold of: it has the
//! effects of all its methods, and those it inherits. Inside its own
//! package a class made runs its `__init__` alone.
//!
//! This is reachability by calls, roughly, as all of Flow is: it
//! proves nothing of what a package does.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use drift_syntax::Languages;
use serde::{Deserialize, Serialize};

use crate::effects::{self, Written};
use crate::lock::{Lock, Locked, LockedEffect, LockedHow, LockedName};
use crate::{EffectHow, EffectSite, File, Kept, Lasting, Origin, Readers, indent, own, shown};

#[path = "packages_go.rs"]
mod go;
#[path = "packages_python.rs"]
mod python;
#[path = "packages_ruby.rs"]
mod ruby;
#[path = "packages_rust.rs"]
mod rust;

#[path = "packages_javascript.rs"]
mod javascript;

/// The gems that are Ruby's own standard library (`crate::manifests`
/// counts none of them as a new package).
pub(crate) use ruby::RUNTIME_GEMS as RUBY_RUNTIME_GEMS;

/// What changes what [`PackageRead`] holds: kept ones of another
/// number are read again.
const READ: u32 = 2;

/// What a locator is told of where drift runs. Nothing here is read
/// from the process by this crate: whoever asks says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Environment {
    /// `$VIRTUAL_ENV`, where it is set.
    pub virtual_env: Option<PathBuf>,
    /// `$GOMODCACHE`, where it is set: Go's module cache.
    pub go_mod_cache: Option<PathBuf>,
    /// The first folder of `$GOPATH`, where it is set: its `pkg/mod`
    /// is the module cache when `$GOMODCACHE` is not.
    pub go_path: Option<PathBuf>,
    /// `$CARGO_HOME`, where it is set: cargo's registry is in it.
    pub cargo_home: Option<PathBuf>,
    /// The home folder of whoever runs drift, where packages a
    /// person installed for themselves are: `~/go`, `~/.cargo`,
    /// `~/.gem`, `~/.rbenv`.
    pub home: Option<PathBuf>,
    /// The variables a locator asks for ([`Locator::variables`]), as
    /// they were set: `GEM_HOME`, `GEM_PATH`.
    pub variables: BTreeMap<String, std::ffi::OsString>,
    /// The top of the file system, where packages installed for
    /// every user are looked for (`/usr/lib/ruby/gems`). None: they
    /// are not.
    pub system: Option<PathBuf>,
}

/// How far packages are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackageBounds {
    /// The most packages read for one folder, with what they import.
    pub packages: usize,
    /// The most files read of one package.
    pub files: usize,
    /// The most bytes read of one package.
    pub bytes: u64,
    /// The most methods of one name a call by name alone may be to:
    /// with more, the name says too little and the call is dropped.
    pub candidates: usize,
    /// The most packages a chain may go through.
    pub depth: usize,
}

impl Default for PackageBounds {
    fn default() -> Self {
        Self {
            packages: 200,
            files: 4000,
            bytes: 64 * 1024 * 1024,
            candidates: 3,
            depth: 12,
        }
    }
}

/// How a package is held where it is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    /// A folder of modules.
    Folder(PathBuf),
    /// One module, a file.
    File(PathBuf),
    /// Compiled files alone: nothing to read.
    Native(Vec<PathBuf>),
}

/// A package, found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    /// The name it is imported by.
    pub name: String,
    /// Its version, where what installed it says.
    pub version: Option<String>,
    /// What it was installed as, where that is said (`PyYAML` of
    /// `yaml`).
    pub distribution: Option<String>,
    /// The folder of packages it was found in.
    pub root: PathBuf,
    /// How it is held there.
    pub held: Held,
}

/// One file of a package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// Its path from the folder of packages, with `/`.
    pub path: String,
    /// The module it is, written out: `requests.api`.
    pub module: String,
    /// Whether it is the module that is a folder itself (`__init__`).
    pub package: bool,
    /// Where it is.
    pub file: PathBuf,
}

/// The files of a package that are read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// Its files, the nearest its top first.
    pub files: Vec<Source>,
    /// Its compiled modules, written out: `psycopg2._psycopg`.
    pub natives: Vec<String>,
    /// What was left out at a bound, if anything was.
    pub cut: Option<String>,
}

/// A class, as a file's text says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassOutline {
    /// Its name.
    pub name: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// What it inherits, each as written: `Base`, `mixins.Redirect`.
    pub bases: Vec<String>,
    /// The names its body puts for other names (`ConnectionCls =
    /// HTTPConnection`): the name, and what it is for as written.
    pub aliases: Vec<(String, String)>,
}

/// A name the top of a file puts a value in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValueOutline {
    /// The name.
    pub name: String,
    /// The whole statement, as bytes of the file.
    pub bytes: Range<usize>,
    /// What it is another name for, where the value is a chain of
    /// names alone (`get = api.get`).
    pub alias: Option<String>,
    /// What was called to make it, where the value is one call of a
    /// chain of names (`session = Session()`).
    pub made: Option<String>,
}

/// What a file says beyond its functions, calls and imports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    /// Its classes, in order.
    pub classes: Vec<ClassOutline>,
    /// The modules it takes every name of, as written (`from .loader
    /// import *`).
    pub stars: Vec<String>,
    /// The names its top puts values in.
    pub values: Vec<ValueOutline>,
}

/// A name whose value is written to be made by a call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Typed {
    /// The name, or of the function's own the member (`pool` of
    /// `self.pool`).
    pub name: String,
    /// Whether it is a member of the function's own.
    pub on_self: bool,
    /// What is called to make it, as written.
    pub made: String,
}

/// One language's packages: where they are, and how a file of one is
/// read beyond its calls. Nothing here runs the language.
pub trait Locator: Send + Sync {
    /// The language, as a lock names it and as its pack is named.
    fn language(&self) -> &'static str;
    /// The family of files that import these ([`File::family`]).
    fn family(&self) -> &'static str;
    /// The folders of packages for the folder at `folder`, the first
    /// to look in first: what is installed inside it, what its own
    /// rules list (`[dependencies]`, paths from the folder), and what
    /// `environment` says.
    fn roots(&self, folder: &Path, listed: &[String], environment: &Environment) -> Vec<PathBuf>;
    /// The package imported as `name`, in the first of `roots` that
    /// has it.
    fn locate(&self, roots: &[PathBuf], name: &str) -> Option<Located>;
    /// The package an import of `module`, as a file writes it, is of.
    /// None for one written from the importing file (`.db`).
    fn package_of(&self, module: &str) -> Option<String>;
    /// Whether `name` is the language's own: its runtime and standard
    /// library, which the boundary table speaks for.
    fn runtime(&self, name: &str) -> bool;
    /// Whether `name` is a module of the folder whose files are at
    /// `paths`: at its top (it is then the folder's own, whatever is
    /// installed), and anywhere in it (it may be).
    fn own(&self, name: &str, paths: &mut dyn Iterator<Item = &str>) -> (bool, bool);
    /// The files of `located` that are read, within `bounds`.
    fn sources(&self, located: &Located, bounds: &PackageBounds) -> Sources;
    /// `module`, as the module `from` writes it in an import, written
    /// out from the top (`.sessions` in `requests.api` is
    /// `requests.sessions`). `package` says `from` is a folder itself.
    fn absolute(&self, from: &str, package: bool, module: &str) -> Option<String>;
    /// What `text`, a file's, says beyond its calls.
    fn outline(&self, text: &str) -> Outline;
    /// The names in `body`, a function's text, whose values are
    /// written to be made by a call.
    fn typed(&self, body: &str) -> Vec<Typed>;
    /// This locator as it is for the folder at `folder`, where what a
    /// folder says changes which import is which package (Go's
    /// `go.mod`, Rust's `Cargo.toml` and `Cargo.lock`). None, the
    /// default: the same for every folder.
    fn for_folder(
        &self,
        _folder: &Path,
        _listed: &[String],
        _environment: &Environment,
    ) -> Option<Box<dyn Locator>> {
        None
    }
    /// The modules `file`, one of the folder's, imports, as it writes
    /// them. The default: what its imports say.
    fn imports(&self, file: &File) -> Vec<String> {
        file.facts
            .imports
            .iter()
            .map(|import| import.module.clone())
            .collect()
    }
    /// What the call `call` of `file`, one of the folder's, is a call
    /// of: each thing it may be, written out from its package as it is
    /// said (in a site, in the lock: `requests.get`) and as the
    /// package's read has it, and whether the file says only one.
    /// `roots` are where packages are. The default: by what the file
    /// imports, each read as it is said.
    fn called(&self, file: &File, call: usize, roots: &[PathBuf]) -> Option<(Vec<Called>, bool)> {
        let _ = roots;
        let (names, sure) = imported_called(file, call)?;
        let names = names
            .into_iter()
            .map(|name| Called {
                read: name.clone(),
                said: name,
            })
            .collect();
        Some((names, sure))
    }
    /// What `located`, whose files are `sources` read into `files`,
    /// comes to, where this language reads a package its own way;
    /// `doors` are its pack's. None, the default: it is read as
    /// [`Outline`] and [`Locator::typed`] say.
    fn read(
        &self,
        _located: &Located,
        _sources: &Sources,
        _files: &[Arc<File>],
        _doors: &[crate::Door],
        _bounds: &PackageBounds,
    ) -> Option<PackageRead> {
        None
    }
    /// The name a module is called or made by when it is itself
    /// called, if the language calls modules (JavaScript's
    /// `default`): a name of it that is not bound is looked for there
    /// too.
    fn itself(&self) -> Option<&'static str> {
        None
    }
    /// The names a method calls its own by (`self`, `cls`).
    fn selves(&self) -> &'static [&'static str] {
        &["self", "cls"]
    }
    /// The methods that run when a class is made (`__init__`).
    fn makers(&self) -> &'static [&'static str] {
        &["__init__", "__new__"]
    }
    /// The pack a file of a package, at `path`, is read with.
    fn pack(&self, path: &str) -> &'static str {
        let _ = path;
        self.language()
    }
    /// What `text`, a file of a package, takes from other modules
    /// beyond what its pack's imports say: what it hands on from
    /// another (`export { a as b } from "./x"`).
    fn taken(&self, text: &str) -> Vec<crate::Import> {
        let _ = text;
        Vec::new()
    }
    /// What decides what reading `located` comes to beyond its files,
    /// if anything does: it is kept under that too.
    fn keyed(&self, located: &Located) -> String {
        let _ = located;
        String::new()
    }
    /// The environment variables that say where its packages are,
    /// which whoever asks puts in [`Environment::variables`]. None, by
    /// default.
    fn variables(&self) -> &'static [&'static str] {
        &[]
    }
    /// Whether `name`, as a lock writes it, is a name of `package`.
    /// By default a name is written out from its package
    /// (`requests.get` of `requests`); a package of Go's is a path, and
    /// its packages are in it, and a name of a module further in a
    /// package is written with a slash where the language writes that
    /// so (`lodash/fp.merge`).
    fn name_of(&self, package: &str, name: &str) -> bool {
        name == package
            || name
                .strip_prefix(package)
                .is_some_and(|rest| rest.starts_with(['.', '/']))
    }
    /// The names a package the folder's manifests list as `listed`
    /// is imported by, as a lock names them: by default `listed`
    /// itself; of a language whose packages are installed by another
    /// name (Python's distributions), the names found in `roots` that
    /// it installed, none where it is not installed.
    fn listed_as(&self, roots: &[PathBuf], listed: &str) -> Vec<String> {
        let _ = roots;
        vec![listed.to_string()]
    }
    /// Reads the folder's packages into `all` in the language's own
    /// way, and says it did: for a language whose files do not say by
    /// an import which package a name is of (Ruby). False, by default:
    /// the packages are then read by what the folder's files import.
    /// `listed` is what the folder's manifests list that is to be read
    /// too, though nothing calls it (for writing the lock).
    #[allow(clippy::too_many_arguments)]
    fn read_folder(
        &self,
        _asked: &Asked<'_>,
        _listed: &[String],
        _files: &[File],
        _languages: &mut Languages,
        _readers: &mut Readers,
        _go_on: &(dyn Fn() -> bool + Sync),
        _progress: &dyn Fn(&str, usize, usize),
        _all: &mut Packages,
    ) -> bool {
        false
    }
}

/// Whether `name`, as a lock writes it, is a name of the package
/// `package` of `language` ([`Locator::name_of`]).
pub(crate) fn name_of(language: &str, package: &str, name: &str) -> bool {
    match locators()
        .iter()
        .find(|locator| locator.language() == language)
    {
        Some(locator) => locator.name_of(package, name),
        None => python::Python::default().name_of(package, name),
    }
}

/// Every language's locator.
#[must_use]
pub fn locators() -> Vec<Box<dyn Locator>> {
    vec![
        Box::new(python::Python::default()),
        Box::new(javascript::JavaScript::default()),
        Box::new(go::Go::default()),
        Box::new(rust::Rust::default()),
        Box::new(ruby::Ruby),
    ]
}

/// A thing a call of the folder's may be a call of, written out from
/// its package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    /// As it is said: in a site, in the lock (`requests.get`,
    /// `lodash/fp.map`).
    pub said: String,
    /// As the package's read has it, where that is otherwise (the
    /// file a subpath of a package's is).
    pub read: String,
}

/// What the call `call` of `file` is a call of, by what the file
/// imports: each thing it may be, and whether the file says only one.
pub(crate) fn imported_called(file: &File, call: usize) -> Option<(Vec<String>, bool)> {
    let facts = &file.facts;
    let written = Written {
        local_targets: &facts.layout.local_targets,
        functions: &facts.functions,
        imports: &facts.imports,
        text: &facts.text,
        // What a Rust file names (`use`), which no package read here has.
        said: None,
    };
    let call = facts.calls.get(call)?;
    effects::imported_name(&call.callee, call.bytes.start, &written)
}

// ---- What reading one package comes to ----

/// What a name of a module is bound to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binding {
    /// A function: which of the package's places.
    Place(u32),
    /// A class: which of the package's.
    Class(u32),
    /// Another name, written out from its top: what an import brings
    /// in, or what a name is put for.
    Name(String),
    /// A value made where the module is read: the place that is the
    /// statement, and the class called to make it, written out, where
    /// one is.
    Value {
        /// The place the statement is.
        place: u32,
        /// The class it is made by.
        class: Option<String>,
    },
}

/// One module of a package.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleRead {
    /// Its file, from the folder of packages.
    pub file: String,
    /// What each of its names is bound to.
    pub names: BTreeMap<String, Binding>,
    /// The modules it takes every name of, written out.
    pub stars: Vec<String>,
}

/// How a call inside a package was worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepHow {
    /// By what the file imports, or a name of its own module.
    Import,
    /// As a call on the function's own, to its class or what that
    /// inherits.
    Own,
    /// By the class written to make the value it is called on.
    Typed,
    /// As a call of a value the module made.
    Value,
    /// By the method's name alone.
    Name,
    /// As one of the methods of the type a constructor gives back
    /// (Go's `func New() *Client`, Rust's `fn new() -> Self`): the
    /// value is used somewhere, and which of its methods are called
    /// on it is not followed, so not certainly.
    Made,
}

impl StepHow {
    fn certain(self) -> bool {
        matches!(self, Self::Import | Self::Own | Self::Typed)
    }
}

/// The call towards what a place reaches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The line the call is on, from 0.
    pub line: u32,
    /// What is called, as written.
    pub callee: String,
    /// The place called.
    pub to: u32,
    /// How that was worked out.
    pub how: StepHow,
}

/// One thing a place reaches inside its package: an effect, or a name
/// of another package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Got {
    /// The effect, or the name written out (`urllib3.PoolManager`).
    pub what: String,
    /// Whether no call on the way was worked out by a name alone, and
    /// the site is sure.
    pub certain: bool,
    /// The call towards it. None where the place has it itself.
    pub step: Option<Step>,
    /// Where the place has it itself: the door (`http.client.
    /// HTTPConnection`) or what is called, and its line from 0.
    pub door: Option<(String, u32)>,
    /// Of an effect a package's configuration is told by (`env`), or a
    /// name of another package: that every call on the way is certain,
    /// and what the door gives back is used inside, not handed out of
    /// the place ([`handed`]). Never with `certain` false.
    #[serde(default)]
    pub inside: bool,
}

/// A function of a package, or the top of one of its modules, or a
/// statement at the top that makes a value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceRead {
    /// The module it is in.
    pub module: String,
    /// Its name in the module, with what it is written in
    /// (`Session.get`). Empty for the top of the module.
    pub name: String,
    /// The line its name is on, from 0.
    pub line: u32,
    /// The effects it reaches inside the package.
    pub effects: Vec<Got>,
    /// The names of other packages it reaches.
    pub refs: Vec<Got>,
}

/// A class of a package.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassRead {
    /// The module it is in.
    pub module: String,
    /// Its name in the module.
    pub name: String,
    /// What it inherits, each written out from its top.
    pub bases: Vec<String>,
    /// Its methods: which place each is.
    pub methods: BTreeMap<String, u32>,
    /// The members of its own that are written to be made by a class
    /// (`self.pool = Pool()`): that class, written out.
    pub attrs: BTreeMap<String, String>,
    /// The names its body puts for other names (`ConnectionCls =
    /// HTTPConnection`): each written out.
    #[serde(default)]
    pub aliases: BTreeMap<String, String>,
}

/// What a class's own place is kept under among its methods: what
/// making one does beyond its `__init__`, which is being one of the
/// runtime's doors where it inherits one (`class Connection(http.
/// client.HTTPConnection)`).
const CLASS_BODY: &str = "(class)";

/// The doors of a table that a call is, by name written out.
pub(crate) struct CallDoors {
    named: HashMap<String, String>,
    whole: Vec<(String, String)>,
}

impl CallDoors {
    pub(crate) fn new(doors: &[crate::Door]) -> Self {
        let mut made = Self {
            named: HashMap::new(),
            whole: Vec::new(),
        };
        for door in doors {
            // A door by a mention, a method of a type, or one told
            // by what it is handed says nothing of a name alone.
            if door.uses || door.typed || door.args.is_some() || door.module.is_empty() {
                continue;
            }
            if door.module.contains('*') {
                continue;
            }
            // Rust's `std::fs` is written out as every name is.
            let module = door.module.replace("::", ".");
            for name in &door.names {
                if name == "*" {
                    made.whole.push((module.clone(), door.effect.clone()));
                } else {
                    made.named
                        .entry(format!("{module}.{}", name.replace("::", ".")))
                        .or_insert_with(|| door.effect.clone());
                }
            }
        }
        made
    }

    /// The effect of the door `name` is, written out from its module:
    /// a built-in of Node's asked for as `node:fs` is `fs` too.
    fn effect(&self, name: &str) -> Option<&str> {
        self.written(name)
            .or_else(|| self.written(name.strip_prefix("node:")?))
    }

    fn written(&self, name: &str) -> Option<&str> {
        self.named.get(name).map(String::as_str).or_else(|| {
            self.whole
                .iter()
                .find(|(module, _)| {
                    name.strip_prefix(module.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
                })
                .map(|(_, effect)| effect.as_str())
        })
    }
}

/// What reading one package came to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageRead {
    /// Its modules, by name written out.
    pub modules: BTreeMap<String, ModuleRead>,
    /// Its places.
    pub places: Vec<PlaceRead>,
    /// Its classes.
    pub classes: Vec<ClassRead>,
    /// Its compiled modules, written out.
    pub natives: Vec<String>,
    /// The effects of the sure sites anywhere in it.
    pub reaches: Vec<String>,
    /// The other packages its files import, by name.
    pub imports: Vec<String>,
    /// How many files were read, and their bytes.
    pub files: usize,
    /// The bytes of its files.
    pub bytes: u64,
    /// What was left out at a bound, if anything.
    pub cut: Option<String>,
    /// How many calls by name alone were dropped for having too many
    /// methods they could be to.
    pub dropped: usize,
    /// What its files write of the constants of algorithms and wire
    /// protocols, enough to count (`crate::Constants::evidence`).
    #[serde(default)]
    pub constants: Vec<crate::constants::Evidence>,
}

/// What a name written out comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target<'a> {
    Place(&'a str, u32),
    Class(&'a str, u32),
    Module(&'a str, String),
    Value(&'a str, u32, Option<String>),
    /// A compiled module, or a name of one.
    Native(String),
    /// A name of a package that is not among those read.
    Outside(String),
    Missing,
}

/// The packages that are read, by name.
struct World<'a> {
    packages: BTreeMap<&'a str, &'a PackageRead>,
    /// The name a module is called by, if the language calls modules
    /// ([`Locator::itself`]).
    itself: Option<&'static str>,
    /// How many steps working out the name asked for has taken.
    steps: std::cell::Cell<usize>,
}

/// The most names gone through working out what one name is.
const MOST_HOPS: usize = 24;

/// The most steps working out what one name is takes, all ways
/// tried: past them, it is not found.
const MOST_STEPS: usize = 4096;

/// The most methods a call by name alone is followed to, whatever
/// families they are of.
const MOST_OF_A_NAME: usize = 16;

impl<'a> World<'a> {
    fn resolve(&self, name: &str, hops: usize) -> Target<'a> {
        if hops <= 1 {
            self.steps.set(0);
        }
        self.steps.set(self.steps.get() + 1);
        if hops > MOST_HOPS || self.steps.get() > MOST_STEPS {
            return Target::Missing;
        }
        let Some((package, read)) = self.package_of(name) else {
            return self.resolve_path(name, hops);
        };
        let top = package;
        let parts = name[top.len()..].split('.').skip(1);
        let mut at = if read.modules.contains_key(top) {
            Target::Module(package, top.to_string())
        } else if !read.natives.is_empty()
            && (read.modules.is_empty() || read.natives.iter().any(|native| native == top))
        {
            return Target::Native(name.to_string());
        } else {
            // A folder with no module of its own at its top.
            Target::Module(package, top.to_string())
        };
        let mut seen = top.len();
        for part in parts {
            seen += 1 + part.len();
            at = match at {
                Target::Module(package, module) => {
                    self.member(package, read, &module, part, name, seen, hops)
                }
                Target::Class(package, class) => self.method(package, class, part, hops + 1),
                Target::Value(_, _, Some(class)) => {
                    self.resolve(&format!("{class}.{part}"), hops + 1)
                }
                Target::Native(_) => return Target::Native(name.to_string()),
                Target::Outside(outside) => Target::Outside(format!("{outside}.{part}")),
                Target::Place(..) | Target::Value(..) | Target::Missing => Target::Missing,
            };
            if at == Target::Missing {
                return at;
            }
        }
        at
    }

    /// `name`, of a package whose name is a path and not its first
    /// name (Go's `github.com/a/b`): the longest package it is in, the
    /// longest module of it that it starts with, then names.
    fn resolve_path(&self, name: &str, hops: usize) -> Target<'a> {
        let starts = |whole: &str| {
            name.strip_prefix(whole)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '/']))
        };
        let Some((&package, &read)) = self
            .packages
            .iter()
            .filter(|(package, _)| starts(package))
            .max_by_key(|(package, _)| package.len())
        else {
            return Target::Outside(name.to_string());
        };
        let Some(module) = read
            .modules
            .keys()
            .filter(|module| {
                name.strip_prefix(module.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
            .max_by_key(|module| module.len())
        else {
            // No module of it is read: another package's, installed
            // inside this one (JavaScript's `a/node_modules/b`).
            return Target::Outside(name.to_string());
        };
        let mut at = Target::Module(package, module.clone());
        let mut seen = module.len();
        for part in name[module.len()..].split('.').skip(1) {
            seen += 1 + part.len();
            at = match at {
                Target::Module(package, module) => {
                    self.member(package, read, &module, part, name, seen, hops)
                }
                Target::Class(package, class) => self.method(package, class, part, hops + 1),
                Target::Value(_, _, Some(class)) => {
                    self.resolve(&format!("{class}.{part}"), hops + 1)
                }
                Target::Native(_) => return Target::Native(name.to_string()),
                Target::Outside(outside) => Target::Outside(format!("{outside}.{part}")),
                Target::Place(..) | Target::Value(..) | Target::Missing => Target::Missing,
            };
            if at == Target::Missing {
                return at;
            }
        }
        at
    }

    /// The package `name` is a name of: the one whose name is the
    /// most of its start, up to a dot (`socket.io` of
    /// `socket.io.connect`).
    fn package_of(&self, name: &str) -> Option<(&'a str, &'a PackageRead)> {
        let mut end = name.len();
        loop {
            if let Some((&package, &read)) = self.packages.get_key_value(&name[..end]) {
                return Some((package, read));
            }
            end = name[..end].rfind('.')?;
        }
    }

    /// The name `part` of the module `module` of `read`.
    #[allow(clippy::too_many_arguments)]
    fn member(
        &self,
        package: &'a str,
        read: &'a PackageRead,
        module: &str,
        part: &str,
        whole: &str,
        seen: usize,
        hops: usize,
    ) -> Target<'a> {
        if hops > MOST_HOPS {
            return Target::Missing;
        }
        let inner = format!("{module}.{part}");
        if let Some(found) = read.modules.get(module) {
            match found.names.get(part) {
                Some(Binding::Place(place)) => return Target::Place(package, *place),
                Some(Binding::Class(class)) => return Target::Class(package, *class),
                Some(Binding::Value { place, class }) => {
                    return Target::Value(package, *place, class.clone());
                }
                Some(Binding::Name(name)) if *name != inner => {
                    let found = self.resolve(name, hops + 1);
                    if found != Target::Missing {
                        return found;
                    }
                }
                _ => {}
            }
        }
        if read.modules.contains_key(&inner)
            || read
                .modules
                .keys()
                .any(|name| name.starts_with(&inner) && name[inner.len()..].starts_with('.'))
        {
            return Target::Module(package, inner);
        }
        if read.natives.contains(&inner) {
            return Target::Native(whole[..seen].to_string());
        }
        if let Some(found) = read.modules.get(module)
            && self.itself != Some(part)
        {
            for star in &found.stars {
                let found = self.resolve(&format!("{star}.{part}"), hops + 1);
                if found != Target::Missing {
                    return found;
                }
            }
        }
        // Where a module is called itself: that is the module, where
        // it binds nothing to it, and a name it does not bind may be
        // one of what it binds there.
        if let Some(itself) = self.itself
            && !part.starts_with('#')
        {
            if part == itself {
                return Target::Module(package, module.to_string());
            }
            if read
                .modules
                .get(module)
                .is_some_and(|found| found.names.contains_key(itself))
            {
                return match self.member(package, read, module, itself, whole, seen, hops + 1) {
                    Target::Class(package, class) => self.method(package, class, part, hops + 1),
                    Target::Value(_, _, Some(class)) => {
                        self.resolve(&format!("{class}.{part}"), hops + 1)
                    }
                    Target::Module(of, other) if other != module => match self.packages.get(of) {
                        Some(read) => self.member(of, read, &other, part, whole, seen, hops + 1),
                        None => Target::Missing,
                    },
                    Target::Outside(outside) => Target::Outside(format!("{outside}.{part}")),
                    _ => Target::Missing,
                };
            }
        }
        Target::Missing
    }

    /// The method `name` of class `class` of `package`, or of what
    /// it inherits: what is read first, then a class that is not.
    fn method(&self, package: &'a str, class: u32, name: &str, hops: usize) -> Target<'a> {
        if hops > MOST_HOPS {
            return Target::Missing;
        }
        let Some(found) = self
            .packages
            .get(package)
            .and_then(|read| read.classes.get(class as usize))
        else {
            return Target::Missing;
        };
        if let Some(place) = found.methods.get(name) {
            return Target::Place(package, *place);
        }
        if let Some(alias) = found.aliases.get(name) {
            let found = self.resolve(alias, hops + 1);
            if found != Target::Missing {
                return found;
            }
        }
        let mut outside = None;
        for base in &found.bases {
            match self.resolve(base, hops + 1) {
                Target::Class(package, class) => {
                    match self.method(package, class, name, hops + 1) {
                        Target::Missing => {}
                        Target::Outside(found) => {
                            outside.get_or_insert(found);
                        }
                        found => return found,
                    }
                }
                Target::Outside(base) => {
                    outside.get_or_insert(format!("{base}.{name}"));
                }
                _ => {}
            }
        }
        outside.map_or(Target::Missing, Target::Outside)
    }

    /// Every method of class `class` of `package` and of what it
    /// inherits that is read, and the classes it inherits that are
    /// not.
    fn all_methods(
        &self,
        package: &'a str,
        class: u32,
        hops: usize,
        places: &mut Vec<(&'a str, u32)>,
        outside: &mut Vec<String>,
    ) {
        if hops > MOST_HOPS {
            return;
        }
        let Some(found) = self
            .packages
            .get(package)
            .and_then(|read| read.classes.get(class as usize))
        else {
            return;
        };
        for place in found.methods.values() {
            if !places.contains(&(package, *place)) {
                places.push((package, *place));
            }
        }
        for base in &found.bases {
            match self.resolve(base, hops + 1) {
                Target::Class(package, class) => {
                    self.all_methods(package, class, hops + 1, places, outside);
                }
                Target::Outside(base) if !outside.contains(&base) => outside.push(base),
                _ => {}
            }
        }
    }
}

/// One call worked out inside a package.
struct Edge {
    from: u32,
    to: u32,
    line: u32,
    callee: String,
    how: StepHow,
    /// Where the call is written, to tell whether what it gives back
    /// is handed out of `from`. None: it is.
    within: Option<Within>,
}

/// Where a door or a call is written in a file of a package.
#[derive(Clone, Debug)]
struct Within {
    /// Which file, by its place in [`Handing`]'s.
    file: u32,
    /// The door or the call, as bytes of the file.
    bytes: Range<usize>,
    /// The function it is in, as bytes of the file.
    scope: Range<usize>,
}

/// Whether `what` is an effect configuration is told by: reading the
/// environment (`config`, docs/capabilities.md). Of these, what a
/// package reads for itself and does not hand out of the name called
/// is not configuration ([`handed`]).
pub(crate) fn configures(what: &str) -> bool {
    what == "env" || (what.starts_with("env.") && what != "env.write")
}

/// The files of one package, to tell whether what a door or a call
/// gives back is handed out of the function it is in
/// ([`crate::link::handed_out`]): asked only of a call on a certain
/// way to the environment, and kept once asked.
struct Handing<'a> {
    texts: Vec<&'a str>,
    statements: Vec<std::cell::OnceCell<crate::link::Statements>>,
    selves: &'a [&'a str],
    implicit: bool,
    /// Ruby's ways of handing out (`crate::link::handed_out`).
    ruby: bool,
}

impl<'a> Handing<'a> {
    fn new(texts: Vec<&'a str>, selves: &'a [&'a str], implicit: bool) -> Self {
        let statements = texts.iter().map(|_| std::cell::OnceCell::new()).collect();
        Self {
            texts,
            statements,
            selves,
            implicit,
            ruby: false,
        }
    }

    /// For the files of a gem: a method hands back what it ends with,
    /// and Ruby's ways of handing out are read.
    fn ruby(texts: Vec<&'a str>) -> Self {
        Self {
            ruby: true,
            ..Self::new(texts, &["self"], true)
        }
    }

    /// Whether what is written at `within` is handed out of its
    /// function. None, at a module's top or where it is not known: it
    /// is.
    fn handed(&self, within: Option<&Within>) -> bool {
        let Some(within) = within else {
            return true;
        };
        let Some(text) = self.texts.get(within.file as usize) else {
            return true;
        };
        if within.scope.end > text.len() || within.bytes.end > text.len() {
            return true;
        }
        let statements =
            self.statements[within.file as usize].get_or_init(|| crate::link::Statements::of(text));
        crate::link::handed_out(
            text,
            statements,
            &within.scope,
            &within.bytes,
            self.selves,
            self.implicit,
            self.ruby,
        )
    }
}

/// What a place has itself: an effect or an outside name, whether
/// certainly, the door, and its line.
struct Seed {
    place: u32,
    what: String,
    certain: bool,
    door: String,
    line: u32,
    outside: bool,
    /// Where the door or the call is written. None: what it gives
    /// back is handed out.
    within: Option<Within>,
}

/// One file of a package as it is being read.
struct Reading<'a> {
    source: &'a Source,
    file: &'a File,
    /// For each function, the place it is or belongs to.
    owner: Vec<u32>,
    /// For each function, the class it is a method of.
    class_of: Vec<Option<u32>>,
    /// The module's top.
    top: u32,
    /// The statements at the top that make values: their bytes and
    /// place.
    values: Vec<(Range<usize>, u32)>,
    /// For each function with a name, what its names are made by.
    typed: HashMap<usize, HashMap<String, String>>,
}

/// What is called, without space.
fn spaced(callee: &str) -> String {
    let spaced: String = callee.chars().filter(|c| !c.is_whitespace()).collect();
    // What TypeScript writes for a call of an imported name, `(0,
    // api_1.get)(url)`, is a call of the name.
    match spaced
        .strip_prefix("(0,")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        Some(inner) if inner.split('.').all(is_name) => inner.to_string(),
        _ => spaced,
    }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80)
}

/// Methods a value of the language's own has that a class of a
/// package often has too: a call of one by its name alone says
/// nothing of whose it is.
const COMMON: &[&str] = &[
    "get", "pop", "update", "add", "remove", "clear", "copy", "insert", "close", "read", "write",
    "flush", "seek", "tell", "items", "keys", "values",
];

/// A value at a module's top, to be bound later: its module, its
/// name, its place, and what it is another name for or is made by.
type LaterValue = (String, String, u32, Option<String>, Option<String>);

/// Reads the files of one package into what it comes to.
fn build(
    locator: &dyn Locator,
    name: &str,
    sources: &Sources,
    files: &[Arc<File>],
    texts: &HashMap<String, String>,
    doors: &CallDoors,
    bounds: &PackageBounds,
) -> PackageRead {
    let mut read = PackageRead {
        natives: sources.natives.clone(),
        cut: sources.cut.clone(),
        ..PackageRead::default()
    };
    let by_path: HashMap<&str, &File> = files
        .iter()
        .map(|file| (file.path.as_str(), file.as_ref()))
        .collect();
    let mut readings: Vec<Reading<'_>> = Vec::new();
    let mut imports: BTreeSet<String> = BTreeSet::new();
    let mut reaches: BTreeSet<String> = BTreeSet::new();
    // What each value at a module's top is another name for, or is
    // made by, as written: bound once every module's own names are.
    let mut later: Vec<LaterValue> = Vec::new();
    let mut class_made: Vec<(u32, String, String, String)> = Vec::new();
    let mut class_lines: Vec<u32> = Vec::new();
    for source in &sources.files {
        let Some(file) = by_path.get(source.path.as_str()).copied() else {
            continue;
        };
        let facts = &file.facts;
        // A file with no function and no call keeps no text of its
        // own; what it says beyond those is read from its text all the
        // same (`export * from "./x"`).
        let text: &str = if facts.text.is_empty() {
            texts.get(&source.path).map_or("", String::as_str)
        } else {
            &facts.text
        };
        read.files += 1;
        read.bytes += text.len() as u64;
        let outline = locator.outline(text);
        let mut module = ModuleRead {
            file: source.path.clone(),
            ..ModuleRead::default()
        };
        // What it imports, and what it hands on from elsewhere.
        let taken = locator.taken(text);
        for import in facts.imports.iter().chain(&taken) {
            let Some(whole) = locator.absolute(&source.module, source.package, &import.module)
            else {
                continue;
            };
            if let Some(top) = locator.package_of(&whole)
                && top != name
                && !locator.runtime(&top)
            {
                imports.insert(top);
            }
            let (local, bound) = match &import.name {
                None if import.local == import.module => {
                    // `import os.path` binds `os`; where a package is
                    // found further in (JavaScript's nested
                    // `node_modules`), the name stays as written.
                    let local = import.local.split('.').next().unwrap_or(&import.local);
                    let first = whole.split('.').next().unwrap_or(&whole).to_string();
                    (local.to_string(), first)
                }
                None => (import.local.clone(), whole),
                Some(taken) => (import.local.clone(), format!("{whole}.{taken}")),
            };
            if is_name(&local) {
                module.names.entry(local).or_insert(Binding::Name(bound));
            }
        }
        for star in &outline.stars {
            if let Some(whole) = locator.absolute(&source.module, source.package, star) {
                if let Some(top) = locator.package_of(&whole)
                    && top != name
                    && !locator.runtime(&top)
                {
                    imports.insert(top);
                }
                module.stars.push(whole);
            }
        }
        // Its top, then the values its top makes.
        let top = read.places.len() as u32;
        read.places.push(PlaceRead {
            module: source.module.clone(),
            ..PlaceRead::default()
        });
        let line_of = |byte: usize| -> u32 {
            text.get(..byte.min(text.len()))
                .map_or(0, |before| before.matches('\n').count() as u32)
        };
        let mut values: Vec<(Range<usize>, u32)> = Vec::new();
        for value in &outline.values {
            let place = read.places.len() as u32;
            read.places.push(PlaceRead {
                module: source.module.clone(),
                name: value.name.clone(),
                line: line_of(value.bytes.start),
                ..PlaceRead::default()
            });
            values.push((value.bytes.clone(), place));
            later.push((
                source.module.clone(),
                value.name.clone(),
                place,
                value.alias.clone(),
                value.made.clone(),
            ));
        }
        // Its classes: what each is written in is before its name.
        let class_base = read.classes.len() as u32;
        let functions = &facts.functions;
        let enclosing_function = |at: usize, but: Option<usize>| -> Option<usize> {
            functions
                .iter()
                .enumerate()
                .filter(|(index, function)| {
                    Some(*index) != but
                        && function.bytes.start <= at
                        && at < function.bytes.end
                        && !function.name.is_empty()
                })
                .max_by_key(|(_, function)| function.bytes.start)
                .map(|(index, _)| index)
        };
        let mut in_function: Vec<bool> = Vec::new();
        for (index, class) in outline.classes.iter().enumerate() {
            let around: Vec<&ClassOutline> = outline.classes[..index]
                .iter()
                .filter(|other| {
                    other.bytes.start < class.bytes.start && class.bytes.start < other.bytes.end
                })
                .collect();
            let mut qualified: Vec<&str> = around.iter().map(|other| other.name.as_str()).collect();
            qualified.push(&class.name);
            in_function.push(enclosing_function(class.bytes.start, None).is_some());
            class_lines.push(line_of(class.bytes.start));
            read.classes.push(ClassRead {
                module: source.module.clone(),
                name: qualified.join("."),
                bases: class.bases.clone(),
                aliases: class.aliases.iter().cloned().collect(),
                ..ClassRead::default()
            });
        }
        // Its functions.
        let mut owner: Vec<u32> = vec![u32::MAX; functions.len()];
        let mut class_of: Vec<Option<u32>> = vec![None; functions.len()];
        let mut names: Vec<String> = vec![String::new(); functions.len()];
        for (index, function) in functions.iter().enumerate() {
            if function.name.is_empty() {
                continue;
            }
            let outer = enclosing_function(function.bytes.start, Some(index))
                .filter(|outer| functions[*outer].bytes.start < function.bytes.start);
            // The innermost class it is written in, if no function is
            // between them.
            let class = outline
                .classes
                .iter()
                .enumerate()
                .filter(|(_, class)| {
                    class.bytes.start < function.bytes.start
                        && function.bytes.start < class.bytes.end
                })
                .max_by_key(|(_, class)| class.bytes.start)
                .filter(|(_, class)| {
                    outer.is_none_or(|outer| functions[outer].bytes.start < class.bytes.start)
                })
                .map(|(index, _)| class_base + index as u32);
            let qualified = match (class, outer) {
                (Some(class), _) => {
                    format!("{}.{}", read.classes[class as usize].name, function.name)
                }
                (None, Some(outer)) => format!("{}.{}", names[outer], function.name),
                (None, None) => function.name.clone(),
            };
            let place = read.places.len() as u32;
            read.places.push(PlaceRead {
                module: source.module.clone(),
                name: qualified.clone(),
                line: function.at.line,
                ..PlaceRead::default()
            });
            owner[index] = place;
            class_of[index] = class;
            names[index] = qualified;
            match class {
                Some(class) => {
                    read.classes[class as usize]
                        .methods
                        .entry(function.name.clone())
                        .or_insert(place);
                }
                None if outer.is_none() => {
                    module
                        .names
                        .insert(function.name.clone(), Binding::Place(place));
                }
                None => {}
            }
        }
        // A function with no name belongs to the one round it.
        for index in 0..functions.len() {
            if owner[index] != u32::MAX {
                continue;
            }
            owner[index] = match enclosing_function(functions[index].bytes.start, Some(index)) {
                Some(outer) => owner[outer],
                None => values
                    .iter()
                    .find(|(bytes, _)| {
                        bytes.start <= functions[index].bytes.start
                            && functions[index].bytes.start < bytes.end
                    })
                    .map_or(top, |(_, place)| *place),
            };
        }
        for (index, class) in outline.classes.iter().enumerate() {
            let at = class_base + index as u32;
            if !in_function[index] && !read.classes[at as usize].name.contains('.') {
                module.names.insert(class.name.clone(), Binding::Class(at));
            }
        }
        // What each function's names are written to be made by.
        let mut typed: HashMap<usize, HashMap<String, String>> = HashMap::new();
        for (index, function) in functions.iter().enumerate() {
            if function.name.is_empty() {
                continue;
            }
            let Some(body) = text.get(function.bytes.clone()) else {
                continue;
            };
            let mut made: HashMap<String, Option<String>> = HashMap::new();
            for one in locator.typed(body) {
                if one.on_self {
                    if let Some(class) = class_of[index] {
                        class_made.push((class, source.module.clone(), one.name, one.made));
                    }
                    continue;
                }
                made.entry(one.name)
                    .and_modify(|had| {
                        if had.as_deref() != Some(one.made.as_str()) {
                            *had = None;
                        }
                    })
                    .or_insert(Some(one.made));
            }
            let made: HashMap<String, String> = made
                .into_iter()
                .filter_map(|(name, made)| Some((name, made?)))
                .collect();
            if !made.is_empty() {
                typed.insert(index, made);
            }
        }
        read.modules.insert(source.module.clone(), module);
        readings.push(Reading {
            source,
            file,
            owner,
            class_of,
            top,
            values,
            typed,
        });
    }
    // A name as a module writes it, written out from the top: by
    // what the module binds it to, and what it takes whole.
    let written_out = |read: &PackageRead, module: &str, written: &str| -> Option<String> {
        let (head, rest) = written
            .split_once('.')
            .map_or((written, ""), |(head, rest)| (head, rest));
        let found = read.modules.get(module)?;
        let join = |start: &str| {
            if rest.is_empty() {
                start.to_string()
            } else {
                format!("{start}.{rest}")
            }
        };
        match found.names.get(head) {
            Some(Binding::Name(name)) => Some(join(name)),
            Some(_) => Some(join(&format!("{module}.{head}"))),
            None => {
                let world = World {
                    packages: BTreeMap::from([(name, read)]),
                    itself: locator.itself(),
                    steps: std::cell::Cell::default(),
                };
                found.stars.iter().find_map(|star| {
                    let whole = format!("{star}.{head}");
                    (world.resolve(&whole, 0) != Target::Missing).then(|| join(&whole))
                })
            }
        }
    };
    // The values at each module's top, now that its own names are
    // bound: a function or a class of the same name stands.
    for (module, value, place, alias, made) in later {
        let bound = match alias.and_then(|alias| written_out(&read, &module, &alias)) {
            Some(whole) if whole != format!("{module}.{value}") => Binding::Name(whole),
            _ => Binding::Value {
                place,
                class: made.and_then(|made| written_out(&read, &module, &made)),
            },
        };
        if let Some(found) = read.modules.get_mut(&module) {
            match found.names.get(&value) {
                Some(Binding::Place(_) | Binding::Class(_)) => {}
                _ => {
                    found.names.insert(value, bound);
                }
            }
        }
    }
    // What each class inherits, and what its own members are made by,
    // written out.
    for index in 0..read.classes.len() {
        let module = read.classes[index].module.clone();
        let bases: Vec<String> = read.classes[index]
            .bases
            .iter()
            .filter_map(|base| written_out(&read, &module, base))
            .collect();
        read.classes[index].bases = bases;
        let aliases: BTreeMap<String, String> = read.classes[index]
            .aliases
            .iter()
            .filter(|(alias, _)| !read.classes[index].methods.contains_key(*alias))
            .filter_map(|(alias, of)| Some((alias.clone(), written_out(&read, &module, of)?)))
            .collect();
        read.classes[index].aliases = aliases;
    }
    // A class that inherits one of the runtime's doors is that door
    // where one is made.
    let mut class_doors: Vec<(u32, String, String, u32)> = Vec::new();
    for index in 0..read.classes.len() {
        let found: Vec<(String, String)> = read.classes[index]
            .bases
            .iter()
            .filter_map(|base| Some((base.clone(), doors.effect(base)?.to_string())))
            .collect();
        if found.is_empty() {
            continue;
        }
        let place = read.places.len() as u32;
        read.places.push(PlaceRead {
            module: read.classes[index].module.clone(),
            name: read.classes[index].name.clone(),
            line: class_lines[index],
            ..PlaceRead::default()
        });
        read.classes[index]
            .methods
            .insert(CLASS_BODY.to_string(), place);
        for (base, effect) in found {
            class_doors.push((place, effect, base, class_lines[index]));
        }
    }
    let mut made_by: BTreeMap<(u32, String), Option<String>> = BTreeMap::new();
    for (class, module, member, made) in class_made {
        let whole = written_out(&read, &module, &made);
        made_by
            .entry((class, member))
            .and_modify(|had| {
                if *had != whole {
                    *had = None;
                }
            })
            .or_insert(whole);
    }
    for ((class, member), made) in made_by {
        if let Some(made) = made {
            read.classes[class as usize].attrs.insert(member, made);
        }
    }
    // The methods of each name, for a call by name alone.
    let mut methods: HashMap<&str, Vec<(u32, u32)>> = HashMap::new();
    for (index, class) in read.classes.iter().enumerate() {
        for (method, place) in &class.methods {
            methods
                .entry(method.as_str())
                .or_default()
                .push((*place, index as u32));
        }
    }
    let world = World {
        packages: BTreeMap::from([(name, &read)]),
        itself: locator.itself(),
        steps: std::cell::Cell::default(),
    };
    let class_name = |class: u32| -> String {
        let found = &read.classes[class as usize];
        format!("{}.{}", found.module, found.name)
    };
    // The member `member` of class `class`, or of what it inherits:
    // the class it is made by.
    fn member_of(
        world: &World<'_>,
        package: &str,
        class: u32,
        member: &str,
        hops: usize,
    ) -> Option<String> {
        if hops > MOST_HOPS {
            return None;
        }
        let found = world.packages.get(package)?.classes.get(class as usize)?;
        if let Some(made) = found.attrs.get(member) {
            return Some(made.clone());
        }
        found
            .bases
            .iter()
            .find_map(|base| match world.resolve(base, hops + 1) {
                Target::Class(package, class) => member_of(world, package, class, member, hops + 1),
                _ => None,
            })
    }
    // The class furthest up what `class` inherits that has the method
    // `method`: classes that share one have one method between them,
    // each its own way.
    fn family(world: &World<'_>, package: &str, class: u32, method: &str, hops: usize) -> u32 {
        if hops > MOST_HOPS {
            return class;
        }
        let Some(found) = world
            .packages
            .get(package)
            .and_then(|read| read.classes.get(class as usize))
        else {
            return class;
        };
        for base in &found.bases {
            if let Target::Class(of, base) = world.resolve(base, hops + 1)
                && of == package
                && matches!(world.method(of, base, method, hops + 1), Target::Place(..))
            {
                return family(world, package, base, method, hops + 1);
            }
        }
        class
    }
    let families: RefCell<HashMap<(u32, String), u32>> = RefCell::default();
    let family = |world: &World<'_>, package: &str, class: u32, method: &str, hops: usize| -> u32 {
        if let Some(known) = families.borrow().get(&(class, method.to_string())) {
            return *known;
        }
        let root = family(world, package, class, method, hops);
        families
            .borrow_mut()
            .insert((class, method.to_string()), root);
        root
    };
    let mut edges: Vec<Edge> = Vec::new();
    let mut seeds: Vec<Seed> = class_doors
        .into_iter()
        .map(|(place, what, door, line)| {
            reaches.insert(what.clone());
            Seed {
                place,
                what,
                certain: true,
                door,
                line,
                outside: false,
                within: None,
            }
        })
        .collect();
    let mut dropped = 0usize;
    for (file_index, reading) in readings.iter().enumerate() {
        let facts = &reading.file.facts;
        let text: &str = &facts.text;
        let functions = &facts.functions;
        let module = reading.source.module.as_str();
        // The innermost function a byte is in, and the place it
        // belongs to.
        let around = |at: usize| -> Option<usize> {
            functions
                .iter()
                .enumerate()
                .filter(|(_, function)| function.bytes.start <= at && at < function.bytes.end)
                .max_by_key(|(_, function)| function.bytes.start)
                .map(|(index, _)| index)
        };
        let place_of = |at: usize| -> u32 {
            match around(at) {
                Some(function) => reading.owner[function],
                None => reading
                    .values
                    .iter()
                    .find(|(bytes, _)| bytes.start <= at && at < bytes.end)
                    .map_or(reading.top, |(_, place)| *place),
            }
        };
        // Where a door or a call at `bytes` is written: in the
        // outermost function round it that is of its place.
        let within_of = |bytes: &Range<usize>| -> Option<Within> {
            let at = bytes.start;
            let owner = reading.owner[around(at)?];
            let scope = functions
                .iter()
                .enumerate()
                .filter(|(index, function)| {
                    function.bytes.start <= at
                        && at < function.bytes.end
                        && reading.owner[*index] == owner
                })
                .min_by_key(|(_, function)| function.bytes.start)
                .map(|(_, function)| function.bytes.clone())?;
            Some(Within {
                file: file_index as u32,
                bytes: bytes.clone(),
                scope,
            })
        };
        // What the file's own sites are.
        let mut own_doors: HashSet<usize> = HashSet::new();
        for site in &facts.effects {
            if site.sure {
                reaches.insert(site.effect.clone());
            }
            if site.call {
                own_doors.insert(site.bytes.start);
            }
            let door = if site.module.is_empty() {
                site.name.clone()
            } else {
                format!("{}.{}", site.module, site.name)
            };
            seeds.push(Seed {
                place: place_of(site.bytes.start),
                what: site.effect.clone(),
                certain: site.sure,
                door,
                line: site.at.line,
                outside: false,
                within: within_of(&site.bytes),
            });
        }
        for call in &facts.calls {
            // A door is what it is.
            if own_doors.contains(&call.bytes.start) {
                continue;
            }
            let at = call.bytes.start;
            let from = place_of(at);
            let within = within_of(&call.bytes);
            let inner = around(at);
            // The named function round it, and the class that is a
            // method of.
            let mut named = inner;
            while let Some(index) = named {
                if !functions[index].name.is_empty() {
                    break;
                }
                named = functions
                    .iter()
                    .enumerate()
                    .filter(|(other, function)| {
                        *other != index
                            && function.bytes.start <= functions[index].bytes.start
                            && functions[index].bytes.end <= function.bytes.end
                    })
                    .max_by_key(|(_, function)| function.bytes.start)
                    .map(|(other, _)| other);
            }
            let class = named.and_then(|index| reading.class_of[index]);
            let callee = spaced(&call.callee);
            let parts: Vec<&str> = callee.split('.').collect();
            let plain = parts.iter().all(|part| is_name(part));
            let handed = |name: &str| {
                functions.iter().any(|function| {
                    function.bytes.start <= at
                        && at < function.bytes.end
                        && own::handed(text, &function.bytes, name)
                })
            };
            // What the call is of, written out, and how that was
            // worked out; or the method's name alone.
            let mut whole: Option<(String, StepHow)> = None;
            let mut by_name: Option<&str> = None;
            if plain {
                let head = parts[0];
                let own_call = locator.selves().contains(&head) && class.is_some();
                if own_call {
                    let class = class.unwrap_or_default();
                    match parts.len() {
                        1 => {}
                        2 => {
                            let of = format!("{}.{}", class_name(class), parts[1]);
                            if world.resolve(&of, 0) == Target::Missing {
                                by_name = Some(parts[1]);
                            } else {
                                whole = Some((of, StepHow::Own));
                            }
                        }
                        _ => match member_of(&world, name, class, parts[1], 0) {
                            Some(made) => {
                                whole = Some((
                                    format!("{made}.{}", parts[2..].join(".")),
                                    StepHow::Typed,
                                ));
                            }
                            None => by_name = parts.last().copied(),
                        },
                    }
                } else if head == "super" && parts.len() == 2 && class.is_some() {
                    // JavaScript's `super.send()`: the class above.
                    let class = class.unwrap_or_default();
                    whole = read.classes[class as usize]
                        .bases
                        .iter()
                        .map(|base| format!("{base}.{}", parts[1]))
                        .find(|of| world.resolve(of, 0) != Target::Missing)
                        .map(|of| (of, StepHow::Own));
                } else if handed(head) {
                    if parts.len() > 1 {
                        by_name = parts.last().copied();
                    }
                } else if let Some(made) = named
                    .and_then(|index| reading.typed.get(&index))
                    .and_then(|typed| typed.get(head))
                    .filter(|_| parts.len() > 1)
                {
                    // Made by what the file cannot say: its name is
                    // all there is.
                    match written_out(&read, module, made) {
                        Some(made) => {
                            whole =
                                Some((format!("{made}.{}", parts[1..].join(".")), StepHow::Typed));
                        }
                        None => by_name = parts.last().copied(),
                    }
                } else {
                    // A function written in the one round the call.
                    let local = (parts.len() == 1)
                        .then(|| {
                            functions.iter().enumerate().find(|(index, function)| {
                                function.name == head
                                    && reading.class_of[*index].is_none()
                                    && named.is_some_and(|outer| {
                                        *index != outer
                                            && functions[outer].bytes.start <= function.bytes.start
                                            && function.bytes.end <= functions[outer].bytes.end
                                    })
                            })
                        })
                        .flatten();
                    if let Some((index, _)) = local {
                        if reading.owner[index] != from {
                            edges.push(Edge {
                                from,
                                to: reading.owner[index],
                                line: call.at.line,
                                callee: callee.clone(),
                                how: StepHow::Import,
                                within: within.clone(),
                            });
                        }
                        continue;
                    }
                    match written_out(&read, module, &callee) {
                        Some(of) => whole = Some((of, StepHow::Import)),
                        None if parts.len() > 1 => by_name = parts.last().copied(),
                        None => {}
                    }
                }
            } else if let Some(method) =
                callee.strip_prefix("super().").filter(|rest| is_name(rest))
            {
                if let Some(class) = class {
                    whole = read.classes[class as usize]
                        .bases
                        .iter()
                        .map(|base| format!("{base}.{method}"))
                        .find(|of| world.resolve(of, 0) != Target::Missing)
                        .map(|of| (of, StepHow::Own));
                }
            } else if let Some((before, method)) = callee.rsplit_once('.')
                && is_name(method)
            {
                // `Session().get`: a method of what a class makes.
                let made = before
                    .split_once('(')
                    .filter(|(made, _)| before.ends_with(')') && made.split('.').all(is_name))
                    .and_then(|(made, _)| written_out(&read, module, made))
                    .filter(|made| {
                        matches!(
                            world.resolve(made, 0),
                            Target::Class(..) | Target::Outside(_)
                        )
                    });
                match made {
                    Some(made) => whole = Some((format!("{made}.{method}"), StepHow::Typed)),
                    None => by_name = Some(method),
                }
            }
            let line = call.at.line;
            if let Some((of, how)) = whole {
                let mut edge = |to: u32, how: StepHow| {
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
                };
                let outside = |of: String, seeds: &mut Vec<Seed>| {
                    let top = of.split('.').next().unwrap_or(&of);
                    let own = of == name || of.starts_with(&format!("{name}."));
                    // One of the runtime's doors, had through a name
                    // of the package's.
                    if locator.runtime(top) {
                        if let Some(effect) = doors.effect(&of) {
                            seeds.push(Seed {
                                place: from,
                                what: effect.to_string(),
                                certain: how.certain(),
                                door: of,
                                line,
                                outside: false,
                                within: within.clone(),
                            });
                        }
                        return;
                    }
                    if !own {
                        seeds.push(Seed {
                            place: from,
                            what: of,
                            certain: how.certain(),
                            door: callee.clone(),
                            line,
                            outside: true,
                            within: within.clone(),
                        });
                    }
                };
                let mut target = world.resolve(&of, 0);
                // A module called is what it is called by.
                if let (Target::Module(..), Some(itself)) = (&target, locator.itself()) {
                    target = world.resolve(&format!("{of}.{itself}"), 0);
                }
                match target {
                    Target::Place(_, place) => {
                        edge(place, how);
                        // A call on the function's own may be to what
                        // a class further down puts in the method's
                        // place: said, and not certain. One sent to
                        // `super()` is to the class above, and no
                        // other.
                        let method = of.rsplit('.').next().unwrap_or(&of);
                        if how == StepHow::Own
                            && !callee.starts_with("super().")
                            && !callee.starts_with("super.")
                            && let Some(all) = methods.get(method)
                            && let Some((_, class)) = all.iter().find(|(had, _)| *had == place)
                        {
                            let root = family(&world, name, *class, method, 0);
                            let others: Vec<u32> = all
                                .iter()
                                .filter(|(other, class)| {
                                    *other != place
                                        && family(&world, name, *class, method, 0) == root
                                })
                                .map(|(other, _)| *other)
                                .collect();
                            if others.len() <= MOST_OF_A_NAME {
                                for other in others {
                                    edge(other, StepHow::Name);
                                }
                            }
                        }
                    }
                    Target::Class(package, class) => {
                        // A class made runs what makes it.
                        for maker in locator.makers() {
                            if let Target::Place(_, place) = world.method(package, class, maker, 0)
                            {
                                edge(place, how);
                            }
                        }
                        if let Target::Place(_, place) = world.method(package, class, CLASS_BODY, 0)
                        {
                            edge(place, how);
                        }
                        let (mut places, mut bases) = (Vec::new(), Vec::new());
                        world.all_methods(package, class, 0, &mut places, &mut bases);
                        for base in bases {
                            outside(base, &mut seeds);
                        }
                    }
                    Target::Value(_, place, _) => edge(place, StepHow::Value),
                    Target::Outside(of) => outside(of, &mut seeds),
                    Target::Native(native) => seeds.push(Seed {
                        place: from,
                        what: "native".to_string(),
                        certain: how.certain(),
                        door: native,
                        line,
                        outside: false,
                        within: within.clone(),
                    }),
                    Target::Module(..) | Target::Missing => {}
                }
                continue;
            }
            let Some(method) = by_name else {
                continue;
            };
            if call.builtin
                || (method.starts_with("__") && method.ends_with("__"))
                || COMMON.contains(&method)
            {
                continue;
            }
            let Some(all) = methods.get(method) else {
                continue;
            };
            // Each with the family it is of; those with one of the
            // calling module's first.
            let families: Vec<(u32, u32)> = all
                .iter()
                .map(|(place, class)| (*place, family(&world, name, *class, method, 0)))
                .collect();
            let near: BTreeSet<u32> = families
                .iter()
                .filter(|(place, _)| read.places[*place as usize].module == module)
                .map(|(_, family)| *family)
                .collect();
            let chosen: BTreeSet<u32> = if near.is_empty() {
                families.iter().map(|(_, family)| *family).collect()
            } else {
                near
            };
            let candidates: Vec<u32> = families
                .iter()
                .filter(|(_, family)| chosen.contains(family))
                .map(|(place, _)| *place)
                .collect();
            if chosen.len() > bounds.candidates || candidates.len() > MOST_OF_A_NAME {
                dropped += 1;
                continue;
            }
            for to in candidates {
                if to != from {
                    edges.push(Edge {
                        from,
                        to,
                        line,
                        callee: callee.clone(),
                        how: StepHow::Name,
                        within: within.clone(),
                    });
                }
            }
        }
    }
    let texts: Vec<&str> = readings
        .iter()
        .map(|reading| &reading.file.facts.text[..])
        .collect();
    let handing = Handing::new(texts, locator.selves(), false);
    spread(&mut read.places, &edges, &seeds, &handing);
    if !read.natives.is_empty() {
        reaches.insert("native".to_string());
    }
    read.reaches = reaches.into_iter().collect();
    read.imports = imports.into_iter().collect();
    read.dropped = dropped;
    read
}

/// What reaches what, up the calls `edges` from what places have
/// themselves (`seeds`): by certain calls from certain seeds first,
/// then by any. Each place of `read` gets each effect and each
/// outside name it reaches, with the call towards it. Of an effect
/// configuration is told by ([`configures`]), and of a name of
/// another package, a way on which what each door and call gives back
/// is handed out of its place ([`Handing`]) is taken before one on
/// which it is used inside: a place reached certainly only by the
/// second has the effect `inside`.
fn spread(places: &mut [PlaceRead], edges: &[Edge], seeds: &[Seed], handing: &Handing<'_>) {
    let count = places.len();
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
    // Whether what each edge's call gives back is handed out, once
    // asked.
    let handed_edges: RefCell<HashMap<u32, bool>> = RefCell::default();
    let edge_handed = |index: u32| -> bool {
        if let Some(known) = handed_edges.borrow().get(&index) {
            return *known;
        }
        let handed = handing.handed(edges[index as usize].within.as_ref());
        handed_edges.borrow_mut().insert(index, handed);
        handed
    };
    let mut effects: Vec<Vec<Got>> = vec![Vec::new(); count];
    let mut refs: Vec<Vec<Got>> = vec![Vec::new(); count];
    let mut reached: Vec<u8> = vec![0; count];
    for ((outside, what), seeds) in &by_what {
        let care = *outside || configures(what);
        // Each way: whether it is certain, and whether what is given
        // back is handed out all along it.
        let tiers: &[(bool, bool)] = if care {
            &[(true, true), (true, false), (false, false)]
        } else {
            &[(true, false), (false, false)]
        };
        let mut touched: Vec<u32> = Vec::new();
        let mut found: HashMap<u32, Got> = HashMap::new();
        for (tier, &(certain, handed)) in tiers.iter().enumerate() {
            let mark = 1u8 << tier;
            let inside = care && certain && !handed;
            let mut queue: VecDeque<u32> = VecDeque::new();
            for seed in seeds {
                if certain && !seed.certain {
                    continue;
                }
                if reached[seed.place as usize] & mark != 0 {
                    continue;
                }
                if handed && !handing.handed(seed.within.as_ref()) {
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
                    inside,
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
                    if handed && !edge_handed(index) {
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
                        inside,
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
        places[place].effects = effects;
        places[place].refs = refs;
    }
}

// ---- What a name reaches, across the packages read ----

/// One effect a name of a package reaches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NameEffect {
    /// The effect.
    pub effect: String,
    /// Whether no call between the name and the door was worked out
    /// by a name alone, and the door's site is sure.
    pub certain: bool,
    /// The door at the end: `http.client.HTTPConnection`.
    pub via: String,
    /// The calls from the name to the door, a line each, to show.
    /// Empty where the lock says the effect.
    pub chain: Vec<String>,
    /// Of an effect configuration is told by ([`configures`]): every
    /// call on the way is certain, and the package uses what it read
    /// inside and does not hand it out of the name (a debug switch).
    /// Then `certain` is false: it is not configuration the name
    /// gives, and never holds.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
}

/// What names reach, worked out over every package read.
struct Linker<'a> {
    world: World<'a>,
    locator: &'a dyn Locator,
    doors: &'a CallDoors,
    bounds: PackageBounds,
    known: RefCell<HashMap<String, Arc<Vec<NameEffect>>>>,
    going: RefCell<HashSet<String>>,
}

/// `more` put into `all`: of two ways to one effect the certain one
/// is kept, then the shorter.
fn merged(all: &mut Vec<NameEffect>, more: impl IntoIterator<Item = NameEffect>) {
    for one in more {
        match all.iter_mut().find(|had| had.effect == one.effect) {
            Some(had) => {
                if (one.certain && !had.certain)
                    || (one.certain == had.certain && one.chain.len() < had.chain.len())
                {
                    *had = one;
                }
            }
            None => all.push(one),
        }
    }
}

impl<'a> Linker<'a> {
    fn new(
        world: World<'a>,
        locator: &'a dyn Locator,
        doors: &'a CallDoors,
        bounds: PackageBounds,
    ) -> Self {
        Self {
            world,
            locator,
            doors,
            bounds,
            known: RefCell::default(),
            going: RefCell::default(),
        }
    }

    /// The calls from `place` of `package` towards `what`, as lines,
    /// and where they end: the place that has it itself, and its door
    /// and line.
    fn walk(
        &self,
        package: &'a str,
        mut place: u32,
        what: &str,
        outside: bool,
    ) -> (Vec<String>, Option<(u32, String, u32)>) {
        let Some(read) = self.world.packages.get(package) else {
            return (Vec::new(), None);
        };
        let mut lines = Vec::new();
        let said = |place: u32| -> (String, &str) {
            let at = &read.places[place as usize];
            let file = read
                .modules
                .get(&at.module)
                .map_or(at.module.as_str(), |module| module.file.as_str());
            let name = if at.name.is_empty() {
                "the module".to_string()
            } else {
                at.name.clone()
            };
            (name, file)
        };
        for _ in 0..read.places.len().min(64) {
            let at = &read.places[place as usize];
            let list = if outside { &at.refs } else { &at.effects };
            let Some(got) = list.iter().find(|got| got.what == what) else {
                return (lines, None);
            };
            let (name, file) = said(place);
            match (&got.step, &got.door) {
                (Some(step), _) => {
                    let how = match step.how {
                        StepHow::Name => " (by name, not sure)",
                        StepHow::Value => " (a value, not sure)",
                        StepHow::Made => " (not sure)",
                        _ => "",
                    };
                    lines.push(format!(
                        "{file}:{}  {name} calls {}{how}",
                        step.line + 1,
                        step.callee
                    ));
                    place = step.to;
                }
                (None, Some((door, line))) => return (lines, Some((place, door.clone(), *line))),
                (None, None) => return (lines, None),
            }
        }
        (lines, None)
    }

    /// What place `place` of `package` reaches: inside its package,
    /// and through each name of another that it reaches.
    fn place(&self, package: &'a str, place: u32, depth: usize) -> Vec<NameEffect> {
        let Some(read) = self.world.packages.get(package) else {
            return Vec::new();
        };
        let Some(at) = read.places.get(place as usize) else {
            return Vec::new();
        };
        let file = |place: u32| -> (&str, String) {
            let at = &read.places[place as usize];
            let file = read
                .modules
                .get(&at.module)
                .map_or(at.module.as_str(), |module| module.file.as_str());
            let name = if at.name.is_empty() {
                "the module".to_string()
            } else {
                at.name.clone()
            };
            (file, name)
        };
        let mut all = Vec::new();
        for got in &at.effects {
            let (mut chain, end) = self.walk(package, place, &got.what, false);
            let Some((last, door, line)) = end else {
                continue;
            };
            let (path, name) = file(last);
            chain.push(if got.what == "native" {
                format!(
                    "{path}:{}  {name} calls {door}, which is compiled: what it does is not read",
                    line + 1
                )
            } else {
                format!("{path}:{}  {name} reaches {door}: {}", line + 1, got.what)
            });
            merged(
                &mut all,
                [NameEffect {
                    effect: got.what.clone(),
                    certain: got.certain && !got.inside,
                    via: door,
                    chain,
                    inside: got.inside,
                }],
            );
        }
        if depth >= self.bounds.depth {
            return all;
        }
        for got in &at.refs {
            let reached = self.name(&got.what, depth + 1);
            if reached.is_empty() {
                continue;
            }
            let (mut chain, end) = self.walk(package, place, &got.what, true);
            let Some((last, door, line)) = end else {
                continue;
            };
            let (path, name) = file(last);
            chain.push(format!("{path}:{}  {name} calls {door}", line + 1));
            merged(
                &mut all,
                reached.iter().map(|one| {
                    let mut lines = chain.clone();
                    lines.extend(one.chain.iter().cloned());
                    // Certain all the way, but what is read is
                    // used inside on one side or the other.
                    let way = got.certain && (one.certain || one.inside);
                    let inside = way && configures(&one.effect) && (got.inside || one.inside);
                    NameEffect {
                        effect: one.effect.clone(),
                        certain: way && !inside,
                        via: one.via.clone(),
                        chain: lines,
                        inside,
                    }
                }),
            );
        }
        all
    }

    /// What the name `name`, written out from its package, reaches.
    fn name(&self, name: &str, depth: usize) -> Arc<Vec<NameEffect>> {
        if let Some(known) = self.known.borrow().get(name) {
            return known.clone();
        }
        // A name that reaches itself adds nothing.
        if !self.going.borrow_mut().insert(name.to_string()) {
            return Arc::default();
        }
        let mut all: Vec<NameEffect> = Vec::new();
        match self.world.resolve(name, 0) {
            Target::Place(package, place) => all = self.place(package, place, depth),
            Target::Class(package, class) => {
                let (mut places, mut outside) = (Vec::new(), Vec::new());
                self.world
                    .all_methods(package, class, 0, &mut places, &mut outside);
                for (package, place) in places {
                    merged(&mut all, self.place(package, place, depth));
                }
                if depth < self.bounds.depth {
                    for base in outside {
                        merged(&mut all, self.name(&base, depth + 1).iter().cloned());
                    }
                }
            }
            Target::Value(package, place, class) => {
                all = self.place(package, place, depth);
                for one in &mut all {
                    one.certain = false;
                    one.inside = false;
                }
                if let Some(class) = class
                    && depth < self.bounds.depth
                {
                    merged(&mut all, self.name(&class, depth + 1).iter().cloned());
                }
            }
            Target::Native(native) => all.push(NameEffect {
                effect: "native".to_string(),
                certain: true,
                via: native.clone(),
                chain: vec![format!("{native} is compiled: what it does is not read")],
                inside: false,
            }),
            // One of the runtime's doors, had through a name of the
            // package's.
            Target::Outside(outside) => {
                if let Some(effect) = self.doors.effect(&outside) {
                    all.push(NameEffect {
                        effect: effect.to_string(),
                        certain: true,
                        chain: vec![format!("{name} is {outside}: {effect}")],
                        via: outside,
                        inside: false,
                    });
                }
            }
            // A module called is what it is called by.
            Target::Module(..) => {
                if let Some(itself) = self.locator.itself() {
                    let called = format!("{name}.{itself}");
                    if !matches!(self.world.resolve(&called, 0), Target::Module(..)) {
                        all = self.name(&called, depth).to_vec();
                    }
                }
            }
            Target::Missing => {}
        }
        all.sort_by(|a, b| a.effect.cmp(&b.effect));
        self.going.borrow_mut().remove(name);
        let all = Arc::new(all);
        // What was worked out while a name was reaching itself is
        // less than all of it: only the outermost is kept.
        if self.going.borrow().is_empty() || depth == 0 {
            self.known
                .borrow_mut()
                .insert(name.to_string(), all.clone());
        }
        all
    }

    /// Whether `name` is anything in the packages read.
    fn found(&self, name: &str) -> bool {
        match self.world.resolve(name, 0) {
            Target::Missing => false,
            // The language's own, had through the package.
            Target::Outside(outside) => self
                .locator
                .runtime(outside.split('.').next().unwrap_or(&outside)),
            _ => true,
        }
    }
}

// ---- A folder's packages ----

/// One name of a package that the folder calls.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UsedName {
    /// The name, written out from its package: `requests.get`.
    pub name: String,
    /// The effects it reaches.
    pub effects: Vec<NameEffect>,
    /// Where that comes from: the lock, a person's entry in it, or a
    /// read of the package now.
    pub origin: Origin,
    /// How many calls of it the folder has.
    pub calls: usize,
    /// Whether the name was not found in the package as it is read:
    /// its effects are not known.
    pub unresolved: bool,
    /// Whether the folder's lock has the name.
    pub recorded: bool,
}

/// One package a folder uses, or one that such a package imports.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Used {
    /// The language whose files import it.
    pub language: String,
    /// The name it is imported by.
    pub name: String,
    /// Whether the folder's own files import it. False: only a
    /// package the folder uses does.
    pub direct: bool,
    /// Its version, where one is known.
    pub version: Option<String>,
    /// What it was installed as, where that is said.
    pub distribution: Option<String>,
    /// Where it was found, if it is installed where drift runs.
    pub found: Option<String>,
    /// How it is known: `lock`, `declared`, `read`, or `unknown`.
    pub how: String,
    /// What was read of it, as a number.
    pub digest: Option<String>,
    /// Every effect a sure site in it, or in a package it imports,
    /// has.
    pub reaches: Vec<String>,
    /// The names of it the folder calls, with what each reaches.
    pub names: Vec<UsedName>,
    /// Whether it holds compiled code.
    pub native: bool,
    /// The packages it imports that were found.
    pub imports: Vec<String>,
    /// The packages it imports that were not found where it is.
    pub not_found: Vec<String>,
    /// How many of its files were read, and how many of those were
    /// read through now and not had from what is kept.
    pub files: usize,
    /// How many of its files were read through now.
    pub parsed: usize,
    /// Whether all of it was had from what is kept.
    pub cached: bool,
    /// How long reading it took, in milliseconds.
    pub millis: u64,
    /// What was left out of it at a bound.
    pub cut: Option<String>,
    /// How many calls by name alone were dropped in it.
    pub dropped: usize,
    /// Of a package the folder's lock records: the effects a person
    /// confirmed of it there (`confirmed`), by their exact names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub confirmed: Vec<String>,
    /// The constants of algorithms and wire protocols its own files
    /// write, as drift read them (`packs/constants.toml`): evidence of
    /// what it may do, which nothing counts. Said only where there is
    /// some; none of a package known by the lock alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<crate::constants::Evidence>,
}

/// A lock entry that is not what is installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Stale {
    /// The package.
    pub name: String,
    /// The version the lock has.
    pub locked: Option<String>,
    /// The version installed.
    pub installed: Option<String>,
    /// What differs, in words.
    pub why: String,
}

/// What a folder's packages come to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Packages {
    /// The packages, by name: those the folder imports, and those
    /// they import that were read.
    pub packages: Vec<Used>,
    /// The packages the folder imports that its lock does not name:
    /// read where they are installed.
    pub unrecorded: Vec<String>,
    /// The names the folder calls, of packages its lock names, that
    /// the lock does not have.
    pub unrecorded_names: Vec<String>,
    /// The packages the folder imports that are in no lock and not
    /// installed where drift runs: no effect is known of them.
    pub unknown: Vec<String>,
    /// The lock's entries that are not what is installed. They are
    /// used all the same.
    pub stale: Vec<Stale>,
    /// What was wrong.
    pub problems: Vec<String>,
    /// The folders of packages looked in.
    pub roots: Vec<String>,
    /// Whether the folder has a lock that was used.
    pub locked: bool,
    /// How many files of packages were read through now.
    pub parsed: usize,
    /// Whether a bound was met or it was stopped: some package was
    /// not read, or not all of one.
    pub truncated: bool,
    /// What the folder's manifests list that its lock does not record
    /// (`crate::manifests`): each at its line.
    pub not_recorded: Vec<crate::Dependency>,
    /// What the folder's manifests list, recorded or not: what a lock
    /// written from this keeps an entry of though the folder calls
    /// nothing of it.
    #[serde(skip)]
    pub listed: Vec<crate::Dependency>,
    /// Of each Python package by language and name, the names the
    /// manifests list that installed it, where they are other names
    /// (`zope.event` and `zope.interface` of `zope`): what a lock
    /// written from this records it as installed as.
    #[serde(skip)]
    installed_as: BTreeMap<(String, String), BTreeSet<String>>,
    /// The effect sites this makes, each with which file it is in.
    #[serde(skip)]
    sites: Vec<(usize, EffectSite)>,
    /// Where the folder's own files call a name of a package its lock
    /// does not name, where it has a lock: what a requirement that
    /// says `no_unrecorded` is about.
    #[serde(skip)]
    pub unrecorded_calls: Vec<UnrecordedCall>,
    /// Every call of a name of a package the folder's own files import,
    /// whatever it reaches: how far a package has spread, and what a
    /// claim of one that reaches no door is made of
    /// ([`Packages::claim`]).
    #[serde(skip)]
    pub called: Vec<PackageCall>,
    /// The names each package read where it is installed defines
    /// (its functions, methods and classes, as `Client.query`), by
    /// its language and name: what the words of a suggestion are
    /// looked for in ([`crate::unclaimed_packages`]).
    #[serde(skip)]
    pub exported: BTreeMap<(String, String), Vec<String>>,
    /// Where each package is imported in the folder's own code
    /// ([`crate::imports::places`]), where whoever read these says:
    /// what a lock written from this records for a folder that holds
    /// its imports (`[packages] imports`). None: the lock is written
    /// with no places.
    #[serde(skip)]
    pub places: Option<crate::imports::Places>,
}

/// One call of a name of a package, in the folder's own code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageCall {
    /// Which of the files read it is in.
    pub file: usize,
    /// Which of that file's calls it is.
    pub call: usize,
    /// The language whose files import the package.
    pub language: String,
    /// The package, by the name it is imported by.
    pub package: String,
    /// The name, written out from its package: `pg.Client`.
    pub name: String,
    /// Whether the call is sure to be of the name.
    pub sure: bool,
}

/// Where `calls`, each package's names and where each is called, are
/// called: what [`Packages::called`] keeps.
pub(crate) fn record_calls(
    all: &mut Packages,
    language: &str,
    calls: &BTreeMap<String, BTreeMap<String, Vec<CallOf>>>,
) {
    for (package, names) in calls {
        for (name, of) in names {
            all.called.extend(of.iter().map(|call| PackageCall {
                file: call.file,
                call: call.call,
                language: language.to_string(),
                package: package.clone(),
                name: name.clone(),
                sure: call.sure,
            }));
        }
    }
}

/// The names `places` and `more` (classes, modules) define, each once
/// and in order: the evidence a package's own code gives of what it
/// does.
pub(crate) fn exported<'a>(
    places: &'a [PlaceRead],
    more: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let names: BTreeSet<String> = places
        .iter()
        .map(|place| place.name.as_str())
        .chain(more)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    names.into_iter().collect()
}

/// A call of a name of a package the folder's lock does not name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnrecordedCall {
    /// Which of the files read it is in.
    pub file: usize,
    /// The package, by the name it is imported by.
    pub package: String,
    /// The name, written out from its package: `requests.get`.
    pub name: String,
    /// All of the call, as bytes of its file.
    pub bytes: std::ops::Range<usize>,
    /// Where it is.
    pub at: crate::Place,
    /// Whether the call is sure to be of the name.
    pub sure: bool,
}

/// What a folder's packages are read by.
pub struct Asked<'a> {
    /// The folder.
    pub folder: &'a Path,
    /// The folders of packages its own rules list, by language
    /// (`[dependencies]`).
    pub listed: &'a BTreeMap<String, Vec<String>>,
    /// Where drift runs.
    pub environment: &'a Environment,
    /// The folder's lock, if it has one.
    pub lock: Option<&'a Lock>,
    /// Whether every package that is installed is read now, whatever
    /// the lock says: for writing the lock again. A person's entries
    /// stand.
    pub live: bool,
    /// How far to read.
    pub bounds: PackageBounds,
    /// Where what is read is kept beyond this run.
    pub lasting: Option<Arc<dyn Lasting>>,
    /// The files of the folder that are not its own code
    /// ([`crate::Left`]): what they import is not the folder's to
    /// read, and their calls are no sites of a package.
    pub left: &'a crate::Left,
}

/// One package read where it is installed.
struct Live {
    located: Located,
    read: PackageRead,
    digest: Option<String>,
    parsed: usize,
    cached: bool,
    millis: u64,
}

/// The files of `located`, their text, and all of it as a number.
fn texts(
    locator: &dyn Locator,
    located: &Located,
    bounds: &PackageBounds,
) -> (Sources, HashMap<String, String>, Option<String>) {
    let sources = locator.sources(located, bounds);
    let mut by_path: HashMap<String, String> = HashMap::new();
    let mut manifest = String::new();
    for source in &sources.files {
        // A file that is not text is not read.
        let Ok(text) = fs::read_to_string(&source.file) else {
            continue;
        };
        let (high, low) = crate::lasting::stable(&text);
        manifest.push_str(&format!("{}\0{high:016x}{low:016x}\n", source.path));
        by_path.insert(source.path.clone(), text);
    }
    for native in &sources.natives {
        manifest.push_str(&format!("native\0{native}\n"));
    }
    let digest = (!manifest.is_empty()).then(|| {
        let (high, low) = crate::lasting::stable(&manifest);
        format!("{high:016x}{low:016x}")
    });
    (sources, by_path, digest)
}

/// Reads one package: from what is kept of it by its content, or
/// through its files.
fn read_one(
    locator: &dyn Locator,
    located: Located,
    asked: &Asked<'_>,
    languages: &mut Languages,
    readers: &mut Readers,
    go_on: &(dyn Fn() -> bool + Sync),
) -> Option<Live> {
    let started = Instant::now();
    let (sources, by_path, digest) = texts(locator, &located, &asked.bounds);
    let pack = locator.language();
    let keyed = locator.keyed(&located);
    let key = digest.as_ref().map(|digest| {
        let digest = if keyed.is_empty() {
            digest.clone()
        } else {
            let (high, low) = crate::lasting::stable(&format!("{digest}\0{keyed}"));
            format!("{high:016x}{low:016x}")
        };
        format!(
            "package-{digest}-{}-{READ}-{}",
            readers.tag(pack),
            asked.bounds.candidates
        )
    });
    if let (Some(lasting), Some(key)) = (&asked.lasting, &key)
        && let Some(Some(bytes)) = lasting.find(std::slice::from_ref(key)).into_iter().next()
        && let Ok(read) = serde_json::from_slice::<PackageRead>(&bytes)
    {
        return Some(Live {
            located,
            read,
            digest,
            parsed: 0,
            cached: true,
            millis: started.elapsed().as_millis() as u64,
        });
    }
    let wanted: Vec<(String, String)> = sources
        .files
        .iter()
        .filter(|source| by_path.contains_key(&source.path))
        .map(|source| (source.path.clone(), locator.pack(&source.path).to_string()))
        .collect();
    let mut kept = Kept::lasting(asked.lasting.clone());
    let text_of = |path: &str| by_path.get(path).cloned();
    let all = readers.read_all(languages, &wanted, &text_of, &mut kept, go_on);
    if all.stopped {
        return None;
    }
    let mut read = locator
        .read(
            &located,
            &sources,
            &all.files,
            readers.doors(pack),
            &asked.bounds,
        )
        .unwrap_or_else(|| {
            let doors = CallDoors::new(readers.doors(pack));
            build(
                locator,
                &located.name,
                &sources,
                &all.files,
                &by_path,
                &doors,
                &asked.bounds,
            )
        });
    read.constants = evidence_of(readers, &all.files);
    if let (Some(lasting), Some(key)) = (&asked.lasting, key)
        && let Ok(bytes) = serde_json::to_vec(&read)
    {
        lasting.keep(vec![(key, bytes)]);
    }
    Some(Live {
        located,
        read,
        digest,
        parsed: all.parsed,
        cached: false,
        millis: started.elapsed().as_millis() as u64,
    })
}

/// What `files`, a package's as they were read, write of the
/// constants `readers` look for, enough to count.
pub(crate) fn evidence_of(
    readers: &Readers,
    files: &[Arc<File>],
) -> Vec<crate::constants::Evidence> {
    readers.constants().evidence(
        files
            .iter()
            .filter(|file| !file.facts.constants.is_empty())
            .map(|file| (file.path.as_str(), file.facts.constants.as_slice())),
    )
}

/// Line `line` of `text` (from 0) as it is shown, and its indent.
fn line_of(text: &str, line: u32) -> (String, u32) {
    text.split('\n')
        .nth(line as usize)
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .map_or((String::new(), 0), |line| (shown(line), indent(line)))
}

/// The packages the folder at `asked.folder`, read into `files`,
/// uses: each from the folder's lock where that names it, or read
/// where it is installed, and what each name the folder calls
/// reaches. `readers` goes by the packs' catalogs alone, so that what
/// is kept of a package's file is the same for every folder.
/// `progress` is told the package being read, how many are read, and
/// how many are known to be wanted; reading stops when `go_on` says
/// no, and what was read by then stands.
pub fn read(
    asked: &Asked<'_>,
    files: &[File],
    languages: &mut Languages,
    readers: &mut Readers,
    go_on: &(dyn Fn() -> bool + Sync),
    progress: &dyn Fn(&str, usize, usize),
) -> Packages {
    read_with(asked, files, languages, readers, go_on, progress, false)
}

/// The packages the folder uses, as [`read`] reads them, and beside
/// them each package its manifests list that nothing of it calls,
/// read where it is installed unless the lock records it (or `live`):
/// for writing the lock, so that what the manifests list is recorded
/// (`crate::manifests`).
pub fn read_recording(
    asked: &Asked<'_>,
    files: &[File],
    languages: &mut Languages,
    readers: &mut Readers,
    go_on: &(dyn Fn() -> bool + Sync),
    progress: &dyn Fn(&str, usize, usize),
) -> Packages {
    read_with(asked, files, languages, readers, go_on, progress, true)
}

fn read_with(
    asked: &Asked<'_>,
    files: &[File],
    languages: &mut Languages,
    readers: &mut Readers,
    go_on: &(dyn Fn() -> bool + Sync),
    progress: &dyn Fn(&str, usize, usize),
    recording: bool,
) -> Packages {
    let listed = crate::manifests::dependencies_on_disk(asked.folder, asked.left);
    let mut all = Packages {
        locked: asked.lock.is_some(),
        not_recorded: crate::manifests::unrecorded_dependencies(&listed, asked.lock),
        ..Packages::default()
    };
    // What the manifests list that is to be read beside what is
    // called: what the lock does not record, or all of it read live;
    // never what a person declared.
    let to_read = |language: &str| -> Vec<String> {
        if !recording {
            return Vec::new();
        }
        let mut names: Vec<String> = listed
            .iter()
            .filter(|one| one.language == language)
            .filter(|one| {
                let recorded = asked.lock.and_then(|lock| {
                    lock.packages
                        .iter()
                        .find(|had| had.records(&one.language, &one.name))
                });
                match recorded {
                    None => true,
                    Some(had) => asked.live && had.how == LockedHow::Read,
                }
            })
            .map(|one| one.name.clone())
            .collect();
        names.sort();
        names.dedup();
        names
    };
    for locator in locators() {
        let wanted = to_read(locator.language());
        if locator.read_folder(
            asked, &wanted, files, languages, readers, go_on, progress, &mut all,
        ) {
            continue;
        }
        let empty: Vec<String> = Vec::new();
        let listed = asked.listed.get(locator.language()).unwrap_or(&empty);
        let scoped = locator.for_folder(asked.folder, listed, asked.environment);
        read_language(
            scoped.as_deref().unwrap_or(locator.as_ref()),
            asked,
            &wanted,
            files,
            languages,
            readers,
            go_on,
            progress,
            &mut all,
        );
    }
    all.listed = listed;
    all.packages.sort_by(|a, b| a.name.cmp(&b.name));
    for list in [
        &mut all.unrecorded,
        &mut all.unrecorded_names,
        &mut all.unknown,
    ] {
        list.sort();
        list.dedup();
    }
    all.stale.sort_by(|a, b| a.name.cmp(&b.name));
    all.sites
        .sort_by_key(|(file, site)| (*file, site.bytes.start));
    all
}

/// The package of `packages` the name `name`, written out from its
/// package, is of: the longest that it starts with, then a dot or
/// (in a language whose packages are paths) a slash.
fn package_named(packages: &BTreeSet<String>, name: &str) -> Option<String> {
    packages
        .iter()
        .filter(|package| {
            name.strip_prefix(package.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '/']))
        })
        .max_by_key(|package| package.len())
        .cloned()
}

/// Where one call of a name is.
pub(crate) struct CallOf {
    file: usize,
    call: usize,
    sure: bool,
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn read_language(
    locator: &dyn Locator,
    asked: &Asked<'_>,
    record: &[String],
    files: &[File],
    languages: &mut Languages,
    readers: &mut Readers,
    go_on: &(dyn Fn() -> bool + Sync),
    progress: &dyn Fn(&str, usize, usize),
    all: &mut Packages,
) {
    let language = locator.language();
    let ours: Vec<usize> = (0..files.len())
        .filter(|index| files[*index].family == locator.family())
        .collect();
    if ours.is_empty() && record.is_empty() {
        return;
    }
    // Its own code among them: what a copy of someone else's kept in
    // the folder imports and calls is not the folder's.
    let written: Vec<usize> = ours
        .iter()
        .copied()
        .filter(|index| !asked.left.out(&files[*index].path))
        .collect();
    // What the folder imports, and the names of it that it calls.
    let mut imported: BTreeSet<String> = BTreeSet::new();
    for &index in &written {
        for module in locator.imports(&files[index]) {
            if let Some(package) = locator.package_of(&module)
                && !locator.runtime(&package)
            {
                imported.insert(package);
            }
        }
    }
    let mut maybe: BTreeSet<String> = BTreeSet::new();
    imported.retain(|package| {
        let (top, deep) = locator.own(
            package,
            &mut ours.iter().map(|index| files[*index].path.as_str()),
        );
        if deep {
            maybe.insert(package.clone());
        }
        !top
    });
    let empty: Vec<String> = Vec::new();
    let listed = asked.listed.get(language).unwrap_or(&empty);
    let roots = locator.roots(asked.folder, listed, asked.environment);
    all.roots
        .extend(roots.iter().map(|root| root.to_string_lossy().into_owned()));
    let mut calls: BTreeMap<String, BTreeMap<String, Vec<CallOf>>> = BTreeMap::new();
    // Each name as it is said, and as the package's read has it.
    let mut as_read: HashMap<String, String> = HashMap::new();
    for &index in &written {
        for at in 0..files[index].facts.calls.len() {
            let Some((names, sure)) = locator.called(&files[index], at, &roots) else {
                continue;
            };
            for Called { said, read } in names {
                // The package it is of: the longest the folder
                // imports that it starts with.
                let Some(package) = package_named(&imported, &said) else {
                    continue;
                };
                if said != package {
                    as_read.entry(said.clone()).or_insert(read);
                    calls
                        .entry(package)
                        .or_default()
                        .entry(said)
                        .or_default()
                        .push(CallOf {
                            file: index,
                            call: at,
                            sure,
                        });
                }
            }
        }
    }
    record_calls(all, language, &calls);
    let read_as = |said: &str| -> String {
        as_read
            .get(said)
            .cloned()
            .unwrap_or_else(|| said.to_string())
    };
    // Which are the lock's, and which are read.
    let mut from_lock: BTreeMap<String, &Locked> = BTreeMap::new();
    let mut wanted: VecDeque<String> = VecDeque::new();
    let mut located: BTreeMap<String, Option<Located>> = BTreeMap::new();
    for package in &imported {
        let found = locator.locate(&roots, package);
        let locked = asked.lock.and_then(|lock| lock.package(language, package));
        let declared = locked.is_some_and(|locked| locked.how == LockedHow::Declared);
        match (locked, &found) {
            (Some(locked), found) if declared || !asked.live || found.is_none() => {
                from_lock.insert(package.clone(), locked);
                // A name the lock does not have is read, if it can be.
                let missing = calls.get(package).is_some_and(|names| {
                    names
                        .keys()
                        .any(|name| !locked.names.iter().any(|had| had.name == *name))
                });
                if missing && locked.effects.is_empty() && found.is_some() {
                    wanted.push_back(package.clone());
                }
            }
            (_, Some(_)) => {
                if asked.lock.is_some() && locked.is_none() {
                    all.unrecorded.push(package.clone());
                }
                wanted.push_back(package.clone());
            }
            (_, None) => {
                if !maybe.contains(package) {
                    all.unknown.push(package.clone());
                }
            }
        }
        located.insert(package.clone(), found);
    }
    // What the manifests list that nothing imports, to be recorded:
    // read where it is installed, by the names it is imported by.
    let mut listed_only: BTreeSet<String> = BTreeSet::new();
    for listed in record {
        for package in locator.listed_as(&roots, listed) {
            if language == "python"
                && crate::lock::python_normal(listed) != crate::lock::python_normal(&package)
            {
                all.installed_as
                    .entry((language.to_string(), package.clone()))
                    .or_default()
                    .insert(listed.clone());
            }
            if imported.contains(&package)
                || listed_only.contains(&package)
                || locator.runtime(&package)
                || locator
                    .own(
                        &package,
                        &mut ours.iter().map(|index| files[*index].path.as_str()),
                    )
                    .0
            {
                continue;
            }
            let locked = asked.lock.and_then(|lock| lock.package(language, &package));
            if locked.is_some_and(|locked| locked.how == LockedHow::Declared || !asked.live) {
                continue;
            }
            let Some(found) = locator.locate(&roots, &package) else {
                continue;
            };
            located.insert(package.clone(), Some(found));
            wanted.push_back(package.clone());
            listed_only.insert(package);
        }
    }
    // Where a package the lock does not name is called, where there
    // is a lock.
    if asked.lock.is_some() {
        for package in &imported {
            if from_lock.contains_key(package)
                || !(all.unrecorded.contains(package) || all.unknown.contains(package))
            {
                continue;
            }
            for (name, of) in calls.get(package).into_iter().flatten() {
                for call in of {
                    let written = &files[call.file].facts.calls[call.call];
                    all.unrecorded_calls.push(UnrecordedCall {
                        file: call.file,
                        package: package.clone(),
                        name: name.clone(),
                        bytes: written.bytes.clone(),
                        at: written.at,
                        sure: call.sure,
                    });
                }
            }
        }
    }
    // Read them, and what they import.
    let mut live: BTreeMap<String, Live> = BTreeMap::new();
    let mut absent: BTreeSet<String> = BTreeSet::new();
    let mut total = wanted.len();
    while let Some(package) = wanted.pop_front() {
        if live.contains_key(&package) || absent.contains(&package) {
            continue;
        }
        if !go_on() {
            all.truncated = true;
            break;
        }
        if live.len() >= asked.bounds.packages {
            all.truncated = true;
            all.problems.push(format!(
                "{package} and what is after it were not read: at most {} packages are read for \
                 one folder",
                asked.bounds.packages
            ));
            break;
        }
        let found = match located.remove(&package) {
            Some(found) => found,
            None => locator.locate(&roots, &package),
        };
        let Some(found) = found else {
            absent.insert(package);
            continue;
        };
        progress(&package, live.len(), total);
        let Some(read) = read_one(locator, found, asked, languages, readers, go_on) else {
            all.truncated = true;
            break;
        };
        all.parsed += read.parsed;
        if read.read.cut.is_some() {
            all.truncated = true;
        }
        for import in &read.read.imports {
            if !live.contains_key(import) && !absent.contains(import) && !wanted.contains(import) {
                wanted.push_back(import.clone());
                total += 1;
            }
        }
        live.insert(package, read);
    }
    all.problems.extend(readers.take_problems());
    for (package, found) in &live {
        if imported.contains(package) {
            all.exported.insert(
                (language.to_string(), package.clone()),
                exported(
                    &found.read.places,
                    found.read.classes.iter().map(|class| class.name.as_str()),
                ),
            );
        }
    }
    let world = World {
        packages: live
            .iter()
            .map(|(name, live)| (name.as_str(), &live.read))
            .collect(),
        itself: locator.itself(),
        steps: std::cell::Cell::default(),
    };
    let doors = CallDoors::new(readers.doors(language));
    let linker = Linker::new(world, locator, &doors, asked.bounds);
    // Every effect a package reaches: its own, and those of what it
    // imports.
    let reaches = |package: &str| -> Vec<String> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut effects: BTreeSet<String> = BTreeSet::new();
        let mut queue = vec![package];
        while let Some(at) = queue.pop() {
            if !seen.insert(at) {
                continue;
            }
            if let Some(found) = live.get(at) {
                effects.extend(found.read.reaches.iter().cloned());
                queue.extend(found.read.imports.iter().map(String::as_str));
            }
        }
        effects.into_iter().collect()
    };
    // What a name the folder calls reaches where its package is
    // installed, and whether it was not found there. A package that
    // was not all read may do more than was found of a name in what
    // was left out: the name has what all of the package reaches, not
    // certainly, beside what was found.
    let read_live = |package: &str, said: &str| -> (Vec<NameEffect>, bool) {
        let name = read_as(said);
        let found = linker.found(&name);
        let mut effects = linker.name(&name, 0).to_vec();
        if live
            .get(package)
            .is_some_and(|live| live.read.cut.is_some())
        {
            for effect in reaches(package) {
                if effects.iter().any(|had| had.effect == effect) {
                    continue;
                }
                effects.push(NameEffect {
                    effect,
                    certain: false,
                    via: package.to_string(),
                    chain: vec![format!(
                        "{package} was not all read (it was cut): what all of it reaches, \
                         {said} may"
                    )],
                    inside: false,
                });
            }
            effects.sort_by(|a, b| a.effect.cmp(&b.effect));
        }
        (effects, !found)
    };
    let no_calls: BTreeMap<String, Vec<CallOf>> = BTreeMap::new();
    let mut sites: Vec<(usize, EffectSite)> = Vec::new();
    let mut site =
        |name: &str, effect: &NameEffect, origin: Origin, confirmed: bool, of: &CallOf| {
            let file = &files[of.file];
            let call = &file.facts.calls[of.call];
            // A pack's table speaks first for a call it names.
            if file
                .facts
                .effects
                .iter()
                .any(|site| site.call && site.bytes.start == call.bytes.start)
            {
                return;
            }
            let (module, last) = name.rsplit_once('.').unwrap_or(("", name));
            let (text, indent) = line_of(&file.facts.text, call.at.line);
            sites.push((
                of.file,
                EffectSite {
                    effect: effect.effect.clone(),
                    module: module.to_string(),
                    name: last.to_string(),
                    bytes: call.bytes.clone(),
                    at: call.at,
                    text,
                    indent,
                    sure: of.sure,
                    how: EffectHow::Import,
                    call: true,
                    native: effect.effect == "native",
                    origin,
                    certain: effect.certain,
                    inside: effect.inside,
                    confirmed,
                },
            ));
        };
    for package in &imported {
        let names = calls.get(package).unwrap_or(&no_calls);
        let installed = live.get(package);
        if let Some(locked) = from_lock.get(package) {
            let declared = locked.how == LockedHow::Declared;
            let origin = if declared {
                Origin::Declared
            } else {
                Origin::Lock
            };
            // Whether it is what is installed.
            let found = installed
                .map(|live| (live.located.clone(), live.digest.clone()))
                .or_else(|| {
                    let found = locator.locate(&roots, package)?;
                    let digest = if declared {
                        None
                    } else {
                        texts(locator, &found, &asked.bounds).2
                    };
                    Some((found, digest))
                });
            if let Some((found, digest)) = &found
                && !declared
            {
                let why = if locked.version.is_some()
                    && found.version.is_some()
                    && locked.version != found.version
                {
                    Some(format!(
                        "the lock has {} {} and {} is installed",
                        package,
                        locked.version.as_deref().unwrap_or_default(),
                        found.version.as_deref().unwrap_or_default()
                    ))
                } else if locked.digest.is_some() && digest.is_some() && locked.digest != *digest {
                    Some(format!(
                        "the lock has other files of {package} than are installed, of the same \
                         version"
                    ))
                } else {
                    None
                };
                if let Some(why) = why {
                    all.stale.push(Stale {
                        name: package.clone(),
                        locked: locked.version.clone(),
                        installed: found.version.clone(),
                        why,
                    });
                }
            }
            let mut used: Vec<UsedName> = Vec::new();
            for (name, of) in names {
                let entry = locked.names.iter().find(|had| had.name == *name);
                let one = match entry {
                    Some(entry) => UsedName {
                        name: name.clone(),
                        effects: entry
                            .effects
                            .iter()
                            .map(|effect| NameEffect {
                                effect: effect.effect.clone(),
                                certain: effect.certain,
                                via: effect.via.clone(),
                                chain: Vec::new(),
                                inside: effect.inside,
                            })
                            .collect(),
                        origin,
                        calls: of.len(),
                        unresolved: entry.unresolved,
                        recorded: true,
                    },
                    None if !locked.effects.is_empty() => UsedName {
                        name: name.clone(),
                        effects: locked
                            .effects
                            .iter()
                            .map(|effect| NameEffect {
                                effect: effect.clone(),
                                certain: true,
                                via: String::new(),
                                chain: Vec::new(),
                                inside: false,
                            })
                            .collect(),
                        origin,
                        calls: of.len(),
                        unresolved: false,
                        recorded: true,
                    },
                    None => {
                        all.unrecorded_names.push(name.clone());
                        match installed {
                            Some(_) => {
                                let (effects, unresolved) = read_live(package, name);
                                UsedName {
                                    name: name.clone(),
                                    effects,
                                    origin: Origin::Read,
                                    calls: of.len(),
                                    unresolved,
                                    recorded: false,
                                }
                            }
                            None => UsedName {
                                name: name.clone(),
                                effects: Vec::new(),
                                origin,
                                calls: of.len(),
                                unresolved: true,
                                recorded: false,
                            },
                        }
                    }
                };
                for effect in &one.effects {
                    // What a person confirmed of the package covers each
                    // of its names: one recorded holds by it.
                    let confirmed = locked.confirms(&effect.effect);
                    for call in of {
                        site(name, effect, one.origin, confirmed, call);
                    }
                }
                used.push(one);
            }
            all.packages.push(Used {
                language: language.to_string(),
                name: package.clone(),
                direct: true,
                version: locked.version.clone(),
                distribution: found
                    .as_ref()
                    .and_then(|(found, _)| found.distribution.clone()),
                found: found
                    .as_ref()
                    .map(|(found, _)| found.root.to_string_lossy().into_owned()),
                how: if declared { "declared" } else { "lock" }.to_string(),
                digest: locked.digest.clone(),
                reaches: if locked.reaches.is_empty() {
                    locked.effects.clone()
                } else {
                    locked.reaches.clone()
                },
                names: used,
                native: locked.reaches.iter().any(|effect| effect == "native"),
                imports: Vec::new(),
                not_found: Vec::new(),
                files: 0,
                parsed: 0,
                cached: false,
                millis: 0,
                cut: None,
                dropped: 0,
                confirmed: locked.confirmed.clone(),
                // Of what was read now, where a name the lock does not
                // have had it read.
                constants: installed
                    .map(|live| live.read.constants.clone())
                    .unwrap_or_default(),
            });
            continue;
        }
        let Some(found) = installed else {
            if all.unknown.contains(package) {
                all.packages.push(Used {
                    language: language.to_string(),
                    name: package.clone(),
                    direct: true,
                    version: None,
                    distribution: None,
                    found: None,
                    how: "unknown".to_string(),
                    digest: None,
                    reaches: Vec::new(),
                    names: names
                        .iter()
                        .map(|(name, of)| UsedName {
                            name: name.clone(),
                            effects: Vec::new(),
                            origin: Origin::Read,
                            calls: of.len(),
                            unresolved: true,
                            recorded: false,
                        })
                        .collect(),
                    native: false,
                    imports: Vec::new(),
                    not_found: Vec::new(),
                    files: 0,
                    parsed: 0,
                    cached: false,
                    millis: 0,
                    cut: None,
                    dropped: 0,
                    confirmed: Vec::new(),
                    constants: Vec::new(),
                });
            }
            continue;
        };
        let mut used: Vec<UsedName> = Vec::new();
        for (name, of) in names {
            let (reached, unresolved) = read_live(package, name);
            for effect in &reached {
                for call in of {
                    site(name, effect, Origin::Read, false, call);
                }
            }
            used.push(UsedName {
                name: name.clone(),
                effects: reached,
                origin: Origin::Read,
                calls: of.len(),
                unresolved,
                recorded: false,
            });
        }
        all.packages.push(used_live(
            language,
            package,
            found,
            true,
            used,
            &live,
            &absent,
            reaches(package),
        ));
    }
    all.sites.extend(sites);
    // What was read only because a package imports it, or only
    // because a manifest lists it (which the folder uses directly).
    for (package, found) in &live {
        if imported.contains(package) {
            continue;
        }
        all.packages.push(used_live(
            language,
            package,
            found,
            listed_only.contains(package),
            Vec::new(),
            &live,
            &absent,
            reaches(package),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn used_live(
    language: &str,
    package: &str,
    found: &Live,
    direct: bool,
    names: Vec<UsedName>,
    live: &BTreeMap<String, Live>,
    absent: &BTreeSet<String>,
    reaches: Vec<String>,
) -> Used {
    Used {
        language: language.to_string(),
        name: package.to_string(),
        direct,
        version: found.located.version.clone(),
        distribution: found.located.distribution.clone(),
        found: Some(found.located.root.to_string_lossy().into_owned()),
        how: "read".to_string(),
        digest: found.digest.clone(),
        reaches,
        names,
        native: !found.read.natives.is_empty(),
        imports: found
            .read
            .imports
            .iter()
            .filter(|import| live.contains_key(*import))
            .cloned()
            .collect(),
        not_found: found
            .read
            .imports
            .iter()
            .filter(|import| absent.contains(*import))
            .cloned()
            .collect(),
        files: found.read.files,
        parsed: found.parsed,
        cached: found.cached,
        millis: found.millis,
        cut: found.read.cut.clone(),
        dropped: found.read.dropped,
        confirmed: Vec::new(),
        constants: found.read.constants.clone(),
    }
}

impl Packages {
    /// Makes each call of a package's name that reaches an effect an
    /// effect site of its file, among those the file has by its
    /// pack's table: `files` are the files this was read from.
    pub fn apply(&self, files: &mut [File]) {
        let mut touched: BTreeSet<usize> = BTreeSet::new();
        for (file, site) in &self.sites {
            if let Some(read) = files.get_mut(*file) {
                read.facts.effects.push(site.clone());
                touched.insert(*file);
            }
        }
        for file in touched {
            files[file]
                .facts
                .effects
                .sort_by_key(|site| (site.bytes.start, std::cmp::Reverse(site.bytes.end)));
        }
    }

    /// Makes each call of a name of a package that one of
    /// `capabilities` claims (`packages`), where the call is a site of
    /// nothing, a site of that capability's own effect: the first of
    /// its effects that its claims cover (`crypto.cipher` of
    /// `encryption`). It is declared, as what a person says of a
    /// package is, so it holds where the call is sure to be of the
    /// name. This is how a package that reaches no door (a cipher
    /// written in the language itself) is held at all: no effect says
    /// what it does, and the folder does. A call that already reaches
    /// an effect is claimed by its effects ([`Capabilities::carried`]),
    /// and is left as it is. `files` are the files this was read
    /// from; it is to be done before [`Packages::apply`].
    pub fn claim(&mut self, files: &[File], capabilities: &crate::Capabilities) {
        let mut made: Vec<(usize, EffectSite)> = Vec::new();
        for called in &self.called {
            let Some(file) = files.get(called.file) else {
                continue;
            };
            let Some(call) = file.facts.calls.get(called.call) else {
                continue;
            };
            let at_call = |site: &EffectSite| site.call && site.bytes.start == call.bytes.start;
            if file.facts.effects.iter().any(at_call)
                || self
                    .sites
                    .iter()
                    .any(|(index, site)| *index == called.file && at_call(site))
            {
                continue;
            }
            for capability in capabilities.all() {
                let named = capability.packages.iter().any(|named| {
                    *named == called.package
                        || called
                            .package
                            .strip_prefix(named.as_str())
                            .is_some_and(|rest| rest.starts_with(['.', '/']))
                });
                if !named {
                    continue;
                }
                let claimed = capability.claimed();
                let Some(effect) = capability.effects.iter().find(|effect| {
                    capability.carries(effect)
                        && claimed.iter().any(|claim| {
                            *effect == claim
                                || effect
                                    .strip_prefix(claim.as_str())
                                    .is_some_and(|rest| rest.starts_with('.'))
                        })
                }) else {
                    continue;
                };
                let (module, last) = called
                    .name
                    .rsplit_once('.')
                    .unwrap_or(("", called.name.as_str()));
                let (text, indent) = line_of(&file.facts.text, call.at.line);
                made.push((
                    called.file,
                    EffectSite {
                        effect: effect.clone(),
                        module: module.to_string(),
                        name: last.to_string(),
                        bytes: call.bytes.clone(),
                        at: call.at,
                        text,
                        indent,
                        sure: called.sure,
                        how: EffectHow::Import,
                        call: true,
                        native: false,
                        origin: Origin::Declared,
                        certain: true,
                        inside: false,
                        confirmed: false,
                    },
                ));
            }
        }
        self.sites.extend(made);
        self.sites
            .sort_by_key(|(file, site)| (*file, site.bytes.start));
    }

    /// The effect sites this makes in the file at `file` of those it
    /// was read from, in the order they were made.
    pub fn sites_in(&self, file: usize) -> impl Iterator<Item = &EffectSite> {
        self.sites
            .iter()
            .filter(move |(at, _)| *at == file)
            .map(|(_, site)| site)
    }

    /// How many effect sites this makes.
    #[must_use]
    pub fn sites(&self) -> usize {
        self.sites.len()
    }

    /// The package `name`.
    #[must_use]
    pub fn package(&self, name: &str) -> Option<&Used> {
        self.packages
            .iter()
            .find(|package| package.name == name)
            .or_else(|| {
                // A name a package is called by that is not the
                // package's own (Ruby's `Faraday` of `faraday`).
                self.packages.iter().find(|package| {
                    package.names.iter().any(|used| {
                        used.name
                            .split(['.', ':', '#'])
                            .next()
                            .is_some_and(|first| first == name)
                    })
                })
            })
    }

    /// The package the module `module` (a site's, written out from
    /// its package) is of: the longest whose name it is or starts
    /// with, then a dot or a slash (Go's `github.com/a/b/sub`).
    #[must_use]
    pub fn owner(&self, module: &str) -> Option<&Used> {
        self.packages
            .iter()
            .filter(|package| {
                module
                    .strip_prefix(package.name.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '/']))
            })
            .max_by_key(|package| package.name.len())
    }

    /// The package a site of `module` called `name` (written out from
    /// its package) is of: the one whose entry has that name, for a
    /// gem may reopen another's constant (actionmailbox's `Mail` of
    /// mail's); else the one the module is of ([`Self::owner`]); else
    /// by the module's first name ([`Self::package`]).
    #[must_use]
    pub fn of_site(&self, module: &str, name: &str) -> Option<&Used> {
        let door = if module.is_empty() {
            name.to_string()
        } else {
            format!("{module}.{name}")
        };
        self.name(&door)
            .map(|(used, _)| used)
            .or_else(|| self.owner(module))
            .or_else(|| self.package(crate::summary::package(module)))
    }

    /// What the name `name`, written out from its package, reaches,
    /// if the folder calls it.
    #[must_use]
    pub fn name(&self, name: &str) -> Option<(&Used, &UsedName)> {
        // The longest package whose name it starts with.
        if let Some(package) = self
            .packages
            .iter()
            .filter(|package| {
                name.strip_prefix(package.name.as_str())
                    .is_some_and(|rest| rest.starts_with(['.', '/']))
            })
            .max_by_key(|package| package.name.len())
            && let Some(used) = package.names.iter().find(|used| used.name == name)
        {
            return Some((package, used));
        }
        // A name not written from its package's name (Ruby's
        // `Faraday.get` of `faraday`).
        self.packages.iter().find_map(|package| {
            Some((
                package,
                package.names.iter().find(|used| used.name == name)?,
            ))
        })
    }

    /// The lock this comes to: an entry for each package the folder
    /// imports whose effects are known, with the names the folder
    /// calls. A person's entries in `before` stand as they are, and
    /// so does an entry of a package that could not be read now; and
    /// what a person confirmed of a package there stands for each
    /// effect it still reaches. Nothing else is confirmed: a lock
    /// written from a read alone blocks nothing of what drift read.
    #[must_use]
    pub fn lock(&self, before: Option<&Lock>) -> Lock {
        let mut lock = self.lock_plain(before);
        // Where each package is imported, for a folder that holds its
        // imports: one imported in more files than are written down,
        // or in none that was read, is written with no places, and is
        // held to none. A person's entry is kept as it is said.
        let Some(places) = &self.places else {
            return lock;
        };
        for package in &mut lock.packages {
            if package.how == LockedHow::Declared {
                continue;
            }
            package.imported_in = places
                .get(&(package.language.clone(), package.name.clone()))
                .filter(|files| !files.is_empty() && files.len() <= crate::lock::MOST_PLACES)
                .map(|files| files.iter().cloned().collect());
        }
        lock
    }

    fn lock_plain(&self, before: Option<&Lock>) -> Lock {
        let mut packages: Vec<Locked> = before
            .map(|lock| {
                lock.packages
                    .iter()
                    .filter(|package| package.how == LockedHow::Declared)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for used in &self.packages {
            if !used.direct || used.how == "unknown" || used.how == "declared" {
                continue;
            }
            let names: Vec<LockedName> = used
                .names
                .iter()
                // What is neither recorded nor readable is not known.
                .filter(|name| name.recorded || name.origin == Origin::Read)
                .map(|name| LockedName {
                    name: name.name.clone(),
                    effects: name
                        .effects
                        .iter()
                        .map(|effect| LockedEffect {
                            effect: effect.effect.clone(),
                            certain: effect.certain,
                            via: effect.via.clone(),
                            inside: effect.inside,
                        })
                        .collect(),
                    unresolved: name.unresolved,
                })
                .collect();
            // What a Python package was installed as, where that is
            // another name: what its folder's manifests list it by,
            // each once, as a manifest spells it where one does.
            let mut said: BTreeMap<String, String> = BTreeMap::new();
            let listed = self
                .installed_as
                .get(&(used.language.clone(), used.name.clone()))
                .into_iter()
                .flatten()
                .cloned();
            // What the lock said it was installed as stands where it is
            // used from the lock, or still listed where it is read again.
            let had: Vec<String> = before
                .and_then(|lock| lock.package(&used.language, &used.name))
                .map(|had| had.distributions.clone())
                .unwrap_or_default()
                .into_iter()
                .filter(|distribution| {
                    used.how == "lock"
                        || self.listed.iter().any(|listed| {
                            listed.language == used.language
                                && crate::lock::python_normal(&listed.name)
                                    == crate::lock::python_normal(distribution)
                        })
                })
                .collect();
            let installed = used.distribution.clone().filter(|distribution| {
                used.language == "python"
                    && crate::lock::python_normal(distribution)
                        != crate::lock::python_normal(&used.name)
            });
            for distribution in listed.chain(had).chain(installed) {
                said.entry(crate::lock::python_normal(&distribution))
                    .or_insert(distribution);
            }
            let mut distributions: Vec<String> = said.into_values().collect();
            distributions.sort();
            let mut locked = Locked {
                language: used.language.clone(),
                name: used.name.clone(),
                version: used.version.clone(),
                distributions,
                digest: used.digest.clone(),
                how: LockedHow::Read,
                reaches: used.reaches.clone(),
                effects: Vec::new(),
                names,
                confirmed: Vec::new(),
                imported_in: None,
            };
            // What a person confirmed of it stands, whatever its
            // version, for each effect it still reaches. An effect it
            // reaches now that nobody confirmed is not.
            if let Some(had) = before.and_then(|lock| lock.package(&used.language, &used.name)) {
                let recorded = locked.recorded_effects();
                locked.confirmed = had
                    .confirmed
                    .iter()
                    .filter(|effect| recorded.contains(*effect))
                    .cloned()
                    .collect();
            }
            packages.push(locked);
        }
        // An entry read before of what the folder's manifests list
        // stands though nothing calls it now: the manifests' record.
        for had in before.into_iter().flat_map(|lock| &lock.packages) {
            if had.how == LockedHow::Read
                && !packages
                    .iter()
                    .any(|locked| locked.language == had.language && locked.name == had.name)
                && self
                    .listed
                    .iter()
                    .any(|listed| had.records(&listed.language, &listed.name))
            {
                packages.push(had.clone());
            }
        }
        packages.sort_by(|a, b| (&a.language, &a.name).cmp(&(&b.language, &b.name)));
        Lock { packages }
    }
}
