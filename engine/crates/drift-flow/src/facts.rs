//! What a catalog finds in one file: its functions, its calls, and the
//! places that are sources and sinks.

use std::cell::OnceCell;
use std::cmp::Reverse;
use std::ops::Range;
use std::sync::Arc;

use drift_rope::Rope;
use drift_syntax::{Language, Pattern, Syntax};
use serde::{Deserialize, Serialize};

use crate::effects::{self, Doors, EffectSite, Loaded, Marked, Mention, Use, Written};
use crate::layout::{self, Layout, Space, SpaceKind};
use crate::link::{self, Statements};
use crate::own;
use crate::{Catalog, Defined, Rule, names};

/// Where something is in a file. Lines count from 0, and columns are in
/// UTF-16 units, as an editor counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The line it starts on.
    pub line: u32,
    /// The column it starts at.
    pub column: u32,
    /// The line it ends on.
    pub end_line: u32,
    /// The column it ends before.
    pub end_column: u32,
}

/// A function.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Function {
    /// Its name. Empty if it has none.
    pub name: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// Where its name is, or all of it if it has no name.
    pub at: Place,
    /// Whether its name is bound where it is written, as a statement
    /// is (`def`, `function f()`, `const f = () => ...`): written
    /// inside another function, it is that function's own, and is
    /// called by its name only from inside it. The catalog's
    /// `@local` says which are.
    pub local: bool,
}

/// A call.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    /// What is called, as it is written: `db.execute`. Of something
    /// very long, its end.
    pub callee: String,
    /// All of the call, as bytes of the file.
    pub bytes: Range<usize>,
    /// What it is handed, brackets and all, as bytes of the file: what
    /// follows what is called.
    pub arguments: Range<usize>,
    /// Where what is called is.
    pub at: Place,
    /// Whether it is taken to be a method of the language's own: one
    /// called on a value written in place (`", ".join(x)`), or one the
    /// catalog says the language's own values have, called on
    /// something (`parts.join(",")`). Its name says nothing of which
    /// of the folder's functions it is.
    pub builtin: bool,
}

/// A name a file takes from another, or from a library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Import {
    /// What the file calls it: `run`, `db`, `pkg.db`.
    pub local: String,
    /// The module it is from, as written: `pkg.db`, `.db`, `./db`.
    pub module: String,
    /// The name it has there. None if it is the module itself.
    pub name: Option<String>,
}

/// A place that is a source or a sink.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    /// The name of the rule that makes it one.
    pub rule: String,
    /// That rule's kind.
    pub kind: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// Where it is: what a query found, or what is called if a name
    /// found it.
    pub at: Place,
    /// The line it starts on, to show: without the space the line
    /// starts with, and cut short if it is long.
    pub text: String,
    /// How much space was taken from the start of the line to show
    /// it, in UTF-16 units: where `text` starts on the line.
    pub indent: u32,
    /// The function a call has to be to for this to be one, if the
    /// rule is tied to one ([`crate::Rule::defined`]). A look keeps the
    /// place only where the call is worked out to be to it.
    pub defined: Option<Defined>,
    /// For a source: the names in its function that its data is put
    /// in after it, roughly worked out (`crate::link`). None where
    /// that was not worked out: a sink in its function is then taken
    /// to be reached by it.
    pub carried: Option<Vec<String>>,
    /// For a sink: what it is handed, as bytes of the file, and the
    /// names written there. None where that was not worked out.
    pub handed: Option<(Range<usize>, Vec<String>)>,
    /// For a sink that is a call: whether what it is handed is
    /// written out in full (`execute("PRAGMA user_version = 1;")`), so
    /// that nothing a program is sent can be in it. Only the one thing
    /// its rule says is the dangerous one is looked at, if it says
    /// ([`crate::Rule::argument`]). No path ends at one that is.
    pub fixed: bool,
    /// For a mark of a family the packs once listed (`cipher`), made
    /// now of a call that carries the family's capability
    /// (`crate::families`): whether it holds, and the other names it
    /// was known by. None for every other place. Never kept.
    #[serde(default, skip)]
    pub derived: Option<Derived>,
}

/// What a mark made of a capability's call says beside a mark's place
/// (`crate::families`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Derived {
    /// The capability the call carries: `encryption`.
    pub capability: String,
    /// Whether it holds, and so may block ([`crate::EffectSite::holds`]).
    pub holds: bool,
    /// The other rules of its family and language that the packs once
    /// listed (Ruby's cipher was three): a break of it is known by each
    /// of them too, so that what was accepted under any still is.
    pub also: Vec<String>,
}

