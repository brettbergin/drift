//! Catalogs: what a pack's `flow.toml` and a project's
//! `.drift/flow.toml` say.

use serde::Deserialize;

use crate::config::Look;
use crate::effects::Door;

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
    /// For a sink: which of what its calls are handed is the one that
    /// must not be reached, from 0: the query of `execute(query,
    /// values)`. The rest are not looked at. None: all of it is.
    pub argument: Option<usize>,
    /// For a sink: whether what its calls make is handed more by the
    /// calls that follow (`Command::new("ping").arg(host)`), so that
    /// one handed only what is written out is a sink all the same.
    pub builds: bool,
    /// Whether the folder wrote it, in its own `.drift/flow.toml`: a
    /// name it lists is the folder's to mean, its own functions too.
    /// A pack's names a library's (`crate::own`).
    pub folder: bool,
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
    /// Where a partial pack declares the capabilities its table covers.
    /// None keeps the historical behavior of unrestricted tables.
    pub coverage: Option<Vec<String>>,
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
    /// The names of the methods the language's own values have: a
    /// string's `join`, a dict's `items`. A call of one on something
    /// (`parts.join(",")`) is taken to be the language's, and is not
    /// followed by its name to a function of the folder's in another
    /// file.
    pub builtins: Vec<String>,
    /// The query that finds what may be a mention of a door
    /// (`crate::effects`): a name, or a chain of names, as `@use`, and
    /// what holds names that are no mention (an import) as `@skip`.
    pub uses: Option<String>,
    /// The query that finds what functions are written in
    /// (`crate::Layout`): all of one as `@space`, its name, if it has
    /// one, as `@name`, and what it is as `@module` (names are known
    /// from outside by its name before theirs), `@type` (a type, or
    /// one method of one), or `@own` (what is written in it is the
    /// module's own); and the package a file says it is of as
    /// `@package`. Which function of another file a call is to is
    /// worked out from them (`crate::resolve`).
    pub spaces: Option<String>,
    /// The names of the object every global name is a member of too
    /// (`globalThis`, `window`): `window.fetch` is the door `fetch`
    /// is.
    pub globals: Vec<String>,
    /// The kinds of node the grammar gives the language's literals:
    /// what the constants of algorithms and wire protocols are looked
    /// for among in a package's files (`packs/constants.toml`,
    /// `crate::Constants`). None: they are not looked for.
    pub literals: Option<Literals>,
    /// The runtime's doors: what the pack's `effects.toml` says, and
    /// not its `flow.toml`.
    pub effects: Vec<Door>,
    /// What takes a module in by a name it is handed, or runs text as
    /// code: what the pack's `effects.toml` says (`[[load]]`,
    /// `[[run]]`).
    pub loaders: Vec<crate::effects::Loader>,
    /// Where a stranger's data comes in.
    pub sources: Vec<Rule>,
    /// Where it must not reach unchecked.
    pub sinks: Vec<Rule>,
    /// What places are for, so that a folder's requirements can say a
    /// path passes one: a check of a login, an escape. A mark is
    /// neither a source nor a sink. Its query captures its place as
    /// `@mark`; one that captures all of a function marks the whole of
    /// it.
    pub marks: Vec<Rule>,
}

/// The kinds of node a grammar gives literals (`[literals]` of a
/// pack's `flow.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Literals {
    /// The kinds of its integers: `number`, `integer_literal`.
    #[serde(default)]
    pub integers: Vec<String>,
    /// The kinds of its strings, all of one with its quotes: `string`,
    /// `raw_string_literal`.
    #[serde(default)]
    pub strings: Vec<String>,
}

