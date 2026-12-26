//! What the flow tests share: the repository's packs and grammars, a
//! small catalog for Python and one for JavaScript, and reading files
//! and saying paths as lines.
#![allow(dead_code)]

use std::path::PathBuf;

use drift_flow::{
    Bounds, Catalog, Catalogs, Facts, File, Found, Hop, HopKind, Path, Reader, Readers, Resolved,
    paths,
};
use drift_rope::Rope;
use drift_syntax::{Languages, Packs, Syntax};

/// The top of the repository.
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The repository's packs, with the grammars `make grammars` built.
pub fn languages() -> Languages {
    let root = root();
    let (packs, problems) = Packs::load(&root.join("packs"), &root.join("build/grammars"));
    assert!(problems.is_empty(), "{problems:?}");
    Languages::new(packs)
}

/// A catalog for Python, for tests: the packs' own are tested apart.
pub const PYTHON: &str = r#"
functions = '''
(function_definition name: (identifier) @name) @function
(lambda) @function
'''
calls = "(call function: (_) @callee) @call"
imports = '''
(import_statement name: (dotted_name) @module)
(import_statement name: (aliased_import name: (dotted_name) @module alias: (identifier) @local))
(import_from_statement module_name: (_) @module name: (dotted_name) @name)
(import_from_statement
  module_name: (_) @module
  name: (aliased_import name: (dotted_name) @name alias: (identifier) @local))
'''

[[source]]
name = "Request"
kind = "request"
query = '''
(attribute object: (identifier) @object attribute: (identifier) @part
  (#eq? @object "request") (#any-of? @part "args" "form")) @source
'''

[[source]]
name = "Typed"
kind = "input"
symbols = ["input"]

[[sink]]
name = "SQL"
kind = "sql"
symbols = ["*.execute"]

[[sink]]
name = "Eval"
kind = "code"
query = '(call function: (identifier) @called (#eq? @called "eval")) @sink'
symbols = ["eval"]
"#;

/// A catalog for JavaScript, for tests.
pub const JAVASCRIPT: &str = r#"
functions = '''
(function_declaration name: (identifier) @name) @function
(variable_declarator name: (identifier) @name value: [(arrow_function) (function_expression)] @function)
(arrow_function) @function
(function_expression) @function
'''
calls = "(call_expression function: (_) @callee) @call"
imports = '''
(import_statement
  (import_clause (named_imports (import_specifier name: (_) @name alias: (identifier)? @local)))
  source: (string (string_fragment) @module))
(import_statement
  (import_clause [(identifier) @local (namespace_import (identifier) @local)])
  source: (string (string_fragment) @module))
(variable_declarator
  name: (identifier) @local
  value: (call_expression
    function: (identifier) @require
    arguments: (arguments . (string (string_fragment) @module)))
  (#eq? @require "require"))
(variable_declarator
  name: (object_pattern
    [(shorthand_property_identifier_pattern) @name
     (pair_pattern key: (property_identifier) @name value: (identifier) @local)])
  value: (call_expression
    function: (identifier) @require
    arguments: (arguments . (string (string_fragment) @module)))
  (#eq? @require "require"))
'''

[[source]]
name = "Request"
kind = "request"
query = '''
(member_expression object: (identifier) @object property: (property_identifier) @part
  (#eq? @object "req") (#any-of? @part "query" "body")) @source
'''

[[sink]]
name = "SQL"
kind = "sql"
symbols = ["*.query"]
"#;

/// A reader of `language` with `catalog`, which must be right.
pub fn reader(language: &str, catalog: &str) -> Reader {
    let (reader, problems) = reader_with_problems(language, catalog);
    assert!(problems.is_empty(), "{problems:?}");
    reader
}

pub fn reader_with_problems(language: &str, catalog: &str) -> (Reader, Vec<String>) {
    let mut languages = languages();
    let loaded = languages.get(language);
    let problems = languages.take_problems();
    let loaded =
        loaded.unwrap_or_else(|| panic!("the {language} pack does not load: {problems:?}"));
    let catalog = Catalog::parse(catalog).unwrap_or_else(|why| panic!("{why}"));
    Reader::new(&loaded, &catalog)
}

/// What `reader` finds in `source`, which is in `language`.
pub fn read_with(reader: &Reader, language: &str, source: &str) -> Facts {
    let mut languages = languages();
    let loaded = languages.get(language).expect("the pack loads");
    let rope = Rope::from(source);
    let mut syntax = Syntax::new(loaded);
    assert!(syntax.parse(&rope));
    reader.read(&syntax, &rope)
}

