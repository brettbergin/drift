import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Run Task: the project's tasks in a list, and a tab for what one
/// prints when it is run. And Open Recent, the other list a window
/// offers about what is outside it.
@MainActor
@Suite("Tasks and recents")
struct TasksTests {
    private func window(_ files: [String: String]?) throws -> (EditorWindowController, TestFolder?) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 900, height: 500)
        )
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        // A plain shell: the tests are not about anybody's login files.
        controller.taskShell = "/bin/sh"
        guard let files else { return (controller, nil) }
        let folder = try TestFolder(files)
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        return (controller, folder)
    }

    private let project = [
        "Makefile": "hello:\n\t@echo hello from make\n\nfail:\n\t@echo about to fail; exit 4\n",
        "web/package.json": "{\"name\": \"web\", \"scripts\": {\"dev\": \"vite\"}}",
    ]

    /// The text of the tab that is showing.
    private func shown(_ controller: EditorWindowController) throws -> String {
        try controller.editorDocument.text(in: TextRange(start: 0, end: 100_000))
    }

    /// Runs task number `index` of the window's list.
    private func run(_ index: Int, in controller: EditorWindowController) throws {
        let items = controller.taskItems()
        try #require(items.indices.contains(index), "the window offers \(items.count) tasks")
        items[index].run()
    }

    /// Waits until `done` is true, for five seconds at most.
    private func wait(until done: () -> Bool) async throws {
        for _ in 0..<500 where !done() {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test("Run Task lists the project's tasks: the command to run, with its name and where it runs")
    func listed() throws {
        let (controller, folder) = try window(project)
        _ = folder
        let items = controller.taskItems()
        #expect(items.map(\.title) == ["make hello", "make fail", "npm install", "npm run dev"])
        #expect(items.map(\.detail) == ["hello", "fail", "install in web", "dev in web"])
    }

    @Test("A folder with no tasks, and a window on no folder, have nothing to run")
    func nothingToRun() throws {
        let (plain, folder) = try window(["notes.txt": ""])
        _ = folder
        #expect(plain.taskItems().isEmpty)
        let (none, _) = try window(nil)
        #expect(none.taskItems().isEmpty)
    }

    @Test("Running a task opens a tab named for the command and shows what it prints and how it ended")
    func running() async throws {
        let (controller, folder) = try window(project)
        _ = folder
        try run(0, in: controller)
        #expect(controller.currentTab.title == "make hello")
        try await wait { controller.isRunningTask == false }
        #expect(try shown(controller) == "$ make hello\nhello from make\n\n[finished]\n")
        #expect(controller.tabBar.items.last?.isDirty == false, "output is not something unsaved")
    }

    @Test("A task that fails says what it exited with")
    func failing() async throws {
        let (controller, folder) = try window(project)
        _ = folder
        try run(1, in: controller)
        try await wait { controller.isRunningTask == false }
        let text = try shown(controller)
        #expect(text.hasPrefix("$ make fail\nabout to fail\n"))
        #expect(text.hasSuffix("\n[exit 2]\n"), "make's own status for a recipe that failed")
    }

    @Test("Running a task again starts over in the tab it has")
    func again() async throws {
        let (controller, folder) = try window(project)
        _ = folder
        try run(0, in: controller)
        try await wait { controller.isRunningTask == false }
        try run(0, in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(controller.tabs.filter { $0.title == "make hello" }.count == 1)
        #expect(try shown(controller) == "$ make hello\nhello from make\n\n[finished]\n")
    }

    @Test("A task's tab closes without asking, stops the task, and is not part of the session")
    func closing() async throws {
        let (controller, folder) = try window([
            "Makefile": "slow:\n\t@echo started; sleep 30\n",
            "notes.txt": "x\n",
        ])
        controller.openFile("notes.txt")
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("started") == true }
        #expect(controller.isRunningTask)
        let saved = try #require(controller.sessionWindow())
        #expect(saved.tabs.isEmpty, "one document to bring back: the notes")
        #expect(saved.path == folder!.path + "/notes.txt")
        #expect(controller.drafts().isEmpty)
        #expect(controller.close(controller.currentTab))
        #expect(!controller.isRunningTask)
        #expect(controller.tabs.map(\.title) == ["notes.txt"])
    }

    @Test("Stop Task ends the task and says so")
    func stopping() async throws {
        let (controller, folder) = try window(["Makefile": "slow:\n\t@echo started; sleep 30\n"])
        _ = folder
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("started") == true }
        controller.stopTask(nil)
        try await wait { controller.isRunningTask == false }
        #expect(!controller.isRunningTask)
        #expect(try shown(controller).hasSuffix("\n[stopped]\n"))
    }

    @Test("A task's tab moved to another window goes on showing what the task prints, there")
    func moved() async throws {
        let (controller, folder) = try window([
            "Makefile": "slow:\n\t@echo started; sleep 0.5; echo later\n",
            "notes.txt": "x\n",
        ])
        controller.openFile("notes.txt")
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("started") == true }
        let other = EditorWindowController(
            document: try EditorDocument.untitled(in: try #require(controller.workspace).session),
            contentSize: NSSize(width: 900, height: 500)
        )
        let tab = controller.currentTab
        controller.move(tab, to: other, at: 1)
        #expect(!controller.isRunningTask)
        #expect(other.isRunningTask, "the task went with its tab")
        try await wait { other.isRunningTask == false }
        #expect(try shown(other) == "$ make slow\nstarted\nlater\n\n[finished]\n")
        #expect(controller.tabs.map(\.title) == ["notes.txt"])
        _ = folder
    }

    // MARK: Open Recent

    @Test("Open Recent lists what the app says was opened lately, and choosing one asks the app to open it")
    func recents() throws {
        let (controller, _) = try window(nil)
        var recent = RecentItems()
        recent.note(file: "/work/notes/todo.md")
        recent.note(folder: "/work/code/drift")
        controller.recents = { recent }
        var opened: [String] = []
        controller.onOpenPath = { opened.append($0) }
        let items = controller.recentItems()
        #expect(items.map(\.title) == ["drift", "todo.md"])
        #expect(items.map(\.detail) == ["folder in /work/code", "/work/notes"])
        try #require(items.count == 2)
        items[1].run()
        items[0].run()
        #expect(opened == ["/work/notes/todo.md", "/work/code/drift"])
    }

    @Test("With nothing opened yet there is nothing recent")
    func noRecents() throws {
        let (controller, _) = try window(nil)
        #expect(controller.recentItems().isEmpty)
    }
}
