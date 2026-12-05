import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Every worktree of a repository, from a window: how each stands,
/// opening one, making one, and removing, locking, and forgetting
/// them. A window is on one folder, so a worktree is opened by asking
/// the app for a window on its folder, which there is one of at most.
@MainActor
@Suite("Worktrees in a window")
struct GitWorktreesWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
        /// What the app was asked to open.
        var opened: [String] = []
        /// Whether the last command asked for its choices put up a
        /// list of them.
        var showedAList = false
    }

    private let kept = Kept()

    private func window(
        on worktree: String? = nil, _ prepare: (RepoFolder) throws -> Void = { _ in }
    ) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder()
        try prepare(folder)
        kept.folders.append(folder)
        let controller = try folder.window(on: worktree.map { beside(folder, $0) })
        controller.onOpenPath = { [kept] path in kept.opened.append(path) }
        try settle(controller)
        return (controller, folder)
    }

    private func settle(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while let asked = controller.gitAsked.first, Date() < deadline {
            try controller.git.wait(for: asked, timeout: 30)
        }
        #expect(controller.gitAsked.isEmpty, "git never answered")
    }

    private func choices(_ controller: EditorWindowController, _ command: (EditorWindowController) -> Void) throws -> [PaletteItem] {
        controller.gitChoices = []
        command(controller)
        try settle(controller)
        kept.showedAList = controller.isShowingPalette
        if controller.isShowingPalette { controller.dismissPalette() }
        return controller.gitChoices
    }

    /// The folder beside the repository's that a worktree for `branch`
    /// goes in.
    private func beside(_ folder: RepoFolder, _ branch: String) -> String {
        folder.top.appendingPathComponent("repo-" + branch).path
    }

    private func exists(_ path: String) -> Bool {
        FileManager.default.fileExists(atPath: path)
    }

    /// A worktree on a new branch, in the folder a window would make
    /// it in.
    private func add(_ folder: RepoFolder, _ branch: String) throws {
        try folder.git("worktree", "add", "-q", "-b", branch, beside(folder, branch))
    }

    private func current(in path: String, _ folder: RepoFolder) throws -> String {
        try folder.git("branch", "--show-current", in: path).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    // MARK: Seeing them

    @Test("Show Worktrees lists every worktree with how it stands; choosing one asks the app to open it")
    func listing() throws {
        let (controller, folder) = try window { folder in
            try add(folder, "side")
            try Data("more\n".utf8).write(to: URL(fileURLWithPath: beside(folder, "side") + "/new.txt"))
            try folder.git("worktree", "add", "-q", "--detach", beside(folder, "loose"))
            try folder.git("worktree", "lock", "--reason", "on a stick", beside(folder, "loose"))
        }
        let head = try folder.head()
        let listed = try choices(controller) { $0.showWorktrees(nil) }
        #expect(kept.showedAList)
        #expect(listed.map(\.title) == ["repo", "repo-loose", "repo-side"], "the repository's own folder, then the rest by name")
        #expect(listed.map(\.detail) == [
            "here   main   first",
            "at \(head.prefix(7)), locked: on a stick   first",
            "side, 1 changed   first",
        ])
        try #require(listed.count == 3)
        listed[2].run()
        #expect(kept.opened == [beside(folder, "side")])
    }

    @Test("Worktrees are in order of their names, wherever they are kept and whenever they were made")
    func inOrderOfName() throws {
        let (controller, _) = try window { folder in
            // Made second-named first, and the first-named kept in a
            // folder that sorts last: neither order is the one wanted.
            try add(folder, "second")
            try folder.git("worktree", "add", "-q", "-b", "first", folder.top.appendingPathComponent("z/a-first").path)
        }
        let listed = try choices(controller) { $0.showWorktrees(nil) }
        #expect(listed.map(\.title) == ["repo", "a-first", "repo-second"])
    }

    @Test("From a window on a worktree, that one is the one said to be here")
    func fromAWorktree() throws {
        let (controller, _) = try window(on: "side") { folder in
            try add(folder, "side")
            try add(folder, "other")
        }
        #expect(controller.statusText.hasSuffix("   side"), "\(controller.statusText)")
        let listed = try choices(controller) { $0.showWorktrees(nil) }
        #expect(listed.map(\.detail) == ["main   first", "other   first", "here   side   first"])
        #expect(try choices(controller) { $0.removeWorktree(nil) }.map(\.title) == ["repo-other"], "not this one, and not the repository's own")
    }

    @Test("A worktree whose folder is gone is said to be; choosing it opens nothing; Prune Worktrees forgets it")
    func gone() throws {
        let (controller, folder) = try window { folder in
            try add(folder, "side")
            try FileManager.default.removeItem(atPath: beside(folder, "side"))
        }
        let listed = try choices(controller) { $0.showWorktrees(nil) }
        #expect(listed.map(\.detail) == ["here   main   first", "side, its folder is gone"])
        try #require(listed.count == 2)
        listed[1].run()
        #expect(kept.opened.isEmpty)
        #expect(controller.statusText.hasPrefix("Its folder is gone: Prune Worktrees forgets it   "), "\(controller.statusText)")
        controller.pruneWorktrees(nil)
        try settle(controller)
        #expect(controller.statusText.hasPrefix("Forgot the worktrees whose folders are gone   "), "\(controller.statusText)")
        #expect(try choices(controller) { $0.showWorktrees(nil) }.map(\.title) == ["repo"])
        #expect(try folder.git("branch", "--list", "side").contains("side"), "its branch is kept")
    }

    // MARK: Making one

    @Test("New Worktree asks for a branch, makes it in a folder beside the repository, and asks the app to open that")
    func new() throws {
        let (controller, folder) = try window { folder in
            try folder.git("branch", "older")
        }
        controller.newWorktree(nil)
        try settle(controller)
        #expect(controller.isShowingPalette, "the question is put")
        let model = try #require(controller.gitNaming)
        controller.dismissPalette()
        #expect(model.results.isEmpty, "nothing typed, nothing to make")
        model.query = "  "
        #expect(model.results.isEmpty)

        model.query = " fix/it "
        #expect(model.results.map(\.item.title) == [
            "Create the branch fix/it in a new worktree", "Create the branch fix/it in a new worktree, choosing where",
        ])
        #expect(model.results.first?.item.detail == "from main   \(beside(folder, "fix-it"))")
        model.results.first?.item.run()
        try settle(controller)
        #expect(try current(in: beside(folder, "fix-it"), folder) == "fix/it")
        #expect(kept.opened == [beside(folder, "fix-it")])
        #expect(controller.statusText.hasPrefix("Made a worktree for fix/it   "), "\(controller.statusText)")
        #expect(try current(in: folder.root, folder) == "main", "this window's checkout is where it was")

        // A branch there already is, is checked out there, not made.
        model.query = "older"
        #expect(model.results.map(\.item.title) == [
            "Check out older in a new worktree", "Check out older in a new worktree, choosing its folder",
        ])
        #expect(model.results.first?.item.detail == beside(folder, "older"))
        model.results.first?.item.run()
        try settle(controller)
        #expect(try current(in: beside(folder, "older"), folder) == "older")
        #expect(kept.opened == [beside(folder, "fix-it"), beside(folder, "older")])

        // What git refuses is said, and nothing is opened: main is
        // checked out here already.
        model.query = "main"
        model.results.first?.item.run()
        try settle(controller)
        #expect(!exists(beside(folder, "main")))
        #expect(kept.opened.count == 2)
        #expect(controller.statusText.hasPrefix("'main' is already "), "git's reason is said: \(controller.statusText)")
    }

    @Test("A new worktree's branch is made where this window's checkout is")
    func newFromHere() throws {
        let (controller, folder) = try window(on: "side") { folder in
            try add(folder, "side")
            try Data("on the side\n".utf8).write(to: URL(fileURLWithPath: beside(folder, "side") + "/a.txt"))
            try folder.git("commit", "-q", "-a", "-m", "on the side", in: beside(folder, "side"))
        }
        controller.newWorktree(nil)
        try settle(controller)
        let model = try #require(controller.gitNaming)
        controller.dismissPalette()
        model.query = "further"
        #expect(model.results.first?.item.detail == "from side   \(beside(folder, "further"))", "beside the repository, not beside this worktree")
        model.results.first?.item.run()
        try settle(controller)
        let there = try folder.git("rev-parse", "HEAD", in: beside(folder, "further"))
        #expect(there == (try folder.git("rev-parse", "side")), "from the side, not from main")
    }

    @Test("New Worktree can start its branch elsewhere, and put its folder where it is told to")
    func newChoosingWhere() throws {
        let (controller, folder) = try window { folder in
            try folder.git("branch", "older")
            try folder.git("branch", "kept")
            try folder.write("a.txt", "a, newer\n")
            try folder.commit("newer")
        }
        var suggested: [String] = []
        var answer: String? = folder.top.appendingPathComponent("elsewhere/wt").path
        controller.chooseFolder = { place in
            suggested.append(place)
            return answer
        }
        controller.newWorktree(nil)
        try settle(controller)
        let model = try #require(controller.gitNaming)
        controller.dismissPalette()
        model.query = "from-older"
        let choosing = try #require(model.results.last?.item)
        #expect(choosing.detail == "where it starts, and its folder")
        let starts = try choices(controller) { _ in choosing.run() }
        #expect(kept.showedAList)
        #expect(starts.map(\.title) == ["Where this checkout is", "kept", "older"])
        #expect(starts.first?.detail == "main")
        try #require(starts.count == 3)
        let places = try choices(controller) { _ in starts[2].run() }
        #expect(kept.showedAList)
        #expect(places.map(\.title) == ["Beside the repository", "Somewhere else..."])
        #expect(places.map(\.detail) == [beside(folder, "from-older"), "choose a folder"])
        try #require(places.count == 2)
        places[1].run()
        try settle(controller)
        let made = folder.top.appendingPathComponent("elsewhere/wt").path
        #expect(suggested == [beside(folder, "from-older")], "the folder it would have gone in is offered first")
        #expect(try current(in: made, folder) == "from-older")
        #expect(try folder.git("rev-parse", "HEAD", in: made) == (try folder.git("rev-parse", "older")), "from older, not main")
        #expect(kept.opened == [made])
        #expect(controller.statusText.hasPrefix("Made a worktree for from-older   "), "\(controller.statusText)")

        // Where this checkout is, beside the repository: as the first row.
        model.query = "here"
        let here = try choices(controller) { _ in model.results.last?.item.run() }
        let besideIt = try choices(controller) { _ in here.first?.run() }
        besideIt.first?.run()
        try settle(controller)
        #expect(try folder.git("rev-parse", "HEAD", in: beside(folder, "here")) == (try folder.git("rev-parse", "main")))

        // A branch there is already: only its folder is asked for.
        model.query = "kept"
        let keptPlaces = try choices(controller) { _ in model.results.last?.item.run() }
        #expect(keptPlaces.map(\.title) == ["Beside the repository", "Somewhere else..."])
        // No folder chosen: nothing is made.
        answer = nil
        keptPlaces.last?.run()
        try settle(controller)
        #expect(try folder.git("worktree", "list").split(separator: "\n").count == 3, "nothing more is made")
        #expect(kept.opened.count == 2)
    }

    // MARK: Removing, locking

    @Test("Remove Worktree lists the others; one with work that would be lost is asked about first")
    func removing() throws {
        let (controller, folder) = try window { folder in
            try add(folder, "clean")
            try add(folder, "dirty")
            try Data("work\n".utf8).write(to: URL(fileURLWithPath: beside(folder, "dirty") + "/a.txt"))
        }
        let listed = try choices(controller) { $0.removeWorktree(nil) }
        #expect(listed.map(\.title) == ["repo-clean", "repo-dirty"], "not the one this window is on")
        #expect(listed.map(\.detail) == ["clean   first", "dirty, 1 changed   first"])
        try #require(listed.count == 2)
        listed[0].run()
        try settle(controller)
        #expect(folder.questions.isEmpty, "nothing would be lost: nothing is asked")
        #expect(!exists(beside(folder, "clean")))
        #expect(controller.statusText.hasPrefix("Removed the worktree repo-clean   "), "\(controller.statusText)")
        #expect(try folder.git("branch", "--list", "clean").contains("clean"), "its branch is kept")

        folder.agree = false
        listed[1].run()
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Remove the worktree at \(beside(folder, "dirty"))?"])
        #expect(exists(beside(folder, "dirty") + "/a.txt"), "refused: it is still there")
        folder.agree = true
        listed[1].run()
        try settle(controller)
        #expect(!exists(beside(folder, "dirty")))

        #expect(try choices(controller) { $0.removeWorktree(nil) }.isEmpty)
        #expect(controller.statusText.hasPrefix("There is no other worktree to remove   "), "\(controller.statusText)")
        #expect(!kept.showedAList, "an empty list is not put up")
    }

    @Test("Lock Worktree and Unlock Worktree list the worktrees that can be; a locked one is asked about before it is removed")
    func locking() throws {
        let (controller, folder) = try window { folder in
            try add(folder, "side")
        }
        func isLocked() throws -> Bool {
            try folder.git("worktree", "list", "--porcelain").contains("\nlocked")
        }
        #expect(try choices(controller) { $0.unlockWorktree(nil) }.isEmpty)
        #expect(controller.statusText.hasPrefix("No worktree is locked   "), "\(controller.statusText)")
        let toLock = try choices(controller) { $0.lockWorktree(nil) }
        #expect(toLock.map(\.title) == ["repo-side"], "the repository's own folder cannot be locked")
        try #require(toLock.count == 1)
        // Choosing one asks why; nothing need be said.
        controller.gitNaming = nil
        toLock[0].run()
        try settle(controller)
        #expect(controller.isShowingPalette, "the question is put")
        controller.dismissPalette()
        let why = try #require(controller.gitNaming)
        #expect(why.results.map(\.item.title) == ["Lock repo-side"])
        #expect(why.results.map(\.item.detail) == ["with no reason given"])
        why.query = " on a stick "
        #expect(why.results.map(\.item.title) == ["Lock repo-side, saying \"on a stick\""])
        why.results.first?.item.run()
        try settle(controller)
        #expect(try isLocked())
        #expect(try folder.git("worktree", "list", "--porcelain").contains("\nlocked on a stick"), "the reason is kept")
        #expect(controller.statusText.hasPrefix("Locked repo-side   "), "\(controller.statusText)")
        #expect(try choices(controller) { $0.lockWorktree(nil) }.isEmpty, "it is locked already")
        #expect(controller.statusText.hasPrefix("There is no worktree to lock   "), "\(controller.statusText)")

        // A locked one is asked about first, with why it was locked,
        // and is left alone when the answer is no.
        folder.agree = false
        try choices(controller) { $0.removeWorktree(nil) }.first?.run()
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Remove the worktree at \(beside(folder, "side"))?"])
        #expect(folder.questions.first?.detail.hasPrefix("It is locked: on a stick.") == true)
        #expect(exists(beside(folder, "side")), "refused: it is still there")
        #expect(try isLocked())
        folder.agree = true

        let toUnlock = try choices(controller) { $0.unlockWorktree(nil) }
        #expect(toUnlock.map(\.title) == ["repo-side"])
        #expect(toUnlock.map(\.detail) == ["side, locked: on a stick   first"])
        try #require(toUnlock.count == 1)
        toUnlock[0].run()
        try settle(controller)
        #expect(!(try isLocked()))
        #expect(controller.statusText.hasPrefix("Unlocked repo-side   "), "\(controller.statusText)")
    }

    // MARK: A worktree that is removed

    @Test("A window on a worktree that is removed closes, as soon as its folder is seen to be gone")
    func removedUnderAWindow() async throws {
        let (controller, folder) = try window(on: "side") { folder in
            try add(folder, "side")
        }
        var closed = false
        controller.onClose = { _ in closed = true }
        // In a terminal, or from another window: only the folder going
        // tells this one.
        try folder.git("worktree", "remove", beside(folder, "side"))
        let deadline = Date().addingTimeInterval(60)
        while !closed, Date() < deadline {
            try await Task.sleep(for: .milliseconds(100))
        }
        #expect(closed, "a window to a worktree, and the worktree is gone")
    }

    @Test("One with unsaved text stays open and says its folder is gone, so that nothing typed is lost")
    func removedUnderAWindowWithUnsavedText() throws {
        let (controller, folder) = try window(on: "side") { folder in
            try add(folder, "side")
        }
        var closed = false
        controller.onClose = { _ in closed = true }
        controller.openFile("a.txt")
        controller.editor.insertText("typed ", replacementRange: NSRange(location: NSNotFound, length: 0))
        try folder.git("worktree", "remove", "--force", beside(folder, "side"))
        controller.reloadFolder()
        #expect(!closed)
        #expect(
            controller.statusText.hasPrefix("This worktree's folder is gone: save what is open somewhere else   "),
            "\(controller.statusText)"
        )
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 100)) == "typed a\n")
        // Saved elsewhere, it closes the next time it looks.
        _ = try controller.editorDocument.save(to: folder.top.appendingPathComponent("kept.txt").path)
        controller.reloadFolder()
        #expect(closed)
    }

    // MARK: Without a repository

    @Test("These are on in a repository, and off in a folder that is in none")
    func off() throws {
        let actions = [
            #selector(EditorWindowController.showWorktrees(_:)), #selector(EditorWindowController.newWorktree(_:)),
            #selector(EditorWindowController.removeWorktree(_:)), #selector(EditorWindowController.lockWorktree(_:)),
            #selector(EditorWindowController.unlockWorktree(_:)), #selector(EditorWindowController.pruneWorktrees(_:)),
        ]
        let (inOne, _) = try window()
        for action in actions {
            #expect(inOne.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")), "\(action)")
        }
        let folder = try RepoFolder(repository: false)
        kept.folders.append(folder)
        let controller = try folder.window()
        try settle(controller)
        for action in actions {
            #expect(!controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")), "\(action)")
        }
        controller.newWorktree(nil)
        try settle(controller)
        #expect(!controller.isShowingPalette)
    }
}