/// What a catalog finds in one file. Everything is in the order of the
/// file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    /// Its functions.
    pub functions: Vec<Function>,
    /// Its calls.
    pub calls: Vec<Call>,
    /// What it imports.
    pub imports: Vec<Import>,
    /// The places data comes in.
    pub sources: Vec<Site>,
    /// The places it must not reach.
    pub sinks: Vec<Site>,
    /// The places marked as being for something: a check, a
    /// sanitizer. What a folder's requirements say a path is to pass.
    pub marks: Vec<Site>,
    /// The places that have an effect: a call of one of the runtime's
    /// doors, or a mention of one (`crate::effects`).
    #[serde(default)]
    pub effects: Vec<EffectSite>,
    /// The places a door is named and not called, or may be hidden
    /// (`crate::Mention`): kept apart from `effects`, so that no
    /// summary, package or lock is made of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<Mention>,
    /// The files and modules it takes in by a call of the runtime's
    /// table handed a name or a path written out, or by an import
    /// that gives what it takes in no name (`crate::Loaded`): read
    /// only to tell what the folder's own code reaches
    /// (`crate::left_reach`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loads: Vec<Loaded>,
    /// Where its names are (`crate::Layout`): what a call into
    /// another file is worked out from. Not written out, like the
    /// text: it is kept with the scan.
    #[serde(skip)]
    pub layout: Arc<Layout>,
    /// The file's text, if it has a function or a call: what is
    /// handed on at each step of a path is read from it
    /// (`crate::link`). Empty where there is none, or it was not kept:
    /// every step through the file is then taken to hand on what it
    /// has. Not written out where the rest is kept
    /// ([`crate::Lasting`]): it is the file's own text, put back as
    /// the file is read.
    #[serde(skip)]
    pub text: Arc<str>,
    /// What its literals write of the constants of algorithms and wire
    /// protocols: what a package's evidence is made of
    /// (`crate::Constants::evidence`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<crate::Hit>,
}

/// The most of what is called that is kept, in bytes, and the most of
/// a line that is shown, in characters.
const MOST_CALLEE_BYTES: usize = 200;
const MOST_SHOWN: usize = 160;

/// The query that finds functions, and which of its captures is all of
/// a function and which its name.
struct Functions {
    pattern: Pattern,
    function: usize,
    name: Option<usize>,
    local: Option<usize>,
}

/// The query that finds calls, and which of its captures is all of a
/// call and which what is called. A call captured as `@macro` too is
/// a macro's: it is kept apart from the calls ([`Scanned::macros`]),
/// with the `!` that follows what is called (`println!`).
struct Calls {
    pattern: Pattern,
    call: usize,
    callee: usize,
    mark: Option<usize>,
}

/// The query that finds imports, and which of its captures is the
/// module, the name taken from it, and the name it is known by.
struct Imports {
    pattern: Pattern,
    /// None for a catalog that only says what is taken in (Rust's:
    /// its names are told by its paths, `crate::rust_names`).
    module: Option<usize>,
    name: Option<usize>,
    local: Option<usize>,
    /// Captured where a module given no name is known by the last
    /// part of its path (Go's `import "net/http"`).
    path: Option<usize>,
    /// Captured, with no `@module`, where a module is taken in and
    /// given no name the file can call it by: `from m import *`,
    /// `import "./m"`, `export * from "./m"`, Rust's `mod m;`. It
    /// binds nothing, and is kept as what the file takes in
    /// ([`Facts::loads`]).
    loaded: Option<usize>,
    /// The same, where what is written is a file's path: Rust's
    /// `#[path = "m.rs"]` and `include!("m.rs")`.
    loaded_path: Option<usize>,
}

/// The query that finds what functions are written in, and which of
/// its captures is all of one, its name, what it is, and the package
/// a file says it is of.
struct Spaces {
    pattern: Pattern,
    space: Option<usize>,
    name: Option<usize>,
    kinds: [(Option<usize>, SpaceKind); 3],
    package: Option<usize>,
}

/// The query that finds what may be a mention of a door, and which of
/// its captures is a mention and which what holds none.
struct Uses {
    pattern: Pattern,
    used: usize,
    skip: Option<usize>,
    /// What says a name written there is only a type (`@typed`), only
    /// asked about (`@tested`), a type made (`@made`), or the first
    /// thing a call that looks a name up is handed (`@looked`).
    typed: Option<usize>,
    tested: Option<usize>,
    made: Option<usize>,
    looked: Option<usize>,
}

/// A rule, ready: its query read, and which of the query's captures is
/// the place.
struct Finder {
    rule: Rule,
    query: Option<(Pattern, usize)>,
    /// What its query's places are kept by in [`Scanned::matched`]:
    /// what it captures and the query itself. None if it has none.
    key: Option<String>,
}

/// What a file's tree says, before any rule's names are judged: its
/// functions, calls and imports, and the places each rule's query
/// found. A catalog's rules are judged over it ([`Reader::judge`])
/// without the file being parsed again, so that a rule changed or
/// added by its names reads no file through.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scanned {
    /// Its functions.
    pub functions: Vec<Function>,
    /// Its calls.
    pub calls: Vec<Call>,
    /// What it imports.
    pub imports: Vec<Import>,
    /// For each rule's query, by what it captures and the query
    /// (`source\0(...)`), the bytes of each place it captured, in the
    /// order they were found.
    pub matched: std::collections::BTreeMap<String, Vec<Range<usize>>>,
    /// The chains of names that may be mentions of a door whose
    /// mention is its effect (`os.environ`), by the doors the scan
    /// was made with.
    #[serde(default)]
    pub uses: Vec<Use>,
    /// Its calls of macros, what is called written with its `!`
    /// (`println!`). They are no calls of functions, so they are kept
    /// apart from `calls` and no path goes through one: only a door
    /// can be one (`crate::effects`).
    #[serde(default)]
    pub macros: Vec<Call>,
    /// Where its names are: its spaces, its package, what it says of
    /// its names and what its calls are sent to (`crate::Layout`).
    #[serde(default)]
    pub layout: Layout,
    /// The modules and files it takes in by an import that gives
    /// them no name, or declares (`@loaded` and `@loaded.path` of the
    /// catalog's `imports`): [`Facts::loads`] is these and what its
    /// calls take in.
    #[serde(default)]
    pub loads: Vec<Loaded>,
    /// What its literals write of the constants of algorithms and wire
    /// protocols (`crate::Constants::matched`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<crate::Hit>,
}

