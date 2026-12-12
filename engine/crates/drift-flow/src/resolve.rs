//! Which function of the folder a call is to, by what its language
//! says of where names are: Go's packages, Rust's modules, Ruby's
//! constants. The one place this is worked out; a look, a summary and
//! a census all ask it through [`crate::graph::Map::targets`].
//!
//! Everything is from what each file's scan kept ([`crate::Layout`],
//! its functions, its imports) and the folder's `go.mod` and
//! `Cargo.toml` files, each read once into an index when the files
//! are laid out. No call looks at a file's tree, or walks a folder.
//!
//! **Go.** A package is a folder. A file's import names one by a
//! path, which the `module` line of a `go.mod` above the folder says
//! the start of (several `go.mod` files, several modules; a path under
//! none of them is under `vendor`, or outside the folder). A file
//! under no `go.mod` names a folder only where exactly one, beside or
//! above it, ends as the path does. `store.Load(..)` is then the
//! function `Load` of that folder's files that is no method, in no
//! file of its tests; a bare `load(..)` is one of the files of the
//! calling file's own package, or of a package taken in bare
//! (`import . "..."`). A method of a value is not told here.
//!
//! **Rust.** A module is a file by its path from a crate's `src`
//! (`src/a/b.rs`, `src/a/b/mod.rs`), or a `mod name { }` in one. A
//! crate is a folder with a `Cargo.toml` that names a package, or
//! with a `src/lib.rs` or a `src/main.rs`; a file of `src/bin`,
//! `tests`, `examples` or `benches` is the top of its own. What is
//! called is written out from its crate by what the file says
//! ([`crate::Said`]): `crate::`, `self::`, `super::`, an item of the
//! module, a name `use` brings in (followed through, and through what
//! a module hands on with `pub use`), a glob, another crate of the
//! folder by its package's name. It is then a function of that
//! module, or one written in an `impl` of a type of it
//! (`Store::open`). A method of a value, `Self::`, and what a macro
//! writes are not told here.
//!
//! **Ruby.** A call sent to a constant (`Billing::Invoice.create`)
//! is to a method the class or module has of its own (`def
//! self.create`, one in `class << self`, or any of a module that says
//! `extend self` or `module_function`), wherever in the folder that
//! constant is opened. The constant is looked for as Ruby does, from
//! the classes and modules the call is written in outward. A call
//! sent to a value, or to nothing, is not told here.
//!
//! What is told is one of three things: the functions the call may
//! be to (one, where the folder says so once); nothing, where what is
//! called is outside the folder (`fmt.Println`, `std::fs::read`); or
//! that it cannot be told, and the call is then looked for by its
//! name as before.

use std::collections::{HashMap, HashSet};

use crate::graph::{File, MANIFEST, Node};
use crate::layout::{Layout, SpaceKind};
use crate::rust_names::{self, Bound};
use crate::{Call, Function};

/// Whether each language's calls are worked out here. Each is a
/// switch in the code and not a setting: one that is off leaves its
/// language's calls to be found by name alone, as they were.
const GO: bool = true;
const RUBY: bool = true;
const RUST: bool = true;

/// The most a path in Rust is followed from one `use` to another,
/// and from a module to what it hands on.
const MOST_FOLLOWED: usize = 6;

/// The folder a path is in: empty for the top.
fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}

/// `inside` of `folder`.
fn join(folder: &str, inside: &str) -> String {
    match (folder.is_empty(), inside.is_empty()) {
        (true, _) => inside.to_string(),
        (_, true) => folder.to_string(),
        _ => format!("{folder}/{inside}"),
    }
}

/// Whether `folder` is `root`, or in it.
fn under(folder: &str, root: &str) -> bool {
    root.is_empty()
        || folder == root
        || folder
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether `written` is one name.
fn name(written: &str) -> bool {
    !written.is_empty()
        && written
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_')
        && !written.starts_with(|first: char| first.is_ascii_digit())
}

/// The functions of `file` that can be called by a name from outside
/// the function they are written in: each with a name, and in no
/// other function.
fn open<'a, 'b>(
    file: &'a File,
    outer: &'b [Option<usize>],
) -> impl Iterator<Item = (usize, &'a Function)> + use<'a, 'b> {
    file.facts
        .functions
        .iter()
        .enumerate()
        .filter(|(index, function)| !function.name.is_empty() && outer[*index].is_none())
}

/// What a call was worked out to be to.
#[derive(Default)]
pub(crate) struct Told {
    /// The functions it may be to: none, if what is called is outside
    /// the folder.
    pub(crate) nodes: Vec<Node>,
    /// Whether they are told by being beside the call, in files of
    /// its own package (Go), and not by anything the calling file
    /// imports: a hop to one is said to be by its name, among those
    /// of the package.
    pub(crate) beside: bool,
}

impl Told {
    fn imported(nodes: Vec<Node>) -> Self {
        Self {
            nodes,
            beside: false,
        }
    }
}

/// Where a package a Go file imports is.
#[derive(Clone, Copy)]
enum Package<'a> {
    /// A folder of the folder's.
    Here(&'a str),
    /// Outside the folder.
    Outside,
    /// Not told.
    Unknown,
}

/// What a Go file calls the packages it imports.
#[derive(Default)]
struct Imported<'a> {
    names: HashMap<&'a str, Package<'a>>,
    /// The folders of those taken in bare.
    bare: Vec<&'a str>,
}

