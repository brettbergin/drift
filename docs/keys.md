# Key bindings

Change a command in **Settings > Keys** or [import](config.md#import-toml)
a `keys.toml` file. To compare defaults and overrides, run
`drift ctl config.list '{"kind":"key"}'`.

```toml
# A command and its key.
file.revert = "cmd+shift+r"

# Or grouped under the part before the dot.
[pane]
split_right = "cmd+\\"
zoom = "f6"

# An empty key leaves a command with none.
[selection]
add_cursor_above = ""
```

- A key is modifiers and one key joined with `+`, in any order:
  `cmd+shift+d`, `ctrl+g`, `cmd+opt+left`. The modifiers are `cmd`,
  `ctrl`, `opt`, and `shift` (`command`, `super`, `control`, `option`,
  and `alt` are read too).
- The key is a character (`d`, `1`, `=`, `\`, and `plus` for `+`) or one
  of `left`, `right`, `up`, `down`, `return`, `tab`, `space`, `escape`,
  `delete`, `forward_delete`, `home`, `end`, `page_up`, `page_down`,
  `f1` to `f12`.
- A key must hold `cmd` or `ctrl`, unless it is a function key, so that
  it cannot take a key you type with.
- A key you give to one command is taken from the command that had it.
  The same key for two commands goes to the first.
- `drift ctl config.set '{"kind": "key", "name": "pane.zoom", "value":
  "f6"}'` gives a command a key from outside drift, and `config.reset`
  gives it back its own ([command reference](commands.md)).

## Context menus and command search

Right-click the selection, a project file, a tab, a result or a Git
change for actions on that item. Use Shift+F10 in the editor to open
the menu at the caret, or choose **More** (the three dots beside
**Activity**). Native text fields keep their editing shortcuts.
On Windows, Ctrl+F6 focuses the sidebar. Use the arrows to choose a
row, Shift+F10 for actions and Escape to return.

Search the command palette for `annotate` to find Blame, `explain` to
ask about selected text, or `open editors` to search open tabs.
Commands that need a selection or a project may show a hint as you
type. Choose **Ask About Selection** to prepare a draft. Review the
scope before sending it. Search for `commit` to find Changes, where you
can stage a file before committing.

**Show Activity** opens the window's recent messages and running work.
Choose a message to copy it. Failure notices have a separate, limited
history so routine updates do not immediately push them out. **Clear
Activity** clears the list. The list is not written to the session.

**Pin Tab** keeps the document out of bulk close for this window.
**Close Saved Tabs** and **Close Other Saved Tabs** keep pinned and
modified files and leave an editor open. **Open to Side** opens one
project file beside your current work. **Copy Relative Path** uses
the project folder.

## Commands and their default keys

These are the macOS defaults. See [Linux conventions](linux.md#desktop-conventions)
for modifier keys. For workflows, see [editing and Git](editor.md),
[workspaces](workspaces.md), [Flow](flow.md) and [chat](chat.md).

| Command | Does | Default key |
|---|---|---|
| `app.about` | About drift | |
| `app.notices` | Third-Party Notices: the licenses of what drift is built from (THIRD_PARTY_NOTICES.txt) | |
| `app.check_for_updates` | Check for Updates... | |
| `app.settings` | Settings... | `cmd+,` |
| `app.hide` | Hide drift | `cmd+h` |
| `app.hide_others` | Hide Others | `cmd+opt+h` |
| `app.quit` | Quit drift | `cmd+q` |
| `file.new` | New | `cmd+n` |
| `file.new_tab` | New Tab: an empty document in a tab of the window in front | `cmd+t` |
| `file.open` | Open...: files, each as a tab of the window in front, or a folder, as a window on it | `cmd+o` |
| `file.open_recent` | Open Recent...: a list of the folders and files opened lately | `ctrl+r` |
| `file.open_folder` | Open Folder... | |
| `file.add_folder` | Add Folder to Window... | |
| `file.open_in_full_window` | Open in Full Window | `cmd+return` |
| `tree.new_file` | New File in Folder: make an empty file beside what is selected in the tree (in the folder itself with nothing selected), and ask its name there. Named, it opens | |
| `tree.new_folder` | New Folder: the same, for a folder | |
| `tree.rename` | Rename File...: ask, in the tree, for another name for what is selected there, which is the file being looked at unless you moved the selection. A document open on it keeps its tab and what was typed | |
| `tree.duplicate` | Duplicate: copy what is selected in the tree beside itself, as `name copy.ext`, then `name copy 2.ext`; a folder with everything in it. Nothing is written over, and the copy is selected, not opened | |
| `tree.trash` | Move to Trash: move what is selected in the tree to the Trash, asking first: once, for all of them, when several rows are selected | |
| `tree.reveal` | Reveal in Finder: show what is selected in the tree in Finder, or the folder itself with nothing selected | |
| `tree.copy_path` | Copy Selected Paths | |
| `tree.copy_relative` | Copy Relative Paths | |
| `tree.open_side` | Open to Side | |
| `file.save` | Save | `cmd+s` |
| `file.save_as` | Save As... | `cmd+shift+s` |
| `file.revert` | Revert to Saved | |
| `file.close` | Close: the pane with the keyboard when the window is split, otherwise the tab that is showing; the last tab goes with the window | `cmd+w` |
| `file.close_tab` | Close Tab: the tab that is showing, whatever the panes | |
| `file.remove_folder` | Remove Folder from Window | |
| `file.settings` | Settings...: the same window, from the File menu | |
| `file.close_folder` | Close Folder | |
| `file.close_window` | Close Window | `cmd+shift+w` |
| `edit.undo` | Undo | `cmd+z` |
| `edit.redo` | Redo | `cmd+shift+z` |
| `edit.cut` | Cut | `cmd+x` |
| `edit.copy` | Copy | `cmd+c` |
| `edit.paste` | Paste | `cmd+v` |
| `edit.select_all` | Select All | `cmd+a` |
| `edit.toggle_comment` | Toggle Comment: comment out the cursors' lines the language's way, or bring them back | `cmd+/` |
| `find.show` | Find... | `cmd+f` |
| `find.replace` | Find and Replace... | `cmd+opt+f` |
| `find.next` | Find Next | `cmd+g` |
| `find.previous` | Find Previous | `cmd+shift+g` |
| `find.use_selection` | Use Selection for Find | `cmd+e` |
| `find.in_selection` | Find in Selection | `cmd+opt+l` |
| `find.in_files` | Find in Files... | `cmd+shift+f` |
| `find.undo_replace_in_files` | Undo Replace in Files | |
| `pin.add` | Pin Selection | `cmd+shift+h` |
| `pin.clear` | Clear Pins | |
| `selection.select_next_occurrence` | Select Next Occurrence | `cmd+opt+e` |
| `selection.add_cursor_above` | Add Cursor Above | `ctrl+shift+up` |
| `selection.add_cursor_below` | Add Cursor Below | `ctrl+shift+down` |
| `selection.expand` | Expand Selection: to the next larger thing the language sees around it | `ctrl+shift+cmd+right` |
| `selection.shrink` | Shrink Selection: back the way Expand Selection came | `ctrl+shift+cmd+left` |
| `pane.split_right` | Split Right | `cmd+d` |
| `pane.split_down` | Split Down | `cmd+shift+d` |
| `pane.focus_left` | Focus Pane Left | `cmd+opt+left` |
| `pane.focus_right` | Focus Pane Right | `cmd+opt+right` |
| `pane.focus_up` | Focus Pane Above | `cmd+opt+up` |
| `pane.focus_down` | Focus Pane Below | `cmd+opt+down` |
| `pane.divider_left` | Move Divider Left | `cmd+ctrl+left` |
| `pane.divider_right` | Move Divider Right | `cmd+ctrl+right` |
| `pane.divider_up` | Move Divider Up | `cmd+ctrl+up` |
| `pane.divider_down` | Move Divider Down | `cmd+ctrl+down` |
| `pane.equalize` | Equalize Panes | `cmd+ctrl+=` |
| `pane.zoom` | Zoom Pane | `cmd+shift+return` |
| `view.soft_wrap` | Soft Wrap: lines too long for the pane go on over more rows | `ctrl+shift+cmd+l` |
| `view.sidebar` | Sidebar: show or hide what is down the left of a window opened on a folder: its tree, or the search panel | `cmd+b` |
| `view.files` | Show Files: the folder's tree, where the search panel was, with the keyboard in it | `cmd+shift+e` |
| `view.language` | Set Language...: put the file in a language whatever it is called, or back to Automatic | |
| `view.markdown_preview` | Toggle Markdown Preview | `cmd+shift+v` |
| `view.increase_font_size` | Increase Font Size | `cmd+=` |
| `view.decrease_font_size` | Decrease Font Size | `cmd+-` |
| `view.reset_font_size` | Reset Font Size | `cmd+0` |
| `view.fold` | Fold: collapse the enclosing indented block, Markdown section or TOML table. Repeat to fold its parent. Margin markers fold from a specific line | `cmd+opt+[` |
| `view.unfold` | Unfold: show what is folded under the caret's line; so does a click on its mark or on the dots after it | `cmd+opt+]` |
| `view.fold_all` | Fold All: fold everything that can be, at every depth | |
| `view.unfold_all` | Unfold All: show every line | |
| `go.command_palette` | Command Palette... | `cmd+shift+p` |
| `go.file` | Go to File...: a list of the folder's files (every folder's, each named, in a window of several) that narrows as you type some of a path; what git ignores is left out | `cmd+p` |
| `go.activity` | Show Activity | |
| `go.context_menu` | Show Context Menu | `shift+f10` |
| `go.line` | Go to Line... | `ctrl+g` |
| `go.symbol` | Go to Symbol...: a list of what the file defines (functions, classes, headings); choosing one goes to it | `cmd+shift+o` |
| `go.matching_bracket` | Go to Matching Bracket: each cursor by a bracket goes to just before its partner | `cmd+shift+\` |
| `go.definition` | Go to Definition: Command-click also jumps. Prefer a local match, then offer a list for ambiguous names | `f12` |
| `go.peek_definition` | Peek Definition: preview the first match with the total count. Return jumps, Escape or leaving the line closes it | |
| `go.references` | Find References: ask the server for uses. Without a server, search for the exact whole name | `shift+f12` |
| `go.implementation` | Go to Implementation: where the name at the caret is implemented, as its language server has it | `cmd+f12` |
| `go.type_definition` | Go to Type Definition: where the type of the name at the caret is defined, as its language server has it | |
| `go.callers` | Show Callers: a list of who calls the function at the caret, as its language server has it; choosing one goes to where it calls | `ctrl+shift+h` |
| `go.callees` | Show Callees: a list of whom the function at the caret calls; choosing one goes to it | |
| `go.symbol_in_folder` | Go to Symbol in Folder...: a list of what the folder's files define (every folder's, each named, in a window of several) that narrows as you type some of a name | `cmd+opt+o` |
| `go.back` | Back: return to where the last jump was made from (a definition, a symbol, a line, a file, a search result) | `ctrl+-` |
| `go.forward` | Forward: go again to where Back was pressed | `ctrl+shift+-` |
| `code.hover` | Show Hover: say, in a panel by the caret, what is wrong there and what the file's language server says of the name; so does resting the pointer on a name | `cmd+shift+i` |
| `code.complete` | Complete: filter server suggestions as you type. Return or Tab accepts, Escape closes | `ctrl+space` |
| `code.rename` | Rename Symbol...: change the name at the caret everywhere its language server says it is used. A change to a file that is not open is asked about first, since it is written to disk | `f2` |
| `code.quick_fix` | Quick Fix...: a list of what the file's language server offers to do about what is selected, or where the caret is | `cmd+.` |
| `code.format` | Format Document: lay the file out as its language server would; one step to undo | `ctrl+shift+f` |
| `code.restart_servers` | Restart Language Servers: let every language server go and start them again | |
| `problem.next` | Next Problem: go to the next thing a language server found wrong in the file, and say what it is in the status line | `f8` |
| `problem.previous` | Previous Problem | `shift+f8` |
| `problem.list` | Show Problems...: a list of what language servers have found wrong in every file, the worst first in each; choosing one goes to it | `cmd+shift+m` |
| `task.run` | Run Task...: choose a Make target, package script or build command. See [task input](#text-and-task-input) for the output tab | `cmd+shift+b` |
| `task.stop` | Stop Task: end the task whose output is showing | |
| `project.servers` | Show Language Servers...: inspect server status, failures and the folder each serves | |
| `git.changes` | Show Changes. Filter paths with Command-F, preview with Up and Down, enter the diff with Right and stage or unstage a file with Space | `ctrl+shift+g` |
| `git.stage` | Stage: stage the file selected in the list of changes, or with the keyboard in the editor the file in front | |
| `git.unstage` | Unstage: take that file back out of what is staged, leaving it as it is | |
| `git.stage_all` | Stage All includes files hidden by the filter | |
| `git.unstage_all` | Unstage All includes files hidden by the filter | |
| `git.discard` | Discard Changes...: throw away what is not staged of that file, putting it back as the index has it, or deleting it if git does not know it. Asks first, saying what goes: it cannot be undone | |
| `git.next_change` | Next Change: go to the next run of lines that is not as git's index has it. Those lines are marked in the margin: a bar beside a new or changed line, a short stroke where lines are gone | `f7` |
| `git.previous_change` | Previous Change | `shift+f7` |
| `git.stage_change` | Stage Change: stage the marked run at the caret. Declining a requested save cancels the action | |
| `git.discard_change` | Discard Change...: throw away the change the caret is in, putting its lines back as the index has them. Asks first: it cannot be undone | |
| `git.file_changes` | Show File Changes | |
| `git.commit` | Commit all staged files in the selected repository. Tab moves from the list to the message. Return commits. Option-Return or Shift-Return inserts a line break | |
| `git.amend` | Amend Last Commit: put what is staged into the last commit, with the message in the changes panel, or the one the commit had if there is none | |
| `git.switch_branch` | Switch Branch...: check out a local branch or create a tracking branch from a remote. Git refuses if changes would be lost | |
| `git.new_branch` | New Branch...: ask for a name, make a branch of it where the checkout is, and check it out. Its second row starts the branch elsewhere: it lists every other branch, here and on remotes, to start from | |
| `git.rename_branch` | Rename Branch...: list the branches here, the one checked out too; choosing one asks for its new name. git refuses a name there is already | |
| `git.delete_branch` | Delete Branch...: list the branches here that are not checked out; choosing one deletes it. Asks first if it has commits that are on no other branch | |
| `git.stash` | Stash Changes...: ask what to call it (nothing typed leaves that to git), and put away what has changed in the files git knows, leaving them as the last commit has them | |
| `git.stash_all` | Stash Changes and New Files...: the same, and the files git does not know | |
| `git.stash_files` | Stash Selected Files...: toggle individual files, including new ones. Select the summary row to name and save the stash | |
| `git.stash_pop` | Pop Stash...: list what is put away, each with how many files it holds and which; choosing one brings it back and lets it go | |
| `git.stash_apply` | Apply Stash...: the same, and it stays put away too | |
| `git.stash_drop` | Drop Stash...: list what is put away; choosing one lets it go without bringing it back. Asks first: it cannot be undone | |
| `git.fetch` | Fetch: hear what the remote has, changing nothing here. The status line says "Fetching..." while it runs | |
| `git.pull` | Pull: bring in what the branch that is followed has. The status line says "Pulling..." while it runs | |
| `git.push` | Push: push to the upstream or create one with the same branch name, preferring `origin`. Review any remote changes if refused | |
| `git.push_force` | Push, Overwriting...: push over what the remote has, if that is still what was last fetched from it (`--force-with-lease`, never a plain force). Asks first | |
| `git.stop` | Stop Fetch, Pull, or Push: cancel a running or queued Git transfer. The status line shows progress | |
| `git.log` | Show Log in the editor for the current branch. Command-F filters the loaded commits | |
| `git.history` | Show History across branches. Arrows select, Return moves to files and the diff, Space expands, Escape steps back | |
| `git.file_history` | Show File History in the editor, following renames | |
| `git.function_history` | Show Function History: compare revisions across file renames and whole-function moves, including uncommitted text. Left and Right step, Space shows the commit and Return jumps | |
| `git.blame_line` | Blame Line: say in the status line which commit last changed the line the caret is on, whose it was, and when; of the text as it is in the window, saved or not | |
| `git.blame` | Blame File: group lines by last commit, including unsaved changes. Return jumps to a line, Space or double-click shows its commit. Toggle to close | |
| `git.reflog` | Show Reflog with an inline preview of the commit at each stop | |
| `git.take_ours` | Take Our Side...: settle the conflict in the file selected in the list of changes, or the one in front, by taking the whole of what was here. Asks first: the other side's changes to the file are dropped | |
| `git.take_theirs` | Take Their Side...: the same, taking the whole of what was being brought in | |
| `git.worktrees` | Show Worktrees: inspect branch, changes, ahead and behind counts, lock and last commit | |
| `git.worktree_new` | New Worktree...: default to a sibling directory named for the repository and branch. Choose a different location or a local or remote base in the second row | |
| `git.worktree_remove` | Remove Worktree...: excludes this checkout and the main one. Confirm any uncommitted changes. Windows with unsaved text stay open so you can save elsewhere | |
| `git.worktree_lock` | Lock Worktree...: protect a checkout from removal and pruning, with an optional reason visible in Show Worktrees | |
| `git.worktree_unlock` | Unlock Worktree...: list the worktrees that are locked; choosing one unlocks it | |
| `git.worktree_prune` | Prune Worktrees: forget the worktrees whose folders are gone | |
| `git.tags` | Show Tags: list the repository's tags, newest first, each with its commit, the day it was made, and what it says if it says anything. Choosing one says where it is | |
| `git.tag_new` | New Tag...: ask for a name and make a tag of it at the commit that is checked out. Its second row asks what the tag is to say, and makes one that says it (an annotated tag). git refuses a name there is already | |
| `git.tag_delete` | Delete Tag...: list the tags; choosing one deletes it, here only. Asks first, saying which commit it is on: it cannot be undone | |
| `git.tag_checkout` | Check Out Tag...: list the tags; choosing one checks out its commit, with no branch checked out. git refuses if changes would be lost, and its reason is said | |
| `git.tag_push` | Push Tag...: list the tags; choosing one sends it, alone, to the remote the branch follows, or `origin`. The status line says "Pushing the tag" and its name while it runs, and Stop Fetch, Pull, or Push calls it off | |
| `git.submodules` | Show Submodules: inspect checkout, revision and working tree status by path | |
| `git.submodule_update` | Update Submodules: run `git submodule update --init` after confirming local changes or a different revision. Use Stop Fetch, Pull, or Push to cancel | |
| `flow.find` | Find Flows | |
| `flow.show` | Show Flows | |
| `flow.stop` | Stop Looking | |
| `flow.changed` | Flows Touched by My Change | |
| `flow.changed_since` | Flows Changed Since a Branch... | |
| `flow.reaches_here` | What Reaches Here | |
| `flow.goes_from_here` | Where Does This Go | |
| `flow.all` | Show All Flows | |
| `flow.next_step` | Next Step | `f9` |
| `flow.previous_step` | Previous Step | `shift+f9` |
| `flow.graph` | Show Flow Graph | |
| `flow.origin` | When Did This Path Come In? | |
| `flow.review_fine` | Mark Path Reviewed, Fine... | |
| `flow.review_fix` | Mark Path Needs Fixing... | |
| `flow.review_clear` | Clear Path Review | |
| `flow.mark_source` | Mark as a Source | |
| `flow.mark_sink` | Mark as a Sink | |
| `flow.mark_definition_source` | Mark This Definition as a Source | |
| `flow.mark_definition_sink` | Mark This Definition as a Sink | |
| `flow.remove_mark` | Remove a Mark... | |
| `flow.catalog` | What Flow Looks For | |
| `flow.rules` | Project Rules... | `cmd+opt+shift+r` |
| `flow.chat` | Ask Drift... | `cmd+opt+shift+a` |
| `flow.ask_selection` | Ask About Selection... | |
| `flow.edit_file` | Edit File with Drift... | |
| `flow.console` | Flow Console | `cmd+opt+shift+f` |
| `flow.check_rules` | Check Rules | |
| `flow.mark_check` | Mark as a Check... | |
| `flow.sanction` | Make This the Standard Way of a Family... | |
| `flow.gate_status` | Commit Check Status | |
| `flow.capabilities` | Capabilities | |
| `flow.point_capability` | Make This the Standard Way... | |
| `flow.why_capability` | Why Is This a Capability? | |
| `flow.export_report` | Write Out as a Report | |
| `flow.export_sarif` | Write Out as SARIF | |
| `window.minimize` | Minimize | `cmd+m` |
| `window.zoom` | Zoom | |
| `tab.next` | Show Next Tab: the next document open in the window, in the pane with the keyboard | `cmd+shift+]` |
| `tab.previous` | Show Previous Tab | `cmd+shift+[` |
| `tab.to_new_window` | Move Tab to New Window | |
| `tab.pin` | Pin Tab | |
| `tab.list` | Show Open Tabs... | |
| `tab.copy_path` | Copy File Path | |
| `tab.copy_relative` | Copy Relative Path | |
| `tab.reveal` | Reveal File in Finder | |
| `tab.close_saved` | Close Saved Tabs | |
| `tab.close_others` | Close Other Saved Tabs | |

## Tabs and context menus

Right-click a tab to move it into or out of split screen. Moving the
last tab out of a pane closes that pane. Closing a tab that another pane
also shows closes it in that pane alone. The document stays open there.
A tab for a file outside the window's folders names the folder it is in,
and the breadcrumbs say it is outside. In the editor, right-click
inside the selection to keep it, or elsewhere to move the caret.
The menu shows applicable actions for the selection, symbol, language
server and changed lines.

## In the tree

With the keyboard in the folder's tree, these keys are the tree's own,
whatever the menus have them as. They are not commands, and `keys.toml`
does not change them.

- Up and Down move the selection; Right opens a folder, then goes into
  it; Left closes it, or goes out to the folder a row is in.
- Return opens the selected file, or opens or closes the selected
  folder. It does not rename, as it does in Finder.
- Shift with Up or Down extends the selection a row at a time, from
  the row it started on. A Cmd-click adds a row to what is selected, or
  takes it out; a Shift-click selects every row from where the
  selection started to the one clicked. Neither opens anything.
- F2 renames the selected row: its name becomes a field, with all but
  the extension selected. Return gives it the name; Escape leaves it as
  it was. (In the text, F2 is Rename Symbol.) With several rows
  selected it is the one selected last.
- Cmd+Delete moves what is selected to the Trash, asking first: once,
  for all of them, when several rows are selected.

A right click on a row offers New File, New Folder, Rename...,
Duplicate, Move to Trash, and Reveal in Finder; below the rows, the
first two, for the folder itself. On one of several selected rows it
is for all of them, and has no Rename. A row dragged onto a folder
moves there, with the other selected rows if it is one of several, and
a file dragged in from Finder is copied in. Nothing is written over
without being asked about, and what is replaced goes to the Trash.

## Feature commands

Bind [external commands](extending.md#a-feature) by ID, for example
`todo.add = "cmd+ctrl+t"`. drift keeps unknown IDs for later registration
when both parts contain only lowercase letters, digits, `-` and `_` and
the prefix is outside drift's built-in namespaces. A registered feature
can take over an existing binding. Features have no default shortcuts.

## Text and task input

macOS handles ordinary text keys, including overrides in
`~/Library/KeyBindings/DefaultKeyBinding.dict`. In a running task's tab,
type a line and press Return to send it. Delete edits the pending line.
Ctrl+C interrupts the task and Ctrl+D sends pending input or ends input
on an empty line. These bindings are fixed. When the task ends, typing
edits the tab's text.
