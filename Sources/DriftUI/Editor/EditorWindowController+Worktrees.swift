import AppKit
import DriftCore

// Every worktree of the repository, from a window: how each stands,
// and opening, making, removing, locking, and forgetting them.
//
// A window is on one folder, so a worktree is not shown inside this
// window: it is opened by asking the app for a window on its folder,
// and the app has at most one window on a folder. So there is one
// window to a worktree.

extension EditorWindowController {
    /// Asks git for the repository's worktrees, in the order a list
    /// shows them, and has `then` called with them.
    private func withWorktrees(_ then: @escaping (EditorWindowController, [Git.Worktree], Workspace) -> Void) {
        guard let workspace else { return }
        askGit({ git, done in try git.worktrees(in: workspace, then: done) }) { [weak self] answer in
            guard let self else { return }
            switch answer {
            case let .failure(why): say(why.said)
            case let .success(worktrees): then(self, Git.inOrder(worktrees), workspace)
            }
        }
    }

    /// A worktree as a row: its folder's name, then whether it is this
    /// window's, how it stands, and its last commit.
    private static func row(_ worktree: Git.Worktree, _ act: @escaping () -> Void) -> PaletteItem {
        let detail = [worktree.current ? "here" : nil, worktree.summary, worktree.subject.isEmpty ? nil : worktree.subject]
            .compactMap(\.self).joined(separator: "   ")
        return PaletteItem(title: worktree.name, detail: detail, run: act)
    }

    /// Lists every worktree of the repository; choosing one asks the
    /// app to open its folder.
    @objc public func showWorktrees(_: Any?) {
        withWorktrees { window, worktrees, _ in
            let rows = worktrees.map { worktree in
                Self.row(worktree) { [weak window] in
                    if worktree.prunable != nil {
                        window?.say("Its folder is gone: Prune Worktrees forgets it")
                    } else {
                        window?.onOpenPath?(worktree.path)
                    }
                }
            }
            window.choose(rows, placeholder: "Open a worktree", none: "There are no worktrees")
        }
    }

    /// Asks for a branch and makes a worktree for it beside the
    /// repository's own folder, then asks the app to open it. A branch
    /// there is not yet is made where this window's checkout is. Each
    /// has a second row that asks where it starts and where its
    /// folder goes.
    @objc public func newWorktree(_: Any?) {
        guard gitStatus != nil else { return }
        withWorktrees { window, worktrees, workspace in
            guard let main = worktrees.first?.path else { return }
            window.askGit({ git, done in try git.branches(in: workspace, then: done) }) { [weak window] answer in
                switch answer {
                case let .failure(why): window?.say(why.said)
                case let .success(branches): window?.nameWorktree(beside: main, branches: branches, in: workspace)
                }
            }
        }
    }

    /// Puts up the question New Worktree asks: what would be made of
    /// what is typed, and where; and the same, choosing where.
    private func nameWorktree(beside main: String, branches: [Git.Branch], in workspace: Workspace) {
        guard let status = gitStatus else { return }
        let here = status.head.branch ?? String((status.head.commit ?? "").prefix(7))
        let existing = Set(branches.filter { !$0.remote }.map(\.name))
        let model = PaletteModel { [weak self] typed in
            let name = typed.trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty else { return [] }
            let place = Git.worktreePlace(for: name, beside: main)
            let isThere = existing.contains(name)
            let items = isThere ? [
                PaletteItem(title: "Check out \(name) in a new worktree", detail: place) {
                    self?.makeWorktree(name, .existing(name), at: place, in: workspace)
                },
                PaletteItem(title: "Check out \(name) in a new worktree, choosing its folder", detail: "its folder") {
                    self?.choosePlace(for: name, .existing(name), beside: place, in: workspace)
                },
            ] : [
                PaletteItem(title: "Create the branch \(name) in a new worktree", detail: "from \(here)   \(place)") {
                    self?.makeWorktree(name, .branch(name, from: nil), at: place, in: workspace)
                },
                PaletteItem(
                    title: "Create the branch \(name) in a new worktree, choosing where", detail: "where it starts, and its folder"
                ) {
                    self?.chooseWorktreeStart(for: name, here: here, beside: place, branches: branches, in: workspace)
                },
            ]
            return items.map { PaletteModel.Result(item: $0, positions: []) }
        }
        askForWords(model, placeholder: "Name a branch for the new worktree")
    }

    /// Makes the worktree and asks the app to open it.
    private func makeWorktree(_ name: String, _ new: Git.NewWorktree, at place: String, in workspace: Workspace) {
        doGit("Made a worktree for \(name)", then: { [weak self] in self?.onOpenPath?(place) }) { git, done in
            try git.addWorktree(at: place, new, in: workspace, then: done)
        }
    }

    /// Lists where the new worktree's branch could start: where this
    /// window's checkout is, then every other branch, here and on
    /// remotes. Choosing one goes on to where its folder goes.
    private func chooseWorktreeStart(
        for name: String, here: String, beside place: String, branches: [Git.Branch], in workspace: Workspace
    ) {
        let fromHere = PaletteItem(title: "Where this checkout is", detail: here) { [weak self] in
            self?.choosePlace(for: name, .branch(name, from: nil), beside: place, in: workspace)
        }
        let others = branches.filter { !$0.current }.map { branch in
            PaletteItem(title: branch.name, detail: branch.remote ? "remote   \(branch.subject)" : branch.subject) { [weak self] in
                self?.choosePlace(for: name, .branch(name, from: branch.name), beside: place, in: workspace)
            }
        }
        choose([fromHere] + others, placeholder: "Start \(name) from", none: "")
    }

