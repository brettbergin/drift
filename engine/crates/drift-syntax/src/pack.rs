//! Language packs: a language as data.
//!
//! A pack is a folder under `packs/` named for its language, holding
//! `language.toml` and its queries:
//!
//! ```toml
//! name = "python"
//! title = "Python"
//!
//! [detect]
//! extensions = ["py", "pyi"]
//! filenames = ["SConstruct"]
//! interpreters = ["python", "python3"]
//!
//! [comment]
//! line = "#"
//!
//! [indent]
//! after = [":"]
//!
//! [grammar]
//! source = "https://github.com/tree-sitter/tree-sitter-python"
//! rev = "293fdc02038ee2bf0e2e206711b69c90ac0d413f"
//! ```
//!
//! Adding a language is adding such a folder. Nothing here loads a
//! grammar; that is [`crate::Language`].

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// How a language writes comments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    /// What starts a comment that runs to the end of the line.
    pub line: Option<String>,
    /// What opens and closes a comment that can stop mid-line.
    pub block: Option<(String, String)>,
}

/// What the language adds to the rule that a line ending in an open
/// bracket indents the next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Indent {
    /// A line ending in one of these indents the next (Python's `:`).
    pub after: Vec<String>,
}

/// Where a pack's tree-sitter grammar comes from. `drift-grammars`
/// fetches exactly this commit and builds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grammar {
    /// The repository.
    pub source: String,
    /// The commit, in full.
    pub rev: String,
    /// The folder in the repository that holds `src/parser.c`; empty for
    /// the top.
    pub path: String,
    /// The function that returns the language: `tree_sitter_<name>`
    /// unless the pack says otherwise.
    pub symbol: String,
}

/// A type macOS does not have, which drift declares so that files with
/// these extensions have one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeDeclaration {
    /// The type's name: `com.brettbergin.drift.rust-source`.
    pub identifier: String,
    /// What a person reads: "Rust source".
    pub description: String,
    /// The file name extensions that are this type, without the dot.
    pub extensions: Vec<String>,
    /// The types this is a kind of.
    pub conforms: Vec<String>,
}

/// What macOS calls a language's files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Types {
    /// Types macOS already has, by identifier.
    pub known: Vec<String>,
    /// Types it lacks.
    pub declare: Vec<TypeDeclaration>,
}

/// One language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pack {
    /// What the pack's folder is called, and what other packs and a
    /// modeline call the language.
    pub name: String,
    /// What a person calls it.
    pub title: String,
    /// Whether no file is this by itself: a pack another brings in (the
    /// half of Markdown that is inside a paragraph). Not offered in a
    /// list of languages.
    pub hidden: bool,
    /// Which files its queries are read from.
    pub queries: Queries,
    /// How to tell a file is in this language.
    pub detect: Detect,
    /// How it writes comments.
    pub comment: Comment,
    /// What it adds to indentation.
    pub indent: Indent,
    /// What macOS calls its files.
    pub types: Types,
    /// The language servers that can serve it.
    pub lsp: Lsp,
    /// The kinds of project it declares: what marks one, and what one
    /// can run.
    pub projects: Vec<ProjectKind>,
    /// Which of its files are tests.
    pub tests: Tests,
    /// Its grammar. A pack without one still names its files and
    /// comments; its text gets the generic colors.
    pub grammar: Option<Grammar>,
    /// The pack's folder.
    pub root: PathBuf,
}

/// How a pack's language is served: by which programs, and under what
/// name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lsp {
    /// What language servers call the language: the pack's name unless
    /// the pack says otherwise (`shellscript` for bash).
    pub language_id: String,
    /// The servers that can serve it, the one to try first first.
    pub servers: Vec<Server>,
}

/// A language server a pack names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    /// What it is called.
    pub name: String,
    /// The program and what to start it with. The program is looked
    /// for in the project and then on the search path, unless it is
    /// given with a folder.
    pub command: Vec<String>,
    /// File names that select a nearer server root inside the open folder.
    pub root_markers: Vec<String>,
    /// The command a person would run to get it. drift does not run
    /// it; it shows it when the program is not found.
    pub install: Option<String>,
    /// How drift gets it itself, into a folder of its own, when the
    /// program is found nowhere: for the servers drift ships with.
    pub provide: Option<Provide>,
    /// The settings drift keeps for it (`settings`): given to it as
    /// its options when it starts, and by section when it asks for its
    /// configuration. Null when the pack keeps none.
    pub settings: serde_json::Value,
}