/// What a folder requires of its paths: that every path from a source
/// `from` names to a sink `to` names passes a mark `through` names, or,
/// with no `through`, that there is no such path at all. Each of the
/// three is a rule's name or its kind; `*` is any. With no `from`, it
/// is about every call of a sink `to` names, whatever it is handed:
/// each is to be handed what passed a mark (every write goes through
/// it), or, with no `through`, only what is written out.
///
/// Or, given `calls`, that every call a mark `calls` names is made
/// only in the places `only_in` lists (Only Here): files by glob, or
/// one function of a file as `file::function`. That is about where
/// calls are, not about paths: `from`, `to`, and `through` are empty
/// and none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Requirement {
    /// Authority for amendments to this versioned capability rule.
    pub authority: Option<crate::policy::Authority>,
    /// A validation helper required across every edited file. The location
    /// and symbol come from the one mark selected by this rule.
    pub secure: Option<(Defined, String)>,
    /// Reviewed callers of legacy helpers.
    pub frozen: Vec<crate::legacy::Frozen>,
    /// Where this capability rule applies in a versioned policy.
    pub scope: Option<crate::policy::Scope>,
    /// What it is called, which says what is broken.
    pub name: String,
    /// The sources it is about. Empty: none, but every call of a sink
    /// it is to.
    pub from: String,
    /// The sinks it is about.
    pub to: String,
    /// The marks a path is to pass. None: no path may go at all.
    pub through: Option<String>,
    /// What to say where it is broken, in a person's words, if not
    /// what drift says.
    pub message: Option<String>,
    /// The marks whose calls it is about, if it is about where calls
    /// are: a rule's name or its kind (a family: `cipher`), or `*`.
    pub calls: Option<String>,
    /// Where those calls may be, and nowhere else: globs of files from
    /// the folder (`app/security/*.py`, `lib/**`), or a function of
    /// them, `file::function` (`app/crypto.py::seal`,
    /// `app/crypto.py::Vault.seal`).
    pub only_in: Vec<String>,
    /// How a mark is to be passed: by a call above (the usual), or by
    /// the value a sink is handed being what the mark made.
    pub by: By,
    /// The capability whose sites it is about, if it is about where a
    /// capability is done (`http`): each call that carries it across
    /// the folder's edge is made only inside `only_in`.
    pub capability: Option<String>,
    /// Of one about a capability: whether a call of a package the
    /// folder's effects lock does not name breaks it too, whatever
    /// the package does.
    pub no_unrecorded: bool,
    /// Of one about a capability: the places held as they were when an
    /// owner sealed them (`crate::sealed`), each a place as `only_in`
    /// writes one, and after it, once it is taken, the fingerprint of
    /// what is there. Empty, the usual: nothing is held so.
    pub sealed: Vec<String>,
}

/// How a requirement's mark is to be passed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// A mark written above, in a function the path goes through,
    /// is passed, whether or not it was handed the data.
    #[default]
    Call,
    /// Only a mark that made what the sink is handed is passed:
    /// `save(encrypt(row))`, or `sealed = encrypt(row)` and then
    /// `save(sealed)`. A mark that is not a call (one of all of a
    /// function) is still passed by call.
    Value,
}

impl By {
    /// How a file writes it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Call => "call",
            Self::Value => "value",
        }
    }
}

/// Whether `word`, a requirement's end or mark, names `rule`: by its
/// name or its kind, or as `*`.
#[must_use]
pub fn names_rule(word: &str, rule_name: &str, kind: &str) -> bool {
    word == "*" || word == rule_name || word == kind
}

