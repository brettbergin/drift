import AppKit
import DriftCore

// Path archaeology: how a function came to be as it is, a version at a
// time along a slider, followed through its file's new names and its
// moves from one file to another; and the commit that brought a flow's
// path into the folder. Blame says who last changed a line. These say
// what a function was before, and when a way from a source to a sink
// first was there.
//
// Where a path came in is found by calls, as the paths are: the commit
// is the one at which calls first led from that source to that sink by
// those functions, not one at which data is known to have arrived.

extension EditorWindowController {
    /// Whether a command of these is on. Nil for any other command.
    func validateArchaeology(_ item: NSMenuItem) -> Bool? {
        switch item.action {
        case #selector(showFunctionHistory(_:)):
            return gitStatus != nil
        case #selector(showFlowOrigin(_:)):
            // A path the list is on, in a folder git knows.
            return usesGit && flowShown && currentFlowPath?.fingerprint != nil
        default:
            return nil
        }
    }

    // MARK: A function's history

    /// Shows the history of the function the caret is in, of the text
    /// as it is in the window, saved or not: each version of it in a
    /// window beside this one, the newest first shown.
    @objc public func showFunctionHistory(_: Any?) {
        guard let workspace, let path = pathInRepository(), let info = try? editorDocument.info() else {
            say("There is no file here to show a function's history in")
            return
        }
        guard let outline = try? editorDocument.outline(),
              let symbol = FunctionHistory.function(around: info.caret, in: outline)
        else {
            say("The caret is in no function to show the history of")
            return
        }
        let document = editorDocument
        let lines = FunctionHistory.lines(of: symbol)
        let file = info.path
        askGit({ git, done in
            try git.history(of: path, lines: lines, named: symbol.name, as: document, in: workspace, then: done)
        }) { [weak self] answer in
            switch answer {
            case let .failure(why): self?.say(why.said)
            case let .success(versions):
                guard let self else { return }
                showHistory(colored(FunctionHistory(name: symbol.name, newestFirst: versions)), file: file, at: symbol.position)
            }
        }
    }

    /// `history` with each version colored as the language of the file
    /// it was in then, the way the editor colors it.
    private func colored(_ history: FunctionHistory) -> FunctionHistory {
        // Past this much text the colors are not worth the wait.
        let most = 400_000
        guard !theme.syntax.isEmpty else { return history }
        let session = editorDocument.session
        var history = history
        history.color { text, path in
            text.utf16.count > most ? [] : ((try? session.syntaxRoles(of: text, like: (path as NSString).lastPathComponent)) ?? [])
        }
        return history
    }

    /// Puts `history` up in its window, in place of whatever history
    /// was up. `file` and `position` are where the function is now.
    private func showHistory(_ history: FunctionHistory, file: String?, at position: TextPosition) {
        let views = gitViews
        let pane = views.historyPane ?? FunctionHistoryPane(theme: theme)
        pane.theme = theme
        pane.history = history
        pane.rows.onShowCommit = { [weak self] commit in self?.showCommit(commit) }
        pane.rows.onLeave = { [weak self] in
            self?.window?.makeKeyAndOrderFront(nil)
            self?.window?.makeFirstResponder(self?.editor)
        }
        pane.rows.onGo = { [weak self] in
            // The file's tab, if it is still open.
            guard let self, let file, let tab = tabs.first(where: { (try? $0.document.info())?.path == file }) else { return }
            select(tab)
            goTo(position)
            window?.makeKeyAndOrderFront(nil)
            window?.makeFirstResponder(editor)
        }
        let title = "History: \(history.name)"
        if let panel = views.historyPanel {
            panel.title = title
            panel.makeKeyAndOrderFront(nil)
            panel.makeFirstResponder(pane.rows)
        } else {
            let panel = panel(title, size: NSSize(width: 760, height: 520), holding: pane)
            views.historyPanel = panel
            views.historyPane = pane
            panel.makeKeyAndOrderFront(nil)
            panel.makeFirstResponder(pane.rows)
        }
        let count = history.versions.count
        say(count == 1 ? "\(history.name) has one version" : "\(history.name) has \(count) versions")
    }

    // MARK: Where a path came in

    /// Looks back through the commits for the one that brought the path
    /// the flow list is on into the folder, says how the look is
    /// getting on, and says and shows the commit once it is found.
    @objc public func showFlowOrigin(_: Any?) {
        guard let flowLook, flowShown, let path = currentFlowPath else {
            say("No path is chosen in the flow list")
            return
        }
        stopFlowOrigin()
        do {
            gitViews.originLook = try flowLook.findOrigin(of: path)
        } catch {
            say("Where the path came in could not be looked for: \(error)")
            return
        }
        pollFlowOrigin()
    }

    /// Calls off whatever look for where a path came in is under way.
    func stopFlowOrigin() {
        let views = gitViews
        views.originTimer?.invalidate()
        views.originTimer = nil
        try? views.originLook?.cancel()
        views.originLook = nil
    }

    /// Asks how the look is getting on and says it; and, once it is
    /// done, says what it found and shows the commit. Asks again in a
    /// moment if it is not done.
    func pollFlowOrigin() {
        let views = gitViews
        guard let look = views.originLook, let origin = try? look.poll() else {
            stopFlowOrigin()
            return
        }
        say(origin.said())
        guard origin.done else {
            if views.originTimer == nil {
                views.originTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                    MainActor.assumeIsolated { self?.pollFlowOrigin() }
                }
            }
            return
        }
        stopFlowOrigin()
        views.origin = origin
        if let commit = origin.commit, !origin.cancelled { showCommit(commit.id) }
    }

    /// Does not return until the look for where a path came in is over
    /// and has been said. For tests.
    func finishFindingFlowOrigin() throws {
        guard let look = gitViews.originLook else { return }
        try look.wait()
        pollFlowOrigin()
    }
}
