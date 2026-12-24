//! A folder's own rules as a person changes them from a window: the
//! `.drift/flow.toml` text changed an entry at a time ([`edit`]), and
//! the `[look]` table that says how far a look goes ([`Look`]).
//!
//! The file is a person's as much as drift's. An edit changes the
//! values it is about and nothing else: comments, order, spacing, and
//! every other entry stay as they are written. An entry is known by
//! its name, not by where it is, so one changed or taken out by hand
//! meanwhile is found as the hand left it. What the edits make is read
//! again as the engine reads it, and refused whole if the engine would
//! refuse it, so a file is never written that a look could not read.

use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::capability::CapabilityEntry;
use crate::catalog::{By, Defined, Project};
use crate::graph::Bounds;

/// How far a look goes, as a folder says in `[look]`: each bound left
/// out is the usual one ([`Bounds::default`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// Hops in a path.
    pub depth: Option<usize>,
    /// Of those, hops that hand back.
    pub returns: Option<usize>,
    /// Paths kept from one source to one sink.
    pub each: Option<usize>,
    /// Paths kept in all.
    pub limit: Option<usize>,
    /// Whether the calls on a look's paths are put to the language
    /// servers, and the look made again by what they say.
    pub servers: Option<bool>,
}

impl Look {
    /// The most hops a path may be given.
    pub const MOST_DEPTH: usize = 32;
    /// The most paths that may be kept from one source to one sink.
    pub const MOST_EACH: usize = 20;
    /// The most paths that may be kept in all.
    pub const MOST_PATHS: usize = 5000;

    /// The bounds' names, as `[look]` writes them.
    pub const NAMES: [&'static str; 4] = ["depth", "returns", "each", "limit"];

    /// The least and the most each bound may be.
    #[must_use]
    pub fn range(bound: &str) -> Option<(usize, usize)> {
        match bound {
            "depth" | "returns" => Some((0, Self::MOST_DEPTH)),
            "each" => Some((1, Self::MOST_EACH)),
            "limit" => Some((1, Self::MOST_PATHS)),
            _ => None,
        }
    }

    /// The bound called `bound`, where it says.
    #[must_use]
    pub fn get(&self, bound: &str) -> Option<usize> {
        match bound {
            "depth" => self.depth,
            "returns" => self.returns,
            "each" => self.each,
            "limit" => self.limit,
            _ => None,
        }
    }

    /// `bounds` with what this says put over it.
    #[must_use]
    pub fn over(&self, bounds: Bounds) -> Bounds {
        Bounds {
            depth: self.depth.unwrap_or(bounds.depth),
            returns: self.returns.unwrap_or(bounds.returns),
            each: self.each.unwrap_or(bounds.each),
            limit: self.limit.unwrap_or(bounds.limit),
            ..bounds
        }
    }

    /// This, if each bound it says is one a look can go by.
    pub(crate) fn checked(self) -> Result<Self, String> {
        for bound in Self::NAMES {
            if let (Some(value), Some((least, most))) = (self.get(bound), Self::range(bound))
                && !(least..=most).contains(&value)
            {
                return Err(format!(
                    "[look] {bound} is {value}: it is from {least} to {most}"
                ));
            }
        }
        Ok(self)
    }
}

/// A source, a sink, or a mark of a folder's own, as an edit puts it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RuleEntry {
    /// What it is called.
    pub name: String,
    /// What sort of thing it is, in a word.
    pub kind: String,
    /// The framework it is of, if any.
    #[serde(default)]
    pub framework: Option<String>,
    /// The language it is for; none, every language.
    #[serde(default)]
    pub language: Option<String>,
    /// The query that finds its places.
    #[serde(default)]
    pub query: Option<String>,
    /// Names of things whose calls are its places.
    #[serde(default)]
    pub symbols: Vec<String>,
    /// The one function its calls are to be calls of, if one.
    #[serde(default)]
    pub defined: Option<Defined>,
    /// For a sink: which of what its calls are handed is judged, from 0.
    /// None: all of it.
    #[serde(default)]
    pub argument: Option<usize>,
    /// For a sink: whether what its calls make is handed more by the
    /// calls after, so that one handed only what is written out is a
    /// sink all the same.
    #[serde(default)]
    pub builds: bool,
}