/// How drift gets a server itself, at a version it pins: `npm` (a
/// package of drift's own lockfile, `servers/npm`, which pins its
/// version and checksum), `go` (`go install package@version`, with the
/// Go that is installed), or `gem` (`gem install package -v version`,
/// with the Ruby that is installed).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provide {
    /// The tool it is got with: `npm`, `go`, or `gem`.
    pub by: String,
    /// What that tool calls it.
    pub package: String,
    /// The version it is got at; none for npm, whose lockfile pins it.
    pub version: Option<String>,
}

impl Provide {
    /// What is wrong with it, if anything.
    fn problem(&self, server: &str) -> Option<String> {
        let wrong = |why: &str| Some(format!("lsp: {server}: provide {why}"));
        if self.package.trim().is_empty() {
            return wrong("names no package");
        }
        let version = self.version.as_deref().map(str::trim);
        match (self.by.as_str(), version) {
            ("npm", None) => None,
            ("npm", Some(_)) => wrong("gives an npm version, which servers/npm/package.json pins"),
            ("go" | "gem", None | Some("")) => wrong("gives no version"),
            ("go" | "gem", Some(version))
                if !version
                    .trim_start_matches('v')
                    .starts_with(|c: char| c.is_ascii_digit()) =>
            {
                wrong("gives a version that is not one: it must be pinned")
            }
            ("go" | "gem", Some(_)) => None,
            (by, _) => wrong(&format!(
                "is by {by}, and drift gets a server by npm, go, or gem"
            )),
        }
    }
}

/// The files a pack's queries are read from, each list in order. A name
/// is a file in the pack's own `queries` folder; `pack/name` is one in
/// another pack's, which is how TSX is JavaScript's patterns, then
/// JSX's, then TypeScript's. Where two patterns take the same node the
/// later one wins, so what is listed later overrides.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queries {
    /// What each piece of text is. `highlights.scm` unless listed.
    pub highlights: Vec<String>,
    /// Where another language starts. `injections.scm` unless listed.
    pub injections: Vec<String>,
    /// What a file defines. `tags.scm` unless listed.
    pub tags: Vec<String>,
    /// What folds where indentation does not say. `folds.scm` unless
    /// listed.
    pub folds: Vec<String>,
    /// Where names are declared and used, so that a use is colored as
    /// what it names: a parameter's uses as a parameter. `locals.scm`
    /// unless listed.
    pub locals: Vec<String>,
}

/// A kind of project a pack declares, as `[[project]]`:
///
/// ```toml
/// [[project]]
/// kind = "cmake"
/// markers = ["CMakeLists.txt"]
/// runtime = [".cmake-version"]
/// environment = ["build"]
/// tasks = [
///   { name = "build", command = "cmake -B build && cmake --build build" },
///   { name = "test", command = "ctest --test-dir build", when = ["CTestTestfile.cmake"] },
/// ]
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectKind {
    /// The kind it is: `cmake`.
    pub kind: String,
    /// File names, any one of which in a folder makes it such a
    /// project.
    pub markers: Vec<String>,
    /// What manages its packages.
    #[serde(default)]
    pub manager: Option<String>,
    /// Files whose first line says the interpreter or toolchain it asks
    /// for, the first there first.
    #[serde(default)]
    pub runtime: Vec<String>,
    /// Folders that are its own environment, the first there first.
    #[serde(default)]
    pub environment: Vec<String>,
    /// What it can run.
    #[serde(default)]
    pub tasks: Vec<ProjectTask>,
}

/// A task a [`ProjectKind`] offers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectTask {
    /// What it is called.
    pub name: String,
    /// The command line, run in the project's folder.
    pub command: String,
    /// Files, one of which must be in the folder for it to be offered;
    /// none for always.
    #[serde(default)]
    pub when: Vec<String>,
}