    /// Lists where the new worktree's folder could go: beside the
    /// repository's, or wherever the person chooses.
    private func choosePlace(for name: String, _ new: Git.NewWorktree, beside place: String, in workspace: Workspace) {
        let besideIt = PaletteItem(title: "Beside the repository", detail: place) { [weak self] in
            self?.makeWorktree(name, new, at: place, in: workspace)
        }
        let elsewhere = PaletteItem(title: "Somewhere else...", detail: "choose a folder") { [weak self] in
            guard let self, let chosen = chooseFolder(place) else { return }
            makeWorktree(name, new, at: chosen, in: workspace)
        }
        choose([besideIt, elsewhere], placeholder: "Put the worktree for \(name)", none: "")
    }

    /// Lists the worktrees other than this window's and the
    /// repository's own; choosing one removes its folder, asking first
    /// if work in it would be lost. Its branch is kept.
    @objc public func removeWorktree(_: Any?) {
        withWorktrees { window, worktrees, workspace in
            let rows = worktrees.dropFirst().filter { !$0.current }.map { worktree in
                Self.row(worktree) { [weak window] in
                    window?.doGitAsking("Removed the worktree \(worktree.name)") { git, agreed, done in
                        try git.removeWorktree(at: worktree.path, in: workspace, confirmed: agreed, then: done)
                    }
                }
            }
            window.choose(rows, placeholder: "Remove a worktree", none: "There is no other worktree to remove")
        }
    }

    /// Lists the worktrees that are not locked, but for the
    /// repository's own, which cannot be; choosing one asks why, and
    /// locks it.
    @objc public func lockWorktree(_: Any?) {
        withWorktrees { window, worktrees, workspace in
            let rows = worktrees.dropFirst().filter { $0.locked == nil }.map { worktree in
                Self.row(worktree) { [weak window] in window?.askWhyToLock(worktree, in: workspace) }
            }
            window.choose(rows, placeholder: "Lock a worktree", none: "There is no worktree to lock")
        }
    }

    /// Puts the question Lock Worktree asks: why, which git keeps with
    /// the lock and the list of worktrees shows. Nothing need be said.
    private func askWhyToLock(_ worktree: Git.Worktree, in workspace: Workspace) {
        let model = PaletteModel { [weak self] typed in
            let reason = typed.trimmingCharacters(in: .whitespaces)
            let item = PaletteItem(
                title: reason.isEmpty ? "Lock \(worktree.name)" : "Lock \(worktree.name), saying \"\(reason)\"",
                detail: reason.isEmpty ? "with no reason given" : ""
            ) {
                self?.doGit("Locked \(worktree.name)") { git, done in
                    try git.lockWorktree(at: worktree.path, reason: reason.isEmpty ? nil : reason, in: workspace, then: done)
                }
            }
            return [PaletteModel.Result(item: item, positions: [])]
        }
        askForWords(model, placeholder: "Say why \(worktree.name) is locked, or nothing")
    }

    /// Lists the worktrees that are locked; choosing one unlocks it.
    @objc public func unlockWorktree(_: Any?) {
        withWorktrees { window, worktrees, workspace in
            let rows = worktrees.filter { $0.locked != nil }.map { worktree in
                Self.row(worktree) { [weak window] in
                    window?.doGit("Unlocked \(worktree.name)") { git, done in
                        try git.unlockWorktree(at: worktree.path, in: workspace, then: done)
                    }
                }
            }
            window.choose(rows, placeholder: "Unlock a worktree", none: "No worktree is locked")
        }
    }

    /// Asks where a new folder is to go, in a panel that offers
    /// `suggested`.
    static func askForFolder(_ suggested: String) -> String? {
        let panel = NSSavePanel()
        panel.title = "New Worktree"
        panel.prompt = "Make"
        panel.message = "Choose a name for the worktree's folder, which git makes."
        panel.canCreateDirectories = true
        panel.nameFieldStringValue = (suggested as NSString).lastPathComponent
        panel.directoryURL = URL(fileURLWithPath: (suggested as NSString).deletingLastPathComponent)
        guard panel.runModal() == .OK else { return nil }
        return panel.url?.path
    }

    /// Closes the window if the worktree its folder is in has been
    /// removed: there is one window to a worktree, and this one's is
    /// gone. Not if anything open in it has unsaved text, which would
    /// be lost: it stays, and says so, until that has been saved
    /// somewhere else. Whether its worktree is gone.
    func closesIfWorktreeIsGone() -> Bool {
        guard worktreeRoot != nil, let workspace, !FileManager.default.fileExists(atPath: workspace.root) else { return false }
        let unsaved = tabs.contains { tab in !tab.isScratch && (try? tab.document.info())?.dirty == true }
        if unsaved {
            say("This worktree's folder is gone: save what is open somewhere else")
        } else {
            window?.close()
        }
        return true
    }

    /// Forgets the worktrees whose folders are gone.
    @objc public func pruneWorktrees(_: Any?) {
        guard let workspace else { return }
        doGit("Forgot the worktrees whose folders are gone") { git, done in
            try git.pruneWorktrees(in: workspace, then: done)
        }
    }
}