/// A requirement of a folder's, as an edit puts it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementEntry {
    /// Explicit scope. Omitting the scope leaves the original layer and root intact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<crate::policy::Layer>,
    /// Repository-relative root of a module or directory scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Review constraints, when the editor changes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority: Option<crate::policy::Authority>,
    /// Whether a through mark must be a defined helper for every write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secure: Option<bool>,
    /// Keep existing caller restrictions unless the choice explicitly adds one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen: Option<Vec<crate::legacy::Frozen>>,
    /// What it is called.
    pub name: String,
    /// The sources it is about. Empty or left out: none, but every
    /// call of its sinks (every write goes through the mark), or it is
    /// one about calls.
    #[serde(default)]
    pub from: String,
    /// The sinks it is about. Empty for one about calls.
    #[serde(default)]
    pub to: String,
    /// The marks a path is to pass; none, no path may go.
    #[serde(default)]
    pub through: Option<String>,
    /// What to say where it is broken.
    #[serde(default)]
    pub message: Option<String>,
    /// The marks whose calls it is about (Only Here); none, it is about
    /// paths.
    #[serde(default)]
    pub calls: Option<String>,
    /// Where those calls may be made: globs of files, or
    /// `file::function`.
    #[serde(default)]
    pub only_in: Vec<String>,
    /// How the mark is to be passed: by call (the usual, not written)
    /// or by value. Left out, as the file says already: a window that
    /// does not know of it does not take it away.
    #[serde(default)]
    pub by: Option<By>,
    /// The capability it is about (Only Here over what carries it);
    /// none, it is about paths or the calls of a mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// Of one about a capability: whether a call of a package the
    /// effects lock does not name breaks it too. Left out, false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_unrecorded: Option<bool>,
    /// Of one about a capability: the places held as they were when an
    /// owner sealed them, each with its fingerprint once one is taken
    /// (`crate::sealed`). Left out, as the file says already: a window
    /// that does not know of it does not take it away. Empty takes the
    /// line out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed: Option<Vec<String>>,
}

/// Which of a folder's tables of rules an edit is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum As {
    /// `[[source]]`
    Source,
    /// `[[sink]]`
    Sink,
    /// `[[mark]]`
    Mark,
}

impl As {
    fn table(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Sink => "sink",
            Self::Mark => "mark",
        }
    }
}

/// The bounds `[look]` may say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Bound {
    /// Hops in a path.
    Depth,
    /// Of those, hops that hand back.
    Returns,
    /// Paths from one source to one sink.
    Each,
    /// Paths in all.
    Limit,
}

impl Bound {
    fn name(self) -> &'static str {
        match self {
            Self::Depth => "depth",
            Self::Returns => "returns",
            Self::Each => "each",
            Self::Limit => "limit",
        }
    }
}

/// One change to a folder's own rules.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    /// Opt into version 1 scope and authority validation for the whole file.
    VersionPolicy,
    /// Switches the rules of a name off, in every language: puts it in
    /// `disable`, after the last name there.
    Disable {
        /// The rule's name.
        name: String,
    },
    /// Switches them on again: takes the name out of `disable`.
    Enable {
        /// The rule's name.
        name: String,
    },
    /// Whether test files are looked through.
    Tests {
        /// `true` looks through them; `false` takes the line out.
        value: bool,
    },
    /// Whether the calls on a look's paths are put to the language
    /// servers: `servers = true` in `[look]`, or the line taken out.
    Servers {
        /// Whether they are.
        on: bool,
    },
    /// Sets a bound of `[look]`, or with no value takes it out.
    Look {
        /// Which.
        bound: Bound,
        /// What it is; none, the usual.
        value: Option<usize>,
    },
    /// Adds a rule, under the last of its table; or changes the one
    /// called `was` (or the rule's own name) where it is.
    Put {
        /// Its table.
        #[serde(rename = "as")]
        what: As,
        /// What it is to say.
        rule: RuleEntry,
        /// The name of the one changed, if it had another: a rule of
        /// that name not being there is refused.
        #[serde(default)]
        was: Option<String>,
    },
    /// Takes a rule out, with what it says. Nothing if it is not there.
    Remove {
        /// Its table.
        #[serde(rename = "as")]
        what: As,
        /// Its name.
        name: String,
    },
    /// Adds a requirement, or changes the one called `was` (or its own
    /// name) where it is.
    Require {
        /// What it is to say.
        requirement: RequirementEntry,
        /// The name of the one changed, if it had another.
        #[serde(default)]
        was: Option<String>,
    },
    /// Takes a requirement out. Nothing if it is not there.
    Unrequire {
        /// Its name.
        name: String,
    },
    /// Adds a capability of the folder's own (`[[capability]]`), under
    /// the last; or changes the one called `was` (or its own name)
    /// where it is. The table says what the entry says: a key the
    /// entry leaves out is taken out.
    Capability {
        /// What it is to say.
        capability: CapabilityEntry,
        /// The name of the one changed, if it had another.
        #[serde(default)]
        was: Option<String>,
    },
    /// Takes a capability of the folder's own out. Nothing if it is
    /// not there. One drift ships is then as drift ships it.
    Uncapability {
        /// Its name.
        name: String,
    },
    /// Sets the sanctioned ways of a capability, and leaves the rest
    /// of what the folder says of it. A capability the folder says
    /// nothing of yet (one drift ships) is given a table with its name;
    /// no places takes the line out, and the table with it if it then
    /// says only its name.
    Sanction {
        /// The capability's name.
        capability: String,
        /// The ways, each `file::function` or a file.
        places: Vec<String>,
    },
    /// Confirms a look-alike as a way of a capability: puts it among
    /// its `functions` (once), and out of its `dismissed`. A capability
    /// the folder says nothing of yet is given a table with its name.
    Confirm {
        /// The capability's name.
        capability: String,
        /// The function, `file::function`.
        place: String,
    },
    /// Dismisses a look-alike of a capability for good: puts it among
    /// its `dismissed` (once), by place, so that it is not suggested
    /// again wherever its lines move.
    Dismiss {
        /// The capability's name.
        capability: String,
        /// The function, `file::function`.
        place: String,
    },
    /// Claims a package for a capability: puts it among its `packages`
    /// (once) and out of its `dismissed_packages`, and each of `claims`
    /// among its `claims` (once) where it is said. A capability the
    /// folder says nothing of yet is given a table with its name.
    Claim {
        /// The capability's name.
        capability: String,
        /// The package, by the name it is imported by.
        package: String,
        /// The effects its calls are claimed by, where the capability's
        /// own roots would not do (`net`, for a database driver that
        /// reaches only a socket).
        #[serde(default)]
        claims: Vec<String>,
    },
    /// Dismisses a package suggested for a capability for good: puts it
    /// among its `dismissed_packages` (once).
    DismissPackage {
        /// The capability's name.
        capability: String,
        /// The package, by the name it is imported by.
        package: String,
    },
    /// Whether a package the folder's manifests list that its effects
    /// lock does not record blocks: `unrecorded = "block"` in
    /// `[packages]`, or the line taken out (and the table, if that
    /// leaves it empty).
    Unrecorded {
        /// Whether it blocks.
        block: bool,
    },
    /// Writes the fingerprint of a place a requirement seals
    /// (`crate::sealed`): the entry of `sealed` for the place says it,
    /// where it is; a place not sealed yet is added after the last.
    SealWay {
        /// The requirement's name.
        requirement: String,
        /// The place, as `sealed` writes it.
        place: String,
        /// The fingerprint of what is there (`crate::way_fingerprint`).
        fingerprint: String,
    },
    /// What the folder holds a check itself to: `key = "block"` in
    /// `[check]` (`unread`, `unsupported`, `truncated`), or the line
    /// taken out (and the table, if that leaves it empty).
    Check {
        /// Which: `unread`, `unsupported`, or `truncated`.
        key: String,
        /// Whether it blocks.
        block: bool,
    },
    /// What the folder holds of where its own code imports a package:
    /// `imports = "places"` or `"recorded"` in `[packages]`
    /// (`crate::imports`); `allow` takes the line out (and the table,
    /// if that leaves it empty).
    Imports {
        /// `places`, `recorded`, or `allow`.
        hold: String,
    },
    /// Says a path is not the folder's own code: adds it to `ignore`,
    /// after the last entry there. Nothing if it is there already.
    Ignore {
        /// The path, a glob from the folder (`vendor/**`); with `!`
        /// before it, one the folder says is its own.
        path: String,
    },
}

