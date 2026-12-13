//! The census: how a folder does each thing today, before anything is
//! required of it.
//!
//! A family is the marks of one kind: `cipher`, `password-hash`, and
//! the rest the packs once listed, which are made now of the calls
//! that carry each one's capability (`crate::families`), `deserialize`,
//! which the packs still ship, and whatever marks a folder adds. For each
//! family with a call in the folder, [`census`] says every **way** the
//! folder does it: each function that calls the family itself, with
//! the calls it makes and how many calls there are of *it* elsewhere
//! in the folder, by the call resolution a look uses (imports, a
//! language server's answers, names). A function others call is a
//! wrapper, and the one most of the folder calls is most likely the
//! sanctioned one; a function nobody calls, and the top of a file, is
//! a direct use. "Encryption is done four ways" is four of these.
//!
//! [`propose`] says what choosing one would write: an Only Here
//! requirement (`crate::only`) that the family is called only there,
//! a mark tied to the chosen definition, and each call that breaks the
//! requirement today, by the fingerprint a check gives it, so that
//! what is there already can be accepted and only what is new blocks.
//! It writes nothing.
//!
//! A call counted as a caller is one a look would follow. Where that
//! was worked out by name alone from another file, or the name is one
//! several functions have, it is counted and said as not sure
//! (`unsure`): a number to read, never a reason to block.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::catalog::{Defined, Project, names_rule};
use crate::check::{Broken, check};
use crate::config::{As, Edit, RequirementEntry, RuleEntry};
use crate::graph::{Bounds, File, Known, Map, Node, Resolved, Target, imports_known};
use crate::only::{callee, inside, shown, written_in};
use crate::{Call, Place, Requirement, Site};

/// The kind of the mark that choosing a sanctioned way writes. It is
/// the answer, not a family: the census leaves it out.
pub const SANCTIONED: &str = "sanctioned";

/// The most of a way's own calls, and of the calls of it, that are
/// listed: the counts are of all of them.
const MOST_DIRECT: usize = 20;
const MOST_CALLERS: usize = 5;

/// The families (those made of capabilities, and `deserialize`, which
/// the packs ship), in the order they are said: its kind, what a
/// person calls it, and what it is to do, after "one way to".
const FAMILIES: [(&str, &str, &str); 9] = [
    ("cipher", "Encryption", "encrypt"),
    ("password-hash", "Password hashing", "hash a password"),
    ("hash", "Hashing", "hash"),
    ("token", "Tokens", "make and check a token"),
    ("random", "Randomness", "get randomness"),
    (
        "sql-connect",
        "Database connections",
        "connect to the database",
    ),
    ("http-client", "HTTP clients", "call out over HTTP"),
    ("subprocess", "Subprocesses", "run another program"),
    ("deserialize", "Unsafe loading", "load what was serialized"),
];

/// What a person calls the family `kind`: "Encryption" for `cipher`,
/// and the kind itself for one the packs do not ship.
#[must_use]
pub fn family_title(kind: &str) -> String {
    FAMILIES
        .iter()
        .find(|(known, _, _)| *known == kind)
        .map_or_else(|| kind.to_string(), |(_, title, _)| (*title).to_string())
}

/// What the family `kind` is to do, as it follows "one way to":
/// "encrypt" for `cipher`.
fn family_does(kind: &str) -> String {
    FAMILIES
        .iter()
        .find(|(known, _, _)| *known == kind)
        .map_or_else(
            || format!("call {kind}"),
            |(_, _, does)| (*does).to_string(),
        )
}

/// Whether a way is a function others call, or a use where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WayKind {
    /// A function of the folder's that calls the family and is itself
    /// called elsewhere in the folder.
    Wrapper,
    /// The family called at the top of a file, or in a function no
    /// call in the folder is worked out to be to.
    Direct,
}

impl WayKind {
    /// How it is written out.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Wrapper => "wrapper",
            Self::Direct => "direct",
        }
    }
}