impl Requirement {
    /// What it says that none of `catalogs` has: a source of its
    /// `from`, a sink of its `to`, a mark of its `through`. A
    /// requirement that names nothing can never be broken, which is
    /// more likely a misspelling than what was meant.
    #[must_use]
    pub fn unknown(&self, catalogs: &[&Catalog]) -> Vec<String> {
        let any = |word: &str, rules: &dyn Fn(&Catalog) -> &[Rule]| {
            catalogs.iter().any(|catalog| {
                rules(catalog)
                    .iter()
                    .any(|rule| names_rule(word, &rule.name, &rule.kind))
            }) || word == "*"
        };
        let mut said = Vec::new();
        if self.capability.is_some() {
            // What capabilities there are is not the catalogs' to say.
            return said;
        }
        if let Some(calls) = &self.calls {
            // A family retired into a capability is there in any folder.
            if !any(calls, &|catalog| &catalog.marks) && !crate::families::named(calls) {
                said.push(format!(
                    "the requirement \"{}\" is about calls of \"{calls}\", which no mark is called \
                     or is of",
                    self.name
                ));
            }
            return said;
        }
        if !self.from.is_empty() && !any(&self.from, &|catalog| &catalog.sources) {
            said.push(format!(
                "the requirement \"{}\" is from \"{}\", which no source is called or is of",
                self.name, self.from
            ));
        }
        if !any(&self.to, &|catalog| &catalog.sinks) {
            said.push(format!(
                "the requirement \"{}\" is to \"{}\", which no sink is called or is of",
                self.name, self.to
            ));
        }
        if let Some(through) = &self.through
            && !any(through, &|catalog| &catalog.marks)
        {
            said.push(format!(
                "the requirement \"{}\" passes \"{through}\", which no mark is called or is of",
                self.name
            ));
        }
        said
    }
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
    argument: Option<usize>,
    #[serde(default)]
    builds: bool,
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
    argument: Option<usize>,
    #[serde(default)]
    builds: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    inherits: Option<String>,
    coverage: Option<Vec<String>>,
    functions: Option<String>,
    calls: Option<String>,
    imports: Option<String>,
    #[serde(default)]
    builtins: Vec<String>,
    uses: Option<String>,
    spaces: Option<String>,
    #[serde(default)]
    globals: Vec<String>,
    literals: Option<Literals>,
    #[serde(default, rename = "source")]
    sources: Vec<RuleFile>,
    #[serde(default, rename = "sink")]
    sinks: Vec<RuleFile>,
    #[serde(default, rename = "mark")]
    marks: Vec<RuleFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequirementFile {
    authority: Option<crate::policy::Authority>,
    #[serde(default)]
    secure: bool,
    #[serde(default)]
    frozen: Vec<crate::legacy::Frozen>,
    scope: Option<crate::policy::Layer>,
    root: Option<String>,
    name: String,
    from: Option<String>,
    to: Option<String>,
    through: Option<String>,
    message: Option<String>,
    by: Option<String>,
    calls: Option<String>,
    only_in: Option<Vec<String>>,
    capability: Option<String>,
    no_unrecorded: Option<bool>,
    sealed: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFile {
    #[serde(default)]
    agent: crate::agent::Profile,
    policy_version: Option<u32>,
    #[serde(default)]
    disable: Vec<String>,
    #[serde(default)]
    look: Look,
    #[serde(default)]
    tests: bool,
    #[serde(default, rename = "source")]
    sources: Vec<ProjectRuleFile>,
    #[serde(default, rename = "sink")]
    sinks: Vec<ProjectRuleFile>,
    #[serde(default, rename = "mark")]
    marks: Vec<ProjectRuleFile>,
    #[serde(default, rename = "require")]
    requirements: Vec<RequirementFile>,
    // Where the folder's packages are installed, by language
    // (`crate::packages`).
    #[serde(default)]
    dependencies: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default, rename = "capability")]
    capabilities: Vec<crate::capability::CapabilityEntry>,
    // What is left out of the folder's ways (`crate::left`).
    #[serde(default)]
    ignore: Vec<String>,
    // What the folder holds of the packages its manifests list
    // (`crate::manifests`).
    #[serde(default)]
    packages: PackagesFile,
    // What blocks of what a check did not read (`crate::unread`).
    #[serde(default)]
    check: CheckFile,
}

/// `[check]`: what a folder holds a check itself to. Each is `block`
/// or `say`; left out, it is said and does not block.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckFile {
    suspected: Option<String>,
    /// A file of a language drift reads that a change adds or changes
    /// and that could not be read (not UTF-8, too large).
    unread: Option<String>,
    /// A file a change adds or changes that is of a language drift
    /// has no table of effects for, or text of no language it knows.
    unsupported: Option<String>,
    /// A check that stopped at a bound.
    truncated: Option<String>,
}

/// What a folder holds a check itself to (`[check]`): for each, `Some(true)`
/// it blocks, `Some(false)` the folder says it is only said, None the
/// folder says nothing (and it is only said).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    /// Whether new suspected violations block. Unknowns never do.
    pub suspected: Option<bool>,
    /// `unread`: a file of a language drift reads that a change adds
    /// or changes and that could not be read.
    pub unread: Option<bool>,
    /// `unsupported`: a file a change adds or changes of a language
    /// drift has no table of effects for, or text of no language it
    /// knows.
    pub unsupported: Option<bool>,
    /// `truncated`: a check that stopped at a bound.
    pub truncated: Option<bool>,
}

/// `[check] key = "block"` or `"say"`.
fn holds(key: &str, said: Option<&str>) -> Result<Option<bool>, String> {
    match said.map(str::trim) {
        None => Ok(None),
        Some("say") => Ok(Some(false)),
        Some("block") => Ok(Some(true)),
        Some(other) => Err(format!("[check] {key} is \"{other}\": it is block or say")),
    }
}

