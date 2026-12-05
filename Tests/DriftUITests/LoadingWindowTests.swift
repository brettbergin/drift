import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A large file in a window: its tab and first lines are up at once, a
/// thin bar says how far the reading has got, nothing can be typed
/// until it is all there, and the view is where it was when it is.
@MainActor
@Suite("Loading a large file in a window")
struct LoadingWindowTests {
    /// A file of numbered lines, `bytes` long or a little more, in a
    /// folder of its own, and its text.
    private func file(bytes: Int) throws -> (path: String, text: String) {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-loading-window-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        var text = ""
        var number = 0
        while text.utf8.count < bytes {
            text += "line \(number) of a file that is read behind its window\n"
            number += 1
        }
        let file = directory.appendingPathComponent("big.txt")
        try Data(text.utf8).write(to: file)
        return (file.path, text)
    }

    private func remove(_ path: String) {
        try? FileManager.default.removeItem(atPath: (path as NSString).deletingLastPathComponent)
    }

    /// A window on an empty document, and the engine both are in.
    private func window() throws -> (EditorWindowController, EngineSession) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 700, height: 400)
        )
        controller.window?.layoutIfNeeded()
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        return (controller, session)
    }

    private func type(_ text: String, in view: EditorView) {
        view.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    /// Asks after the window's loads, as its timer does, until none is
    /// left, for as long as 30 s.
    private func finish(_ controller: EditorWindowController) throws {
        let started = Date()
        while controller.isLoading {
            controller.pollLoading()
            try #require(Date().timeIntervalSince(started) < 30, "the load did not end")
            Thread.sleep(forTimeInterval: 0.002)
        }
    }

    @Test("A loading file has its tab and its first lines up at once, with a bar that says how far it has got")
    func upAtOnce() throws {
        let (path, whole) = try file(bytes: 2 << 20)
        defer { remove(path) }
        let (controller, session) = try window()
        let document = try EditorDocument.open(path: path, in: session, behindFrom: 1024)
        let tab = controller.openInPlaceOfBlank(document)
        #expect(controller.tabs.map(\.id) == [document.id])
        #expect(controller.currentTab === tab)
        #expect(controller.isLoading)
        let editor = controller.editor
        #expect(editor.document.id == document.id)
        let wholeLines = UInt64(whole.split(separator: "\n", omittingEmptySubsequences: false).count)
        #expect(editor.lines > 100 && editor.lines < wholeLines, "the first lines, and only those")
        #expect(try editor.document.text(in: TextRange(start: 0, end: 6)) == "line 0")
        let fraction = try #require(editor.loadProgress)
        #expect(fraction >= 0 && fraction <= 1)
        let bar = try #require(editor.loadBarRect())
        #expect(bar.minX == 0 && bar.minY == 0, "along the top, from the left")
        #expect(bar.height > 0 && bar.height <= 3, "thin")
        #expect(abs(bar.width - editor.bounds.width * fraction) < 0.5)
        #expect(controller.statusText.contains("Loading big.txt"))
    }

    @Test("The bar is as long as what has been read is of the file")
    func barLength() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        let view = EditorView(document: document)
        view.frame = NSRect(x: 0, y: 0, width: 800, height: 400)
        #expect(view.loadBarRect() == nil)
        view.loadProgress = 0.25
        #expect(view.loadBarRect()?.width == 200)
        view.loadProgress = 1
        #expect(view.loadBarRect()?.width == 800)
        view.loadProgress = nil
        #expect(view.loadBarRect() == nil)
    }

    @Test("Nothing can be typed, pasted, or deleted while the file loads, and the caret still moves")
    func noEdits() throws {
        let (path, _) = try file(bytes: 2 << 20)
        defer { remove(path) }
        let (controller, session) = try window()
        controller.openInPlaceOfBlank(try EditorDocument.open(path: path, in: session, behindFrom: 1024))
        let editor = controller.editor
        let before = try editor.document.info()
        type("typed", in: editor)
        editor.doCommand(by: #selector(NSResponder.deleteForward(_:)))
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        let after = try editor.document.info()
        #expect(after.length == before.length)
        #expect(!after.dirty)
        #expect(try editor.document.text(in: TextRange(start: 0, end: 6)) == "line 0")
        editor.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(editor.caret.line == 1)
    }

    @Test("When the whole file is there the view is where it was, the bar is gone, and it can be typed in")
    func arrives() throws {
        let (path, whole) = try file(bytes: 2 << 20)
        defer { remove(path) }
        let (controller, session) = try window()
        controller.openInPlaceOfBlank(try EditorDocument.open(path: path, in: session, behindFrom: 1024))
        let editor = controller.editor
        try editor.document.setCursor(TextPosition(line: 60, column: 5))
        editor.documentDidChangeElsewhere()
        editor.scrollOffset.y = 50 * editor.lineHeight + 7
        let scrolled = editor.scrollOffset
        #expect(scrolled.y > 0)

        try finish(controller)
        #expect(!controller.isLoading)
        #expect(controller.editor === editor, "the same view, not another")
        #expect(editor.loadProgress == nil)
        #expect(editor.loadBarRect() == nil)
        #expect(editor.scrollOffset == scrolled)
        #expect(editor.caret == TextPosition(line: 60, column: 5))
        let wholeLines = UInt64(whole.split(separator: "\n", omittingEmptySubsequences: false).count)
        #expect(editor.lines == wholeLines)
        #expect(controller.currentTab.info?.loading == nil)
        #expect(!controller.statusText.contains("Loading"))
        type("x", in: editor)
        #expect(try editor.document.info().dirty)
        #expect(try editor.document.info().length == UInt64(whole.utf16.count) + 1)
    }

    @Test("A second pane on a loading file shows its bar too, and both have the whole file when it is there")
    func twoPanes() throws {
        let (path, whole) = try file(bytes: 2 << 20)
        defer { remove(path) }
        let (controller, session) = try window()
        controller.openInPlaceOfBlank(try EditorDocument.open(path: path, in: session, behindFrom: 1024))
        controller.splitRight(nil)
        controller.pollLoading()
        #expect(controller.editors.count == 2)
        if controller.isLoading {
            for editor in controller.editors { #expect(editor.loadProgress != nil) }
        }
        try finish(controller)
        let wholeLines = UInt64(whole.split(separator: "\n", omittingEmptySubsequences: false).count)
        for editor in controller.editors {
            #expect(editor.loadProgress == nil)
            #expect(editor.lines == wholeLines)
        }
    }

    @Test("The window asks after its loads by itself")
    func byItself() async throws {
        let (path, whole) = try file(bytes: 2 << 20)
        defer { remove(path) }
        let (controller, session) = try window()
        controller.openInPlaceOfBlank(try EditorDocument.open(path: path, in: session, behindFrom: 1024))
        for _ in 0..<3000 where controller.isLoading {
            try await Task.sleep(for: .milliseconds(10))
        }
        #expect(!controller.isLoading)
        let wholeLines = UInt64(whole.split(separator: "\n", omittingEmptySubsequences: false).count)
        #expect(controller.editor.lines == wholeLines)
    }

    @Test("Closing the tab of a loading file lets it go")
    func closing() throws {
        let (path, _) = try file(bytes: 2 << 20)
        defer { remove(path) }
        let (controller, session) = try window()
        let blank = controller.currentTab
        let tab = controller.open(try EditorDocument.open(path: path, in: session, behindFrom: 1024))
        #expect(controller.isLoading)
        controller.close(tab)
        #expect(controller.tabs.count == 1 && controller.currentTab === blank)
        controller.pollLoading()
        #expect(!controller.isLoading)
        #expect(!controller.statusText.contains("Loading"))
    }

    @Test("A small file is not loading: no bar, and it is typed in at once")
    func small() throws {
        let (path, whole) = try file(bytes: 2000)
        defer { remove(path) }
        let (controller, session) = try window()
        controller.openInPlaceOfBlank(try EditorDocument.open(path: path, in: session))
        #expect(!controller.isLoading)
        #expect(controller.editor.loadProgress == nil)
        #expect(controller.editor.loadBarRect() == nil)
        type("x", in: controller.editor)
        #expect(try controller.editor.document.info().length == UInt64(whole.utf16.count) + 1)
    }
}