#[derive(Default)]
struct Go<'a> {
    /// The folders that hold Go files.
    folders: HashMap<&'a str, Vec<usize>>,
    /// Those folders by the last name of each.
    by_last: HashMap<&'a str, Vec<&'a str>>,
    /// The folder of each `go.mod`, and the module it names.
    modules: Vec<(&'a str, String)>,
    /// The functions that are no methods, by their folder and name.
    functions: HashMap<(&'a str, &'a str), Vec<Node>>,
    /// For each Go file, what it imports.
    imported: HashMap<usize, Imported<'a>>,
}

/// The module a `go.mod` names.
fn module_named(text: &str) -> Option<String> {
    let mut lines = text.lines().map(|line| {
        let line = line.split("//").next().unwrap_or(line);
        line.trim()
    });
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("module") else {
            continue;
        };
        if !rest.is_empty() && !rest.starts_with([' ', '\t', '(']) {
            continue;
        }
        let mut named = rest.trim();
        if named.starts_with('(') {
            named = named[1..].trim();
            if named.is_empty() {
                named = lines.find(|line| !line.is_empty())?;
            }
        }
        let named = named.trim_end_matches(')').trim().trim_matches(['"', '`']);
        return (!named.is_empty()).then(|| named.to_string());
    }
    None
}

/// Whether the Go function written as `written` (from `func` on) is
/// handed something as `name`, or is a method of something it calls
/// `name`: a value, which hides a package of that name inside it.
/// Only the names are looked at, not the types after them
/// (`store *os.File` is `store`; `(os.File, error)` is nothing).
pub(crate) fn handed_in_go(written: &str, name: &str) -> bool {
    let Some(body) = written.find('{') else {
        return false;
    };
    let head = &written[..body];
    let mut deep = 0usize;
    let mut start = 0;
    let mut groups: Vec<&str> = Vec::new();
    for (at, character) in head.char_indices() {
        match character {
            '(' => {
                if deep == 0 {
                    start = at + 1;
                }
                deep += 1;
            }
            ')' => {
                deep = deep.saturating_sub(1);
                if deep == 0 {
                    groups.push(&head[start..at]);
                }
            }
            _ => {}
        }
    }
    groups.iter().any(|group| {
        let mut deep = 0usize;
        group
            .split(|character: char| {
                match character {
                    '(' | '[' | '{' => deep += 1,
                    ')' | ']' | '}' => deep = deep.saturating_sub(1),
                    _ => {}
                }
                character == ',' && deep == 0
            })
            .any(|piece| piece.split_whitespace().next() == Some(name))
    })
}

/// How many names `folder` and `path` end in alike.
fn ends_alike(folder: &str, path: &str) -> usize {
    folder
        .rsplit('/')
        .zip(path.rsplit('/'))
        .take_while(|(one, other)| one == other)
        .count()
}

