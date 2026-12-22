//! The commands for open folders: a folder's tree, a folder at a time,
//! and its files, found by typing.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use drift_syntax::{Pack, Packs, read_start};
use drift_workspace::{Detector, DetectorTask, Kind, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{io_error, parse};
use crate::{CommandError, CommandSpec, Engine};

#[derive(Deserialize)]
struct OpenArgs {
    #[serde(default)]
    lease: bool,
    path: String,
    /// Whether to list every file, also those an ignore file names.
    #[serde(default)]
    whole: bool,
}

#[derive(Deserialize)]
struct WorkspaceArgs {
    workspace: u64,
}

#[derive(Deserialize)]
struct ChildrenArgs {
    workspace: u64,
    /// The folder to list, from the root. The root itself when left out.
    #[serde(default)]
    folder: String,
}

#[derive(Deserialize)]
struct FindArgs {
    #[serde(flatten)]
    folders: Folders,
    query: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    50
}

/// Which folders a command is asked of: one, as `workspace`, or
/// several at once, as `workspaces`, for a window of several folders
/// (docs/workspaces.md). Exactly one of the two.
#[derive(Deserialize)]
pub(crate) struct Folders {
    workspace: Option<u64>,
    workspaces: Option<Vec<u64>>,
}

/// What [`Folders`] asked for, each folder known to be open.
pub(crate) enum Asked {
    One(u64),
    Several(Vec<u64>),
}

impl Folders {
    pub(crate) fn asked(self, engine: &Engine) -> Result<Asked, CommandError> {
        let asked = match (self.workspace, self.workspaces) {
            (Some(one), None) => Asked::One(one),
            (None, Some(several)) if !several.is_empty() => Asked::Several(several),
            _ => {
                return Err(CommandError::new(
                    "bad_arguments",
                    "give either `workspace` or a list of them as `workspaces`",
                ));
            }
        };
        match &asked {
            Asked::One(id) => {
                engine.workspace(*id)?;
            }
            Asked::Several(ids) => {
                for id in ids {
                    engine.workspace(*id)?;
                }
            }
        }
        Ok(asked)
    }
}

impl Engine {
    /// The open folder `id`.
    pub(crate) fn workspace(&self, id: u64) -> Result<&Workspace, CommandError> {
        self.workspaces.get(&id).ok_or_else(|| {
            CommandError::new("no_such_workspace", format!("there is no open folder {id}"))
        })
    }
}

/// What a workspace says about itself when opened.
fn described(id: u64, workspace: &Workspace) -> Value {
    json!({
        "id": id,
        "root": workspace.root().to_string_lossy(),
        "name": workspace.name(),
    })
}

/// Opens a folder. The same folder opened again is the same workspace.
fn workspace_open(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let OpenArgs { path, whole, lease } = parse(args)?;
    // By its real path, so that one folder is one workspace however it
    // was named.
    let root = fs::canonicalize(Path::new(&path)).map_err(|error| io_error(&error))?;
    if let Some((id, open)) = engine
        .workspaces
        .iter()
        .find(|(_, open)| open.root() == root)
    {
        if lease {
            *engine.workspace_leases.entry(*id).or_default() += 1;
        }
        return Ok(described(*id, open));
    }
    let workspace = if whole {
        Workspace::open_whole(&root)
    } else {
        Workspace::open(&root)
    }
    .map_err(|error| io_error(&error))?;
    let id = engine.next_id();
    let opened = described(id, &workspace);
    if lease {
        engine.workspace_leases.insert(id, 1);
    }
    engine.workspaces.insert(id, workspace);
    Ok(opened)
}

fn workspace_close(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    if let Some(count) = engine.workspace_leases.get_mut(&workspace) {
        *count -= 1;
        if *count > 0 {
            return Ok(Value::Null);
        }
        engine.workspace_leases.remove(&workspace);
    }
    engine.workspaces.remove(&workspace);
    engine
        .search_groups
        .retain(|_, parts| parts.iter().all(|(owner, _)| *owner != workspace));
    engine.searches.retain(|_, (owner, _)| *owner != workspace);
    engine.replaces.retain(|(_, owner, _)| *owner != workspace);
    // The servers started for it have nothing left to serve.
    engine.lsp_folder_closing(&root);
    // Nor is there anything more to ask git about it.
    engine.git.forget(&root);
    // And what its files define: letting go of that calls off any pass
    // over them.
    engine.symbols.remove(&workspace);
    // And any look through it for flows.
    engine.flows.retain(|_, (of, _)| *of != workspace);
    engine.flow_kept.remove(&workspace);
    engine.flow_before.remove(&workspace);
    // And what broke its requirements, marked in what is open.
    engine.forget_arch(workspace, &root);
    engine.flow_origins.retain(|_, (of, _)| *of != workspace);
    engine
        .censuses
        .retain(|_, census| census.workspace != workspace);
    engine
        .summaries
        .retain(|_, summed| summed.workspace != workspace);
    engine
        .packages
        .retain(|_, packaged| packaged.workspace != workspace);
    engine
        .capability_censuses
        .retain(|_, counted| counted.workspace != workspace);
    Ok(Value::Null)
}

/// The most files of one folder that are opened to see what they are.
/// Only a name with no extension that no pack knows is opened, so this
/// is reached in a folder of nothing but such files (`.git/objects`),
/// where the rest go without a language.
const STARTS_READ: usize = 256;

/// One folder's entries: folders first, then files, each by name. A
/// file a pack knows says its language: by its name, or for a name
/// with no extension by how it begins (a script and its `#!` line).
fn workspace_children(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ChildrenArgs { workspace, folder } = parse(args)?;
    let workspace = engine.workspace(workspace)?;
    let root = workspace.root().to_path_buf();
    let entries = workspace
        .children(&folder)
        .map_err(|error| io_error(&error))?;
    let languages = engine.languages.borrow();
    let packs = languages.packs();
    let mut read = 0;
    let entries: Vec<Value> = entries
        .iter()
        .map(|entry| {
            let mut value = json!({
                "name": entry.name,
                "path": entry.path,
                "kind": match entry.kind {
                    Kind::Folder => "folder",
                    Kind::File => "file",
                },
                "ignored": entry.ignored,
            });
            if matches!(entry.kind, Kind::File) {
                let whole = root.join(&entry.path);
                let pack = packs.detect_file(&whole, || {
                    read += 1;
                    (read <= STARTS_READ).then(|| read_start(&whole)).flatten()
                });
                if let Some(pack) = pack {
                    value["language"] = json!(pack.name);
                }
            }
            value
        })
        .collect();
    Ok(json!({"entries": entries}))
}

/// The files that what was typed fits best, best first.
fn workspace_find(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FindArgs {
        folders,
        query,
        limit,
    } = parse(args)?;
    let workspace = match folders.asked(engine)? {
        Asked::One(workspace) => workspace,
        Asked::Several(workspaces) => return find_across(engine, &workspaces, &query, limit),
    };
    let ranked = engine.workspace(workspace)?.find(&query, limit);
    let matches: Vec<Value> = ranked
        .matches
        .iter()
        .map(|found| json!({"path": found.path, "positions": found.positions}))
        .collect();
    Ok(json!({
        "matches": matches,
        "total": ranked.total,
        "indexing": ranked.indexing,
    }))
}

/// The files of several folders that what was typed fits best, ranked
/// together, best first: each says which folder it is of. Of two that
/// fit as well, the one of the folder listed first comes first.
fn find_across(
    engine: &Engine,
    workspaces: &[u64],
    query: &str,
    limit: usize,
) -> Result<Value, CommandError> {
    let mut found = Vec::new();
    let (mut total, mut indexing) = (0, false);
    for (order, id) in workspaces.iter().enumerate() {
        // The best of each are enough to have the best of all.
        let ranked = engine.workspace(*id)?.find(query, limit);
        total += ranked.total;
        indexing |= ranked.indexing;
        found.extend(ranked.matches.into_iter().map(|one| (order, *id, one)));
    }
    found.sort_by(|a, b| {
        b.2.score
            .cmp(&a.2.score)
            .then(a.0.cmp(&b.0))
            .then(a.2.index.cmp(&b.2.index))
    });
    found.truncate(limit);
    let matches: Vec<Value> = found
        .iter()
        .map(|(_, id, one)| json!({"path": one.path, "positions": one.positions, "workspace": id}))
        .collect();
    Ok(json!({
        "matches": matches,
        "total": total,
        "indexing": indexing,
    }))
}

/// Gathers a folder's files again: something under it has changed.
fn workspace_refresh(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    engine.workspace(workspace)?.refresh();
    Ok(Value::Null)
}

fn workspace_status(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let workspace = engine.workspace(workspace)?;
    Ok(json!({
        "indexing": workspace.is_indexing(),
        "files": workspace.files().len(),
        "truncated": workspace.is_truncated(),
    }))
}

/// Does not answer until a folder's files have been gathered. For tests
/// and measurements; a window asks `workspace.find` and is told whether
/// more may be coming.
fn workspace_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args.clone())?;
    engine.workspace(workspace)?.wait_indexed();
    workspace_status(engine, args)
}

