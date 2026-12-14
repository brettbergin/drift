# Keys

Every menu item in drift is a command with a name, and a key you can
change in Settings > Keys. The keys you give are kept in drift's
settings database with the rest of your settings, on the Mac and on
Linux ([config.md](config.md), The settings database), and every
window takes a change in at once. The keys the commands come with are
kept there too, as drift's: a key you set back to its command's own is
drift's again (`drift ctl config.list '{"kind": "key"}'` shows both).

A `keys.toml` is still a way to hand drift keys: put one in drift's
settings folder, `~/.config/drift` (`$XDG_CONFIG_HOME/drift` when that
is set, and the folder `DRIFT_CONFIG_DIR` names outright), and drift
takes it into the database and renames it `keys.toml.imported`. It is
written like this:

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
- A mistake is reported in the system log (`make logs`) and on
  standard error, and changes nothing else: the other keys still
  apply.
- `drift ctl config.set '{"kind": "key", "name": "pane.zoom", "value":
  "f6"}'` gives a command a key from outside drift, and `config.reset`
  gives it back its own (docs/commands.md).

A file taken in is TOML, of which drift reads tables, dotted keys,
strings, numbers, booleans, and arrays. Settings that are not keys are
in [config.md](config.md).

## Commands and their default keys

Panes have the keys Ghostty uses for splits, so the hands that split a
terminal split an editor.

