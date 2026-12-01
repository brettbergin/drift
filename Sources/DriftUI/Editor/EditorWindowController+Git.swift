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
    private func askGit<T>(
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
        changesPanel.onCommit = { [weak self] in self?.commitChanges(nil) }
        changesPanel.onLeave = leave
        let list = changesPanel.list
        list.onOpen = { [weak self] row in self?.openChange(row) }
        list.onToggle = { [weak self] row in self?.toggle(row) }
        list.onDiscard = { [weak self] row in self?.discard(row.path, staged: row.section == .staged) }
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
        isAskingGitStatus = askGit({ git, done in try git.status(of: workspace, then: done) }) { [weak self] answer in
            self?.gitStatusAnswered(answer)
        }
        if isAskingGitStatus { gitStatusAskings += 1 }
    }

    private func gitStatusAnswered(_ answer: Result<Git.Status, Git.Failure>) {
        isAskingGitStatus = false
        switch answer {
        case let .success(status):
            gitStatus = status.repository ? status : nil
            changesPanel.show(status)
        case let .failure(why):
            gitStatus = nil
            changesPanel.show(nil)
            changesPanel.summaryLabel.stringValue = why.said
            // That there is no git is worth saying, and not each time
            // the folder is read.
            if why.code != "no_git" || !toldNoGit { say(why.said) }
            toldNoGit = toldNoGit || why.code == "no_git"
        }
        refresh()
        if wantsGitStatusAgain {
            wantsGitStatusAgain = false
            refreshGit()
        }
    }

    /// Something was done to a repository through this engine.
    private func gitSaid(_ events: [Git.Event]) {
        guard let workspace, events.contains(.changed(workspace: workspace.id)) else { return }
        refreshGit()
    }

    func stopHearingGit() {
        if let gitObserver { git.stopObserving(gitObserver) }
        gitObserver = nil
    }

    // MARK: The changes panel

    /// Whether the keyboard is somewhere in the changes panel.
    private var keyboardIsInChanges: Bool {
        guard let view = window?.firstResponder as? NSView else { return false }
        return view.isDescendant(of: changesPanel)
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
        guard let status = gitStatus else { return }
        let path = status.root + "/" + row.path
        guard FileManager.default.fileExists(atPath: path) else {
            say("\(row.name) is not there to open")
            return
        }
        if let workspace, let inside = workspace.relativePath(of: path) {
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
    private func gitTarget() -> (path: String, staged: Bool)? {
        if keyboardIsInChanges, let row = changesPanel.list.changes.selected {
            return (row.path, row.section == .staged)
        }
        guard let status = gitStatus, let path = (try? editorDocument.info())?.path,
              path.hasPrefix(status.root + "/")
        else { return nil }
        return (String(path.dropFirst(status.root.count + 1)), false)
    }

    // MARK: Staging

    /// Stages the selected file, or the one in front.
    @objc public func stageSelection(_: Any?) {
        guard let workspace, let target = gitTarget() else {
            say("There is no file here to stage")
            return
        }
        tellGit { git, done in try git.stage([target.path], in: workspace, then: done) }
    }

    /// Unstages the selected file, or the one in front.
    @objc public func unstageSelection(_: Any?) {
        guard let workspace, let target = gitTarget() else {
            say("There is no file here to unstage")
            return
        }
        tellGit { git, done in try git.unstage([target.path], in: workspace, then: done) }
    }

    @objc public func stageAll(_: Any?) {
        guard let workspace else { return }
        tellGit { git, done in try git.stageAll(in: workspace, then: done) }
    }

    @objc public func unstageAll(_: Any?) {
        guard let workspace else { return }
        tellGit { git, done in try git.unstageAll(in: workspace, then: done) }
    }

    /// Stages a row's file, or unstages it if it is the staged row.
    private func toggle(_ row: ChangesList.Row) {
        guard let workspace else { return }
        if row.section == .staged {
            tellGit { git, done in try git.unstage([row.path], in: workspace, then: done) }
        } else {
            tellGit { git, done in try git.stage([row.path], in: workspace, then: done) }
        }
    }

    // MARK: Discarding

    /// Throws away what is not staged of the selected file, or the one
    /// in front, once that has been agreed to.
    @objc public func discardSelection(_: Any?) {
        guard let target = gitTarget() else {
            say("There is no file here with changes to discard")
            return
        }
        discard(target.path, staged: target.staged)
    }

    private func discard(_ path: String, staged: Bool) {
        // What is staged is not what discarding throws away: saying so
        // is better than discarding something else.
        guard !staged else {
            say("Unstage \((path as NSString).lastPathComponent) first: what is staged is not discarded")
            return
        }
        discard(path, confirmed: false)
    }

    private func discard(_ path: String, confirmed: Bool) {
        guard let workspace else { return }
        askGit({ git, done in try git.discard([path], in: workspace, confirmed: confirmed, then: done) }) { [weak self] answer in
            self?.discardAnswered(answer, of: path)
        }
    }

    private func discardAnswered(_ answer: Result<Git.Asked, Git.Failure>, of path: String) {
        switch answer {
        case let .failure(why):
            say(why.said)
        case .success(.done):
            say("Discarded the changes to \((path as NSString).lastPathComponent)")
        case let .success(.ask(question)):
            if confirmGit(question) { discard(path, confirmed: true) }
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

    private func commit(amend: Bool) {
        guard let workspace, gitStatus != nil else { return }
        let message = changesPanel.messageField.stringValue
        if message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, !amend {
            say("A commit needs a message")
            showSide(.changes)
            window?.makeFirstResponder(changesPanel.messageField)
            return
        }
        askGit({ git, done in try git.commit(message, amend: amend, in: workspace, then: done) }) { [weak self] answer in
            self?.committed(answer, amend: amend, with: message)
        }
    }

    private func committed(_ answer: Result<Git.Commit, Git.Failure>, amend: Bool, with message: String) {
        switch answer {
        case let .success(commit):
            // Only what was committed is cleared: more may have been
            // typed since.
            if changesPanel.messageField.stringValue == message { changesPanel.messageField.stringValue = "" }
            say("\(amend ? "Amended" : "Committed") \(commit.id.prefix(7)): \(commit.subject)")
        case let .failure(why):
            say(why.said)
        }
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
