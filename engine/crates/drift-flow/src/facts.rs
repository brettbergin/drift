//! What a catalog finds in one file: its functions, its calls, and the
//! places that are sources and sinks.

use std::cmp::Reverse;
use std::ops::Range;

use drift_rope::Rope;
use drift_syntax::{Language, Pattern, Syntax};
use serde::Serialize;

use crate::{Catalog, Modules, Rule, names};

/// Where something is in a file. Lines count from 0, and columns are in
/// UTF-16 units, as an editor counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Function {
    /// Its name. Empty if it has none.
    pub name: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// Where its name is, or all of it if it has no name.
    pub at: Place,
}

/// A call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Call {
    /// What is called, as it is written: `db.execute`. Of something
    /// very long, its end.
    pub callee: String,
    /// All of the call, as bytes of the file.
    pub bytes: Range<usize>,
    /// Where what is called is.
    pub at: Place,
}

/// A place that is a source or a sink.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
}

/// What of a module an import is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Imported {
    /// All of it: `import db`, `import * as db from './db'`,
    /// `const db = require('./db')`.
    Module,
    /// What it hands out as its default: `import db from './db'`.
    Default,
    /// One name of it: `from db import run`.
    Name(String),
}

/// Something a file imports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    /// What the file calls it: `go` of `from db import run as go`,
    /// and `a.b` of `import a.b`.
    pub local: String,
    /// The module it is from, as it is written, without quotes:
    /// `store.db`, `..db`, `./lib/db`.
    pub module: String,
    /// What of the module it is.
    pub what: Imported,
}

/// Something a file hands out under a name that is not the one it is
/// written under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    /// The name it is handed out under. None for the file's default.
    pub name: Option<String>,
    /// Which of the file's functions it is, if what is handed out is
    /// a function written there and then.
    pub function: Option<usize>,
    /// Failing that, what it is called in the file.
    pub local: String,
}

/// What a catalog finds in one file. Everything is in the order of the
/// file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Its functions.
    pub functions: Vec<Function>,
    /// Its calls.
    pub calls: Vec<Call>,
    /// The places data comes in.
    pub sources: Vec<Site>,
    /// The places it must not reach.
    pub sinks: Vec<Site>,
    /// What it imports.
    pub imports: Vec<Import>,
    /// What it hands out under another name.
    pub exports: Vec<Export>,
    /// How the name of a module it imports finds the module's file.
    /// None if the catalog does not say: its calls are then matched
    /// by name alone.
    pub modules: Option<Modules>,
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
}

/// The query that finds calls, and which of its captures is all of a
/// call and which what is called.
struct Calls {
    pattern: Pattern,
    call: usize,
    callee: usize,
}

/// The query that finds imports, and which of its captures is what.
struct Imports {
    pattern: Pattern,
    module: usize,
    namespace: Option<usize>,
    default: Option<usize>,
    name: Option<usize>,
    local: Option<usize>,
}

/// The query that finds what is handed out under another name, and
/// which of its captures is what.
struct Exports {
    pattern: Pattern,
    default: Option<usize>,
    name: Option<usize>,
    local: Option<usize>,
}

/// A rule, ready: its query read, and which of the query's captures is
/// the place.
struct Finder {
    rule: Rule,
    query: Option<(Pattern, usize)>,
}

