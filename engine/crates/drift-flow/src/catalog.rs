//! Catalogs: what a pack's `flow.toml` and a project's
//! `.drift/flow.toml` say.

use serde::Deserialize;

/// One kind of source or sink: what it is called, and how its places
/// are found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    /// What a report calls it: "SQL execution".
    pub name: String,
    /// What sort of thing it is, in a word: `request`, `sql`,
    /// `command`.
    pub kind: String,
    /// The framework it is of, if it is of one.
    pub framework: Option<String>,
    /// A query that finds its places: each is what the query captures
    /// as `@source` or `@sink`.
    pub query: Option<String>,
    /// Names of things whose calls are its places ([`names`]).
    pub symbols: Vec<String>,
}

/// How a module's name finds its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Modules {
    /// As Python does: `a.b` is `a/b.py` or `a/b/__init__.py`, from
    /// the folder of the file that imports it or one above; and a
    /// name that starts with dots is from the package the file is in.
    Python,
    /// As Node does: `./a` is `a.js`, or the like, or `a/index.js`,
    /// from the folder of the file that imports it. A name that does
    /// not start with a dot is a package, which is not in the folder.
    Node,
}

/// What a pack's `flow.toml` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    /// The pack whose catalog this adds to.
    pub inherits: Option<String>,
    /// The query that finds functions: all of one as `@function`, and
    /// its name, if it has one, as `@name`.
    pub functions: Option<String>,
    /// The query that finds calls: all of one as `@call`, and what is
    /// called as `@callee`.
    pub calls: Option<String>,
    /// The query that finds what a file imports: the module as
    /// `@module`, and what the file calls what it has from it. All of
    /// the module is `@namespace`, its default is `@default`, and one
    /// name of it is `@name`, called `@local` here if that is
    /// captured and by its own name if not.
    pub imports: Option<String>,
    /// The query that finds what a file hands out under a name that
    /// is not the one it is written under: its default as `@default`,
    /// and what is written `@local` and handed out as `@name`. What is
    /// captured as `@default` or `@local` is a function, or the name
    /// of one.
    pub exports: Option<String>,
    /// How a module's name finds its file.
    pub modules: Option<Modules>,
    /// Where a stranger's data comes in.
    pub sources: Vec<Rule>,
    /// Where it must not reach unchecked.
    pub sinks: Vec<Rule>,
}

/// A rule as a file writes it. `language` is for a project's file
/// only: a pack's rules are for the pack's language.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    name: String,
    kind: String,
    framework: Option<String>,
    query: Option<String>,
    #[serde(default)]
    symbols: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectRuleFile {
    name: String,
    kind: String,
    framework: Option<String>,
    query: Option<String>,
    #[serde(default)]
    symbols: Vec<String>,
    language: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    inherits: Option<String>,
    functions: Option<String>,
    calls: Option<String>,
    imports: Option<String>,
    exports: Option<String>,
    modules: Option<String>,
    #[serde(default, rename = "source")]
    sources: Vec<RuleFile>,
    #[serde(default, rename = "sink")]
    sinks: Vec<RuleFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFile {
    #[serde(default)]
    disable: Vec<String>,
    #[serde(default, rename = "source")]
    sources: Vec<ProjectRuleFile>,
    #[serde(default, rename = "sink")]
    sinks: Vec<ProjectRuleFile>,
}

/// What is wrong with `text` as TOML, in one line: the line it is on,
/// and what the reader made of it.
fn said(wrong: &toml::de::Error, text: &str) -> String {
    let line = wrong.span().map_or(1, |span| {
        text[..span.start.min(text.len())].matches('\n').count() + 1
    });
    format!("line {line}: {}", wrong.message())
}

/// `rule`, a source or a sink (`what` says which), if it is one that
/// can be named and can find something.
fn checked(what: &str, rule: Rule) -> Result<Rule, String> {
    let name = &rule.name;
    if name.trim().is_empty() {
        return Err(format!("a {what} has no name"));
    }
    if rule.query.is_none() && rule.symbols.is_empty() {
        return Err(format!(
            "the {what} \"{name}\" has neither a query nor symbols: it would find nothing"
        ));
    }
    if rule.symbols.iter().any(|symbol| symbol.trim().is_empty()) {
        return Err(format!(
            "the {what} \"{name}\" has an empty name among its symbols"
        ));
    }
    Ok(rule)
}

/// Says so if two of `rules` have one name: they could not be told
/// apart in a report, or switched off apart.
fn no_two_alike<'a>(what: &str, rules: impl Iterator<Item = &'a Rule>) -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    for rule in rules {
        if seen.contains(&rule.name.as_str()) {
            return Err(format!("there are two {what}s called \"{}\"", rule.name));
        }
        seen.push(&rule.name);
    }
    Ok(())
}

impl From<RuleFile> for Rule {
    fn from(file: RuleFile) -> Self {
        Self {
            name: file.name,
            kind: file.kind,
            framework: file.framework,
            query: file.query,
            symbols: file.symbols,
        }
    }
}