/// What the test catalog finds in `source`, which is Python.
pub fn read(source: &str) -> Facts {
    read_with(&reader("python", PYTHON), "python", source)
}

/// Files as flow takes them: each read with the test catalog of its
/// language, which its name says (`.py` or `.js`).
pub fn files(sources: &[(&str, &str)]) -> Vec<File> {
    let python = reader("python", PYTHON);
    let javascript = reader("javascript", JAVASCRIPT);
    sources
        .iter()
        .map(|(path, source)| {
            let (language, reader) = if path.ends_with(".js") {
                ("javascript", &javascript)
            } else {
                ("python", &python)
            };
            File {
                path: (*path).to_string(),
                family: language.to_string(),
                facts: read_with(reader, language, source),
            }
        })
        .collect()
}

/// The paths through `sources`, within the usual bounds.
pub fn found(sources: &[(&str, &str)]) -> Found {
    paths(&files(sources), &Bounds::default())
}

/// The paths through `sources`, each as its lines.
pub fn told(sources: &[(&str, &str)]) -> Vec<Vec<String>> {
    found(sources).paths.iter().map(lines).collect()
}

/// How a hop was worked out, in a few words.
pub fn resolved(hop: &Hop) -> String {
    match hop.resolved {
        Resolved::Name {
            candidates: 1,
            same_file: true,
        } => "in this file".to_string(),
        Resolved::Name {
            candidates,
            same_file: true,
        } => format!("one of {candidates} in this file"),
        Resolved::Name {
            candidates: 1,
            same_file: false,
        } => "the only one".to_string(),
        Resolved::Name {
            candidates,
            same_file: false,
        } => format!("one of {candidates}"),
        Resolved::Import { candidates: 1 } => "imported".to_string(),
        Resolved::Import { candidates } => format!("one of {candidates} imported"),
        Resolved::Written => "written inside".to_string(),
        Resolved::Server { candidates: 1 } => "the server".to_string(),
        Resolved::Server { candidates } => format!("one of {candidates} the server says"),
    }
}

/// A path as lines: its source, each hop, its sink. Lines count from
/// 1 here, as a person reads them.
pub fn lines(path: &Path) -> Vec<String> {
    let mut lines = vec![format!(
        "source {}:{} {} in {}",
        path.source.file,
        path.source.at.line + 1,
        path.source.rule,
        within(path.source.function.as_deref())
    )];
    for hop in &path.hops {
        let how = match hop.kind {
            HopKind::Calls => "calls",
            HopKind::Returns => "returns to",
            HopKind::Encloses => "encloses",
        };
        lines.push(format!(
            "{how} {} at {}:{} ({})",
            within(hop.to.as_deref()),
            hop.file,
            hop.at.line + 1,
            resolved(hop)
        ));
    }
    lines.push(format!(
        "sink {}:{} {} in {}",
        path.sink.file,
        path.sink.at.line + 1,
        path.sink.rule,
        within(path.sink.function.as_deref())
    ));
    lines
}

/// A function's name, or what to call one that has none, or what is
/// in no function.
fn within(function: Option<&str>) -> &str {
    match function {
        None => "the file",
        Some("") => "a function",
        Some(name) => name,
    }
}

/// Files as the engine takes them: each read by the catalog its
/// language's pack really has, its language told from its name.
pub fn real(sources: &[(&str, &str)]) -> Vec<File> {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let mut files: Vec<File> = sources
        .iter()
        .map(|(path, source)| {
            readers
                .read(&mut languages, path, source)
                .unwrap_or_else(|| panic!("{path} is not read"))
        })
        .collect();
    assert_eq!(readers.take_problems(), Vec::<String>::new());
    families(&mut files);
    files
}

/// Makes the families in `files`, of the calls that carry their
/// capabilities (the packs'), as the engine makes them before it
/// checks or takes a census.
pub fn families(files: &mut [File]) {
    let (capabilities, problems) = drift_flow::Capabilities::load(languages().packs());
    assert!(problems.is_empty(), "{problems:?}");
    drift_flow::families::apply(files, &capabilities);
}

/// The paths through `sources`, read by the packs' own catalogs, each
/// as its lines.
pub fn really_told(sources: &[(&str, &str)]) -> Vec<Vec<String>> {
    paths(&real(sources), &Bounds::default())
        .paths
        .iter()
        .map(lines)
        .collect()
}