impl<'a> Go<'a> {
    fn new(files: &'a [File], outer: &[Vec<Option<usize>>]) -> Self {
        let mut go = Self::default();
        if !GO {
            return go;
        }
        for (index, file) in files.iter().enumerate() {
            if file.family == MANIFEST {
                if file.path == "go.mod" || file.path.ends_with("/go.mod") {
                    go.modules.extend(
                        module_named(&file.facts.text)
                            .map(|module| (folder_of(&file.path), module)),
                    );
                }
                continue;
            }
            if file.family != "go" {
                continue;
            }
            let folder = folder_of(&file.path);
            go.folders.entry(folder).or_default().push(index);
            let layout = &file.facts.layout;
            for (function, written) in open(file, &outer[index]) {
                let method = layout
                    .around(&written.bytes)
                    .any(|space| space.kind == SpaceKind::Type);
                if !method {
                    go.functions
                        .entry((folder, written.name.as_str()))
                        .or_default()
                        .push(Node {
                            file: index,
                            function: Some(function),
                        });
                }
            }
        }
        for folder in go.folders.keys() {
            let last = folder.rsplit('/').next().unwrap_or(folder);
            go.by_last.entry(last).or_default().push(folder);
        }
        for (index, file) in files.iter().enumerate() {
            if file.family != "go" {
                continue;
            }
            let from = folder_of(&file.path);
            let mut imported = Imported::default();
            for import in &file.facts.imports {
                let package = go.package(from, &import.module);
                match import.local.as_str() {
                    "_" => {}
                    "." => {
                        if let Package::Here(folder) = package {
                            imported.bare.push(folder);
                        }
                    }
                    local => {
                        // A package given no name is known by its own,
                        // which its folder's files say, and not by
                        // the end of its path (`.../store/v2`).
                        let own = match package {
                            Package::Here(folder)
                                if crate::effects::last_part(&import.module) == local =>
                            {
                                go.named(files, folder)
                            }
                            _ => None,
                        };
                        imported.names.insert(own.unwrap_or(local), package);
                    }
                }
            }
            go.imported.insert(index, imported);
        }
        go
    }

    /// The name the files of `folder` that are no tests give their
    /// package, if they give one.
    fn named(&self, files: &'a [File], folder: &str) -> Option<&'a str> {
        let mut names = self
            .folders
            .get(folder)?
            .iter()
            .filter(|file| !files[**file].path.ends_with("_test.go"))
            .filter_map(|file| files[*file].facts.layout.package.as_deref());
        let first = names.next()?;
        names.all(|other| other == first).then_some(first)
    }

    /// Where the package a file of the folder `from` imports as
    /// `path` is.
    fn package(&self, from: &str, path: &str) -> Package<'a> {
        let folder = |wanted: &str| {
            self.folders
                .get_key_value(wanted)
                .map(|(folder, _)| *folder)
        };
        let of = self
            .modules
            .iter()
            .filter(|(_, module)| under(path, module))
            .max_by_key(|(_, module)| module.len());
        if let Some((root, module)) = of {
            let rest = path[module.len()..].trim_start_matches('/');
            return folder(&join(root, rest)).map_or(Package::Outside, Package::Here);
        }
        let mut above = self
            .modules
            .iter()
            .filter(|(root, _)| under(from, root))
            .peekable();
        if above.peek().is_some() {
            // What a module does not hold itself it may keep a copy of.
            return above
                .find_map(|(root, _)| folder(&join(root, &format!("vendor/{path}"))))
                .map_or(Package::Outside, Package::Here);
        }
        // No go.mod says: the one folder, beside the file or above it,
        // that ends as the path does. A path that starts with no
        // host's name is the standard library's as likely as not.
        let first = path.split('/').next().unwrap_or(path);
        if !first.contains('.') {
            return Package::Unknown;
        }
        let last = path.rsplit('/').next().unwrap_or(path);
        let (mut most, mut fits) = (0, Vec::new());
        for folder in self.by_last.get(last).into_iter().flatten() {
            let alike = ends_alike(folder, path);
            let kept = folder.split('/').count() - alike;
            let root = folder.splitn(kept + 1, '/').take(kept).collect::<Vec<_>>();
            if !under(from, &root.join("/")) {
                continue;
            }
            if alike > most {
                (most, fits) = (alike, vec![*folder]);
            } else if alike == most {
                fits.push(*folder);
            }
        }
        match fits[..] {
            [folder] => Package::Here(folder),
            _ => Package::Unknown,
        }
    }

    /// The functions named `name` that the package in `folder` gives
    /// those that import it.
    fn given(&self, files: &[File], folder: &str, name: &str) -> Vec<Node> {
        let Some(all) = self.functions.get(&(folder, name)) else {
            return Vec::new();
        };
        all.iter()
            .copied()
            .filter(|node| {
                let file = &files[node.file];
                !file.path.ends_with("_test.go")
                    && !file
                        .facts
                        .layout
                        .package
                        .as_deref()
                        .is_some_and(|package| package.ends_with("_test"))
            })
            .collect()
    }