/// One call of a family, made by a way itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Direct {
    /// What is called, as it is written: `Fernet`, `AES.new`.
    pub callee: String,
    /// What is called with what it is sent to, to show: Ruby's
    /// `OpenSSL::Cipher.new`, whose `callee` is `new`.
    pub shown: String,
    /// The rule that makes it one of the family.
    pub rule: String,
    /// Where it is.
    pub at: Place,
    /// Its line, to show.
    pub text: String,
}

/// One call of a way's function, from elsewhere in the folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Caller {
    /// The file the call is in.
    pub file: String,
    /// The function it is in: the nearest with a name. None at the top
    /// of a file.
    pub function: Option<String>,
    /// Where what is called is written.
    pub at: Place,
    /// Whether drift is not sure the call is to this function: it was
    /// matched by name alone from another file, or several functions
    /// have the name.
    pub unsure: bool,
}

/// One manner in which a folder does what a family is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Way {
    /// Whether it is a wrapper or a direct use.
    pub kind: WayKind,
    /// The function, with what it is written in (`Vault.seal`). None
    /// for the top of a file.
    pub function: Option<String>,
    /// The file it is in, from the folder.
    pub file: String,
    /// The place as a requirement's `only_in` writes it:
    /// `file::function`, or the file for the top of one.
    pub place: String,
    /// Where the function's name is. None for the top of a file.
    pub at: Option<Place>,
    /// How many calls of the family it makes itself.
    pub calls: usize,
    /// Those calls, the first few.
    pub direct: Vec<Direct>,
    /// How many calls there are of it elsewhere in the folder, as a
    /// look would follow them.
    pub callers: usize,
    /// How many of those drift is not sure are to it.
    pub unsure: usize,
    /// The first few of them, in the order of the files.
    pub caller_sites: Vec<Caller>,
}

/// How often one thing of a family is called.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Callee {
    /// What is called, as it is written.
    pub callee: String,
    /// What is called with what it is sent to, to show: two of one
    /// `callee` sent to two things are two of these.
    pub shown: String,
    /// How many times.
    pub calls: usize,
}

/// One family, and every way the folder does it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Family {
    /// The marks' kind: `cipher`.
    pub kind: String,
    /// What a person calls it: "Encryption".
    pub title: String,
    /// The capability a family the packs once listed is read as now
    /// (`encryption`, `crate::families`); none for a mark's own kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// How many calls of the family itself the folder makes.
    pub calls: usize,
    /// How many places the folder does it: the calls of each wrapper,
    /// and the calls of the family made outside any.
    pub uses: usize,
    /// The ways, the most called first.
    pub ways: Vec<Way>,
    /// The rules whose calls were found, by name.
    pub libraries: Vec<String>,
    /// What is called, as it is written, the most called first: four
    /// ways to encrypt are often four of these.
    pub callees: Vec<Callee>,
}

/// How a folder does each thing today.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Census {
    /// Each family with a call in the folder: the packs' in one order,
    /// then the folder's own by name.
    pub families: Vec<Family>,
}

/// What is gathered of one way before it is counted.
struct Gathered<'a> {
    file: usize,
    function: Option<usize>,
    sites: Vec<&'a Site>,
}

/// What is gathered of one family.
#[derive(Default)]
struct Group<'a> {
    rules: Vec<String>,
    /// By what is shown, then what is called.
    callees: BTreeMap<(String, String), usize>,
    ways: Vec<Gathered<'a>>,
}

/// The function a call of a family is counted under: the outermost
/// function with a name that it is written in, so that a closure's
/// call is its function's. None at the top of a file.
fn owner(file: &File, site: &Site) -> Option<usize> {
    let mut found: Option<usize> = None;
    for (index, function) in file.facts.functions.iter().enumerate() {
        let around = !function.name.is_empty()
            && function.bytes.start <= site.bytes.start
            && site.bytes.end <= function.bytes.end;
        if around
            && found.is_none_or(|had| file.facts.functions[had].bytes.len() < function.bytes.len())
        {
            found = Some(index);
        }
    }
    found
}

