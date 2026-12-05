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
    /// The one function its calls are to be calls of, if it is tied to
    /// one: a call of its name to another is not its place. A folder's
    /// own rules only, made by marking a definition.
    pub defined: Option<Defined>,
}

/// Where a function is defined: the file, by its path from the folder,
/// and the line its name is on, from 0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Defined {
    /// The file, from the folder: `store/db.py`.
    pub file: String,
    /// The line its name is on, from 0.
    pub line: u32,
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
    /// The query that finds imports: the module named as `@module`,
    /// the name taken from it, if one is, as `@name`, and the name it
    /// is known by in the file, if another, as `@local`.
    pub imports: Option<String>,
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
    defined: Option<Defined>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    inherits: Option<String>,
    functions: Option<String>,
    calls: Option<String>,
    imports: Option<String>,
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
    #[serde(default)]
    tests: bool,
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
            defined: None,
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
        Ok(Self {
            inherits: file.inherits,
            functions: file.functions,
            calls: file.calls,
            imports: file.imports,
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
    /// Whether its languages' test files are looked through.
    tests: bool,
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
                    defined: rule.defined,
                };
                read.push((language, checked(what, rule)?));
            }
            Ok(read)
        };
        Ok(Self {
            disable: file.disable,
            tests: file.tests,
            sources: rules("source", file.sources)?,
            sinks: rules("sink", file.sinks)?,
        })
    }

    /// Whether the folder's tests are looked through: its languages'
    /// test files, which are otherwise left out.
    #[must_use]
    pub fn tests(&self) -> bool {
        self.tests
    }

    /// `catalog`, which is `language`'s, with this project's rules for
    /// the language added and the rules it switches off taken out. A
    /// rule of the project's takes the place of one of the same name.
    #[must_use]
    pub fn over(&self, catalog: Catalog, language: &str) -> Catalog {
        self.with(catalog, language, true)
    }

    /// The rules of `catalog`, which is `language`'s, that this project
    /// switches off: its sources, then its sinks. A rule of the
    /// project's own that it switches off is one of them.
    #[must_use]
    pub fn disabled(&self, catalog: Catalog, language: &str) -> (Vec<Rule>, Vec<Rule>) {
        let all = self.with(catalog, language, false);
        let off = |rules: Vec<Rule>| -> Vec<Rule> {
            rules
                .into_iter()
                .filter(|rule| self.disable.contains(&rule.name))
                .collect()
        };
        (off(all.sources), off(all.sinks))
    }

    /// `catalog` with this project's rules for `language` over it, and
    /// those it switches off taken out if `disable`.
    fn with(&self, mut catalog: Catalog, language: &str, disable: bool) -> Catalog {
        let over = |rules: &mut Vec<Rule>, ours: &[ProjectRule]| {
            let ours = ours
                .iter()
                .filter(|(only, _)| only.as_deref().is_none_or(|only| only == language))
                .map(|(_, rule)| rule);
            for rule in ours {
                rules.retain(|theirs| theirs.name != rule.name);
                rules.push(rule.clone());
            }
            if disable {
                rules.retain(|rule| !self.disable.contains(&rule.name));
            }
        };
        over(&mut catalog.sources, &self.sources);
        over(&mut catalog.sinks, &self.sinks);
        catalog
    }

    /// Adds to `text`, a `.drift/flow.toml`, a rule that makes calls of
    /// `name` sinks, or sources. Nothing if it has one already. What
    /// the file holds is left as it is written.
    pub fn mark(text: &mut String, name: &str, sink: bool) {
        Self::mark_defined(text, name, sink, None);
    }

    /// As [`Project::mark`], and if `defined` says where a function is,
    /// of calls of `name` that are calls of it only. Such a rule has a
    /// name of its own, so that one name can be marked at more than one
    /// definition, and alone.
    pub fn mark_defined(text: &mut String, name: &str, sink: bool, defined: Option<&Defined>) {
        let called = match defined {
            Some(at) => format!("{name} (marked at {}:{})", at.file, at.line + 1),
            None => format!("{name} (marked)"),
        };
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
        if let Some(at) = defined {
            text.push_str(&format!(
                "defined = {{ file = {}, line = {} }}\n",
                quoted(&at.file),
                at.line
            ));
        }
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
