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
    let files = sources
        .iter()
        .map(|(path, source)| {
            readers
                .read(&mut languages, path, source)
                .unwrap_or_else(|| panic!("{path} is not read"))
        })
        .collect();
    assert_eq!(readers.take_problems(), Vec::<String>::new());
    files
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
                found.push((inside.to_string_lossy().into_owned(), text));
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