    fn reached(&self, files: &[File], file: usize, call: &Call) -> Option<Told> {
        let imported = self.imported.get(&file)?;
        let callee: String = call
            .callee
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        let Some((head, rest)) = callee.split_once('.') else {
            if !name(&callee) {
                return None;
            }
            // One of the file's own package: of the files built with
            // it, which a test's are only for a test.
            let from = &files[file];
            let test = from.path.ends_with("_test.go");
            let package = from.facts.layout.package.as_deref();
            let own: Vec<Node> = self
                .functions
                .get(&(folder_of(&from.path), callee.as_str()))
                .into_iter()
                .flatten()
                .copied()
                .filter(|node| {
                    let to = &files[node.file];
                    let theirs = to.facts.layout.package.as_deref();
                    (test || !to.path.ends_with("_test.go"))
                        && (package.is_none() || theirs.is_none() || package == theirs)
                })
                .collect();
            if !own.is_empty() {
                return Some(Told {
                    nodes: own,
                    beside: true,
                });
            }
            let poured: Vec<Node> = imported
                .bare
                .iter()
                .flat_map(|folder| self.given(files, folder, &callee))
                .collect();
            return (!poured.is_empty()).then(|| Told::imported(poured));
        };
        match imported.names.get(head)? {
            Package::Outside => Some(Told::default()),
            Package::Unknown => None,
            // A name of the package that is no function of it is a
            // type or a value: nothing a call is followed to.
            Package::Here(folder) => {
                name(rest).then(|| Told::imported(self.given(files, folder, rest)))
            }
        }
    }
}

/// The top of a tree of modules: a crate (which of them), and which
/// of its trees. `SRC` is the one under its `src`, which its library
/// and its program share; any other is one file's own, by the file.
type Root = (usize, usize);
const SRC: usize = usize::MAX;

/// Where a module is written: the file, and the space in it that is
/// the module if it is not all of the file.
type Written = (usize, Option<usize>);

/// A crate of the folder's.
struct Crate {
    /// The folder its `Cargo.toml` is in, or its `src`.
    folder: String,
    /// What other crates call it. None where no `Cargo.toml` says.
    name: Option<String>,
    /// Its `src/lib.rs`, if it has one.
    library: bool,
}

/// Where a path in Rust leads.
enum Leads {
    /// Not told.
    Unknown,
    /// Outside the folder.
    Outside,
    /// To one of these, each written out from the top of its tree:
    /// where none is a function, nothing is told.
    To(Vec<(Root, Vec<String>)>),
}

/// The names of the standard library that every file has without a
/// `use`: a path that starts at one is outside the folder.
const PRELUDE: [&str; 24] = [
    "Vec",
    "String",
    "Box",
    "Option",
    "Result",
    "Some",
    "None",
    "Ok",
    "Err",
    "Default",
    "Clone",
    "From",
    "Into",
    "TryFrom",
    "TryInto",
    "Iterator",
    "IntoIterator",
    "ToString",
    "ToOwned",
    "Drop",
    "AsRef",
    "AsMut",
    "PartialEq",
    "PartialOrd",
];

#[derive(Default)]
struct Rust<'a> {
    crates: Vec<Crate>,
    /// The crates by what they are called.
    named: HashMap<String, usize>,
    /// For each file that is a module: the tree it is in and its path
    /// from the top of it.
    units: HashMap<usize, (Root, Vec<String>)>,
    /// Where each module is written: the file, and the space in it
    /// that is the module if it is not all of the file.
    modules: HashMap<(Root, String), Vec<Written>>,
    /// The functions by their tree, their module, the type they are
    /// written in an `impl` of (empty for none), and their name.
    functions: HashMap<(Root, String, String, &'a str), Vec<Node>>,
}

/// What the `Cargo.toml` that is `text` calls its package, as code
/// names it. None if it names none (a workspace's).
fn package_named(text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(text).ok()?;
    let named = |key: &str| {
        table
            .get(key)
            .and_then(|table| table.get("name"))
            .and_then(toml::Value::as_str)
    };
    let package = named("package")?;
    Some(named("lib").unwrap_or(package).replace('-', "_"))
}