/// `text`, a `.drift/flow.toml`, with `edits` made to it in order.
///
/// # Errors
///
/// Why they could not be made: the text is not TOML, an edit is about
/// an entry that is not there or a value that is not what it should
/// be, or what they make is a file the engine would refuse. Then none
/// of them is made.
pub fn edit(text: &str, edits: &[Edit]) -> Result<String, String> {
    let mut document: DocumentMut = text.parse().map_err(|wrong: toml_edit::TomlError| {
        let line = wrong.span().map_or(1, |span| {
            text[..span.start.min(text.len())].matches('\n').count() + 1
        });
        format!("line {line}: {}", wrong.message())
    })?;
    for change in edits {
        apply(&mut document, change)?;
    }
    // The last name taken out takes the list with it, once every edit
    // is made: one put back by a later edit keeps its place.
    if document
        .get("disable")
        .and_then(Item::as_array)
        .is_some_and(Array::is_empty)
        && !text_says_empty_disable(text)
    {
        remove_key(&mut document, "disable");
    }
    let written = document.to_string();
    Project::parse(&written)?;
    Ok(written)
}

fn apply(document: &mut DocumentMut, change: &Edit) -> Result<(), String> {
    match change {
        Edit::Disable { name } => {
            let names = disable(document)?;
            if !names.iter().any(|value| value.as_str() == Some(name)) {
                names.push(name.as_str());
            }
        }
        Edit::Enable { name } => {
            let names = disable(document)?;
            names.retain(|value| value.as_str() != Some(name));
        }
        Edit::VersionPolicy => {
            if let Some(version) = document.get("policy_version")
                && version.as_integer() != Some(1)
            {
                return Err("Cannot replace another policy version".into());
            }
            set(document.as_table_mut(), "policy_version", Value::from(1));
        }
        Edit::Tests { value: true } => set(document.as_table_mut(), "tests", Value::from(true)),
        Edit::Tests { value: false } => remove_key(document, "tests"),
        Edit::Look { bound, value } => look(document, bound.name(), *value)?,
        Edit::Servers { on } => look_value(document, "servers", on.then(|| Value::from(true)))?,
        Edit::Unrecorded { block } => {
            packages_value(document, "unrecorded", block.then(|| Value::from("block")))?
        }
        Edit::SealWay {
            requirement,
            place,
            fingerprint,
        } => {
            let place = place.trim();
            let entry = format!("{place} {}", fingerprint.trim());
            if crate::sealed::sealed_entry(&entry) != (place, Some(fingerprint.trim())) {
                return Err(format!(
                    "\"{fingerprint}\" is no fingerprint of a sealed place: it is what drift \
                     takes of one"
                ));
            }
            let table = tables(document, "require")?
                .and_then(|tables| find(tables, requirement))
                .ok_or_else(|| {
                    format!(
                        "there is no requirement called \"{requirement}\" to seal a place of: it \
                         was changed or taken out meanwhile"
                    )
                })?;
            if table.get("sealed").is_none() {
                table.insert("sealed", Item::Value(Value::Array(Array::new())));
            }
            let sealed = table
                .get_mut("sealed")
                .and_then(Item::as_array_mut)
                .ok_or_else(|| {
                    format!(
                        "sealed of the requirement \"{requirement}\" is not a list of places: it \
                         is left as it is written"
                    )
                })?;
            let had = sealed.iter().position(|value| {
                value
                    .as_str()
                    .is_some_and(|had| crate::sealed::sealed_entry(had).0 == place)
            });
            match had {
                Some(at) => {
                    if sealed.get(at).and_then(Value::as_str) != Some(entry.as_str()) {
                        sealed.replace(at, entry.as_str());
                    }
                }
                None => sealed.push(entry.as_str()),
            }
        }
        Edit::Check { key, block } => {
            if !["unread", "unsupported", "truncated"].contains(&key.as_str()) {
                return Err(format!(
                    "[check] has no {key}: it holds unread, unsupported, and truncated"
                ));
            }
            table_value(document, "check", key, block.then(|| Value::from("block")))?;
        }
        Edit::Imports { hold } => {
            let hold = crate::imports::Imports::of(hold)
                .ok_or_else(|| format!("imports is \"{hold}\": it is places, recorded or allow"))?;
            packages_value(
                document,
                "imports",
                (hold != crate::imports::Imports::Allow).then(|| Value::from(hold.word())),
            )?;
        }
        Edit::Ignore { path } => {
            let path = path.trim();
            if path.trim_start_matches('!').trim().is_empty() {
                return Err("ignore takes a path: it names nothing".to_string());
            }
            if document.get("ignore").is_none() {
                document.insert("ignore", Item::Value(Value::Array(Array::new())));
            }
            let paths = document
                .get_mut("ignore")
                .and_then(Item::as_array_mut)
                .ok_or_else(|| {
                    "ignore is not a list of paths: it is left as it is written".to_string()
                })?;
            if !paths
                .iter()
                .any(|value| value.as_str().map(str::trim) == Some(path))
            {
                paths.push(path);
            }
        }
        Edit::Put { what, rule, was } => put(document, *what, rule, was.as_deref())?,
        Edit::Remove { what, name } => {
            if let Some(tables) = tables(document, what.table())? {
                tables.retain(|table| named(table) != Some(name));
                if tables.is_empty() {
                    document.remove(what.table());
                }
            }
        }
        Edit::Require { requirement, was } => require(document, requirement, was.as_deref())?,
        Edit::Unrequire { name } => {
            if let Some(tables) = tables(document, "require")? {
                tables.retain(|table| named(table) != Some(name));
                if tables.is_empty() {
                    document.remove("require");
                }
            }
        }
        Edit::Capability { capability, was } => capable(document, capability, was.as_deref())?,
        Edit::Uncapability { name } => uncapable(document, name)?,
        Edit::Sanction { capability, places } => sanction(document, capability, places)?,
        Edit::Confirm { capability, place } => listed(document, capability, place, true)?,
        Edit::Dismiss { capability, place } => listed(document, capability, place, false)?,
        Edit::Claim {
            capability,
            package,
            claims,
        } => claimed(document, capability, package, claims)?,
        Edit::DismissPackage {
            capability,
            package,
        } => {
            let package = package_named(package)?;
            let table = capability_table(document, capability)?;
            let mut list = strings(table, "dismissed_packages");
            if !list.iter().any(|had| had.trim() == package) {
                list.push(package.to_string());
            }
            set(table, "dismissed_packages", words(&list));
        }
    }
    Ok(())
}

