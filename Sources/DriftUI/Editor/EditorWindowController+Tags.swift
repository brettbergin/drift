import AppKit
import DriftCore

// Tags and submodules, from a window. Each command that has choices
// asks git for them and puts them up as a list; choosing one does it.
// What cannot be undone is asked about first, by the engine, and the
// question is put to the person here.

extension EditorWindowController {
    // MARK: Tags

    /// Lists the tags, newest first; choosing one has `act` called
    /// with it.
    private func chooseTag(_ placeholder: String, then act: @escaping (Git.Tag, Workspace) -> Void) {
        guard let workspace else { return }
        askGit({ git, done in try git.tags(in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why):
                self?.say(why.said)
            case let .success(tags):
                let items = Git.newestFirst(tags).map { tag in
                    PaletteItem(title: tag.name, detail: tag.summary()) { act(tag, workspace) }
                }
                self?.choose(items, placeholder: placeholder, none: "There are no tags")
            }
        }
    }

    /// Lists the tags, newest first; choosing one says where it is.
    @objc public func showTags(_: Any?) {
        chooseTag("Find a tag") { [weak self] tag, _ in
            let says = tag.message.flatMap { $0.isEmpty ? nil : ": \($0)" } ?? ""
            self?.say("\(tag.name) is on \(tag.commit.prefix(7)), \(Git.day(tag.time))\(says)")
        }
    }

    /// What New Tag shows: for as long as something is typed, a row
    /// that makes a tag of that name where the checkout is, and one
    /// that asks first what the tag is to say. Nil in a folder that is
    /// in no repository.
    func newTagModel() -> PaletteModel? {
        guard let workspace, let status = gitStatus else { return nil }
        let at = [status.head.branch, status.head.commit.map { String($0.prefix(7)) }].compactMap(\.self).joined(separator: ", ")
        return PaletteModel { [weak self] typed in
            let name = typed.trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty else { return [] }
            let item = PaletteItem(title: "Create the tag \(name)", detail: "at \(at)") {
                self?.makeTag(name, saying: nil, in: workspace)
            }
            let saying = PaletteItem(title: "Create the tag \(name), with a message", detail: "say what the tag is of") {
                self?.askWhatTagSays(name, in: workspace)
            }
            return [item, saying].map { PaletteModel.Result(item: $0, positions: []) }
        }
    }

    private func makeTag(_ name: String, saying message: String?, in workspace: Workspace) {
        doGit("Made the tag \(name)") { git, done in try git.createTag(name, message: message, in: workspace, then: done) }
    }

    /// Puts the question New Tag's second row asks: what the tag is to
    /// say, which git keeps with it.
    private func askWhatTagSays(_ name: String, in workspace: Workspace) {
        let model = PaletteModel { [weak self] typed in
            let message = typed.trimmingCharacters(in: .whitespaces)
            guard !message.isEmpty else { return [] }
            let item = PaletteItem(title: "Create the tag \(name), saying \"\(message)\"", detail: "") {
                self?.makeTag(name, saying: message, in: workspace)
            }
            return [PaletteModel.Result(item: item, positions: [])]
        }
        askForWords(model, placeholder: "Say what \(name) is")
    }

    /// Asks for a name, and makes a tag of it at the commit that is
    /// checked out.
    @objc public func newTag(_: Any?) {
        guard let model = newTagModel() else { return }
        askForWords(model, placeholder: "Name the new tag")
    }

    /// Lists the tags; choosing one deletes it, here only, once that
    /// has been agreed to.
    @objc public func deleteTag(_: Any?) {
        chooseTag("Delete a tag") { [weak self] tag, workspace in
            self?.doGitAsking("Deleted the tag \(tag.name)") { git, agreed, done in
                try git.deleteTag(tag.name, in: workspace, confirmed: agreed, then: done)
            }
        }
    }

    /// Lists the tags; choosing one checks out its commit, with no
    /// branch checked out.
    @objc public func checkOutTag(_: Any?) {
        chooseTag("Check out a tag") { [weak self] tag, workspace in
            self?.doGit("Checked out \(tag.name)") { git, done in try git.checkOut(tag.name, in: workspace, then: done) }
        }
    }

    /// Lists the tags; choosing one sends it, alone, to the remote.
    @objc public func pushTag(_: Any?) {
        chooseTag("Push a tag") { [weak self] tag, workspace in
            self?.doGit("Pushed the tag \(tag.name)", running: "Pushing the tag \(tag.name)...") { git, done in
                try git.pushTag(tag.name, in: workspace, then: done)
            }
        }
    }

