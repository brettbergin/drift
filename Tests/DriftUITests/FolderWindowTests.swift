import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Open Folder and Close Folder: a window goes onto a folder, or onto
/// another one, or lets go of the one it is on, and stays open with
/// its tabs.
@MainActor
@Suite("Open and close a folder in a window")
struct FolderWindowTests {
    /// A folder with a folder and a file in it, each named for `name`
    /// so that which folder a tree shows can be told.
    private func folder(_ name: String, _ more: [String: String] = [:]) throws -> TestFolder {
        try TestFolder(["\(name)-src/main.rs": "fn main() {}\n", "\(name).md": "# \(name)\n"].merging(more) { _, new in new })
    }

    /// A window on a new empty document, on no folder, in `session`.
    /// Nothing may ask a question or choose a folder unless a test
    /// says what to answer, and it is the only window there is.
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
        controller.windowsOfTheApp = { [weak controller] in controller.map { [$0] } ?? [] }
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// Puts `controller` on the folder at `path` as Open Folder does,
    /// with `path` as what was chosen.
    private func choose(_ path: String?, in controller: EditorWindowController) {
        controller.askForFolderToOpen = { path }
        controller.openFolderInWindow(nil)
        controller.window?.layoutIfNeeded()
    }

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    /// The names of the tree's rows.
    private func tree(_ controller: EditorWindowController) -> [String] {
        controller.fileTree.tree.rows.map(\.entry.name)
    }

    private func text(of tab: WindowTab) throws -> String {
        try tab.document.text(in: TextRange(start: 0, end: 100_000))
    }

    /// Whether anything of a folder shows down the side.
    private func sideShows(_ controller: EditorWindowController) -> Bool {
        !controller.sidebar.isHidden || !controller.searchPanel.isHidden || !controller.changesPanel.isHidden
            || !controller.flowPanel.isHidden || !controller.sidebarHandle.isHidden
    }

    /// Waits for `done`, for as long as 30 seconds.
    private func wait(until done: () -> Bool) async throws {
        try await waitOnMain(seconds: 30, until: done)
    }

    // MARK: Open Folder

    @Test("Open Folder puts a window that has no folder onto the one chosen, and says it was opened")
    func openIntoNone() throws {
        let a = try folder("alpha")
        let controller = try window()
        var opened: [String] = []
        controller.onFolderOpened = { opened.append($0.workspace?.root ?? "none") }

        // Nothing chosen: nothing changes.
        choose(nil, in: controller)
        #expect(controller.workspace == nil)
        #expect(opened.isEmpty)

        choose(a.path, in: controller)
        #expect(controller.workspace?.root == a.path)
        #expect(!controller.sidebar.isHidden)
        #expect(tree(controller) == ["alpha-src", "alpha.md"])
        #expect(controller.window?.subtitle.hasPrefix(controller.workspace?.name ?? "?") == true)
        #expect(opened == [a.path], "it goes into Open Recent as a folder opened with Open... does")
        #expect(controller.tabs.count == 1)
        let saved = try #require(controller.sessionWindow())
        #expect(saved.folder == a.path)
    }

    @Test("A tab kept from the folder before says which folder it is of, on the tab and in the breadcrumbs")
    func keptTabsSayWhereTheyAre() throws {
        let a = try folder("alpha", ["README.md": "of alpha\n"])
        let b = try folder("beta", ["README.md": "of beta\n"])
        let controller = try window()
        choose(a.path, in: controller)
        controller.openFile("README.md")
        let shown = { controller.tabBar.items.first(where: \.isCurrent)?.title }
        #expect(shown() == "README.md")
        #expect(controller.breadcrumbBar.outside == nil)

        choose(b.path, in: controller)
        let nameA = (a.path as NSString).lastPathComponent
        let nameB = try #require(controller.workspace?.name)
        #expect(shown() == "README.md - \(nameA)")
        #expect(controller.breadcrumbBar.outside?.hasPrefix("Outside \(nameB), in ") == true)
        #expect(controller.breadcrumbBar.outside?.hasSuffix(nameA) == true)
        // Before the crumbs, which start past it.
        controller.window?.layoutIfNeeded()
        let crumb = try #require(controller.breadcrumbBar.crumbFrames().last)
        #expect(controller.breadcrumbBar.outsideWidth > 0 && crumb.minX > controller.breadcrumbBar.outsideWidth)

        // The new folder's own says nothing more than it must.
        controller.openFile("beta.md")
        #expect(shown() == "beta.md")
        #expect(controller.breadcrumbBar.outside == nil)
        // Back on its folder, neither does the first.
        choose(a.path, in: controller)
        #expect(controller.tabBar.items.contains { $0.title == "README.md" })
    }

