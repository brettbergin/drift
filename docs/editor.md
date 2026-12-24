# Using the editor

[Install drift](../README.md#install), open a project folder and use
**Command Palette** to find an action by name. The [key reference](keys.md)
lists command IDs and shortcuts. For more than one project, see
[folders and workspaces](workspaces.md).

![Editor with a project open](images/editor.png)

## Open files

The macOS launcher opens `drift file` in the front window and
`drift folder` in a new one. Homebrew links the launcher. A drag-and-drop
install includes it at `/Applications/drift.app/Contents/Resources/drift`.
Use `drift --wait file` when the calling program should wait for the
window to close. For example, `git config core.editor "drift --wait"`
sets the editor for the current repository.

In Finder, press Space on a supported source file to preview up to
4 MB of text. Choose **Edit** if drift is running, or **Open With** to
launch it. The handoff uses a local notification that other processes
can observe. A file opens in its project's window if available.
Otherwise **Quick Edit** opens outside the session. Escape closes it.
**Open in Full Window** keeps your edits and opens the project.

## Navigate and edit

- **Go to File** filters by path. **Go to Symbol** searches the current
  file. **Go to Symbol in Folder** searches the project index.
- **Go to Definition** asks the language server and can fall back to
  the name index. **Peek Definition** keeps the current file in view.
  Use **Back** to retrace a jump.
- **Show Language Servers** lists active and missing servers. Choose an
  entry to restart it or see install instructions. See [server settings](config.md#language-servers)
  and [how drift finds a server](packs.md#its-language-server).
- **Split Right** and **Split Down** give you independent cursors on the
  same text. Drag a tab between panes or use **Move Tab to New Window**
  to keep its edits, undo history and running task.
- **Toggle Markdown Preview** opens a live preview to the right. It
  follows the source scroll position. Close it by toggling again or
  closing the source. Sessions omit previews.

![Markdown source and preview](images/markdown.png)

## Find and replace

**Find** starts with a single-line selection. Return and Shift+Return
move between matches. **Find in Selection** restricts the range until
you close the bar or switch documents. **Pin Selection** highlights a
term across files. Keep up to eight pins and remove one by clicking its
status item.

In **Find in Files**, use the arrows to preview results and Return to
open a match. In the query field, Up and Down recall previous searches.
Before **Replace All**, exclude a match or file with Delete on its row.
Repeat to include it again. Review the preview before confirming.

**Undo Replace in Files** restores the last bulk edit. It names and
skips files changed since the write or open with unsaved edits.
Retry undo after resolving unsaved edits. Drift also rechecks the
reviewed file before Git Discard or a destructive language-server edit.
Save, bulk replace and its undo stop at files with multiple hard links.
Use **Save As** with a fresh name to make an independent copy.

## Review and commit changes

![Git changes and history](images/git.png)

1. Open **Show Changes**. Select a file and press Right to inspect hunks
   or Return to edit it. Git uses the file on disk. If prompted, review
   unsaved changes before saving.
2. In **Show File Changes**, move between hunks with the arrows. Press
   Right for individual lines and Shift+arrows to extend the selection.
   Space stages or unstages. Delete discards after confirmation. Left
   or Escape returns to the hunk.
3. For a conflict, compare the two sides and the base. Take ours, theirs
   or both with O, T or B. Resolving the last conflict stages the file.
4. Check the target repository, type the message and choose **Commit**.
   If the [commit check](gate.md#what-blocks) refuses it, inspect the
   reported location and approved example before retrying.

**Show Worktrees** opens another checkout. **New Worktree** can use an
existing branch or create one from a chosen base. Removing a worktree
keeps its branch. Save any outstanding edits before removal.