/// Whether `text` itself has an empty `disable`, which is a person's
/// to keep.
fn text_says_empty_disable(text: &str) -> bool {
    text.parse::<DocumentMut>().ok().is_some_and(|document| {
        document
            .get("disable")
            .and_then(Item::as_array)
            .is_some_and(Array::is_empty)
    })
}

/// Takes out a key of the file's own, and hands the comments written
/// above it to what comes after: they may be the file's, not the key's.
fn remove_key(document: &mut DocumentMut, key: &str) {
    let above = document
        .as_table_mut()
        .key_mut(key)
        .and_then(|key| {
            key.leaf_decor()
                .prefix()
                .and_then(|raw| raw.as_str().map(str::to_owned))
        })
        .filter(|above| above.contains('#'));
    document.remove(key);
    let Some(above) = above else { return };
    let root = document.as_table_mut();
    // The next key of the file's own, if there is one.
    let next_key = root
        .iter()
        .find(|(_, item)| item.is_value())
        .map(|(key, _)| key.to_owned());
    if let Some(next) = next_key
        && let Some(mut next) = root.key_mut(&next)
    {
        let was = next
            .leaf_decor()
            .prefix()
            .and_then(|raw| raw.as_str().map(str::to_owned))
            .unwrap_or_default();
        next.leaf_decor_mut().set_prefix(format!("{above}{was}"));
        return;
    }
    // Otherwise the first table.
    let mut first: Option<&mut Table> = None;
    for (_, item) in root.iter_mut() {
        let candidates: Vec<&mut Table> = match item {
            Item::Table(table) => vec![table],
            Item::ArrayOfTables(tables) => tables.iter_mut().collect(),
            _ => Vec::new(),
        };
        for table in candidates {
            let earlier = first
                .as_ref()
                .is_none_or(|first| table.position() < first.position());
            if earlier {
                first = Some(table);
            }
        }
    }
    if let Some(table) = first {
        let was = table
            .decor()
            .prefix()
            .and_then(|raw| raw.as_str().map(str::to_owned))
            .unwrap_or_default();
        table.decor_mut().set_prefix(format!("{above}{was}"));
    }
}

