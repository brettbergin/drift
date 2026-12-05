import AppKit
import DriftCore

// The rest of what git does, from a window: branches, stashes, a
// remote, what has been, and conflicts. A command that has choices asks
// git for them and puts them up as a list; choosing one does it. What
// cannot be undone is asked about first, by the engine, and the
// question is put to the person here.

extension EditorWindowController {
    /// Puts up a list of what git offered, or says there is nothing to
    /// choose from.
    func choose(_ items: [PaletteItem], placeholder: String, none: String) {
        gitChoices = items
        guard !items.isEmpty else {
            say(none)
            return
        }
        showList(items, placeholder: placeholder, emptyMessage: nil)
    }

    /// Does something to the repository that says nothing back, and
    /// says `done` when it has been done, and goes on to `then`; or
    /// says git's reason if it was not.
    /// With `running`, says that in the status line until it ends.
    func doGit(
        _ done: String, running: String? = nil, then: (() -> Void)? = nil,
        _ ask: (Git, @escaping (Result<Void, Git.Failure>) -> Void) throws -> Git.RequestID
    ) {
        let ended = startRunning(running)
        let before = gitAsked
        let asked = askGit(ask) { [weak self] (answer: Result<Void, Git.Failure>) in
            ended()
            switch answer {
            case .success:
                self?.say(done)
                then?()
            case let .failure(why):
                self?.say(self?.gitSaidOfEnding(why, running: running) ?? why.said)
            }
        }
        if running != nil { gitRemoteStarted(since: before) }
        if !asked { ended() }
    }

    /// Says `running` in the status line, if there is something to
    /// say, and gives back what stops saying it, once.
    private func startRunning(_ running: String?) -> () -> Void {
        guard let running else { return {} }
        underWay.append(running)
        refresh()
        var ended = false
        return { [weak self] in
            guard !ended, let self else { return }
            ended = true
            if let at = underWay.firstIndex(of: running) { underWay.remove(at: at) }
            refresh()
        }
    }

    /// Does something that may have to be asked about first: puts the
    /// engine's question to the person, and does it if they agree.
    /// `ask` is given whether it has been agreed to. With `running`,
    /// says that in the status line until it ends.
    func doGitAsking(
        _ done: String, running: String? = nil,
        _ ask: @escaping (Git, Bool, @escaping (Result<Git.Asked, Git.Failure>) -> Void) throws -> Git.RequestID,
        agreed: Bool = false
    ) {
        let ended = startRunning(running)
        let before = gitAsked
        let asked = askGit({ git, then in try ask(git, agreed, then) }) { [weak self] (answer: Result<Git.Asked, Git.Failure>) in
            ended()
            guard let self else { return }
            switch answer {
            case let .failure(why):
                say(gitSaidOfEnding(why, running: running))
            case .success(.done):
                say(done)
            case let .success(.ask(question)):
                if confirmGit(question) { doGitAsking(done, running: running, ask, agreed: true) }
            }
        }
        if running != nil { gitRemoteStarted(since: before) }
        if !asked { ended() }
    }

