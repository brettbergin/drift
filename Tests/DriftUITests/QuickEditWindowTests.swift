import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Quick Edit: a small window on one file, for a quick look that
/// became an edit. Cmd+S saves, Escape closes, and Open in Full Window
/// makes it a window on the file's project.
@MainActor
@Suite("Quick Edit window")
struct QuickEditWindowTests {
    /// A repository with one file in it, and one file beside it that
    /// is in no project.
    private func folder() throws -> TestFolder {
        try TestFolder([
            "repo/.git/HEAD": "ref: refs/heads/main\n",
            "repo/src/main.rs": "fn main() {}\n",
            "repo/README.md": "# repo\n",
            "loose/notes.txt": "notes\n",
        ])
    }

    /// A window on the file at `path`, which nothing may ask to save
    /// unless a test says what to answer.
    private func window(on path: String, quick: Bool = true) throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.open(path: path, in: EngineSession()), contentSize: NSSize(width: 1100, height: 720)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        if quick { controller.beQuickEdit() }
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func escape(_ controller: EditorWindowController) {
        controller.editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
    }

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    private func contentSize(_ controller: EditorWindowController) -> NSSize {
        controller.window?.contentLayoutRect.size ?? .zero
    }

    @Test("A Quick Edit window is small, says what it is, and is not part of the session")
    func quick() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/repo/src/main.rs")
        #expect(controller.isQuickEdit)
        #expect(controller.window?.contentRect(forFrameRect: controller.window!.frame).size == EditorWindowController.quickEditSize)
        #expect(controller.window?.title == "main.rs")
        #expect(controller.window?.subtitle == "Quick Edit")
        #expect(controller.sessionWindow() == nil)
        #expect(controller.workspace == nil)
        #expect(controller.sidebar.isHidden && controller.tabBar.isHidden)
    }

    @Test("An ordinary window is not one")
    func ordinary() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/repo/src/main.rs", quick: false)
        #expect(!controller.isQuickEdit)
        #expect(controller.sessionWindow() != nil)
        #expect(!controller.validateMenuItem(item(#selector(EditorWindowController.openInFullWindow(_:)))))
        var closed = false
        controller.onClose = { _ in closed = true }
        escape(controller)
        #expect(!closed, "Escape does not close a window of the IDE")
    }

    @Test("Escape closes it")
    func escapeCloses() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/repo/src/main.rs")
        var closed = false
        controller.onClose = { _ in closed = true }
        escape(controller)
        #expect(closed)
    }

    @Test("Escape with changes not saved asks first, and a no keeps it open")
    func escapeAsks() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/repo/src/main.rs")
        controller.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        var asked = 0
        controller.askToSave = { _ in
            asked += 1
            return .cancel
        }
        var closed = false
        controller.onClose = { _ in closed = true }
        escape(controller)
        #expect(asked == 1)
        #expect(!closed)
        // And saying to save, saves and closes.
        controller.askToSave = { _ in .save }
        escape(controller)
        #expect(closed)
        #expect(try String(contentsOfFile: files.path + "/repo/src/main.rs", encoding: .utf8) == "xfn main() {}\n")
    }

    @Test("Escape puts the find bar away before it closes anything")
    func escapeAndFind() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/repo/src/main.rs")
        var closed = false
        controller.onClose = { _ in closed = true }
        controller.showFind(nil)
        controller.window?.makeFirstResponder(controller.editor)
        escape(controller)
        #expect(controller.findBar.isHidden)
        #expect(!closed)
        escape(controller)
        #expect(closed)
    }

    @Test("Save writes the file")
    func saving() throws {
        let files = try folder()
        let path = files.path + "/loose/notes.txt"
        let controller = try window(on: path)
        controller.editor.insertText("more ", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.saveDocument(nil)
        #expect(try String(contentsOfFile: path, encoding: .utf8) == "more notes\n")
        #expect(controller.window?.isDocumentEdited == false)
    }

    @Test("Open in Full Window makes it a window on the file's project, with what was typed still there")
    func promoting() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/repo/src/main.rs")
        #expect(controller.validateMenuItem(item(#selector(EditorWindowController.openInFullWindow(_:)))))
        controller.editor.insertText("// hi\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.openInFullWindow(nil)
        controller.window?.layoutIfNeeded()
        #expect(!controller.isQuickEdit)
        #expect(controller.workspace?.root == files.path + "/repo")
        #expect(!controller.sidebar.isHidden, "with the project's tree")
        let size = controller.window?.contentRect(forFrameRect: controller.window!.frame).size ?? .zero
        #expect(size.width >= 1000 && size.height >= 600)
        #expect(controller.sessionWindow()?.folder == files.path + "/repo", "and it is part of the session now")
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 100)) == "// hi\nfn main() {}\n")
        #expect(controller.currentTab.isDirty)
        #expect(controller.window?.subtitle.hasPrefix("repo") == true)
        // It is a window of the IDE now: Escape does not close it.
        var closed = false
        controller.onClose = { _ in closed = true }
        escape(controller)
        #expect(!closed)
        #expect(!controller.validateMenuItem(item(#selector(EditorWindowController.openInFullWindow(_:)))))
    }

    @Test("A file in no project becomes a full window with no folder")
    func promotingALooseFile() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/loose/notes.txt")
        // The scratch folder is not under the home folder, so the
        // search for a project goes up to the root and finds none.
        controller.openInFullWindow(nil)
        #expect(!controller.isQuickEdit)
        #expect(controller.workspace == nil)
        #expect(controller.sessionWindow()?.path == files.path + "/loose/notes.txt")
    }

    @Test("The app is told when a Quick Edit window becomes a full one")
    func promotionIsAnnounced() throws {
        let files = try folder()
        let controller = try window(on: files.path + "/repo/README.md")
        var told = 0
        controller.onStateChange = { told += 1 }
        controller.openInFullWindow(nil)
        #expect(told > 0, "the session has a new window to record")
    }

    /// A window of the IDE on the folder at `root`, in the engine
    /// `session`.
    private func folderWindow(on root: String, in session: EngineSession) throws -> EditorWindowController {
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1100, height: 720)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        let workspace = try Workspace.open(path: root, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    @Test("Open in Full Window puts the file in the window already on its folder, as a tab, and makes no second one")
    func promotingIntoTheFoldersWindow() throws {
        let files = try folder()
        let quick = try window(on: files.path + "/repo/src/main.rs")
        let home = try folderWindow(on: files.path + "/repo", in: quick.editorDocument.session)
        home.openFile("README.md")
        var askedAbout: [String] = []
        quick.windowOnFolder = { path in
            askedAbout.append(path)
            return home
        }
        var promoted = 0
        quick.onPromote = { _ in promoted += 1 }
        var closed = false
        quick.onClose = { _ in closed = true }
        quick.editor.insertText("// hi\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        let document = quick.editorDocument.id

        quick.openInFullWindow(nil)

        #expect(askedAbout == [files.path + "/repo/src/main.rs"], "it asks for a window on the file's folder")
        #expect(closed, "the Quick Edit window has gone: there is one window on the project, not two")
        #expect(home.tabs.map(\.title) == ["README.md", "main.rs"])
        #expect(home.currentTab.id == document, "the same document, shown")
        #expect(home.currentTab.isDirty, "with what was typed, which nothing asked to save")
        #expect(try home.editorDocument.text(in: TextRange(start: 0, end: 100)) == "// hi\nfn main() {}\n")
        #expect(home.fileTree.tree.selected?.path == "src/main.rs", "and the tree is on it")
        #expect(promoted == 0, "no window became a window of the IDE")
    }

    @Test("With no window on the folder, it becomes that window itself")
    func promotingWithNoWindowOnTheFolder() throws {
        let files = try folder()
        let quick = try window(on: files.path + "/repo/src/main.rs")
        quick.windowOnFolder = { _ in nil }
        var promoted = 0
        quick.onPromote = { _ in promoted += 1 }
        quick.openInFullWindow(nil)
        #expect(!quick.isQuickEdit)
        #expect(quick.workspace?.root == files.path + "/repo")
        #expect(promoted == 1)
    }
}