impl Catalog {
    /// Reads a `flow.toml`.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: CatalogFile = toml::from_str(text).map_err(|wrong| said(&wrong, text))?;
        let rules = |what: &str, rules: Vec<RuleFile>| -> Result<Vec<Rule>, String> {
            let rules = rules
                .into_iter()
                .map(|rule| checked(what, rule.into()))
                .collect::<Result<Vec<Rule>, String>>()?;
            no_two_alike(what, rules.iter())?;
            Ok(rules)
        };
        let modules = match file.modules.as_deref() {
            None => None,
            Some("python") => Some(Modules::Python),
            Some("node") => Some(Modules::Node),
            Some(other) => {
                return Err(format!(
                    "modules is \"python\" or \"node\", not \"{other}\": how a module's name \
                     finds its file"
                ));
            }
        };
        Ok(Self {
            inherits: file.inherits,
            functions: file.functions,
            calls: file.calls,
            imports: file.imports,
            exports: file.exports,
            modules,
            sources: rules("source", file.sources)?,
            sinks: rules("sink", file.sinks)?,
        })
    }
}

/// A project's rule, and the language it is for: every language, if
/// none.
type ProjectRule = (Option<String>, Rule);

/// What a folder's own `.drift/flow.toml` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
    /// The names of the rules, a pack's or its own, it switches off.
    disable: Vec<String>,
    sources: Vec<ProjectRule>,
    sinks: Vec<ProjectRule>,
}

impl Project {
    /// Reads a `.drift/flow.toml`.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: ProjectFile = toml::from_str(text).map_err(|wrong| said(&wrong, text))?;
        let rules = |what: &str, rules: Vec<ProjectRuleFile>| -> Result<Vec<ProjectRule>, String> {
            let mut read = Vec::new();
            for rule in rules {
                if rule.query.is_some() && rule.language.is_none() {
                    return Err(format!(
                        "the {what} \"{}\" has a query and no language: a query is written for one \
                         language's trees",
                        rule.name
                    ));
                }
                let language = rule.language;
                let rule = Rule {
                    name: rule.name,
                    kind: rule.kind,
                    framework: rule.framework,
                    query: rule.query,
                    symbols: rule.symbols,
                };
                read.push((language, checked(what, rule)?));
            }
            Ok(read)
        };
        Ok(Self {
            disable: file.disable,
            sources: rules("source", file.sources)?,
            sinks: rules("sink", file.sinks)?,
        })
    }

    /// `catalog`, which is `language`'s, with this project's rules for
    /// the language added and the rules it switches off taken out. A
    /// rule of the project's takes the place of one of the same name.
    #[must_use]
    pub fn over(&self, mut catalog: Catalog, language: &str) -> Catalog {
        let over = |rules: &mut Vec<Rule>, ours: &[ProjectRule]| {
            let ours = ours
                .iter()
                .filter(|(only, _)| only.as_deref().is_none_or(|only| only == language))
                .map(|(_, rule)| rule);
            for rule in ours {
                rules.retain(|theirs| theirs.name != rule.name);
                rules.push(rule.clone());
            }
            rules.retain(|rule| !self.disable.contains(&rule.name));
        };
        over(&mut catalog.sources, &self.sources);
        over(&mut catalog.sinks, &self.sinks);
        catalog
    }

    /// Adds to `text`, a `.drift/flow.toml`, a rule that makes calls of
    /// `name` sinks, or sources. Nothing if it has one already. What
    /// the file holds is left as it is written.
    pub fn mark(text: &mut String, name: &str, sink: bool) {
        let called = format!("{name} (marked)");
        if let Ok(project) = Self::parse(text) {
            let rules = if sink {
                &project.sinks
            } else {
                &project.sources
            };
            if rules.iter().any(|(_, rule)| rule.name == called) {
                return;
            }
        }
        if !text.is_empty() {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
        }
        let quoted = |text: &str| toml::Value::String(text.to_string()).to_string();
        text.push_str(&format!(
            "[[{}]]\nname = {}\nkind = \"marked\"\nsymbols = [{}, {}]\n",
            if sink { "sink" } else { "source" },
            quoted(&called),
            quoted(name),
            quoted(&format!("*.{name}")),
        ));
    }
}

/// A piece of a pattern.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// This character.
    Is(char),
    /// Any one character.
    One,
    /// Any characters, or none.
    Any,
}

/// Whether `pattern`, a name in a catalog, names what is called as
/// `callee`.
///
/// A pattern is the callee as written (`os.system`), with `*` for
/// anything at all that is something (`*.execute` is `execute` called
/// on anything). How the callee is spaced does not matter, nor whether
/// a part of it is asked for gently (`db?.query`) or insisted on
/// (`value!.name`).
#[must_use]
pub fn names(pattern: &str, callee: &str) -> bool {
    // A star is one of anything, then any more.
    let pattern: Vec<Piece> = pattern
        .chars()
        .flat_map(|character| match character {
            '*' => [Some(Piece::One), Some(Piece::Any)],
            other => [Some(Piece::Is(other)), None],
        })
        .flatten()
        .collect();
    let spaced: String = callee
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let text: Vec<char> = spaced
        .replace("?.", ".")
        .replace("!.", ".")
        .chars()
        .collect();

    let (mut piece, mut at) = (0, 0);
    // The last `Any` passed, and how much of the text it had taken:
    // where to go back to when what follows it does not fit.
    let mut any: Option<(usize, usize)> = None;
    while at < text.len() {
        match pattern.get(piece) {
            Some(Piece::Any) => {
                any = Some((piece, at));
                piece += 1;
            }
            Some(Piece::One) => {
                piece += 1;
                at += 1;
            }
            Some(Piece::Is(character)) if *character == text[at] => {
                piece += 1;
                at += 1;
            }
            _ => {
                let Some((star, taken)) = any else {
                    return false;
                };
                any = Some((star, taken + 1));
                piece = star + 1;
                at = taken + 1;
            }
        }
    }
    pattern[piece.min(pattern.len())..]
        .iter()
        .all(|piece| *piece == Piece::Any)
}
