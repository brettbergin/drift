import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Keeping the session: the windows that are open in the session file,
/// and beside it the text of each document that was never saved, so that
/// quitting drift does not lose what you had not got round to saving.
@MainActor
@Suite("Session keeper")
struct SessionKeeperTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    private func scratchStore() -> SessionStore {
        SessionStore(file: FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-keeper-\(UUID().uuidString)")
            .appendingPathComponent("session.json"))
    }

    private func cleanUp(_ store: SessionStore) {
        try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent())
    }

    private func controller(on document: EditorDocument) -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(document: document, contentSize: NSSize(width: 801, height: 600))
        controller.grid.animation = .off
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// A window on a document that was never saved, with `text` typed
    /// into it.
    private func untitled(_ text: String = "") throws -> EditorWindowController {
        let controller = controller(on: try EditorDocument.untitled(in: EngineSession()))
        if !text.isEmpty {
            controller.editor.insertText(text, replacementRange: noRange)
        }
        return controller
    }

    private func drafts(_ store: SessionStore) -> [String] {
        ((try? FileManager.default.contentsOfDirectory(atPath: store.draftsDirectory.path)) ?? []).sorted()
    }

    @Test("Every window has a name for its draft, and no two share one")
    func names() throws {
        let first = try untitled()
        let second = try untitled()
        #expect(SessionStore.isDraftName(first.draftName))
        #expect(first.draftName != second.draftName)
    }

    @Test("A document that was never saved is kept as a draft beside the session")
    func savesADraft() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled("first thoughts\nsecond line")
        #expect(controller.isUntitledWithText)

        try SessionKeeper(store: store).save([controller])
        let session = try #require(store.load())
        try #require(session.windows.count == 1)
        #expect(session.windows[0].path == nil)
        #expect(session.windows[0].draft == controller.draftName)
        #expect(session.windows[0].caret == TextPosition(line: 1, column: 11))
        #expect(store.readDraft(named: controller.draftName) == "first thoughts\nsecond line")
        #expect(drafts(store) == [controller.draftName])
    }

    @Test("An untitled document with nothing in it is not kept")
    func nothingToKeep() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled()
        #expect(!controller.isUntitledWithText)
        #expect(controller.sessionWindow() == nil)
        try SessionKeeper(store: store).save([controller])
        #expect(store.load() == Session(windows: []))
        #expect(drafts(store).isEmpty)
    }

    @Test("A file's window is kept by its path, with no draft")
    func files() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let file = store.file.deletingLastPathComponent().appendingPathComponent("notes.txt")
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try "one\ntwo".write(to: file, atomically: true, encoding: .utf8)
        let controller = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        // Unsaved changes to a file are the file's business, not a draft.
        controller.editor.insertText("typed ", replacementRange: noRange)
        #expect(!controller.isUntitledWithText)

        try SessionKeeper(store: store).save([controller])
        let session = try #require(store.load())
        #expect(session.windows.map(\.path) == [controller.sessionWindow()?.path])
        #expect(session.windows.first?.path?.hasSuffix("/notes.txt") == true)
        #expect(session.windows.first?.draft == nil)
        #expect(drafts(store).isEmpty)
    }

    @Test("The draft follows the text")
    func follows() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled("one")
        let keeper = SessionKeeper(store: store)
        try keeper.save([controller])
        controller.editor.insertText(" two", replacementRange: noRange)
        try keeper.save([controller])
        #expect(store.readDraft(named: controller.draftName) == "one two")
        for _ in 0..<4 { controller.editor.doCommand(by: #selector(NSResponder.deleteBackward(_:))) }
        try keeper.save([controller])
        #expect(store.readDraft(named: controller.draftName) == "one")
        #expect(drafts(store) == [controller.draftName], "one file for the document, however often it is kept")
    }

    @Test("A draft is not written again while its text has not changed")
    func notRewritten() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled("one\ntwo")
        let keeper = SessionKeeper(store: store)
        try keeper.save([controller])
        // Something else in the file would be written over by a rewrite.
        try store.writeDraft("a mark", named: controller.draftName)

        controller.editor.doCommand(by: #selector(NSResponder.moveUp(_:)))
        try keeper.save([controller])
        #expect(store.readDraft(named: controller.draftName) == "a mark", "the caret moved; the text did not")
        #expect(store.load()?.windows.first?.caret.line == 0, "the session file was written all the same")

        controller.editor.insertText("!", replacementRange: noRange)
        try keeper.save([controller])
        #expect(store.readDraft(named: controller.draftName) == "one!\ntwo")
    }

    @Test("A draft that has gone missing is written again")
    func missingDraft() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled("one")
        let keeper = SessionKeeper(store: store)
        try keeper.save([controller])
        try FileManager.default.removeItem(at: store.draftsDirectory)
        try keeper.save([controller])
        #expect(store.readDraft(named: controller.draftName) == "one")
    }

    @Test("A document that has been saved to a file leaves no draft behind")
    func savedToAFile() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled("one")
        let keeper = SessionKeeper(store: store)
        try keeper.save([controller])
        #expect(drafts(store).count == 1)

        let file = store.file.deletingLastPathComponent().appendingPathComponent("kept.txt")
        #expect(controller.write(to: file.path))
        #expect(!controller.isUntitledWithText)
        try keeper.save([controller])
        #expect(drafts(store).isEmpty)
        #expect(store.load()?.windows.first?.draft == nil)
        #expect(store.load()?.windows.first?.path?.hasSuffix("/kept.txt") == true)
    }

    @Test("A window that has closed takes its draft with it")
    func closed() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let first = try untitled("one")
        let second = try untitled("two")
        let keeper = SessionKeeper(store: store)
        try keeper.save([first, second])
        #expect(drafts(store) == [first.draftName, second.draftName].sorted())
        #expect(store.load()?.windows.map(\.draft) == [first.draftName, second.draftName], "in the order given")

        try keeper.save([first])
        #expect(drafts(store) == [first.draftName])
        try keeper.save([])
        #expect(drafts(store).isEmpty)
    }

    @Test("A window opened for something that is waiting on it is not kept")
    func transient() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled("a commit message")
        controller.isTransient = true
        try SessionKeeper(store: store).save([controller])
        #expect(store.load() == Session(windows: []))
        #expect(drafts(store).isEmpty)
    }

    @Test("A draft comes back as an unsaved document, in a window like the one it left")
    func comesBack() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let text = (1...120).map { "line \($0) of a draft" }.joined(separator: "\n")
        let original = try untitled(text)
        original.toggleSoftWrap(nil)
        original.splitRight(nil)
        original.window?.layoutIfNeeded()
        try original.editors[0].document.setCursor(TextPosition(line: 30, column: 4))
        original.editors[0].documentDidChangeElsewhere()
        try SessionKeeper(store: store).save([original])

        // The next run: nothing left but the files.
        let loaded = try #require(store.load())
        let restorable = loaded.restorable(draftExists: { name in store.hasDraft(named: name) })
        let saved = try #require(restorable.windows.first)
        let name = try #require(saved.draft)
        let kept = try #require(store.readDraft(named: name))
        let restored = controller(on: try EditorDocument.untitled(in: EngineSession(), text: kept))
        restored.draftName = name
        restored.restore(saved)
        restored.window?.layoutIfNeeded()

        let info = try restored.editorDocument.info()
        #expect(info.path == nil)
        #expect(info.dirty, "still not saved anywhere but the draft")
        #expect(try restored.editorDocument.text(in: TextRange(start: 0, end: info.length)) == text)
        #expect(restored.wrapsLines)
        #expect(restored.editors.count == 2)
        #expect(restored.editors.map(\.caret.line) == original.editors.map(\.caret.line))
        #expect(restored.isUntitledWithText)

        // And it goes on being kept under the same name.
        let keeper = SessionKeeper(store: store)
        try keeper.save([restored])
        #expect(drafts(store) == [name])
        #expect(store.load()?.windows.first?.draft == name)
    }

    @Test("What was looked for is kept with the session, by the find bars and by the search panels")
    func history() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let controller = try untitled("one two one")
        controller.histories.foundInDocument("one")
        controller.histories.foundInDocument("two")
        controller.histories.searchedFolder("needle")
        try SessionKeeper(store: store).save([controller])
        #expect(store.load()?.history == Session.History(find: ["one", "two"], search: ["needle"]))
    }
}