/// What kind of project a folder is: the projects in it, and its files
/// counted by language.
fn workspace_profile(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let open = engine.workspace(workspace)?;
    let packs = engine.languages.borrow();
    let profile = open.profile_with(&detectors(packs.packs()));
    let languages = census(open.root(), &open.files(), packs.packs());
    Ok(json!({
        "projects": profile.projects,
        "languages": languages,
        "indexing": profile.indexing,
    }))
}

/// The kinds of project `packs` declare, in the order of the packs.
pub(crate) fn detectors(packs: &Packs) -> Vec<Detector> {
    packs
        .all()
        .iter()
        .flat_map(|pack| &pack.projects)
        .map(|kind| Detector {
            kind: kind.kind.clone(),
            markers: kind.markers.clone(),
            manager: kind.manager.clone(),
            runtime: kind.runtime.clone(),
            environment: kind.environment.clone(),
            tasks: kind
                .tasks
                .iter()
                .map(|task| DetectorTask {
                    name: task.name.clone(),
                    command: task.command.clone(),
                    when: task.when.clone(),
                })
                .collect(),
        })
        .collect()
}

/// The most files that are counted by language. A share of the first
/// two hundred thousand is share enough, and a folder is asked for its
/// profile on the thread that types.
const CENSUS_FILES: usize = 200_000;

