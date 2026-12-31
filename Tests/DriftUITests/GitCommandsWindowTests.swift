import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The rest of what git does, from a window: branches, stashes, a
/// remote, and what has been. Each command that has choices asks git
/// for them and lists them; choosing one does it, and what cannot be
/// undone is asked about first.
@MainActor
@Suite("Git commands in a window")
struct GitCommandsWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
        /// Whether the last command asked for its choices put up a
        /// list of them.
        var showedAList = false
    }

    private let kept = Kept()

    private func window(_ prepare: (RepoFolder) throws -> Void = { _ in }) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder()
        try prepare(folder)
        kept.folders.append(folder)
        let controller = try folder.window()
        try settle(controller)
        return (controller, folder)
    }

    /// Waits until git has answered everything the window has asked,
    /// and whatever those answers made it ask.
    private func settle(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while let asked = controller.gitAsked.first, Date() < deadline {
            try controller.git.wait(for: asked, timeout: 30)
        }
        #expect(controller.gitAsked.isEmpty, "git never answered")
    }

    /// Runs a command that lists choices, and gives back what it
    /// listed, having put the list away.
    private func choices(_ controller: EditorWindowController, _ command: (EditorWindowController) -> Void) throws -> [PaletteItem] {
        controller.gitChoices = []
        command(controller)
        try settle(controller)
        kept.showedAList = controller.isShowingPalette
        if controller.isShowingPalette { controller.dismissPalette() }
        return controller.gitChoices
    }

    private func current(_ folder: RepoFolder) throws -> String {
        try folder.git("branch", "--show-current").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// A bare repository beside the fixture's, which it follows.
    @discardableResult
    private func origin(_ folder: RepoFolder) throws -> String {
        let origin = folder.top.appendingPathComponent("origin.git").path
        try folder.git("init", "-q", "--bare", "-b", "main", origin)
        try folder.git("remote", "add", "origin", origin)
        try folder.git("push", "-q", "-u", "origin", "main")
        return origin
    }

    /// Someone else pushes a commit that writes `text` to `file`, on
    /// `branch`.
    private func someoneElsePushes(_ folder: RepoFolder, _ file: String, _ text: String, on branch: String = "main") throws {
        let origin = folder.top.appendingPathComponent("origin.git").path
        let other = folder.top.appendingPathComponent("other").path
        if !FileManager.default.fileExists(atPath: other) {
            try folder.git("clone", "-q", origin, other, in: folder.top.path)
        }
        if branch != "main" { try folder.git("switch", "-q", "-c", branch, in: other) }
        try Data(text.utf8).write(to: URL(fileURLWithPath: other + "/" + file))
        try folder.git("add", "-A", in: other)
        try folder.git("commit", "-q", "-m", "theirs", in: other)
        try folder.git("push", "-q", "-u", "origin", branch, in: other)
    }

    private func remoteMain(_ folder: RepoFolder) throws -> String {
        try folder.git("rev-parse", "main", in: folder.top.appendingPathComponent("origin.git").path)
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    // MARK: Branches

    @Test("Switch Branch lists the other branches; choosing one checks it out, and the files it changes are read again")
    func switching() throws {
        let (controller, folder) = try window { folder in
            try folder.git("switch", "-q", "-c", "topic")
            try folder.write("a.txt", "a, on topic\n")
            try folder.commit("change a on topic")
            try folder.git("switch", "-q", "main")
            try folder.git("branch", "older")
        }
        controller.openFile("a.txt")
        try settle(controller)
        for action in [#selector(EditorWindowController.switchBranch(_:)), #selector(EditorWindowController.showLog(_:))] {
            #expect(controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")), "a repository: \(action) is on")
        }
        let listed = try choices(controller) { $0.switchBranch(nil) }
        #expect(listed.map(\.title) == ["older", "topic"], "not the one that is checked out")
        #expect(kept.showedAList)
        #expect(listed[1].detail == "change a on topic")
        listed[1].run()
        try settle(controller)
        #expect(try current(folder) == "topic")
        #expect(controller.statusText.hasPrefix("Switched to topic   "), "\(controller.statusText)")
        #expect(controller.statusText.hasSuffix("   topic"), "\(controller.statusText)")
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 1000)) == "a, on topic\n")
    }

    @Test("A switch that would lose changes is refused, and git's reason is said")
    func switchingRefused() throws {
        let (controller, folder) = try window { folder in
            try folder.git("switch", "-q", "-c", "topic")
            try folder.write("a.txt", "a, on topic\n")
            try folder.commit("change a on topic")
            try folder.git("switch", "-q", "main")
            try folder.write("a.txt", "a, not committed\n")
        }
        let listed = try choices(controller) { $0.switchBranch(nil) }
        try #require(listed.count == 1)
        listed[0].run()
        try settle(controller)
        #expect(try current(folder) == "main")
        #expect(
            controller.statusText.hasPrefix("Your local changes to the following files would be overwritten by checkout:"),
            "\(controller.statusText)"
        )
    }

    @Test("A remote's branch is listed as one, and choosing it makes a branch here that follows it")
    func switchingToARemoteBranch() throws {
        let (controller, folder) = try window { folder in
            try origin(folder)
            try someoneElsePushes(folder, "theirs.txt", "theirs\n", on: "their/idea")
            try folder.git("fetch", "-q")
        }
        let listed = try choices(controller) { $0.switchBranch(nil) }
        #expect(listed.map(\.title) == ["origin/main", "origin/their/idea"])
        #expect(listed.map(\.detail) == ["remote   first", "remote   theirs"])
        listed[1].run()
        try settle(controller)
        #expect(try current(folder) == "their/idea", "the branch's name is what follows the remote's")
        #expect(controller.gitStatus?.head.upstream == "origin/their/idea")
        #expect(controller.statusText.hasPrefix("Switched to their/idea   "), "\(controller.statusText)")
    }

    @Test("A branch of a remote whose own name has a / in it is checked out by the branch's name alone")
    func switchingToABranchOfARemoteWithASlashInItsName() throws {
        let (controller, folder) = try window { folder in
            let bare = folder.top.appendingPathComponent("team-origin.git").path
            try folder.git("init", "-q", "--bare", "-b", "main", bare)
            try folder.git("remote", "add", "team/origin", bare)
            try folder.git("push", "-q", "team/origin", "main:idea")
        }
        let listed = try choices(controller) { $0.switchBranch(nil) }
        #expect(listed.map(\.title) == ["team/origin/idea"])
        try #require(listed.count == 1)
        listed[0].run()
        try settle(controller)
        #expect(try current(folder) == "idea", "the remote is team/origin, not team")
        #expect(controller.gitStatus?.head.upstream == "team/origin/idea")
        #expect(controller.statusText.hasPrefix("Switched to idea   "), "\(controller.statusText)")
    }

    @Test("New Branch asks for a name, makes the branch where the checkout is, and checks it out")
    func newBranch() throws {
        let (controller, folder) = try window()
        let model = try #require(controller.newBranchModel())
        #expect(model.results.isEmpty, "nothing typed, nothing to make")
        model.query = "  "
        #expect(model.results.isEmpty)
        model.query = "fix/the-thing"
        #expect(model.results.map(\.item.title) == [
            "Create the branch fix/the-thing", "Create the branch fix/the-thing from another start",
        ])
        #expect(model.results.first?.item.detail == "from main")
        model.results.first?.item.run()
        try settle(controller)
        #expect(try current(folder) == "fix/the-thing")
        #expect(controller.statusText.hasPrefix("On a new branch, fix/the-thing   "), "\(controller.statusText)")
        // A name git will not have is git's to refuse, in its words.
        let again = try #require(controller.newBranchModel())
        again.query = "two words"
        again.results.first?.item.run()
        try settle(controller)
        #expect(try current(folder) == "fix/the-thing")
        #expect(controller.statusText.contains("is not a valid branch name"), "\(controller.statusText)")
        // The command puts the question up.
        controller.newBranch(nil)
        #expect(controller.isShowingPalette)
        controller.dismissPalette()
        // With no branch checked out, the new one is made of the commit.
        try folder.git("switch", "-q", "--detach")
        controller.refreshGit()
        try settle(controller)
        let detached = try #require(controller.newBranchModel())
        detached.query = "from-here"
        #expect(detached.results.first?.item.detail == "from \(try folder.head().prefix(7))")
    }

    @Test("New Branch can start the branch somewhere other than the checkout: a branch here or on a remote")
    func newBranchFromAnotherStart() throws {
        let (controller, folder) = try window { folder in
            try folder.git("branch", "older")
            try folder.write("a.txt", "a, newer\n")
            try folder.commit("newer")
            try origin(folder)
            try someoneElsePushes(folder, "theirs.txt", "theirs\n", on: "idea")
            try folder.git("fetch", "-q")
        }
        let model = try #require(controller.newBranchModel())
        model.query = "from-older"
        let other = try #require(model.results.last?.item)
        #expect(other.detail == "choose where it starts")
        let starts = try choices(controller) { _ in other.run() }
        #expect(kept.showedAList)
        #expect(starts.map(\.title) == ["older", "origin/idea", "origin/main"], "every branch but the one checked out")
        try #require(starts.count == 3)
        starts[0].run()
        try settle(controller)
        #expect(try current(folder) == "from-older")
        #expect(try folder.git("rev-parse", "from-older") == (try folder.git("rev-parse", "older")))
        #expect(controller.statusText.hasPrefix("On a new branch, from-older, from older   "), "\(controller.statusText)")
        // From a remote's branch.
        let again = try #require(controller.newBranchModel())
        again.query = "their-idea"
        let theirs = try choices(controller) { _ in again.results.last?.item.run() }
        theirs.first { $0.title == "origin/idea" }?.run()
        try settle(controller)
        #expect(try current(folder) == "their-idea")
        #expect(try folder.read("theirs.txt") == "theirs\n")
    }

    @Test("Rename Branch lists the branches here; choosing one asks for its new name")
    func renamingABranch() throws {
        let (controller, folder) = try window { folder in
            try folder.git("branch", "older")
        }
        #expect(controller.validateMenuItem(NSMenuItem(title: "", action: #selector(EditorWindowController.renameBranch(_:)), keyEquivalent: "")))
        let listed = try choices(controller) { $0.renameBranch(nil) }
        #expect(kept.showedAList)
        #expect(listed.map(\.title) == ["main", "older"], "the one checked out too")
        try #require(listed.count == 2)
        let renamed = try asked(controller, " newer ") { _ in listed[1].run() }
        #expect(kept.showedAList, "the question is put")
        #expect(renamed.map(\.title) == ["Rename older to newer"])
        renamed.first?.run()
        try settle(controller)
        let branches = try folder.git("branch", "--list", "--format=%(refname:short)")
        #expect(branches == "main\nnewer\n")
        #expect(controller.statusText.hasPrefix("Renamed older to newer   "), "\(controller.statusText)")
        // Nothing typed, nothing to do.
        #expect(try asked(controller, "  ") { _ in listed[0].run() }.isEmpty)
        // The branch checked out, renamed, is still checked out.
        try asked(controller, "trunk") { _ in listed[0].run() }.first?.run()
        try settle(controller)
        #expect(try current(folder) == "trunk")
        #expect(controller.statusText.hasSuffix("   trunk"), "\(controller.statusText)")
        // A name there is already is git's to refuse.
        let now = try choices(controller) { $0.renameBranch(nil) }
        #expect(now.map(\.title) == ["newer", "trunk"])
        try asked(controller, "newer") { _ in now.last?.run() }.first?.run()
        try settle(controller)
        #expect(controller.statusText.contains("already exists"), "\(controller.statusText)")
    }

    @Test("Delete Branch lists the branches that are not checked out, and asks first if commits would be lost")
    func deletingABranch() throws {
        let (controller, folder) = try window { folder in
            try folder.git("branch", "merged")
            try folder.git("switch", "-q", "-c", "side")
            try folder.write("a.txt", "a, on the side\n")
            try folder.commit("on the side")
            try folder.git("switch", "-q", "main")
        }
        let listed = try choices(controller) { $0.deleteBranch(nil) }
        #expect(listed.map(\.title) == ["merged", "side"])
        listed[0].run()
        try settle(controller)
        #expect(folder.questions.isEmpty, "nothing would be lost: nothing is asked")
        #expect(!(try folder.git("branch", "--list").contains("merged")))
        #expect(controller.statusText.hasPrefix("Deleted the branch merged   "), "\(controller.statusText)")
        folder.agree = false
        listed[1].run()
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Delete the branch side?"])
        #expect(try folder.git("branch", "--list").contains("side"), "refused: it is still there")
        folder.agree = true
        listed[1].run()
        try settle(controller)
        #expect(!(try folder.git("branch", "--list").contains("side")))
    }

    // MARK: Stashes

    /// Runs a command that asks for some words, and gives back what
    /// it would do with `typed`, having put the question away.
    private func asked(
        _ controller: EditorWindowController, _ typed: String, _ command: (EditorWindowController) -> Void
    ) throws -> [PaletteItem] {
        controller.gitNaming = nil
        command(controller)
        try settle(controller)
        kept.showedAList = controller.isShowingPalette
        if controller.isShowingPalette { controller.dismissPalette() }
        let model = try #require(controller.gitNaming, "no question was put")
        model.query = typed
        return model.results.map(\.item)
    }

    @Test("Stash Changes asks what to call what it puts away, and says so; with nothing changed it says that")
    func stashing() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "a, changed\n")
            try folder.write("new.txt", "new\n")
        }
        let named = try asked(controller, " half an idea ") { $0.stashChanges(nil) }
        #expect(kept.showedAList, "the question is put")
        #expect(named.map(\.title) == ["Stash what has changed, as \"half an idea\""])
        named.first?.run()
        try settle(controller)
        #expect(try folder.read("a.txt") == "a\n")
        #expect(FileManager.default.fileExists(atPath: folder.path("new.txt")), "a file git does not know is left")
        #expect(try folder.git("stash", "list", "--format=%gs") == "On main: half an idea\n")
        #expect(controller.statusText.hasPrefix("Stashed what had changed   "), "\(controller.statusText)")
        // With nothing typed, git's own words are used.
        try folder.write("b.txt", "b, changed\n")
        let unnamed = try asked(controller, "") { $0.stashChanges(nil) }
        #expect(unnamed.map(\.title) == ["Stash what has changed"])
        #expect(unnamed.map(\.detail) == ["in git's own words: WIP on main"])
        unnamed.first?.run()
        try settle(controller)
        #expect(try folder.git("stash", "list", "--format=%gs").hasPrefix("WIP on main: "))
        let nothing = try asked(controller, "") { $0.stashChanges(nil) }
        nothing.first?.run()
        try settle(controller)
        #expect(controller.statusText.hasPrefix("There is nothing to stash   "), "\(controller.statusText)")
        // New files too, when asked.
        let everything = try asked(controller, "the new file") { $0.stashEverything(nil) }
        #expect(everything.map(\.title) == ["Stash what has changed and the new files, as \"the new file\""])
        everything.first?.run()
        try settle(controller)
        #expect(!FileManager.default.fileExists(atPath: folder.path("new.txt")))
        #expect(try folder.git("stash", "list").split(separator: "\n").count == 3)
        let listed = try choices(controller) { $0.applyStash(nil) }
        // git's own words name the commit the checkout was at.
        let commit = try folder.head().prefix(7)
        #expect(listed.map(\.title) == ["On main: the new file", "WIP on main: \(commit) first", "On main: half an idea"])
        #expect(listed.first?.detail == "stash@{0}   1 file: new.txt", "a file git did not know is one it holds")
    }

    @Test("Pop Stash and Apply Stash list what is put away; choosing brings it back")
    func bringingBack() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "the older idea\n")
            try folder.git("stash", "push", "-q", "-m", "older")
            try folder.write("b.txt", "the newer idea\n")
            try folder.git("stash", "push", "-q", "-m", "newer")
        }
        let listed = try choices(controller) { $0.applyStash(nil) }
        #expect(listed.map(\.title) == ["On main: newer", "On main: older"])
        #expect(listed.map(\.detail) == ["stash@{0}   1 file: b.txt", "stash@{1}   1 file: a.txt"], "each says what it holds")
        listed[1].run()
        try settle(controller)
        #expect(try folder.read("a.txt") == "the older idea\n")
        #expect(try folder.git("stash", "list").split(separator: "\n").count == 2, "applied, and kept")
        #expect(controller.statusText.hasPrefix("Brought back stash@{1}, and kept it   "), "\(controller.statusText)")
        try folder.git("checkout", "-q", "--", "a.txt")
        let popped = try choices(controller) { $0.popStash(nil) }
        popped[0].run()
        try settle(controller)
        #expect(try folder.read("b.txt") == "the newer idea\n")
        #expect(try folder.git("stash", "list").split(separator: "\n").count == 1)
        #expect(controller.statusText.hasPrefix("Brought back stash@{0}   "), "\(controller.statusText)")
    }

    @Test("Drop Stash asks first; and with nothing put away, each of these says so")
    func droppingAStash() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "an idea\n")
            try folder.git("stash", "push", "-q", "-m", "an idea")
        }
        let listed = try choices(controller) { $0.dropStash(nil) }
        folder.agree = false
        listed[0].run()
        try settle(controller)
        #expect(folder.questions.count == 1)
        #expect(folder.questions.first?.message.hasPrefix("Drop stash@{0}") == true)
        #expect(try folder.git("stash", "list") != "", "refused: it is still there")
        folder.agree = true
        listed[0].run()
        try settle(controller)
        #expect(try folder.git("stash", "list") == "")
        #expect(controller.statusText.hasPrefix("Dropped stash@{0}   "), "\(controller.statusText)")
        #expect(try choices(controller) { $0.popStash(nil) }.isEmpty)
        #expect(controller.statusText.hasPrefix("Nothing is stashed   "), "\(controller.statusText)")
        #expect(!kept.showedAList, "an empty list is not put up")
    }

    // MARK: A remote

    @Test("Fetch, Pull, and Push reach the remote, and say when they have")
    func remote() throws {
        let (controller, folder) = try window { folder in
            try origin(folder)
            try someoneElsePushes(folder, "theirs.txt", "theirs\n")
        }
        controller.fetch(nil)
        try settle(controller)
        #expect(controller.statusText.hasPrefix("Fetched   "), "\(controller.statusText)")
        #expect(controller.statusText.hasSuffix("   main, 1 behind"), "\(controller.statusText)")
        controller.pull(nil)
        try settle(controller)
        #expect(try folder.read("theirs.txt") == "theirs\n")
        #expect(controller.statusText.hasPrefix("Pulled   "), "\(controller.statusText)")
        try folder.write("a.txt", "a, mine\n")
        try folder.commit("mine")
        controller.push(nil)
        try settle(controller)
        #expect(try remoteMain(folder) == (try folder.head()))
        #expect(controller.statusText.hasPrefix("Pushed main   "), "\(controller.statusText)")
    }

    @Test("While a fetch, a pull, or a push runs the status line says so, through typing, until it is done or refused")
    func remoteRunning() throws {
        let (controller, folder) = try window { folder in
            try origin(folder)
            try someoneElsePushes(folder, "theirs.txt", "theirs\n")
        }
        controller.openFile("a.txt")
        try settle(controller)
        controller.fetch(nil)
        #expect(controller.statusText.hasPrefix("Fetching...   "), "\(controller.statusText)")
        // Typing takes away what was said, not what is running.
        controller.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(controller.statusText.hasPrefix("Fetching...   "), "\(controller.statusText)")
        try settle(controller)
        #expect(controller.statusText.hasPrefix("Fetched   "), "\(controller.statusText)")
        #expect(!controller.statusText.contains("Fetching"), "\(controller.statusText)")
        controller.pull(nil)
        #expect(controller.statusText.hasPrefix("Pulling...   "), "\(controller.statusText)")
        try settle(controller)
        #expect(controller.statusText.hasPrefix("Pulled   "), "\(controller.statusText)")
        try folder.write("b.txt", "b, mine\n")
        try folder.commit("mine")
        controller.push(nil)
        #expect(controller.statusText.hasPrefix("Pushing main...   "), "\(controller.statusText)")
        try settle(controller)
        #expect(controller.statusText.hasPrefix("Pushed main   "), "\(controller.statusText)")
        // Refused: what git said is said, and nothing runs.
        try folder.git("remote", "remove", "origin")
        controller.pull(nil)
        #expect(controller.statusText.hasPrefix("Pulling...   "), "\(controller.statusText)")
        try settle(controller)
        #expect(!controller.statusText.contains("Pulling..."), "\(controller.statusText)")
        #expect(!controller.statusText.hasPrefix("Pulled"), "\(controller.statusText)")
    }

    @Test("A branch that follows nothing is pushed to one of its name, which it then follows")
    func pushingANewBranch() throws {
        let (controller, _) = try window { folder in
            try origin(folder)
            try folder.git("switch", "-q", "-c", "topic")
            try folder.write("a.txt", "a, on topic\n")
            try folder.commit("on topic")
        }
        #expect(controller.gitStatus?.head.upstream == nil)
        controller.push(nil)
        try settle(controller)
        #expect(controller.gitStatus?.head.upstream == "origin/topic")
        #expect(controller.statusText.hasPrefix("Pushed topic   "), "\(controller.statusText)")
    }

    @Test("A branch that follows one of another name is not pushed to a new one of its own: git refuses, and says why")
    func pushingWhereNamesDiffer() throws {
        let (controller, folder) = try window { folder in
            try origin(folder)
            try folder.git("switch", "-q", "-c", "topic", "--track", "origin/main")
            try folder.write("a.txt", "a, on topic\n")
            try folder.commit("on topic")
        }
        #expect(controller.gitStatus?.head.upstream == "origin/main")
        controller.push(nil)
        try settle(controller)
        #expect(!(try folder.git("branch", "-r").contains("origin/topic")), "no branch was made on the remote")
        #expect(controller.gitStatus?.head.upstream == "origin/main")
        #expect(
            controller.statusText.hasPrefix("The upstream branch of your current branch does not match"),
            "\(controller.statusText)"
        )
    }

    @Test("A push that would overwrite is refused; Push, Overwriting asks first, and then does")
    func pushingOver() throws {
        let (controller, folder) = try window { folder in
            try origin(folder)
            try folder.write("a.txt", "second\n")
            try folder.commit("second")
            try folder.git("push", "-q")
            try folder.write("a.txt", "second, said better\n")
            try folder.git("add", "-A")
            try folder.git("commit", "-q", "--amend", "-m", "second, said better")
        }
        let was = try remoteMain(folder)
        controller.push(nil)
        try settle(controller)
        #expect(try remoteMain(folder) == was)
        #expect(controller.statusText.hasPrefix("failed to push some refs to "), "\(controller.statusText)")
        folder.agree = false
        controller.pushOverwriting(nil)
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Overwrite origin/main with what is here?"])
        #expect(try remoteMain(folder) == was, "refused: nothing is pushed")
        folder.agree = true
        controller.pushOverwriting(nil)
        try settle(controller)
        #expect(try remoteMain(folder) == (try folder.head()))
        #expect(controller.statusText.hasPrefix("Pushed main, overwriting what was there   "), "\(controller.statusText)")
    }

    // MARK: What has been

    @Test("Show Log lists the commits, newest first; Show File History, those that changed the file in front")
    func log() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "a, again\n")
            try folder.commit("change a")
            try folder.write("b.txt", "b, again\n")
            try folder.commit("change b")
        }
        let head = try folder.head()
        controller.showLog(nil)
        try settle(controller)
        let log = try #require(controller.gitViews.logView)
        #expect(log.log.commits.map(\.subject) == ["change b", "change a", "first"])
        #expect(log.log.commits[0].id == head)
        #expect(log.log.commits[0].refs == ["HEAD -> main"])
        #expect(log.log.commits[2].refs.isEmpty)
        log.choose(1)
        try settle(controller)
        let browser = try #require(controller.gitViews.history?.browser)
        #expect(browser.author.stringValue == "Ada  ·  \(Git.day(1_767_323_045))")
        #expect(browser.message.string == "change a")
        controller.openFile("a.txt")
        try settle(controller)
        controller.showFileHistory(nil)
        try settle(controller)
        #expect(controller.gitViews.logView?.log.commits.map(\.subject) == ["change a", "first"])
        #expect(controller.gitViews.logView?.showsGraph == false)
    }

    @Test("Blame Line says who last changed the line the caret is on, or that nobody has committed it")
    func blame() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "a\nsecond line\n")
            try folder.commit("add a line")
        }
        let head = try folder.head()
        controller.openFile("a.txt")
        try settle(controller)
        controller.goTo(TextPosition(line: 1, column: 0))
        controller.blameLine(nil)
        try settle(controller)
        #expect(
            controller.statusText.hasPrefix("\(head.prefix(7)) Ada, \(Git.day(1_767_323_045)): add a line   "),
            "\(controller.statusText)"
        )
        // A line typed and not saved is in no commit.
        controller.editor.insertText("typed\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.goTo(TextPosition(line: 1, column: 0))
        controller.blameLine(nil)
        try settle(controller)
        #expect(controller.statusText.hasPrefix("This line is in no commit yet   "), "\(controller.statusText)")
    }

    @Test("Something long said keeps its start in the status line, however narrow the window")
    func longThingsSaid() throws {
        let (controller, _) = try window()
        let said = "0123456 Ada Lovelace, 2026-01-02: " + String(repeating: "a long first line of a commit ", count: 8)
        controller.say(said)
        #expect(controller.statusText.hasPrefix(said + "   "), "what the window has to say is all of it")
        #expect(controller.statusText.hasSuffix("   main"))
        // The window is 1000 wide, and its line some 150 characters.
        let shown = controller.statusShown
        #expect(shown.hasPrefix("0123456 Ada Lovelace, 2026-01-02: a long first line"), "\(shown)")
        #expect(shown.contains("\u{2026}   Ln 1, Col 1   "), "cut at the end of what was said: \(shown)")
        #expect(shown.hasSuffix("   main"), "\(shown)")
        #expect(shown.count < controller.statusText.count)
        // Narrower, less of it; wider, more: it is fitted again.
        controller.window?.setContentSize(NSSize(width: 600, height: 500))
        controller.window?.layoutIfNeeded()
        let narrow = controller.statusShown
        #expect(narrow.count < shown.count, "\(narrow)")
        #expect(narrow.hasPrefix("0123456 Ada Lovelace"), "\(narrow)")
        #expect(narrow.hasSuffix("   main"), "\(narrow)")
        controller.window?.setContentSize(NSSize(width: 3000, height: 500))
        controller.window?.layoutIfNeeded()
        #expect(controller.statusShown == controller.statusText, "room for all of it")
        // Something short is as it was.
        controller.window?.setContentSize(NSSize(width: 1000, height: 500))
        controller.window?.layoutIfNeeded()
        controller.say("Fetched")
        #expect(controller.statusShown == controller.statusText)
    }

    @Test("Show Reflog lists where the checkout has been")
    func reflog() throws {
        let (controller, folder) = try window { folder in
            try folder.git("switch", "-q", "-c", "side")
        }
        controller.showReflog(nil)
        try settle(controller)
        #expect(!controller.isShowingPalette)
        let views = controller.gitViews
        let log = try #require(views.logView)
        let head = try folder.head()
        #expect(log.window === controller.window)
        #expect(log.rowCount == 2)
        #expect(log.log.commits[0].subject == "checkout: moving from main to side")
        #expect(log.log.commits.map(\.id) == [head, head])
        #expect(log.log.commits.map(\.refs) == [["HEAD@{0}"], ["HEAD@{1}"]])
        #expect(views.shown?.commit.author == "Ada")
        #expect(views.messageView?.string == "first")
        log.choose(1)
        controller.filterHistory("HEAD@{1}")
        #expect(log.rowCount == 1)
        #expect(log.selectedCommit?.subject.contains("initial") == true)
        #expect(controller.gitAsked.isEmpty)
    }

    // MARK: Nothing to choose from, nothing to act on

    @Test("Where there is nothing to list, each command says so and puts up no list")
    func nothingToList() throws {
        // A repository with no commit in it yet.
        let folder = try RepoFolder(repository: false)
        kept.folders.append(folder)
        try folder.git("init", "-q", "-b", "main")
        let controller = try folder.window()
        try settle(controller)
        #expect(controller.statusText.hasSuffix("   main, no commits yet, 3 changed"), "\(controller.statusText)")
        #expect(try choices(controller) { $0.showLog(nil) }.isEmpty)
        #expect(controller.statusText.hasPrefix("There are no commits yet   "), "\(controller.statusText)")
        #expect(!kept.showedAList, "an empty list is not put up")
        #expect(try choices(controller) { $0.showReflog(nil) }.isEmpty)
        #expect(controller.statusText.hasPrefix("The checkout has not been anywhere yet   "), "\(controller.statusText)")
        #expect(try choices(controller) { $0.switchBranch(nil) }.isEmpty)
        #expect(controller.statusText.hasPrefix("There is no other branch   "), "\(controller.statusText)")
        #expect(try choices(controller) { $0.deleteBranch(nil) }.isEmpty)
        #expect(!kept.showedAList)
    }

    @Test("Delete Branch does not offer a remote's branches")
    func deletingOnlyHere() throws {
        let (controller, _) = try window { folder in
            try origin(folder)
            try folder.git("branch", "here")
        }
        #expect(try choices(controller) { $0.deleteBranch(nil) }.map(\.title) == ["here"])
        #expect(try choices(controller) { $0.switchBranch(nil) }.map(\.title) == ["here", "origin/main"])
    }

    @Test("With no file in front, the commands that are about a file say so")
    func noFile() throws {
        let (controller, _) = try window()
        #expect(try choices(controller) { $0.showFileHistory(nil) }.isEmpty)
        #expect(controller.statusText.hasPrefix("There is no file here to show the history of   "), "\(controller.statusText)")
        controller.blameLine(nil)
        try settle(controller)
        #expect(controller.statusText.hasPrefix("There is no file here to say that of   "), "\(controller.statusText)")
        controller.takeOurSide(nil)
        try settle(controller)
        #expect(controller.statusText.hasPrefix("There is no file here to settle   "), "\(controller.statusText)")
    }

    // MARK: Conflicts

    @Test("Take Their Side and Take Our Side settle a conflict whole, once that has been agreed to")
    func conflicts() throws {
        func stopped(_ folder: RepoFolder) throws {
            try folder.git("switch", "-q", "-c", "side")
            try folder.write("a.txt", "theirs\n")
            try folder.commit("theirs")
            try folder.git("switch", "-q", "main")
            try folder.write("a.txt", "ours\n")
            try folder.commit("ours")
            #expect(throws: RepoFolder.Refused.self) { try folder.git("merge", "-q", "side") }
        }
        let (controller, folder) = try window(stopped)
        #expect(controller.statusText.hasSuffix("   main, 1 conflict, 1 changed"), "\(controller.statusText)")
        let takeTheirs = NSMenuItem(title: "", action: #selector(EditorWindowController.takeTheirSide(_:)), keyEquivalent: "")
        let takeOurs = NSMenuItem(title: "", action: #selector(EditorWindowController.takeOurSide(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(takeTheirs))
        #expect(controller.validateMenuItem(takeOurs))
        controller.openFile("a.txt")
        controller.window?.makeFirstResponder(controller.editor)
        folder.agree = false
        controller.takeTheirSide(nil)
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Take their side of a.txt whole?"])
        #expect(try folder.short() == ["UU a.txt"], "refused: nothing is settled")
        folder.agree = true
        controller.takeTheirSide(nil)
        try settle(controller)
        #expect(try folder.read("a.txt") == "theirs\n")
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 1000)) == "theirs\n")
        #expect(controller.statusText.hasPrefix("Took their side of a.txt   "), "\(controller.statusText)")
        #expect(!controller.validateMenuItem(takeTheirs), "nothing is in conflict any more: there are no sides to take")
        #expect(!controller.validateMenuItem(takeOurs))

        let (ours, mine) = try window(stopped)
        ours.showChanges(nil)
        ours.changesPanel.list.changes.select(0)
        ours.window?.makeFirstResponder(ours.changesPanel.list)
        ours.takeOurSide(nil)
        try settle(ours)
        #expect(try mine.read("a.txt") == "ours\n")
    }

    // MARK: Without a repository

    @Test("In a folder that is in no repository, all of these are off")
    func off() throws {
        let folder = try RepoFolder(repository: false)
        kept.folders.append(folder)
        let controller = try folder.window()
        try settle(controller)
        for action in [
            #selector(EditorWindowController.switchBranch(_:)), #selector(EditorWindowController.newBranch(_:)),
            #selector(EditorWindowController.deleteBranch(_:)), #selector(EditorWindowController.stashChanges(_:)),
            #selector(EditorWindowController.stashEverything(_:)), #selector(EditorWindowController.popStash(_:)),
            #selector(EditorWindowController.applyStash(_:)), #selector(EditorWindowController.dropStash(_:)),
            #selector(EditorWindowController.fetch(_:)), #selector(EditorWindowController.pull(_:)),
            #selector(EditorWindowController.push(_:)), #selector(EditorWindowController.pushOverwriting(_:)),
            #selector(EditorWindowController.showLog(_:)), #selector(EditorWindowController.showFileHistory(_:)),
            #selector(EditorWindowController.blameLine(_:)), #selector(EditorWindowController.showReflog(_:)),
            #selector(EditorWindowController.takeOurSide(_:)), #selector(EditorWindowController.takeTheirSide(_:)),
            #selector(EditorWindowController.renameBranch(_:)),
        ] {
            #expect(!controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")), "\(action)")
        }
        #expect(controller.newBranchModel() == nil)
        controller.newBranch(nil)
        #expect(!controller.isShowingPalette)
    }
}
