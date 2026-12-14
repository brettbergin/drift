import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A window's tabs: the documents open in it. A pane shows one of them,
/// and two panes can show two.
@MainActor
@Suite("Tabs")
struct WindowTabsTests {
    /// A window on a new document holding `text`, and the engine both
    /// are in.
    private func window(_ text: String = "one\n") throws -> (EditorWindowController, EngineSession) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: text), contentSize: NSSize(width: 700, height: 400)
        )
        controller.window?.layoutIfNeeded()
        // No test may put the real alert up: it would wait for someone
        // to press a button. A test that expects to be asked says what
        // the answer is.
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        return (controller, session)
    }

    private func text(_ view: EditorView) throws -> String {
        try view.document.text(in: TextRange(start: 0, end: 10000))
    }

    private func type(_ text: String, in view: EditorView) {
        view.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    @Test("A window starts with its document as its only tab")
    func oneTab() throws {
        let (controller, _) = try window()
        #expect(controller.tabs.count == 1)
        #expect(controller.tabs[0].id == controller.editorDocument.id)
        #expect(controller.currentTab === controller.tabs[0])
    }

    @Test("Opening another document adds a tab after the current one and shows it where the keyboard is")
    func opening() throws {
        let (controller, session) = try window("one\n")
        let first = controller.editorDocument.id
        let second = try EditorDocument.untitled(in: session, text: "two\n")
        let third = try EditorDocument.untitled(in: session, text: "three\n")
        controller.open(second)
        #expect(controller.tabs.map(\.id) == [first, second.id])
        #expect(controller.editorDocument.id == second.id)
        #expect(try text(controller.editor) == "two\n")
        #expect(controller.editors.count == 1, "a tab is not a pane")
        #expect(controller.window?.firstResponder === controller.editor)
        // After the current one, not at the end.
        controller.select(controller.tabs[0])
        controller.open(third)
        #expect(controller.tabs.map(\.id) == [first, third.id, second.id])
    }

    @Test("Opening a document that is already a tab shows it and adds nothing")
    func openingAgain() throws {
        let (controller, session) = try window("one\n")
        let first = controller.editorDocument.id
        let second = try EditorDocument.untitled(in: session, text: "two\n")
        controller.open(second)
        controller.select(controller.tabs[0])
        #expect(controller.editorDocument.id == first)
        controller.open(second)
        #expect(controller.tabs.count == 2)
        #expect(controller.editorDocument.id == second.id)
    }

    @Test("Each tab keeps its own caret")
    func ownCarets() throws {
        let (controller, session) = try window("one two three\n")
        try controller.editorDocument.setCursor(TextPosition(line: 0, column: 4))
        controller.editor.documentDidChangeElsewhere()
        controller.open(try EditorDocument.untitled(in: session, text: "other\ntext\n"))
        try controller.editorDocument.setCursor(TextPosition(line: 1, column: 2))
        controller.editor.documentDidChangeElsewhere()
        controller.select(controller.tabs[0])
        #expect(controller.editor.caret == TextPosition(line: 0, column: 4))
        controller.select(controller.tabs[1])
        #expect(controller.editor.caret == TextPosition(line: 1, column: 2))
    }

    @Test("Next and previous go round the tabs")
    func cycling() throws {
        let (controller, session) = try window()
        let first = controller.editorDocument.id
        let second = try EditorDocument.untitled(in: session, text: "two\n")
        let third = try EditorDocument.untitled(in: session, text: "three\n")
        controller.open(second)
        controller.open(third)
        #expect(controller.tabs.map(\.id) == [first, second.id, third.id])
        controller.selectNextTab(nil)
        #expect(controller.editorDocument.id == first, "round from the last to the first")
        controller.selectNextTab(nil)
        #expect(controller.editorDocument.id == second.id)
        controller.selectPreviousTab(nil)
        controller.selectPreviousTab(nil)
        #expect(controller.editorDocument.id == third.id, "and back round")
    }

    @Test("Two panes can show two documents")
    func twoDocumentsSideBySide() throws {
        let (controller, session) = try window("one\n")
        let first = controller.editorDocument.id
        let second = try EditorDocument.untitled(in: session, text: "two\n")
        controller.open(second)
        controller.select(controller.tabs[0])
        let left = controller.editor
        let right = try #require(controller.split(toward: .right))
        #expect(right.document.id == first, "a new pane shows what the pane it came from shows")
        controller.select(controller.tabs[1])
        #expect(controller.editors.map(\.document.id) == [first, second.id])
        #expect(controller.editors.first === left, "the other pane is as it was")
        #expect(try text(controller.editors[1]) == "two\n")
        #expect(controller.tabs.count == 2, "panes do not add tabs")
    }

    @Test("What is typed shows in other panes on the same document, and only there")
    func typingAcrossPanes() throws {
        let (controller, session) = try window("one\n")
        let second = try EditorDocument.untitled(in: session, text: "two\n")
        _ = try #require(controller.split(toward: .right))
        _ = try #require(controller.split(toward: .right))
        // Three panes: the first and the last on the first document,
        // the middle one on the second.
        controller.focus(toward: .left)
        controller.open(second)
        let panes = controller.editors
        #expect(panes.map(\.document.id) == [panes[0].document.id, second.id, panes[0].document.id])
        controller.window?.makeFirstResponder(panes[0])
        type("X", in: panes[0])
        #expect(try text(panes[2]) == "Xone\n")
        #expect(panes[2].document.state?.revision == panes[0].document.state?.revision, "the other pane has caught up")
        #expect(try text(panes[1]) == "two\n")
    }

    @Test("A pane that comes back to a document shows what was typed there meanwhile")
    func comingBack() throws {
        let (controller, session) = try window("one\n")
        let second = try EditorDocument.untitled(in: session, text: "two\n")
        let right = try #require(controller.split(toward: .right))
        // The right pane leaves the first document for the second...
        controller.open(second)
        controller.focus(toward: .left)
        type("X", in: controller.editor)
        // ...and comes back to it.
        controller.window?.makeFirstResponder(controller.editors[1])
        controller.select(controller.tabs[0])
        #expect(controller.editor === right, "the view it had on that document, with its caret and its scroll")
        #expect(controller.editor.document.state?.revision == controller.editors[0].document.state?.revision)
        #expect(try text(controller.editor) == "Xone\n")
    }

    @Test("Closing a tab shows its neighbor among each pane's own tabs where it showed, and closes a pane left with none")
    func closingATab() throws {
        let (controller, session) = try window("one\n")
        let first = controller.editorDocument.id
        let second = try EditorDocument.untitled(in: session)
        let third = try EditorDocument.untitled(in: session)
        controller.open(second)
        controller.open(third)
        controller.select(controller.tabs[1])
        _ = try #require(controller.split(toward: .right))
        // The new pane holds only what it shows; then the first tab too.
        controller.select(controller.tabs[0])
        controller.select(controller.tabs[1])
        #expect(controller.editors.map(\.document.id) == [second.id, second.id])
        #expect(controller.close(controller.tabs[1]))
        #expect(controller.tabs.map(\.id) == [first, third.id])
        #expect(controller.editors.map(\.document.id) == [third.id, first], "the tab beside it in each pane")
        // A pane left with nothing closes. The first has text never
        // saved.
        controller.askToSave = { _ in .discard }
        #expect(controller.close(controller.tabs[0]))
        #expect(controller.editors.map(\.document.id) == [third.id])
        #expect(controller.tabs.map(\.id) == [third.id])
    }

    @Test("A closed tab's document is closed in the engine")
    func closingClosesTheDocument() throws {
        let (controller, session) = try window()
        let second = try EditorDocument.untitled(in: session, text: "two\n")
        controller.open(second)
        // Text a document starts with counts as unsaved.
        controller.askToSave = { _ in .discard }
        #expect(controller.close(controller.tabs[1]))
        #expect(throws: EngineError.self) { try second.info() }
        // The one that is left is still open.
        #expect(try controller.editorDocument.info().name == "untitled")
    }

    @Test("Closing the only tab closes the window")
    func closingTheLastTab() throws {
        let (controller, _) = try window("")
        var closed = false
        controller.onClose = { _ in closed = true }
        #expect(controller.close(controller.tabs[0]))
        #expect(closed)
    }

    @Test("Close closes the pane when there are several, and the tab when there is one")
    func closeCommand() throws {
        let (controller, session) = try window()
        let first = controller.editorDocument.id
        controller.open(try EditorDocument.untitled(in: session))
        _ = try #require(controller.split(toward: .right))
        controller.closePane(nil)
        #expect(controller.editors.count == 1)
        #expect(controller.tabs.count == 2, "the pane went; its document is still open")
        controller.closePane(nil)
        #expect(controller.tabs.map(\.id) == [first])
        #expect(controller.editorDocument.id == first)
    }

    @Test("Closing a tab with unsaved changes asks, and Cancel keeps it")
    func closingAsks() throws {
        let (controller, session) = try window()
        let second = try EditorDocument.untitled(in: session)
        controller.open(second)
        type("unsaved", in: controller.editor)
        var asked: [String] = []
        controller.askToSave = { info in
            asked.append(info.name)
            return .cancel
        }
        #expect(!controller.close(controller.tabs[1]))
        #expect(asked == ["untitled"])
        #expect(controller.tabs.count == 2)
        controller.askToSave = { _ in .discard }
        #expect(controller.close(controller.tabs[1]))
        #expect(controller.tabs.count == 1)
    }

    @Test("A tab with nothing unsaved closes without asking")
    func closingCleanDoesNotAsk() throws {
        let (controller, session) = try window()
        controller.open(try EditorDocument.untitled(in: session))
        controller.askToSave = { _ in
            Issue.record("there is nothing to ask about")
            return .cancel
        }
        #expect(controller.close(controller.tabs[1]))
    }

    @Test("Closing the window asks about each tab with unsaved changes")
    func closingTheWindowAsks() throws {
        let (controller, session) = try window()
        type("a", in: controller.editor)
        controller.open(try EditorDocument.untitled(in: session))
        controller.open(try EditorDocument.untitled(in: session))
        type("c", in: controller.editor)
        var asked = 0
        controller.askToSave = { _ in
            asked += 1
            return .discard
        }
        let window = try #require(controller.window)
        #expect(controller.windowShouldClose(window))
        #expect(asked == 2, "the first and the third; the second has nothing unsaved")
        asked = 0
        controller.askToSave = { _ in
            asked += 1
            return .cancel
        }
        #expect(!controller.windowShouldClose(window))
        #expect(asked == 1, "a Cancel ends the asking")
    }

    @Test("Revert checks unsaved edits and applies only to the approved file revision")
    func confirmRevert() throws {
        let folder = try TestFolder(["notes.txt": "saved\n"])
        let (controller, session) = try window()
        let action = NSMenuItem(title: "Revert to Saved", action: #selector(EditorWindowController.revertDocumentToSaved(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(action))
        let file = folder.path + "/notes.txt"
        let doc = try EditorDocument.open(path: file, in: session)
        let tab = controller.open(doc)
        #expect(controller.validateMenuItem(action))
        var asked: [String] = []
        controller.askToRevert = { info in
            asked.append(info.name)
            return false
        }
        type("work ", in: controller.editor)
        let draft = try text(controller.editor)
        controller.revertDocumentToSaved(nil)
        #expect(asked == ["notes.txt"])
        #expect(try text(controller.editor) == draft)
        #expect(try doc.info().dirty)

        controller.askToRevert = { _ in
            controller.select(controller.tabs[0])
            return true
        }
        controller.tell = { _, _ in Issue.record("The tab that gained focus must not be reloaded") }
        controller.revertDocumentToSaved(nil)
        controller.select(tab)
        #expect(try text(controller.editor) == draft)
        controller.askToRevert = { _ in
            self.type("newer ", in: controller.editor)
            return true
        }
        controller.revertDocumentToSaved(nil)
        #expect(try text(controller.editor).contains("newer"))
        controller.askToRevert = { _ in true }
        controller.revertDocumentToSaved(nil)
        #expect(try text(controller.editor) == "saved\n")
        #expect(try !doc.info().dirty)

        controller.askToRevert = { _ in
            Issue.record("A clean document can reload without confirmation")
            return false
        }
        try Data("updated on disk\n".utf8).write(to: URL(fileURLWithPath: file))
        controller.revertDocumentToSaved(nil)
        #expect(try text(controller.editor) == "updated on disk\n")
    }

    @Test("A dirty document changed on disk asks only once before reloading")
    func externalRevert() throws {
        let folder = try TestFolder(["notes.txt": "original\n"])
        let (controller, session) = try window()
        let file = folder.path + "/notes.txt"
        controller.open(try EditorDocument.open(path: file, in: session))
        type("unsaved ", in: controller.editor)
        try Data("replacement on disk\n".utf8).write(to: URL(fileURLWithPath: file))
        var requests = 0
        controller.askToRevert = { info in
            requests += 1
            #expect(info.disk == "changed")
            return true
        }
        controller.windowDidBecomeKey(Notification(name: NSWindow.didBecomeKeyNotification))
        #expect(requests == 1)
        #expect(try text(controller.editor) == "replacement on disk\n")
    }


    @Test("A background save conflict identifies the file that failed and preserves both versions")
    func backgroundConflict() throws {
        let folder = try TestFolder(["draft.txt": "original\n", "other.txt": "visible\n"])
        let (controller, session) = try window()
        let path = folder.path + "/draft.txt"
        let file = URL(fileURLWithPath: path)
        let draft = controller.open(try EditorDocument.open(path: path, in: session))
        type("change ", in: controller.editor)
        let expected = try text(controller.editor)
        controller.open(try EditorDocument.open(path: folder.path + "/other.txt", in: session))
        try Data("edited elsewhere\n".utf8).write(to: file)
        var message = ""
        var reason = ""
        controller.askToSave = { _ in .save }
        controller.tell = { message = $0; reason = $1 }
        #expect(!controller.close(draft))
        #expect(message.contains("draft.txt") && !message.contains("other.txt"))
        #expect(reason.contains("Save As") && reason.contains("Revert to Saved") && reason.contains(path))
        #expect(try String(contentsOf: file, encoding: .utf8) == "edited elsewhere\n")
        #expect(try draft.document.info().dirty)
        #expect(try text(controller.editor) == "visible\n")
        controller.select(draft)
        #expect(try text(controller.editor) == expected)
    }

    @Test("Save As errors identify the destination and failed state checks are visible")
    func saveErrorDetails() throws {
        let folder = try TestFolder(["regular.txt": "not a directory"])
        let (controller, session) = try window()
        var errors: [(String, String)] = []
        controller.tell = { errors.append(($0, $1)) }
        #expect(!controller.write(to: folder.path + "/regular.txt/target.txt"))
        #expect(errors.last?.0.contains("target.txt") == true)
        #expect(try text(controller.editor) == "one\n")
        let closed = WindowTab(document: try EditorDocument.open(path: folder.path + "/regular.txt", in: session))
        try closed.document.close()
        #expect(!controller.save(closed))
        #expect(errors.count == 2)
        #expect(errors.last?.0.contains("regular.txt") == true)
    }

    @Test("The title and the status line are the shown tab's")
    func titleFollows() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-tabs-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("notes.txt")
        try Data("a\nb\nc\n".utf8).write(to: file)

        let (controller, session) = try window()
        #expect(controller.window?.title == "untitled")
        controller.open(try EditorDocument.open(path: file.path, in: session))
        #expect(controller.window?.title == "notes.txt")
        try controller.editorDocument.setCursor(TextPosition(line: 2, column: 1))
        controller.editor.documentDidChangeElsewhere()
        #expect(controller.statusText.hasPrefix("Ln 3, Col 2"))
        controller.select(controller.tabs[0])
        #expect(controller.window?.title == "untitled")
        #expect(controller.statusText.hasPrefix("Ln 1, Col 1"))
    }

    @Test("New Tab opens an empty document in a tab of its own and shows it")
    func newTab() throws {
        let (controller, _) = try window("one\n")
        let first = controller.editorDocument.id
        controller.newTab(nil)
        #expect(controller.tabs.count == 2)
        #expect(controller.tabs[0].id == first)
        #expect(controller.editorDocument.id == controller.tabs[1].id)
        #expect(try controller.editorDocument.info().length == 0)
        #expect(try controller.editorDocument.info().path == nil)
        #expect(controller.editors.count == 1)
    }

    @Test("Each tab says its name and whether it has unsaved changes")
    func tabTitles() throws {
        let (controller, session) = try window("")
        controller.open(try EditorDocument.untitled(in: session))
        type("x", in: controller.editor)
        #expect(controller.tabs.map(\.title) == ["untitled", "untitled"])
        #expect(controller.tabs.map(\.isDirty) == [false, true])
    }
}