/// `files`, which are paths from `root`, counted by the language pack
/// each one's name says it is, or for a name with no extension how it
/// begins (a script's `#!` line): the most files first, then by name.
/// A file no pack knows is not counted, and each share is of the files
/// that are.
fn census(root: &Path, files: &[String], packs: &Packs) -> Vec<Value> {
    // What each name of a file has been found to be: names repeat.
    let mut known: HashMap<&str, Option<&Pack>> = HashMap::new();
    let mut counts: HashMap<&str, (&Pack, usize)> = HashMap::new();
    let mut counted = 0_usize;
    for file in files.iter().take(CENSUS_FILES) {
        let name = file.rsplit('/').next().unwrap_or(file);
        let pack = known
            .entry(name)
            .or_insert_with(|| packs.detect(Some(Path::new(name)), ""))
            .or_else(|| {
                packs.detect_file(Path::new(name), || {
                    drift_syntax::read_start(&root.join(file))
                })
            });
        if let Some(pack) = pack {
            counts.entry(pack.name.as_str()).or_insert((pack, 0)).1 += 1;
            counted += 1;
        }
    }
    let mut counts: Vec<(&Pack, usize)> = counts.into_values().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name)));
    counts
        .into_iter()
        .map(|(pack, files)| {
            json!({
                "name": pack.name,
                "title": pack.title,
                "files": files,
                "share": files as f64 / counted as f64,
            })
        })
        .collect()
}

/// The commands for open folders.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "workspace.children",
        title: "List a Folder",
        run: workspace_children,
    },
    CommandSpec {
        name: "workspace.close",
        title: "Close Folder",
        run: workspace_close,
    },
    CommandSpec {
        name: "workspace.find",
        title: "Find a File",
        run: workspace_find,
    },
    CommandSpec {
        name: "workspace.open",
        title: "Open Folder",
        run: workspace_open,
    },
    CommandSpec {
        name: "workspace.profile",
        title: "Project Profile",
        run: workspace_profile,
    },
    CommandSpec {
        name: "workspace.refresh",
        title: "Look at a Folder Again",
        run: workspace_refresh,
    },
    CommandSpec {
        name: "workspace.status",
        title: "Folder Status",
        run: workspace_status,
    },
    CommandSpec {
        name: "workspace.wait",
        title: "Finish Gathering Files",
        run: workspace_wait,
    },
];