/// Every file under `folder`, in order of path, with its text.
pub fn under(folder: &std::path::Path) -> Vec<(String, String)> {
    fn each(top: &std::path::Path, folder: &std::path::Path, found: &mut Vec<(String, String)>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
            .unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
            .flatten()
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        for entry in entries {
            if entry.is_dir() {
                each(top, &entry, found);
            } else {
                let inside = entry.strip_prefix(top).expect("it is under the folder");
                let text = std::fs::read_to_string(&entry).expect("a fixture is text");
                let inside = inside.to_string_lossy().replace('\\', "/");
                found.push((inside, text));
            }
        }
    }
    let mut found = Vec::new();
    each(folder, folder, &mut found);
    found
}

/// The paths through the fixture app `name` (`tests/apps`), each as
/// its lines.
pub fn app_told(name: &str) -> Vec<Vec<String>> {
    let folder = root()
        .join("engine/crates/drift-flow/tests/apps")
        .join(name);
    let files = under(&folder);
    let sources: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    really_told(&sources)
}

/// A folder as the engine reads one: the files of `sources` that a
/// catalog reads, in order of path, read together
/// (`Readers::read_all`), which is how a `go.mod` or a `Cargo.toml`
/// among them is taken in.
pub fn folder(sources: &[(&str, &str)]) -> Vec<File> {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let mut wanted: Vec<(String, String)> = sources
        .iter()
        .filter_map(|(path, text)| {
            let language = readers.language_of(&languages, path, || Some((*text).to_string()))?;
            Some(((*path).to_string(), language))
        })
        .collect();
    wanted.sort();
    let text_of = |path: &str| {
        sources
            .iter()
            .find(|(had, _)| *had == path)
            .map(|(_, text)| (*text).to_string())
    };
    let read = readers.read_all(
        &mut languages,
        &wanted,
        &text_of,
        &mut drift_flow::Kept::default(),
        &|| true,
    );
    assert_eq!(readers.take_problems(), Vec::<String>::new());
    read.files.iter().map(|file| File::clone(file)).collect()
}

/// The fixture app `name` of `tests/apps`, read as [`folder`] reads.
pub fn app(name: &str) -> Vec<File> {
    let files = under(
        &root()
            .join("engine/crates/drift-flow/tests/apps")
            .join(name),
    );
    let sources: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    folder(&sources)
}

/// Every effect of every function of `files`, one a line: the place,
/// the effect, whether it is sure, how many calls away its door is,
/// and how the first call of its chain was worked out.
pub fn summed(files: &[File]) -> Vec<String> {
    let all = drift_flow::summaries(files, &[], &Bounds::default());
    assert!(!all.truncated);
    let mut lines = Vec::new();
    for scope in all.scopes() {
        let summary = all.summary(files, scope);
        let mut said: Vec<String> = summary
            .effects
            .iter()
            .map(|reached| {
                let how = match reached.chain.first().map(|link| link.resolved) {
                    None => String::new(),
                    Some(Resolved::Import { candidates: 1 }) => " by import".to_string(),
                    Some(Resolved::Import { candidates }) => {
                        format!(" by import, one of {candidates}")
                    }
                    Some(Resolved::Server { .. }) => " by server".to_string(),
                    Some(Resolved::Name {
                        candidates: 1,
                        same_file: true,
                    }) => " in this file".to_string(),
                    Some(Resolved::Name {
                        candidates,
                        same_file: true,
                    }) => format!(" in this file, one of {candidates}"),
                    Some(Resolved::Name {
                        candidates: 1,
                        same_file: false,
                    }) => " by name".to_string(),
                    Some(Resolved::Name { candidates, .. }) => {
                        format!(" by name, one of {candidates}")
                    }
                    Some(Resolved::Written) => " written".to_string(),
                };
                format!(
                    "{} {} {} {}{how}",
                    summary.place,
                    reached.effect,
                    if reached.sure { "sure" } else { "unsure" },
                    reached.depth,
                )
            })
            .collect();
        said.sort();
        lines.extend(said);
    }
    lines
}

/// How many calls there are of each function of `files` that is
/// called from outside itself, one a line: the place, the calls, and
/// how many of them are not sure to be to it.
pub fn called(files: &[File]) -> Vec<String> {
    let all = drift_flow::summaries(files, &[], &Bounds::default());
    let mut lines = Vec::new();
    for scope in all.scopes() {
        let (calls, unsure) = all.callers(scope);
        if calls > 0 {
            let place = all.summary(files, scope).place;
            lines.push(format!("{place} {calls} unsure {unsure}"));
        }
    }
    lines
}

/// A folder written for a test, gone when it is.
pub struct Tree(pub PathBuf);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Tree {
    /// An empty folder of the test's own, named by `name`, the
    /// process and a count, so tests that run at once share none.
    pub fn new(name: &str) -> Self {
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("drift-flow-{name}-{}-{count}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a folder of the test's own");
        Self(path)
    }