/// `[packages]`: what a folder holds of the packages its manifests
/// list.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PackagesFile {
    /// `block`: a package a manifest lists that the effects lock does
    /// not record breaks "New packages are recorded"; `allow`, or
    /// left out: it does not.
    unrecorded: Option<String>,
    /// What the folder holds of where its own code imports a package
    /// (`crate::imports`): `recorded`, `places`, or `allow`; left out,
    /// it is allow.
    imports: Option<String>,
}

/// What is wrong with `text` as TOML, in one line: the line it is on,
/// and what the reader made of it.
pub(crate) fn said(wrong: &toml::de::Error, text: &str) -> String {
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
    if (rule.argument.is_some() || rule.builds) && what != "sink" {
        return Err(format!(
            "the {what} \"{name}\" has an argument, or builds: only a sink is handed what must \
             not reach it"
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
            argument: file.argument,
            builds: file.builds,
            folder: false,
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
            coverage: file.coverage,
            functions: file.functions,
            calls: file.calls,
            imports: file.imports,
            builtins: file.builtins,
            uses: file.uses,
            spaces: file.spaces,
            globals: file.globals,
            literals: file.literals,
            effects: Vec::new(),
            loaders: Vec::new(),
            sources: rules("source", file.sources)?,
            sinks: rules("sink", file.sinks)?,
            marks: rules("mark", file.marks)?,
        })
    }
}

/// A project's rule, and the language it is for: every language, if
/// none.
type ProjectRule = (Option<String>, Rule);

/// What a folder's own `.drift/flow.toml` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
    /// Policy version explicitly selected in the project's rules.
    pub policy_version: Option<u32>,
    /// Team ceiling for integrated agent actions.
    pub agent: crate::agent::Profile,
    /// The names of the rules, a pack's or its own, it switches off.
    disable: Vec<String>,
    /// Whether its languages' test files are looked through.
    tests: bool,
    /// How far a look goes, where it says.
    look: Look,
    sources: Vec<ProjectRule>,
    sinks: Vec<ProjectRule>,
    marks: Vec<ProjectRule>,
    requirements: Vec<Requirement>,
    /// Where its packages are installed, by language: paths from the
    /// folder (`[dependencies] python = ["../shared/site-packages"]`).
    dependencies: std::collections::BTreeMap<String, Vec<String>>,
    /// Its own capabilities, as it writes them (`[[capability]]`).
    capabilities: Vec<crate::capability::CapabilityEntry>,
    /// What it leaves out of its ways, as it writes it (`ignore`).
    ignore: Vec<String>,
    /// Whether a package its manifests list that its effects lock does
    /// not record breaks "New packages are recorded" (`[packages]
    /// unrecorded = "block"`, true; `"allow"`, false); None where it
    /// says neither.
    unrecorded: Option<bool>,
    /// What it holds a check itself to (`[check]`).
    holds: Holds,
    /// What it holds of where its own code imports a package
    /// (`[packages] imports`); None where it does not say.
    imports: Option<crate::imports::Imports>,
}