    // MARK: Submodules

    /// Asks git for the submodules, and has `act` called with them; or
    /// says there are none, or git's reason.
    private func withSubmodules(_ act: @escaping (EditorWindowController, [Git.Submodule], Workspace) -> Void) {
        guard let workspace else { return }
        askGit({ git, done in try git.submodules(in: workspace, then: done) }) { [weak self] answer in
            guard let self else { return }
            switch answer {
            case let .failure(why):
                say(why.said)
            case let .success(submodules) where submodules.isEmpty:
                gitChoices = []
                say("There are no submodules")
            case let .success(submodules):
                act(self, submodules, workspace)
            }
        }
    }

    /// Lists the submodules by path, each with how it stands; choosing
    /// one says so.
    @objc public func showSubmodules(_: Any?) {
        withSubmodules { window, submodules, _ in
            let items = submodules.map { submodule in
                PaletteItem(title: submodule.path, detail: submodule.summary) { [weak window] in
                    window?.say("\(submodule.path): \(submodule.summary)")
                }
            }
            window.choose(items, placeholder: "Find a submodule", none: "There are no submodules")
        }
    }

    /// Checks out in every submodule the commit the repository records
    /// for it, cloning those not checked out yet; once that has been
    /// agreed to, if one has moved or has changes of its own. It runs
    /// as a fetch does: said in the status line, and called off by
    /// Stop.
    @objc public func updateSubmodules(_: Any?) {
        withSubmodules { window, _, workspace in
            window.doGitAsking("Updated the submodules", running: "Updating submodules...") { git, agreed, done in
                try git.updateSubmodules(initializing: true, in: workspace, confirmed: agreed, then: done)
            }
        }
    }
}

// A stash of some files: picked from a list of what has changed.

extension EditorWindowController {
    /// Lists the files that have changed to pick from. Choosing one
    /// picks it, or takes it back out, and puts the list up again with
    /// what would be put away at its top; choosing that asks what to
    /// call it, and puts those files away and no others.
    @objc public func stashSelectedFiles(_: Any?) {
        pickFilesToStash([])
    }

    private func pickFilesToStash(_ picked: Set<String>) {
        guard workspace != nil, let status = gitStatus else { return }
        let entries = status.entries.sorted { $0.path < $1.path }
        // What was picked and has since stopped being changed is not.
        let chosen = entries.filter { picked.contains($0.path) }
        var items: [PaletteItem] = []
        if !chosen.isEmpty {
            let paths = chosen.map(\.path)
            let untracked = chosen.contains { $0.worktree == .untracked }
            items.append(PaletteItem(
                title: "Stash \(paths.count == 1 ? "1 file" : "\(paths.count) files"): \(paths.joined(separator: ", "))",
                detail: "and say what to call it"
            ) { [weak self] in
                self?.askForStash(of: paths, untracked: untracked)
            })
        }
        items += entries.map { entry in
            let detail = picked.contains(entry.path) ? "picked" : entry.worktree == .untracked ? "new" : "changed"
            return PaletteItem(title: entry.path, detail: detail) { [weak self] in
                self?.pickFilesToStash(picked.symmetricDifference([entry.path]))
            }
        }
        choose(items, placeholder: "Pick the files to stash", none: "There is nothing to stash")
    }

    /// Puts the question Stash Selected Files asks once files are
    /// picked: one row, saying what would be put away and as what.
    /// With nothing typed, git's own words are used.
    private func askForStash(of paths: [String], untracked: Bool) {
        guard let workspace else { return }
        let what = "Stash \(paths.joined(separator: ", "))"
        let done = paths.count == 1 ? "Stashed \(paths[0])" : "Stashed \(paths.count) files"
        let model = PaletteModel { [weak self] typed in
            let message = typed.trimmingCharacters(in: .whitespaces)
            let item = PaletteItem(
                title: message.isEmpty ? what : "\(what), as \"\(message)\"", detail: message.isEmpty ? "in git's own words" : ""
            ) {
                self?.askGit({ git, then in
                    try git.stash(
                        message: message.isEmpty ? nil : message, untracked: untracked, paths: paths, in: workspace, then: then
                    )
                }) { answer in
                    switch answer {
                    case .success(true): self?.say(done)
                    case .success(false): self?.say("There is nothing to stash")
                    case let .failure(why): self?.say(why.said)
                    }
                }
            }
            return [PaletteModel.Result(item: item, positions: [])]
        }
        askForWords(model, placeholder: "Say what is being put away, or leave it to git")
    }
}