    @Test("Open Folder in a window on a folder lets go of that one and goes onto the new one, keeping the tabs")
    func switchFolder() throws {
        let a = try folder("alpha")
        let b = try folder("beta", ["beta-lib/lib.rs": "pub fn lib() {}\n"])
        let controller = try window()
        choose(a.path, in: controller)
        controller.editor.insertText("not saved", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.openFile("alpha.md")
        let names = controller.tabs.map(\.title)
        #expect(controller.tabs.count == 2)
        controller.fileTree.tree.toggle(0)
        #expect(controller.sessionWindow()?.treeOpen == ["alpha-src"])

        var opened: [String] = []
        controller.onFolderOpened = { opened.append($0.workspace?.root ?? "none") }
        choose(b.path, in: controller)

        #expect(controller.workspace?.root == b.path)
        #expect(tree(controller) == ["beta-lib", "beta-src", "beta.md"], "the old tree is gone and the new one there")
        #expect(controller.tabs.map(\.title) == names, "the tabs stay")
        #expect(try text(of: controller.tabs[0]) == "not saved")
        #expect(controller.tabs[0].isDirty || controller.tabs[0].isUntitledWithText)
        #expect(controller.window?.subtitle.hasPrefix(controller.workspace?.name ?? "?") == true)
        #expect(controller.window?.subtitle.contains("alpha") == false)
        #expect(opened == [b.path])

        // Saved with the new folder, and its tree as it is from now on.
        var saved = try #require(controller.sessionWindow())
        #expect(saved.folder == b.path)
        #expect(saved.treeOpen == nil)
        controller.fileTree.tree.toggle(0)
        saved = try #require(controller.sessionWindow())
        #expect(saved.treeOpen == ["beta-lib"])
    }

    @Test("Open Folder on a folder another window is on brings that window forward and changes nothing else")
    func alreadyOpenElsewhere() throws {
        let a = try folder("alpha")
        let b = try folder("beta")
        let session = try EngineSession()
        let controller = try window(in: session)
        let other = try window(in: session)
        controller.windowsOfTheApp = { [controller, other] }
        other.windowsOfTheApp = { [controller, other] }
        choose(a.path, in: controller)
        choose(b.path, in: other)
        let otherTabs = other.tabs.map(\.id)
        var opened: [String] = []
        controller.onFolderOpened = { opened.append($0.workspace?.root ?? "none") }
        other.window?.orderOut(nil)
        #expect(other.window?.isVisible == false)

        choose(b.path, in: controller)

        #expect(controller.workspace?.root == a.path, "this window stays on its folder")
        #expect(tree(controller) == ["alpha-src", "alpha.md"])
        #expect(other.workspace?.root == b.path)
        #expect(other.tabs.map(\.id) == otherTabs)
        #expect(other.window?.isVisible == true, "the window on it comes forward")
        #expect(opened.isEmpty)
        #expect(controller.sessionWindow()?.folder == a.path)
    }

    @Test("Open Folder is there in a window on a folder or none, and not in Quick Edit")
    func openFolderValidation() throws {
        let a = try folder("alpha")
        let controller = try window()
        let open = item(#selector(EditorWindowController.openFolderInWindow(_:)))
        #expect(controller.validateMenuItem(open))
        choose(a.path, in: controller)
        #expect(controller.validateMenuItem(open))

        let quick = try window()
        quick.beQuickEdit()
        #expect(!quick.validateMenuItem(open))
    }

    // MARK: Close Folder

    @Test("Close Folder keeps the window, its tabs and what is not saved, and takes away the side and the folder's name")
    func closeKeepsTabs() throws {
        let a = try folder("alpha")
        let controller = try window()
        choose(a.path, in: controller)
        controller.editor.insertText("not saved", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.openFile("alpha.md")
        controller.editor.insertText("more ", replacementRange: NSRange(location: NSNotFound, length: 0))
        let ids = controller.tabs.map(\.id)
        let texts = try controller.tabs.map { try text(of: $0) }
        #expect(controller.currentTab.isDirty)
        // With the search panel down the side.
        controller.showFindInFiles(nil)
        controller.window?.layoutIfNeeded()
        #expect(!controller.searchPanel.isHidden)
        var closed = false
        controller.onClose = { _ in closed = true }
        let name = try #require(controller.workspace?.name)

        controller.closeFolder(nil)
        controller.window?.layoutIfNeeded()

        #expect(!closed)
        #expect(controller.workspace == nil)
        #expect(controller.tabs.map(\.id) == ids)
        #expect(try controller.tabs.map { try text(of: $0) } == texts)
        #expect(controller.currentTab.isDirty, "what was typed is still not saved, and still there")
        #expect(!sideShows(controller))
        #expect(controller.sideMode == .files)
        #expect(controller.window?.subtitle == "")
        #expect(controller.window?.title.contains(name) == false)
        #expect(controller.search.workspace == nil)
        #expect(controller.profile == nil)
        #expect(controller.taskItems().isEmpty)
        // Saved with no folder, and nothing of its tree.
        let saved = try #require(controller.sessionWindow())
        #expect(saved.folder == nil)
        #expect(saved.treeOpen == nil)
        #expect(saved.search == nil)
        // What needs a folder is as it is in a window that never had
        // one.
        for action in [
            #selector(EditorWindowController.closeFolder(_:)), #selector(EditorWindowController.toggleSidebar(_:)),
            #selector(EditorWindowController.showFindInFiles(_:)), #selector(EditorWindowController.findFlows(_:)),
            #selector(EditorWindowController.showChanges(_:)),
        ] {
            #expect(!controller.validateMenuItem(item(action)), "\(action)")
        }
        controller.showFindInFiles(nil)
        controller.window?.layoutIfNeeded()
        #expect(!sideShows(controller))
        #expect(controller.validateMenuItem(item(#selector(EditorWindowController.openFolderInWindow(_:)))))
    }

    @Test("Close Folder is off in a window on no folder")
    func closeValidation() throws {
        let controller = try window()
        let close = item(#selector(EditorWindowController.closeFolder(_:)))
        #expect(!controller.validateMenuItem(close))
        let a = try folder("alpha")
        choose(a.path, in: controller)
        #expect(controller.validateMenuItem(close))
    }

    @Test("Close Folder lets go of git: how the repository stands, and its panel")
    func closeLetsGoOfGit() throws {
        let repo = try RepoFolder()
        let controller = try repo.window()
        controller.askToStopTasks = {
            Issue.record("asked to stop tasks, which no test said to expect")
            return false
        }
        let deadline = Date().addingTimeInterval(30)
        while let asked = controller.gitAsked.first, Date() < deadline {
            try controller.git.wait(for: asked, timeout: 30)
        }
        #expect(controller.gitStatus != nil)
        controller.showChanges(nil)
        // Asked again, and closed before git answers.
        controller.refreshGit()

        controller.closeFolder(nil)
        while let asked = controller.gitAsked.first, Date() < deadline {
            try controller.git.wait(for: asked, timeout: 30)
        }
        controller.window?.layoutIfNeeded()

        #expect(controller.gitStatus == nil, "an answer that comes after is not taken")
        #expect(controller.gitObserver == nil)
        #expect(controller.changesPanel.isHidden)
        #expect(!controller.validateMenuItem(item(#selector(EditorWindowController.stageAll(_:)))))
    }

    @Test("Close Folder lets go of what flow found in the folder")
    func closeLetsGoOfFlows() throws {
        let a = try folder("alpha")
        let controller = try window()
        choose(a.path, in: controller)
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        #expect(controller.flowFound != nil)
        #expect(controller.flowLook != nil)

        controller.closeFolder(nil)
        controller.window?.layoutIfNeeded()

        #expect(controller.flowFound == nil)
        #expect(controller.flowLook == nil)
        #expect(controller.flowPanel.isHidden)
        #expect(!controller.validateMenuItem(item(#selector(EditorWindowController.exportFlowsAsReport(_:)))))
    }

    @Test("Close Folder with a task running asks first: no changes nothing, yes stops the tasks and closes")
    func closeAsksAboutTasks() async throws {
        let a = try folder("alpha", ["Makefile": "wait:\n\t@sleep 30\n"])
        let b = try folder("beta")
        let session = try EngineSession()
        let controller = try window(in: session)
        choose(a.path, in: controller)
        let workspace = try #require(controller.workspace)
        try workspace.finishIndexing()
        controller.reloadFolder()
        let task = try #require(controller.taskItems().first)
        task.run()
        #expect(controller.isRunningTask)

        var asked = 0
        controller.askToStopTasks = {
            asked += 1
            return false
        }
        controller.closeFolder(nil)
        #expect(asked == 1)
        #expect(controller.workspace?.root == a.path, "no: nothing changes")
        #expect(controller.isRunningTask)
        #expect(controller.sessionWindow()?.folder == a.path)

        // Nor does Open Folder, which closes the folder first.
        choose(b.path, in: controller)
        #expect(asked == 2)
        #expect(controller.workspace?.root == a.path)
        #expect(controller.isRunningTask)

        controller.askToStopTasks = {
            asked += 1
            return true
        }
        controller.closeFolder(nil)
        #expect(asked == 3)
        #expect(controller.workspace == nil)
        try await wait { !controller.isRunningTask }
        #expect(!controller.isRunningTask, "the task was stopped")
        #expect(controller.sessionWindow()?.folder == nil)
    }
}