/// `file` as a requirement, if it can mean something.
fn required(
    file: RequirementFile,
    version: Option<u32>,
    marks: &[ProjectRule],
) -> Result<Requirement, String> {
    let scope =
        crate::policy::Scope::read(version, file.scope, file.root, file.capability.is_some())?;
    let name = file.name.trim().to_string();
    if let Some(authority) = &file.authority {
        authority.validate(scope.as_ref())?;
    }
    let secure = if file.secure {
        if version != Some(1)
            || file.from.is_some()
            || file.by.as_deref() != Some("value")
            || file.to.is_none()
            || file.calls.is_some()
            || file.capability.is_some()
        {
            return Err(format!(
                "secure rule {name} needs policy_version 1, to, through and by = 'value' for every write"
            ));
        }
        let through = file.through.as_deref().unwrap_or("").trim();
        let mut matching = marks
            .iter()
            .map(|(_, m)| m)
            .filter(|m| names_rule(through, &m.name, &m.kind));
        let invalid = || {
            format!(
                "secure rule {name} needs one through mark with one symbol and a defined helper"
            )
        };
        let mark = matching.next().ok_or_else(invalid)?;
        let [symbol] = mark.symbols.as_slice() else {
            return Err(invalid());
        };
        let defined = mark.defined.clone().ok_or_else(invalid)?;
        if matching.next().is_some()
            || through == "*"
            || symbol.contains('*')
            || !crate::policy::valid_path(&defined.file)
        {
            return Err(invalid());
        }
        Some((defined, symbol.clone()))
    } else {
        None
    };
    let mut helpers = std::collections::BTreeSet::new();
    for frozen in &file.frozen {
        if file.capability.is_none()
            || !frozen.helper.contains("::")
            || !place_is_right(&frozen.helper)
            || !helpers.insert(&frozen.helper)
            || frozen
                .callers
                .iter()
                .any(|id| id.len() != 16 || !id.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(format!("invalid or duplicate frozen helper in {name}"));
        }
    }
    if name.is_empty() {
        return Err("a requirement has no name".to_string());
    }
    let word = |text: String| text.trim().to_string();
    let message = file.message.map(word).filter(|message| !message.is_empty());
    if file.no_unrecorded.is_some() && file.capability.is_none() {
        return Err(format!(
            "the requirement \"{name}\" says no_unrecorded and no capability: it is about the \
             packages a capability's calls go through"
        ));
    }
    if file.sealed.is_some() && file.capability.is_none() {
        return Err(format!(
            "the requirement \"{name}\" says sealed and no capability: it holds the places a \
             capability is done in as they were when an owner sealed them"
        ));
    }
    let sealed: Vec<String> = file
        .sealed
        .unwrap_or_default()
        .into_iter()
        .map(word)
        .collect();
    for (at, entry) in sealed.iter().enumerate() {
        let (place, _) = crate::sealed::sealed_entry(entry);
        if !place_is_right(place) {
            return Err(format!(
                "the requirement \"{name}\" has \"{entry}\" in sealed, which names no place: a \
                 glob of files, or file::function, and after it the fingerprint drift took"
            ));
        }
        if sealed[..at]
            .iter()
            .any(|had| crate::sealed::sealed_entry(had).0 == place)
        {
            return Err(format!(
                "the requirement \"{name}\" seals \"{place}\" twice"
            ));
        }
    }
    if let Some(capability) = file.capability.map(word) {
        if file.calls.is_some() {
            return Err(format!(
                "the requirement \"{name}\" says capability and calls: it is about one or the \
                 other, the calls that carry a capability or the calls of a mark"
            ));
        }
        if file.from.is_some() || file.to.is_some() || file.through.is_some() || file.by.is_some() {
            return Err(format!(
                "the requirement \"{name}\" says capability and from, to, through, or by: \
                 capability is about where a capability is done, not about paths, so it goes alone"
            ));
        }
        if capability.is_empty() {
            return Err(format!(
                "the requirement \"{name}\" says an empty capability"
            ));
        }
        let only_in: Vec<String> = file
            .only_in
            .unwrap_or_default()
            .into_iter()
            .map(word)
            .collect();
        if only_in.is_empty() {
            return Err(format!(
                "the requirement \"{name}\" is about the capability \"{capability}\" and says no \
                 only_in: the places it may be done"
            ));
        }
        if let Some(wrong) = only_in.iter().find(|place| !place_is_right(place)) {
            return Err(format!(
                "the requirement \"{name}\" has \"{wrong}\" in only_in, which names no place: \
                 a glob of files, or file::function"
            ));
        }
        return Ok(Requirement {
            name,
            message,
            only_in,
            capability: Some(capability),
            authority: file.authority,
            frozen: file.frozen,
            scope,
            no_unrecorded: file.no_unrecorded.unwrap_or(false),
            sealed,
            ..Requirement::default()
        });
    }
    if let Some(calls) = file.calls.map(word) {
        if file.from.is_some() || file.to.is_some() || file.through.is_some() || file.by.is_some() {
            return Err(format!(
                "the requirement \"{name}\" says calls and from, to, through, or by: calls is \
                 about where calls are made, not about paths, so it goes alone"
            ));
        }
        if calls.is_empty() {
            return Err(format!(
                "the requirement \"{name}\" says an empty mark whose calls it is about"
            ));
        }
        let only_in: Vec<String> = file
            .only_in
            .unwrap_or_default()
            .into_iter()
            .map(word)
            .collect();
        if only_in.is_empty() {
            return Err(format!(
                "the requirement \"{name}\" is about calls of \"{calls}\" and says no only_in: \
                 the places they may be made"
            ));
        }
        if let Some(wrong) = only_in.iter().find(|place| !place_is_right(place)) {
            return Err(format!(
                "the requirement \"{name}\" has \"{wrong}\" in only_in, which names no place: \
                 a glob of files, or file::function"
            ));
        }
        return Ok(Requirement {
            name,
            message,
            calls: Some(calls),
            only_in,
            ..Requirement::default()
        });
    }
    if file.only_in.is_some() {
        return Err(format!(
            "the requirement \"{name}\" says only_in and no calls or capability: only_in says \
             where the calls of a mark, or a capability, may be made"
        ));
    }
    // No `from` at all is every call of the sink; one written empty is
    // more likely a slip.
    let every = file.from.is_none();
    let (from, to) = (
        file.from.map(word).unwrap_or_default(),
        file.to.map(word).unwrap_or_default(),
    );
    if from.is_empty() && !every {
        return Err(format!(
            "the requirement \"{name}\" says no source it is from"
        ));
    }
    if to.is_empty() {
        return Err(format!("the requirement \"{name}\" says no sink it is to"));
    }
    let through = file.through.map(word);
    if through.as_deref() == Some("") {
        return Err(format!(
            "the requirement \"{name}\" says an empty mark to pass"
        ));
    }
    let by = match file.by.map(word).as_deref() {
        None | Some("call") => By::Call,
        Some("value") => By::Value,
        Some(other) => {
            return Err(format!(
                "the requirement \"{name}\" is by \"{other}\": it is by \"call\" or by \"value\""
            ));
        }
    };
    Ok(Requirement {
        secure,
        name,
        from,
        to,
        through,
        message,
        by,
        ..Requirement::default()
    })
}

