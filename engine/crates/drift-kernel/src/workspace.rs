//! The commands for open folders: a folder's tree, a folder at a time,
//! and its files, found by typing.

use std::fs;
use std::path::Path;

use drift_workspace::{Kind, Workspace};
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
    engine.workspace(workspace)?;
    engine.workspaces.remove(&workspace);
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
