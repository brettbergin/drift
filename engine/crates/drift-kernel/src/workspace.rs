//! The commands for open folders: a folder's tree, a folder at a time,
//! and its files, found by typing.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use drift_syntax::{Pack, Packs};
use drift_workspace::{Detector, DetectorTask, Kind, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{io_error, parse};
use crate::{CommandError, CommandSpec, Engine};

#[derive(Deserialize)]
struct OpenArgs {
    path: String,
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
    workspace: u64,
    query: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    50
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
    let OpenArgs { path } = parse(args)?;
    // By its real path, so that one folder is one workspace however it
    // was named.
    let root = fs::canonicalize(Path::new(&path)).map_err(|error| io_error(&error))?;
    if let Some((id, open)) = engine
        .workspaces
        .iter()
        .find(|(_, open)| open.root() == root)
    {
        return Ok(described(*id, open));
    }
    let workspace = Workspace::open(&root).map_err(|error| io_error(&error))?;
    let id = engine.next_id();
    let opened = described(id, &workspace);
    engine.workspaces.insert(id, workspace);
    Ok(opened)
}

fn workspace_close(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    engine.workspaces.remove(&workspace);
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
    Ok(Value::Null)
}

/// One folder's entries: folders first, then files, each by name.
fn workspace_children(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ChildrenArgs { workspace, folder } = parse(args)?;
    let entries = engine
        .workspace(workspace)?
        .children(&folder)
        .map_err(|error| io_error(&error))?;
    let entries: Vec<Value> = entries
        .iter()
        .map(|entry| {
            json!({
                "name": entry.name,
                "path": entry.path,
                "kind": match entry.kind {
                    Kind::Folder => "folder",
                    Kind::File => "file",
                },
                "ignored": entry.ignored,
            })
        })
        .collect();
    Ok(json!({"entries": entries}))
}

/// The files that what was typed fits best, best first.
fn workspace_find(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FindArgs {
        workspace,
        query,
        limit,
    } = parse(args)?;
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