    /// Writes `text` at `path` under the folder.
    pub fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().expect("under the folder")).expect("its folder");
        std::fs::write(path, text).expect("it is written");
    }
}

/// Files as the engine takes them in a folder with its packages
/// installed: each of `written` is put under a folder of the test's
/// own (`name`), the folder's own code under `app/` and the packages
/// where their language installs them (`app/node_modules`, a
/// `site-packages`, a Go module cache, a cargo registry, the gems
/// under `app/vendor/bundle`, with `app/.drift/flow.toml` saying where
/// those outside `app/` are). The folder's own files are read by the
/// packs' catalogs, the packages it imports are read and made sites of
/// its files (`Packages::apply`), and the families are made of the
/// calls that carry their capabilities, the folder's own capabilities
/// over the packs', as the engine does before it checks or takes a
/// census. Paths are from `app/`.
pub fn installed(name: &str, written: &[(&str, &str)]) -> Vec<File> {
    installed_read(name, written).files
}

/// What [`installed`] reads: the folder's files, its packages, and
/// its capabilities with its own over the packs'.
pub struct Installed {
    pub files: Vec<File>,
    pub packages: drift_flow::Packages,
    pub capabilities: drift_flow::Capabilities,
}

/// As [`installed`], with what drift read of each package confirmed
/// by a person: the packages recorded in a lock, each with every effect
/// its names certainly reach confirmed (`Lock::confirm`), as a folder
/// has them once its owner has reviewed them. What drift read and
/// nobody confirmed never holds; this is for what a test asks of the
/// reading itself (which calls are a family's, and which drift is sure
/// of).
pub fn installed_confirmed(name: &str, written: &[(&str, &str)]) -> Vec<File> {
    installed_with(name, written, true).files
}

/// As [`installed`], with the packages and the capabilities: a claim
/// of a package that reaches no door is made a site
/// (`Packages::claim`) as the engine makes it.
pub fn installed_read(name: &str, written: &[(&str, &str)]) -> Installed {
    installed_with(name, written, false)
}

/// As [`installed_read`], and with what was read of the packages
/// recorded and confirmed where `confirmed` says.
fn installed_with(name: &str, written: &[(&str, &str)], confirmed: bool) -> Installed {
    let tree = Tree::new(name);
    for (path, text) in written {
        tree.write(path, text);
    }
    let folder = tree.0.join("app");
    let project = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| drift_flow::Project::parse(&text).expect("the folder's rules read"));
    let listed = project
        .as_ref()
        .map(|project| project.dependencies().clone())
        .unwrap_or_default();
    let left = drift_flow::Left::of(project.as_ref());
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let mut files: Vec<File> = under(&folder)
        .iter()
        .filter(|(path, _)| {
            !path.starts_with("vendor/")
                && !path.starts_with(".drift/")
                && !path.contains("node_modules")
        })
        .filter_map(|(path, text)| readers.read(&mut languages, path, text))
        .collect();
    let environment = drift_flow::Environment::default();
    let asked = drift_flow::PackagesAsked {
        folder: &folder,
        listed: &listed,
        environment: &environment,
        lock: None,
        live: false,
        bounds: drift_flow::PackageBounds::default(),
        lasting: None,
        left: &left,
    };
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let mut packages = drift_flow::read_packages(
        &asked,
        &files,
        &mut languages,
        &mut readers,
        &|| true,
        &|_, _, _| {},
    );
    if confirmed {
        let mut lock = packages.lock(None);
        let each: Vec<(String, String)> = lock
            .packages
            .iter()
            .map(|package| (package.language.clone(), package.name.clone()))
            .collect();
        for (language, name) in each {
            lock.confirm(Some(&language), &name, &[])
                .expect("what was read is confirmed");
        }
        let asked = drift_flow::PackagesAsked {
            lock: Some(&lock),
            ..asked
        };
        let (catalogs, _) = Catalogs::load(languages.packs());
        let mut readers = Readers::new(catalogs);
        packages = drift_flow::read_packages(
            &asked,
            &files,
            &mut languages,
            &mut readers,
            &|| true,
            &|_, _, _| {},
        );
    }
    let (capabilities, problems) = drift_flow::Capabilities::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let capabilities = match &project {
        Some(project) => {
            let (over, problems) = capabilities.over(project);
            assert!(problems.is_empty(), "{problems:?}");
            over
        }
        None => capabilities,
    };
    packages.claim(&files, &capabilities);
    packages.apply(&mut files);
    drift_flow::families::apply(&mut files, &capabilities);
    Installed {
        files,
        packages,
        capabilities,
    }
}