impl ProjectKind {
    /// What is wrong with it, if anything.
    fn problem(&self) -> Option<String> {
        let kind = &self.kind;
        if kind.trim().is_empty() {
            return Some("project: a kind has no name".to_string());
        }
        if self.markers.is_empty() {
            return Some(format!("project: {kind} has no marker files"));
        }
        let names = self
            .markers
            .iter()
            .chain(&self.runtime)
            .chain(&self.environment)
            .chain(self.tasks.iter().flat_map(|task| &task.when));
        for name in names {
            if name.is_empty() || name.contains('/') || name == "." || name == ".." {
                return Some(format!(
                    "project: {kind} names {name:?}, which is not a file's name in the project's folder"
                ));
            }
        }
        for task in &self.tasks {
            if task.name.trim().is_empty() || task.command.trim().is_empty() {
                return Some(format!(
                    "project: {kind} has a task with no name or no command"
                ));
            }
        }
        None
    }
}

/// Which of a language's files are its tests, and not its program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tests {
    /// Whole file names, `*` standing for any run of characters:
    /// `*_test.go`.
    pub files: Vec<String>,
    /// Folders every file under which is a test, by name: any folder
    /// on a file's way of that name, or for `src/test` a run of
    /// folders so named.
    pub folders: Vec<String>,
}