/// Whether a call worked out to be to one function is surely to it:
/// by an import, a server, or a name in its own file; or, in a
/// language whose imports are not read, by a bare name only one
/// function has.
pub(crate) fn sure(target: &Target, call: &Call, family: &str) -> bool {
    if target.exact {
        // Worked out by where the language says names are: sure where
        // that says one function.
        return matches!(
            target.resolved,
            Resolved::Name { candidates: 1, .. } | Resolved::Import { candidates: 1 }
        );
    }
    match target.resolved {
        Resolved::Written => true,
        Resolved::Import { candidates } | Resolved::Server { candidates } => candidates == 1,
        Resolved::Name {
            candidates,
            same_file,
        } => {
            // Bare, and sent to nothing: where what is called is kept
            // as the method's name alone (Ruby), what it is sent to
            // is written before it.
            let sent = call.arguments.start.saturating_sub(call.callee.len()) > call.bytes.start;
            let bare = !sent && !call.callee.contains(['.', ':']);
            candidates == 1 && (same_file || (bare && !imports_known(family)))
        }
    }
}

/// The name of the nearest function with one that `node` is, or is
/// written in.
fn named(map: &Map, files: &[File], mut node: Node) -> Option<String> {
    loop {
        let index = node.function?;
        let name = &files[node.file].facts.functions[index].name;
        if !name.is_empty() {
            return Some(name.clone());
        }
        node.function = map.outer[node.file][index];
    }
}

/// How the folder read into `files` does each thing: for each family
/// (of `kinds`, if given) with a call there, every way it is done. The
/// calls `known` is about are taken to reach what a language server
/// said they do.
#[must_use]
pub fn census(
    files: &[File],
    bounds: &Bounds,
    known: &[Known],
    kinds: Option<&[String]>,
) -> Census {
    let mut groups: BTreeMap<&str, Group> = BTreeMap::new();
    for (index, file) in files.iter().enumerate() {
        // A place two rules of one kind find is one call.
        let mut seen: Vec<(&str, usize, usize)> = Vec::new();
        for site in &file.facts.marks {
            let kind = site.kind.as_str();
            if kind == SANCTIONED || kinds.is_some_and(|kinds| !kinds.iter().any(|k| k == kind)) {
                continue;
            }
            let group = groups.entry(kind).or_default();
            if !group.rules.contains(&site.rule) {
                group.rules.push(site.rule.clone());
            }
            let place = (kind, site.bytes.start, site.bytes.end);
            if seen.contains(&place) {
                continue;
            }
            seen.push(place);
            *group
                .callees
                .entry((shown(file, site), callee(file, site)))
                .or_default() += 1;
            let function = owner(file, site);
            match group
                .ways
                .iter_mut()
                .find(|way| way.file == index && way.function == function)
            {
                Some(way) => way.sites.push(site),
                None => group.ways.push(Gathered {
                    file: index,
                    function,
                    sites: vec![site],
                }),
            }
        }
    }
    if groups.is_empty() {
        return Census::default();
    }
    let map = Map::new(files, bounds, known);
    let mut families: Vec<Family> = groups
        .into_iter()
        .map(|(kind, group)| family(files, &map, kind, group))
        .collect();
    let rank = |kind: &str| {
        FAMILIES
            .iter()
            .position(|(known, _, _)| *known == kind)
            .unwrap_or(FAMILIES.len())
    };
    families.sort_by(|a, b| {
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then_with(|| a.kind.cmp(&b.kind))
    });
    Census { families }
}