/// The `disable` list, made if there is none: above the file's first
/// table, as a key of the file's own is.
fn disable(document: &mut DocumentMut) -> Result<&mut Array, String> {
    if document.get("disable").is_none() {
        document.insert("disable", Item::Value(Value::Array(Array::new())));
    }
    document
        .get_mut("disable")
        .and_then(Item::as_array_mut)
        .ok_or_else(|| "disable is not a list of names: it is left as it is written".to_string())
}

/// The tables of `name` (`[[sink]]`), if there are any.
fn tables<'a>(
    document: &'a mut DocumentMut,
    name: &str,
) -> Result<Option<&'a mut ArrayOfTables>, String> {
    match document.get_mut(name) {
        None => Ok(None),
        Some(item) => item
            .as_array_of_tables_mut()
            .map(Some)
            .ok_or_else(|| format!("{name} is not a list of [[{name}]] tables")),
    }
}

/// The tables of `name`, made if there are none.
fn tables_made<'a>(
    document: &'a mut DocumentMut,
    name: &str,
) -> Result<&'a mut ArrayOfTables, String> {
    if document.get(name).is_none() {
        document.insert(name, Item::ArrayOfTables(ArrayOfTables::new()));
    }
    Ok(tables(document, name)?.expect("just made"))
}

fn named(table: &Table) -> Option<&str> {
    table.get("name").and_then(Item::as_str)
}

/// The table of `tables` called `name`.
fn find<'a>(tables: &'a mut ArrayOfTables, name: &str) -> Option<&'a mut Table> {
    tables.iter_mut().find(|table| named(table) == Some(name))
}

/// Sets `key` of `table` to `value`, leaving it as written if it says
/// that already, and keeping its comments if not.
fn set(table: &mut Table, key: &str, value: Value) {
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) if same(old, &value) => {}
        Some(old) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

/// Sets `key` of `table` if `value` is something, and takes it out if
/// not.
fn set_or_remove(table: &mut Table, key: &str, value: Option<Value>) {
    match value {
        Some(value) => set(table, key, value),
        None => {
            table.remove(key);
        }
    }
}

/// Whether two values say the same, however each is written.
fn same(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::String(one), Value::String(other)) => one.value() == other.value(),
        (Value::Integer(one), Value::Integer(other)) => one.value() == other.value(),
        (Value::Boolean(one), Value::Boolean(other)) => one.value() == other.value(),
        (Value::Array(one), Value::Array(other)) => {
            one.len() == other.len() && one.iter().zip(other.iter()).all(|(a, b)| same(a, b))
        }
        (Value::InlineTable(one), Value::InlineTable(other)) => {
            one.len() == other.len()
                && one
                    .iter()
                    .all(|(key, value)| other.get(key).is_some_and(|theirs| same(value, theirs)))
        }
        _ => false,
    }
}

fn words(words: &[String]) -> Value {
    Value::Array(words.iter().map(String::as_str).collect())
}

fn text(text: Option<&String>) -> Option<Value> {
    text.map(|text| Value::from(text.as_str()))
}

