import AppKit
import DriftCore

// git in a window: where the checkout is (in the status line), what has
// changed (the changes panel, in the tree's place), and staging,
// discarding, and committing it.
//
// Nothing here waits on git. A window asks, goes on, and is called when
// the answer comes; and it is told when the repository may have
// changed, by whoever changed it through this engine, and asks again
// how things stand. What cannot be undone is asked about first: the
// engine does nothing until it has been told the question was put.

extension EditorWindowController {
    /// The git of this window's engine.
    var git: Git { editorDocument.session.git }

    /// The number of a request, once it has one: what its answer needs
    /// to say which request it was the answer to.
    private final class Asking {
        var request: Git.RequestID?
    }

    /// Asks git something for this window, and has `then` called with
    /// the answer when it comes. Whether it could be asked.
    @discardableResult
    func askGit<T>(
        _ ask: (Git, @escaping (Result<T, Git.Failure>) -> Void) throws -> Git.RequestID,
        then: @escaping (Result<T, Git.Failure>) -> Void
    ) -> Bool {
        let asking = Asking()
        do {
            let request = try ask(git) { [weak self] answer in
                MainActor.assumeIsolated { self?.gitAnswered(asking, answer, then) }
            }
            asking.request = request
            gitAsked.insert(request)
            return true
        } catch {
            say("git could not be asked: \(error)")
            return false
        }
    }

    private func gitAnswered<T>(
        _ asking: Asking, _ answer: Result<T, Git.Failure>, _ then: (Result<T, Git.Failure>) -> Void
    ) {
        if let request = asking.request { gitAsked.remove(request) }
        then(answer)
    }

    /// Does something to the repository that has nothing to say back:
    /// a refusal is said, and the rest follows from being told the
    /// repository changed.
    private func tellGit(_ ask: (Git, @escaping (Result<Void, Git.Failure>) -> Void) throws -> Git.RequestID) {
        askGit(ask) { [weak self] (answer: Result<Void, Git.Failure>) in
            if case let .failure(why) = answer { self?.say(why.said) }
        }
    }

    // MARK: How the repository stands

    /// What the changes panel and its list do when used.
    func wireChanges() {
        let leave: () -> Void = { [weak self] in
            guard let self else { return }
            window?.makeFirstResponder(editor)
        }
        changesPanel.historyButton.target = self
        changesPanel.historyButton.action = #selector(showHistory(_:))
        changesPanel.onCommit = { [weak self] in self?.commitChanges(nil) }
        changesPanel.onLeave = leave
        changesPanel.onReviewCommit = { [weak self] id in self?.showCommit(id) }
        changesPanel.onReload = { [weak self] in self?.refreshGit() }
        changesPanel.onRefresh = { [weak self] in self?.refreshChangePreview() }
        let list = changesPanel.list
        list.onOpen = { [weak self] row in self?.openChange(row) }
        list.onToggle = { [weak self] row in
            guard let self else { return }
            if gitViews.surface?.page == .changes, let current = gitViews.preview, current.row != row {
                previewChange(row)
            }
            toggle([row])
        }
        list.onGroup = { [weak self] rows in self?.toggle(rows) }
        list.onDiscard = { [weak self] row in
            guard let self, let place = gitPlace(of: row) else { return }
            discard(row.path, staged: row.section == .staged, in: place)
        }
        list.onPreview = { [weak self] row in self?.previewChange(row) }
        list.onShowChanges = { [weak self] row in self?.previewChange(row, focus: true) }
        list.onLeave = leave
    }