| Command | Does | Default key |
|---|---|---|
| `app.about` | About drift | |
| `app.notices` | Third-Party Notices: the licenses of what drift is built from (THIRD_PARTY_NOTICES.txt) | |
| `app.check_for_updates` | Check for Updates... | |
| `app.settings` | Settings...: the window that sets everything in [config.md](config.md), the keys here, and the colors in [theme.md](theme.md); a change waits for its Apply | `cmd+,` |
| `app.hide` | Hide drift | `cmd+h` |
| `app.hide_others` | Hide Others | `cmd+opt+h` |
| `app.quit` | Quit drift | `cmd+q` |
| `file.new` | New | `cmd+n` |
| `file.new_tab` | New Tab: an empty document in a tab of the window in front | `cmd+t` |
| `file.open` | Open...: files, each as a tab of the window in front, or a folder, as a window on it | `cmd+o` |
| `file.open_recent` | Open Recent...: a list of the folders and files opened lately | `ctrl+r` |
| `file.open_folder` | Open Folder...: put this window on a folder you choose, in place of the one it is on, which closes first as Close Folder closes it. The tabs stay. A folder another window is on brings that window forward instead. A window with several folders asks first, since they all go | |
| `file.add_folder` | Add Folder to Window...: put another folder in this window, below the others; the tree then has a top row for each, which can be dragged into another order. A folder the window has, or one inside one it has, is shown and selected instead; one that holds a folder the window has is not added. A window on no folder goes onto it, as with Open Folder. From a terminal, `drift --add <folder>` | |
| `file.open_in_full_window` | Open in Full Window: make a Quick Edit window (the small one a file opened from Finder or from the space-bar preview gets) a window of the IDE, on the file's project. Escape closes a Quick Edit window | `cmd+return` |
| `tree.new_file` | New File in Folder: make an empty file beside what is selected in the tree (in the folder itself with nothing selected), and ask its name there. Named, it opens | |
| `tree.new_folder` | New Folder: the same, for a folder | |
| `tree.rename` | Rename File...: ask, in the tree, for another name for what is selected there, which is the file being looked at unless you moved the selection. A document open on it keeps its tab and what was typed | |
| `tree.duplicate` | Duplicate: copy what is selected in the tree beside itself, as `name copy.ext`, then `name copy 2.ext`; a folder with everything in it. Nothing is written over, and the copy is selected, not opened | |
| `tree.trash` | Move to Trash: move what is selected in the tree to the Trash, asking first: once, for all of them, when several rows are selected | |
| `tree.reveal` | Reveal in Finder: show what is selected in the tree in Finder, or the folder itself with nothing selected | |
| `file.save` | Save | `cmd+s` |
| `file.save_as` | Save As... | `cmd+shift+s` |
| `file.revert` | Revert to Saved | |
| `file.close` | Close: the pane with the keyboard when the window is split, otherwise the tab that is showing; the last tab goes with the window | `cmd+w` |
| `file.close_tab` | Close Tab: the tab that is showing, whatever the panes | |
| `file.remove_folder` | Remove Folder from Window: take one of this window's folders out of it (also on a folder's top row in the tree); with several it asks which. Its files' tabs stay open; a task running in it is asked about first. The last folder goes as Close Folder | |
| `file.settings` | Settings...: the same window, from the File menu | |
| `file.close_folder` | Close Folder: the window lets go of its folder (every one, with several) and stays open with its tabs, unsaved text and all; the tree and the panels in its place go, and the folder's search, git, flows, and tasks with them (it asks before stopping a task) | |
| `file.close_window` | Close Window | `cmd+shift+w` |
| `edit.undo` | Undo | `cmd+z` |
| `edit.redo` | Redo | `cmd+shift+z` |
| `edit.cut` | Cut | `cmd+x` |
| `edit.copy` | Copy | `cmd+c` |
| `edit.paste` | Paste | `cmd+v` |
| `edit.select_all` | Select All | `cmd+a` |
| `edit.toggle_comment` | Toggle Comment: comment out the cursors' lines the language's way, or bring them back | `cmd+/` |
| `find.show` | Find...: a bar under the panes to look for text in the document; what is selected on one line is what it looks for. Return goes to the next match, Shift+Return to the one before, Escape puts the bar away | `cmd+f` |
| `find.replace` | Find and Replace...: the find bar with a second row, to replace the selected match or all of them | `cmd+opt+f` |
| `find.next` | Find Next: the next match of what was last looked for, with the bar up or not | `cmd+g` |
| `find.previous` | Find Previous | `cmd+shift+g` |
| `find.use_selection` | Use Selection for Find: what is selected becomes what Find Next looks for, without showing the bar | `cmd+e` |
| `find.in_selection` | Find in Selection: keep the find bar to what is selected, as the edits move it, or let go of that; the bar shows, and the switch on the bar beside Regular Expression does the same. What it keeps to is shaded. With nothing selected it stays off, and it is turned off when the bar is put away or another document is shown | `cmd+opt+l` |
| `find.in_files` | Find in Files...: search the folder (every folder of a window of several, each folder's results under a row with its name), in a panel where its tree was; the arrows go through the results and show each in the editor, Return opens one, and Replace All asks before it writes. In the search field the up arrow steps back through what was looked for before and the down arrow comes forward, as they do in the find bar's. In the results, Delete (or a click with Option) leaves a match out of Replace All, or on a file's row the whole file, and again takes it back in; what is left out is struck out | `cmd+shift+f` |
| `find.undo_replace_in_files` | Undo Replace in Files: put back the files the last Replace All in this window's folders wrote, as they were before it; the Undo Replace button under the summary does the same. A file that has changed since, or is open with unsaved changes, is left alone and named | |
| `pin.add` | Pin Selection: keep what is selected (or, from the find bar or the search panel, what that is looking for) picked out in every file, in a color of its own; up to eight at once. Clicking a pin's chip in the status line lets go of it | `cmd+shift+h` |
| `pin.clear` | Clear Pins: let go of every pin | |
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
| `view.markdown_preview` | Toggle Markdown Preview: open a tab that draws the Markdown file with the keyboard as what it says, as it is typed, at the editor's font size, in the pane on the file's right (made if there is none); again, or in the preview, close it. The preview is a tab like any other: drag it between panes, into and out of split screen, or to another window, where its file goes with it. It is of that one file, scrolls with it to the part at the top of the editor (scrolling the preview moves no file), and closes with the file's tab. A session does not keep it | `cmd+shift+v` |
| `view.increase_font_size` | Increase Font Size: draw the editor's text a point bigger, in every window, up to 72 points, and the side (the tree and the panels in its place), the tabs, the breadcrumbs, and the status line bigger by as much. The size lasts until Reset Font Size or until drift quits; the size that lasts is `font-size` in your Ghostty config | `cmd+=` |
| `view.decrease_font_size` | Decrease Font Size: a point smaller, down to 6 points | `cmd+-` |
| `view.reset_font_size` | Reset Font Size: back to the size your settings give, which the text then follows again | `cmd+0` |
| `view.fold` | Fold: put away, under the line it starts on, whatever the caret is in: what is indented under a line, a Markdown section, a TOML table; on what is folded already, what is around it. A click on a line's mark in the margin does the same for what that line starts | `cmd+opt+[` |
| `view.unfold` | Unfold: show what is folded under the caret's line; so does a click on its mark or on the dots after it | `cmd+opt+]` |
| `view.fold_all` | Fold All: fold everything that can be, at every depth | |
| `view.unfold_all` | Unfold All: show every line | |
| `go.command_palette` | Command Palette... | `cmd+shift+p` |
| `go.file` | Go to File...: a list of the folder's files (every folder's, each named, in a window of several) that narrows as you type some of a path; what git ignores is left out | `cmd+p` |
| `go.line` | Go to Line... | `ctrl+g` |
| `go.symbol` | Go to Symbol...: a list of what the file defines (functions, classes, headings); choosing one goes to it | `cmd+shift+o` |
| `go.matching_bracket` | Go to Matching Bracket: each cursor by a bracket goes to just before its partner | `cmd+shift+\` |
| `go.definition` | Go to Definition: go to where the name at the caret is defined. The file's language server is asked, if it has one; if that has nothing to say, or takes too long, the folder's own index of names answers: one definition is gone to, and so is the one in the file being read; several that are no likelier than each other are a list. A click on a name with Command held does the same; while Command is held, the name under the pointer is underlined in the link color and the pointer is a hand | `f12` |
| `go.peek_definition` | Peek Definition: show where the name at the caret is defined, in a few lines laid under the caret's line, without leaving the file. It is found as Go to Definition finds it; of several definitions the first is shown, and the bar over it says how many there are. Return goes there, as a jump Back returns from; Escape, or leaving the line, puts it away | |
| `go.references` | Find References: list every place the name at the caret is used, in the search panel: where the file's language server says, or with no server every place in the window's folders the name is written, whole and as it is | `shift+f12` |
| `go.implementation` | Go to Implementation: where the name at the caret is implemented, as its language server has it | `cmd+f12` |
| `go.type_definition` | Go to Type Definition: where the type of the name at the caret is defined, as its language server has it | |
| `go.callers` | Show Callers: a list of who calls the function at the caret, as its language server has it; choosing one goes to where it calls | `ctrl+shift+h` |
| `go.callees` | Show Callees: a list of whom the function at the caret calls; choosing one goes to it | |
| `go.symbol_in_folder` | Go to Symbol in Folder...: a list of what the folder's files define (every folder's, each named, in a window of several) that narrows as you type some of a name | `cmd+opt+o` |
| `go.back` | Back: return to where the last jump was made from (a definition, a symbol, a line, a file, a search result) | `ctrl+-` |
| `go.forward` | Forward: go again to where Back was pressed | `ctrl+shift+-` |
| `code.hover` | Show Hover: say, in a panel by the caret, what is wrong there and what the file's language server says of the name; so does resting the pointer on a name | `cmd+shift+i` |
| `code.complete` | Complete: list what the file's language server says could be typed at the caret. The list also comes up as you type a name, and narrows as you type more; Return or Tab takes the one selected, Escape puts it away | `ctrl+space` |
| `code.rename` | Rename Symbol...: change the name at the caret everywhere its language server says it is used. A change to a file that is not open is asked about first, since it is written to disk | `f2` |
| `code.quick_fix` | Quick Fix...: a list of what the file's language server offers to do about what is selected, or where the caret is | `cmd+.` |
| `code.format` | Format Document: lay the file out as its language server would; one step to undo | `ctrl+shift+f` |
| `code.restart_servers` | Restart Language Servers: let every language server go and start them again | |
| `problem.next` | Next Problem: go to the next thing a language server found wrong in the file, and say what it is in the status line | `f8` |
| `problem.previous` | Previous Problem | `shift+f8` |
| `problem.list` | Show Problems...: a list of what language servers have found wrong in every file, the worst first in each; choosing one goes to it | `cmd+shift+m` |
| `task.run` | Run Task...: a list of what the folder's projects can run (Makefile targets, package scripts, the usual build and test commands; every folder's, each run in its own, in a window of several); what one prints goes in a tab of its own, in the colors it printed it in. While it runs, what you type in that tab goes to it: see the end of this page | `cmd+shift+b` |
| `task.stop` | Stop Task: end the task whose output is showing | |
| `project.servers` | Show Language Servers...: a list of the language servers that have been started, each with how it is doing (starting, running, stopped, or crashed, and why) and the folder it serves, and of those a language needs that are missing; choosing a server starts it again, and choosing a missing one says how to get it | |
| `git.changes` | Show Changes: put what has changed in the folder's repository down the side, in the tree's place: what is staged, then what is not, with a field for a commit's message above, which grows with its lines. In the list the up and down arrows move, the right arrow shows the file's changes (as Show File Changes does), Return opens the file, Space stages it or unstages it, and Delete discards its changes. In a window of several folders there is a section for each repository the folders are in, headed by its name and branch (a folder in none has none); what is done to a row is done in its repository, and a commit goes to the repository chosen last, by a row or by clicking its heading, which the line over the list names. The rest of the Git menu acts on the repository of the file in front | `ctrl+shift+g` |
| `git.stage` | Stage: stage the file selected in the list of changes, or with the keyboard in the editor the file in front | |
| `git.unstage` | Unstage: take that file back out of what is staged, leaving it as it is | |
| `git.stage_all` | Stage All | |
| `git.unstage_all` | Unstage All | |
| `git.discard` | Discard Changes...: throw away what is not staged of that file, putting it back as the index has it, or deleting it if git does not know it. Asks first, saying what goes: it cannot be undone | |
| `git.next_change` | Next Change: go to the next run of lines that is not as git's index has it. Those lines are marked in the margin: a bar beside a new or changed line, a short stroke where lines are gone | `f7` |
| `git.previous_change` | Previous Change | `shift+f7` |
| `git.stage_change` | Stage Change: stage the change the caret is in, which is the run of lines marked there and no other. git stages what is on disk, so a file with unsaved text is saved first, which is asked; declined, nothing is staged. Stage, Discard Changes, and Discard Change ask the same | |
| `git.discard_change` | Discard Change...: throw away the change the caret is in, putting its lines back as the index has them. Asks first: it cannot be undone | |
| `git.file_changes` | Show File Changes: show what has changed of the file selected in the list of changes, or the one in front, in a window beside this one: what is staged, then what is not, a hunk at a time, each line with its numbers and what changed inside it drawn stronger. Each hunk has buttons to stage, unstage, or discard it; with the keyboard the arrows go from hunk to hunk, Space stages or unstages, Delete discards (asking first), Return opens the file at the hunk, and Escape goes back to the editor. Lines are colored as the file's language. The right arrow goes into a hunk at its first change: the arrows then go from line to line, with Shift choosing every line passed, and Space and Delete act on the chosen lines alone; the left arrow or Escape comes back out to the hunk. A click chooses a line, and a click with Shift or a drag chooses every line to it. A file in conflict is shown a place at a time, with our lines, what was there before, and theirs: O takes ours, T theirs, and B both, as the buttons do, in the file on disk (one open with unsaved text is saved first, which is asked); taking one side asks first, and the file is staged once no place is left | |
| `git.commit` | Commit: commit what is staged, with the message in the changes panel, in the repository chosen there (with one folder, its repository). Return in the message does the same; Option-Return starts its next line, for a message with a body under its first line | |
| `git.amend` | Amend Last Commit: put what is staged into the last commit, with the message in the changes panel, or the one the commit had if there is none | |
| `git.switch_branch` | Switch Branch...: list the other branches, here and on remotes; choosing one checks it out. A remote's branch is checked out as a branch here that follows it. git refuses if changes would be lost, and its reason is said | |
| `git.new_branch` | New Branch...: ask for a name, make a branch of it where the checkout is, and check it out. Its second row starts the branch elsewhere: it lists every other branch, here and on remotes, to start from | |
| `git.rename_branch` | Rename Branch...: list the branches here, the one checked out too; choosing one asks for its new name. git refuses a name there is already | |
| `git.delete_branch` | Delete Branch...: list the branches here that are not checked out; choosing one deletes it. Asks first if it has commits that are on no other branch | |
| `git.stash` | Stash Changes...: ask what to call it (nothing typed leaves that to git), and put away what has changed in the files git knows, leaving them as the last commit has them | |
| `git.stash_all` | Stash Changes and New Files...: the same, and the files git does not know | |
| `git.stash_files` | Stash Selected Files...: list the files that have changed to pick from. Choosing one picks it (choosing it again takes it back out), and the list comes back with what would be put away at its top; choosing that asks what to call it, and puts those files away and no others, a new file among them too | |
| `git.stash_pop` | Pop Stash...: list what is put away, each with how many files it holds and which; choosing one brings it back and lets it go | |
| `git.stash_apply` | Apply Stash...: the same, and it stays put away too | |
| `git.stash_drop` | Drop Stash...: list what is put away; choosing one lets it go without bringing it back. Asks first: it cannot be undone | |
| `git.fetch` | Fetch: hear what the remote has, changing nothing here. The status line says "Fetching..." while it runs | |
| `git.pull` | Pull: bring in what the branch that is followed has. The status line says "Pulling..." while it runs | |
| `git.push` | Push: send the branch that is checked out to the one it follows, or if it follows none, to one of its name on the remote (`origin`, if there is one of that name), which it then follows. Refused, with git's reason, if the remote has what is not here. The status line says "Pushing" and the branch while it runs | |
| `git.push_force` | Push, Overwriting...: push over what the remote has, if that is still what was last fetched from it (`--force-with-lease`, never a plain force). Asks first | |
| `git.stop` | Stop Fetch, Pull, or Push: call off the fetch, pull, or push that is running, or waiting its turn. git is stopped, and the status line says it was called off. While one runs the status line says how far it has got, as git tells it ("Fetching... Receiving objects 45%") | |
| `git.log` | Show Log: list the commits of the branch that is checked out, newest first, each with its short name, its author, its day, and the branches at it. Choosing one shows it as Show History does | |
| `git.history` | Show History: draw the log of every branch in a window beside this one, a line of the graph for each line of history beside the commits. The arrows choose a commit, and under the log are its whole message and the files it changed; Return goes to the files, and Return on one shows what the commit did to it, as Show File Changes does. More of the log is read as its end is scrolled near | |
| `git.file_history` | Show File History: list the commits that changed the file in front. Choosing one shows it as Show History does, without the graph | |
| `git.function_history` | Show Function History: show the function the caret is in a version at a time, in a window beside this one, with a slider across its top: the oldest version at its left, the newest at its right. A version is the function as one commit left it, followed through its file's new names and, where a commit wrote it all at once and took the same lines out of another file, to that file; text that is in no commit is the newest. Under the slider are the version's commit, who made it and when, and what it did; the lines it wrote are marked. In the list the left and right arrows move a version, Space shows the version's commit, and Return goes to the function | |
| `git.blame_line` | Blame Line: say in the status line which commit last changed the line the caret is on, whose it was, and when; of the text as it is in the window, saved or not | |
| `git.blame` | Blame File: show the lines of the file in front, as they are in the window, saved or not, in a window beside this one, each beside who last changed it. The lines one commit last changed, next to each other, are a run, named at its top with the commit, who made it, and the day, and its first line under that. Return goes to the selected line, and Space (or a double click on the run) shows its commit. It is read again a moment after the text changes. Again puts it away | |
| `git.reflog` | Show Reflog: list where the checkout has been, newest first | |
| `git.take_ours` | Take Our Side...: settle the conflict in the file selected in the list of changes, or the one in front, by taking the whole of what was here. Asks first: the other side's changes to the file are dropped | |
| `git.take_theirs` | Take Their Side...: the same, taking the whole of what was being brought in | |
| `git.worktrees` | Show Worktrees: list every worktree of the repository, its own folder first: what is checked out in each, how much has changed there, how far it is ahead and behind, whether it is locked, and its last commit. Choosing one opens its folder, in the window that is on it already if there is one | |
| `git.worktree_new` | New Worktree...: ask for a branch and make a worktree for it in a folder beside the repository's, named for both (`drift-fix-it` beside `drift`), then open it. A branch there is not yet is made where this window's checkout is; one there is, is checked out. Its second row chooses: where a new branch starts (this checkout, or any other branch, here or on a remote), then whether the folder goes beside the repository's or somewhere else, chosen in a panel | |
| `git.worktree_remove` | Remove Worktree...: list the worktrees other than this window's and the repository's own; choosing one removes its folder and keeps its branch. Asks first if files in it have changes that are in no commit. A window on a worktree that is removed, from here or in a terminal, closes; one with unsaved text stays open and says so until that is saved somewhere else | |
| `git.worktree_lock` | Lock Worktree...: list the worktrees that are not locked; choosing one asks why (nothing need be said), and locks it, so that it is neither removed nor forgotten. The reason is shown in Show Worktrees | |
| `git.worktree_unlock` | Unlock Worktree...: list the worktrees that are locked; choosing one unlocks it | |
| `git.worktree_prune` | Prune Worktrees: forget the worktrees whose folders are gone | |
| `git.tags` | Show Tags: list the repository's tags, newest first, each with its commit, the day it was made, and what it says if it says anything. Choosing one says where it is | |
| `git.tag_new` | New Tag...: ask for a name and make a tag of it at the commit that is checked out. Its second row asks what the tag is to say, and makes one that says it (an annotated tag). git refuses a name there is already | |
| `git.tag_delete` | Delete Tag...: list the tags; choosing one deletes it, here only. Asks first, saying which commit it is on: it cannot be undone | |
| `git.tag_checkout` | Check Out Tag...: list the tags; choosing one checks out its commit, with no branch checked out. git refuses if changes would be lost, and its reason is said | |
| `git.tag_push` | Push Tag...: list the tags; choosing one sends it, alone, to the remote the branch follows, or `origin`. The status line says "Pushing the tag" and its name while it runs, and Stop Fetch, Pull, or Push calls it off | |
| `git.submodules` | Show Submodules: list the repository's submodules by path, each with how it stands: up to date, not checked out yet, moved to another commit than the one recorded, or with changes of its own. Choosing one says so in the status line | |
| `git.submodule_update` | Update Submodules: check out in every submodule the commit the repository records for it, cloning those not checked out yet (`git submodule update --init`). Asks first if one has moved or has changes of its own. The status line says "Updating submodules..." while it runs, and Stop Fetch, Pull, or Push calls it off | |
| `flow.find` | Find Flows: look through the folder (in a window of several, that of the file in front, which the panel names; what is found stays that folder's) for the ways, by calls, from where a stranger's data comes in to where it must not reach unchecked, and list them down the side in the tree's place. It is reachability, not proof: calls are followed, values are not (docs/flow.md). Text that is not saved is looked through as it is | |
| `flow.show` | Show Flows: put what was found down the side again, without looking again; or look, if nothing has been looked for. In the list the arrows move, Return opens or closes a path and on a step goes to it, and the editor follows a step that is come to. While the list is shown, every line of the open path is tinted in every file it passes through, the step the list is on more strongly | |
| `flow.stop` | Stop Looking: call off a look that is under way | |
| `flow.changed` | Flows Touched by My Change: look through the folder compared with the last commit, and list only the paths that what is not committed touches: those with a step on a line written since (staged or not, and all of a file git has not been told of), and those that were not there at that commit. Each says which it is. Looks made after, by hand or by themselves, are compared too, until Show All Flows | |
| `flow.changed_since` | Flows Changed Since a Branch...: the same, compared with where the checkout left the branch that is chosen, so that what was committed since counts and what the branch has done since does not | |
| `flow.reaches_here` | What Reaches Here: look through the folder with the function the caret is in as the one sink, and list the paths, by calls, from the sources the rules know to it. No rule is written. Looks made after, by hand or by themselves, ask about the same function, by its name wherever it then is, until Find Flows or Show All Flows | |
| `flow.goes_from_here` | Where Does This Go: the same, with the function the caret is in as the one source: the paths from it to the sinks the rules know | |
| `flow.all` | Show All Flows: list every path again, of what was found already, and stop comparing; after one function was asked about, look through the folder again for every flow | |
| `flow.next_step` | Next Step: go to the next step of the path that is open, toward its sink. The editor shows the step; the keyboard stays where it is | `f9` |
| `flow.previous_step` | Previous Step: toward its source | `shift+f9` |
| `flow.graph` | Show Flow Graph: draw what was found, a box for each function a path goes through, the functions that hold a source along the top and what they reach under them. A line is a call, a dashed line what is handed back, a dotted line a function written inside another. The path the list is on is picked out and the rest dimmed, and the step it is at is in the caret's color. Choosing a box goes to its function; choosing a line selects the hop that makes it and shows its line in the editor; in the graph the arrows step along the path, and Escape gives the editor the keyboard | |
| `flow.origin` | When Did This Path Come In?: look back along the first parents of what is checked out for the commit that brought the path the flow list is on into the folder, and say it in the status line, with who made it and when, and show the commit. The folder is read as commits had it, by the rules as they are now, halving the commits each time; the path is there if calls lead from the same kind of source to the same kind of sink by functions of the same names, whatever files they are in. This is when the calls came to be, not when data arrived; a path that came and went may have come in more than once, and this is one of those times | |
| `flow.review_fine` | Mark Path Reviewed, Fine...: say of the path the flow list is on that it was looked at and is fine, with a note if one is typed. Kept in `.drift/flow-reviews.toml` by the path's fingerprint (the rule at each end and the functions it goes through), so it holds while lines move; the list then puts the path under Reviewed, below the new ones, and SARIF writes it out as suppressed | |
| `flow.review_fix` | Mark Path Needs Fixing...: the same, saying it needs fixing; SARIF does not suppress it | |
| `flow.review_clear` | Clear Path Review: take back what was said of the path the flow list is on, which goes back among the new | |
| `flow.mark_source` | Mark as a Source: make calls of the name at the caret sources, in the folder's own rules (`.drift/flow.toml`), and look again if a look has been made | |
| `flow.mark_sink` | Mark as a Sink: the same, as sinks | |
| `flow.mark_definition_source` | Mark This Definition as a Source: mark the one thing the name at the caret is, where the folder's index of names says it is defined (the one the caret is on, the only one, or one chosen from several), so that calls of others of its name are not sources; and look again if a look has been made. What was made is said: "the one in db.py", or, from an engine that marks names only, that the name was marked | |
| `flow.mark_definition_sink` | Mark This Definition as a Sink: the same, as a sink | |
| `flow.remove_mark` | Remove a Mark...: list the names that are marked in the folder's own rules, the name at the caret first, and take the chosen one's rule out of `.drift/flow.toml`, leaving the rest of the file as it is written; and look again if a look has been made | |
| `flow.catalog` | What Flow Looks For: open the folder's Flow Console at Sources & Sinks | |
| `flow.rules` | Project Rules... | `cmd+opt+shift+r` |
| `flow.chat` | Ask Drift...: toggle the right chat sidebar and preview context before sending | `cmd+opt+shift+a` |
| `flow.console` | Flow Console: open the folder's Flow Console in a tab: every source, sink and mark Flow knows (the packs' and the folder's own), each switched on or off here; what the folder requires of its paths, each with how it stands; what has been said of its paths; and how far a look goes. Every change is written to `.drift/flow.toml` as text, its comments and order kept, and a look is made again if one has been. One console per folder; choosing it again shows that one | `cmd+opt+shift+f` |
| `flow.check_rules` | Check Rules: check now what the folder requires of its paths (`[[require]]` in `.drift/flow.toml`), and list each path that breaks a rule, at its sink; choosing one goes there. The rules are checked by themselves as the text is typed, a moment after the typing stops, and when a file is saved: what breaks one is underlined at the path's sink and is a problem like any other (F8, Show Problems), and is said when it is new (docs/flow.md) | |
| `flow.mark_check` | Mark as a Check...: mark calls of the name at the caret as being for something, typed in a word (`auth`, `sanitize`), in the folder's own rules (`[[mark]]`), for a rule's `through` to name; the rules are checked again | |
| `flow.sanction` | Make This the Standard Way of a Family...: with the caret on or in a function's definition, ask what it is the standard way to do: a family it calls itself (`cipher`), found by a scan of the folder, or words of your own. For a family, what would be written is shown first (an Only Allowed Here rule, and a mark of kind `sanctioned` tied to the definition) with each call elsewhere that breaks it today; Write writes them and allows those calls as exceptions in `.drift/accepted.toml`, so that only a new one is refused. For words of your own the function is marked and the Flow Console opens on the rule to finish: none is guessed (docs/assertions.md) | |
| `flow.gate_status` | Commit Check Status: open the folder's Flow Console at Rules, the top of which says whether the folder is in a git repository, whether drift's commit check (the gate) is on there (its three hooks, and their program) with Turn On Commit Check and Turn Off Commit Check, which commits went round it, with Check Them Now, and how the sign-off (the seal) over the rules stands, with what changed since it and Sign Off (docs/gate.md) | |
| `flow.capabilities` | Capabilities: open the folder's Flow Console at Capabilities: how the folder does each common thing today (HTTP calls, configuration, subprocesses, ...), ranked by how far each has spread, each way with where it is, who calls it and whether drift is sure; Make This the Standard, Also Allow Here and Stop Enforcing; and the packages the folder uses, with Record in the Lock (docs/capabilities.md) | |
| `flow.point_capability` | Make This the Standard Way...: with the caret on or in a function, say what it looks like (its effects, its shape) and the functions of the folder shaped like it, first, as suggestions that are never counted and never block; then make it the standard way: of the capability its effects fit, or of a capability of the folder's own named in words (money rounding, validation), kept by its fingerprint. Where its effects fit a capability it also offers to enforce it as the only way of that capability in Capabilities (docs/capabilities.md) | |
| `flow.why_capability` | Why Is This a Capability?: what the caret's line reaches at the edge of the language's runtime, and the chain of calls that takes it there, each line going to its call; the editor's menu names the capability where the line's own sites carry one (Why Is This HTTP Calls?). The first asking sums the folder up (docs/capabilities.md) | |
| `flow.export_report` | Write Out as a Report: open what was found as a report in Markdown, a document in no file yet, to be saved wherever it is wanted | |
| `flow.export_sarif` | Write Out as SARIF: the same, as SARIF 2.1.0, a result for each path with the path as its code flow | |
| `window.minimize` | Minimize | `cmd+m` |
| `window.zoom` | Zoom | |
| `tab.next` | Show Next Tab: the next document open in the window, in the pane with the keyboard | `cmd+shift+]` |
| `tab.previous` | Show Previous Tab | `cmd+shift+[` |
| `tab.to_new_window` | Move Tab to New Window: the tab that is showing becomes a window of its own, on the same folder, with what was typed in it, its undo, and a task still running in it. Off while the window has one tab. Dragging a tab off the bar and letting go anywhere but on a tab bar does the same, where it was let go | |

A right click on a tab offers Add to Split Screen: the tab, with what
it shows (its caret, its scroll), moves out of the window's first pane
into the split screen on its right, made for it if there is none.
While the window is split, each pane has a tab bar of its own over it,
with the tabs it holds, and the window's bar goes. A tab in the split
screen offers Exit Split Screen instead, which moves it back into the
first pane; a pane left with no tab closes, and with one pane the
window's bar is back. A tab dragged from one pane's bar onto another
pane moves there. Below them are Move Tab to New Window and Close Tab,
for the tab clicked.

A right click in the text puts the caret where was clicked (unless it
is in what is selected, which stays) and offers the commands above that
act there, each on its key, in groups: Go to Definition, Peek
Definition, Find References, Go to Implementation, Show Callers;
Rename Symbol..., Quick Fix..., Format Document; Cut, Copy, Paste;
Where Does This Go, What Reaches Here, When Did This Path Come In?,
Mark as a Source, Mark as a Sink, Mark as a Check...; Blame Line, Show
Function History, Stage Change, Discard Change...; and Add to Split
Screen or Exit Split Screen. Only what applies is there: what needs a
name only on one, Cut and Copy only with something selected, a
change's commands only on its lines, and what a language server does
only while one that can do it is running (`EditorMenu`).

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

## Features' commands

A command a feature adds ([extending.md](extending.md)) is given a key
the same way, by its id:

```toml
todo.add = "cmd+ctrl+t"

[notes]
new = "ctrl+opt+n"
```

drift cannot know a feature's commands until the feature has said
them, so a line it does not know is kept for a feature if it is a
feature's command's shape (two names of small letters, digits, `-`
and `_`, joined by a dot) and does not start with one of drift's own
names (`file`, `edit`, `pane`, and the rest above). The key is on the
command in the Features menu while its feature is there, and taken
from a command of drift's that had it, as any key is. A feature's
command has no key unless the file gives it one.

Keys that are not menu commands (the arrows, Return, Delete, and the
rest of what a Mac text field does) follow the system's key bindings,
including your own `~/Library/KeyBindings/DefaultKeyBinding.dict`.

In the tab of a task that is running, what you type goes to the task,
a line at a time, as in a terminal: the line shows at the end of the
tab, Return sends it, and Delete takes back what you typed. These are
not commands and cannot be changed:

- `return` sends the line typed to the task.
- `ctrl+c` interrupts the task (SIGINT), as in a terminal.
- `ctrl+d` ends the task's input; on a line with something typed, it
  sends that as it is.

The arrows, and keys with `cmd`, do what they do anywhere. Once the
task has ended, what you type edits the tab's text.