fn put(
    document: &mut DocumentMut,
    what: As,
    rule: &RuleEntry,
    was: Option<&str>,
) -> Result<(), String> {
    let tables = tables_made(document, what.table())?;
    let table = match (find(tables, was.unwrap_or(&rule.name)), was) {
        (Some(table), _) => table,
        (None, Some(was)) => {
            return Err(format!(
                "there is no {} called \"{was}\" to change: it was changed or taken out meanwhile",
                what.table()
            ));
        }
        (None, None) => {
            tables.push(Table::new());
            tables.iter_mut().last().expect("just pushed")
        }
    };
    set(table, "name", Value::from(rule.name.as_str()));
    set(table, "kind", Value::from(rule.kind.as_str()));
    set_or_remove(table, "framework", text(rule.framework.as_ref()));
    set_or_remove(table, "language", text(rule.language.as_ref()));
    set_or_remove(table, "query", text(rule.query.as_ref()));
    set_or_remove(
        table,
        "symbols",
        (!rule.symbols.is_empty()).then(|| words(&rule.symbols)),
    );
    set_or_remove(
        table,
        "defined",
        rule.defined.as_ref().map(|at| {
            let mut inline = InlineTable::new();
            inline.insert("file", Value::from(at.file.as_str()));
            inline.insert("line", Value::from(i64::from(at.line)));
            Value::InlineTable(inline)
        }),
    );
    set_or_remove(
        table,
        "argument",
        rule.argument
            .map(|at| Value::from(i64::try_from(at).unwrap_or(i64::MAX))),
    );
    set_or_remove(table, "builds", rule.builds.then(|| Value::from(true)));
    Ok(())
}

// Only change fields the caller provided. Project::parse validates the
// entire result including parent restrictions before anything is written.
fn update_policy(table: &mut Table, entry: &RequirementEntry) -> Result<(), String> {
    use crate::policy::{Layer, Mode};
    if entry.root.is_some() && entry.scope.is_none() {
        return Err("A root needs its scope".into());
    }
    if let Some(scope) = entry.scope {
        let layer = match scope {
            Layer::Organization => "organization",
            Layer::Repository => "repository",
            Layer::Module => "module",
            Layer::Directory => "directory",
        };
        set(table, "scope", Value::from(layer));
        set_or_remove(
            table,
            "root",
            text(entry.root.as_ref().filter(|s| !s.is_empty())),
        );
    }
    if let Some(authority) = &entry.authority {
        let mode = match authority.mode {
            Mode::Mandatory => "mandatory",
            Mode::Overridable => "overridable",
            Mode::Delegable => "delegable",
        };
        let mut fields = InlineTable::new();
        fields.insert("mode", Value::from(mode));
        fields.insert(
            "approvals",
            Value::from(i64::try_from(authority.approvals).map_err(|_| "Invalid approval count")?),
        );
        fields.insert("separate", Value::from(authority.separate));
        if !authority.delegates.is_empty() {
            fields.insert("delegates", words(&authority.delegates));
        }
        set(table, "authority", Value::InlineTable(fields));
    }
    if let Some(enabled) = entry.secure {
        set_or_remove(table, "secure", enabled.then(|| Value::from(true)));
    }
    Ok(())
}

fn require(
    document: &mut DocumentMut,
    requirement: &RequirementEntry,
    was: Option<&str>,
) -> Result<(), String> {
    let tables = tables_made(document, "require")?;
    let table = match (find(tables, was.unwrap_or(&requirement.name)), was) {
        (Some(table), _) => table,
        (None, Some(was)) => {
            return Err(format!(
                "there is no requirement called \"{was}\" to change: it was changed or taken out \
                 meanwhile"
            ));
        }
        (None, None) => {
            tables.push(Table::new());
            tables.iter_mut().last().expect("just pushed")
        }
    };
    set(table, "name", Value::from(requirement.name.as_str()));
    update_policy(table, requirement)?;
    if requirement.capability.is_some() {
        // About where a capability is done: not about paths, nor the
        // calls of a mark.
        for key in ["from", "to", "through", "by", "calls"] {
            table.remove(key);
        }
        set_or_remove(table, "capability", text(requirement.capability.as_ref()));
        set(table, "only_in", words(&requirement.only_in));
        set_or_remove(
            table,
            "no_unrecorded",
            (requirement.no_unrecorded == Some(true)).then(|| Value::from(true)),
        );
        if let Some(frozen) = &requirement.frozen {
            let mut rows = Array::new();
            for helper in frozen {
                let mut table = InlineTable::new();
                table.insert("helper", Value::from(helper.helper.as_str()));
                table.insert("callers", words(&helper.callers));
                rows.push(Value::InlineTable(table));
            }
            set_or_remove(
                table,
                "frozen",
                (!rows.is_empty()).then_some(Value::Array(rows)),
            );
        }
        if let Some(sealed) = &requirement.sealed {
            set_or_remove(table, "sealed", (!sealed.is_empty()).then(|| words(sealed)));
        }
    } else if requirement.calls.is_some() {
        // About where calls are: not about paths.
        for key in [
            "from",
            "to",
            "through",
            "by",
            "capability",
            "no_unrecorded",
            "sealed",
        ] {
            table.remove(key);
        }
        set_or_remove(table, "calls", text(requirement.calls.as_ref()));
        set(table, "only_in", words(&requirement.only_in));
    } else {
        for key in ["calls", "only_in", "capability", "no_unrecorded", "sealed"] {
            table.remove(key);
        }
        set_or_remove(
            table,
            "from",
            (!requirement.from.trim().is_empty()).then(|| Value::from(requirement.from.as_str())),
        );
        set(table, "to", Value::from(requirement.to.as_str()));
        set_or_remove(table, "through", text(requirement.through.as_ref()));
    }
    set_or_remove(table, "message", text(requirement.message.as_ref()));
    if let Some(by) = requirement.by
        && requirement.calls.is_none()
        && requirement.capability.is_none()
    {
        set_or_remove(
            table,
            "by",
            (by == By::Value).then(|| Value::from(By::Value.word())),
        );
    }
    Ok(())
}