/// A catalog made ready to read files of one language.
pub struct Reader {
    functions: Option<Functions>,
    calls: Option<Calls>,
    imports: Option<Imports>,
    exports: Option<Exports>,
    modules: Option<Modules>,
    sources: Vec<Finder>,
    sinks: Vec<Finder>,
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

/// `bytes` of `text` as a name is written: without space, and without
/// the quotes a module's name may be in.
fn written(text: &Rope, bytes: Range<usize>) -> String {
    text.slice_to_string(bytes)
        .chars()
        .filter(|character| !character.is_whitespace() && !"'\"`".contains(*character))
        .collect()
}

/// Line `line` of `text`, to show.
fn line_shown(text: &Rope, line: u32) -> String {
    shown(&text.slice_to_string(text.line_range(line as usize)))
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
                    Some(Functions {
                        pattern,
                        function: captures[0],
                        name,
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
        let imports = catalog.imports.as_deref().and_then(|source| {
            match pattern(language, source, &["module"]) {
                Ok((pattern, captures)) => Some(Imports {
                    module: captures[0],
                    namespace: pattern.capture("namespace"),
                    default: pattern.capture("default"),
                    name: pattern.capture("name"),
                    local: pattern.capture("local"),
                    pattern,
                }),
                Err(why) => {
                    problems.push(format!("imports: {why}"));
                    None
                }
            }
        });
        let exports =
            catalog
                .exports
                .as_deref()
                .and_then(|source| match pattern(language, source, &[]) {
                    Ok((pattern, _)) => Some(Exports {
                        default: pattern.capture("default"),
                        name: pattern.capture("name"),
                        local: pattern.capture("local"),
                        pattern,
                    }),
                    Err(why) => {
                        problems.push(format!("exports: {why}"));
                        None
                    }
                });
        let sources = finders(language, "source", &catalog.sources, &mut problems);
        let sinks = finders(language, "sink", &catalog.sinks, &mut problems);
        (
            Self {
                functions,
                calls,
                imports,
                exports,
                modules: catalog.modules,
                sources,
                sinks,
            },
            problems,
        )
    }

    /// What the catalog finds in `text`, which `syntax` has parsed.
    #[must_use]
    pub fn read(&self, syntax: &Syntax, text: &Rope) -> Facts {
        let functions = self.functions(syntax, text);
        let calls = self.calls(syntax, text);
        let sites = |finders: &[Finder]| -> Vec<Site> {
            // Each place, and which rule found it: in the order of the
            // file, and of the rules where two find one place.
            let mut found: Vec<(usize, Site)> = Vec::new();
            for (which, finder) in finders.iter().enumerate() {
                let site = |bytes: Range<usize>, at: Place| Site {
                    rule: finder.rule.name.clone(),
                    kind: finder.rule.kind.clone(),
                    bytes,
                    at,
                    text: line_shown(text, at.line),
                };
                let mut places: Vec<Site> = Vec::new();
                if let Some((pattern, capture)) = &finder.query {
                    for matched in syntax.find(pattern, text) {
                        if let Some(bytes) = matched.get(*capture) {
                            let at = place(text, &bytes);
                            places.push(site(bytes, at));
                        }
                    }
                }
                for call in &calls {
                    if finder
                        .rule
                        .symbols
                        .iter()
                        .any(|symbol| names(symbol, &call.callee))
                    {
                        places.push(site(call.bytes.clone(), call.at));
                    }
                }
                // What a rule finds twice is one place: as the query
                // found it, if a query did.
                let mut once: Vec<Site> = Vec::new();
                for place in places {
                    if !once.iter().any(|had| had.bytes == place.bytes) {
                        once.push(place);
                    }
                }
                found.extend(once.into_iter().map(|site| (which, site)));
            }
            found.sort_by_key(|(which, site)| (site.bytes.start, Reverse(site.bytes.end), *which));
            found.into_iter().map(|(_, site)| site).collect()
        };
        let (sources, sinks) = (sites(&self.sources), sites(&self.sinks));
        let imports = self.imports(syntax, text);
        let exports = self.exports(syntax, text, &functions);
        Facts {
            functions,
            calls,
            sources,
            sinks,
            imports,
            exports,
            modules: self.modules,
        }
    }

    fn imports(&self, syntax: &Syntax, text: &Rope) -> Vec<Import> {
        let Some(imports) = &self.imports else {
            return Vec::new();
        };
        // Each, and where what the file calls it is written: they are
        // kept in that order.
        let mut found: Vec<(usize, Import)> = Vec::new();
        for matched in syntax.find(&imports.pattern, text) {
            let taken = |capture: Option<usize>| capture.and_then(|capture| matched.get(capture));
            let said = |capture: Option<usize>| {
                taken(capture)
                    .map(|bytes| written(text, bytes))
                    .filter(|said| !said.is_empty())
            };
            let Some(module) = said(Some(imports.module)) else {
                continue;
            };
            let at = [
                imports.namespace,
                imports.default,
                imports.local,
                imports.name,
            ]
            .into_iter()
            .find_map(taken)
            .map_or(0, |bytes| bytes.start);
            let (local, what) = if let Some(local) = said(imports.namespace) {
                (local, Imported::Module)
            } else if let Some(local) = said(imports.default) {
                (local, Imported::Default)
            } else if let Some(name) = said(imports.name) {
                let local = said(imports.local).unwrap_or_else(|| name.clone());
                // `import { default as db }` is the default by another
                // way of writing it.
                let what = if name == "default" {
                    Imported::Default
                } else {
                    Imported::Name(name)
                };
                (local, what)
            } else {
                continue;
            };
            let import = Import {
                local,
                module,
                what,
            };
            if !found.iter().any(|(_, had)| *had == import) {
                found.push((at, import));
            }
        }
        found.sort_by_key(|(at, _)| *at);
        found.into_iter().map(|(_, import)| import).collect()
    }

    fn exports(&self, syntax: &Syntax, text: &Rope, functions: &[Function]) -> Vec<Export> {
        let Some(exports) = &self.exports else {
            return Vec::new();
        };
        let mut found: Vec<Export> = Vec::new();
        for matched in syntax.find(&exports.pattern, text) {
            let taken = |capture: Option<usize>| capture.and_then(|capture| matched.get(capture));
            let (name, what) = if let Some(what) = taken(exports.default) {
                (None, what)
            } else if let (Some(name), Some(what)) = (taken(exports.name), taken(exports.local)) {
                // `export { run as default }` is the default by
                // another way of writing it.
                let name = Some(written(text, name)).filter(|name| name != "default");
                (name, what)
            } else {
                continue;
            };
            let function = functions.iter().position(|function| function.bytes == what);
            let export = Export {
                name,
                function,
                local: if function.is_some() || what.len() > MOST_CALLEE_BYTES {
                    String::new()
                } else {
                    written(text, what)
                },
            };
            if !found.contains(&export) {
                found.push(export);
            }
        }
        found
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
                bytes,
            };
            // A function two patterns find is one function: the one
            // with a name, if only one of them gives it one.
            match found.iter_mut().find(|had| had.bytes == function.bytes) {
                Some(had) if had.name.is_empty() => *had = function,
                Some(_) => {}
                None => found.push(function),
            }
        }
        found.sort_by_key(|function| (function.bytes.start, Reverse(function.bytes.end)));
        found
    }

    fn calls(&self, syntax: &Syntax, text: &Rope) -> Vec<Call> {
        let Some(calls) = &self.calls else {
            return Vec::new();
        };
        let mut found: Vec<Call> = Vec::new();
        for matched in syntax.find(&calls.pattern, text) {
            let (Some(bytes), Some(callee)) = (matched.get(calls.call), matched.get(calls.callee))
            else {
                continue;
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
            found.push(Call {
                callee: written[kept - callee.start..].to_string(),
                at: place(text, &callee),
                bytes,
            });
        }
        found.sort_by_key(|call| (call.bytes.start, Reverse(call.bytes.end)));
        found
    }
}
