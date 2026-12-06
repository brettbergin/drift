import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A window's tabs in the saved session: what a window with several
/// documents records of itself, what is kept of the ones that were
/// never saved, and how a window is put back.
@MainActor
@Suite("Session tabs in a window")
struct SessionTabsWindowTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    /// A folder with these files in it, each holding its own name.
    private final class Files {
        let root: URL

        init(_ names: [String]) throws {
            root = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-window-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            for name in names {
                try Data("\(name)\nsecond line\nthird line\n".utf8).write(to: root.appendingPathComponent(name))
            }
        }

        func path(_ name: String) -> String {
            // As the engine names it: with no links on the way.
            guard let real = realpath(root.appendingPathComponent(name).path, nil) else { return "" }
            defer { free(real) }
            return String(cString: real)
        }

        deinit {
            try? FileManager.default.removeItem(at: root)
        }
    }

    private func controller(on document: EditorDocument) -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(document: document, contentSize: NSSize(width: 801, height: 600))
        controller.grid.animation = .off
        controller.window?.layoutIfNeeded()
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        return controller
    }

    private func scratchStore() -> SessionStore {
        SessionStore(file: FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-window-\(UUID().uuidString)")
            .appendingPathComponent("session.json"))
    }

    // MARK: Saving

    @Test("A window of one document is saved as it always was")
    func oneDocument() throws {
        let files = try Files(["a.txt"])
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: EngineSession()))
        let saved = try #require(window.sessionWindow())
        #expect(saved.path == files.path("a.txt"))
        #expect(saved.tabs.isEmpty)
        #expect(saved.split == nil)
    }

    @Test("A window of several documents is saved with its tabs, and the one that was showing as its own")
    func severalDocuments() throws {
        let files = try Files(["a.txt", "b.txt", "c.txt"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        window.open(try EditorDocument.open(path: files.path("b.txt"), in: session))
        window.open(try EditorDocument.open(path: files.path("c.txt"), in: session))
        window.select(window.tabs[1])
        try window.editorDocument.setCursor(TextPosition(line: 2, column: 3))
        window.editor.documentDidChangeElsewhere()
        let saved = try #require(window.sessionWindow())
        #expect(saved.tabs == ["a.txt", "b.txt", "c.txt"].map { Session.Tab(path: files.path($0)) })
        #expect(saved.path == files.path("b.txt"))
        #expect(saved.caret == TextPosition(line: 2, column: 3))
    }

    @Test("Each pane is saved with the tab it shows")
    func panes() throws {
        let files = try Files(["a.txt", "b.txt"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        _ = try #require(window.split(toward: .right))
        window.open(try EditorDocument.open(path: files.path("b.txt"), in: session))
        let saved = try #require(window.sessionWindow())
        #expect(saved.split?.panes.map(\.tab) == [0, 1])
        #expect(saved.split?.focus == 1)
        #expect(saved.path == files.path("b.txt"), "the pane with the keyboard shows b")
    }

    @Test("An untitled tab with nothing in it is not saved, and a pane on it is saved on the window's own document")
    func emptyTab() throws {
        let files = try Files(["a.txt", "b.txt"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        window.open(try EditorDocument.open(path: files.path("b.txt"), in: session))
        _ = try #require(window.split(toward: .right))
        window.open(try EditorDocument.untitled(in: session))
        let saved = try #require(window.sessionWindow())
        #expect(saved.tabs == ["a.txt", "b.txt"].map { Session.Tab(path: files.path($0)) })
        #expect(saved.split?.panes.map(\.tab) == [1, nil])
        #expect(saved.path == files.path("a.txt"), "what is showing has nothing to save: the first tab stands for the window")
    }

    @Test("Every tab that was never saved is kept as a draft, shown or not")
    func drafts() throws {
        let files = try Files(["a.txt"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.untitled(in: session))
        window.editor.insertText("first note", replacementRange: noRange)
        window.open(try EditorDocument.untitled(in: session))
        window.editor.insertText("second note", replacementRange: noRange)
        window.open(try EditorDocument.open(path: files.path("a.txt"), in: session))

        let store = scratchStore()
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try SessionKeeper(store: store).save([window])
        let saved = try #require(store.load()?.windows.first)
        let names = window.tabs.prefix(2).map(\.draftName)
        #expect(saved.tabs == [Session.Tab(draft: names[0]), Session.Tab(draft: names[1]), Session.Tab(path: files.path("a.txt"))])
        #expect(store.readDraft(named: names[0]) == "first note")
        #expect(store.readDraft(named: names[1]) == "second note")
        // A tab that is closed takes its draft with it.
        window.askToSave = { _ in .discard }
        #expect(window.close(window.tabs[1]))
        try SessionKeeper(store: store).save([window])
        #expect(store.hasDraft(named: names[0]))
        #expect(!store.hasDraft(named: names[1]))
    }

    // MARK: Putting back

    /// Opens what a saved tab names, in `session`.
    private func opener(in session: EngineSession, drafts: [String: String] = [:]) -> (Session.Tab) -> EditorDocument? {
        { tab in
            if let path = tab.path { return try? EditorDocument.open(path: path, in: session) }
            guard let name = tab.draft, let text = drafts[name] else { return nil }
            return try? EditorDocument.untitled(in: session, text: text)
        }
    }

    @Test("A window comes back with its tabs in their order and the same one showing")
    func restoringTabs() throws {
        let files = try Files(["a.txt", "b.txt", "c.txt"])
        var saved = Session.Window(
            path: files.path("b.txt"), frame: Session.Frame(x: 0, y: 0, width: 0, height: 0),
            caret: TextPosition(line: 1, column: 4), scroll: Session.Point(x: 0, y: 0)
        )
        saved.tabs = ["a.txt", "b.txt", "c.txt"].map { Session.Tab(path: files.path($0)) }

        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("b.txt"), in: session))
        window.restore(saved, opening: opener(in: session))
        #expect(window.tabs.map(\.path) == ["a.txt", "b.txt", "c.txt"].map { files.path($0) })
        #expect(window.currentTab.path == files.path("b.txt"))
        #expect(window.editor.caret == TextPosition(line: 1, column: 4))
        #expect(window.tabBar.items.map(\.title) == ["a.txt", "b.txt", "c.txt"])
    }

    @Test("Each pane comes back on its tab, with its caret")
    func restoringPanes() throws {
        let files = try Files(["a.txt", "b.txt"])
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        var saved = Session.Window(
            path: files.path("a.txt"), frame: Session.Frame(x: 0, y: 0, width: 0, height: 0),
            caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0),
            split: Session.Split(
                layout: layout,
                panes: [
                    Session.Pane(caret: TextPosition(line: 2, column: 1), scroll: Session.Point(x: 0, y: 0), tab: 1),
                    Session.Pane(caret: TextPosition(line: 1, column: 2), scroll: Session.Point(x: 0, y: 0), tab: 0),
                ],
                focus: 1
            )
        )
        saved.tabs = ["a.txt", "b.txt"].map { Session.Tab(path: files.path($0)) }

        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        window.restore(saved, opening: opener(in: session))
        let panes = window.editors
        try #require(panes.count == 2)
        #expect(try panes[0].document.info().path == files.path("b.txt"))
        #expect(try panes[1].document.info().path == files.path("a.txt"))
        #expect(panes[0].caret == TextPosition(line: 2, column: 1))
        #expect(panes[1].caret == TextPosition(line: 1, column: 2))
        #expect(window.editor === panes[1], "the keyboard is where it was")
    }

    @Test("Each pane comes back holding the tabs its bar held; with none said, the first holds the rest")
    func restoringHeldTabs() throws {
        let files = try Files(["a.txt", "b.txt", "c.txt"])
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        func saved(held: [[Int]?]) -> Session.Window {
            var saved = Session.Window(
                path: files.path("a.txt"), frame: Session.Frame(x: 0, y: 0, width: 0, height: 0),
                caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0),
                split: Session.Split(
                    layout: layout,
                    panes: [
                        Session.Pane(caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0), tab: 0, tabs: held[0]),
                        Session.Pane(caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0), tab: 1, tabs: held[1]),
                    ],
                    focus: 0
                )
            )
            saved.tabs = ["a.txt", "b.txt", "c.txt"].map { Session.Tab(path: files.path($0)) }
            return saved
        }
        func held(_ window: EditorWindowController) -> [[String?]] {
            window.grid.arrangement.panes.map { window.tabs(in: $0).map(\.path) }
        }

        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        window.restore(saved(held: [[0], [1, 2]]), opening: opener(in: session))
        window.refresh()
        #expect(held(window) == [[files.path("a.txt")], [files.path("b.txt"), files.path("c.txt")]])

        let older = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        older.restore(saved(held: [nil, nil]), opening: opener(in: session))
        older.refresh()
        #expect(held(older) == [[files.path("a.txt"), files.path("c.txt")], [files.path("b.txt")]])
    }

    @Test("A tab that cannot be opened is left out, and a pane that showed it shows the window's own document")
    func restoringWhatIsLeft() throws {
        let files = try Files(["a.txt"])
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        var saved = Session.Window(
            path: files.path("a.txt"), frame: Session.Frame(x: 0, y: 0, width: 0, height: 0),
            caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0),
            split: Session.Split(
                layout: layout,
                panes: [
                    Session.Pane(caret: TextPosition(line: 1, column: 0), scroll: Session.Point(x: 0, y: 0), tab: 0),
                    Session.Pane(caret: TextPosition(line: 2, column: 0), scroll: Session.Point(x: 0, y: 0), tab: 1),
                ],
                focus: 0
            )
        )
        saved.tabs = [Session.Tab(path: files.path("a.txt")), Session.Tab(path: files.root.path + "/gone.txt")]

        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        window.restore(saved, opening: opener(in: session))
        #expect(window.tabs.map(\.path) == [files.path("a.txt")])
        #expect(window.editors.count == 2)
        #expect(window.editors.allSatisfy { $0.document.id == window.tabs[0].id })
    }

    @Test("A tab that was never saved comes back from its draft, under the same name")
    func restoringDrafts() throws {
        let files = try Files(["a.txt"])
        var saved = Session.Window(
            path: files.path("a.txt"), frame: Session.Frame(x: 0, y: 0, width: 0, height: 0),
            caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0)
        )
        saved.tabs = [Session.Tab(path: files.path("a.txt")), Session.Tab(draft: "kept.txt")]

        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.txt"), in: session))
        window.restore(saved, opening: opener(in: session, drafts: ["kept.txt": "a note"]))
        try #require(window.tabs.count == 2)
        #expect(window.tabs[1].draftName == "kept.txt")
        #expect(window.tabs[1].isUntitledWithText)
        #expect(try window.tabs[1].document.text(in: TextRange(start: 0, end: 100)) == "a note")
    }
}
