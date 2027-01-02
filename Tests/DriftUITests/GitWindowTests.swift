import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A repository for one test, made with git itself and none of this
/// Mac's own git settings, with a window on it. Gone when this is.
final class RepoFolder {
    let top: URL

    var environment: [String: String] {
        let home = top.appendingPathComponent("home").path
        return [
            "HOME": home, "XDG_CONFIG_HOME": home,
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_AUTHOR_NAME": "Ada", "GIT_AUTHOR_EMAIL": "ada@example.com",
            "GIT_COMMITTER_NAME": "Ada", "GIT_COMMITTER_EMAIL": "ada@example.com",
            "GIT_AUTHOR_DATE": "2026-01-02T03:04:05+00:00", "GIT_COMMITTER_DATE": "2026-01-02T03:04:05+00:00",
            "GIT_TERMINAL_PROMPT": "0",
        ]
    }

    /// A repository on `main` with one commit: `a.txt`, `b.txt`, and
    /// `src/c.txt`. With `repository` false, a folder that is none.
    init(repository: Bool = true) throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-ui-git-\(UUID().uuidString)")
        for folder in ["repo", "home"] {
            try FileManager.default.createDirectory(at: made.appendingPathComponent(folder), withIntermediateDirectories: true)
        }
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        top = URL(fileURLWithPath: String(cString: real))
        try write("a.txt", "a\n")
        try write("b.txt", "b\n")
        try write("src/c.txt", "c\n")
        guard repository else { return }
        try git("init", "-q", "-b", "main")
        try commit("first")
    }

    var root: String { top.appendingPathComponent("repo").path }

    func path(_ file: String) -> String { root + "/" + file }

    struct Refused: Error, CustomStringConvertible {
        var description: String
    }

    @discardableResult
    func git(_ arguments: String..., in folder: String? = nil) throws -> String {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = ["git"] + arguments
        process.currentDirectoryURL = URL(fileURLWithPath: folder ?? root)
        process.environment = ProcessInfo.processInfo.environment.merging(environment) { _, ours in ours }
        let (printed, complaint) = (Pipe(), Pipe())
        process.standardOutput = printed
        process.standardError = complaint
        try process.run()
        let said = printed.fileHandleForReading.readDataToEndOfFile()
        let complained = complaint.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            throw Refused(description: "git \(arguments.joined(separator: " ")): \(String(decoding: complained, as: UTF8.self))")
        }
        return String(decoding: said, as: UTF8.self)
    }

    func write(_ file: String, _ text: String) throws {
        let url = URL(fileURLWithPath: path(file))
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    func read(_ file: String) throws -> String {
        try String(contentsOfFile: path(file), encoding: .utf8)
    }

    @discardableResult
    func commit(_ message: String) throws -> String {
        try git("add", "-A")
        try git("commit", "-q", "-m", message)
        return try head()
    }

    func head() throws -> String {
        try git("rev-parse", "HEAD").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// What git's own short status says, a file to a line, in order of
    /// path (git lists the files it does not know after the rest).
    func short() throws -> [String] {
        try git("status", "--porcelain=v1", "--untracked-files=all").split(separator: "\n").map(String.init)
            .sorted { $0.dropFirst(3) < $1.dropFirst(3) }
    }

    /// A window on the repository (or on `folder`, a folder inside
    /// it), in a session told to run git as this does. Nothing in it
    /// may put up a real alert; what it asks about git is answered by
    /// `agree`, and kept in `questions`.
    @MainActor
    func window(
        on folder: String? = nil, program: String? = nil, in shared: EngineSession? = nil
    ) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try shared ?? EngineSession()
        if shared == nil { try session.git.configure(program: program, environment: environment) }
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1000, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.tell = { message, detail in
            Issue.record("was told \"\(message)\" (\(detail)), which no test said to expect")
        }
        controller.confirmGit = { [unowned self] question in
            questions.append(question)
            return agree
        }
        controller.openFolder(try Workspace.open(path: folder ?? root, in: session))
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// What a window asked before doing something that cannot be
    /// undone, and what it is told.
    var questions: [Git.Question] = []
    var agree = true

    deinit {
        try? FileManager.default.removeItem(at: top)
    }
}

/// git in a window: where the checkout is, what has changed, and
/// staging, discarding, and committing it.
@MainActor
@Suite("Git in a window")
struct GitWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
    }

    private let kept = Kept()

    /// A repository with a window on it, once the window knows how the
    /// repository stands.
    private func window(
        _ prepare: (RepoFolder) throws -> Void = { _ in }, repository: Bool = true
    ) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder(repository: repository)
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

    private func rows(_ controller: EditorWindowController) -> [String] {
        controller.changesPanel.list.changes.rows.map { "\($0.section.title): \($0.letter) \($0.path)" }
    }

    /// Selects the row of `path` in `section` in the list of changes.
    private func select(_ path: String, in section: ChangesList.Section, _ controller: EditorWindowController) throws {
        let list = controller.changesPanel.list
        let index = try #require(list.changes.rows.firstIndex { $0.path == path && $0.section == section }, "no row for \(path)")
        list.changes.select(index)
        controller.window?.makeFirstResponder(list)
    }

    // MARK: Where the checkout is

    @Test("A window on a folder in a repository says where the checkout is, at the end of its status line")
    func statusLine() throws {
        let (controller, folder) = try window { try $0.write("a.txt", "a, changed\n") }
        #expect(controller.gitStatus?.head.branch == "main")
        #expect(controller.statusText.hasSuffix("   main, 1 changed"), "\(controller.statusText)")
        // It follows the repository: read again, as when a file in the
        // folder changes.
        try folder.git("switch", "-q", "-c", "topic")
        try folder.commit("on topic")
        controller.reloadFolder()
        try settle(controller)
        #expect(controller.statusText.hasSuffix("   topic"), "\(controller.statusText)")
    }

    @Test("How the repository stands is asked once at a time, and again after if it was wanted meanwhile")
    func oneAskingAtATime() throws {
        let (controller, _) = try window()
        let before = controller.gitStatusAskings
        controller.refreshGit()
        controller.refreshGit()
        controller.refreshGit()
        #expect(controller.gitAsked.count == 1, "one asking, however often it is wanted")
        let first = try #require(controller.gitAsked.first)
        try controller.git.wait(for: first, timeout: 30)
        #expect(controller.gitAsked.count == 1, "wanted again meanwhile: asked again")
        #expect(controller.gitAsked.first != first)
        try settle(controller)
        // And nothing more once that has been answered.
        #expect(!controller.git.hasWork)
        #expect(controller.gitStatusAskings == before + 2, "wanted three times: asked, and asked again")
    }

    @Test("What is done to another folder's repository is no reason to ask about this one")
    func anotherRepository() throws {
        let (controller, _) = try window()
        let other = try RepoFolder()
        kept.folders.append(other)
        try other.write("a.txt", "a, changed\n")
        let second = try other.window(in: controller.editorDocument.session)
        try settle(second)
        try settle(controller)
        let (mine, theirs) = (controller.gitStatusAskings, second.gitStatusAskings)
        second.stageAll(nil)
        try settle(second)
        try settle(controller)
        #expect(try other.short() == ["M  a.txt"])
        #expect(second.gitStatusAskings == theirs + 1, "its own repository changed: it asks")
        #expect(controller.gitStatusAskings == mine, "another's did: it does not")
        #expect(second.statusText.hasSuffix("   main, 1 changed"), "\(second.statusText)")
    }

    @Test("A folder in no repository says nothing of git, and what needs a repository is off")
    func noRepository() throws {
        let (controller, _) = try window(repository: false)
        #expect(controller.gitStatus == nil)
        #expect(!controller.statusText.contains("main"), "\(controller.statusText)")
        for action in [
            #selector(EditorWindowController.stageSelection(_:)), #selector(EditorWindowController.unstageSelection(_:)),
            #selector(EditorWindowController.stageAll(_:)), #selector(EditorWindowController.unstageAll(_:)),
            #selector(EditorWindowController.discardSelection(_:)), #selector(EditorWindowController.commitChanges(_:)),
            #selector(EditorWindowController.amendCommit(_:)),
        ] {
            #expect(!controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")), "\(action)")
        }
        // The panel can still be looked at, and says why it is empty.
        controller.showChanges(nil)
        #expect(controller.sideMode == .changes)
        #expect(controller.changesPanel.summaryLabel.stringValue == "This folder is not in a git repository")
        #expect(rows(controller).isEmpty)
    }

    @Test("With no git to run, the window says so once")
    func noGit() throws {
        let folder = try RepoFolder()
        kept.folders.append(folder)
        let controller = try folder.window(program: "/nonexistent/folder/git")
        try settle(controller)
        #expect(controller.statusText.hasPrefix("git is not installed, or was not found   "), "\(controller.statusText)")
        #expect(controller.gitStatus == nil)
        controller.say("something else")
        controller.reloadFolder()
        try settle(controller)
        #expect(controller.statusText.hasPrefix("something else   "), "said once: \(controller.statusText)")
    }

    @Test("A window told not to use git asks it nothing")
    func turnedOff() throws {
        let folder = try RepoFolder()
        kept.folders.append(folder)
        let session = try EngineSession()
        try session.git.configure(environment: folder.environment)
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 800, height: 400)
        )
        controller.usesGit = false
        controller.openFolder(try Workspace.open(path: folder.root, in: session))
        #expect(controller.gitAsked.isEmpty)
        #expect(controller.gitStatus == nil)
        #expect(!session.git.hasWork)
    }

    @Test("Turning git off forgets what the window showed of its repository and asks no more; turning it on brings it back")
    func turnedOffAndOn() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "a, changed\n")
        }
        controller.openFile("a.txt")
        try settle(controller)
        controller.showChanges(nil)
        #expect(try controller.git.lines(of: controller.editorDocument).tracked)
        #expect(!controller.fileTree.marks.isEmpty)
        #expect(controller.statusText.hasSuffix("   main, 1 changed"), "\(controller.statusText)")
        let stage = NSMenuItem(title: "", action: #selector(EditorWindowController.stageSelection(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(stage))

        controller.usesGit = false
        #expect(controller.gitStatus == nil)
        #expect(!controller.statusText.contains("main"), "\(controller.statusText)")
        #expect(controller.changesPanel.list.changes.rows.isEmpty)
        #expect(controller.changesPanel.summaryLabel.stringValue == "git is turned off in the settings")
        #expect(controller.fileTree.marks.isEmpty)
        #expect(try !controller.git.lines(of: controller.editorDocument).tracked, "the margin is not marked")
        #expect(!controller.validateMenuItem(stage))
        let before = controller.gitStatusAskings
        controller.reloadFolder()
        controller.refreshGit()
        #expect(controller.gitAsked.isEmpty, "git is asked nothing")
        #expect(controller.gitStatusAskings == before)

        try folder.write("b.txt", "b, changed\n")
        controller.usesGit = true
        try settle(controller)
        #expect(controller.statusText.hasSuffix("   main, 2 changed"), "\(controller.statusText)")
        #expect(controller.changesPanel.list.changes.rows.count == 2)
        #expect(try controller.git.lines(of: controller.editorDocument).tracked)
        #expect(controller.validateMenuItem(stage))
    }

    @Test("A window on a folder inside a repository sees a commit made in a terminal, without coming to the front")
    func watchesTheRepository() async throws {
        let folder = try RepoFolder()
        kept.folders.append(folder)
        try folder.write("a.txt", "a, changed\n")
        let controller = try folder.window(on: folder.path("src"))
        try settle(controller)
        #expect(controller.statusText.hasSuffix("   main, 1 changed"), "\(controller.statusText)")
        // Nothing in src changes: only the repository's own files do.
        try folder.git("commit", "-q", "-a", "-m", "in a terminal")
        // The main queue, which the watcher calls on, has to be let go
        // of to be called on: a busy machine is given a minute.
        let deadline = Date().addingTimeInterval(60)
        while !controller.statusText.hasSuffix("   main"), Date() < deadline {
            try await Task.sleep(for: .milliseconds(100))
            try settle(controller)
        }
        #expect(controller.statusText.hasSuffix("   main"), "\(controller.statusText)")
    }

    // MARK: What has changed

    private func severalChanges(_ folder: RepoFolder) throws {
        try folder.write("a.txt", "a, changed\n")
        try folder.write("b.txt", "b, staged\n")
        try folder.git("add", "b.txt")
        try folder.write("new.txt", "new\n")
        try folder.write("src/c.txt", "c, changed\n")
    }

    @Test("The tree marks each file that has changed and each folder holding one, in the look's change colours, and follows the repository")
    func treeMarks() throws {
        let (controller, folder) = try window { folder in
            try severalChanges(folder)
            try folder.write("fresh/one.txt", "one\n")
        }
        let tree = controller.fileTree
        tree.tree.expand(["src", "fresh"])
        func marks() -> [String: String] {
            Dictionary(uniqueKeysWithValues: tree.tree.rows.indices.map { index in
                (tree.tree.rows[index].entry.path, tree.mark(ofRow: index).map { "\($0)" } ?? "-")
            })
        }
        #expect(marks() == [
            "a.txt": "modified", "b.txt": "modified", "new.txt": "added",
            "src": "modified", "src/c.txt": "modified",
            "fresh": "added", "fresh/one.txt": "added",
        ])
        #expect(tree.markColor(ofRow: try #require(tree.tree.rows.firstIndex { $0.entry.path == "new.txt" })) == tree.theme.changeMarks[0])
        #expect(tree.markColor(ofRow: try #require(tree.tree.rows.firstIndex { $0.entry.path == "a.txt" })) == tree.theme.changeMarks[1])
        // Committed: nothing has changed.
        try folder.git("add", "-A")
        try folder.commit("everything")
        controller.reloadFolder()
        try settle(controller)
        #expect(Set(marks().values) == ["-"], "\(marks())")
        // A file that is gone has no row: its folder says so.
        try FileManager.default.removeItem(atPath: folder.path("src/c.txt"))
        try folder.write("src/d.txt", "d\n")
        try folder.git("add", "-A")
        try folder.commit("d for c")
        try FileManager.default.removeItem(atPath: folder.path("src/d.txt"))
        controller.reloadFolder()
        try settle(controller)
        #expect(marks()["src"] == "deleted", "\(marks())")
        #expect(tree.markColor(ofRow: try #require(tree.tree.rows.firstIndex { $0.entry.path == "src" })) == tree.theme.changeMarks[2])
        #expect(marks()["a.txt"] == "-")
    }

    @Test("Show Changes puts what has changed down the side: what is staged, then what is not")
    func showingChanges() throws {
        let (controller, _) = try window(severalChanges)
        #expect(controller.sideMode == .files)
        controller.showChanges(nil)
        #expect(controller.sideMode == .changes)
        #expect(!controller.changesPanel.isHidden && controller.sidebar.isHidden)
        #expect(rows(controller) == [
            "Staged: M b.txt", "Changes: M a.txt", "Changes: ? new.txt", "Changes: M src/c.txt",
        ])
        #expect(controller.changesPanel.summaryLabel.stringValue == "main, 4 changed")
        #expect(controller.window?.firstResponder === controller.changesPanel.list)
        // And Show Files puts the tree back.
        controller.showFiles(nil)
        #expect(controller.sideMode == .files)
        #expect(controller.changesPanel.isHidden && !controller.sidebar.isHidden)
    }

    @Test("The list draws a heading for each part, and is as tall as what it shows")
    func listLayout() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        #expect(list.lines == [
            .heading("Staged", 1), .file(0), .heading("Changes", 3), .file(1), .file(2), .file(3),
        ])
        #expect(list.frame.height >= CGFloat(list.lines.count) * ChangesListView.rowHeight)
        // A click on a file's line selects it; one on a heading selects nothing new.
        list.click(at: CGPoint(x: 30, y: list.lineFrame(3).midY))
        #expect(list.changes.selected?.path == "a.txt")
        list.click(at: CGPoint(x: 30, y: list.lineFrame(2).midY))
        #expect(list.changes.selected?.path == "a.txt")
        // More files than the window is tall: the list is as tall as
        // all of them, for its scroll view to move through.
        for number in 1...40 { try folder.write("many/\(number).txt", "new\n") }
        controller.reloadFolder()
        try settle(controller)
        #expect(list.lines.count == 46)
        #expect(list.frame.height >= 46 * ChangesListView.rowHeight, "\(list.frame.height)")
        #expect(list.frame.height > controller.changesPanel.frame.height)
    }

    @Test("On a file's line the name has the room it needs, and the folder what is left")
    func sharingALine() {
        func share(_ name: CGFloat, _ folder: CGFloat, of room: CGFloat) -> [CGFloat] {
            let shared = ChangesListView.share(name: name, folder: folder, of: room)
            return [shared.name, shared.folder]
        }
        #expect(share(100, 80, of: 250) == [100, 80], "room for both")
        #expect(share(100, 300, of: 250) == [100, 142], "the folder is cut, not the name")
        #expect(share(240, 80, of: 250) == [240, 0], "too little left to read a folder in")
        #expect(share(400, 80, of: 250) == [250, 0], "a name longer than the line has all of it")
        #expect(share(100, 0, of: 250) == [100, 0], "a file at the top has no folder")
    }

    // MARK: Staging

    @Test("Stage and Unstage act on the file selected in the list, and the list follows")
    func stagingFromTheList() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        try select("a.txt", in: .changes, controller)
        controller.stageSelection(nil)
        try settle(controller)
        #expect(try folder.short() == ["M  a.txt", "M  b.txt", "?? new.txt", " M src/c.txt"])
        #expect(rows(controller) == [
            "Staged: M a.txt", "Staged: M b.txt", "Changes: ? new.txt", "Changes: M src/c.txt",
        ])
        #expect(controller.changesPanel.list.changes.selected?.section == .staged, "the selection went with its file")
        controller.unstageSelection(nil)
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", "M  b.txt", "?? new.txt", " M src/c.txt"])
    }

    @Test("With the keyboard in the editor, Stage and Unstage act on the file in front")
    func stagingTheFileInFront() throws {
        let (controller, folder) = try window(severalChanges)
        // Another file is selected in the list, which the keyboard has
        // since left.
        controller.showChanges(nil)
        try select("a.txt", in: .changes, controller)
        controller.openFile("src/c.txt")
        controller.window?.makeFirstResponder(controller.editor)
        controller.stageSelection(nil)
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", "M  b.txt", "?? new.txt", "M  src/c.txt"])
        controller.unstageSelection(nil)
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", "M  b.txt", "?? new.txt", " M src/c.txt"])
        // A document that is in no file has nothing to stage, and says so.
        controller.newTab(nil)
        controller.stageSelection(nil)
        #expect(controller.gitAsked.isEmpty)
        #expect(controller.statusText.hasPrefix("There is no file here to stage   "), "\(controller.statusText)")
    }

    @Test("What git refuses is said, in its own words")
    func refusal() throws {
        let (controller, folder) = try window {
            try $0.write(".gitignore", "*.log\n")
            try $0.commit("leave logs out")
            try $0.write("build.log", "noise\n")
        }
        controller.openFile("build.log")
        controller.window?.makeFirstResponder(controller.editor)
        controller.stageSelection(nil)
        try settle(controller)
        #expect(try folder.short().isEmpty, "git would not stage what it was told to leave out")
        #expect(
            controller.statusText.hasPrefix("The following paths are ignored by one of your .gitignore files: build.log   "),
            "\(controller.statusText)"
        )
    }

    @Test("A window on a folder inside a repository names files from the repository's top")
    func insideARepository() throws {
        let folder = try RepoFolder()
        kept.folders.append(folder)
        try folder.write("src/c.txt", "c, changed\n")
        let controller = try folder.window(on: folder.path("src"))
        try settle(controller)
        #expect(controller.gitStatus?.root == folder.root)
        controller.openFile("c.txt")
        controller.window?.makeFirstResponder(controller.editor)
        controller.stageSelection(nil)
        try settle(controller)
        #expect(try folder.short() == ["M  src/c.txt"])
    }

    @Test("Stage All and Unstage All take everything")
    func stagingEverything() throws {
        let (controller, folder) = try window(severalChanges)
        controller.stageAll(nil)
        try settle(controller)
        #expect(try folder.short() == ["M  a.txt", "M  b.txt", "A  new.txt", "M  src/c.txt"])
        controller.unstageAll(nil)
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", " M b.txt", "?? new.txt", " M src/c.txt"])
    }

    @Test("In the list, Space stages or unstages the selected file, the arrows move, and Return opens")
    func listKeys() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        list.move(by: 1)
        #expect(list.changes.selected?.path == "b.txt", "the first row, from nothing")
        list.toggleSelected()
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", " M b.txt", "?? new.txt", " M src/c.txt"], "it was staged: now it is not")
        try select("new.txt", in: .changes, controller)
        list.toggleSelected()
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", " M b.txt", "A  new.txt", " M src/c.txt"])
        try select("src/c.txt", in: .changes, controller)
        list.openSelected()
        #expect(try controller.editorDocument.info().path == folder.path("src/c.txt"))
        #expect(controller.window?.firstResponder === controller.editor, "and the editor has the keyboard")
        // The same again, with the file in front already: the keyboard
        // still goes to it.
        try select("src/c.txt", in: .changes, controller)
        #expect(controller.window?.firstResponder === list)
        list.openSelected()
        #expect(controller.window?.firstResponder === controller.editor)
    }

    @Test("A file that is gone cannot be opened from the list, and that is said")
    func openingADeletedFile() throws {
        let (controller, _) = try window { try FileManager.default.removeItem(atPath: $0.path("b.txt")) }
        controller.showChanges(nil)
        #expect(rows(controller) == ["Changes: D b.txt"])
        try select("b.txt", in: .changes, controller)
        controller.changesPanel.list.openSelected()
        #expect(controller.statusText.hasPrefix("b.txt is not there to open   "), "\(controller.statusText)")
    }

    // MARK: Discarding

    @Test("Discard Changes asks first; refused, nothing goes; agreed to, it goes")
    func discarding() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        try select("a.txt", in: .changes, controller)
        folder.agree = false
        controller.discardSelection(nil)
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Discard the changes to a.txt?"])
        #expect(folder.questions.first?.detail.contains("cannot be undone") == true)
        #expect(try folder.read("a.txt") == "a, changed\n", "refused: it is still there")
        folder.agree = true
        controller.discardSelection(nil)
        try settle(controller)
        #expect(folder.questions.count == 2, "asked each time")
        #expect(try folder.read("a.txt") == "a\n")
        #expect(rows(controller) == ["Staged: M b.txt", "Changes: ? new.txt", "Changes: M src/c.txt"])
        // What is staged has nothing to discard: it is unstaged first.
        try select("b.txt", in: .staged, controller)
        controller.discardSelection(nil)
        try settle(controller)
        #expect(folder.questions.count == 2, "nothing was asked")
        #expect(controller.statusText.hasPrefix("Unstage b.txt first: what is staged is not discarded   "), "\(controller.statusText)")
        #expect(try folder.read("b.txt") == "b, staged\n")
    }

    @Test("Single click and arrows preview just the chosen side, leaving focus in Changes")
    func previewChanges() throws {
        let (controller, _) = try window { folder in
            try folder.write("a.txt", "in the index\n")
            try folder.git("add", "a.txt")
            try folder.write("a.txt", "in the worktree\n")
        }
        controller.showChanges(nil)
        controller.window?.layoutIfNeeded()
        let list = controller.changesPanel.list
        list.click(at: CGPoint(x: 47, y: list.lineFrame(1).midY))
        try settle(controller)
        let preview = try #require(controller.gitViews.diffView)
        #expect(preview.window === controller.window)
        #expect(controller.window?.firstResponder === list)
        #expect(preview.sheet.selected?.part == .staged)
        #expect(!preview.sheet.rows.contains { $0.text == "in the worktree" })
        list.move(by: 1)
        try settle(controller)
        #expect(controller.gitViews.diffView === preview)
        #expect(preview.sheet.selected?.part == .notStaged)
        #expect(preview.sheet.rows.filter { $0.kind == .heading }.map(\.text) == ["Changes"])
        #expect(preview.sheet.rows.contains { $0.text == "in the worktree" })
        #expect(controller.window?.firstResponder === list)
        list.toggleSelected()
        try settle(controller)
        #expect(preview.sheet.selected?.part == .staged)
        #expect(preview.sheet.rows.contains { $0.text == "in the worktree" })
        #expect(controller.window?.firstResponder === list)
    }

    @Test("Rapid browsing coalesces work and dismissed previews stay closed")
    func rapidChanges() throws {
        let (controller, _) = try window(severalChanges)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        for _ in 0..<4 { list.move(by: 1) }
        #expect(controller.gitAsked.count == 1)
        try settle(controller)
        #expect(controller.gitViews.diffView?.sheet.path == "src/c.txt")
        list.move(by: -1)
        controller.leaveGit()
        try settle(controller)
        #expect(controller.gitViews.surface?.page == nil)
        #expect(controller.window?.firstResponder === controller.editor)
    }

    @Test("Commit is unavailable until ready, only submits once, and keeps a newer draft")
    func commitOnce() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        let panel = controller.changesPanel
        #expect(!panel.commitButton.isEnabled)
        panel.setMessage("First draft")
        #expect(panel.commitButton.isEnabled)
        controller.commitChanges(nil)
        controller.commitChanges(nil)
        #expect(!panel.commitButton.isEnabled)
        #expect(controller.gitAsked.count == 1)
        panel.setMessage("Next draft")
        try settle(controller)
        #expect(try folder.git("log", "-1", "--format=%s") == "First draft\n")
        #expect(panel.messageField.stringValue == "Next draft")
        #expect(!panel.commitButton.isEnabled)
    }

    @Test("The commit draft wraps to the available width and leaves room for review")
    func wrappedDraft() throws {
        let (controller, _) = try window(severalChanges)
        controller.showChanges(nil)
        let panel = controller.changesPanel
        controller.window?.layoutIfNeeded()
        let height = panel.messageField.frame.height
        panel.setMessage(String(repeating: "A very long description ", count: 12))
        controller.window?.layoutIfNeeded()
        #expect(panel.messageField.frame.height > 2 * height)
        #expect(panel.list.visibleRect.height > 80)
        #expect(panel.commitButton.frame.width >= panel.bounds.width - 28)
    }

    @Test("Filter by path, stage the visible group, and still see the full commit count")
    func filteredStaging() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        controller.window?.layoutIfNeeded()
        let panel = controller.changesPanel
        let list = panel.list
        controller.showFind(nil)
        let filter = try #require(panel.subviews.compactMap { $0 as? NSSearchField }.first)
        #expect(filter.currentEditor() === controller.window?.firstResponder)
        filter.stringValue = "SRC c.txt"
        panel.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: filter))
        #expect(list.lines == [.heading("Changes", 1), .file(3)])
        list.click(at: CGPoint(x: list.bounds.width - 24, y: list.lineFrame(0).midY))
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", "M  b.txt", "?? new.txt", "M  src/c.txt"])
        #expect(list.lines == [.heading("Staged", 1), .file(1)])
        #expect(panel.commitButton.title.contains("2"))
        list.click(at: CGPoint(x: list.bounds.width - 21, y: list.lineFrame(1).midY))
        try settle(controller)
        #expect(try folder.short() == [" M a.txt", "M  b.txt", "?? new.txt", " M src/c.txt"])
    }

    @Test("Filtering the selected file away keeps the keyboard in search and hides the old preview")
    func focusFilter() throws {
        let (controller, _) = try window(severalChanges)
        controller.showChanges(nil)
        let panel = controller.changesPanel
        panel.list.move(by: 1)
        try settle(controller)
        controller.showFind(nil)
        let filter = panel.search
        let typing = try #require(filter.currentEditor() as? NSTextView)
        typing.insertText("new", replacementRange: typing.selectedRange())
        #expect(filter.currentEditor() === typing)
        #expect(controller.window?.firstResponder === typing)
        #expect(controller.gitViews.surface?.page == nil)
        #expect(panel.list.changes.selected == nil)
        #expect(panel.list.lines == [.heading("Changes", 1), .file(2)])
        typing.doCommand(by: #selector(NSResponder.moveDown(_:)))
        try settle(controller)
        #expect(controller.gitViews.diffView?.sheet.path == "new.txt")
        #expect(controller.window?.firstResponder === panel.list)
    }

    @Test("When filtering hides the selection a file command cannot target a background tab")
    func hiddenTarget() throws {
        let (controller, _) = try window(severalChanges)
        controller.openFile("a.txt")
        try settle(controller)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        list.move(by: 1)
        try settle(controller)
        list.filter("missing")
        #expect(controller.gitTarget() == nil)
        controller.stageSelection(nil)
        #expect(controller.gitAsked.isEmpty)
    }

    @Test("File commands in a preview apply to that file, not to a different open tab")
    func previewTarget() throws {
        let (controller, folder) = try window(severalChanges)
        controller.openFile("src/c.txt")
        try settle(controller)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        list.move(by: 1)
        list.move(by: 1)
        try settle(controller)
        let row = try #require(list.changes.selected)
        list.onShowChanges?(row)
        #expect(controller.window?.firstResponder === controller.gitViews.changes)
        controller.stageSelection(nil)
        try settle(controller)
        #expect(try folder.short() == ["M  a.txt", "M  b.txt", "?? new.txt", " M src/c.txt"])
    }

    @Test("Stage, review and commit the only file without losing the next draft or the message cursor")
    func commitFocused() throws {
        let (controller, folder) = try window { folder in try folder.write("a.txt", "change\n") }
        controller.showChanges(nil)
        let panel = controller.changesPanel
        panel.list.move(by: 1)
        try settle(controller)
        let surface = try #require(controller.gitViews.surface)
        controller.window?.layoutIfNeeded()
        let stage = try #require(surface.subviews.compactMap { $0 as? NSButton }.first { $0.title == "Stage file" })
        stage.performClick(nil)
        try settle(controller)
        #expect(try folder.short() == ["M  a.txt"])
        #expect(stage.title == "Unstage file")
        controller.window?.makeFirstResponder(panel.messageField)
        let writer = try #require(panel.messageField.currentEditor() as? NSTextView)
        writer.insertText("Record A", replacementRange: writer.selectedRange())
        panel.commitButton.performClick(nil)
        writer.insertText(" again", replacementRange: writer.selectedRange())
        try settle(controller)
        #expect(panel.messageField.stringValue == "Record A again")
        #expect(controller.window?.firstResponder === writer)
        #expect(panel.hint.stringValue.hasPrefix("Committed "))
        #expect(surface.page == nil)
        #expect(try folder.git("log", "-1", "--format=%s") == "Record A\n")
    }

    @Test("File actions follow the clicked path and ignore stale changes")
    func changeActions() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        let point = list.convert(NSPoint(x: 22, y: list.lineFrame(3).midY), to: nil)
        let event = try #require(NSEvent.mouseEvent(with: .rightMouseDown, location: point,
            modifierFlags: [], timestamp: 0, windowNumber: controller.window?.windowNumber ?? 0,
            context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
        let menu = try #require(list.menu(for: event))
        let stage = try #require(menu.item(withTitle: "Stage File"))
        #expect(menu.item(withTitle: "Copy Relative Path") != nil)
        try folder.git("restore", "a.txt")
        controller.refreshGit()
        try settle(controller)
        menu.performActionForItem(at: menu.index(of: stage))
        try settle(controller)
        #expect(try folder.short() == ["M  b.txt", "?? new.txt", " M src/c.txt"])
    }

    @Test("Staging controls are accessible, and a stale action cannot stage another file after refresh")
    func accessibleChanges() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        let items = try #require(list.accessibilityChildren() as? [AccessibleItem])
        let stage = try #require(items.first { $0.accessibilityLabel() == "Stage a.txt" })
        try folder.git("restore", "a.txt")
        controller.refreshGit()
        try settle(controller)
        #expect(!stage.accessibilityPerformPress())
        try settle(controller)
        #expect(try folder.short() == ["M  b.txt", "?? new.txt", " M src/c.txt"])
    }

    @Test("The commit confirmation opens the exact commit in this window")
    func commitReceipt() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        let panel = controller.changesPanel
        panel.setMessage("Update b")
        panel.commitButton.performClick(nil)
        try settle(controller)
        let hash = try folder.head()
        let receipt = try #require(panel.subviews.compactMap { $0 as? NSButton }.first { $0.toolTip == "View commit" })
        #expect(!receipt.isHidden)
        receipt.performClick(nil)
        try settle(controller)
        #expect(controller.gitViews.surface?.page == .history)
        #expect(controller.gitViews.shown?.commit.id == hash)
        #expect(controller.gitViews.diffView?.window === controller.window)
        #expect(controller.gitViews.diffView?.sheet.path == "b.txt")
    }

    @Test("Back from History picks up staging changes and Escape returns to the visible editor")
    func resumeReview() throws {
        let (controller, _) = try window(severalChanges)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        list.move(by: 1)
        try settle(controller)
        #expect(controller.gitViews.changes?.sheet.selected?.part == .staged)
        controller.showHistory(nil)
        try settle(controller)
        list.toggleSelected()
        try settle(controller)
        #expect(controller.gitViews.surface?.page == .history)
        controller.gitViews.surface?.goBack()
        try settle(controller)
        #expect(controller.gitViews.surface?.page == .changes)
        #expect(controller.gitViews.changes?.sheet.selected?.part == .notStaged)
        #expect(controller.gitViews.surface?.stageFile.title == "Stage file")
        controller.gitViews.changes?.onLeave?()
        #expect(controller.window?.firstResponder === list)
        list.onLeave?()
        #expect(controller.gitViews.surface?.page == nil)
        #expect(controller.window?.firstResponder === controller.editor)
    }

    @Test("The review lives beside the file list even in a narrow window")
    func compactChanges() throws {
        let (controller, _) = try window(severalChanges)
        let window = try #require(controller.window)
        window.setContentSize(NSSize(width: 482, height: 365))
        controller.showChanges(nil)
        let panel = controller.changesPanel
        panel.list.move(by: 1)
        try settle(controller)
        window.layoutIfNeeded()
        let surface = try #require(controller.gitViews.surface)
        #expect(!panel.isHidden)
        #expect(panel.frame.width >= 160)
        #expect(surface.frame.width >= 270)
        #expect(panel.list.visibleRect.height >= ChangesListView.rowHeight * 2)
        #expect(panel.commitButton.frame.maxY <= panel.bounds.maxY)
        #expect(!surface.stageFile.isHidden)
        let view = try #require(controller.gitViews.changes)
        let hunk = try #require(view.sheet.selected)
        let row = try #require(view.sheet.row(of: hunk))
        let actions = view.buttons(of: hunk)
        let first = try #require(actions.first)
        let label = view.hunkLabel(in: view.rowFrame(row), before: actions)
        #expect(label.width > 0)
        #expect(label.maxX < first.frame.minX)
        panel.setMessage(String(repeating: "Write a longer commit. ", count: 20))
        window.layoutIfNeeded()
        #expect(panel.commitButton.frame.minY >= panel.messageField.frame.maxY)
        #expect(panel.list.visibleRect.height >= ChangesListView.rowHeight * 2)
    }

    @Test("Declining a save before group staging leaves every file unstaged")
    func declineGroupSave() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "worktree\n")
            try folder.write("b.txt", "another\n")
        }
        controller.openFile("b.txt")
        controller.editor.insertText("unsaved", replacementRange: NSRange(location: NSNotFound, length: 0))
        try settle(controller)
        folder.agree = false
        controller.showChanges(nil)
        controller.window?.layoutIfNeeded()
        let list = controller.changesPanel.list
        list.click(at: CGPoint(x: list.bounds.width - 24, y: list.lineFrame(0).midY))
        try settle(controller)
        #expect(folder.questions.count == 1)
        #expect(try folder.short() == [" M a.txt", " M b.txt"])
        #expect(try folder.read("b.txt") == "another\n")
    }

    // MARK: Committing

    @Test("Commit takes the message, commits what is staged, clears the message, and says what was made")
    func committing() throws {
        let (controller, folder) = try window(severalChanges)
        let before = try folder.head()
        controller.showChanges(nil)
        controller.changesPanel.messageField.stringValue = "Change b"
        controller.commitChanges(nil)
        try settle(controller)
        let made = try folder.head()
        #expect(made != before)
        #expect(try folder.git("log", "-1", "--format=%s") == "Change b\n")
        #expect(controller.changesPanel.messageField.stringValue == "")
        #expect(controller.statusText.hasPrefix("Committed \(made.prefix(7)): Change b   "), "\(controller.statusText)")
        #expect(rows(controller) == ["Changes: M a.txt", "Changes: ? new.txt", "Changes: M src/c.txt"])
    }

    @Test("Option-Return starts another line of the message, the field grows to show it, and Return commits it whole")
    func committingSeveralLines() throws {
        let (controller, folder) = try window(severalChanges)
        controller.showChanges(nil)
        controller.window?.layoutIfNeeded()
        let field = controller.changesPanel.messageField
        let oneLine = field.frame.height
        controller.window?.makeFirstResponder(field)
        let typing = try #require(field.currentEditor() as? NSTextView)
        typing.insertText("Change b", replacementRange: typing.selectedRange())
        // What Option-Return asks of the field.
        typing.doCommand(by: #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)))
        typing.doCommand(by: #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)))
        typing.insertText("Because it was wrong,\nand now it is not.", replacementRange: typing.selectedRange())
        #expect(controller.gitAsked.isEmpty, "a new line does not commit")
        controller.window?.layoutIfNeeded()
        #expect(field.frame.height >= oneLine * 3.5, "four lines are shown: \(field.frame.height) against \(oneLine)")
        // Return.
        typing.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try settle(controller)
        #expect(
            try folder.git("log", "-1", "--format=%B").trimmingCharacters(in: .newlines)
                == "Change b\n\nBecause it was wrong,\nand now it is not."
        )
        let made = try folder.head()
        #expect(controller.statusText.hasPrefix("Committed \(made.prefix(7)): Change b   "), "\(controller.statusText)")
        #expect(field.stringValue == "")
        controller.window?.layoutIfNeeded()
        #expect(field.frame.height == oneLine, "and it is one line again")
    }

    @Test("In a message of several lines the down arrow goes down them, and from the last into the list")
    func downTheMessage() throws {
        let (controller, _) = try window(severalChanges)
        controller.showChanges(nil)
        let field = controller.changesPanel.messageField
        controller.window?.makeFirstResponder(field)
        let typing = try #require(field.currentEditor() as? NSTextView)
        typing.insertText("Change b\n\nBecause.", replacementRange: typing.selectedRange())
        typing.setSelectedRange(NSRange(location: 0, length: 0))
        typing.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(controller.window?.firstResponder === typing, "still in the message")
        #expect(typing.selectedRange().location == 9, "on its second line")
        typing.doCommand(by: #selector(NSResponder.moveDown(_:)))
        typing.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(controller.window?.firstResponder === controller.changesPanel.list)
        #expect(field.stringValue == "Change b\n\nBecause.", "and the message is kept")
    }

    @Test("With no message, or nothing staged, nothing is committed and why is said")
    func notCommitting() throws {
        let (controller, folder) = try window { try $0.write("a.txt", "a, changed\n") }
        let before = try folder.head()
        controller.showChanges(nil)
        controller.commitChanges(nil)
        #expect(controller.gitAsked.isEmpty, "git is not asked")
        #expect(controller.statusText.hasPrefix("A commit needs a message   "), "\(controller.statusText)")
        #expect(controller.window?.firstResponder === controller.changesPanel.messageField.currentEditor()
            || controller.window?.firstResponder === controller.changesPanel.messageField)
        // Nothing is staged: git says so, and its words are kept.
        controller.changesPanel.messageField.stringValue = "Nothing to it"
        controller.commitChanges(nil)
        try settle(controller)
        #expect(try folder.head() == before)
        #expect(controller.statusText.contains("no changes added to commit"), "\(controller.statusText)")
        #expect(controller.changesPanel.messageField.stringValue == "Nothing to it", "the message is kept to try again")
    }

    @Test("Amend puts what is staged into the last commit, with a new message or the one it had")
    func amending() throws {
        let (controller, folder) = try window(severalChanges)
        try folder.git("commit", "-q", "-m", "Change b")
        try settle(controller)
        controller.stageAll(nil)
        try settle(controller)
        // No message: the one it had.
        controller.amendCommit(nil)
        try settle(controller)
        #expect(try folder.git("log", "--format=%s") == "Change b\nfirst\n", "in place of the last, not after it")
        #expect(try folder.short().isEmpty)
        #expect(controller.statusText.hasPrefix("Amended \(try folder.head().prefix(7)): Change b   "), "\(controller.statusText)")
        controller.changesPanel.messageField.stringValue = "Change everything"
        controller.amendCommit(nil)
        try settle(controller)
        #expect(try folder.git("log", "--format=%s") == "Change everything\nfirst\n")
    }

    // MARK: Following the repository

    @Test("What is done to the repository from outside shows when the folder is read again")
    func following() throws {
        let (controller, folder) = try window()
        controller.showChanges(nil)
        #expect(rows(controller).isEmpty)
        #expect(controller.changesPanel.summaryLabel.stringValue == "main, nothing changed")
        try folder.write("a.txt", "a, changed\n")
        try folder.git("add", "a.txt")
        controller.reloadFolder()
        try settle(controller)
        #expect(rows(controller) == ["Staged: M a.txt"])
    }

    @Test("A window that closes asks git nothing more")
    func closing() throws {
        let (controller, folder) = try window(severalChanges)
        let git = controller.git
        let workspace = try #require(controller.workspace)
        controller.windowWillClose(Notification(name: NSWindow.willCloseNotification))
        // Something changes the repository through the same engine.
        var done = false
        let request = try git.stage(["a.txt"], in: workspace) { _ in done = true }
        try git.wait(for: request, timeout: 30)
        #expect(done)
        #expect(try folder.short().contains("M  a.txt"))
        #expect(controller.gitAsked.isEmpty, "told of the change, it would have asked how things stand")
        #expect(!git.hasWork)
    }
}