/// A file's text as it is judged: all of it, and as a rope, made only
/// if a place has to be found in it.
struct Text<'a> {
    whole: &'a str,
    given: Option<&'a Rope>,
    made: OnceCell<Rope>,
}

impl Text<'_> {
    fn rope(&self) -> &Rope {
        match self.given {
            Some(rope) => rope,
            None => self.made.get_or_init(|| Rope::from(self.whole)),
        }
    }
}

/// A catalog made ready to read files of one language.
pub struct Reader {
    functions: Option<Functions>,
    calls: Option<Calls>,
    imports: Option<Imports>,
    uses: Option<Uses>,
    spaces: Option<Spaces>,
    /// Whether the language is Rust, whose files say what a path
    /// starts with by their `use`s, and Ruby, whose modules say that
    /// their functions are their own.
    rust: bool,
    ruby: bool,
    javascript: bool,
    python: bool,
    doors: Doors,
    builtins: Vec<String>,
    sources: Vec<Finder>,
    sinks: Vec<Finder>,
    marks: Vec<Finder>,
    /// The kinds of node, by number, of the language's integers and of
    /// its strings: where constants are looked for. Empty: nowhere.
    literals: (Vec<u16>, Vec<u16>),
    /// The constants of algorithms and wire protocols looked for among
    /// them (`packs/constants.toml`).
    constants: Arc<crate::Constants>,
}

/// The numbers of the named kinds of node of `language` called by one
/// of `names`, and what was wrong: a name the grammar has no node of.
fn kinds(language: &Language, names: &[String], problems: &mut Vec<String>) -> Vec<u16> {
    let grammar = language.grammar();
    let mut found = Vec::new();
    for name in names {
        let ids: Vec<u16> = (0..grammar.node_kind_count())
            .filter_map(|id| u16::try_from(id).ok())
            .filter(|id| {
                grammar.node_kind_is_named(*id) && grammar.node_kind_for_id(*id) == Some(name)
            })
            .collect();
        if ids.is_empty() {
            problems.push(format!("literals: the grammar has no node called {name}"));
        }
        found.extend(ids);
    }
    found
}

/// Whether `written`, the start of a call's callee, is a value written
/// in place: a string, with or without a prefix (`f"`, `b'`), a
/// template, a list, a dict or an object, a number.
fn written_in_place(written: &str) -> bool {
    let prefix = written
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .count();
    let after = &written[prefix..];
    match after.chars().next() {
        Some('"' | '\'' | '`') => prefix <= 2,
        Some('[' | '{') => prefix == 0,
        Some(first) => prefix == 0 && first.is_ascii_digit(),
        None => false,
    }
}

/// Whether a call of `callee` is of a method of the language's own:
/// see `Call::builtin`. A bare name (`join(x)`) is not.
fn builtin(callee: &str, builtins: &[String]) -> bool {
    let callee = callee.trim();
    let Some(dot) = callee.rfind('.') else {
        return false;
    };
    let name = callee[dot + 1..].trim();
    let on = callee[..dot].trim_end_matches(['?', '!']).trim();
    !on.is_empty() && (written_in_place(on) || builtins.iter().any(|builtin| builtin == name))
}

/// `source` read as a query that captures each of `needed`. What is
/// wrong, if it cannot be read or captures less.
fn pattern(
    language: &Language,
    source: &str,
    needed: &[&str],
) -> Result<(Pattern, Vec<usize>), String> {
    let pattern = language.pattern(source)?;
    let captures = needed
        .iter()
        .map(|name| {
            pattern
                .capture(name)
                .ok_or_else(|| format!("nothing is captured as @{name}"))
        })
        .collect::<Result<Vec<usize>, String>>()?;
    Ok((pattern, captures))
}

/// `rules`, which are sources or sinks (`what` says which, and is what
/// a rule's query captures a place as), made ready. A rule whose query
/// is wrong is left out, and `problems` says why.
fn finders(
    language: &Language,
    what: &str,
    rules: &[Rule],
    problems: &mut Vec<String>,
) -> Vec<Finder> {
    let mut finders = Vec::new();
    for rule in rules {
        let query = match &rule.query {
            None => None,
            Some(source) => match pattern(language, source, &[what]) {
                Ok((pattern, captures)) => Some((pattern, captures[0])),
                Err(why) => {
                    problems.push(format!("the {what} \"{}\": {why}", rule.name));
                    continue;
                }
            },
        };
        finders.push(Finder {
            rule: rule.clone(),
            key: rule
                .query
                .as_ref()
                .map(|source| format!("{what}\0{source}")),
            query,
        });
    }
    finders
}

/// Where `bytes` of `text` are, as an editor counts.
fn place(text: &Rope, bytes: &Range<usize>) -> Place {
    let at = |offset: usize| {
        let offset = offset.min(text.len_bytes());
        let line = text.byte_to_line(offset);
        let column = text.byte_to_utf16(offset) - text.byte_to_utf16(text.line_to_byte(line));
        (
            u32::try_from(line).unwrap_or(u32::MAX),
            u32::try_from(column).unwrap_or(u32::MAX),
        )
    };
    let ((line, column), (end_line, end_column)) = (at(bytes.start), at(bytes.end));
    Place {
        line,
        column,
        end_line,
        end_column,
    }
}