/// How to tell a file is in a language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detect {
    /// File name extensions, without the dot, in lower case.
    pub extensions: Vec<String>,
    /// Whole file names, exactly.
    pub filenames: Vec<String>,
    /// Ways such a file's name can begin: `Dockerfile.` for
    /// `Dockerfile.dev`.
    pub prefixes: Vec<String>,
    /// Programs a `#!` line can name.
    pub interpreters: Vec<String>,
    /// What a vim or emacs modeline can call the language, in lower
    /// case. The pack's name unless it says otherwise.
    pub modes: Vec<String>,
    /// Ways the first line of such a file can begin.
    pub first_line: Vec<String>,
    /// Other names text can call the language by, in lower case: what
    /// a Markdown fence or an injection names it (`c++` for C++).
    pub aliases: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueriesFile {
    highlights: Option<Vec<String>>,
    injections: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    folds: Option<Vec<String>>,
    locals: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackFile {
    name: String,
    title: Option<String>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    queries: QueriesFile,
    #[serde(default)]
    detect: DetectFile,
    #[serde(default)]
    comment: CommentFile,
    #[serde(default)]
    indent: IndentFile,
    #[serde(default)]
    types: TypesFile,
    #[serde(default)]
    lsp: LspFile,
    #[serde(default)]
    project: Vec<ProjectKind>,
    #[serde(default)]
    tests: TestsFile,
    grammar: Option<GrammarFile>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TestsFile {
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    folders: Vec<String>,
}

impl TestsFile {
    /// What it says, if every name in it can be matched against a
    /// file's path.
    fn checked(self) -> Result<Tests, String> {
        for name in &self.files {
            if name.is_empty() {
                return Err("tests: a file's name is empty".to_string());
            }
            if name.contains('/') {
                return Err(format!(
                    "tests: {name:?} is a file's name, which has no `/` in it"
                ));
            }
        }
        for folders in &self.folders {
            let names = folders
                .split('/')
                .all(|name| !name.is_empty() && name != "." && name != ".." && !name.contains('*'));
            if !names {
                return Err(format!(
                    "tests: {folders:?} is not folders' names with `/` between"
                ));
            }
        }
        Ok(Tests {
            files: self.files,
            folders: self.folders,
        })
    }
}

/// Whether `name` is what `pattern` says, `*` in it standing for any
/// run of characters, none included.
fn matches(pattern: &str, name: &str) -> bool {
    let mut pieces = pattern.split('*');
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let Some((last, middle)) = pieces.split_last() else {
        // No `*`: the whole of it.
        return rest.is_empty();
    };
    for piece in middle {
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct LspFile {
    language_id: Option<String>,
    #[serde(default)]
    servers: Vec<ServerFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerFile {
    name: String,
    command: Vec<String>,
    #[serde(default)]
    root_markers: Vec<String>,
    install: Option<String>,
    provide: Option<Provide>,
    settings: Option<serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TypesFile {
    #[serde(default)]
    known: Vec<String>,
    #[serde(default)]
    declare: Vec<DeclareFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclareFile {
    identifier: String,
    description: Option<String>,
    extensions: Vec<String>,
    conforms: Option<Vec<String>>,
}

/// The beginning of every type drift declares: only names under its own
/// are its to make up.
pub const OWN_TYPES: &str = "com.brettbergin.drift.";

/// Whether `identifier` is shaped as a type's name is: lower-case
/// letters, digits, and hyphens, in parts with dots between them.
fn is_type_identifier(identifier: &str) -> bool {
    identifier.contains('.')
        && identifier.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetectFile {
    #[serde(default)]
    extensions: Vec<String>,
    #[serde(default)]
    filenames: Vec<String>,
    #[serde(default)]
    prefixes: Vec<String>,
    #[serde(default)]
    interpreters: Vec<String>,
    modes: Option<Vec<String>>,
    #[serde(default)]
    first_line: Vec<String>,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentFile {
    line: Option<String>,
    block: Option<(String, String)>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndentFile {
    #[serde(default)]
    after: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrammarFile {
    source: String,
    rev: String,
    #[serde(default)]
    path: String,
    symbol: Option<String>,
}

impl Pack {
    /// Whether the file at `path`, from a folder's root with `/`
    /// between its parts, is one of the language's tests.
    #[must_use]
    pub fn is_test(&self, path: &str) -> bool {
        let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        let Some((name, folders)) = parts.split_last() else {
            return false;
        };
        self.tests
            .files
            .iter()
            .any(|pattern| matches(pattern, name))
            || self.tests.folders.iter().any(|run| {
                let run: Vec<&str> = run.split('/').collect();
                folders
                    .windows(run.len())
                    .any(|these| these == run.as_slice())
            })
    }

    /// Every name text can call the language by, each once: its own,
    /// then its aliases, its modes, its extensions, and the programs a
    /// `#!` line can run it with.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        let detect = &self.detect;
        let mut names: Vec<String> = Vec::new();
        let all = std::iter::once(&self.name)
            .chain(&detect.aliases)
            .chain(&detect.modes)
            .chain(&detect.extensions)
            .chain(&detect.interpreters);
        for name in all {
            let name = name.to_lowercase();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The pack `text` (a `language.toml`) describes, in `root`.
    fn parse(text: &str, root: &Path) -> Result<Self, String> {
        let file: PackFile = toml::from_str(text).map_err(|error| {
            // One line: where, and what.
            error.message().to_string()
        })?;
        let lower = |list: Vec<String>| -> Vec<String> {
            list.into_iter().map(|item| item.to_lowercase()).collect()
        };
        let title = file.title.unwrap_or_else(|| file.name.clone());
        let extensions = lower(file.detect.extensions);
        // What macOS calls the pack's files. A list the bundle is built
        // from: a name that is not a type's would be refused by macOS
        // with no word of why, so it is refused here.
        let named = file
            .types
            .known
            .iter()
            .chain(
                file.types
                    .declare
                    .iter()
                    .map(|declared| &declared.identifier),
            )
            .chain(
                file.types
                    .declare
                    .iter()
                    .flat_map(|declared| declared.conforms.iter().flatten()),
            );
        for identifier in named {
            if !is_type_identifier(identifier) {
                return Err(format!(
                    "types: {identifier:?} is not a type's name (lower case, in parts with dots between)"
                ));
            }
        }
        let mut declare = Vec::new();
        for declared in file.types.declare {
            if !declared.identifier.starts_with(OWN_TYPES) {
                return Err(format!(
                    "types: {} is not drift's to declare; a declared type starts with {OWN_TYPES}",
                    declared.identifier
                ));
            }
            let of_type = lower(declared.extensions);
            if of_type.is_empty() {
                return Err(format!(
                    "types: {} is declared for no extension",
                    declared.identifier
                ));
            }
            if let Some(stray) = of_type
                .iter()
                .find(|extension| !extensions.contains(extension))
            {
                return Err(format!(
                    "types: {} is declared for .{stray}, which is not one of the pack's extensions",
                    declared.identifier
                ));
            }
            declare.push(TypeDeclaration {
                identifier: declared.identifier,
                description: declared
                    .description
                    .unwrap_or_else(|| format!("{title} source")),
                extensions: of_type,
                conforms: declared
                    .conforms
                    .unwrap_or_else(|| vec!["public.source-code".to_string()]),
            });
        }
        let types = Types {
            known: file.types.known,
            declare,
        };
        // The servers it names. One that could not be started, or told
        // from another, is a mistake to hear of now and not when a file
        // is opened.
        let language_id = file.lsp.language_id.unwrap_or_else(|| file.name.clone());
        if language_id.trim().is_empty() {
            return Err("lsp: language_id is empty".to_string());
        }
        let mut servers: Vec<Server> = Vec::new();
        for server in file.lsp.servers {
            if server.name.trim().is_empty() {
                return Err("lsp: a server has no name".to_string());
            }
            if server
                .command
                .first()
                .is_none_or(|program| program.trim().is_empty())
            {
                return Err(format!("lsp: {} has no program to run", server.name));
            }
            for marker in &server.root_markers {
                if marker.trim().is_empty()
                    || Path::new(marker).file_name() != Some(std::ffi::OsStr::new(marker))
                {
                    return Err(format!(
                        "lsp: {} needs a file name for each root marker",
                        server.name
                    ));
                }
            }
            if server
                .install
                .as_ref()
                .is_some_and(|install| install.trim().is_empty())
            {
                return Err(format!(
                    "lsp: {} says how to get it and says nothing",
                    server.name
                ));
            }
            if let Some(problem) = server
                .provide
                .as_ref()
                .and_then(|provide| provide.problem(&server.name))
            {
                return Err(problem);
            }
            if servers.iter().any(|other| other.name == server.name) {
                return Err(format!("lsp: {} is named twice", server.name));
            }
            servers.push(Server {
                name: server.name,
                command: server.command,
                root_markers: server.root_markers,
                install: server.install,
                provide: server.provide,
                settings: server.settings.unwrap_or_default(),
            });
        }
        let lsp = Lsp {
            language_id,
            servers,
        };
        if let Some(problem) = file.project.iter().find_map(ProjectKind::problem) {
            return Err(problem);
        }
        let tests = file.tests.checked()?;
        Ok(Self {
            title,
            hidden: file.hidden,
            queries: Queries {
                highlights: file
                    .queries
                    .highlights
                    .unwrap_or_else(|| vec!["highlights.scm".to_string()]),
                injections: file
                    .queries
                    .injections
                    .unwrap_or_else(|| vec!["injections.scm".to_string()]),
                tags: file
                    .queries
                    .tags
                    .unwrap_or_else(|| vec!["tags.scm".to_string()]),
                folds: file
                    .queries
                    .folds
                    .unwrap_or_else(|| vec!["folds.scm".to_string()]),
                locals: file
                    .queries
                    .locals
                    .unwrap_or_else(|| vec!["locals.scm".to_string()]),
            },
            detect: Detect {
                extensions,
                filenames: file.detect.filenames,
                prefixes: file.detect.prefixes,
                interpreters: file.detect.interpreters,
                modes: lower(file.detect.modes.unwrap_or_else(|| vec![file.name.clone()])),
                first_line: file.detect.first_line,
                aliases: lower(file.detect.aliases),
            },
            comment: Comment {
                line: file.comment.line,
                block: file.comment.block,
            },
            indent: Indent {
                after: file.indent.after,
            },
            types,
            lsp,
            projects: file.project,
            tests,
            grammar: file.grammar.map(|grammar| Grammar {
                symbol: grammar
                    .symbol
                    .unwrap_or_else(|| format!("tree_sitter_{}", file.name)),
                source: grammar.source,
                rev: grammar.rev,
                path: grammar.path,
            }),
            name: file.name,
            root: root.to_path_buf(),
        })
    }
}

/// Every pack there is.
#[derive(Clone, Debug, Default)]
pub struct Packs {
    /// By name.
    packs: Vec<Pack>,
    /// Where the built grammars are: `<name>.dylib`, or `.so`.
    grammars: PathBuf,
}

impl Packs {
    /// The packs in the folder `packs`, whose grammars were built into
    /// `grammars`, and what was wrong with any that could not be read.
    /// A folder that is not there holds no packs.
    #[must_use]
    pub fn load(packs: &Path, grammars: &Path) -> (Self, Vec<String>) {
        let mut found = Vec::new();
        let mut problems = Vec::new();
        let mut folders: Vec<PathBuf> = fs::read_dir(packs)
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        folders.sort();
        for folder in folders {
            let Some(name) = folder.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Ok(text) = fs::read_to_string(folder.join("language.toml")) else {
                continue;
            };
            match Pack::parse(&text, &folder) {
                Ok(pack) if pack.name == name => found.push(pack),
                Ok(pack) => problems.push(format!(
                    "{name}/language.toml: the pack in a folder is named for the folder, not \"{}\"",
                    pack.name
                )),
                Err(why) => problems.push(format!("{name}/language.toml: {why}")),
            }
        }
        (
            Self {
                packs: found,
                grammars: grammars.to_path_buf(),
            },
            problems,
        )
    }

    /// The pack called `name`.
    #[must_use]
    pub fn pack(&self, name: &str) -> Option<&Pack> {
        self.packs
            .binary_search_by(|pack| pack.name.as_str().cmp(name))
            .ok()
            .map(|index| &self.packs[index])
    }

    /// Every pack's name, in order.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.packs.iter().map(|pack| pack.name.as_str()).collect()
    }

    /// Every type the packs name, the ones macOS has and the ones they
    /// declare, in order and each once: what drift offers to preview.
    /// macOS offers a file only to whoever names its type exactly, so
    /// this is the whole of what drift is offered.
    #[must_use]
    pub fn type_identifiers(&self) -> Vec<String> {
        let mut identifiers: Vec<String> = self
            .packs
            .iter()
            .flat_map(|pack| {
                pack.types.known.iter().cloned().chain(
                    pack.types
                        .declare
                        .iter()
                        .map(|declared| declared.identifier.clone()),
                )
            })
            .collect();
        identifiers.sort();
        identifiers.dedup();
        identifiers
    }

    /// Every type the packs declare, in order of identifier. Of two
    /// packs that declare the same one, the first by name has it.
    #[must_use]
    pub fn type_declarations(&self) -> Vec<TypeDeclaration> {
        let mut declared: Vec<TypeDeclaration> = self
            .packs
            .iter()
            .flat_map(|pack| pack.types.declare.iter().cloned())
            .collect();
        declared.sort_by(|a, b| a.identifier.cmp(&b.identifier));
        declared.dedup_by(|later, first| later.identifier == first.identifier);
        declared
    }

    /// Every pack, by name.
    #[must_use]
    pub fn all(&self) -> &[Pack] {
        &self.packs
    }

    /// The packs a person can choose from: every one that is not hidden.
    #[must_use]
    pub fn offered(&self) -> Vec<&Pack> {
        self.packs.iter().filter(|pack| !pack.hidden).collect()
    }

    /// Where the built grammar of `pack` is.
    #[must_use]
    pub fn grammar_file(&self, pack: &Pack) -> PathBuf {
        let extension = if cfg!(windows) {
            "dll"
        } else if cfg!(target_os = "macos") {
            "dylib"
        } else {
            "so"
        };
        self.grammars.join(format!("{}.{extension}", pack.name))
    }

    /// The pack text calls `name` (a Markdown fence, an injection), in
    /// any case: one of that name, then one that has it as an alias, a
    /// modeline's name, an extension, and last a program a `#!` line
    /// runs. A code block marked `py` is Python; one marked `cpp`, C++.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&Pack> {
        let name = name.trim().to_lowercase();
        if name.is_empty() {
            return None;
        }
        let has = |list: &[String]| list.iter().any(|known| known.to_lowercase() == name);
        self.pack(&name)
            .or_else(|| self.find(|detect| has(&detect.aliases)))
            .or_else(|| self.find(|detect| has(&detect.modes)))
            .or_else(|| self.find(|detect| has(&detect.extensions)))
            .or_else(|| self.find(|detect| has(&detect.interpreters)))
    }

    /// The language of a file at `path` that begins with `start`.
    ///
    /// Its name says most: a whole name a pack lists, then how the name
    /// begins, then its extension. Failing those, how the text begins: a
    /// `#!` line, a vim or
    /// emacs modeline in its first lines, or a beginning a pack lists.
    #[must_use]
    pub fn detect(&self, path: Option<&Path>, start: &str) -> Option<&Pack> {
        let name = path
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str());
        if let Some(name) = name {
            if let Some(pack) =
                self.find(|detect| detect.filenames.iter().any(|known| known == name))
            {
                return Some(pack);
            }
            if let Some(pack) = self.find(|detect| {
                detect
                    .prefixes
                    .iter()
                    .any(|known| !known.is_empty() && name.starts_with(known.as_str()))
            }) {
                return Some(pack);
            }
            // Every extension the name has, longest first: `a.d.ts` is
            // `d.ts` before it is `ts`. A name that only starts with a
            // dot has none.
            let lower = name.to_lowercase();
            let mut rest = lower.trim_start_matches('.');
            while let Some((_, extension)) = rest.split_once('.') {
                if let Some(pack) =
                    self.find(|detect| detect.extensions.iter().any(|known| known == extension))
                {
                    return Some(pack);
                }
                rest = extension;
            }
        }

        let first = start.lines().next().unwrap_or("");
        if let Some(program) = interpreter(first) {
            // `python3.12` is python3, and failing that python.
            let bare = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
            let exact =
                self.find(|detect| detect.interpreters.iter().any(|known| known == program));
            if let Some(pack) = exact.or_else(|| {
                self.find(|detect| detect.interpreters.iter().any(|known| known == bare))
            }) {
                return Some(pack);
            }
        }
        if let Some(mode) = start.lines().take(5).find_map(modeline)
            && let Some(pack) = self.find(|detect| detect.modes.contains(&mode))
        {
            return Some(pack);
        }
        self.find(|detect| {
            detect
                .first_line
                .iter()
                .any(|known| !known.is_empty() && first.starts_with(known.as_str()))
        })
    }

    /// The language of the file at `path`, going by its name, and
    /// for a name with no extension that no pack knows (a script:
    /// `bin/deploy`) by how it begins, which `start` is asked for (see
    /// [`read_start`]). A name with an extension no pack knows is not
    /// looked into, so a folder of such files is not read for this.
    pub fn detect_file(
        &self,
        path: &Path,
        start: impl FnOnce() -> Option<String>,
    ) -> Option<&Pack> {
        if let Some(pack) = self.detect(Some(path), "") {
            return Some(pack);
        }
        let name = path.file_name()?.to_str()?;
        if name.trim_start_matches('.').contains('.') {
            return None;
        }
        self.detect(Some(path), &start()?)
    }

    fn find(&self, matches: impl Fn(&Detect) -> bool) -> Option<&Pack> {
        self.packs.iter().find(|pack| matches(&pack.detect))
    }
}

/// How much of a file's start tells its language.
pub const START_BYTES: usize = 512;

/// The first [`START_BYTES`] of the file at `path`, as text, for
/// [`Packs::detect_file`]. None if it cannot be read.
#[must_use]
pub fn read_start(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(START_BYTES);
    fs::File::open(path)
        .ok()?
        .take(START_BYTES as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The program a `#!` line runs: the name of what it names, or of what
/// `env` is asked to find.
fn interpreter(line: &str) -> Option<&str> {
    fn name(word: &str) -> &str {
        word.rsplit('/').next().unwrap_or(word)
    }
    let mut words = line.strip_prefix("#!")?.split_whitespace();
    let program = name(words.next()?);
    if program != "env" {
        return Some(program);
    }
    // Past env's own options and any VAR=value.
    words
        .find(|word| !word.starts_with('-') && !word.contains('='))
        .map(name)
}

/// The language a vim or emacs modeline on `line` names, in lower case.
fn modeline(line: &str) -> Option<String> {
    // emacs: -*- python -*-, or -*- coding: utf-8; mode: python -*-
    if let Some((_, rest)) = line.split_once("-*-")
        && let Some((inside, _)) = rest.split_once("-*-")
    {
        if !inside.contains(':') {
            return Some(inside.trim().to_lowercase());
        }
        for setting in inside.split(';') {
            if let Some((key, value)) = setting.split_once(':')
                && key.trim().eq_ignore_ascii_case("mode")
            {
                return Some(value.trim().to_lowercase());
            }
        }
    }
    // vim: "vim: set ft=python:" or "vi: filetype=python sw=4"
    let after = ["vim:", "vi:", "ex:"]
        .iter()
        .find_map(|marker| line.split_once(marker).map(|(_, after)| after))?;
    after
        .split(|c: char| c.is_whitespace() || c == ':')
        .find_map(|setting| {
            setting
                .strip_prefix("ft=")
                .or_else(|| setting.strip_prefix("filetype="))
        })
        .map(str::to_lowercase)
}
