import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A tab to a window of its own: dragged off every tab bar and let go,
/// or by Move Tab to New Window.
@MainActor
@Suite("Tab to a window of its own")
struct TabToWindowTests {
    /// The windows a test's `newWindow` made, in order.
    @MainActor
    private final class Made {
        var windows: [EditorWindowController] = []
    }

    private func prepare(_ controller: EditorWindowController, making made: Made) {
        // No test may put the real alert up.
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        // A plain shell: the tests are not about anybody's login files.
        controller.taskShell = "/bin/sh"
        // Only the windows a test makes are anywhere to drop a tab.
        controller.tabDropTargets = { [] }
        // As the app makes a window: on the document it is handed.
        controller.newWindow = { [weak made] document in
            let fresh = EditorWindowController(document: document, contentSize: NSSize(width: 500, height: 300))
            fresh.askToSave = { info in
                Issue.record("asked about \(info.name), which no test said to expect")
                return .cancel
            }
            fresh.taskShell = "/bin/sh"
            fresh.tabDropTargets = { [] }
            made?.windows.append(fresh)
            return fresh
        }
    }

    /// A window on a folder of `files`, with nothing open in it yet.
    private func window(_ files: [String: String], making made: Made) throws -> (EditorWindowController, TestFolder) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 900, height: 500)
        )
        prepare(controller, making: made)
        let folder = try TestFolder(files)
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.setFrameOrigin(.zero)
        controller.window?.layoutIfNeeded()
        return (controller, folder)
    }

    /// A window on no folder, with a document of each of `texts`.
    private func window(texts: [String], making made: Made, at origin: NSPoint = .zero) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: texts[0]), contentSize: NSSize(width: 900, height: 400)
        )
        for text in texts.dropFirst() {
            controller.open(try EditorDocument.untitled(in: session, text: text))
        }
        prepare(controller, making: made)
        controller.window?.setFrameOrigin(origin)
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func text(_ tab: WindowTab) throws -> String {
        try tab.document.text(in: TextRange(start: 0, end: 100_000))
    }

    private func texts(_ controller: EditorWindowController) -> [String] {
        controller.tabs.map { (try? text($0)) ?? "?" }
    }

    /// Waits for `done`, for as long as 30 s, and returns as soon as it
    /// is so.
    private func wait(until done: () -> Bool) async throws {
        for _ in 0..<3000 where !done() {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    /// Sends the bar a press, drags, or a release at `point`, a point in
    /// the bar's own terms.
    private func mouse(_ bar: TabBarView, _ type: NSEvent.EventType, at point: NSPoint) throws {
        let window = try #require(bar.window)
        let event = try #require(NSEvent.mouseEvent(
            with: type, location: bar.convert(point, to: nil), modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        switch type {
        case .leftMouseDown: bar.mouseDown(with: event)
        case .leftMouseDragged: bar.mouseDragged(with: event)
        default: bar.mouseUp(with: event)
        }
    }

    /// Presses at `from`, drags to `to` in a few steps, and lets go.
    private func drag(_ bar: TabBarView, from: NSPoint, to: NSPoint) throws {
        try mouse(bar, .leftMouseDown, at: from)
        for step in 1...4 {
            let part = CGFloat(step) / 4
            try mouse(bar, .leftMouseDragged, at: NSPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
        }
        try mouse(bar, .leftMouseUp, at: to)
    }

    /// Where on the screen `point`, in the bar's terms, is.
    private func screen(_ point: NSPoint, of bar: TabBarView) throws -> NSPoint {
        try #require(bar.window).convertPoint(toScreen: bar.convert(point, to: nil))
    }

    private let longNotes = (1...300).map { "line \($0)" }.joined(separator: "\n") + "\n"

    @Test("A tab let go of off every tab bar becomes a window on the same folder, with its unsaved text, its undo, its caret, and its scroll")
    func tornOff() throws {
        let made = Made()
        let (source, folder) = try window(["notes.txt": longNotes, "other.txt": "other\n"], making: made)
        source.openFile("other.txt")
        source.openFile("notes.txt")
        try #require(source.tabs.map(\.title) == ["other.txt", "notes.txt"])
        let moving = source.tabs[1]
        // Typed in, so unsaved, with the caret and the scroll somewhere
        // of their own.
        try moving.document.move(.documentStart)
        for _ in 0..<40 { try moving.document.move(.down) }
        source.editor.insertText("new ", replacementRange: NSRange(location: NSNotFound, length: 0))
        source.window?.layoutIfNeeded()
        source.editor.scrollOffset = CGPoint(x: 0, y: 420)
        let caret = try moving.document.info().caret
        let scroll = source.editor.scrollOffset
        try #require(scroll.y > 0, "the text is long enough to scroll")
        let edited = try text(moving)
        #expect(moving.isDirty)
        var changed = 0
        source.onStateChange = { changed += 1 }

        // Well off the window, and off any other.
        let drop = NSPoint(x: 1300, y: 640)
        source.dropTab(1, at: drop)

        let fresh = try #require(made.windows.first, "a window was asked for")
        #expect(made.windows.count == 1)
        #expect(source.tabs.map(\.title) == ["other.txt"])
        #expect(fresh.tabs.count == 1, "nothing in the new window but the tab")
        #expect(fresh.tabs.first === moving, "the same tab, not a copy")
        #expect(fresh.currentTab === moving)
        #expect(fresh.editorDocument.id == moving.id)
        #expect(fresh.workspace?.root == source.workspace?.root, "on the same folder")
        #expect(try text(moving) == edited)
        #expect(moving.isDirty, "still unsaved")
        #expect(try fresh.editorDocument.info().caret == caret)
        #expect(fresh.editor.scrollOffset == scroll)
        // As big as the window it came from, where it was let go.
        let frame = try #require(fresh.window?.frame)
        #expect(frame.size == source.window?.frame.size)
        #expect(frame == EditorWindowController.tornOffFrame(size: frame.size, droppedAt: drop, within: EditorWindowController.screenArea(at: drop)))
        #expect(changed > 0, "the session hears that the tab left")
        // What was typed can still be taken back, in its new window.
        fresh.editor.undo(nil)
        #expect(try text(moving) == longNotes)
        // And typing goes to the same document.
        fresh.editor.insertText("!", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(try text(moving).contains("!line 41"))
        // Closing the window it left takes nothing of it away.
        source.window?.close()
        #expect(try text(moving).contains("!line 41"))
        _ = folder
    }

    @Test("The new window is part of the saved session, and the one the tab left no longer has it")
    func session() throws {
        let made = Made()
        let (source, folder) = try window(["notes.txt": "notes\n", "other.txt": "other\n"], making: made)
        source.openFile("other.txt")
        source.openFile("notes.txt")
        let fresh = try #require(source.moveToNewWindow(source.tabs[1], at: NSPoint(x: 1300, y: 640)))
        #expect(fresh !== source)
        #expect(!fresh.isTransient)
        let saved = try #require(fresh.sessionWindow())
        let root = try #require(source.workspace?.root)
        #expect(saved.path == root + "/notes.txt")
        #expect(saved.folder == root)
        #expect(saved.tabs.isEmpty, "one document to bring back")
        let frame = try #require(fresh.window?.frame)
        #expect(saved.frame == Session.Frame(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height))
        let left = try #require(source.sessionWindow())
        #expect(left.path == root + "/other.txt")
        #expect(left.tabs.isEmpty)
        #expect(left.folder == root)
        _ = folder
    }

    @Test("A tab dragged down off its bar and let go of over its own window's text becomes a window too")
    func draggedOffTheBar() throws {
        let made = Made()
        let source = try window(texts: ["one", "two", "three"], making: made)
        let bar = source.tabBar
        let frames = bar.tabFrames()
        try #require(frames.count == 3)
        let to = NSPoint(x: frames[1].midX + 30, y: frames[1].midY + 200)
        let drop = try screen(to, of: bar)
        try drag(bar, from: NSPoint(x: frames[1].midX, y: frames[1].midY), to: to)
        let fresh = try #require(made.windows.first, "a window was asked for")
        #expect(texts(source) == ["one", "three"])
        #expect(texts(fresh) == ["two"])
        #expect(fresh.workspace == nil, "no folder to be on")
        let frame = try #require(fresh.window?.frame)
        #expect(frame == EditorWindowController.tornOffFrame(size: frame.size, droppedAt: drop, within: EditorWindowController.screenArea(at: drop)))
    }

    @Test("A tab let go of over another window's text becomes a window, and on its bar still goes to that window")
    func overAnotherWindow() throws {
        let made = Made()
        let source = try window(texts: ["one", "two", "three"], making: made)
        let target = try window(texts: ["x", "y"], making: made, at: NSPoint(x: 1200, y: 0))
        source.tabDropTargets = { [target] }
        let bar = target.tabBar
        source.dropTab(0, at: try screen(NSPoint(x: 100, y: 300), of: bar))
        #expect(texts(source) == ["two", "three"])
        #expect(texts(target) == ["x", "y"], "the window it was let go over is left alone")
        #expect(made.windows.count == 1)
        #expect(texts(try #require(made.windows.first)) == ["one"])

        let targetFrames = bar.tabFrames()
        source.dropTab(0, at: try screen(NSPoint(x: targetFrames[1].minX + 2, y: targetFrames[1].midY), of: bar))
        #expect(texts(source) == ["three"])
        #expect(texts(target) == ["x", "two", "y"])
        #expect(made.windows.count == 1, "no window was made for that one")
    }

    @Test("A window's only tab taken out is the window moved: none is made, and none is left empty")
    func onlyTab() throws {
        let made = Made()
        let source = try window(texts: ["only"], making: made)
        var closed = false
        source.onClose = { _ in closed = true }
        var changed = 0
        source.onStateChange = { changed += 1 }
        let tab = source.tabs[0]
        let size = try #require(source.window?.frame.size)
        let drop = NSPoint(x: 700, y: 500)
        let landed = source.moveToNewWindow(tab, at: drop)
        #expect(landed === source)
        #expect(made.windows.isEmpty)
        #expect(!closed)
        #expect(source.tabs.count == 1)
        #expect(source.tabs[0] === tab)
        #expect(source.window?.frame == EditorWindowController.tornOffFrame(size: size, droppedAt: drop, within: EditorWindowController.screenArea(at: drop)))
        #expect(changed > 0, "the session hears where the window is now")
    }

    @Test("A task's tab taken out to a window of its own goes on running, and showing what the task prints, there")
    func runningTask() async throws {
        let made = Made()
        let (source, folder) = try window([
            // Still running when the tab is moved, however slowly a
            // busy machine gets there: it goes on when told to.
            "Makefile": "slow:\n\t@echo started; while [ ! -f go ]; do sleep 0.1; done; echo later\n",
            "notes.txt": "x\n",
        ], making: made)
        source.openFile("notes.txt")
        let items = source.taskItems()
        try #require(items.count == 1, "the window offers \(items.count) tasks")
        items[0].run()
        try await wait { (try? text(source.currentTab))?.contains("started") == true }
        let tab = source.currentTab
        let fresh = try #require(source.moveToNewWindow(tab, at: NSPoint(x: 1300, y: 640)))
        #expect(fresh !== source)
        #expect(!source.isRunningTask)
        #expect(fresh.isRunningTask, "the task went with its tab")
        try "".write(toFile: folder.path + "/go", atomically: true, encoding: .utf8)
        try await wait { fresh.isRunningTask == false }
        #expect(try text(tab) == "$ make slow\nstarted\nlater\n\n[finished]\n")
        #expect(fresh.tabs.count == 1)
        #expect(source.tabs.map(\.title) == ["notes.txt"])
        _ = folder
    }

    @Test("Move Tab to New Window takes the tab that is showing, and is off while the window has one tab")
    func command() throws {
        let made = Made()
        let command = try #require(MainMenu.commands.first { $0.id == "tab.to_new_window" })
        #expect(command.title == "Move Tab to New Window")
        let menuBar = MainMenu.build(keymap: Keymap(defaults: MainMenu.keymapDefaults, file: nil))
        let alone = try window(texts: ["only"], making: made)
        #expect(MainMenu.run("tab.to_new_window", in: menuBar, from: alone.editor) == .notNow)
        #expect(made.windows.isEmpty)

        let source = try window(texts: ["one", "two", "three"], making: made)
        source.select(source.tabs[1])
        #expect(MainMenu.run("tab.to_new_window", in: menuBar, from: source.editor) == .ran)
        #expect(texts(source) == ["one", "three"])
        let fresh = try #require(made.windows.first)
        #expect(texts(fresh) == ["two"])
        #expect(fresh.window?.frame.size == source.window?.frame.size)
        // Down to one tab: off again.
        #expect(MainMenu.run("tab.to_new_window", in: menuBar, from: source.editor) == .ran)
        #expect(MainMenu.run("tab.to_new_window", in: menuBar, from: source.editor) == .notNow)
        #expect(made.windows.count == 2)
    }

    @Test("With nothing to make a window, and in a window that is being waited on, a tab stays where it is")
    func nowhereToGo() throws {
        let made = Made()
        let source = try window(texts: ["one", "two"], making: made)
        source.newWindow = nil
        source.dropTab(0, at: NSPoint(x: 1300, y: 640))
        #expect(source.moveToNewWindow(source.tabs[0]) == nil)
        #expect(texts(source) == ["one", "two"])

        let waited = try window(texts: ["one", "two"], making: made)
        waited.isTransient = true
        #expect(waited.moveToNewWindow(waited.tabs[0]) == nil)
        #expect(texts(waited) == ["one", "two"])
        #expect(made.windows.isEmpty)
    }

    @Test("The window is put with its title bar under the pointer, and kept on the screen it was let go on")
    func frame() {
        let size = CGSize(width: 800, height: 500)
        let grip = EditorWindowController.tornOffGrip
        // The pointer holds it a little in from its top left corner.
        let open = EditorWindowController.tornOffFrame(size: size, droppedAt: CGPoint(x: 1000, y: 700), within: nil)
        #expect(open.size == size)
        #expect(open.minX == 1000 - grip.width)
        #expect(open.maxY == 700 + grip.height)
        #expect(grip.width > 0 && grip.height > 0 && grip.height < 30, "inside the title bar")

        let screen = CGRect(x: 0, y: 40, width: 1440, height: 860)
        // Room for it: as let go.
        let inside = EditorWindowController.tornOffFrame(size: size, droppedAt: CGPoint(x: 400, y: 700), within: screen)
        #expect(inside == EditorWindowController.tornOffFrame(size: size, droppedAt: CGPoint(x: 400, y: 700), within: nil))
        // Off the right and the top, the left and the bottom: moved in.
        let topRight = EditorWindowController.tornOffFrame(size: size, droppedAt: CGPoint(x: 1430, y: 895), within: screen)
        #expect(topRight == CGRect(x: 640, y: 400, width: 800, height: 500))
        let bottomLeft = EditorWindowController.tornOffFrame(size: size, droppedAt: CGPoint(x: 10, y: 60), within: screen)
        #expect(bottomLeft == CGRect(x: 0, y: 40, width: 800, height: 500))
        // Bigger than the screen: its title bar is what stays on.
        let big = EditorWindowController.tornOffFrame(size: CGSize(width: 2000, height: 1200), droppedAt: CGPoint(x: 700, y: 500), within: screen)
        #expect(big == CGRect(x: 0, y: -300, width: 2000, height: 1200))
    }
}
