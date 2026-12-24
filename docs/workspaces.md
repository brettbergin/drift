# Multiple folders in one window

Use **Add Folder to Window** to work on a service and its library side
by side. On macOS, `drift --add folder` targets the front window.
**Open Folder** replaces the window's roots instead.

![Window with several project folders](images/workspace.png)

## Manage folders

Drag the top rows to reorder folders. When names collide, drift adds
enough of each parent path to distinguish them. Adding a folder already
inside a root selects it in the tree. Adding a parent of an open root
is refused. Dragging files across roots copies them.

Use **Remove Folder from Window** on a root to release it. **Close
Folder** releases all roots. File tabs and unsaved edits stay open.
The session restores the surviving folders in order with their expanded
directories. No separate workspace file is needed.

## Which folder does a command use?

| Action | Scope |
| --- | --- |
| File and symbol search, references without a server | All roots, with folder labels |
| Find in Files | Results grouped by folder. Replace All asks once and keeps undo per folder. |
| Run Task | Tasks from every folder, each running in its own root |
| Language server requests | The server for the document's project |
| Git menu and branch indicator | The active file's repository |
| Changes panel | Each row belongs to its repository. The last selected row or repository header sets the commit target. |
| Find Flows | The active file's folder when the scan starts, even after a tab switch |
| Agent | [Task scope and checkout history](chat.md#agent-in-a-workspace) |

## Ownership contracts

Choose the target once. A tab switch can change the next command's
default. Keep the original owner of pending work or cancel it if that
owner disappears.

- Identify documents by real file path. Reuse the open buffer through
  aliases and across windows. Refresh clean buffers after an external
  write and preserve pending edits.
- Open each desktop workspace with `lease=true`. Balance each acquisition
  with one close. Indexes, searches and servers outlive a single window
  while another owner holds the same ID.
- Navigate by absolute path or workspace ID plus a validated relative
  path. Keep display labels and tree positions out of file operations.
  Map chat paths from the open folder into the enclosing checkout before
  reading committed bytes.
- Pass the `git.diff` review ID back for line and hunk actions, including
  confirmations. Re-read before applying. Bulk edits and undo skip links
  outside the folder.

Run `make workspace-integrity` for shared checks and the
[native checks](../AGENTS.md#commands) for window behavior.