/// Whether `place`, one of a requirement's `only_in`, names somewhere:
/// a glob, or a glob and a function's name after `::`.
fn place_is_right(place: &str) -> bool {
    match place.split_once("::") {
        None => !place.is_empty(),
        Some((file, function)) => {
            !file.trim().is_empty()
                && !function.trim().is_empty()
                && function
                    .replace("::", ".")
                    .split('.')
                    .all(|part| !part.trim().is_empty())
        }
    }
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
                    argument: rule.argument,
                    builds: rule.builds,
                    folder: true,
                };
                read.push((language, checked(what, rule)?));
            }
            Ok(read)
        };
        let marks = rules("mark", file.marks)?;
        Ok(Self {
            dependencies: file.dependencies,
            agent: file.agent.bounded(),
            disable: file.disable,
            policy_version: file.policy_version,
            tests: file.tests,
            look: file.look.checked()?,
            sources: rules("source", file.sources)?,
            sinks: rules("sink", file.sinks)?,
            requirements: {
                if let Some(unknown) = file.policy_version.filter(|v| *v != 1) {
                    return Err(format!("unsupported policy_version {unknown}, expected 1"));
                }
                let read = file
                    .requirements
                    .into_iter()
                    .map(|rule| required(rule, file.policy_version, &marks))
                    .collect::<Result<Vec<Requirement>, String>>()?;
                let mut seen: Vec<&str> = Vec::new();
                for requirement in &read {
                    if seen.contains(&requirement.name.as_str()) {
                        return Err(format!(
                            "there are two requirements called \"{}\"",
                            requirement.name
                        ));
                    }
                    seen.push(&requirement.name);
                }
                crate::policy::validate(&read)?;
                read
            },
            marks,
            capabilities: crate::capability::checked(file.capabilities)?,
            ignore: {
                if let Some(empty) = file
                    .ignore
                    .iter()
                    .find(|entry| entry.trim().trim_start_matches('!').trim().is_empty())
                {
                    return Err(format!(
                        "ignore has an entry that names nothing (\"{empty}\")"
                    ));
                }
                file.ignore
            },
            unrecorded: match file.packages.unrecorded.as_deref().map(str::trim) {
                None => None,
                Some("allow") => Some(false),
                Some("block") => Some(true),
                Some(other) => {
                    return Err(format!(
                        "[packages] unrecorded is \"{other}\": it is block or allow"
                    ));
                }
            },
            holds: Holds {
                suspected: holds("suspected", file.check.suspected.as_deref())?,
                unread: holds("unread", file.check.unread.as_deref())?,
                unsupported: holds("unsupported", file.check.unsupported.as_deref())?,
                truncated: holds("truncated", file.check.truncated.as_deref())?,
            },
            imports: match file.packages.imports.as_deref().map(str::trim) {
                None => None,
                Some(word) => match crate::imports::Imports::of(word) {
                    Some(imports) => Some(imports),
                    None => {
                        return Err(format!(
                            "[packages] imports is \"{word}\": it is places, recorded or allow"
                        ));
                    }
                },
            },
        })
    }

    /// What the folder holds a check itself to (`[check]`): whether a
    /// file a change adds or changes that was not read blocks, and
    /// whether a check that stopped at a bound does (`crate::unread`).
    #[must_use]
    pub fn holds(&self) -> Holds {
        self.holds
    }

    /// Whether a package its manifests list that its effects lock does
    /// not record blocks (`[packages] unrecorded = "block"`): the
    /// requirement "New packages are recorded" (`crate::manifests`).
    #[must_use]
    pub fn unrecorded_blocks(&self) -> bool {
        self.unrecorded == Some(true)
    }

    /// What the folder holds of where its own code imports a package
    /// (`[packages] imports`, `crate::imports`): nothing where it does
    /// not say.
    #[must_use]
    pub fn imports(&self) -> crate::imports::Imports {
        self.imports.unwrap_or_default()
    }

    /// What the folder says of it, None where it says nothing.
    #[must_use]
    pub fn imports_said(&self) -> Option<crate::imports::Imports> {
        self.imports
    }

    /// What the folder says of a package the lock does not record:
    /// `Some(true)` it blocks, `Some(false)` it does not, None it says
    /// nothing (and it does not).
    #[must_use]
    pub fn unrecorded(&self) -> Option<bool> {
        self.unrecorded
    }

    /// Where the folder says its packages are installed, by language:
    /// each a path from the folder to a folder of packages, or to a
    /// virtualenv.
    #[must_use]
    pub fn dependencies(&self) -> &std::collections::BTreeMap<String, Vec<String>> {
        &self.dependencies
    }

    /// What the folder leaves out of its ways, as it writes it: globs
    /// from the folder, and those that start with `!`, which say a
    /// path is its own ([`crate::Left`]).
    #[must_use]
    pub fn ignore(&self) -> &[String] {
        &self.ignore
    }

    /// Its own capabilities, in the order it writes them: those that
    /// change one drift ships, and those it adds
    /// ([`crate::Capabilities::over`]).
    #[must_use]
    pub fn capabilities(&self) -> &[crate::capability::CapabilityEntry] {
        &self.capabilities
    }

    /// What the folder requires of its paths, in the order it says.
    #[must_use]
    pub fn requirements(&self) -> &[Requirement] {
        &self.requirements
    }

    /// Whether the folder's tests are looked through: its languages'
    /// test files, which are otherwise left out.
    #[must_use]
    pub fn tests(&self) -> bool {
        self.tests
    }

    /// How far a look goes, where the folder says (`[look]`).
    #[must_use]
    pub fn look(&self) -> Look {
        self.look
    }

    /// The names of the rules it switches off, as it writes them.
    #[must_use]
    pub fn disable(&self) -> &[String] {
        &self.disable
    }

    /// Its own rules, in the order it writes them: its sources, then
    /// its sinks, then its marks, each with `source`, `sink`, or
    /// `mark`, and the language it is for (None: every language).
    pub fn rules(&self) -> impl Iterator<Item = (&'static str, Option<&str>, &Rule)> {
        fn of<'a>(
            what: &'static str,
            rules: &'a [ProjectRule],
        ) -> impl Iterator<Item = (&'static str, Option<&'a str>, &'a Rule)> {
            rules
                .iter()
                .map(move |(language, rule)| (what, language.as_deref(), rule))
        }
        of("source", &self.sources)
            .chain(of("sink", &self.sinks))
            .chain(of("mark", &self.marks))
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
        over(&mut catalog.marks, &self.marks);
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

impl Project {
    /// Adds to `text`, a `.drift/flow.toml`, a mark of kind `kind` on
    /// calls of `name`: a check, a sanitizer, whatever a requirement
    /// says a path is to pass. Nothing if it has one already. What the
    /// file holds is left as it is written.
    pub fn mark_as(text: &mut String, name: &str, kind: &str) {
        let called = format!("{name} (marked {kind})");
        if let Ok(project) = Self::parse(text)
            && project.marks.iter().any(|(_, rule)| rule.name == called)
        {
            return;
        }
        if !text.is_empty() {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
        }
        let quoted = |text: &str| toml::Value::String(text.to_string()).to_string();
        text.push_str(&format!(
            "[[mark]]\nname = {}\nkind = {}\nsymbols = [{}, {}]\n",
            quoted(&called),
            quoted(kind),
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
