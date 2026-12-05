import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A folder of files made for one test and removed after it.
@MainActor
final class TestFolder {
    let path: String

    /// A folder holding `files`: each a path under it and its text.
    init(_ files: [String: String]) throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-ui-folder-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        // As the engine names it, with no links on the way.
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        path = String(cString: real)
        for (name, text) in files {
            try write(text, to: name)
        }
    }

    func write(_ text: String, to name: String) throws {
        let file = URL(fileURLWithPath: path).appendingPathComponent(name)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: file)
    }

    deinit {
        try? FileManager.default.removeItem(atPath: path)
    }
}

/// A window on a folder: the folder's tree beside the panes, and what
/// clicking in it does.
@MainActor
@Suite("Sidebar")
struct SidebarTests {
    private func sample() throws -> TestFolder {
        try TestFolder([
            ".gitignore": "build/\n",
            "build/out.o": "",
            "src/main.rs": "fn main() {}\n",
            "src/lib.rs": "pub fn lib() {}\n",
            "README.md": "# sample\n",
        ])
    }

    /// A window on a new empty document, in an engine that knows where
    /// the folder is, and the folder opened in it.
    private func window(on folder: TestFolder) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 900, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func names(_ controller: EditorWindowController) -> [String] {
        controller.fileTree.tree.rows.map(\.entry.name)
    }

    private func middle(_ rect: CGRect) -> CGPoint {
        CGPoint(x: rect.midX, y: rect.midY)
    }