    /// Asks git how the repository stands, and shows it when it has
    /// said. One asking at a time: wanted again while one is out, it is
    /// asked again when that one comes back.
    public func refreshGit() {
        guard usesGit, let workspace else { return }
        if gitObserver == nil {
            gitObserver = git.observe { [weak self] events in
                MainActor.assumeIsolated { self?.gitSaid(events) }
            }
        }
        guard !isAskingGitStatus else {
            wantsGitStatusAgain = true
            return
        }
        let generation = UUID()
        gitStatusGeneration = generation
        isAskingGitStatus = askGit({ git, done in try git.status(of: workspace, then: done) }) { [weak self, weak workspace] answer in
            guard let self, gitStatusGeneration == generation else { return }
            guard let workspace, self.workspace === workspace else {
                isAskingGitStatus = false
                wantsGitStatusAgain = false
                refreshGit()
                return
            }
            gitStatusAnswered(answer, root: workspace.root)
        }
        if isAskingGitStatus { gitStatusAskings += 1 }
    }

    private func gitStatusAnswered(_ answer: Result<Git.Status, Git.Failure>, root: String) {
        isAskingGitStatus = false
        // Turned off while it was out: what it says is not wanted.
        guard usesGit else { return }
        switch answer {
        case let .success(status):
            let prior = gitStatus
            gitStatus = status.repository ? status : nil
            if let prior, prior.root != gitStatus?.root {
                gitViews.closeAll()
            } else if prior?.head.commit != gitStatus?.head.commit || prior?.head.branch != gitStatus?.head.branch {
                historyHeadChanged()
            }
            watchRepository(status.repository ? status.root : nil)
            worktreeRoot = status.repository && Git.isWorktree(status.root) ? status.root : nil
            if folders.count > 1 {
                frontFolderHeard(status, root: root)
            } else {
                changesPanel.show(status)
                fileTree.marks = marksForTree(gitStatus)
            }
            // The index may have moved: what each open file is
            // compared with is fetched again.
            for tab in tabs { trackForGit(tab.document) }
        case let .failure(why):
            gitStatus = nil
            watchRepository(nil)
            if folders.count > 1 {
                frontFolderHeard(nil, root: root)
            } else {
                changesPanel.show(nil)
                fileTree.marks = TreeMarks()
                changesPanel.summaryLabel.stringValue = why.said
            }
            // That there is no git is worth saying, and not each time
            // the folder is read.
            if why.code != "no_git" || !toldNoGit { say(why.said) }
            toldNoGit = toldNoGit || why.code == "no_git"
        }
        refresh()
        // What a commit would be refused for may have changed with it.
        checkGate()
        if wantsGitStatusAgain {
            wantsGitStatusAgain = false
            refreshGit()
        }
    }

    /// Watches the own files of the repository checked out at `root`
    /// (its `HEAD`, index, and refs) where they are not in the folder,
    /// which is watched already: a window on a folder inside a
    /// repository, or on a worktree, then sees a commit made in a
    /// terminal. Nil watches nothing. What git is asked does not write
    /// there (`GIT_OPTIONAL_LOCKS=0`), so asking does not set it off.
    private func watchRepository(_ root: String?) {
        let folders = root.flatMap { root in workspace.map { Git.repositoryFolders(of: root, outside: $0.root) } } ?? []
        guard folders != repositoryWatched else { return }
        repositoryWatched = folders
        repositoryWatcher?.stop()
        repositoryWatcher = folders.isEmpty ? nil : DirectoryWatcher(
            directories: folders.map { URL(fileURLWithPath: $0) }, latency: 0.5
        ) { [weak self] in
            MainActor.assumeIsolated { self?.refreshGit() }
        }
    }

    /// Something was done to a repository through this engine, or a
    /// document has been compared with the index.
    private func gitSaid(_ events: [Git.Event]) {
        gitHearsProgress(events)
        let mine = Set(tabs.map(\.id))
        if events.contains(where: { if case let .lines(document) = $0 { mine.contains(document) } else { false } }) {
            redrawEditors()
        }
        // Any of the window's folders: in a window of several, each
        // one's repository is shown.
        guard folders.contains(where: { events.contains(.changed(workspace: $0.id)) }) else { return }
        // git may have written files: a discard, a branch switched to.
        reloadFilesChangedOnDisk()
        refreshGit()
        gitViewsHearChange()
    }

