//! What sets what flow looks for in a folder, as one thing a window can
//! show and change: the packs' rules and the folder's own, which are
//! switched off, what the folder requires, how far a look goes, and
//! what has been said of its paths.
//!
//! - `flow.config` says all of it, with where each rule comes from.
//! - `flow.config_edit` changes the folder's `.drift/flow.toml` an
//!   entry at a time, as text: the file's comments, order, and every
//!   other line stay as they are, so it can be kept by hand and from a
//!   window both. Edits are made together or not at all, and what they
//!   make is refused if a look could not read it. Given the `version`
//!   `flow.config` said, an edit to a file changed since is refused, so
//!   that a window does not write over a hand's change it has not seen.
//!
//! The files stay what is true. Nothing here is kept between commands.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;

use drift_flow::{As, Bounds, Catalogs, Edit, Kept, Look, Project, Readers, Rule, RuleEntry};
use drift_syntax::Languages;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::commands::{io_error, parse};
use crate::flow::{PROJECT, REVIEWS, reviews_of};
use crate::{CommandError, CommandSpec, Engine};

/// What a version of the file is called: 16 hex digits made from its
/// text, and empty for no file.
fn version_of(text: Option<&str>) -> String {
    text.map_or_else(String::new, |text| {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    })
}

fn bounds_json(bounds: &Bounds) -> Value {
    json!({
        "depth": bounds.depth,
        "returns": bounds.returns,
        "each": bounds.each,
        "limit": bounds.limit,
    })
}

#[derive(Deserialize)]
struct ConfigArgs {
    workspace: u64,
}

fn rule_json(rule: &Rule, what: &str, language: Option<&str>, from: &str) -> Map<String, Value> {
    let mut entry = Map::new();
    entry.insert("as".into(), json!(what));
    entry.insert("name".into(), json!(rule.name));
    entry.insert("kind".into(), json!(rule.kind));
    entry.insert("framework".into(), json!(rule.framework));
    entry.insert("language".into(), json!(language));
    entry.insert("symbols".into(), json!(rule.symbols));
    entry.insert("query".into(), json!(rule.query));
    entry.insert(
        "defined".into(),
        rule.defined
            .as_ref()
            .map_or(Value::Null, |at| json!({"file": at.file, "line": at.line})),
    );
    entry.insert("argument".into(), json!(rule.argument));
    entry.insert("builds".into(), json!(rule.builds));
    entry.insert("from".into(), json!(from));
    entry
}