    @Test("A window with no folder has no sidebar")
    func noFolder() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession()), contentSize: NSSize(width: 900, height: 500)
        )
        controller.window?.layoutIfNeeded()
        #expect(controller.sidebar.isHidden)
        #expect(controller.grid.frame.minX == 0)
        #expect(controller.workspace == nil)
    }

    @Test("A window on a folder shows the folder's tree beside the panes")
    func folder() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        #expect(!controller.sidebar.isHidden)
        #expect(names(controller) == ["build", "src", ".gitignore", "README.md"])
        #expect(controller.fileTree.tree.rows.map(\.entry.ignored) == [true, false, false, false])
        #expect(controller.sidebar.frame.width == EditorWindowController.sidebarWidth)
        #expect(controller.grid.frame.minX >= controller.sidebar.frame.maxX)
        #expect(controller.grid.frame.maxX == 900)
        #expect(controller.workspace?.root == folder.path)
    }

    @Test("Clicking a folder opens it, and clicking it again closes it")
    func clickingAFolder() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(1)))
        #expect(names(controller) == ["build", "src", "lib.rs", "main.rs", ".gitignore", "README.md"])
        #expect(controller.tabs.count == 1, "a folder is not a document")
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(1)))
        #expect(names(controller) == ["build", "src", ".gitignore", "README.md"])
    }

    @Test("Clicking a file opens it in a tab, in place of an untouched empty document")
    func clickingAFile() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(3)))
        #expect(controller.tabs.map(\.title) == ["README.md"], "the empty document it started with has gone")
        #expect(controller.currentTab.path == folder.path + "/README.md")
        #expect(controller.window?.firstResponder === controller.editor, "and the keyboard is in the file")
        // Another file is another tab.
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(1)))
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(3)))
        #expect(controller.tabs.map(\.title) == ["README.md", "main.rs"])
        // A file that is already a tab is shown, not opened twice.
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(5)))
        #expect(controller.tabs.map(\.title) == ["README.md", "main.rs"])
        #expect(controller.currentTab.title == "README.md")
    }

    @Test("The file that is showing is the one selected in the tree")
    func selectionFollows() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.open(try EditorDocument.open(path: folder.path + "/src/lib.rs", in: controller.editorDocument.session))
        #expect(controller.fileTree.tree.selected?.path == "src/lib.rs")
        #expect(names(controller).contains("lib.rs"), "its folder was opened to show it")
        controller.open(try EditorDocument.open(path: folder.path + "/README.md", in: controller.editorDocument.session))
        #expect(controller.fileTree.tree.selected?.path == "README.md")
        controller.select(controller.tabs[1])
        #expect(controller.fileTree.tree.selected?.path == "src/lib.rs")
    }

    @Test("Toggle Sidebar hides the tree and gives the panes its room, and brings it back")
    func toggling() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let window = try #require(controller.window)
        controller.toggleSidebar(nil)
        window.layoutIfNeeded()
        #expect(controller.sidebar.isHidden)
        #expect(controller.grid.frame.minX == 0)
        controller.toggleSidebar(nil)
        window.layoutIfNeeded()
        #expect(!controller.sidebar.isHidden)
        #expect(controller.grid.frame.minX >= EditorWindowController.sidebarWidth)
    }

    @Test("The keys move through the tree: up and down, into and out of folders, and Return opens")
    func keys() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let tree = controller.fileTree
        tree.move(.down)
        tree.move(.down)
        #expect(tree.tree.selected?.path == "src")
        tree.move(.right)
        #expect(names(controller).contains("main.rs"), "Right opens a folder")
        tree.move(.right)
        #expect(tree.tree.selected?.path == "src/lib.rs", "and then goes into it")
        tree.move(.left)
        #expect(tree.tree.selected?.path == "src", "Left goes out to the folder")
        tree.move(.left)
        #expect(!names(controller).contains("main.rs"), "and then closes it")
        tree.move(.right)
        tree.move(.down)
        tree.move(.down)
        #expect(tree.tree.selected?.path == "src/main.rs")
        tree.activateSelection()
        #expect(controller.currentTab.title == "main.rs")
    }

    @Test("Looking again shows what has changed on disk")
    func reloading() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        try folder.write("", to: "NEW.txt")
        controller.reloadFolder()
        #expect(names(controller) == ["build", "src", ".gitignore", "NEW.txt", "README.md"])
    }

    @Test("The window says which folder it is on")
    func subtitle() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let name = URL(fileURLWithPath: folder.path).lastPathComponent
        #expect(controller.window?.subtitle.hasPrefix(name) == true)
    }

    @Test("The session records the folder, with or without a document open")
    func session() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let empty = try #require(controller.sessionWindow())
        #expect(empty.folder == folder.path)
        #expect(empty.path == nil && empty.draft == nil && empty.tabs.isEmpty)
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(3)))
        let saved = try #require(controller.sessionWindow())
        #expect(saved.folder == folder.path)
        #expect(saved.path == folder.path + "/README.md")
    }

    // MARK: The tree and the width, kept

    /// Presses the mouse on the sidebar's edge, drags it `dx` to the
    /// right, and lets go.
    private func drag(_ controller: EditorWindowController, by dx: CGFloat) throws {
        let handle = controller.sidebarHandle
        let window = try #require(handle.window)
        let start = handle.convert(CGPoint(x: handle.bounds.midX, y: handle.bounds.midY), to: nil)
        for (type, x) in [(NSEvent.EventType.leftMouseDown, start.x), (.leftMouseDragged, start.x + dx / 2),
                          (.leftMouseDragged, start.x + dx), (.leftMouseUp, start.x + dx)] {
            let event = try #require(NSEvent.mouseEvent(
                with: type, location: CGPoint(x: x, y: start.y), modifierFlags: [], timestamp: 0,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
            ))
            switch type {
            case .leftMouseDown: handle.mouseDown(with: event)
            case .leftMouseDragged: handle.mouseDragged(with: event)
            default: handle.mouseUp(with: event)
            }
        }
        window.layoutIfNeeded()
    }

    @Test("The sidebar's edge is a handle: dragging it widens the tree and narrows the panes")
    func dragging() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        #expect(!controller.sidebarHandle.isHidden)
        #expect(abs(controller.sidebarHandle.frame.midX - controller.sidebar.frame.maxX) <= 4, "on the edge")
        try drag(controller, by: 60)
        #expect(controller.sidebar.frame.width == EditorWindowController.sidebarWidth + 60)
        #expect(controller.grid.frame.minX >= controller.sidebar.frame.maxX)
        #expect(controller.grid.frame.maxX == 900)
        try drag(controller, by: -100)
        #expect(controller.sidebar.frame.width == EditorWindowController.sidebarWidth - 40)
    }

    @Test("The sidebar is dragged no narrower or wider than its bounds")
    func draggingBounds() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let widths = Session.Window.sidebarWidths
        try drag(controller, by: -2000)
        #expect(Double(controller.sidebar.frame.width) == widths.lowerBound)
        try drag(controller, by: 4000)
        #expect(Double(controller.sidebar.frame.width) == widths.upperBound)
    }

    @Test("A sidebar dragged wider grows with the text, as the usual one does")
    func draggedAndScaled() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        try drag(controller, by: 60)
        controller.theme = controller.theme.withFontSize(controller.theme.font.pointSize * 1.5)
        controller.window?.layoutIfNeeded()
        #expect(controller.sidebar.frame.width == 450)
        // Dragged while it is bigger, it is kept as wide as it would be
        // at the usual size.
        try drag(controller, by: 30)
        #expect(controller.sidebar.frame.width == 480)
        #expect(controller.sessionWindow()?.sidebarWidth == 320)
    }

    @Test("The handle goes with the side: there for every panel in it, gone while it is put away")
    func handleHidden() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.toggleSidebar(nil)
        #expect(controller.sidebarHandle.isHidden)
        controller.toggleSidebar(nil)
        #expect(!controller.sidebarHandle.isHidden)
        for mode in [EditorWindowController.SideMode.search, .changes, .flows] {
            controller.showSide(mode)
            controller.window?.layoutIfNeeded()
            #expect(!controller.sidebarHandle.isHidden, "\(mode)")
            #expect(abs(controller.sidebarHandle.frame.midX - controller.sidebar.frame.maxX) <= 4, "on the edge: \(mode)")
            controller.leaveSide(mode)
        }
        #expect(!controller.sidebarHandle.isHidden)
    }

    // MARK: The panels in the tree's place, each as wide as it was dragged

    @Test("Each panel in the side drags wider or narrower, and keeps its own width")
    func panelsDrag() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.showSide(.search)
        controller.window?.layoutIfNeeded()
        #expect(controller.searchPanel.frame.width == EditorWindowController.searchWidth)
        try drag(controller, by: 80)
        #expect(controller.searchPanel.frame.width == EditorWindowController.searchWidth + 80)
        #expect(controller.grid.frame.minX >= controller.searchPanel.frame.maxX)
        controller.showSide(.changes)
        controller.window?.layoutIfNeeded()
        #expect(controller.changesPanel.frame.width == EditorWindowController.changesWidth, "its own, not the search's")
        try drag(controller, by: -60)
        #expect(controller.changesPanel.frame.width == EditorWindowController.changesWidth - 60)
        controller.showSide(.flows)
        controller.window?.layoutIfNeeded()
        try drag(controller, by: 4000)
        #expect(Double(controller.flowPanel.frame.width) == Session.Window.sidebarWidths.upperBound, "within bounds")
        controller.showSide(.search)
        controller.window?.layoutIfNeeded()
        #expect(controller.searchPanel.frame.width == EditorWindowController.searchWidth + 80, "as it was left")
        controller.leaveSide(.search)
        controller.window?.layoutIfNeeded()
        #expect(controller.sidebar.frame.width == EditorWindowController.sidebarWidth, "the tree's untouched")
    }

    @Test("A panel dragged wider grows with the text, as the tree does")
    func panelDraggedAndScaled() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.showSide(.changes)
        controller.window?.layoutIfNeeded()
        try drag(controller, by: 20)
        controller.theme = controller.theme.withFontSize(controller.theme.font.pointSize * 1.5)
        controller.window?.layoutIfNeeded()
        #expect(controller.changesPanel.frame.width == (EditorWindowController.changesWidth + 20) * 1.5)
        #expect(controller.sessionWindow()?.panelWidths == Session.PanelWidths(changes: Double(EditorWindowController.changesWidth + 20)))
    }

    @Test("The session keeps each panel's dragged width, and says nothing of one at its usual width")
    func sessionKeepsPanels() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        #expect(controller.sessionWindow()?.panelWidths == nil)
        var changes = 0
        controller.onStateChange = { changes += 1 }
        controller.showSide(.search)
        controller.window?.layoutIfNeeded()
        let shown = changes
        try drag(controller, by: 40)
        #expect(changes > shown, "a drag is a change to the session")
        controller.showSide(.flows)
        controller.window?.layoutIfNeeded()
        try drag(controller, by: -30)
        let saved = try #require(controller.sessionWindow())
        #expect(saved.panelWidths == Session.PanelWidths(
            search: Double(EditorWindowController.searchWidth + 40), flows: Double(EditorWindowController.flowWidth - 30)
        ))
        #expect(saved.sidebarWidth == nil, "the tree was not dragged")
    }

    @Test("A window brought back has each panel as wide as it was, within bounds")
    func restoringPanels() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        var saved = Session.Window(folder: folder.path, frame: Session.Frame(x: 100, y: 100, width: 900, height: 500))
        saved.panelWidths = Session.PanelWidths(search: 410, changes: 5)
        controller.restore(saved)
        controller.showSide(.search)
        controller.window?.layoutIfNeeded()
        #expect(controller.searchPanel.frame.width == 410)
        controller.showSide(.changes)
        controller.window?.layoutIfNeeded()
        #expect(Double(controller.changesPanel.frame.width) == Session.Window.sidebarWidths.lowerBound)
        controller.showSide(.flows)
        controller.window?.layoutIfNeeded()
        #expect(controller.flowPanel.frame.width == EditorWindowController.flowWidth, "one not said is at its usual width")
    }

    @Test("A window with no folder has no handle")
    func noFolderNoHandle() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession()), contentSize: NSSize(width: 900, height: 500)
        )
        controller.window?.layoutIfNeeded()
        #expect(controller.sidebarHandle.isHidden)
    }

    @Test("The session records the folders open in the tree and a width the sidebar was dragged to")
    func sessionKeepsTree() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let untouched = try #require(controller.sessionWindow())
        #expect(untouched.treeOpen == nil, "nothing open, nothing said")
        #expect(untouched.sidebarWidth == nil, "the usual width is not written down")
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(1)))
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(0)))
        try drag(controller, by: 50)
        let saved = try #require(controller.sessionWindow())
        #expect(saved.treeOpen == ["build", "src"], "in the order of the rows")
        #expect(saved.sidebarWidth == Double(EditorWindowController.sidebarWidth + 50))
    }

    @Test("Opening or closing a folder in the tree, or dragging the edge, is a change to the session")
    func tellsTheSession() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        var changes = 0
        controller.onStateChange = { changes += 1 }
        controller.fileTree.click(at: middle(controller.fileTree.rowFrame(1)))
        #expect(changes >= 1)
        let opened = changes
        controller.fileTree.tree.select(0)
        #expect(changes == opened, "moving the selection is not")
        try drag(controller, by: 20)
        #expect(changes > opened)
    }

    @Test("A window brought back opens the folders that were open, and is as wide as it was")
    func restoring() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        var saved = Session.Window(folder: folder.path, frame: Session.Frame(x: 100, y: 100, width: 900, height: 500))
        saved.treeOpen = ["src", "build"]
        saved.sidebarWidth = 320
        controller.restore(saved)
        controller.window?.layoutIfNeeded()
        #expect(names(controller) == ["build", "out.o", "src", "lib.rs", "main.rs", ".gitignore", "README.md"])
        #expect(controller.sidebar.frame.width == 320)
        #expect(controller.sessionWindow()?.treeOpen == ["build", "src"])
        #expect(controller.sessionWindow()?.sidebarWidth == 320)
    }

    @Test("A width from outside is kept within bounds when it is put back")
    func restoringNonsense() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        var saved = Session.Window(folder: folder.path, frame: Session.Frame(x: 100, y: 100, width: 900, height: 500))
        saved.sidebarWidth = 5
        controller.restore(saved)
        controller.window?.layoutIfNeeded()
        #expect(Double(controller.sidebar.frame.width) == Session.Window.sidebarWidths.lowerBound)
    }
}
