import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A window with several folders: Add Folder to Window and Remove
/// Folder from Window, the tree's top rows, their order, and the
/// session (docs/workspaces.md, phase 1).
@MainActor
@Suite("Several folders in a window")
struct WindowFoldersWindowTests {
    /// A folder called `name`, with a folder and a file in it, each
    /// named for `name` so that which folder a tree shows can be told.
    /// `more` is more files in it.
    @MainActor
    private final class Named {
        let holder: TestFolder
        let path: String

        init(_ name: String, _ more: [String: String]) throws {
            var files = ["\(name)/\(name)-src/main.rs": "fn main() {}\n", "\(name)/\(name).md": "# \(name)\n"]
            for (path, text) in more {
                files["\(name)/\(path)"] = text
            }
            holder = try TestFolder(files)
            path = holder.path + "/" + name
        }
    }

    private func folder(_ name: String, _ more: [String: String] = [:]) throws -> Named {
        try Named(name, more)
    }

    /// A window on a new empty document, on no folder. Nothing may ask
    /// a question, choose a folder, or say something went wrong unless
    /// a test says what to expect.
    private func window(in session: EngineSession? = nil) throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session ?? EngineSession()), contentSize: NSSize(width: 900, height: 500)
        )
        controller.grid.animation = .off
        controller.taskShell = "/bin/sh"
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.askToStopTasks = {
            Issue.record("asked to stop tasks, which no test said to expect")
            return false
        }
        controller.askForFolderToOpen = {
            Issue.record("asked for a folder, which no test said to expect")
            return nil
        }
        controller.askForFolderToAdd = {
            Issue.record("asked for a folder to add, which no test said to expect")
            return nil
        }
        controller.askToCloseFolders = {
            Issue.record("asked to close the folders, which no test said to expect")
            return false
        }
        controller.chooseFolderToRemove = { _ in
            Issue.record("asked which folder to remove, which no test said to expect")
            return nil
        }
        controller.tell = { message, detail in Issue.record("told \(message) \(detail)") }
        controller.windowsOfTheApp = { [weak controller] in controller.map { [$0] } ?? [] }
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// Adds the folder at `path` as Add Folder to Window does, with
    /// `path` as what was chosen.
    private func add(_ path: String?, to controller: EditorWindowController) {
        controller.askForFolderToAdd = { path }
        controller.addFolderToWindow(nil)
        controller.askForFolderToAdd = {
            Issue.record("asked for a folder to add, which no test said to expect")
            return nil
        }
        controller.window?.layoutIfNeeded()
    }

    /// A window on `a`, with `b` added.
    private func window(on a: Named, and b: Named, in session: EngineSession? = nil) throws -> EditorWindowController {
        let controller = try window(in: session)
        add(a.path, to: controller)
        add(b.path, to: controller)
        return controller
    }

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    /// The names of the tree's rows.
    private func tree(_ controller: EditorWindowController) -> [String] {
        controller.fileTree.tree.rows.map(\.entry.name)
    }

    private func roots(_ controller: EditorWindowController) -> [String] {
        controller.folders.map(\.root)
    }

    /// Waits for `done`, for as long as 30 seconds.
    private func wait(until done: () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(30)
        while !done(), Date() < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    // MARK: Add Folder to Window

    @Test("Add Folder to a window on no folder puts it on that folder, as Open Folder does")
    func addToNone() throws {
        let a = try folder("alpha")
        let controller = try window()
        var opened: [String] = []
        controller.onFolderOpened = { opened.append($0.workspace?.root ?? "none") }

        add(nil, to: controller)
        #expect(controller.folders.isEmpty, "nothing chosen, nothing changes")

        add(a.path, to: controller)
        #expect(roots(controller) == [a.path])
        #expect(controller.workspace?.root == a.path)
        #expect(tree(controller) == ["alpha-src", "alpha.md"], "one folder: no top row, as ever")
        #expect(!controller.sidebar.isHidden)
        #expect(opened == [a.path])
    }

    @Test("Add Folder puts a second folder in the window: a top row for each, in the order they were added, both open")
    func addSecond() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let controller = try window()
        add(a.path, to: controller)
        controller.fileTree.tree.toggle(0)
        #expect(tree(controller) == ["alpha-src", "main.rs", "alpha.md"])

        add(b.path, to: controller)
        #expect(roots(controller) == [a.path, b.path])
        #expect(controller.workspace?.root == a.path, "the folder in front is the first while no file of another is")
        #expect(tree(controller) == ["alpha", "alpha-src", "main.rs", "alpha.md", "beta", "beta-src", "beta.md"])
        #expect(controller.fileTree.tree.rows.filter { $0.depth == 0 }.map(\.entry.name) == ["alpha", "beta"])
        #expect(controller.fileTree.rootRows)

        // Each top row opens and closes as any folder's.
        let beta = try #require(controller.fileTree.tree.rows.firstIndex { $0.entry.name == "beta" })
        controller.fileTree.tree.toggle(beta)
        #expect(tree(controller) == ["alpha", "alpha-src", "main.rs", "alpha.md", "beta"])
        controller.fileTree.tree.toggle(beta)

        // A file of the second opens from its row, and then the folder
        // in front is its own.
        let row = try #require(controller.fileTree.tree.rows.first { $0.entry.name == "beta.md" })
        controller.fileTree.onOpen?(row.entry)
        #expect(controller.currentTab.path == b.path + "/beta.md")
        #expect(controller.workspace?.root == b.path)
        #expect(controller.folder(of: b.path + "/beta.md")?.root == b.path)
        #expect(controller.folder(of: a.path + "/alpha.md")?.root == a.path)
        #expect(controller.folder(of: "/elsewhere/x.md") == nil)
    }

    @Test("Two folders of the same name have their parents' names after them, in grey")
    func sameNames() throws {
        let work = try TestFolder(["api/a.txt": "a"])
        let fork = try TestFolder(["api/b.txt": "b"])
        let controller = try window()
        add(work.path + "/api", to: controller)
        add(fork.path + "/api", to: controller)
        let tops = controller.fileTree.tree.rows.filter { $0.depth == 0 }
        #expect(tops.map(\.entry.name) == ["api", "api"])
        #expect(tops.map { controller.fileTree.rootDetails[$0.entry.path] } == [
            (work.path as NSString).lastPathComponent, (fork.path as NSString).lastPathComponent,
        ])
    }

    @Test("A folder the window has already is shown and selected, not added again")
    func addAlready() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let controller = try window(on: a, and: b)
        controller.fileTree.tree.select(0)

        add(b.path, to: controller)
        #expect(roots(controller) == [a.path, b.path])
        #expect(controller.fileTree.tree.selected?.name == "beta")

        // One folder, chosen again: nothing changes.
        let one = try window()
        add(a.path, to: one)
        add(a.path, to: one)
        #expect(roots(one) == [a.path])
    }

    @Test("A folder inside one the window has is shown and selected in the tree, not added")
    func addInside() throws {
        let a = try folder("alpha")
        let b = try folder("beta", ["beta-src/deep/x.rs": "x\n"])
        let controller = try window(on: a, and: b)

        add(b.path + "/beta-src/deep", to: controller)
        #expect(roots(controller) == [a.path, b.path])
        #expect(controller.fileTree.tree.selected?.name == "deep")
        #expect(tree(controller).contains("deep"), "the folders on the way are opened")

        // In a window of one folder too.
        let one = try window()
        add(b.path, to: one)
        add(b.path + "/beta-src", to: one)
        #expect(roots(one) == [b.path])
        #expect(one.fileTree.tree.selected?.name == "beta-src")
    }

    @Test("A folder that holds one the window has is not added, and drift says why")
    func addHolding() throws {
        let parent = try TestFolder(["api/a.txt": "a", "lib/b.txt": "b"])
        let controller = try window()
        add(parent.path + "/api", to: controller)
        var told: [String] = []
        controller.tell = { message, _ in told.append(message) }

        add(parent.path, to: controller)
        #expect(roots(controller) == [parent.path + "/api"])
        #expect(told.count == 1)
    }

    @Test("Add Folder to Window is off in a Quick Edit window")
    func addValidation() throws {
        let controller = try window()
        #expect(controller.validateMenuItem(item(#selector(EditorWindowController.addFolderToWindow(_:)))))
        let quick = try window()
        quick.beQuickEdit()
        #expect(!quick.validateMenuItem(item(#selector(EditorWindowController.addFolderToWindow(_:)))))
    }

    // MARK: Remove Folder from Window

    @Test("Removing a folder takes its top row away and keeps its files' tabs; one left is a tree of one folder")
    func remove() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let controller = try window(on: a, and: b)
        let row = try #require(controller.fileTree.tree.rows.first { $0.entry.name == "beta.md" })
        controller.fileTree.onOpen?(row.entry)
        let ids = controller.tabs.map(\.id)
        #expect(controller.currentTab.path == b.path + "/beta.md")

        controller.removeFolder(at: 1)
        controller.window?.layoutIfNeeded()
        #expect(roots(controller) == [a.path])
        #expect(controller.tabs.map(\.id) == ids, "the tabs of its files stay open")
        #expect(tree(controller) == ["alpha-src", "alpha.md"], "no top row with one folder")
        #expect(!controller.fileTree.rootRows)
        #expect(controller.workspace?.root == a.path)
        #expect(controller.sessionWindow()?.folders == nil)
    }

    @Test("Remove Folder from the menu asks which, with several, and is the one folder's with one")
    func removeFromMenu() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let controller = try window(on: a, and: b)
        let remove = item(#selector(EditorWindowController.removeFolderFromWindow(_:)))
        #expect(controller.validateMenuItem(remove))

        var offered: [String] = []
        controller.chooseFolderToRemove = { names in
            offered = names
            return nil
        }
        controller.removeFolderFromWindow(nil)
        #expect(offered == ["alpha", "beta"])
        #expect(roots(controller) == [a.path, b.path], "none chosen, none goes")

        controller.chooseFolderToRemove = { _ in 0 }
        controller.removeFolderFromWindow(nil)
        #expect(roots(controller) == [b.path])

        // The last: as Close Folder.
        controller.chooseFolderToRemove = { _ in
            Issue.record("asked which, of one")
            return nil
        }
        controller.removeFolderFromWindow(nil)
        #expect(controller.folders.isEmpty)
        #expect(controller.workspace == nil)
        #expect(controller.sidebar.isHidden)
        #expect(!controller.validateMenuItem(remove), "off with no folder")
    }

    @Test("A top row's menu offers Remove Folder from Window, which removes that folder; no other row's does")
    func removeFromTree() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let controller = try window(on: a, and: b)
        let view = controller.fileTree
        let beta = try #require(view.tree.rows.firstIndex { $0.entry.name == "beta" })
        let menu = view.contextMenu(at: CGPoint(x: 20, y: view.rowFrame(beta).midY))
        let titles = menu.items.map(\.title)
        #expect(titles.contains("Remove Folder from Window"))
        #expect(!titles.contains("Rename..."), "a folder of the window is not renamed from here")
        #expect(!titles.contains("Move to Trash"))
        let other = try #require(view.tree.rows.firstIndex { $0.entry.name == "alpha.md" })
        #expect(!view.contextMenu(at: CGPoint(x: 20, y: view.rowFrame(other).midY)).items.map(\.title)
            .contains("Remove Folder from Window"))

        let entry = try #require(menu.items.first { $0.title == "Remove Folder from Window" })
        _ = (entry.target as? NSObject)?.perform(entry.action, with: entry)
        #expect(roots(controller) == [a.path])

        // One folder: no top row, nothing to offer.
        let single = view.contextMenu(at: CGPoint(x: 20, y: view.rowFrame(0).midY))
        #expect(!single.items.map(\.title).contains("Remove Folder from Window"))
    }

    @Test("Removing a folder a task is running in asks first: no changes nothing, yes stops the tasks and removes it")
    func removeAsksAboutTasks() async throws {
        let a = try folder("alpha", ["Makefile": "wait:\n\t@sleep 30\n"])
        let b = try folder("beta")
        let session = try EngineSession()
        let controller = try window(on: a, and: b, in: session)
        let workspace = try #require(controller.workspace)
        #expect(workspace.root == a.path)
        try workspace.finishIndexing()
        controller.reloadFolder()
        let task = try #require(controller.taskItems().first)
        task.run()
        #expect(controller.isRunningTask)

        // Not of the other folder: it goes without a question.
        let c = try folder("gamma")
        add(c.path, to: controller)
        controller.removeFolder(at: 2)
        #expect(roots(controller) == [a.path, b.path])
        #expect(controller.isRunningTask)

        var asked = 0
        controller.askToStopTasks = {
            asked += 1
            return false
        }
        controller.removeFolder(at: 0)
        #expect(asked == 1)
        #expect(roots(controller) == [a.path, b.path], "no: nothing changes")
        #expect(controller.isRunningTask)

        controller.askToStopTasks = {
            asked += 1
            return true
        }
        controller.removeFolder(at: 0)
        #expect(asked == 2)
        #expect(roots(controller) == [b.path])
        try await wait { !controller.isRunningTask }
        #expect(!controller.isRunningTask, "the task was stopped")
    }

    // MARK: Order

    @Test("A folder is put in another place among the others, and the tree's top rows follow, open as they were")
    func reorder() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let c = try folder("gamma")
        let controller = try window(on: a, and: b)
        add(c.path, to: controller)
        let beta = try #require(controller.fileTree.tree.rows.firstIndex { $0.entry.name == "beta" })
        controller.fileTree.tree.toggle(beta)

        controller.moveFolder(from: 2, to: 0)
        #expect(roots(controller) == [c.path, a.path, b.path])
        #expect(tree(controller) == ["gamma", "gamma-src", "gamma.md", "alpha", "alpha-src", "alpha.md", "beta"])

        // Dragged: a top row dropped on another's goes to its place.
        let alpha = try #require(controller.fileTree.tree.rows.firstIndex { $0.entry.name == "alpha" })
        controller.drop([b.path], into: controller.fileTree.tree.rows[alpha].entry.path)
        #expect(roots(controller) == [c.path, b.path, a.path])
        #expect(controller.sessionWindow()?.folders?.map(\.path) == [c.path, b.path, a.path])
        #expect(controller.sessionWindow()?.folder == c.path)
    }

    // MARK: Open Folder and Close Folder with several

    @Test("Open Folder in a window with several asks first, since they all go")
    func openWithSeveral() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let c = try folder("gamma")
        let controller = try window(on: a, and: b)
        var asked = 0
        controller.askToCloseFolders = {
            asked += 1
            return false
        }
        controller.askForFolderToOpen = { c.path }
        controller.openFolderInWindow(nil)
        #expect(asked == 1)
        #expect(roots(controller) == [a.path, b.path])

        controller.askToCloseFolders = {
            asked += 1
            return true
        }
        controller.openFolderInWindow(nil)
        controller.window?.layoutIfNeeded()
        #expect(asked == 2)
        #expect(roots(controller) == [c.path])
        #expect(tree(controller) == ["gamma-src", "gamma.md"])
    }

    @Test("Close Folder closes every folder of the window")
    func closeAll() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let controller = try window(on: a, and: b)
        controller.closeFolder(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.folders.isEmpty)
        #expect(controller.workspace == nil)
        #expect(controller.sidebar.isHidden)
        #expect(controller.sessionWindow()?.folder == nil)
        #expect(controller.sessionWindow()?.folders == nil)
    }

    // MARK: Session

    @Test("A window with several folders is saved with each, and what is open in each tree, and comes back so")
    func session() throws {
        let a = try folder("alpha")
        let b = try folder("beta", ["beta-src/deep/x.rs": "x\n"])
        let controller = try window(on: a, and: b)
        let alphaSrc = try #require(controller.fileTree.tree.rows.firstIndex { $0.entry.name == "alpha-src" })
        controller.fileTree.tree.toggle(alphaSrc)
        let betaSrc = try #require(controller.fileTree.tree.rows.firstIndex { $0.entry.name == "beta-src" })
        controller.fileTree.tree.toggle(betaSrc)

        let saved = try #require(controller.sessionWindow())
        #expect(saved.folder == a.path)
        #expect(saved.treeOpen == ["alpha-src"])
        #expect(saved.folders == [
            Session.Folder(path: a.path, treeOpen: ["alpha-src"]),
            Session.Folder(path: b.path, treeOpen: ["beta-src"]),
        ])

        // Brought back as the app does: onto the first, then the rest.
        let session = try EngineSession()
        let back = try window(in: session)
        back.openFolder(try Workspace.open(path: a.path, in: session))
        back.restore(saved)
        back.window?.layoutIfNeeded()
        #expect(roots(back) == [a.path, b.path])
        #expect(tree(back) == tree(controller))
        #expect(back.sessionWindow()?.folders == saved.folders)
    }

    @Test("A window with one folder is saved as it always was")
    func sessionOne() throws {
        let a = try folder("alpha")
        let controller = try window()
        add(a.path, to: controller)
        controller.fileTree.tree.toggle(0)
        let saved = try #require(controller.sessionWindow())
        #expect(saved.folder == a.path)
        #expect(saved.treeOpen == ["alpha-src"])
        #expect(saved.folders == nil)
    }
}