/// Sets a bound of `[look]`, or takes it out, and the table with its
/// last bound.
fn look(document: &mut DocumentMut, bound: &str, value: Option<usize>) -> Result<(), String> {
    if let (Some(value), Some((least, most))) = (value, Look::range(bound))
        && !(least..=most).contains(&value)
    {
        return Err(format!(
            "[look] {bound} is from {least} to {most}, not {value}"
        ));
    }
    look_value(
        document,
        bound,
        value.map(|value| Value::from(i64::try_from(value).unwrap_or(i64::MAX))),
    )
}

/// Sets `key` of `[look]` to `value`, or takes it out, and the table
/// with its last key.
fn look_value(document: &mut DocumentMut, key: &str, value: Option<Value>) -> Result<(), String> {
    if document.get("look").is_none() {
        if value.is_none() {
            return Ok(());
        }
        let mut table = Table::new();
        // Over the rules, where it is seen first.
        table.set_position(Some(-1));
        document.insert("look", Item::Table(table));
    }
    let table = document
        .get_mut("look")
        .and_then(Item::as_table_mut)
        .ok_or_else(|| "look is not a [look] table: it is left as it is written".to_string())?;
    set_or_remove(table, key, value);
    if table.is_empty() {
        document.remove("look");
    }
    Ok(())
}

/// Sets `key` of `[packages]`, or with no value takes it out, and the
/// table with it if that leaves it empty. A new table goes after what
/// the file says.
fn packages_value(
    document: &mut DocumentMut,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    table_value(document, "packages", key, value)
}

/// Sets `key` of the table `name` to `value`, or takes it out; and
/// the table, if that leaves it empty.
fn table_value(
    document: &mut DocumentMut,
    name: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    if document.get(name).is_none() {
        if value.is_none() {
            return Ok(());
        }
        document.insert(name, Item::Table(Table::new()));
    }
    let table = document
        .get_mut(name)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| format!("{name} is not a [{name}] table: it is left as it is written"))?;
    set_or_remove(table, key, value);
    if table.is_empty() {
        document.remove(name);
    }
    Ok(())
}

/// The table of the folder's capabilities, as the file names it.
const CAPABILITY: &str = "capability";

/// Adds a capability, or changes the one called `was` (or its own
/// name) where it is.
fn capable(
    document: &mut DocumentMut,
    entry: &CapabilityEntry,
    was: Option<&str>,
) -> Result<(), String> {
    let tables = tables_made(document, CAPABILITY)?;
    let table = match (find(tables, was.unwrap_or(&entry.name)), was) {
        (Some(table), _) => table,
        (None, Some(was)) => {
            return Err(format!(
                "there is no capability called \"{was}\" to change: it was changed or taken out \
                 meanwhile"
            ));
        }
        (None, None) => {
            tables.push(Table::new());
            tables.iter_mut().last().expect("just pushed")
        }
    };
    set(table, "name", Value::from(entry.name.as_str()));
    set_or_remove(table, "title", text(entry.title.as_ref()));
    set_or_remove(table, "does", text(entry.does.as_ref()));
    set_or_remove(
        table,
        "effects",
        entry.effects.as_ref().map(|effects| words(effects)),
    );
    set_or_remove(
        table,
        "except",
        entry.except.as_ref().map(|except| words(except)),
    );
    set_or_remove(table, "quiet", entry.quiet.map(Value::from));
    for (key, places) in [
        ("functions", &entry.functions),
        ("sanctioned", &entry.sanctioned),
    ] {
        set_or_remove(table, key, (!places.is_empty()).then(|| words(places)));
    }
    set_or_remove(
        table,
        "weight",
        entry.weight.map(|weight| Value::from(i64::from(weight))),
    );
    set_or_remove(
        table,
        "packages",
        (!entry.packages.is_empty()).then(|| words(&entry.packages)),
    );
    set_or_remove(
        table,
        "claims",
        entry.claims.as_ref().map(|claims| words(claims)),
    );
    set_or_remove(table, "fingerprint", text(entry.fingerprint.as_ref()));
    set_or_remove(
        table,
        "dismissed",
        (!entry.dismissed.is_empty()).then(|| words(&entry.dismissed)),
    );
    set_or_remove(table, "words", entry.words.as_ref().map(|said| words(said)));
    set_or_remove(
        table,
        "dismissed_packages",
        (!entry.dismissed_packages.is_empty()).then(|| words(&entry.dismissed_packages)),
    );
    Ok(())
}