    /// Puts up a question answered by typing, whose `model` shows what
    /// would be done with what is typed. The model is kept for a test
    /// to type into.
    func askForWords(_ model: PaletteModel, placeholder: String) {
        guard let window, palette == nil else { return }
        gitNaming = model
        let controller = PaletteController(model: model, theme: theme, placeholder: placeholder)
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window)
    }

    // MARK: Branches

    /// Lists the branches other than the one checked out, here and on
    /// remotes; choosing one checks it out.
    @objc public func switchBranch(_: Any?) {
        guard let workspace else { return }
        askGit({ git, done in try git.branches(in: workspace, then: done) }) { [weak self] answer in
            self?.branchesAnswered(answer, placeholder: "Switch to a branch", remotes: true) { branch in
                self?.switchTo(branch)
            }
        }
    }

    private func branchesAnswered(
        _ answer: Result<[Git.Branch], Git.Failure>, placeholder: String, remotes: Bool, choose act: @escaping (Git.Branch) -> Void
    ) {
        switch answer {
        case let .failure(why):
            say(why.said)
        case let .success(branches):
            let items = branches.filter { !$0.current && (remotes || !$0.remote) }.map { branch in
                PaletteItem(title: branch.name, detail: branch.remote ? "remote   \(branch.subject)" : branch.subject) {
                    act(branch)
                }
            }
            choose(items, placeholder: placeholder, none: "There is no other branch")
        }
    }

    private func switchTo(_ branch: Git.Branch) {
        guard let workspace else { return }
        // A remote's branch is checked out as a branch here of the
        // same name, which git makes and has follow it.
        let name = branch.nameOnRemote
        doGit("Switched to \(name)") { git, done in try git.switchTo(name, in: workspace, then: done) }
    }

    /// What New Branch shows: one row, saying what would be made, for
    /// as long as something is typed. Nil in a folder that is in no
    /// repository.
    func newBranchModel() -> PaletteModel? {
        guard let workspace, let status = gitStatus else { return nil }
        let from = status.head.branch ?? String((status.head.commit ?? "").prefix(7))
        return PaletteModel { [weak self] typed in
            let name = typed.trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty else { return [] }
            let item = PaletteItem(title: "Create the branch \(name)", detail: "from \(from)") {
                self?.doGit("On a new branch, \(name)") { git, done in
                    try git.createBranch(name, from: nil, switching: true, in: workspace, then: done)
                }
            }
            let elsewhere = PaletteItem(title: "Create the branch \(name) from another start", detail: "choose where it starts") {
                self?.chooseStart("Start \(name) from a branch") { start in
                    self?.doGit("On a new branch, \(name), from \(start)") { git, done in
                        try git.createBranch(name, from: start, switching: true, in: workspace, then: done)
                    }
                }
            }
            return [item, elsewhere].map { PaletteModel.Result(item: $0, positions: []) }
        }
    }

    /// Lists where something new could start: every branch, here and
    /// on remotes, but the one checked out, which is where it starts
    /// otherwise. Choosing one has `act` called with its name.
    func chooseStart(_ placeholder: String, then act: @escaping (String) -> Void) {
        guard let workspace else { return }
        askGit({ git, done in try git.branches(in: workspace, then: done) }) { [weak self] answer in
            self?.branchesAnswered(answer, placeholder: placeholder, remotes: true) { branch in act(branch.name) }
        }
    }

    /// Lists the branches here, the one checked out too; choosing one
    /// asks for its new name, and renames it.
    @objc public func renameBranch(_: Any?) {
        guard let workspace else { return }
        askGit({ git, done in try git.branches(in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why):
                self?.say(why.said)
            case let .success(branches):
                let items = branches.filter { !$0.remote }.map { branch in
                    PaletteItem(title: branch.name, detail: branch.current ? "here   \(branch.subject)" : branch.subject) {
                        self?.askForNewName(of: branch.name, in: workspace)
                    }
                }
                self?.choose(items, placeholder: "Rename a branch", none: "There are no branches")
            }
        }
    }

    private func askForNewName(of old: String, in workspace: Workspace) {
        let model = PaletteModel { [weak self] typed in
            let name = typed.trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty else { return [] }
            let item = PaletteItem(title: "Rename \(old) to \(name)", detail: "") {
                self?.doGit("Renamed \(old) to \(name)") { git, done in
                    try git.renameBranch(old, to: name, in: workspace, then: done)
                }
            }
            return [PaletteModel.Result(item: item, positions: [])]
        }
        askForWords(model, placeholder: "Name \(old) anew")
    }

    /// Asks for a name, makes a branch of it where the checkout is or
    /// where it is told to start, and checks it out.
    @objc public func newBranch(_: Any?) {
        guard let model = newBranchModel() else { return }
        askForWords(model, placeholder: "Name the new branch")
    }

    /// Lists the branches here that are not checked out; choosing one
    /// deletes it, asking first if it has commits that are nowhere
    /// else.
    @objc public func deleteBranch(_: Any?) {
        guard let workspace else { return }
        askGit({ git, done in try git.branches(in: workspace, then: done) }) { [weak self] answer in
            self?.branchesAnswered(answer, placeholder: "Delete a branch", remotes: false) { branch in
                self?.doGitAsking("Deleted the branch \(branch.name)") { git, agreed, done in
                    try git.deleteBranch(branch.name, in: workspace, confirmed: agreed, then: done)
                }
            }
        }
    }

    // MARK: Stashes

    /// Asks what to call what is put away, and puts away what has
    /// changed in the files git knows.
    @objc public func stashChanges(_: Any?) {
        askForStash(untracked: false)
    }

    /// Asks what to call it, and puts away what has changed and the
    /// files git does not know.
    @objc public func stashEverything(_: Any?) {
        askForStash(untracked: true)
    }

    /// Puts the question the stash commands ask: one row, saying what
    /// would be put away and as what. With nothing typed, git's own
    /// words are used.
    private func askForStash(untracked: Bool) {
        guard workspace != nil, let status = gitStatus else { return }
        let what = untracked ? "Stash what has changed and the new files" : "Stash what has changed"
        let branch = status.head.branch ?? "(no branch)"
        let model = PaletteModel { [weak self] typed in
            let message = typed.trimmingCharacters(in: .whitespaces)
            let item = PaletteItem(
                title: message.isEmpty ? what : "\(what), as \"\(message)\"",
                detail: message.isEmpty ? "in git's own words: WIP on \(branch)" : ""
            ) {
                self?.stash(untracked: untracked, message: message.isEmpty ? nil : message)
            }
            return [PaletteModel.Result(item: item, positions: [])]
        }
        askForWords(model, placeholder: "Say what is being put away, or leave it to git")
    }

    private func stash(untracked: Bool, message: String?) {
        guard let workspace else { return }
        askGit({ git, done in try git.stash(message: message, untracked: untracked, in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case .success(true): self?.say("Stashed what had changed")
            case .success(false): self?.say("There is nothing to stash")
            case let .failure(why): self?.say(why.said)
            }
        }
    }

    /// Lists what is put away; choosing one has `act` called with it.
    private func chooseStash(_ placeholder: String, then act: @escaping (Git.Stash, Workspace) -> Void) {
        guard let workspace else { return }
        askGit({ git, done in try git.stashes(in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why):
                self?.say(why.said)
            case let .success(stashes):
                let items = stashes.map { stash in
                    PaletteItem(title: stash.message, detail: "\(stash.name)   \(stash.holds)") { act(stash, workspace) }
                }
                self?.choose(items, placeholder: placeholder, none: "Nothing is stashed")
            }
        }
    }

    /// Lists what is put away; choosing one brings it back and lets it
    /// go.
    @objc public func popStash(_: Any?) {
        chooseStash("Bring back a stash") { [weak self] stash, workspace in
            self?.doGit("Brought back \(stash.name)") { git, done in try git.popStash(stash.index, in: workspace, then: done) }
        }
    }

    /// Lists what is put away; choosing one brings it back and keeps
    /// it.
    @objc public func applyStash(_: Any?) {
        chooseStash("Bring back a stash, and keep it") { [weak self] stash, workspace in
            self?.doGit("Brought back \(stash.name), and kept it") { git, done in
                try git.applyStash(stash.index, in: workspace, then: done)
            }
        }
    }

    /// Lists what is put away; choosing one lets it go for good, once
    /// that has been agreed to.
    @objc public func dropStash(_: Any?) {
        chooseStash("Drop a stash") { [weak self] stash, workspace in
            self?.doGitAsking("Dropped \(stash.name)") { git, agreed, done in
                try git.dropStash(stash.index, in: workspace, confirmed: agreed, then: done)
            }
        }
    }

    // MARK: A remote

    @objc public func fetch(_: Any?) {
        guard let workspace else { return }
        doGit("Fetched", running: "Fetching...") { git, done in try git.fetch(in: workspace, then: done) }
    }

    @objc public func pull(_: Any?) {
        guard let workspace else { return }
        doGit("Pulled", running: "Pulling...") { git, done in try git.pull(in: workspace, then: done) }
    }

    /// Pushes the branch that is checked out: to the branch it
    /// follows, or if it follows none, to one of its name, which it
    /// then follows.
    @objc public func push(_: Any?) {
        guard let workspace, let status = gitStatus else { return }
        let follows = status.head.upstream != nil
        let branch = status.head.branch ?? "it"
        doGitAsking("Pushed \(branch)", running: "Pushing \(branch)...") { git, _, done in
            try git.push(in: workspace, setUpstream: !follows, then: done)
        }
    }

    /// Pushes over what the remote has, if that is still what was last
    /// fetched from it, once that has been agreed to.
    @objc public func pushOverwriting(_: Any?) {
        guard let workspace, let status = gitStatus else { return }
        let branch = status.head.branch ?? "it"
        doGitAsking("Pushed \(branch), overwriting what was there", running: "Pushing \(branch)...") { git, agreed, done in
            try git.push(in: workspace, force: true, confirmed: agreed, then: done)
        }
    }

    // MARK: What has been

    /// A commit in a line: `abc1234   2026-01-02   Ada   HEAD -> main`.
    /// What is most looked for is first: a line too long for its row is
    /// cut at its end.
    private static func detail(of commit: Git.Commit) -> String {
        ([String(commit.id.prefix(7)), Git.day(commit.time), commit.author] + (commit.refs.isEmpty ? [] : [commit.refs.joined(separator: ", ")]))
            .joined(separator: "   ")
    }

    /// Lists `answer`'s commits; choosing one says it and shows it in
    /// the log's window, drawn as a graph unless the log is of a file.
    private func logAnswered(_ answer: Result<Git.Log, Git.Failure>, placeholder: String, ofFile: Bool = false) {
        switch answer {
        case let .failure(why):
            say(why.said)
        case let .success(log):
            let items = log.commits.map { commit in
                PaletteItem(title: commit.subject, detail: Self.detail(of: commit)) { [weak self] in
                    self?.say("\(commit.id.prefix(7)): \(commit.subject) (\(commit.author), \(Git.day(commit.time)))")
                    self?.presentLog(log, graph: !ofFile, choosing: commit.id)
                }
            }
            choose(items, placeholder: placeholder, none: "There are no commits yet")
        }
    }

    /// Lists the commits of the branch that is checked out, newest
    /// first.
    @objc public func showLog(_: Any?) {
        guard let workspace else { return }
        askGit({ git, done in try git.log(in: workspace, then: done) }) { [weak self] answer in
            self?.logAnswered(answer, placeholder: "Find a commit")
        }
    }

    /// Lists the commits that changed the file in front.
    @objc public func showFileHistory(_: Any?) {
        guard let workspace, let path = pathInRepository() else {
            say("There is no file here to show the history of")
            return
        }
        askGit({ git, done in try git.log(in: workspace, path: path, then: done) }) { [weak self] answer in
            self?.logAnswered(answer, placeholder: "Find a commit that changed this file", ofFile: true)
        }
    }

    /// Says who last changed the line the caret is on, as the file is
    /// in the window now, saved or not.
    @objc public func blameLine(_: Any?) {
        guard let workspace, let path = pathInRepository(), let line = (try? editorDocument.info())?.caret.line else {
            say("There is no file here to say that of")
            return
        }
        let document = editorDocument
        askGit({ git, done in try git.blame(path, as: document, in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why):
                self?.say(why.said)
            case let .success(lines):
                guard let found = lines.first(where: { $0.line == line }), found.committed else {
                    self?.say("This line is in no commit yet")
                    return
                }
                self?.say("\(found.commit.prefix(7)) \(found.author), \(Git.day(found.time)): \(found.summary)")
            }
        }
    }

    /// Lists where the checkout has been, newest first.
    @objc public func showReflog(_: Any?) {
        guard let workspace else { return }
        askGit({ git, done in try git.reflog(in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why):
                self?.say(why.said)
            case let .success(entries):
                let items = entries.map { entry in
                    PaletteItem(title: entry.what, detail: "\(entry.name)   \(entry.commit.prefix(7))") {
                        self?.say("\(entry.name): \(entry.what)")
                    }
                }
                self?.choose(items, placeholder: "Find where the checkout has been", none: "The checkout has not been anywhere yet")
            }
        }
    }

    // MARK: Conflicts

    /// Settles the conflict in the selected file, or the one in front,
    /// by taking what was here whole.
    @objc public func takeOurSide(_: Any?) {
        resolve(taking: .ours, said: "our")
    }

    /// Settles it by taking what was being brought in whole.
    @objc public func takeTheirSide(_: Any?) {
        resolve(taking: .theirs, said: "their")
    }

    private func resolve(taking side: Git.Side, said whose: String) {
        guard let workspace, let target = gitTarget() else {
            say("There is no file here to settle")
            return
        }
        doGitAsking("Took \(whose) side of \(target.path)") { git, agreed, done in
            try git.resolve(target.path, taking: side, in: workspace, confirmed: agreed, then: done)
        }
    }
}
