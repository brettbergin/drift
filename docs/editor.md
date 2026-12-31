# Using the editor

[Install drift](../README.md#install), open a project folder and use
**Command Palette** to find an action by name. The [key reference](keys.md)
lists command IDs and shortcuts. For more than one project, see
[folders and workspaces](workspaces.md).

![Editor with a project open](images/editor.png)

## Homebrew

On Apple silicon with macOS 14 or later, install the Mac app with Homebrew.

```bash
brew tap brettbergin/drift https://github.com/brettbergin/drift
brew install --cask brettbergin/drift/drift
```

For a manual install, open the [latest release](https://github.com/brettbergin/drift/releases/latest)
and drag the app from the disk image into Applications. For updates, choose **drift > Check for Updates**.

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

## Browse Git history on macOS

Choose **Git > Show History** or click the history button in **Changes**.
History uses the space between the sidebars. Your editor tabs and splits
stay in place. Close the view with the x or Command-W to resume editing.

![Commit graph and inline file diff](images/git-history.png)

- **All branches** shows the graph. **Branch** follows the current
  checkout, the same as **Show Log**. **File** follows the active file
  through renames, the same as **Show File History**. **Show Reflog**
  lists recent checkout movements and previews the commit at each stop.
- Press Command-F to filter the loaded commits by subject, author, email,
  date, tag, branch name or commit ID. Combine words to narrow the list.
  Scroll down or use **Load older** to read another page. Filtering hides
  the graph so that unrelated matches do not look connected.
- Select a commit to see its full message, changed files and the first
  patch. Select a file to preview it. The counts beside its path are
  additions and deletions in that file. Merges compare with the first
  parent. The parent button lets you choose which parent to visit.
- Drag the divider to resize the list. In a short, narrow window, use
  **Details** to switch from the list to the selected commit. Press Space
  on a commit or file to expand the patch. Escape steps back.
- Use Up and Down to browse. Return moves from a commit to its files,
  then to the patch. Return on a hunk opens the current file at that
  change if the file still exists. Command-C copies the selected commit
  ID or file path. The clock beside a path follows that file's history.
- **Blame File** and **Show Function History** open in the same area.
  Space follows a line or revision to its commit. Use the back arrow to
  return. Historical patches are read-only.

## Review and commit changes

Press Control-Shift-G or choose **Git > Show Changes** on macOS. Click a
file or use Up and Down to preview its diff beside the list. A file with
both staged and unstaged edits appears twice. **Staged** shows what will
go into the commit. **Changes** shows what is still on disk to review.

![Reviewing a staged file beside the commit message](images/git-changes.png)

- Press Command-F to filter by path. Combine words to narrow the list.
  Press Return or Down in the filter to move to the list. Double-click
  a file or press Return in the list to edit it.
- Use + to stage a file and - to unstage it, or press Space. The button
  above the diff acts on the whole file too. Git uses the file on disk.
  If prompted, review unsaved edits before saving.
- Use the action beside a section heading to stage or unstage that
  group. With a filter, **Stage shown** and **Unstage shown** affect only
  matching files. **Git > Stage All** and **Git > Unstage All** still
  apply to the entire repository.
- Press Right to enter the diff. Use Up and Down to move between hunks,
  Right again for individual lines and Shift+arrows to extend the
  selection. Space stages or unstages the selection. Delete discards
  after confirmation. Escape steps back. **Git > Show File Changes**
  shows both sides of the file together.
- For a conflict, compare the two sides and the base. Take ours, theirs
  or both with O, T or B. Resolving the last conflict stages the file.

Press Tab from the list to write a commit message. The window keeps
a separate draft for each repository. Use Option-Return or Shift-Return
for a new line. Check the repository and file count before pressing
Return or clicking **Commit**. The commit includes **all staged files**
in that repository, even those hidden by the filter.

For the active repository, use the arrow beside the confirmation to
open the new commit in History. If the [commit check](gate.md#what-blocks)
refuses it, the message stays in place. Review the reported location
and approved example before retrying.

**Show Worktrees** opens another checkout. **New Worktree** can use an
existing branch or create one from a chosen base. Removing a worktree
keeps its branch. Save any outstanding edits before removal.
