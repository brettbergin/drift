import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Tags and submodules from a window: each command that has choices
/// asks git for them and lists them; choosing one does it, and what
/// cannot be undone is asked about first.
@MainActor
@Suite("Git tags and submodules in a window")
struct GitTagsWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
        var sessions: [EngineSession] = []
        var showedAList = false
    }

    private let kept = Kept()

    /// A window on a repository made ready by `prepare`, whose git may
    /// clone from a folder, as a submodule in a test has to.
    private func window(_ prepare: (RepoFolder) throws -> Void = { _ in }) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder()
        try prepare(folder)
        kept.folders.append(folder)
        let session = try EngineSession()
        let allowed = [
            "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "protocol.file.allow", "GIT_CONFIG_VALUE_0": "always",
        ]
        try session.git.configure(environment: folder.environment.merging(allowed) { _, new in new })
        kept.sessions.append(session)
        let controller = try folder.window(in: session)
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

    /// Runs something that asks for some words, and gives back what
    /// it would do with `typed`, having put the question away.
    private func asked(
        _ controller: EditorWindowController, _ typed: String, untyped: Int = 0, _ command: () -> Void
    ) throws -> [PaletteItem] {
        controller.gitNaming = nil
        command()
        try settle(controller)
        kept.showedAList = controller.isShowingPalette
        if controller.isShowingPalette { controller.dismissPalette() }
        let model = try #require(controller.gitNaming, "no question was put")
        #expect(model.results.count == untyped, "with nothing typed")
        model.query = typed
        return model.results.map(\.item)
    }

    private func tagNames(_ folder: RepoFolder, in place: String? = nil) throws -> [String] {
        try folder.git("tag", "--list", in: place).split(separator: "\n").map(String.init)
    }

    /// Makes the tag `name` with something said, as if on `day` of
    /// January 2026: the fixture's own git is always run at one moment.
    private func tag(_ folder: RepoFolder, _ name: String, saying message: String, on day: Int) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = ["git", "tag", "-a", name, "-m", message]
        process.currentDirectoryURL = URL(fileURLWithPath: folder.root)
        var environment = ProcessInfo.processInfo.environment.merging(folder.environment) { _, ours in ours }
        environment["GIT_COMMITTER_DATE"] = "2026-01-\(day < 10 ? "0" : "")\(day)T12:00:00+00:00"
        process.environment = environment
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        try process.run()
        process.waitUntilExit()
        try #require(process.terminationStatus == 0, "git tag -a \(name) failed")
    }

    /// A repository of two commits at `name` beside the fixture's,
    /// added to it at `path` and committed.
    private func library(_ folder: RepoFolder, _ name: String, at path: String) throws {
        let place = folder.top.appendingPathComponent(name).path
        try FileManager.default.createDirectory(atPath: place, withIntermediateDirectories: true)
        try folder.git("init", "-q", "-b", "main", in: place)
        for text in ["one\n", "two\n"] {
            try Data(text.utf8).write(to: URL(fileURLWithPath: place + "/lib.txt"))
            try folder.git("add", "-A", in: place)
            try folder.git("commit", "-q", "-m", String(text.dropLast()), in: place)
        }
        try folder.git("-c", "protocol.file.allow=always", "submodule", "add", "-q", "../\(name)", path)
        try folder.commit("with \(name)")
    }

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    private static let commands: [Selector] = [
        #selector(EditorWindowController.showTags(_:)), #selector(EditorWindowController.newTag(_:)),
        #selector(EditorWindowController.deleteTag(_:)), #selector(EditorWindowController.checkOutTag(_:)),
        #selector(EditorWindowController.pushTag(_:)), #selector(EditorWindowController.showSubmodules(_:)),
        #selector(EditorWindowController.updateSubmodules(_:)), #selector(EditorWindowController.stashSelectedFiles(_:)),
    ]

    // MARK: Tags

    @Test("Show Tags lists the tags newest first, each with its commit, its day, and what it says; choosing one says where it is")
    func listing() throws {
        var first = ""
        let (controller, folder) = try window { folder in
            first = try folder.head()
            try tag(folder, "middle", saying: "The one between", on: 5)
            try tag(folder, "newest", saying: "The last one", on: 9)
            try tag(folder, "oldest", saying: "The first one", on: 3)
        }
        _ = folder
        for action in Self.commands {
            #expect(controller.validateMenuItem(item(action)), "a repository: \(action) is on")
        }
        let listed = try choices(controller) { $0.showTags(nil) }
        #expect(kept.showedAList)
        #expect(listed.map(\.title) == ["newest", "middle", "oldest"])
        try #require(listed.count == 3)
        let detail = try #require(listed.first?.detail)
        #expect(detail.hasPrefix("\(first.prefix(7))   2026-01-"), "\(detail)")
        #expect(detail.hasSuffix("   The last one"), "\(detail)")
        listed[0].run()
        try settle(controller)
        #expect(controller.statusText.hasPrefix("newest is on \(first.prefix(7)), "), "\(controller.statusText)")
    }

    @Test("New Tag asks for a name and makes the tag where the checkout is; its second row asks what the tag is to say")
    func making() throws {
        let (controller, folder) = try window()
        let head = try folder.head()
        var rows = try asked(controller, "  v1.0 ") { controller.newTag(nil) }
        #expect(kept.showedAList, "the command puts the question up")
        #expect(rows.map(\.title) == ["Create the tag v1.0", "Create the tag v1.0, with a message"])
        try #require(rows.count == 2)
        #expect(rows.first?.detail == "at main, \(head.prefix(7))")
        rows[0].run()
        try settle(controller)
        #expect(try tagNames(folder) == ["v1.0"])
        #expect(try folder.git("cat-file", "-t", "v1.0") == "commit\n", "a name and nothing more")
        #expect(try folder.git("rev-parse", "v1.0").trimmingCharacters(in: .whitespacesAndNewlines) == head)
        #expect(controller.statusText.hasPrefix("Made the tag v1.0   "), "\(controller.statusText)")

        // A name that is taken is git's to refuse, in its words.
        rows = try asked(controller, "v1.0") { controller.newTag(nil) }
        rows[0].run()
        try settle(controller)
        #expect(controller.statusText.contains("already exists"), "\(controller.statusText)")

        // With a message: asked for, and the tag is one that says it.
        rows = try asked(controller, "v2.0") { controller.newTag(nil) }
        let saying = try asked(controller, " The second release ") { rows[1].run() }
        #expect(saying.map(\.title) == ["Create the tag v2.0, saying \"The second release\""])
        saying[0].run()
        try settle(controller)
        #expect(try folder.git("cat-file", "-t", "v2.0") == "tag\n")
        #expect(try folder.git("tag", "--list", "--format=%(contents:subject)", "v2.0") == "The second release\n")
        #expect(controller.statusText.hasPrefix("Made the tag v2.0   "), "\(controller.statusText)")
    }

    @Test("Delete Tag lists the tags and asks first; refused, the tag stays")
    func deleting() throws {
        let (controller, folder) = try window { folder in
            try folder.git("tag", "v1.0")
            try folder.git("tag", "v2.0")
        }
        let listed = try choices(controller) { $0.deleteTag(nil) }
        #expect(kept.showedAList)
        #expect(listed.map(\.title) == ["v2.0", "v1.0"])
        try #require(listed.count == 2)
        folder.agree = false
        listed[1].run()
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Delete the tag v1.0?"])
        #expect(try tagNames(folder) == ["v1.0", "v2.0"], "refused: it is still there")
        folder.agree = true
        listed[1].run()
        try settle(controller)
        #expect(try tagNames(folder) == ["v2.0"])
        #expect(controller.statusText.hasPrefix("Deleted the tag v1.0   "), "\(controller.statusText)")
    }

    @Test("Check Out Tag lists the tags; choosing one checks out its commit with no branch, and the files it changes are read again")
    func checkingOut() throws {
        var tagged = ""
        let (controller, folder) = try window { folder in
            tagged = try folder.head()
            try folder.git("tag", "v1.0")
            try folder.write("a.txt", "a, later\n")
            try folder.commit("later")
        }
        controller.openFile("a.txt")
        try settle(controller)
        let listed = try choices(controller) { $0.checkOutTag(nil) }
        #expect(listed.map(\.title) == ["v1.0"])
        try #require(listed.count == 1)
        listed[0].run()
        try settle(controller)
        #expect(try folder.head() == tagged)
        #expect(try folder.git("branch", "--show-current").trimmingCharacters(in: .whitespacesAndNewlines) == "")
        #expect(controller.statusText.hasPrefix("Checked out v1.0   "), "\(controller.statusText)")
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 1000)) == "a\n")

        // What would lose changes is refused, and git's reason is said.
        try folder.git("switch", "-q", "main")
        try folder.write("a.txt", "a, not committed\n")
        listed[0].run()
        try settle(controller)
        #expect(try folder.head() != tagged)
        #expect(
            controller.statusText.hasPrefix("Your local changes to the following files would be overwritten by checkout:"),
            "\(controller.statusText)"
        )
    }

    @Test("Push Tag lists the tags; choosing one sends it, alone, to the remote")
    func pushing() throws {
        let (controller, folder) = try window { folder in
            let origin = folder.top.appendingPathComponent("origin.git").path
            try folder.git("init", "-q", "--bare", "-b", "main", origin)
            try folder.git("remote", "add", "origin", origin)
            try folder.git("push", "-q", "-u", "origin", "main")
            try folder.git("tag", "v1.0")
            try folder.git("tag", "v2.0")
        }
        let listed = try choices(controller) { $0.pushTag(nil) }
        #expect(listed.map(\.title) == ["v2.0", "v1.0"])
        try #require(listed.count == 2)
        listed[1].run()
        #expect(controller.statusText.hasPrefix("Pushing the tag v1.0...   "), "\(controller.statusText)")
        try settle(controller)
        #expect(try tagNames(folder, in: folder.top.appendingPathComponent("origin.git").path) == ["v1.0"])
        #expect(controller.statusText.hasPrefix("Pushed the tag v1.0   "), "\(controller.statusText)")
    }

    // MARK: Submodules

    @Test("Show Submodules lists each submodule's path and how it stands")
    func submodules() throws {
        let (controller, folder) = try window { folder in
            try library(folder, "liba", at: "deps/a")
            try library(folder, "libb", at: "deps/b")
            try folder.git("checkout", "-q", "HEAD~1", in: folder.path("deps/b"))
        }
        let a = try folder.git("rev-parse", "HEAD", in: folder.path("deps/a")).prefix(7)
        let b = try folder.git("rev-parse", "HEAD", in: folder.path("deps/b")).prefix(7)
        let listed = try choices(controller) { $0.showSubmodules(nil) }
        #expect(kept.showedAList)
        #expect(listed.map(\.title) == ["deps/a", "deps/b"])
        try #require(listed.count == 2)
        #expect(listed.map(\.detail) == [
            "up to date, at \(a)",
            "moved: \(b) is checked out, \(try folder.git("rev-parse", "HEAD:deps/b").prefix(7)) is recorded",
        ])
        listed[1].run()
        try settle(controller)
        #expect(controller.statusText.hasPrefix("deps/b: moved: \(b) is checked out"), "\(controller.statusText)")
    }

    @Test("Update Submodules checks out what is recorded, cloning what is not there yet, and asks first before putting one back")
    func updating() throws {
        let (controller, folder) = try window { folder in
            try library(folder, "liba", at: "deps/a")
            try library(folder, "libb", at: "deps/b")
            try folder.git("submodule", "deinit", "-q", "-f", "deps/a")
        }
        #expect(try choices(controller) { $0.showSubmodules(nil) }.first?.detail.hasPrefix("not checked out yet") == true)
        controller.updateSubmodules(nil)
        try settle(controller)
        #expect(folder.questions.isEmpty, "nothing would be lost: nothing is asked")
        #expect(try folder.read("deps/a/lib.txt") == "two\n")
        #expect(controller.statusText.hasPrefix("Updated the submodules   "), "\(controller.statusText)")
        #expect(!controller.statusText.contains("Updating"), "\(controller.statusText)")
        #expect(try choices(controller) { $0.showSubmodules(nil) }.first?.detail.hasPrefix("up to date") == true)

        // One that has moved is put back only once that is agreed to.
        try folder.git("checkout", "-q", "HEAD~1", in: folder.path("deps/b"))
        folder.agree = false
        controller.updateSubmodules(nil)
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Update the submodule deps/b?"])
        #expect(try folder.read("deps/b/lib.txt") == "one\n", "refused: it stays where it was")
        folder.agree = true
        controller.updateSubmodules(nil)
        try settle(controller)
        #expect(try folder.read("deps/b/lib.txt") == "two\n")
        #expect(controller.statusText.hasPrefix("Updated the submodules   "), "\(controller.statusText)")
    }

    @Test("An update of submodules that is running says so, and is called off as a fetch is")
    func callingOff() throws {
        let folder = try RepoFolder()
        kept.folders.append(folder)
        try library(folder, "liba", at: "deps/a")
        // A git whose update of submodules never ends by itself.
        let slow = folder.top.appendingPathComponent("slow-git").path
        try Data("#!/bin/sh\ncase \" $* \" in *\" submodule update \"*) sleep 600;; esac\nexec /usr/bin/env git \"$@\"\n".utf8)
            .write(to: URL(fileURLWithPath: slow))
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: slow)
        let controller = try folder.window(program: slow)
        try settle(controller)
        let stop = item(#selector(EditorWindowController.stopRemote(_:)))
        #expect(!controller.validateMenuItem(stop))

        let started = Date()
        controller.updateSubmodules(nil)
        // The submodules are asked for first; then the update runs.
        let deadline = Date().addingTimeInterval(30)
        while controller.gitRemoteRequest == nil, let asked = controller.gitAsked.first, Date() < deadline {
            try? controller.git.wait(for: asked, timeout: 1)
        }
        let running = try #require(controller.gitRemoteRequest, "the update is what can be called off")
        #expect(controller.statusText.hasPrefix("Updating submodules...   "), "\(controller.statusText)")
        #expect(controller.validateMenuItem(stop))
        let workspace = try #require(controller.workspace)
        controller.gitHearsProgress([.progress(request: running, workspace: workspace.id, phase: "Receiving objects", percent: 45)])
        #expect(controller.statusText.hasPrefix("Updating submodules... Receiving objects 45%   "), "\(controller.statusText)")
        controller.stopRemote(nil)
        try settle(controller)
        #expect(Date().timeIntervalSince(started) < 60, "it did not wait for git to end by itself")
        #expect(controller.statusText.hasPrefix("Update called off   "), "\(controller.statusText)")
        #expect(!controller.statusText.contains("Updating"))
        #expect(!controller.validateMenuItem(stop))
    }

    // MARK: A stash of some files

    @Test("Stash Selected Files lists what has changed to pick from, asks what to call it, and puts away the files picked and no others")
    func stashingSomeFiles() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "a, changed\n")
            try folder.write("b.txt", "b, changed\n")
            try folder.write("new.txt", "new\n")
        }
        var listed = try choices(controller) { $0.stashSelectedFiles(nil) }
        #expect(kept.showedAList)
        #expect(listed.map(\.title) == ["a.txt", "b.txt", "new.txt"])
        #expect(listed.map(\.detail) == ["changed", "changed", "new"])
        try #require(listed.count == 3)
        // Choosing a file picks it, and the list is put up again with
        // what would be stashed at its top.
        listed = try choices(controller) { _ in listed[2].run() }
        #expect(kept.showedAList)
        #expect(listed.map(\.title) == ["Stash 1 file: new.txt", "a.txt", "b.txt", "new.txt"])
        #expect(listed.map(\.detail).last == "picked")
        try #require(listed.count == 4)
        listed = try choices(controller) { _ in listed[1].run() }
        #expect(listed.map(\.title) == ["Stash 2 files: a.txt, new.txt", "a.txt", "b.txt", "new.txt"], "in the list's order")
        try #require(listed.count == 4)
        listed = try choices(controller) { _ in listed[2].run() }
        #expect(listed.first?.title == "Stash 3 files: a.txt, b.txt, new.txt")
        // Choosing one that is picked takes it back out.
        try #require(listed.count == 4)
        listed = try choices(controller) { _ in listed[2].run() }
        #expect(listed.map(\.title) == ["Stash 2 files: a.txt, new.txt", "a.txt", "b.txt", "new.txt"])
        #expect(listed.map(\.detail).dropFirst() == ["picked", "changed", "picked"])

        try #require(listed.count == 4)
        let named = try asked(controller, " two of three ", untyped: 1) { listed[0].run() }
        #expect(named.map(\.title) == ["Stash a.txt, new.txt, as \"two of three\""])
        named.first?.run()
        try settle(controller)
        #expect(try folder.read("a.txt") == "a\n")
        #expect(try folder.read("b.txt") == "b, changed\n", "not picked: left as it was")
        #expect(!FileManager.default.fileExists(atPath: folder.path("new.txt")), "a new file that was picked is put away")
        #expect(try folder.git("stash", "list", "--format=%gs") == "On main: two of three\n")
        #expect(controller.statusText.hasPrefix("Stashed 2 files   "), "\(controller.statusText)")

        // One file, and nothing typed: git's own words.
        listed = try choices(controller) { $0.stashSelectedFiles(nil) }
        #expect(listed.map(\.title) == ["b.txt"])
        try #require(listed.count == 1)
        listed = try choices(controller) { _ in listed[0].run() }
        try #require(listed.count == 2)
        let unnamed = try asked(controller, "", untyped: 1) { listed[0].run() }
        #expect(unnamed.map(\.title) == ["Stash b.txt"])
        unnamed.first?.run()
        try settle(controller)
        #expect(try folder.short().isEmpty)
        #expect(controller.statusText.hasPrefix("Stashed b.txt   "), "\(controller.statusText)")

        // With nothing changed there is nothing to pick from.
        #expect(try choices(controller) { $0.stashSelectedFiles(nil) }.isEmpty)
        #expect(!kept.showedAList)
        #expect(controller.statusText.hasPrefix("There is nothing to stash   "), "\(controller.statusText)")
    }

    // MARK: Nothing to choose from

    @Test("With no tags and no submodules, each command says so and puts up no list")
    func nothingToList() throws {
        let (controller, _) = try window()
        for (command, said) in [
            (#selector(EditorWindowController.showTags(_:)), "There are no tags"),
            (#selector(EditorWindowController.deleteTag(_:)), "There are no tags"),
            (#selector(EditorWindowController.checkOutTag(_:)), "There are no tags"),
            (#selector(EditorWindowController.pushTag(_:)), "There are no tags"),
            (#selector(EditorWindowController.showSubmodules(_:)), "There are no submodules"),
        ] {
            #expect(try choices(controller) { _ = $0.perform(command, with: nil) }.isEmpty)
            #expect(controller.statusText.hasPrefix("\(said)   "), "\(command): \(controller.statusText)")
            #expect(!kept.showedAList, "an empty list is not put up")
        }
        controller.updateSubmodules(nil)
        try settle(controller)
        #expect(controller.statusText.hasPrefix("There are no submodules   "), "\(controller.statusText)")
    }

    @Test("In a folder that is in no repository, all of these are off")
    func off() throws {
        let folder = try RepoFolder(repository: false)
        kept.folders.append(folder)
        let controller = try folder.window()
        try settle(controller)
        for action in Self.commands {
            #expect(!controller.validateMenuItem(item(action)), "\(action)")
        }
        controller.newTag(nil)
        #expect(!controller.isShowingPalette)
    }
}
