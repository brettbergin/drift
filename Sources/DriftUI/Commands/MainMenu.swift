import AppKit
import DriftCore

/// One thing drift does from a menu, the palette, or a key.
///
/// The id is what the keys file names (`pane.split_right`). The action
/// carries no target: it goes to whoever in the responder chain answers
/// it, which is the editor for editing, its window controller for saving
/// and for panes, and the app delegate for new and open.
@MainActor
public struct ShellCommand {
    public let id: String
    public let title: String
    public let action: Selector
    /// The key it has unless the keys file says otherwise, as `KeyChord`
    /// reads one. Nil for a command with no key of its own.
    public let key: String?

    init(_ id: String, _ title: String, _ action: Selector, _ key: String? = nil) {
        self.id = id
        self.title = title
        self.action = action
        self.key = key
    }
}

/// What the menus ask of the app delegate, which this module cannot
/// see: only the names matter here.
@MainActor @objc public protocol AppActions {
    func checkForUpdates(_ sender: Any?)
    /// The Settings window.
    func showSettings(_ sender: Any?)
    /// The licenses of what drift is built from.
    func showNotices(_ sender: Any?)
    /// The size of the editor's text, in every window.
    func increaseFontSize(_ sender: Any?)
    func decreaseFontSize(_ sender: Any?)
    func resetFontSize(_ sender: Any?)
}