impl<'a> Rust<'a> {
    fn new(files: &'a [File], outer: &[Vec<Option<usize>>]) -> Self {
        let mut rust = Self::default();
        if !RUST {
            return rust;
        }
        let paths: HashSet<&str> = files
            .iter()
            .filter(|file| file.family == "rust")
            .map(|file| file.path.as_str())
            .collect();
        if paths.is_empty() {
            return rust;
        }
        for file in files {
            if file.family == MANIFEST
                && (file.path == "Cargo.toml" || file.path.ends_with("/Cargo.toml"))
                && let Some(name) = package_named(&file.facts.text)
            {
                rust.crates.push(Crate {
                    folder: folder_of(&file.path).to_string(),
                    name: Some(name),
                    library: false,
                });
            }
        }
        // A `src/lib.rs` or `src/main.rs` under no `Cargo.toml` that
        // was read is the top of a crate all the same.
        let mut tops: Vec<&str> = paths
            .iter()
            .filter_map(|path| {
                let folder = path
                    .strip_suffix("/lib.rs")
                    .or_else(|| path.strip_suffix("/main.rs"))?;
                (folder == "src")
                    .then_some("")
                    .or_else(|| folder.strip_suffix("/src"))
            })
            .collect();
        tops.sort_unstable();
        tops.dedup();
        for top in tops {
            if !rust.crates.iter().any(|one| one.folder == top) {
                rust.crates.push(Crate {
                    folder: top.to_string(),
                    name: None,
                    library: false,
                });
            }
        }
        for (index, one) in rust.crates.iter_mut().enumerate() {
            one.library = paths.contains(join(&one.folder, "src/lib.rs").as_str());
            if let Some(name) = &one.name {
                rust.named.insert(name.clone(), index);
            }
        }
        for (index, file) in files.iter().enumerate() {
            if file.family != "rust" {
                continue;
            }
            let Some(unit) = rust.unit(index, &file.path) else {
                continue;
            };
            let layout = &file.facts.layout;
            let (root, module) = &unit;
            rust.modules
                .entry((*root, module.join("::")))
                .or_default()
                .push((index, None));
            for (at, space) in layout.spaces.iter().enumerate() {
                if space.kind == SpaceKind::Module {
                    let inner = Self::module_at(module, layout, &space.bytes);
                    rust.modules
                        .entry((*root, inner.join("::")))
                        .or_default()
                        .push((index, Some(at)));
                }
            }
            for (function, written) in open(file, &outer[index]) {
                let inner = Self::module_at(module, layout, &written.bytes);
                let kind = layout
                    .around(&written.bytes)
                    .filter(|space| space.kind == SpaceKind::Type)
                    .last();
                // An `impl` of what has no name (`[u8]`) is known by
                // no path.
                if kind.is_some_and(|kind| kind.name.is_empty()) {
                    continue;
                }
                let kind = kind.map_or(String::new(), |kind| kind.name.clone());
                rust.functions
                    .entry((*root, inner.join("::"), kind, written.name.as_str()))
                    .or_default()
                    .push(Node {
                        file: index,
                        function: Some(function),
                    });
            }
            rust.units.insert(index, unit);
        }
        rust
    }

    /// The module `bytes` of a file are in, the file being `module`.
    fn module_at(
        module: &[String],
        layout: &Layout,
        bytes: &std::ops::Range<usize>,
    ) -> Vec<String> {
        let mut inner = module.to_vec();
        inner.extend(
            layout
                .around(bytes)
                .filter(|space| space.kind == SpaceKind::Module)
                .map(|space| space.name.clone()),
        );
        inner
    }

    /// The tree the file `index` at `path` is in, and the module it
    /// is there. None if it is in no crate, or nowhere a crate looks.
    fn unit(&self, index: usize, path: &str) -> Option<(Root, Vec<String>)> {
        let folder = folder_of(path);
        let (which, of) = self
            .crates
            .iter()
            .enumerate()
            .filter(|(_, one)| under(folder, &one.folder))
            .max_by_key(|(_, one)| one.folder.len())?;
        let inside = path[of.folder.len()..].trim_start_matches('/');
        let inside = inside.strip_suffix(".rs")?;
        let parts: Vec<&str> = inside.split('/').collect();
        match parts[..] {
            // A program beside a library is a crate of its own: what
            // it says of `crate` is itself first, and the library is
            // named.
            ["src", "main"] if of.library => Some(((which, index), Vec::new())),
            ["src", "lib" | "main"] => Some(((which, SRC), Vec::new())),
            ["src", "bin", _] | ["tests" | "examples" | "benches", _] | ["build"] => {
                Some(((which, index), Vec::new()))
            }
            ["src", "bin", ..] => None,
            ["src", ref inner @ ..] => {
                let mut module: Vec<String> = inner.iter().map(ToString::to_string).collect();
                if module.last().is_some_and(|last| last == "mod") {
                    module.pop();
                }
                Some(((which, SRC), module))
            }
            _ => None,
        }
    }

    /// The top of the library of the crate called `name`.
    fn library(&self, name: &str) -> Option<Root> {
        let which = *self.named.get(name)?;
        self.crates[which].library.then_some((which, SRC))
    }