/// A line of a file made fit to show beside a step of a path:
/// without the space it starts and ends with, and cut short, with a
/// mark that it was, if it is long.
#[must_use]
pub fn shown(line: &str) -> String {
    let trimmed = line.trim();
    if trimmed.chars().count() <= MOST_SHOWN {
        return trimmed.to_string();
    }
    let mut cut: String = trimmed.chars().take(MOST_SHOWN - 1).collect();
    cut.push('\u{2026}');
    cut
}

/// How much space [`shown`] takes from the start of `line`, in UTF-16
/// units: where what it shows starts on the line.
#[must_use]
pub fn indent(line: &str) -> u32 {
    let space = &line[..line.len() - line.trim_start().len()];
    u32::try_from(space.encode_utf16().count()).unwrap_or(u32::MAX)
}

/// Line `line` of `text`, to show.
fn line_shown(text: &Rope, line: u32) -> String {
    shown(&text.slice_to_string(text.line_range(line as usize)))
}

/// How much space is taken from line `line` of `text` to show it.
fn line_indent(text: &Rope, line: u32) -> u32 {
    indent(&text.slice_to_string(text.line_range(line as usize)))
}

impl Reader {
    /// `catalog` made ready for `language`, and what was wrong with any
    /// of its queries. A rule whose query is wrong is left out; the
    /// rest still find their places.
    #[must_use]
    pub fn new(language: &Language, catalog: &Catalog) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let functions = catalog.functions.as_deref().and_then(|source| {
            match pattern(language, source, &["function"]) {
                Ok((pattern, captures)) => {
                    let name = pattern.capture("name");
                    let local = pattern.capture("local");
                    Some(Functions {
                        pattern,
                        function: captures[0],
                        name,
                        local,
                    })
                }
                Err(why) => {
                    problems.push(format!("functions: {why}"));
                    None
                }
            }
        });
        let calls = catalog.calls.as_deref().and_then(|source| {
            match pattern(language, source, &["call", "callee"]) {
                Ok((pattern, captures)) => Some(Calls {
                    mark: pattern.capture("macro"),
                    pattern,
                    call: captures[0],
                    callee: captures[1],
                }),
                Err(why) => {
                    problems.push(format!("calls: {why}"));
                    None
                }
            }
        });
        let imports =
            catalog
                .imports
                .as_deref()
                .and_then(|source| match pattern(language, source, &[]) {
                    Ok((pattern, _))
                        if pattern.capture("module").is_none()
                            && pattern.capture("loaded").is_none()
                            && pattern.capture("loaded.path").is_none() =>
                    {
                        problems.push("imports: nothing is captured as @module".to_string());
                        None
                    }
                    Ok((pattern, _)) => Some(Imports {
                        module: pattern.capture("module"),
                        name: pattern.capture("name"),
                        local: pattern.capture("local"),
                        path: pattern.capture("path"),
                        loaded: pattern.capture("loaded"),
                        loaded_path: pattern.capture("loaded.path"),
                        pattern,
                    }),
                    Err(why) => {
                        problems.push(format!("imports: {why}"));
                        None
                    }
                });
        let spaces =
            catalog
                .spaces
                .as_deref()
                .and_then(|source| match pattern(language, source, &[]) {
                    Ok((pattern, _)) => Some(Spaces {
                        space: pattern.capture("space"),
                        name: pattern.capture("name"),
                        kinds: [
                            (pattern.capture("module"), SpaceKind::Module),
                            (pattern.capture("type"), SpaceKind::Type),
                            (pattern.capture("own"), SpaceKind::Own),
                        ],
                        package: pattern.capture("package"),
                        pattern,
                    }),
                    Err(why) => {
                        problems.push(format!("spaces: {why}"));
                        None
                    }
                });
        let doors = Doors::new(&catalog.effects, &catalog.loaders, &catalog.globals)
            .told_as(language.name());
        // Asked of a file only if there is a door: one may be a door
        // by a mention, and any may be named and not called.
        let uses = catalog
            .uses
            .as_deref()
            .filter(|_| !doors.is_empty())
            .and_then(|source| match pattern(language, source, &["use"]) {
                Ok((pattern, captures)) => Some(Uses {
                    used: captures[0],
                    skip: pattern.capture("skip"),
                    typed: pattern.capture("typed"),
                    tested: pattern.capture("tested"),
                    made: pattern.capture("made"),
                    looked: pattern.capture("looked"),
                    pattern,
                }),
                Err(why) => {
                    problems.push(format!("uses: {why}"));
                    None
                }
            });
        let sources = finders(language, "source", &catalog.sources, &mut problems);
        let sinks = finders(language, "sink", &catalog.sinks, &mut problems);
        let marks = finders(language, "mark", &catalog.marks, &mut problems);
        let literals = catalog.literals.as_ref().map_or_else(
            || (Vec::new(), Vec::new()),
            |literals| {
                (
                    kinds(language, &literals.integers, &mut problems),
                    kinds(language, &literals.strings, &mut problems),
                )
            },
        );
        (
            Self {
                functions,
                calls,
                imports,
                uses,
                spaces,
                rust: language.name() == "rust",
                ruby: language.name() == "ruby",
                javascript: matches!(language.name(), "javascript" | "typescript" | "tsx"),
                python: language.name() == "python",
                doors,
                builtins: catalog.builtins.clone(),
                sources,
                sinks,
                marks,
                literals,
                constants: Arc::default(),
            },
            problems,
        )
    }

    /// This, looking for `constants` among the literals of what it
    /// reads.
    #[must_use]
    pub fn with_constants(mut self, constants: Arc<crate::Constants>) -> Self {
        self.constants = constants;
        self
    }

    /// The literals of the tree `syntax` has, in the order of the text:
    /// each integer and string its catalog's `[literals]` names, and
    /// nothing inside one.
    fn literals(&self, syntax: &Syntax) -> Vec<crate::Literal> {
        let (integers, strings) = &self.literals;
        let Some(tree) = syntax.tree() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut cursor = tree.walk();
        'walk: loop {
            let node = cursor.node();
            let kind = node.kind_id();
            let integer = integers.contains(&kind);
            if integer || strings.contains(&kind) {
                found.push(crate::Literal {
                    integer,
                    bytes: node.byte_range(),
                    line: u32::try_from(node.start_position().row).unwrap_or(u32::MAX),
                });
            } else if cursor.goto_first_child() {
                continue;
            }
            loop {
                if cursor.goto_next_sibling() {
                    continue 'walk;
                }
                if !cursor.goto_parent() {
                    break 'walk;
                }
            }
        }
        found
    }

    /// What the literals of `text`, which `syntax` has parsed, write of
    /// the constants this looks for (`crate::Constants::matched`).
    /// `whole` is all of the text, where the caller has it.
    fn constants_in(&self, syntax: &Syntax, text: &Rope, whole: Option<&str>) -> Vec<crate::Hit> {
        if self.constants.is_empty() || (self.literals.0.is_empty() && self.literals.1.is_empty()) {
            return Vec::new();
        }
        let literals = self.literals(syntax);
        if literals.is_empty() {
            return Vec::new();
        }
        match whole {
            Some(whole) => self.constants.matched(&literals, whole),
            None => self
                .constants
                .matched(&literals, &text.slice_to_string(0..text.len_bytes())),
        }
    }

    /// What the catalog finds in `text`, which `syntax` has parsed.
    #[must_use]
    pub fn read(&self, syntax: &Syntax, text: &Rope) -> Facts {
        let whole = text.slice_to_string(0..text.len_bytes());
        self.judge_parsed(&self.scan_whole(syntax, text, Some(&whole)), &whole, text)
    }

    /// The keys of the queries of this catalog's rules, as
    /// [`Scanned::matched`] has them.
    pub fn queries(&self) -> impl Iterator<Item = &str> {
        self.sources
            .iter()
            .chain(&self.sinks)
            .chain(&self.marks)
            .filter_map(|finder| finder.key.as_deref())
    }

    /// Whether `scanned` has what every one of this catalog's queries
    /// found, so that it can be judged without the file's tree.
    #[must_use]
    pub fn covers(&self, scanned: &Scanned) -> bool {
        self.queries().all(|key| scanned.matched.contains_key(key))
    }

    /// What `text`'s tree, which `syntax` has parsed, says: before the
    /// rules' names are judged.
    #[must_use]
    pub fn scan(&self, syntax: &Syntax, text: &Rope) -> Scanned {
        self.scan_whole(syntax, text, None)
    }

    /// [`Reader::scan`], with `whole` all of the text where the caller
    /// has it as a string already.
    #[must_use]
    pub fn scan_whole(&self, syntax: &Syntax, text: &Rope, whole: Option<&str>) -> Scanned {
        let mut matched = std::collections::BTreeMap::new();
        for finder in self.sources.iter().chain(&self.sinks).chain(&self.marks) {
            let (Some((pattern, capture)), Some(key)) = (&finder.query, &finder.key) else {
                continue;
            };
            if matched.contains_key(key) {
                continue;
            }
            let places: Vec<Range<usize>> = syntax
                .find(pattern, text)
                .into_iter()
                .filter_map(|found| found.get(*capture))
                .collect();
            matched.insert(key.clone(), places);
        }
        let imports = self.imports(syntax, text);
        let (calls, macros) = self.calls(syntax, text);
        let layout = self.layout(syntax, text, &calls, &imports);
        Scanned {
            functions: self.functions(syntax, text),
            calls,
            uses: self.uses(syntax, text, &imports),
            imports,
            matched,
            macros,
            layout,
            loads: self.taken_in(syntax, text),
            constants: self.constants_in(syntax, text, whole),
        }
    }

    /// What the catalog finds in `text`, of which `scanned` is what its
    /// tree says ([`Reader::scan`]): as [`Reader::read`] would find.
    #[must_use]
    pub fn judge(&self, scanned: &Scanned, text: &str) -> Facts {
        self.judge_text(
            scanned,
            &Text {
                whole: text,
                given: None,
                made: OnceCell::new(),
            },
        )
    }

    /// [`Reader::judge`], with `text` a rope already as `rope`.
    #[must_use]
    pub fn judge_parsed(&self, scanned: &Scanned, text: &str, rope: &Rope) -> Facts {
        self.judge_text(
            scanned,
            &Text {
                whole: text,
                given: Some(rope),
                made: OnceCell::new(),
            },
        )
    }

    fn judge_text(&self, scanned: &Scanned, text: &Text<'_>) -> Facts {
        let Scanned {
            functions,
            calls,
            imports,
            matched,
            uses,
            macros,
            layout,
            loads: taken_in,
            constants,
        } = scanned;
        let (functions, calls, imports) = (functions.clone(), calls.clone(), imports.clone());
        let kept = !functions.is_empty() || !calls.is_empty();
        let mut written = if kept {
            text.whole.to_string()
        } else {
            String::new()
        };
        let sites = |finders: &[Finder], sinks: bool, marks: bool| -> Vec<Site> {
            // Each place, and which rule found it: in the order of the
            // file, and of the rules where two find one place.
            let mut found: Vec<(usize, Site)> = Vec::new();
            for (which, finder) in finders.iter().enumerate() {
                let site = |bytes: Range<usize>, at: Place| Site {
                    rule: finder.rule.name.clone(),
                    kind: finder.rule.kind.clone(),
                    bytes,
                    at,
                    text: line_shown(text.rope(), at.line),
                    indent: line_indent(text.rope(), at.line),
                    defined: finder.rule.defined.clone(),
                    carried: None,
                    handed: None,
                    fixed: false,
                    derived: None,
                };
                let mut places: Vec<Site> = Vec::new();
                if let Some(found) = finder.key.as_ref().and_then(|key| matched.get(key)) {
                    for bytes in found {
                        let at = place(text.rope(), bytes);
                        places.push(site(bytes.clone(), at));
                    }
                }
                for call in &calls {
                    let symbols = &finder.rule.symbols;
                    let named = symbols.iter().any(|symbol| names(symbol, &call.callee));
                    // A family is a library's own calls. A name the
                    // file makes itself is not one, and a name it
                    // imports is what it is imported as.
                    let found = if marks {
                        (named
                            && !(!finder.rule.folder
                                && own::made_here(
                                    &call.callee,
                                    call.bytes.start,
                                    &functions,
                                    &imports,
                                    &written,
                                )))
                            || own::imported_as(&call.callee, &imports).is_some_and(|full| {
                                symbols.iter().any(|symbol| names(symbol, &full))
                            })
                    } else {
                        named
                    };
                    if found {
                        places.push(site(call.bytes.clone(), call.at));
                    }
                }
                // What a rule finds twice is one place: as the query
                // found it, if a query did.
                let mut once: Vec<Site> = Vec::new();
                for mut place in places {
                    if once.iter().any(|had| had.bytes == place.bytes) {
                        continue;
                    }
                    if sinks && !finder.rule.builds {
                        Self::handed(&mut place, finder.rule.argument, &calls, text.whole);
                    }
                    once.push(place);
                }
                found.extend(once.into_iter().map(|site| (which, site)));
            }
            found.sort_by_key(|(which, site)| (site.bytes.start, Reverse(site.bytes.end), *which));
            found.into_iter().map(|(_, site)| site).collect()
        };
        let (mut sources, mut sinks) = (
            sites(&self.sources, false, false),
            sites(&self.sinks, true, false),
        );
        let marks = sites(&self.marks, false, true);
        if !kept && (!sources.is_empty() || !sinks.is_empty()) {
            written = text.whole.to_string();
        }
        if !sources.is_empty() || !sinks.is_empty() {
            let statements = Statements::of(&written);
            for source in &mut sources {
                let within = functions
                    .iter()
                    .filter(|function| {
                        function.bytes.start <= source.bytes.start
                            && source.bytes.end <= function.bytes.end
                    })
                    .min_by_key(|function| function.bytes.len())
                    .map_or(0..written.len(), |function| function.bytes.clone());
                source.carried = Some(link::carried(
                    &written,
                    &statements,
                    &within,
                    &source.bytes,
                    true,
                ));
            }
            for sink in &mut sinks {
                if sink.handed.is_none() {
                    sink.handed = Some(link::handed(&written, &statements, &sink.bytes));
                }
            }
        }
        let told = Written {
            functions: &functions,
            imports: &imports,
            text: text.whole,
            said: layout.said.as_ref(),
            layout,
        };
        let shown = |line: u32| {
            (
                line_shown(text.rope(), line),
                line_indent(text.rope(), line),
            )
        };
        let effects = self.doors.sites(
            &calls,
            macros,
            uses,
            &told,
            &|bytes| place(text.rope(), bytes),
            &shown,
        );
        let mentions = self.doors.mentioned(
            &calls,
            uses,
            &told,
            &|bytes| place(text.rope(), bytes),
            &shown,
        );
        let mut loads = self.doors.taken_in(&calls, &told);
        for loaded in taken_in {
            if !loads.contains(loaded) {
                loads.push(loaded.clone());
            }
        }
        Facts {
            functions,
            calls,
            imports,
            sources,
            sinks,
            marks,
            effects,
            mentions,
            loads,
            layout: Arc::new(layout.clone()),
            text: if kept { written.into() } else { Arc::from("") },
            constants: constants.clone(),
        }
    }

    /// Says of `sink`, if it is one of `calls`, whether what it is
    /// handed is written out in full; and where its rule says which
    /// one thing it is handed is the dangerous one (`argument`, from
    /// 0), that that is all it is handed. A call handed nothing says
    /// nothing: what it is called on may be what was put together.
    fn handed(sink: &mut Site, argument: Option<usize>, calls: &[Call], text: &str) {
        let first = calls.partition_point(|call| call.bytes.start < sink.bytes.start);
        let Some(call) = calls[first..]
            .iter()
            .take_while(|call| call.bytes.start == sink.bytes.start)
            .find(|call| call.bytes == sink.bytes)
        else {
            return;
        };
        let written = text[call.arguments.clone()].to_string();
        let (pieces, apart) = link::pieces(&written);
        if pieces.is_empty() {
            return;
        }
        // Counting says which it is only if nothing up to it is handed
        // by a name, or spread out.
        let one = argument.filter(|_| apart).and_then(|argument| {
            let piece = pieces.get(argument)?;
            let counted = pieces[..=argument]
                .iter()
                .all(|piece| !link::placed(&written[piece.clone()]));
            counted.then(|| piece.clone())
        });
        match one {
            Some(piece) => {
                let dangerous = &written[piece.clone()];
                sink.fixed = link::fixed(dangerous);
                let from = call.arguments.start;
                sink.handed = Some((from + piece.start..from + piece.end, link::named(dangerous)));
            }
            None => {
                sink.fixed = pieces
                    .iter()
                    .all(|piece| link::fixed(link::unnamed(&written[piece.clone()])));
            }
        }
    }

    fn functions(&self, syntax: &Syntax, text: &Rope) -> Vec<Function> {
        let Some(functions) = &self.functions else {
            return Vec::new();
        };
        let mut found: Vec<Function> = Vec::new();
        for matched in syntax.find(&functions.pattern, text) {
            let Some(bytes) = matched.get(functions.function) else {
                continue;
            };
            let name = functions.name.and_then(|name| matched.get(name));
            let function = Function {
                name: name
                    .clone()
                    .map_or(String::new(), |name| text.slice_to_string(name)),
                at: place(text, name.as_ref().unwrap_or(&bytes)),
                local: functions
                    .local
                    .is_some_and(|local| matched.get(local).is_some()),
                bytes,
            };
            // A function two patterns find is one function: the one
            // with a name, if only one of them gives it one.
            match found.iter_mut().find(|had| had.bytes == function.bytes) {
                Some(had) if had.name.is_empty() => *had = function,
                Some(had) => had.local |= function.local,
                None => found.push(function),
            }
        }
        found.sort_by_key(|function| (function.bytes.start, Reverse(function.bytes.end)));
        found
    }

    /// The modules and files `text` takes in by an import that gives
    /// them no name, or declares (`@loaded` and `@loaded.path` of the
    /// catalog's `imports`). What a Rust file writes for its tests is
    /// passed over (`#[cfg(test)] mod wire;`), as its tests are.
    fn taken_in(&self, syntax: &Syntax, text: &Rope) -> Vec<Loaded> {
        let Some(imports) = &self.imports else {
            return Vec::new();
        };
        if imports.loaded.is_none() && imports.loaded_path.is_none() {
            return Vec::new();
        }
        let mut found: Vec<Loaded> = Vec::new();
        let mut tests: Option<Vec<Range<usize>>> = None;
        for matched in syntax.find(&imports.pattern, text) {
            for (capture, path) in [(imports.loaded, false), (imports.loaded_path, true)] {
                let Some(bytes) = capture.and_then(|capture| matched.get(capture)) else {
                    continue;
                };
                let tests = tests.get_or_insert_with(|| {
                    if self.rust {
                        crate::left::written_for_tests(&text.to_string())
                    } else {
                        Vec::new()
                    }
                });
                if tests.iter().any(|range| range.contains(&bytes.start)) {
                    continue;
                }
                let written = text.slice_to_string(bytes);
                let one = Loaded {
                    handed: written.trim_matches(['"', '\'', '`']).to_string(),
                    path,
                };
                if !one.handed.is_empty() && !found.contains(&one) {
                    found.push(one);
                }
            }
        }
        found
    }

    fn imports(&self, syntax: &Syntax, text: &Rope) -> Vec<Import> {
        let Some(imports) = &self.imports else {
            return Vec::new();
        };
        let mut found: Vec<(usize, Import)> = Vec::new();
        for matched in syntax.find(&imports.pattern, text) {
            let Some(module) = imports.module.and_then(|module| matched.get(module)) else {
                continue;
            };
            let written = |capture: Option<usize>| {
                capture
                    .and_then(|capture| matched.get(capture))
                    .map(|bytes| (bytes.start, text.slice_to_string(bytes)))
            };
            let name = written(imports.name);
            // Known by its own name, or the module's, if by no other.
            let by_path = written(imports.path).map(|(at, path)| (at, effects::last_part(&path)));
            let Some((at, local)) = written(imports.local)
                .or_else(|| name.clone())
                .or(by_path)
                .or_else(|| Some((module.start, text.slice_to_string(module.clone()))))
            else {
                continue;
            };
            let import = Import {
                local,
                module: text.slice_to_string(module),
                name: name.map(|(_, name)| name),
            };
            if !found.iter().any(|(_, had)| *had == import) {
                found.push((at, import));
            }
        }
        found.sort_by_key(|(at, _)| *at);
        found.into_iter().map(|(_, import)| import).collect()
    }

    /// Where the names of `text` are.
    fn layout(&self, syntax: &Syntax, text: &Rope, calls: &[Call], imports: &[Import]) -> Layout {
        let bindings = match syntax.language().name() {
            "c" | "cpp" => crate::bindings::native(syntax, text, calls),
            "php" => crate::bindings::php(syntax, text, calls),
            "csharp" => crate::bindings::dotnet(syntax, text, calls),
            "java" | "kotlin" => crate::bindings::jvm(syntax, text, calls),
            _ => Default::default(),
        };
        let mut layout = Layout {
            bindings,
            ..Layout::default()
        };
        if let Some(spaces) = &self.spaces {
            for matched in syntax.find(&spaces.pattern, text) {
                if let Some(package) = spaces.package.and_then(|package| matched.get(package)) {
                    layout
                        .package
                        .get_or_insert_with(|| text.slice_to_string(package));
                }
                let Some(bytes) = spaces.space.and_then(|space| matched.get(space)) else {
                    continue;
                };
                let kind = spaces
                    .kinds
                    .iter()
                    .find(|(capture, _)| {
                        capture.is_some_and(|capture| matched.get(capture).is_some())
                    })
                    .map_or(SpaceKind::Module, |(_, kind)| *kind);
                let written = spaces
                    .name
                    .and_then(|name| matched.get(name))
                    .map_or(String::new(), |name| text.slice_to_string(name));
                let name = if kind == SpaceKind::Type {
                    layout::type_name(&written)
                } else {
                    written.split_whitespace().collect()
                };
                let space = Space {
                    kind,
                    name,
                    bytes,
                    own: false,
                };
                if !layout.spaces.contains(&space) {
                    layout.spaces.push(space);
                }
            }
            layout
                .spaces
                .sort_by_key(|space| (space.bytes.start, Reverse(space.bytes.end)));
        }
        if self.javascript {
            layout.exports = layout::exports(syntax, text);
        }
        if self.python {
            layout.local_targets = layout::python_bindings(syntax, text);
            layout.python_output = crate::python_output::exceptions(syntax, text, calls, imports);
        }
        if !(self.rust || self.ruby) {
            return layout;
        }
        let whole = text.slice_to_string(0..text.len_bytes());
        if self.rust {
            layout.said = Some(layout::Said::new(&whole));
        }
        if self.ruby {
            layout.ruby_environment = layout::ruby_environment(syntax, text);
            layout.sent = layout::sent(&whole, calls);
            layout::extended(&whole, &mut layout.spaces);
        }
        layout
    }

    /// The chains of names in `text` that may be mentions of a door.
    fn uses(&self, syntax: &Syntax, text: &Rope, imports: &[Import]) -> Vec<Use> {
        let Some(uses) = &self.uses else {
            return Vec::new();
        };
        let mut captured = Vec::new();
        let mut marked = Marked::default();
        for matched in syntax.find(&uses.pattern, text) {
            captured.extend(matched.get(uses.used));
            let got = |capture: Option<usize>| capture.and_then(|capture| matched.get(capture));
            marked.skipped.extend(got(uses.skip));
            marked.typed.extend(got(uses.typed));
            marked.tested.extend(got(uses.tested));
            marked.made.extend(got(uses.made));
            marked.looked.extend(got(uses.looked));
        }
        if captured.is_empty() {
            return Vec::new();
        }
        if syntax.language().name() == "swift" {
            return crate::swift::properties(syntax, text, captured);
        }
        let whole = text.slice_to_string(0..text.len_bytes());
        effects::uses(&self.doors, captured, &marked.ready(), imports, &whole)
    }

    /// The calls in `text`, and its calls of macros.
    fn calls(&self, syntax: &Syntax, text: &Rope) -> (Vec<Call>, Vec<Call>) {
        let Some(calls) = &self.calls else {
            return (Vec::new(), Vec::new());
        };
        let mut found: Vec<Call> = Vec::new();
        let mut macros: Vec<Call> = Vec::new();
        for matched in syntax.find(&calls.pattern, text) {
            let (Some(bytes), Some(callee)) = (matched.get(calls.call), matched.get(calls.callee))
            else {
                continue;
            };
            // Java has a separate receiver and method name. Keep the
            // receiver so two identically named methods stay distinct.
            let callee = if syntax.language().name() == "java" {
                bytes.start..callee.end
            } else {
                callee
            };
            // Of a chain too long to keep, the end: that is where the
            // name of what is called is.
            let mut kept = callee
                .end
                .saturating_sub(MOST_CALLEE_BYTES)
                .max(callee.start);
            let written = text.slice_to_string(callee.clone());
            while !written.is_char_boundary(kept - callee.start) {
                kept += 1;
            }
            let mut callee_text = written[kept - callee.start..].to_string();
            let mut handed = callee.end.min(bytes.end);
            let marked = calls.mark.is_some_and(|mark| matched.get(mark).is_some());
            if marked {
                callee_text.push('!');
                let after = text.slice_to_string(handed..bytes.end);
                let space = after.len() - after.trim_start().len();
                if after[space..].starts_with('!') {
                    handed += space + 1;
                }
            }
            let call = Call {
                builtin: builtin(&written, &self.builtins),
                callee: callee_text,
                at: place(text, &callee),
                arguments: handed..bytes.end,
                bytes,
            };
            if marked {
                macros.push(call);
            } else {
                found.push(call);
            }
        }
        found.sort_by_key(|call| (call.bytes.start, Reverse(call.bytes.end)));
        macros.sort_by_key(|call| (call.bytes.start, Reverse(call.bytes.end)));
        (found, macros)
    }
}