fn family(files: &[File], map: &Map, kind: &str, group: Group) -> Family {
    let mut ways: Vec<Way> = group
        .ways
        .iter()
        .map(|gathered| way(files, map, gathered))
        .collect();
    ways.sort_by(|a, b| {
        // The calls drift is sure of say most: a name half the
        // folder's methods have (`update`, `start`) is not the way
        // most of it goes.
        (b.callers - b.unsure)
            .cmp(&(a.callers - a.unsure))
            .then_with(|| b.callers.cmp(&a.callers))
            .then_with(|| b.calls.cmp(&a.calls))
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.function.cmp(&b.function))
    });
    let mut callees: Vec<Callee> = group
        .callees
        .into_iter()
        .map(|((shown, callee), calls)| Callee {
            callee,
            shown,
            calls,
        })
        .collect();
    callees.sort_by(|a, b| b.calls.cmp(&a.calls).then_with(|| a.shown.cmp(&b.shown)));
    let mut libraries = group.rules;
    libraries.sort();
    Family {
        kind: kind.to_string(),
        title: family_title(kind),
        capability: crate::families::retired(kind).map(|family| family.capability.to_string()),
        calls: ways.iter().map(|way| way.calls).sum(),
        uses: ways
            .iter()
            .map(|way| match way.kind {
                WayKind::Wrapper => way.callers,
                WayKind::Direct => way.calls,
            })
            .sum(),
        ways,
        libraries,
        callees,
    }
}

/// Whether `call`, written in the file `from` and matched to
/// `function` of `file` by its name alone, is written as a call of
/// something else: of a module the calling file imports that is not
/// `file` (`json.loads` is not `signing.py`'s `loads`), or of another
/// type than the one `function` is written in (`HeaderMap::new()` is
/// not `impl Client`'s `new`).
pub(crate) fn anothers(call: &Call, from: &File, file: &File, function: &crate::Function) -> bool {
    let callee: String = call.callee.chars().filter(|c| !c.is_whitespace()).collect();
    let callee = callee.replace("?.", ".").replace("::", ".");
    let mut parts: Vec<&str> = callee.split('.').collect();
    if parts.len() < 2 {
        return false;
    }
    parts.pop();
    let (head, on) = (parts[0], parts[parts.len() - 1]);
    let named =
        |text: &str| !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
    if let Some(import) = from
        .facts
        .imports
        .iter()
        .find(|import| import.local == head)
    {
        // What the import is of, by its last name, against the file's.
        let path = std::path::Path::new(&file.path);
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        let stem = if matches!(stem, "__init__" | "index" | "mod" | "lib") {
            path.parent()
                .and_then(|folder| folder.file_name())
                .and_then(|name| name.to_str())
                .unwrap_or(stem)
        } else {
            stem
        };
        let last = |text: &str| {
            text.rsplit(['.', '/', ':'])
                .find(|part| !part.is_empty())
                .unwrap_or("")
                .to_string()
        };
        let of = [
            last(&import.module),
            import.name.clone().unwrap_or_default(),
        ];
        return !of.iter().any(|name| name == stem);
    }
    let typed = on.chars().next().is_some_and(char::is_uppercase);
    if typed && named(on) && !matches!(on, "Self") {
        let outer = written_in(&file.facts.text, function);
        return outer.last().is_some_and(|within| within != on);
    }
    false
}