/// The table of the capability called `name`, made with its name if
/// the folder says nothing of it yet.
fn capability_table<'a>(
    document: &'a mut DocumentMut,
    name: &str,
) -> Result<&'a mut Table, String> {
    let tables = tables_made(document, CAPABILITY)?;
    if find(tables, name).is_none() {
        tables.push(Table::new());
        let table = tables.iter_mut().last().expect("just pushed");
        set(table, "name", Value::from(name));
    }
    Ok(find(tables, name).expect("there or just made"))
}

/// The strings of the list `key` of `table`.
fn strings(table: &Table, key: &str) -> Vec<String> {
    table
        .get(key)
        .and_then(Item::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// `package` trimmed, if it is a package's name as a capability's
/// `packages` writes one.
fn package_named(package: &str) -> Result<&str, String> {
    let package = package.trim();
    if package.is_empty() || package.contains(char::is_whitespace) {
        return Err(format!(
            "\"{package}\" is not a package: a package is the name it is imported by (\"httpx\")"
        ));
    }
    Ok(package)
}

/// Puts `package` among the `packages` of the capability called
/// `name` and out of its `dismissed_packages`, and `claims` among its
/// `claims`.
fn claimed(
    document: &mut DocumentMut,
    name: &str,
    package: &str,
    claims: &[String],
) -> Result<(), String> {
    let package = package_named(package)?;
    let table = capability_table(document, name)?;
    let mut packages = strings(table, "packages");
    if !packages.iter().any(|had| had.trim() == package) {
        packages.push(package.to_string());
    }
    set(table, "packages", words(&packages));
    let dismissed: Vec<String> = strings(table, "dismissed_packages")
        .into_iter()
        .filter(|had| had.trim() != package)
        .collect();
    set_or_remove(
        table,
        "dismissed_packages",
        (!dismissed.is_empty()).then(|| words(&dismissed)),
    );
    if !claims.is_empty() {
        let mut had = strings(table, "claims");
        for claim in claims {
            if !had.contains(claim) {
                had.push(claim.clone());
            }
        }
        set(table, "claims", words(&had));
    }
    Ok(())
}

/// Puts `place` among the `functions` of the capability called `name`
/// (`confirm`) and out of its `dismissed`, or among its `dismissed`
/// and out of nothing else.
fn listed(
    document: &mut DocumentMut,
    name: &str,
    place: &str,
    confirm: bool,
) -> Result<(), String> {
    let place = place.trim();
    if place.is_empty() || !place.contains("::") {
        return Err(format!(
            "\"{place}\" is not a function: a look-alike is written file::function"
        ));
    }
    let tables = tables_made(document, CAPABILITY)?;
    let table = match find(tables, name) {
        Some(table) => table,
        None => {
            tables.push(Table::new());
            let table = tables.iter_mut().last().expect("just pushed");
            set(table, "name", Value::from(name));
            table
        }
    };
    let read = |table: &Table, key: &str| -> Vec<String> {
        table
            .get(key)
            .and_then(Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    let key = if confirm { "functions" } else { "dismissed" };
    let mut list = read(table, key);
    if !list.iter().any(|had| had.trim() == place) {
        list.push(place.to_string());
    }
    set(table, key, words(&list));
    if confirm {
        let dismissed: Vec<String> = read(table, "dismissed")
            .into_iter()
            .filter(|had| had.trim() != place)
            .collect();
        set_or_remove(
            table,
            "dismissed",
            (!dismissed.is_empty()).then(|| words(&dismissed)),
        );
    }
    Ok(())
}

/// Takes the capability called `name` out, and the list with its
/// last.
fn uncapable(document: &mut DocumentMut, name: &str) -> Result<(), String> {
    if let Some(tables) = tables(document, CAPABILITY)? {
        tables.retain(|table| named(table) != Some(name));
        if tables.is_empty() {
            document.remove(CAPABILITY);
        }
    }
    Ok(())
}

/// Sets the sanctioned ways of the capability called `name`.
fn sanction(document: &mut DocumentMut, name: &str, places: &[String]) -> Result<(), String> {
    if places.is_empty() {
        // Nothing to take out of a table that is not there.
        let only_name = match tables(document, CAPABILITY)? {
            None => return Ok(()),
            Some(tables) => match find(tables, name) {
                None => return Ok(()),
                Some(table) => {
                    table.remove("sanctioned");
                    table.iter().all(|(key, _)| key == "name")
                }
            },
        };
        if only_name {
            uncapable(document, name)?;
        }
        return Ok(());
    }
    let tables = tables_made(document, CAPABILITY)?;
    let table = match find(tables, name) {
        Some(table) => table,
        None => {
            tables.push(Table::new());
            let table = tables.iter_mut().last().expect("just pushed");
            set(table, "name", Value::from(name));
            table
        }
    };
    set(table, "sanctioned", words(places));
    Ok(())
}