    /// Reads again every open file that has changed on disk and has
    /// nothing unsaved in it.
    func reloadFilesChangedOnDisk(only paths: Set<String>? = nil) {
        var reloaded: [DocumentID] = []
        for tab in tabs {
            guard let info = try? tab.document.info(), info.disk == "changed", !info.dirty,
                  paths == nil || info.path.map({ paths?.contains($0) == true }) == true else { continue }
            if (try? tab.document.reload()) != nil { reloaded.append(tab.id) }
        }
        if !reloaded.isEmpty { documentsWereReloaded(reloaded) }
    }

    // MARK: Changed lines

    /// Has the engine keep what the index holds of `document`'s file,
    /// and mark the document's lines with how they stand against it.
    /// Asked again, the engine looks at the index again.
    func trackForGit(_ document: EditorDocument) {
        // A document that is in no file is in no index.
        guard usesGit, gitStatus != nil, let workspace, let info = try? document.info(), info.path != nil else { return }
        gitSeenRevision[document.id] = info.revision
        // A file the index has not is nothing to say anything about.
        askGit({ git, done in try git.track(document, in: workspace, then: done) }) { (_: Result<Bool, Git.Failure>) in }
    }

    /// Tells git that `document`'s text has changed, if it has: there
    /// will be a comparison to hear of.
    func gitNotes(_ document: EditorDocument) {
        guard gitStatus != nil, let revision = (try? document.info())?.revision,
              gitSeenRevision[document.id] != revision
        else { return }
        gitSeenRevision[document.id] = revision
        git.textChanged()
    }

    /// The runs of lines of the document in front that are not as the
    /// index has them.
    var changedRuns: [Git.LineChange] {
        (try? git.lines(of: editorDocument))?.changes ?? []
    }

    /// Whether any line of the document in front is marked.
    var hasChangedLines: Bool { !changedRuns.isEmpty }

    /// Goes to the next run of changed lines after the caret, and
    /// round to the first after the last.
    @objc public func goToNextChange(_: Any?) {
        let runs = changedRuns
        guard let first = runs.first, let caret = try? editorDocument.info().caret else { return }
        goTo(TextPosition(line: (runs.first { $0.line > caret.line } ?? first).line, column: 0))
    }

    /// Goes to the run of changed lines before the caret, and round to
    /// the last before the first.
    @objc public func goToPreviousChange(_: Any?) {
        let runs = changedRuns
        guard let last = runs.last, let caret = try? editorDocument.info().caret else { return }
        goTo(TextPosition(line: (runs.last { $0.line < caret.line } ?? last).line, column: 0))
    }

    /// Finds the change the caret is in, in what git says has changed
    /// in the file on disk, and hands it to `then`. Says why not, if
    /// there is none to `verb`.
    private func withChangeAtCaret(
        to verb: String, then: @escaping (Git.ChangeAt, _ path: String, Workspace, _ line: UInt64, _ review: String?) -> Void
    ) {
        guard let workspace, let status = gitStatus, let info = try? editorDocument.info(), let path = info.path,
              path.hasPrefix(status.root + "/")
        else {
            say("There is no file here to \(verb) a change of")
            return
        }
        let inside = String(path.dropFirst(status.root.count + 1))
        guard savedForGit(inside, to: verb) else { return }
        let line = info.caret.line
        askGit({ git, done in try git.diff(of: inside, staged: false, in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why):
                self?.say(why.said)
            case let .success(diff):
                guard let change = diff.change(at: Int(line)) else {
                    self?.say("There is no change at the caret to \(verb)")
                    return
                }
                then(change, inside, workspace, line, diff.review)
            }
        }
    }

    /// Stages the change the caret is in: the run of new, changed, or
    /// removed lines that is marked there, and no other.
    @objc public func stageChange(_: Any?) {
        withChangeAtCaret(to: "stage") { [weak self] change, path, workspace, line, review in
            self?.askGit({ git, done in
                try git.stageLines(change.lines, ofHunk: change.hunk, of: path, in: workspace, review: review, then: done)
            }) { (answer: Result<Void, Git.Failure>) in
                switch answer {
                case .success: self?.say("Staged the change at line \(line + 1)")
                case let .failure(why): self?.say(why.said)
                }
            }
        }
    }