fn way(files: &[File], map: &Map, gathered: &Gathered) -> Way {
    let file = &files[gathered.file];
    let direct: Vec<Direct> = gathered
        .sites
        .iter()
        .take(MOST_DIRECT)
        .map(|site| Direct {
            callee: callee(file, site),
            shown: shown(file, site),
            rule: site.rule.clone(),
            at: site.at,
            text: site.text.clone(),
        })
        .collect();
    let calls = gathered.sites.len();
    let Some(index) = gathered.function else {
        return Way {
            kind: WayKind::Direct,
            function: None,
            file: file.path.clone(),
            place: file.path.clone(),
            at: None,
            calls,
            direct,
            callers: 0,
            unsure: 0,
            caller_sites: Vec::new(),
        };
    };
    let function = &file.facts.functions[index];
    // Its name with what it is written in, if every call of its own is
    // then inside the place that says; else its name alone.
    let mut dotted = written_in(&file.facts.text, function);
    dotted.push(function.name.clone());
    let dotted = dotted.join(".");
    let covers = |name: &str| {
        let place = format!("{}::{name}", file.path);
        gathered.sites.iter().all(|site| inside(file, site, &place))
    };
    let name = if covers(&dotted) {
        dotted
    } else {
        function.name.clone()
    };
    // The calls of it from outside it.
    let node = Node {
        file: gathered.file,
        function: Some(index),
    };
    let mut callers = 0;
    let mut unsure = 0;
    let mut caller_sites = Vec::new();
    for (from, call, target) in map.callers.get(&node).into_iter().flatten() {
        let call = &files[from.file].facts.calls[*call];
        let own = from.file == gathered.file
            && function.bytes.start <= call.bytes.start
            && call.bytes.end <= function.bytes.end;
        if own {
            continue;
        }
        if matches!(target.resolved, Resolved::Name { .. })
            && !map.hidden(from.file, call)
            && anothers(call, &files[from.file], file, function)
        {
            continue;
        }
        let not_sure = !sure(target, call, &files[from.file].family);
        callers += 1;
        unsure += usize::from(not_sure);
        if caller_sites.len() < MOST_CALLERS {
            caller_sites.push(Caller {
                file: files[from.file].path.clone(),
                function: named(map, files, *from),
                at: call.at,
                unsure: not_sure,
            });
        }
    }
    Way {
        kind: if callers > 0 {
            WayKind::Wrapper
        } else {
            WayKind::Direct
        },
        function: Some(name.clone()),
        file: file.path.clone(),
        place: format!("{}::{name}", file.path),
        at: Some(function.at),
        calls,
        direct,
        callers,
        unsure,
        caller_sites,
    }
}

/// What choosing the sanctioned way of a family would write, and what
/// it would break today.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Proposal {
    /// The requirement: the family is called only in the places chosen.
    pub requirement: RequirementEntry,
    /// The mark tied to the chosen function's definition, when one
    /// function was chosen and it is found.
    pub mark: Option<RuleEntry>,
    /// Both as the edits `flow.config_edit` takes ([`crate::edit`]).
    pub edits: Vec<Edit>,
    /// How many calls of the family are inside the places chosen.
    pub allowed: usize,
    /// Each call that breaks the requirement today, as a check would
    /// find it, by the same fingerprint: what to accept so that only
    /// what is new blocks.
    pub breaks: Vec<Broken>,
    /// The requirements the folder already has about the family's
    /// calls, under another name.
    pub already: Vec<String>,
}

/// A place of `only_in` as its file and, if it names one, its
/// function.
pub(crate) fn parts(place: &str) -> (&str, Option<&str>) {
    match place.split_once("::") {
        None => (place.trim(), None),
        Some((file, function)) => (file.trim(), Some(function.trim())),
    }
}

/// How a message names the function of a place: as Python imports it
/// (`app.security.crypto.seal`), or else with its file.
pub(crate) fn said(file: &str, function: &str) -> String {
    match file.strip_suffix(".py") {
        Some(module) => {
            let module = module.strip_suffix("/__init__").unwrap_or(module);
            format!("{}.{function}", module.replace('/', "."))
        }
        None => format!("{function} ({file})"),
    }
}

/// The one function `place` names in `files`, if it names one and
/// only one: where its name is.
pub(crate) fn definition(files: &[File], place: &str) -> Option<(String, Defined)> {
    let (path, Some(function)) = parts(place) else {
        return None;
    };
    let file = files.iter().find(|file| file.path == path)?;
    let function = function.replace("::", ".");
    let mut outer: Vec<&str> = function.split('.').map(str::trim).collect();
    let name = outer.pop()?;
    let mut found = file.facts.functions.iter().filter(|candidate| {
        if candidate.name != name {
            return false;
        }
        let written = written_in(&file.facts.text, candidate);
        written.len() >= outer.len() && written[written.len() - outer.len()..] == outer[..]
    });
    let one = found.next()?;
    if found.next().is_some() {
        return None;
    }
    Some((
        name.to_string(),
        Defined {
            file: file.path.clone(),
            line: one.at.line,
        },
    ))
}