    /// Where a path that starts at `first`, a name the file says
    /// nothing of, leads if it is no crate of the folder's: outside
    /// it, unless the folder has crates whose names are not known.
    fn elsewhere(&self, first: &str) -> Leads {
        let known = self.crates.len() <= 1 || self.crates.iter().all(|one| one.name.is_some());
        let std = matches!(first, "std" | "core" | "alloc");
        let lower = first.starts_with(|first: char| first.is_lowercase());
        if std || PRELUDE.contains(&first) || (lower && known) {
            Leads::Outside
        } else {
            // A type the function is made over (`T::default()`), or
            // something a macro wrote.
            Leads::Unknown
        }
    }

    /// Where the path `names`, written at byte `at` of `file`, leads.
    /// `top` says it is written from the top (`::name`); `brought`
    /// that only what a `use` brings in is followed, and not an item.
    #[allow(clippy::too_many_arguments)]
    fn leads(
        &self,
        files: &[File],
        file: usize,
        at: usize,
        names: &[String],
        top: bool,
        brought: bool,
        deep: usize,
    ) -> Leads {
        let (Some((root, module)), Some(first)) = (self.units.get(&file), names.first()) else {
            return Leads::Unknown;
        };
        if deep == 0 {
            return Leads::Unknown;
        }
        if top {
            return match self.library(first) {
                Some(root) => Leads::To(vec![(root, names[1..].to_vec())]),
                None => self.elsewhere(first),
            };
        }
        let layout = &files[file].facts.layout;
        let Some(said) = &layout.said else {
            return Leads::Unknown;
        };
        let mut here = Self::module_at(module, layout, &(at..at));
        match first.as_str() {
            "crate" => return Leads::To(vec![(*root, names[1..].to_vec())]),
            "Self" => return Leads::Unknown,
            "self" | "super" => {
                let mut rest = names;
                if first == "self" {
                    rest = &rest[1..];
                }
                while rest.first().is_some_and(|name| name == "super") {
                    if here.pop().is_none() {
                        return Leads::Unknown;
                    }
                    rest = &rest[1..];
                }
                here.extend_from_slice(rest);
                return Leads::To(vec![(*root, here)]);
            }
            _ => {}
        }
        match said.bound(first, at, true) {
            Bound::Own if brought => Leads::Unknown,
            Bound::Own => {
                here.extend_from_slice(names);
                Leads::To(vec![(*root, here)])
            }
            Bound::Brought(all, _) => {
                let (mut to, mut unknown) = (Vec::new(), false);
                for one in all {
                    // `use name;` and `extern crate name;` say only
                    // that it is a crate.
                    let alone = one.full.iter().filter(|part| !part.is_empty()).count() == 1
                        && one.full.last() == Some(first);
                    let led = if alone {
                        match self.library(first) {
                            Some(root) => Leads::To(vec![(root, names[1..].to_vec())]),
                            None => self.elsewhere(first),
                        }
                    } else {
                        let from_top = one.full.first().is_some_and(String::is_empty);
                        let mut longer = one.full[usize::from(from_top)..].to_vec();
                        longer.extend_from_slice(&names[1..]);
                        self.leads(files, file, one.at, &longer, from_top, false, deep - 1)
                    };
                    match led {
                        Leads::To(more) => to.extend(more),
                        Leads::Unknown => unknown = true,
                        Leads::Outside => {}
                    }
                }
                if !to.is_empty() {
                    Leads::To(to)
                } else if unknown {
                    Leads::Unknown
                } else {
                    Leads::Outside
                }
            }
            Bound::Globs(globs) => {
                if names.len() > 1
                    && let Some(root) = self.library(first)
                {
                    return Leads::To(vec![(root, names[1..].to_vec())]);
                }
                let (mut to, mut unknown) = (Vec::new(), false);
                for (glob, glob_at, _) in globs {
                    let from_top = glob.first().is_some_and(String::is_empty);
                    let path = &glob[usize::from(from_top)..];
                    match self.leads(files, file, glob_at, path, from_top, false, deep - 1) {
                        Leads::To(more) => to.extend(more.into_iter().map(|(root, mut path)| {
                            path.extend_from_slice(names);
                            (root, path)
                        })),
                        Leads::Unknown => unknown = true,
                        Leads::Outside => {}
                    }
                }
                if !to.is_empty() {
                    Leads::To(to)
                } else if unknown || names.len() == 1 {
                    Leads::Unknown
                } else {
                    self.elsewhere(first)
                }
            }
        }
    }