/// Everything that sets what flow looks for in a folder.
fn flow_config(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ConfigArgs { workspace } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let path = crate::flow_summary::whole(&root, PROJECT);
    let text = fs::read_to_string(&path).ok();
    let (project, problem) = match text.as_deref().map(Project::parse) {
        None => (Project::default(), None),
        Some(Ok(project)) => (project, None),
        Some(Err(why)) => (Project::default(), Some(why)),
    };
    let (catalogs, mut problems) = Catalogs::load(engine.languages.borrow().packs());
    let off = |name: &str| project.disable().iter().any(|off| off == name);
    let mut rules: Vec<Value> = Vec::new();
    // The packs' rules, language by language, each saying whether one
    // of the folder's takes its place.
    for pack in catalogs.packs() {
        let Some(catalog) = catalogs.get(pack) else {
            continue;
        };
        for (what, of) in [
            ("source", &catalog.sources),
            ("sink", &catalog.sinks),
            ("mark", &catalog.marks),
        ] {
            for rule in of {
                let overridden = project.rules().any(|(theirs, language, ours)| {
                    theirs == what
                        && ours.name == rule.name
                        && language.is_none_or(|language| language == pack)
                });
                let mut entry = rule_json(rule, what, Some(pack), "pack");
                entry.insert("on".into(), json!(!off(&rule.name)));
                entry.insert("overridden".into(), json!(overridden));
                rules.push(Value::Object(entry));
            }
        }
    }
    // A family retired into a capability is there in every folder,
    // with no list behind it (`drift_flow::families`): one entry for
    // each that no pack's rule is of, so that a window offers it to
    // an Only Here by its kind as it always did.
    for family in &drift_flow::families::RETIRED {
        let listed = catalogs.packs().into_iter().any(|pack| {
            catalogs
                .get(pack)
                .is_some_and(|catalog| catalog.marks.iter().any(|rule| rule.kind == family.kind))
        });
        if listed {
            continue;
        }
        let rule = Rule {
            name: format!(
                "{} (the capability {})",
                drift_flow::family_title(family.kind),
                family.capability
            ),
            kind: family.kind.to_string(),
            ..Rule::default()
        };
        let mut entry = rule_json(&rule, "mark", None, "pack");
        entry.insert("on".into(), json!(true));
        entry.insert("overridden".into(), json!(false));
        entry.insert("capability".into(), json!(family.capability));
        rules.push(Value::Object(entry));
    }
    // Then the folder's own, in the order it writes them.
    for (what, language, rule) in project.rules() {
        let mut entry = rule_json(rule, what, language, "folder");
        entry.insert("on".into(), json!(!off(&rule.name)));
        entry.insert("overridden".into(), json!(false));
        rules.push(Value::Object(entry));
    }
    // A requirement that names what nothing is could never be broken.
    let over = catalogs.over(&project);
    let every: Vec<&drift_flow::Catalog> = over
        .packs()
        .into_iter()
        .filter_map(|pack| over.get(pack))
        .collect();
    let requirements: Vec<Value> = project
        .requirements()
        .iter()
        .map(|requirement| {
            let mut said = json!({
                "name": requirement.name,
                "from": requirement.from,
                "to": requirement.to,
                "through": requirement.through,
                "message": requirement.message,
                "calls": requirement.calls,
                "only_in": requirement.only_in,
                "by": requirement.by,
                "unknown": requirement.unknown(&every),
            });
            if let Some((defined, symbol)) = &requirement.secure {
                said["secure"] = json!(true);
                said["helper"] = json!(format!("{}::{symbol}", defined.file));
            }
            // Said only of one over a capability, so a window does not
            // take it for a path's.
            if let Some(capability) = &requirement.capability {
                said["capability"] = json!(capability);
                if let Some(authority) = &requirement.authority {
                    said["authority"] = json!(authority);
                }
                if let Some(scope) = &requirement.scope {
                    said["scope"] = json!(scope.layer);
                    said["root"] = json!(scope.root);
                }
                said["no_unrecorded"] = json!(requirement.no_unrecorded);
                // Said only where it seals a place.
                if !requirement.sealed.is_empty() {
                    said["sealed"] = json!(requirement.sealed);
                }
            }
            said
        })
        .collect();
    let look = project.look();
    let look_set: Map<String, Value> = Look::NAMES
        .iter()
        .filter_map(|bound| {
            look.get(bound)
                .map(|value| ((*bound).to_string(), json!(value)))
        })
        .collect();
    let reviews = match reviews_of(&root) {
        Ok(reviews) => {
            let (fine, fix) = reviews.counts();
            let paths: Vec<Value> = reviews
                .iter()
                .map(|(fingerprint, review, title)| {
                    json!({
                        "fingerprint": fingerprint,
                        "title": title,
                        "verdict": review.verdict,
                        "note": review.note,
                    })
                })
                .collect();
            json!({"fine": fine, "fix": fix, "paths": paths, "problem": null})
        }
        Err(why) => json!({"fine": 0, "fix": 0, "paths": [], "problem": why}),
    };
    if let Some(why) = &problem {
        problems.push(format!("{PROJECT}: {why}"));
    }
    // The capabilities as they stand: what is shipped, with the
    // folder's own over it.
    let (capabilities, wrong) =
        crate::flow_capabilities::defined_for(&root, engine.languages.borrow().packs());
    problems.extend(wrong);
    Ok(json!({
        "path": path,
        "exists": text.is_some(),
        "version": version_of(text.as_deref()),
        "problem": problem,
        "policy_version":project.policy_version,
        "disable": project.disable(),
        "tests": project.tests(),
        "ignore": project.ignore(),
        "look": bounds_json(&look.over(Bounds::default())),
        "look_set": look_set,
        "servers": look.servers.unwrap_or(false),
        "usual": bounds_json(&Bounds::default()),
        "most": {
            "depth": Look::MOST_DEPTH,
            "returns": Look::MOST_DEPTH,
            "each": Look::MOST_EACH,
            "limit": Look::MOST_PATHS,
        },
        "rules": rules,
        "requirements": requirements,
        "capabilities": capabilities,
        // The editable declarations, before inheriting defaults from packs.
        "capability_entries": project.capabilities(),
        "imports": project.imports().word(),
        "unrecorded": project.unrecorded_blocks(),
        "reviews": reviews,
        "reviews_path": root.join(REVIEWS),
        "problems": problems,
    }))
}

#[derive(Deserialize)]
struct EditArgs {
    workspace: u64,
    edits: Vec<Edit>,
    /// The version of the file the edits were made against, as
    /// `flow.config` said it: `""` for no file.
    #[serde(default)]
    version: Option<String>,
}

/// The most edits one command makes.
const MOST_EDITS: usize = 1000;