/// What choosing `places` as where the family `kind` is called would
/// write to a folder whose own rules are `project`, and what in
/// `files` would break it today. Nothing is written.
///
/// # Errors
///
/// When nothing in the folder calls the family, no call of it is made
/// in the places (every call would break it: more likely a misspelling
/// than what was meant), or a place is not one a requirement can name.
pub fn propose(
    files: &[File],
    kind: &str,
    places: &[String],
    project: &Project,
) -> Result<Proposal, String> {
    let kind = kind.trim();
    let places: Vec<String> = places
        .iter()
        .map(|place| place.trim().to_string())
        .filter(|place| !place.is_empty())
        .collect();
    if kind.is_empty() || kind == "*" || kind == SANCTIONED {
        return Err(format!("\"{kind}\" is not a family to choose a way of"));
    }
    if places.is_empty() {
        return Err(format!("no place was chosen for {kind}"));
    }
    let sites = || {
        files.iter().flat_map(|file| {
            file.facts
                .marks
                .iter()
                .filter(|site| names_rule(kind, &site.rule, &site.kind))
                .map(move |site| (file, site))
        })
    };
    if sites().next().is_none() {
        return Err(format!("no call of {kind} is made in this folder"));
    }
    let allowed = sites()
        .filter(|(file, site)| places.iter().any(|place| inside(file, site, place)))
        .count();
    if allowed == 0 {
        return Err(format!(
            "no call of {kind} is made in {}: every call there is would break it",
            places.join(" or ")
        ));
    }
    let does = family_does(kind);
    let functions: Vec<String> = places
        .iter()
        .filter_map(|place| match parts(place) {
            (file, Some(function)) => Some(said(file, function)),
            (_, None) => None,
        })
        .collect();
    let message = if functions.len() == places.len() {
        format!("use {}", functions.join(" or "))
    } else {
        format!("this is done only in {}", places.join(" and "))
    };
    let requirement = RequirementEntry {
        name: format!("One way to {does}"),
        message: Some(message.clone()),
        calls: Some(kind.to_string()),
        only_in: places.clone(),
        ..RequirementEntry::default()
    };
    let mark = match places.as_slice() {
        [place] => definition(files, place).map(|(name, defined)| RuleEntry {
            name: format!("{name} (the one way to {does})"),
            kind: SANCTIONED.to_string(),
            symbols: vec![name.clone(), format!("*.{name}")],
            defined: Some(defined),
            ..RuleEntry::default()
        }),
        _ => None,
    };
    let mut edits = Vec::new();
    if let Some(rule) = &mark {
        edits.push(Edit::Put {
            what: As::Mark,
            rule: rule.clone(),
            was: None,
        });
    }
    edits.push(Edit::Require {
        requirement: requirement.clone(),
        was: None,
    });
    // What they write is what a check reads: a place it would refuse is
    // refused here.
    crate::config::edit("", &edits)?;
    let held = Requirement {
        name: requirement.name.clone(),
        message: Some(message),
        calls: Some(kind.to_string()),
        only_in: places,
        ..Requirement::default()
    };
    let breaks = check(files, std::slice::from_ref(&held), &Bounds::default(), &[]).broken;
    let already = project
        .requirements()
        .iter()
        .filter(|other| other.calls.as_deref() == Some(kind) && other.name != requirement.name)
        .map(|other| other.name.clone())
        .collect();
    Ok(Proposal {
        requirement,
        mark,
        edits,
        allowed,
        breaks,
        already,
    })
}