    /// The functions the path `path` from the top of `root` is: one of
    /// its module, one written in an `impl` of a type of its module,
    /// or what the nearest module on the way hands on with a `use`.
    fn found(&self, files: &[File], root: Root, path: &[String], deep: usize) -> Vec<Node> {
        let found = self.found_in(files, root, path, deep);
        // A file that is the top of a tree of its own (a program, a
        // test) may take modules from under `src` with `mod`.
        if found.is_empty() && root.1 != SRC && path.len() > 1 {
            return self.found_in(files, (root.0, SRC), path, deep);
        }
        found
    }

    fn found_in(&self, files: &[File], root: Root, path: &[String], deep: usize) -> Vec<Node> {
        let Some((last, before)) = path.split_last() else {
            return Vec::new();
        };
        let key = (root, before.join("::"), String::new(), last.as_str());
        if let Some(found) = self.functions.get(&key) {
            return found.clone();
        }
        if let Some((kind, before)) = before.split_last() {
            let key = (root, before.join("::"), kind.clone(), last.as_str());
            if let Some(found) = self.functions.get(&key) {
                return found.clone();
            }
        }
        if deep == 0 {
            return Vec::new();
        }
        for kept in (0..path.len()).rev() {
            let Some(written) = self.modules.get(&(root, path[..kept].join("::"))) else {
                continue;
            };
            let mut found = Vec::new();
            for (file, space) in written {
                // As if written at the end of the module, where all
                // it says is in reach.
                let at = space.map_or(0, |space| {
                    files[*file].facts.layout.spaces[space]
                        .bytes
                        .end
                        .saturating_sub(1)
                });
                if let Leads::To(all) =
                    self.leads(files, *file, at, &path[kept..], false, true, deep - 1)
                {
                    for (root, path) in all {
                        found.extend(self.found(files, root, &path, deep - 1));
                    }
                }
            }
            return found;
        }
        Vec::new()
    }

    fn reached(&self, files: &[File], file: usize, call: &Call) -> Option<Vec<Node>> {
        if !self.units.contains_key(&file) {
            return None;
        }
        let (names, top, mac) = rust_names::path(&call.callee)?;
        if mac {
            return None;
        }
        let names: Vec<String> = names.iter().map(ToString::to_string).collect();
        let at = call.bytes.start;
        match self.leads(files, file, at, &names, top, false, MOST_FOLLOWED) {
            Leads::Unknown => None,
            Leads::Outside => Some(Vec::new()),
            Leads::To(all) => {
                let mut found: Vec<Node> = Vec::new();
                for (root, path) in all {
                    for node in self.found(files, root, &path, MOST_FOLLOWED) {
                        if !found.contains(&node) {
                            found.push(node);
                        }
                    }
                }
                // No function of the folder's by that path: a variant
                // of an enum, a value that is called, what a macro
                // wrote.
                (!found.is_empty()).then_some(found)
            }
        }
    }
}

#[derive(Default)]
struct Ruby<'a> {
    /// Every class and module the folder opens, by its whole name,
    /// and every name one is in.
    constants: HashSet<String>,
    /// The methods each has of its own, by its whole name and theirs.
    own: HashMap<(String, &'a str), Vec<Node>>,
    /// For each Ruby file, the whole name of each of its spaces that
    /// is a class or a module: empty for one that is not.
    whole: HashMap<usize, Vec<String>>,
}

impl<'a> Ruby<'a> {
    fn new(files: &'a [File], outer: &[Vec<Option<usize>>]) -> Self {
        let mut ruby = Self::default();
        if !RUBY {
            return ruby;
        }
        for (index, file) in files.iter().enumerate() {
            let layout = &file.facts.layout;
            if file.family != "ruby" || layout.spaces.is_empty() {
                continue;
            }
            // Each class or module's whole name: its own after that
            // of the one it is written in.
            let mut whole: Vec<String> = Vec::with_capacity(layout.spaces.len());
            let mut around: Vec<usize> = Vec::new();
            for (at, space) in layout.spaces.iter().enumerate() {
                if space.kind != SpaceKind::Module || space.name.is_empty() {
                    whole.push(String::new());
                    continue;
                }
                while around
                    .last()
                    .is_some_and(|last| layout.spaces[*last].bytes.end <= space.bytes.start)
                {
                    around.pop();
                }
                let name = match (space.name.strip_prefix("::"), around.last()) {
                    (Some(top), _) => top.to_string(),
                    (None, Some(last)) => format!("{}::{}", whole[*last], space.name),
                    (None, None) => space.name.clone(),
                };
                let mut end = name.len();
                loop {
                    ruby.constants.insert(name[..end].to_string());
                    match name[..end].rfind("::") {
                        Some(cut) => end = cut,
                        None => break,
                    }
                }
                whole.push(name);
                around.push(at);
            }
            for (function, written) in open(file, &outer[index]) {
                let inside = |space: &crate::Space| {
                    space.bytes.start <= written.bytes.start && written.bytes.end <= space.bytes.end
                };
                let Some(module) = layout.spaces.iter().enumerate().rposition(|(at, space)| {
                    space.kind == SpaceKind::Module && !whole[at].is_empty() && inside(space)
                }) else {
                    continue;
                };
                let of = &layout.spaces[module];
                let own = of.own
                    || layout.spaces[module + 1..].iter().any(|space| {
                        space.kind == SpaceKind::Own
                            && inside(space)
                            && of.bytes.start <= space.bytes.start
                    });
                if own {
                    ruby.own
                        .entry((whole[module].clone(), written.name.as_str()))
                        .or_default()
                        .push(Node {
                            file: index,
                            function: Some(function),
                        });
                }
            }
            ruby.whole.insert(index, whole);
        }
        ruby
    }