/// Changes a folder's own rules.
fn flow_config_edit(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let EditArgs {
        workspace,
        edits,
        version,
    } = parse(args)?;
    if edits.len() > MOST_EDITS {
        return Err(CommandError::new(
            "bad_arguments",
            format!("edits: at most {MOST_EDITS} at once"),
        ));
    }
    let path = crate::flow_summary::whole(engine.workspace(workspace)?.root(), PROJECT);
    let before = fs::read_to_string(&path).ok();
    if let Some(version) = version
        && version != version_of(before.as_deref())
    {
        return Err(CommandError::new(
            "changed",
            format!("{PROJECT} was changed since it was read: read it again"),
        ));
    }
    let before = before.unwrap_or_default();
    let after = drift_flow::edit(&before, &edits)
        .map_err(|why| CommandError::new("bad_rules", format!("{PROJECT}: {why}")))?;
    let changed = after != before;
    if changed {
        write(&path, &after)?;
    }
    let version = if changed || !before.is_empty() || path.exists() {
        version_of(Some(&after))
    } else {
        String::new()
    };
    Ok(json!({"path": path, "changed": changed, "version": version}))
}

#[derive(Deserialize)]
struct TryArgs {
    workspace: u64,
    #[serde(rename = "as")]
    what: As,
    language: String,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    symbols: Vec<String>,
}

/// What a rule being written is called while it is tried.
const TRYING: &str = "(trying)";
/// The most places a try gives, and the most files it reads.
const MOST_PLACES: usize = 200;
const MOST_TRIED_FILES: usize = 5000;

/// Finds the places one rule, not yet written, would find in a folder's
/// files of one language: what a console shows while a query is typed.
/// The packs' rules are as they are; the folder's own are not read.
fn flow_config_try(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TryArgs {
        workspace,
        what,
        language,
        query,
        symbols,
    } = parse(args)?;
    let folder = engine.workspace(workspace)?;
    let (root, files) = (folder.root().to_path_buf(), folder.files());
    let packs = engine.languages.borrow().packs().clone();
    let empty = |problem: String| json!({"places": [], "truncated": false, "problem": problem});
    let rule = RuleEntry {
        name: TRYING.to_string(),
        kind: "try".to_string(),
        language: Some(language.clone()),
        query: query.filter(|query| !query.trim().is_empty()),
        symbols: symbols
            .into_iter()
            .map(|symbol| symbol.trim().to_string())
            .filter(|symbol| !symbol.is_empty())
            .collect(),
        ..RuleEntry::default()
    };
    let written = drift_flow::edit(
        "",
        &[Edit::Put {
            what,
            rule,
            was: None,
        }],
    );
    let project = match written.and_then(|text| Project::parse(&text)) {
        Ok(project) => project,
        Err(why) => return Ok(empty(why)),
    };
    let (catalogs, _) = Catalogs::load(&packs);
    if catalogs.get(&language).is_none() {
        return Ok(empty(format!("{language} has no catalog")));
    }
    let mut readers = Readers::new(catalogs.over(&project));
    let mut languages = Languages::new(packs);
    let mut wanted: Vec<(String, String)> = files
        .iter()
        .filter(|path| {
            readers
                .language_of(&languages, path, || {
                    drift_syntax::read_start(&root.join(path.as_str()))
                })
                .as_deref()
                == Some(language.as_str())
        })
        .map(|path| (path.clone(), language.clone()))
        .collect();
    let mut truncated = wanted.len() > MOST_TRIED_FILES;
    wanted.truncate(MOST_TRIED_FILES);
    let text_of = |path: &str| fs::read_to_string(root.join(path)).ok();
    let read = readers.read_all(
        &mut languages,
        &wanted,
        &text_of,
        &mut Kept::default(),
        &|| true,
    );
    let problem = readers
        .take_problems()
        .into_iter()
        .find(|problem| problem.contains(TRYING));
    let mut places = Vec::new();
    for file in &read.files {
        let sites = match what {
            As::Source => &file.facts.sources,
            As::Sink => &file.facts.sinks,
            As::Mark => &file.facts.marks,
        };
        for site in sites.iter().filter(|site| site.rule == TRYING) {
            if places.len() == MOST_PLACES {
                truncated = true;
                break;
            }
            places.push(json!({
                "file": file.path,
                "line": site.at.line,
                "column": site.at.column,
                "end_line": site.at.end_line,
                "end_column": site.at.end_column,
                "text": site.text,
            }));
        }
    }
    Ok(json!({"places": places, "truncated": truncated, "problem": problem}))
}

fn write(path: &Path, text: &str) -> Result<(), CommandError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| io_error(&error))?;
    }
    fs::write(path, text).map_err(|error| io_error(&error))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.config",
        title: "Flow Configuration",
        run: flow_config,
    },
    CommandSpec {
        name: "flow.config_edit",
        title: "Change Flow Configuration",
        run: flow_config_edit,
    },
    CommandSpec {
        name: "flow.config_try",
        title: "Try a Flow Rule",
        run: flow_config_try,
    },
];