    /// Throws away the change the caret is in, once that has been
    /// agreed to: its lines go back to what the index has.
    @objc public func discardChange(_: Any?) {
        withChangeAtCaret(to: "discard") { [weak self] change, path, workspace, line, review in
            self?.discard(change, of: path, in: workspace, at: line, review: review, confirmed: false)
        }
    }

    private func discard(_ change: Git.ChangeAt, of path: String, in workspace: Workspace, at line: UInt64, review: String?, confirmed: Bool) {
        askGit({ git, done in
            try git.discardLines(change.lines, ofHunk: change.hunk, of: path, in: workspace, confirmed: confirmed, review: review, then: done)
        }) { [weak self] (answer: Result<Git.Asked, Git.Failure>) in
            guard let self else { return }
            switch answer {
            case let .failure(why):
                say(why.said)
            case .success(.done):
                say("Discarded the change at line \(line + 1)")
            case let .success(.ask(question)):
                if confirmGit(question) { discard(change, of: path, in: workspace, at: line, review: review, confirmed: true) }
            }
        }
    }

    /// git has been turned on or off (`git.enabled`). Off, the window
    /// forgets what it showed of its repository: where the checkout
    /// is, the changes, the marks in the tree and beside the lines, and
    /// git's views. On, it asks again.
    func gitWasTurned() {
        guard !usesGit else {
            toldNoGit = false
            refreshGit()
            return
        }
        forgetGit()
        changesPanel.summaryLabel.stringValue = "git is turned off in the settings"
        refresh()
    }

    /// Stops hearing git and forgets what it said: how the repository
    /// stands, what each file is compared with, and its views. An
    /// answer still on its way is not taken.
    func forgetGit() {
        stopHearingGit()
        for tab in tabs { try? git.untrack(tab.document) }
        gitSeenRevision = [:]
        gitStatus = nil
        gitOfFolders.forget()
        gitStatusGeneration = UUID()
        isAskingGitStatus = false
        wantsGitStatusAgain = false
        changesPanel.show(nil)
        fileTree.marks = TreeMarks()
        redrawEditors()
    }

    func stopHearingGit() {
        if let gitObserver { git.stopObserving(gitObserver) }
        gitObserver = nil
        watchRepository(nil)
        gitViews.closeAll()
    }

    // MARK: The changes panel

    /// Whether the keyboard is somewhere in the changes panel.
    var keyboardIsInChanges: Bool {
        guard let view = window?.firstResponder as? NSView else { return false }
        return view.isDescendant(of: changesPanel) || (gitViews.preview != nil && view === gitViews.changes)
    }

    /// Puts what has changed down the side, in the tree's place, with
    /// the keyboard in its list.
    @objc public func showChanges(_: Any?) {
        guard workspace != nil else { return }
        showSide(.changes)
        window?.makeFirstResponder(changesPanel.list)
    }

    /// Opens the file of a row of the list.
    private func openChange(_ row: ChangesList.Row) {
        guard let status = gitPlace(of: row)?.status else { return }
        let path = status.root + "/" + row.path
        guard FileManager.default.fileExists(atPath: path) else {
            say("\(row.name) is not there to open")
            return
        }
        if folders.count < 2, let workspace, let inside = workspace.relativePath(of: path) {
            openFile(inside)
        } else if let document = try? EditorDocument.open(path: path, in: editorDocument.session) {
            openInPlaceOfBlank(document)
        }
        window?.makeFirstResponder(editor)
    }

    /// The file a git command is about: the one selected in the list
    /// of changes while the keyboard is there, else the one in front.
    /// Its path from the repository's top, and whether it is the staged
    /// row of the list that is selected.
    func gitTarget() -> (path: String, staged: Bool)? {
        if keyboardIsInChanges {
            guard let row = changesPanel.list.changes.selected,
                  gitPlace(of: row)?.status.root == gitStatus?.root else { return nil }
        }
        return panelTarget()
    }