    /// The whole name of the constant written as `on` at `call` in
    /// `file`: looked for from the classes and modules the call is
    /// in, outward, as Ruby looks. None if the folder opens none.
    fn constant(&self, files: &[File], file: usize, call: &Call, on: &str) -> Option<String> {
        if let Some(top) = on.strip_prefix("::") {
            return self.constants.contains(top).then(|| top.to_string());
        }
        let first = on.split("::").next().unwrap_or(on);
        let layout = &files[file].facts.layout;
        if let Some(whole) = self.whole.get(&file) {
            for (at, space) in layout.spaces.iter().enumerate().rev() {
                let around = space.kind == SpaceKind::Module
                    && !whole[at].is_empty()
                    && space.bytes.start <= call.bytes.start
                    && call.bytes.end <= space.bytes.end;
                if around && self.constants.contains(&format!("{}::{first}", whole[at])) {
                    return Some(format!("{}::{on}", whole[at]));
                }
            }
        }
        self.constants.contains(first).then(|| on.to_string())
    }

    fn reached(&self, files: &[File], file: usize, call: &Call) -> Option<Vec<Node>> {
        if self.own.is_empty() {
            return None;
        }
        let on = files[file].facts.layout.sent_to(call)?;
        let whole = self.constant(files, file, call, on)?;
        // A method the class has from another (`Invoice.find`, of
        // what it inherits) is not told: by its name, as before.
        self.own.get(&(whole, call.callee.trim())).cloned()
    }
}

/// The folder's files, laid out by where each language says names
/// are.
pub(crate) struct Folder<'a> {
    files: &'a [File],
    go: Go<'a>,
    rust: Rust<'a>,
    ruby: Ruby<'a>,
}

impl<'a> Folder<'a> {
    /// `files` laid out, with `outer` the function each function of
    /// each file is written inside, if it is inside one.
    pub(crate) fn new(files: &'a [File], outer: &[Vec<Option<usize>>]) -> Self {
        Self {
            files,
            go: Go::new(files, outer),
            rust: Rust::new(files, outer),
            ruby: Ruby::new(files, outer),
        }
    }

    /// The files of the folder's that are the packages the Go file
    /// `file` imports, by any name or by none (`import _ "m/wire"`):
    /// a package imported is built into the program, and what its
    /// `init` does is done. Its tests apart.
    pub(crate) fn imported_files(&self, file: usize) -> Vec<usize> {
        let read = &self.files[file];
        if read.family != "go" {
            return Vec::new();
        }
        let from = folder_of(&read.path);
        let mut found: Vec<usize> = Vec::new();
        for import in &read.facts.imports {
            if let Package::Here(folder) = self.go.package(from, &import.module) {
                for other in self.go.folders.get(folder).into_iter().flatten() {
                    if !self.files[*other].path.ends_with("_test.go") && !found.contains(other) {
                        found.push(*other);
                    }
                }
            }
        }
        found
    }

    /// The functions the call `call`, written in file `file`, is to
    /// by where its language says names are: none where what is
    /// called is outside the folder. None where that is not told.
    pub(crate) fn reached(&self, file: usize, call: &Call) -> Option<Told> {
        match self.files[file].family.as_str() {
            "go" => self.go.reached(self.files, file, call),
            "rust" => self
                .rust
                .reached(self.files, file, call)
                .map(Told::imported),
            "ruby" => self
                .ruby
                .reached(self.files, file, call)
                .map(Told::imported),
            _ => None,
        }
    }
}