/// The menu bar, built in code (there is no nib), and the commands in it.
///
/// Panes have the keys Ghostty uses for splits (Cmd+D, Cmd+Shift+D,
/// Cmd+Option+arrows, Cmd+Control+arrows, Cmd+Control+=,
/// Cmd+Shift+Return), so the hands that split a terminal split an
/// editor. That takes Cmd+D and Cmd+Option+Up/Down from the cursor
/// commands, which have Xcode's keys instead. All of it is only the
/// default: `~/.config/drift/keys.toml` gives any command any key.
@MainActor
public enum MainMenu {
    /// A menu's title and its commands; nil is a separator.
    private static let menus: [(title: String, items: [ShellCommand?])] = [
        ("drift", [
            ShellCommand("app.about", "About drift", #selector(NSApplication.orderFrontStandardAboutPanel(_:))),
            // The app delegate's.
            ShellCommand("app.notices", "Third-Party Notices", #selector(AppActions.showNotices(_:))),
            // The app delegate's.
            ShellCommand("app.check_for_updates", "Check for Updates...", #selector(AppActions.checkForUpdates(_:))),
            nil,
            // Where a Mac app keeps it, on the key a Mac app has for it.
            ShellCommand("app.settings", "Settings...", #selector(AppActions.showSettings(_:)), "cmd+,"),
            nil,
            ShellCommand("app.hide", "Hide drift", #selector(NSApplication.hide(_:)), "cmd+h"),
            ShellCommand("app.hide_others", "Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "cmd+opt+h"),
            nil,
            ShellCommand("app.quit", "Quit drift", #selector(NSApplication.terminate(_:)), "cmd+q"),
        ]),
        ("File", [
            // The app delegate's; these are AppKit's own names for them.
            ShellCommand("file.new", "New", #selector(NSDocumentController.newDocument(_:)), "cmd+n"),
            ShellCommand("file.new_tab", "New Tab", #selector(EditorWindowController.newTab(_:)), "cmd+t"),
            ShellCommand("file.open", "Open...", #selector(NSDocumentController.openDocument(_:)), "cmd+o"),
            ShellCommand("file.open_recent", "Open Recent...", #selector(EditorWindowController.showOpenRecent(_:)), "ctrl+r"),
            ShellCommand("file.open_folder", "Open Folder...", #selector(EditorWindowController.openFolderInWindow(_:))),
            ShellCommand("file.add_folder", "Add Folder to Window...", #selector(EditorWindowController.addFolderToWindow(_:))),
            ShellCommand("file.open_in_full_window", "Open in Full Window", #selector(EditorWindowController.openInFullWindow(_:)), "cmd+return"),
            nil,
            // The tree's: what is selected there, which is the file
            // being looked at. No keys, since in the tree F2 and
            // Cmd+Delete are its own (FileTreeView).
            ShellCommand("tree.new_file", "New File in Folder", #selector(EditorWindowController.newFileInTree(_:))),
            ShellCommand("tree.new_folder", "New Folder", #selector(EditorWindowController.newFolderInTree(_:))),
            ShellCommand("tree.rename", "Rename File...", #selector(EditorWindowController.renameInTree(_:))),
            ShellCommand("tree.duplicate", "Duplicate", #selector(EditorWindowController.duplicateInTree(_:))),
            ShellCommand("tree.trash", "Move to Trash", #selector(EditorWindowController.moveToTrashInTree(_:))),
            ShellCommand("tree.reveal", "Reveal in Finder", #selector(EditorWindowController.revealInFinderFromTree(_:))),
            ShellCommand("tree.copy_path", "Copy Selected Paths", #selector(EditorWindowController.copyTreePaths(_:))),
            ShellCommand("tree.copy_relative", "Copy Relative Paths", #selector(EditorWindowController.copyTreeRelative(_:))),
            ShellCommand("tree.open_side", "Open to Side", #selector(EditorWindowController.treeSide(_:))),
            nil,
            ShellCommand("file.save", "Save", #selector(EditorWindowController.saveDocument(_:)), "cmd+s"),
            ShellCommand("file.save_as", "Save As...", #selector(EditorWindowController.saveDocumentAs(_:)), "cmd+shift+s"),
            ShellCommand("file.revert", "Revert to Saved", #selector(EditorWindowController.revertDocumentToSaved(_:))),
            nil,
            // The same window as drift > Settings, where it is also
            // looked for.
            ShellCommand("file.settings", "Settings...", #selector(AppActions.showSettings(_:))),
            nil,
            // The pane with the keyboard, or the window when it is the last.
            ShellCommand("file.close", "Close", #selector(EditorWindowController.closePane(_:)), "cmd+w"),
            ShellCommand("file.close_tab", "Close Tab", #selector(EditorWindowController.closeTab(_:))),
            ShellCommand("file.remove_folder", "Remove Folder from Window", #selector(EditorWindowController.removeFolderFromWindow(_:))),
            ShellCommand("file.close_folder", "Close Folder", #selector(EditorWindowController.closeFolder(_:))),
            ShellCommand("file.close_window", "Close Window", #selector(NSWindow.performClose(_:)), "cmd+shift+w"),
        ]),
        ("Edit", [
            ShellCommand("edit.undo", "Undo", #selector(EditorView.undo(_:)), "cmd+z"),
            ShellCommand("edit.redo", "Redo", #selector(EditorView.redo(_:)), "cmd+shift+z"),
            nil,
            ShellCommand("edit.cut", "Cut", #selector(EditorView.cut(_:)), "cmd+x"),
            ShellCommand("edit.copy", "Copy", #selector(EditorView.copy(_:)), "cmd+c"),
            ShellCommand("edit.paste", "Paste", #selector(EditorView.paste(_:)), "cmd+v"),
            ShellCommand("edit.select_all", "Select All", #selector(NSResponder.selectAll(_:)), "cmd+a"),
            nil,
            ShellCommand("edit.toggle_comment", "Toggle Comment", #selector(EditorView.toggleComment(_:)), "cmd+/"),
            nil,
            ShellCommand("find.show", "Find...", #selector(EditorWindowController.showFind(_:)), "cmd+f"),
            ShellCommand("find.replace", "Find and Replace...", #selector(EditorWindowController.showReplace(_:)), "cmd+opt+f"),
            ShellCommand("find.next", "Find Next", #selector(EditorWindowController.findNext(_:)), "cmd+g"),
            ShellCommand("find.previous", "Find Previous", #selector(EditorWindowController.findPrevious(_:)), "cmd+shift+g"),
            ShellCommand("find.use_selection", "Use Selection for Find", #selector(EditorWindowController.useSelectionForFind(_:)), "cmd+e"),
            ShellCommand("find.in_selection", "Find in Selection", #selector(EditorWindowController.findInSelection(_:)), "cmd+opt+l"),
            ShellCommand("find.in_files", "Find in Files...", #selector(EditorWindowController.showFindInFiles(_:)), "cmd+shift+f"),
            ShellCommand("find.undo_replace_in_files", "Undo Replace in Files", #selector(EditorWindowController.undoReplaceInFiles(_:))),
            nil,
            ShellCommand("pin.add", "Pin Selection", #selector(EditorWindowController.pinSelection(_:)), "cmd+shift+h"),
            ShellCommand("pin.clear", "Clear Pins", #selector(EditorWindowController.clearPins(_:))),
        ]),
        ("Selection", [
            ShellCommand("selection.select_next_occurrence", "Select Next Occurrence", #selector(EditorView.selectNextOccurrence(_:)), "cmd+opt+e"),
            ShellCommand("selection.add_cursor_above", "Add Cursor Above", #selector(EditorView.addCursorAbove(_:)), "ctrl+shift+up"),
            ShellCommand("selection.add_cursor_below", "Add Cursor Below", #selector(EditorView.addCursorBelow(_:)), "ctrl+shift+down"),
            nil,
            ShellCommand("selection.expand", "Expand Selection", #selector(EditorView.expandSelection(_:)), "ctrl+shift+cmd+right"),
            ShellCommand("selection.shrink", "Shrink Selection", #selector(EditorView.shrinkSelection(_:)), "ctrl+shift+cmd+left"),
        ]),
        ("View", [
            ShellCommand("pane.split_right", "Split Right", #selector(EditorWindowController.splitRight(_:)), "cmd+d"),
            ShellCommand("pane.split_down", "Split Down", #selector(EditorWindowController.splitDown(_:)), "cmd+shift+d"),
            nil,
            ShellCommand("pane.focus_left", "Focus Pane Left", #selector(EditorWindowController.focusPaneLeft(_:)), "cmd+opt+left"),
            ShellCommand("pane.focus_right", "Focus Pane Right", #selector(EditorWindowController.focusPaneRight(_:)), "cmd+opt+right"),
            ShellCommand("pane.focus_up", "Focus Pane Above", #selector(EditorWindowController.focusPaneUp(_:)), "cmd+opt+up"),
            ShellCommand("pane.focus_down", "Focus Pane Below", #selector(EditorWindowController.focusPaneDown(_:)), "cmd+opt+down"),
            nil,
            ShellCommand("pane.divider_left", "Move Divider Left", #selector(EditorWindowController.resizePaneLeft(_:)), "cmd+ctrl+left"),
            ShellCommand("pane.divider_right", "Move Divider Right", #selector(EditorWindowController.resizePaneRight(_:)), "cmd+ctrl+right"),
            ShellCommand("pane.divider_up", "Move Divider Up", #selector(EditorWindowController.resizePaneUp(_:)), "cmd+ctrl+up"),
            ShellCommand("pane.divider_down", "Move Divider Down", #selector(EditorWindowController.resizePaneDown(_:)), "cmd+ctrl+down"),
            ShellCommand("pane.equalize", "Equalize Panes", #selector(EditorWindowController.equalizePanes(_:)), "cmd+ctrl+="),
            ShellCommand("pane.zoom", "Zoom Pane", #selector(EditorWindowController.zoomPane(_:)), "cmd+shift+return"),
            nil,
            // Xcode's key for Wrap Lines.
            ShellCommand("view.soft_wrap", "Soft Wrap", #selector(EditorWindowController.toggleSoftWrap(_:)), "ctrl+shift+cmd+l"),
            ShellCommand("view.language", "Set Language...", #selector(EditorWindowController.showSetLanguage(_:))),
            // VS Code's key for a Markdown preview.
            ShellCommand("view.markdown_preview", "Toggle Markdown Preview", #selector(EditorWindowController.toggleMarkdownPreview(_:)), "cmd+shift+v"),
            nil,
            // Ghostty's keys and names. The app delegate's: the size is
            // every window's.
            ShellCommand("view.increase_font_size", "Increase Font Size", #selector(AppActions.increaseFontSize(_:)), "cmd+="),
            ShellCommand("view.decrease_font_size", "Decrease Font Size", #selector(AppActions.decreaseFontSize(_:)), "cmd+-"),
            ShellCommand("view.reset_font_size", "Reset Font Size", #selector(AppActions.resetFontSize(_:)), "cmd+0"),
            nil,
            // Xcode's keys for folding are Cmd+Option+Left and Right,
            // which here move between panes.
            ShellCommand("view.fold", "Fold", #selector(EditorView.fold(_:)), "cmd+opt+["),
            ShellCommand("view.unfold", "Unfold", #selector(EditorView.unfold(_:)), "cmd+opt+]"),
            ShellCommand("view.fold_all", "Fold All", #selector(EditorView.foldAll(_:))),
            ShellCommand("view.unfold_all", "Unfold All", #selector(EditorView.unfoldAll(_:))),
            nil,
            ShellCommand("view.sidebar", "Sidebar", #selector(EditorWindowController.toggleSidebar(_:)), "cmd+b"),
            ShellCommand("view.files", "Show Files", #selector(EditorWindowController.showFiles(_:)), "cmd+shift+e"),
        ]),
        ("Go", [
            ShellCommand("go.command_palette", "Command Palette...", #selector(EditorWindowController.showCommandPalette(_:)), "cmd+shift+p"),
            ShellCommand("go.file", "Go to File...", #selector(EditorWindowController.showGoToFile(_:)), "cmd+p"),
            ShellCommand("go.activity", "Show Activity", #selector(EditorWindowController.showWork(_:))),
            ShellCommand("go.context_menu", "Show Context Menu", #selector(EditorWindowController.showContextMenu(_:)), "shift+f10"),
            ShellCommand("go.line", "Go to Line...", #selector(EditorWindowController.showGoToLine(_:)), "ctrl+g"),
            ShellCommand("go.symbol", "Go to Symbol...", #selector(EditorWindowController.showGoToSymbol(_:)), "cmd+shift+o"),
            ShellCommand("go.matching_bracket", "Go to Matching Bracket", #selector(EditorView.goToMatchingBracket(_:)), "cmd+shift+\\"),
            ShellCommand("go.definition", "Go to Definition", #selector(EditorWindowController.goToDefinition(_:)), "f12"),
            ShellCommand("go.peek_definition", "Peek Definition", #selector(EditorWindowController.peekDefinition(_:))),
            ShellCommand("go.references", "Find References", #selector(EditorWindowController.findReferences(_:)), "shift+f12"),
            ShellCommand("go.implementation", "Go to Implementation", #selector(EditorWindowController.goToImplementation(_:)), "cmd+f12"),
            ShellCommand("go.type_definition", "Go to Type Definition", #selector(EditorWindowController.goToTypeDefinition(_:))),
            ShellCommand("go.callers", "Show Callers", #selector(EditorWindowController.showCallers(_:)), "ctrl+shift+h"),
            ShellCommand("go.callees", "Show Callees", #selector(EditorWindowController.showCallees(_:))),
            ShellCommand("go.symbol_in_folder", "Go to Symbol in Folder...", #selector(EditorWindowController.showGoToSymbolInFolder(_:)), "cmd+opt+o"),
            ShellCommand("go.back", "Back", #selector(EditorWindowController.goBack(_:)), "ctrl+-"),
            ShellCommand("go.forward", "Forward", #selector(EditorWindowController.goForward(_:)), "ctrl+shift+-"),
            ShellCommand("code.hover", "Show Hover", #selector(EditorWindowController.showHover(_:)), "cmd+shift+i"),
            ShellCommand("code.complete", "Complete", #selector(EditorWindowController.askForCompletions(_:)), "ctrl+space"),
            ShellCommand("code.rename", "Rename Symbol...", #selector(EditorWindowController.renameSymbol(_:)), "f2"),
            ShellCommand("code.quick_fix", "Quick Fix...", #selector(EditorWindowController.quickFix(_:)), "cmd+."),
            ShellCommand("code.format", "Format Document", #selector(EditorWindowController.formatDocument(_:)), "ctrl+shift+f"),
            ShellCommand("code.restart_servers", "Restart Language Servers", #selector(EditorWindowController.restartLanguageServers(_:))),
            ShellCommand("problem.next", "Next Problem", #selector(EditorWindowController.goToNextProblem(_:)), "f8"),
            ShellCommand("problem.previous", "Previous Problem", #selector(EditorWindowController.goToPreviousProblem(_:)), "shift+f8"),
            ShellCommand("problem.list", "Show Problems...", #selector(EditorWindowController.showProblems(_:)), "cmd+shift+m"),
        ]),
        ("Project", [
            ShellCommand("task.run", "Run Task...", #selector(EditorWindowController.showRunTask(_:)), "cmd+shift+b"),
            ShellCommand("task.stop", "Stop Task", #selector(EditorWindowController.stopTask(_:))),
            nil,
            ShellCommand("project.servers", "Show Language Servers...", #selector(EditorWindowController.showLanguageServers(_:))),
        ]),
        ("Git", [
            // VS Code's key for its source control view.
            ShellCommand("git.changes", "Show Changes", #selector(EditorWindowController.showChanges(_:)), "ctrl+shift+g"),
            nil,
            ShellCommand("git.stage", "Stage", #selector(EditorWindowController.stageSelection(_:))),
            ShellCommand("git.unstage", "Unstage", #selector(EditorWindowController.unstageSelection(_:))),
            ShellCommand("git.stage_all", "Stage All", #selector(EditorWindowController.stageAll(_:))),
            ShellCommand("git.unstage_all", "Unstage All", #selector(EditorWindowController.unstageAll(_:))),
            ShellCommand("git.discard", "Discard Changes...", #selector(EditorWindowController.discardSelection(_:))),
            nil,
            ShellCommand("git.next_change", "Next Change", #selector(EditorWindowController.goToNextChange(_:)), "f7"),
            ShellCommand("git.previous_change", "Previous Change", #selector(EditorWindowController.goToPreviousChange(_:)), "shift+f7"),
            ShellCommand("git.stage_change", "Stage Change", #selector(EditorWindowController.stageChange(_:))),
            ShellCommand("git.discard_change", "Discard Change...", #selector(EditorWindowController.discardChange(_:))),
            ShellCommand("git.file_changes", "Show File Changes", #selector(EditorWindowController.showFileChanges(_:))),
            nil,
            ShellCommand("git.commit", "Commit", #selector(EditorWindowController.commitChanges(_:))),
            ShellCommand("git.amend", "Amend Last Commit", #selector(EditorWindowController.amendCommit(_:))),
            nil,
            ShellCommand("git.switch_branch", "Switch Branch...", #selector(EditorWindowController.switchBranch(_:))),
            ShellCommand("git.new_branch", "New Branch...", #selector(EditorWindowController.newBranch(_:))),
            ShellCommand("git.rename_branch", "Rename Branch...", #selector(EditorWindowController.renameBranch(_:))),
            ShellCommand("git.delete_branch", "Delete Branch...", #selector(EditorWindowController.deleteBranch(_:))),
            nil,
            ShellCommand("git.stash", "Stash Changes...", #selector(EditorWindowController.stashChanges(_:))),
            ShellCommand("git.stash_all", "Stash Changes and New Files...", #selector(EditorWindowController.stashEverything(_:))),
            ShellCommand("git.stash_files", "Stash Selected Files...", #selector(EditorWindowController.stashSelectedFiles(_:))),
            ShellCommand("git.stash_pop", "Pop Stash...", #selector(EditorWindowController.popStash(_:))),
            ShellCommand("git.stash_apply", "Apply Stash...", #selector(EditorWindowController.applyStash(_:))),
            ShellCommand("git.stash_drop", "Drop Stash...", #selector(EditorWindowController.dropStash(_:))),
            nil,
            ShellCommand("git.fetch", "Fetch", #selector(EditorWindowController.fetch(_:))),
            ShellCommand("git.pull", "Pull", #selector(EditorWindowController.pull(_:))),
            ShellCommand("git.push", "Push", #selector(EditorWindowController.push(_:))),
            ShellCommand("git.push_force", "Push, Overwriting...", #selector(EditorWindowController.pushOverwriting(_:))),
            ShellCommand("git.stop", "Stop Fetch, Pull, or Push", #selector(EditorWindowController.stopRemote(_:))),
            nil,
            ShellCommand("git.log", "Show Log", #selector(EditorWindowController.showLog(_:))),
            ShellCommand("git.history", "Show History", #selector(EditorWindowController.showHistory(_:))),
            ShellCommand("git.file_history", "Show File History", #selector(EditorWindowController.showFileHistory(_:))),
            ShellCommand("git.function_history", "Show Function History", #selector(EditorWindowController.showFunctionHistory(_:))),
            ShellCommand("git.blame_line", "Blame Line", #selector(EditorWindowController.blameLine(_:))),
            ShellCommand("git.blame", "Blame File", #selector(EditorWindowController.toggleBlame(_:))),
            ShellCommand("git.reflog", "Show Reflog", #selector(EditorWindowController.showReflog(_:))),
            nil,
            ShellCommand("git.take_ours", "Take Our Side...", #selector(EditorWindowController.takeOurSide(_:))),
            ShellCommand("git.take_theirs", "Take Their Side...", #selector(EditorWindowController.takeTheirSide(_:))),
            nil,
            ShellCommand("git.worktrees", "Show Worktrees", #selector(EditorWindowController.showWorktrees(_:))),
            ShellCommand("git.worktree_new", "New Worktree...", #selector(EditorWindowController.newWorktree(_:))),
            ShellCommand("git.worktree_remove", "Remove Worktree...", #selector(EditorWindowController.removeWorktree(_:))),
            ShellCommand("git.worktree_lock", "Lock Worktree...", #selector(EditorWindowController.lockWorktree(_:))),
            ShellCommand("git.worktree_unlock", "Unlock Worktree...", #selector(EditorWindowController.unlockWorktree(_:))),
            ShellCommand("git.worktree_prune", "Prune Worktrees", #selector(EditorWindowController.pruneWorktrees(_:))),
            nil,
            ShellCommand("git.tags", "Show Tags", #selector(EditorWindowController.showTags(_:))),
            ShellCommand("git.tag_new", "New Tag...", #selector(EditorWindowController.newTag(_:))),
            ShellCommand("git.tag_delete", "Delete Tag...", #selector(EditorWindowController.deleteTag(_:))),
            ShellCommand("git.tag_checkout", "Check Out Tag...", #selector(EditorWindowController.checkOutTag(_:))),
            ShellCommand("git.tag_push", "Push Tag...", #selector(EditorWindowController.pushTag(_:))),
            nil,
            ShellCommand("git.submodules", "Show Submodules", #selector(EditorWindowController.showSubmodules(_:))),
            ShellCommand("git.submodule_update", "Update Submodules", #selector(EditorWindowController.updateSubmodules(_:))),
        ]),
        ("Flow", [
            ShellCommand("flow.find", "Find Flows", #selector(EditorWindowController.findFlows(_:))),
            ShellCommand("flow.show", "Show Flows", #selector(EditorWindowController.showFlows(_:))),
            ShellCommand("flow.stop", "Stop Looking", #selector(EditorWindowController.stopLookingForFlows(_:))),
            nil,
            ShellCommand("flow.changed", "Flows Touched by My Change", #selector(EditorWindowController.showFlowsTouchedByChange(_:))),
            ShellCommand("flow.changed_since", "Flows Changed Since a Branch...", #selector(EditorWindowController.showFlowsChangedSinceBranch(_:))),
            ShellCommand("flow.reaches_here", "What Reaches Here", #selector(EditorWindowController.showWhatReachesHere(_:))),
            ShellCommand("flow.goes_from_here", "Where Does This Go", #selector(EditorWindowController.showWhereThisGoes(_:))),
            ShellCommand("flow.all", "Show All Flows", #selector(EditorWindowController.showAllFlows(_:))),
            nil,
            // Beside F7 and F8, which go through changes and problems.
            ShellCommand("flow.next_step", "Next Step", #selector(EditorWindowController.nextFlowStep(_:)), "f9"),
            ShellCommand("flow.previous_step", "Previous Step", #selector(EditorWindowController.previousFlowStep(_:)), "shift+f9"),
            ShellCommand("flow.graph", "Show Flow Graph", #selector(EditorWindowController.showFlowGraph(_:))),
            ShellCommand("flow.origin", "When Did This Path Come In?", #selector(EditorWindowController.showFlowOrigin(_:))),
            nil,
            ShellCommand("flow.review_fine", "Mark Path Reviewed, Fine...", #selector(EditorWindowController.reviewFlowAsFine(_:))),
            ShellCommand("flow.review_fix", "Mark Path Needs Fixing...", #selector(EditorWindowController.reviewFlowAsNeedingFix(_:))),
            ShellCommand("flow.review_clear", "Clear Path Review", #selector(EditorWindowController.clearFlowReview(_:))),
            nil,
            ShellCommand("flow.mark_source", "Mark as a Source", #selector(EditorWindowController.markAsFlowSource(_:))),
            ShellCommand("flow.mark_sink", "Mark as a Sink", #selector(EditorWindowController.markAsFlowSink(_:))),
            ShellCommand("flow.mark_definition_source", "Mark This Definition as a Source", #selector(EditorWindowController.markDefinitionAsFlowSource(_:))),
            ShellCommand("flow.mark_definition_sink", "Mark This Definition as a Sink", #selector(EditorWindowController.markDefinitionAsFlowSink(_:))),
            ShellCommand("flow.remove_mark", "Remove a Mark...", #selector(EditorWindowController.removeFlowMark(_:))),
            ShellCommand("flow.catalog", "What Flow Looks For...", #selector(EditorWindowController.showFlowCatalog(_:))),
            ShellCommand("flow.rules", "Project Rules...", #selector(EditorWindowController.showProjectRules(_:)), "cmd+opt+shift+r"),
            ShellCommand("flow.chat", "Ask Drift...", #selector(EditorWindowController.showChat(_:)), "cmd+opt+shift+a"),
            ShellCommand("flow.ask_selection", "Ask About Selection...", #selector(EditorWindowController.askAboutSelection(_:))),
            ShellCommand("flow.edit_file", "Edit File with Drift...", #selector(EditorWindowController.editCurrentFile(_:))),
            ShellCommand("flow.console", "Flow Console", #selector(EditorWindowController.showFlowConsole(_:)), "cmd+opt+shift+f"),
            nil,
            ShellCommand("flow.check_rules", "Check Rules", #selector(EditorWindowController.checkArchitectureRules(_:))),
            ShellCommand("flow.mark_check", "Mark as a Check...", #selector(EditorWindowController.markAsArchitectureCheck(_:))),
            ShellCommand("flow.sanction", "Make This the Standard Way of a Family...", #selector(EditorWindowController.makeSanctionedWay(_:))),
            ShellCommand("flow.gate_status", "Commit Check Status", #selector(EditorWindowController.showGateStatus(_:))),
            ShellCommand("flow.capabilities", "Capabilities", #selector(EditorWindowController.showCapabilities(_:))),
            ShellCommand("flow.point_capability", "Make This the Standard Way...", #selector(EditorWindowController.pointCapability(_:))),
            ShellCommand("flow.why_capability", "Why Is This a Capability?", #selector(EditorWindowController.whyIsThisCapability(_:))),
            nil,
            ShellCommand("flow.export_report", "Write Out as a Report", #selector(EditorWindowController.exportFlowsAsReport(_:))),
            ShellCommand("flow.export_sarif", "Write Out as SARIF", #selector(EditorWindowController.exportFlowsAsSARIF(_:))),
        ]),
        ("Window", [
            ShellCommand("window.minimize", "Minimize", #selector(NSWindow.performMiniaturize(_:)), "cmd+m"),
            ShellCommand("window.zoom", "Zoom", #selector(NSWindow.performZoom(_:))),
            nil,
            ShellCommand("tab.next", "Show Next Tab", #selector(EditorWindowController.selectNextTab(_:)), "cmd+shift+]"),
            ShellCommand("tab.previous", "Show Previous Tab", #selector(EditorWindowController.selectPreviousTab(_:)), "cmd+shift+["),
            ShellCommand("tab.to_new_window", "Move Tab to New Window", #selector(EditorWindowController.moveTabToNewWindow(_:))),
            ShellCommand("tab.pin", "Pin Tab", #selector(EditorWindowController.pinTab(_:))),
            ShellCommand("tab.list", "Show Open Tabs...", #selector(EditorWindowController.showOpenTabs(_:))),
            ShellCommand("tab.copy_path", "Copy File Path", #selector(EditorWindowController.copyFilePath(_:))),
            ShellCommand("tab.copy_relative", "Copy Relative Path", #selector(EditorWindowController.copyRelativePath(_:))),
            ShellCommand("tab.reveal", "Reveal File in Finder", #selector(EditorWindowController.revealTab(_:))),
            ShellCommand("tab.close_saved", "Close Saved Tabs", #selector(EditorWindowController.closeSavedTabs(_:))),
            ShellCommand("tab.close_others", "Close Other Saved Tabs", #selector(EditorWindowController.closeOtherSavedTabs(_:))),
        ]),
    ]

    /// Every command, in menu order.
    public static let commands: [ShellCommand] = menus.flatMap { $0.items.compactMap(\.self) }

    /// Every command with its default key: what a `Keymap` starts from.
    public static var keymapDefaults: [Keymap.Default] {
        commands.map { Keymap.Default(command: $0.id, key: $0.key) }
    }

    public static func command(_ id: String) -> ShellCommand? {
        commands.first { $0.id == id }
    }

    /// The commands as a program outside drift is told of them: each
    /// with its id, its title, and the key `keymap` gives it.
    public static func described(keymap: Keymap) -> [ControlShell.Command] {
        commands.map { ControlShell.Command(id: $0.id, title: $0.title, key: keymap.key(for: $0.id)?.description) }
    }

    /// The item for the command `id` in a menu bar that `build` made.
    public static func item(for id: String, in menuBar: NSMenu) -> NSMenuItem? {
        for top in menuBar.items {
            if let found = top.submenu?.items.first(where: { $0.identifier?.rawValue == id }) { return found }
        }
        return nil
    }

    /// Who answers `action`, asked from `start` up: each responder in
    /// turn, a window's delegate after the window, and then the app
    /// and its delegate. It is the path a menu's choice
    /// takes, but from a view that is named: a program outside drift
    /// asks while drift is behind other apps, when no window is the
    /// key one.
    static func answerer(of action: Selector, from start: NSResponder?) -> AnyObject? {
        var responder = start
        while let current = responder {
            if current.responds(to: action) { return current }
            // A window's controller comes after it in the chain; its
            // delegate need not be in the chain at all.
            if let window = current as? NSWindow, let delegate = window.delegate, delegate.responds(to: action) {
                return delegate
            }
            responder = current.nextResponder
        }
        let app = NSApplication.shared
        if app.responds(to: action) { return app }
        if let delegate = app.delegate, delegate.responds(to: action) { return delegate }
        return nil
    }

    /// Runs the command `id` as choosing it from `menuBar` would: it
    /// goes to whoever answers it, asked from `start` up (the view with
    /// the keyboard in the window in front, its window, the app), if
    /// they say it has something to act on now.
    ///
    /// `perform` is handed the doing of it, to do now or a little
    /// later: a command may put up a sheet or end drift, and whoever
    /// asked is better answered first.
    public static func run(
        _ id: String, in menuBar: NSMenu, from start: NSResponder?,
        perform: (@escaping @MainActor () -> Void) -> Void = { $0() }
    ) -> ControlShell.Ran {
        guard let command = command(id) else { return .noSuchCommand }
        let item = item(for: id, in: menuBar) ?? NSMenuItem(title: command.title, action: command.action, keyEquivalent: "")
        guard let target = answerer(of: command.action, from: start) else { return .notNow }
        if let validator = target as? any NSMenuItemValidation, !validator.validateMenuItem(item) { return .notNow }
        perform { NSApplication.shared.sendAction(command.action, to: target, from: item) }
        return .ran
    }

    /// The menu bar, with each command on the key `keymap` gives it.
    public static func build(keymap: Keymap) -> NSMenu {
        let main = NSMenu()
        for (title, items) in menus {
            let menu = NSMenu(title: title)
            for command in items {
                guard let command else {
                    menu.addItem(.separator())
                    continue
                }
                let item = NSMenuItem(title: command.title, action: command.action, keyEquivalent: "")
                item.identifier = NSUserInterfaceItemIdentifier(command.id)
                if let chord = keymap.key(for: command.id) {
                    item.keyEquivalent = chord.menuKeyEquivalent
                    item.keyEquivalentModifierMask = chord.menuModifierMask
                }
                menu.addItem(item)
            }
            let holder = NSMenuItem()
            holder.submenu = menu
            main.addItem(holder)
        }
        return main
    }
}

extension KeyChord {
    /// The key as a menu item's key equivalent.
    public var menuKeyEquivalent: String {
        func special(_ key: Int) -> String {
            String(UnicodeScalar(UInt16(key)).map(Character.init) ?? " ")
        }
        switch key {
        case let .character(character):
            return String(character)
        case let .named(named):
            switch named {
            case .left: return special(NSLeftArrowFunctionKey)
            case .right: return special(NSRightArrowFunctionKey)
            case .up: return special(NSUpArrowFunctionKey)
            case .down: return special(NSDownArrowFunctionKey)
            case .return: return "\r"
            case .tab: return "\t"
            case .space: return " "
            case .escape: return "\u{1B}"
            case .delete: return "\u{8}"
            case .forwardDelete: return special(NSDeleteFunctionKey)
            case .home: return special(NSHomeFunctionKey)
            case .end: return special(NSEndFunctionKey)
            case .pageUp: return special(NSPageUpFunctionKey)
            case .pageDown: return special(NSPageDownFunctionKey)
            case .f1, .f2, .f3, .f4, .f5, .f6, .f7, .f8, .f9, .f10, .f11, .f12:
                let number = Int(named.rawValue.dropFirst()) ?? 1
                return special(NSF1FunctionKey + number - 1)
            }
        }
    }

    /// The modifiers as a menu item's modifier mask.
    public var menuModifierMask: NSEvent.ModifierFlags {
        var mask: NSEvent.ModifierFlags = []
        if modifiers.contains(.control) { mask.insert(.control) }
        if modifiers.contains(.option) { mask.insert(.option) }
        if modifiers.contains(.shift) { mask.insert(.shift) }
        if modifiers.contains(.command) { mask.insert(.command) }
        return mask
    }
}