    /// The path of the file in front, from the repository's top. Nil
    /// if it is in no file, or in one outside the repository.
    func pathInRepository() -> String? {
        guard let status = gitStatus, let path = (try? editorDocument.info())?.path,
              path.hasPrefix(status.root + "/")
        else { return nil }
        return String(path.dropFirst(status.root.count + 1))
    }

    /// Whether git may go on to `verb` the file at `path`, from the
    /// repository's top. git works on the file on disk: if a tab here
    /// has it open with text not yet saved, the person is asked to
    /// save it first, and it is saved if they agree. If they do not,
    /// that is said and nothing is done.
    func savedForGit(_ path: String, to verb: String, in root: String? = nil) -> Bool {
        guard let top = root ?? gitStatus?.root else { return true }
        let whole = top + "/" + path
        guard let tab = tabs.first(where: { tab in
            guard let info = try? tab.document.info() else { return false }
            return info.path == whole && info.dirty
        }) else { return true }
        let name = (path as NSString).lastPathComponent
        let question = Git.Question(
            message: "Save \(name) first?",
            detail: "git \(verb)s the file as it is on disk, and what is typed here is not saved yet."
        )
        guard confirmGit(question), save(tab) else {
            say("Nothing was \(verb.hasSuffix("e") ? verb + "d" : verb + "ed"): \(name) is not saved")
            return false
        }
        return true
    }

    // MARK: Staging

    /// Stages the selected file, or the one in front.
    @objc public func stageSelection(_: Any?) {
        guard let (workspace, status) = gitPlace(fromPanel: keyboardIsInChanges), let target = panelTarget() else {
            say("There is no file here to stage")
            return
        }
        guard savedForGit(target.path, to: "stage", in: status.root) else { return }
        tellGit { git, done in try git.stage([target.path], in: workspace, then: done) }
    }

    /// The file staging and discarding are about: the row selected in
    /// the list of changes while the keyboard is there, of whichever
    /// repository, else the one in front. Its path from its
    /// repository's top, and whether it is a staged row.
    private func panelTarget() -> (path: String, staged: Bool)? {
        if keyboardIsInChanges {
            return changesPanel.list.changes.selected.map { ($0.path, $0.section == .staged) }
        }
        return pathInRepository().map { ($0, false) }
    }

    /// Unstages the selected file, or the one in front.
    @objc public func unstageSelection(_: Any?) {
        guard let (workspace, _) = gitPlace(fromPanel: keyboardIsInChanges), let target = panelTarget() else {
            say("There is no file here to unstage")
            return
        }
        tellGit { git, done in try git.unstage([target.path], in: workspace, then: done) }
    }

    @objc public func stageAll(_: Any?) {
        guard let (workspace, _) = gitPlace(fromPanel: keyboardIsInChanges) else { return }
        tellGit { git, done in try git.stageAll(in: workspace, then: done) }
    }

    @objc public func unstageAll(_: Any?) {
        guard let (workspace, _) = gitPlace(fromPanel: keyboardIsInChanges) else { return }
        tellGit { git, done in try git.unstageAll(in: workspace, then: done) }
    }

    /// A section action uses exactly the paths on screen, including
    /// under a filter. Stage All in the Git menu remains repository-wide.
    func toggle(_ rows: [ChangesList.Row]) {
        guard let first = rows.first, let (workspace, status) = gitPlace(of: first),
              rows.allSatisfy({ $0.repository == first.repository && $0.section == first.section })
        else { return }
        if first.section == .conflicts {
            previewChange(first, focus: true)
            return
        }
        let paths = rows.map(\.path)
        let stage = first.section == .changes
        if stage {
            // Check each open buffer once, even for a large group.
            let targets = Set(paths.map { status.root + "/" + $0 })
            for tab in tabs {
                guard let info = try? tab.document.info(), info.dirty, let path = info.path, targets.contains(path) else { continue }
                let relative = String(path.dropFirst(status.root.count + 1))
                guard savedForGit(relative, to: "stage", in: status.root) else { return }
            }
        }
        guard changesPanel.beginStaging(in: status.root) else { return }
        let asked = askGit({ git, done in
            if stage { return try git.stage(paths, in: workspace, then: done) }
            return try git.unstage(paths, in: workspace, then: done)
        }) { [weak self] (answer: Result<Void, Git.Failure>) in
            if case let .failure(why) = answer {
                self?.changesPanel.endStaging(error: why.said)
                self?.say(why.said)
            } else {
                self?.changesPanel.endStaging()
            }
        }
        if !asked { changesPanel.endStaging(error: "Could not update staged files") }
    }

    // MARK: Discarding

    /// Throws away what is not staged of the selected file, or the one
    /// in front, once that has been agreed to.
    @objc public func discardSelection(_: Any?) {
        guard let place = gitPlace(fromPanel: keyboardIsInChanges), let target = panelTarget() else {
            say("There is no file here with changes to discard")
            return
        }
        discard(target.path, staged: target.staged, in: place)
    }

    private func discard(_ path: String, staged: Bool, in place: (folder: Workspace, status: Git.Status)) {
        // What is staged is not what discarding throws away: saying so
        // is better than discarding something else.
        guard !staged else {
            say("Unstage \((path as NSString).lastPathComponent) first: what is staged is not discarded")
            return
        }
        guard savedForGit(path, to: "discard", in: place.status.root) else { return }
        discard(path, in: place.folder, confirmed: false)
    }

    private func discard(_ path: String, in workspace: Workspace, confirmed: Bool) {
        askGit({ git, done in try git.discard([path], in: workspace, confirmed: confirmed, then: done) }) { [weak self] answer in
            self?.discardAnswered(answer, of: path, in: workspace)
        }
    }

    private func discardAnswered(_ answer: Result<Git.Asked, Git.Failure>, of path: String, in workspace: Workspace) {
        switch answer {
        case let .failure(why):
            say(why.said)
        case .success(.done):
            say("Discarded the changes to \((path as NSString).lastPathComponent)")
        case let .success(.ask(question)):
            if confirmGit(question) { discard(path, in: workspace, confirmed: true) }
        }
    }

    // MARK: Committing

    /// Commits what is staged, with what the panel's field says.
    @objc public func commitChanges(_: Any?) {
        commit(amend: false)
    }

    /// Puts what is staged into the last commit, with what the panel's
    /// field says, or with the message the commit had if it says
    /// nothing.
    @objc public func amendCommit(_: Any?) {
        commit(amend: true)
    }

    /// What is committed goes to the repository chosen in the changes
    /// panel: in a window of one, the folder's.
    private func commit(amend: Bool) {
        guard let (workspace, status) = gitPlace(fromPanel: true) else { return }
        let message = changesPanel.messageField.stringValue
        if message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, !amend {
            say("A commit needs a message")
            showSide(.changes)
            window?.makeFirstResponder(changesPanel.messageField)
            return
        }
        let root = status.root
        guard changesPanel.beginCommit(in: root) else { return }
        let asked = askGit({ git, done in try git.commit(message, amend: amend, in: workspace, then: done) }) { [weak self] answer in
            let result: String, id: String?
            switch answer {
            case let .success(commit):
                result = "\(amend ? "Amended" : "Committed") \(commit.id.prefix(7)): \(commit.subject)"
                id = commit.id
            case let .failure(why):
                result = why.said
                id = nil
            }
            self?.changesPanel.endCommit(in: root, draft: message, result: result, commit: id)
            self?.say(result)
        }
        if !asked { changesPanel.endCommit(in: root, draft: message, result: "Could not start commit", commit: nil) }
    }

    /// Puts `question` to the person, and gives back whether they
    /// agreed.
    static func askInAnAlert(_ question: Git.Question, over window: NSWindow?) -> Bool {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = question.message
        alert.informativeText = question.detail
        // The first button is the one Return presses: the safe one.
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Go Ahead")
        _ = window
        return alert.runModal() == .alertSecondButtonReturn
    }
}
