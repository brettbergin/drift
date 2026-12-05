import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// More of a window in the saved session, saved and put back: what each
/// pane had folded, where a tab no pane showed was, which panel was down
/// the side, where Back goes, and the pins.
@MainActor
@Suite("Session state in a window")
struct SessionStateWindowTests {
    /// A folder with these files in it, each a block that folds and
    /// then two hundred lines more.
    private final class Files {
        let root: URL

        init(_ names: [String]) throws {
            root = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-state-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            let rest = (4..<204).map { "line_\($0) = \($0)" }.joined(separator: "\n")
            for name in names {
                let text = "def f():\n    x = 1\n    return x\n\(rest)\n"
                try Data(text.utf8).write(to: root.appendingPathComponent(name))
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

    /// Opens what a saved tab names, in `session`.
    private func opener(in session: EngineSession) -> (Session.Tab) -> EditorDocument? {
        { tab in tab.path.flatMap { try? EditorDocument.open(path: $0, in: session) } }
    }

    /// The lines `view` has folded away.
    private func hidden(_ view: EditorView) throws -> [ClosedRange<UInt64>] {
        try view.document.refresh().folds.hidden
    }

    /// What folding the first line of a file of `files` puts away.
    private func firstBlock(_ files: Files) throws -> [ClosedRange<UInt64>] {
        let document = try EditorDocument.open(path: files.path("a.py"), in: EngineSession())
        return try document.fold(at: 0).folds.hidden
    }

    private func place(_ view: EditorView, caret: TextPosition, scroll: CGFloat) throws {
        try view.document.setCursor(caret)
        view.documentDidChangeElsewhere()
        view.scrollOffset = CGPoint(x: 0, y: scroll)
    }

    // MARK: Folds

    @Test("A window's folds are saved and come back")
    func folds() throws {
        let files = try Files(["a.py"])
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession()))
        try window.editor.document.fold(at: 0)
        window.editor.documentDidChangeElsewhere()
        let folded = try hidden(window.editor)
        try #require(!folded.isEmpty)
        let saved = try #require(window.sessionWindow())
        #expect(saved.folds == [0])

        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession()))
        back.restore(saved)
        #expect(try hidden(back.editor) == folded)
    }

    @Test("A window with nothing folded saves no folds")
    func noFolds() throws {
        let files = try Files(["a.py"])
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession()))
        #expect(try #require(window.sessionWindow()).folds == nil)
    }

    @Test("Folds that no longer fit the file are dropped, and the rest come back")
    func foldsThatDoNotFit() throws {
        let files = try Files(["a.py"])
        var saved = try #require(controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession())).sessionWindow())
        // Past the end, and on a line that starts nothing.
        saved.folds = [0, 5, 100_000]
        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession()))
        back.restore(saved)
        #expect(try hidden(back.editor) == firstBlock(files))
    }

    @Test("Each pane's folds are its own, saved and put back")
    func paneFolds() throws {
        let files = try Files(["a.py"])
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession()))
        _ = try #require(window.split(toward: .right))
        let panes = window.editors
        try #require(panes.count == 2)
        try panes[1].document.fold(at: 0)
        panes[1].documentDidChangeElsewhere()
        let saved = try #require(window.sessionWindow())
        #expect(saved.split?.panes.map(\.folds) == [nil, [0]])

        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession()))
        back.restore(saved)
        let restored = back.editors
        try #require(restored.count == 2)
        #expect(try hidden(restored[0]).isEmpty)
        #expect(try hidden(restored[1]) == firstBlock(files))
    }

    // MARK: Tabs no pane shows

    @Test("A tab no pane shows comes back with its caret, its scroll, and its folds")
    func hiddenTab() throws {
        let files = try Files(["a.py", "b.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        let b = window.open(try EditorDocument.open(path: files.path("b.py"), in: session))
        try b.document.fold(at: 0)
        try place(window.editor, caret: TextPosition(line: 120, column: 3), scroll: 1500)
        let scroll = window.editor.scrollOffset
        try #require(scroll.y > 0)
        window.select(window.tabs[0])
        let saved = try #require(window.sessionWindow())
        #expect(saved.path == files.path("a.py"))
        #expect(saved.places == [
            Session.Place(tab: 1, caret: TextPosition(line: 120, column: 3), scroll: Session.Point(x: scroll.x, y: scroll.y), folds: [0]),
        ])

        let again = try EngineSession()
        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: again))
        back.restore(saved, opening: opener(in: again))
        try #require(back.tabs.count == 2)
        back.select(back.tabs[1])
        #expect(back.editor.caret == TextPosition(line: 120, column: 3))
        #expect(back.editor.scrollOffset == scroll)
        #expect(try hidden(back.editor) == firstBlock(files))
    }

    @Test("A tab that was never shown since it came back is saved where it came back to")
    func hiddenTabTwice() throws {
        let files = try Files(["a.py", "b.py"])
        var saved = try #require(controller(on: try EditorDocument.open(path: files.path("a.py"), in: EngineSession())).sessionWindow())
        saved.tabs = ["a.py", "b.py"].map { Session.Tab(path: files.path($0)) }
        saved.places = [Session.Place(tab: 1, caret: TextPosition(line: 50, column: 1), scroll: Session.Point(x: 0, y: 700))]

        let session = try EngineSession()
        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        back.restore(saved, opening: opener(in: session))
        #expect(try #require(back.sessionWindow()).places == saved.places)
    }

    @Test("Tabs that are showing have no place of their own: the panes say where they are")
    func showingTabs() throws {
        let files = try Files(["a.py", "b.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        _ = try #require(window.split(toward: .right))
        window.open(try EditorDocument.open(path: files.path("b.py"), in: session))
        #expect(try #require(window.sessionWindow()).places.isEmpty)
    }

    // MARK: The side

    @Test("Which panel was down the side is saved and comes back", arguments: [
        EditorWindowController.SideMode.search, .changes, .files,
    ])
    func side(mode: EditorWindowController.SideMode) throws {
        let files = try Files(["a.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        window.openFolder(try Workspace.open(path: files.root.path, in: session))
        window.showSide(mode)
        let saved = try #require(window.sessionWindow())
        let expected: Session.Side? = switch mode {
        case .search: .search
        case .changes: .changes
        default: nil
        }
        #expect(saved.side == expected)

        let again = try EngineSession()
        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: again))
        back.openFolder(try Workspace.open(path: files.root.path, in: again))
        back.restore(saved)
        #expect(back.sideMode == mode)
    }

    @Test("What the search panel was asking for is saved, comes back, and is looked for again")
    func searchQuery() throws {
        let files = try Files(["a.py", "b.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        window.openFolder(try Workspace.open(path: files.root.path, in: session))
        #expect(try #require(window.sessionWindow()).search == nil)
        window.showSide(.search)
        let panel = window.searchPanel
        panel.field.stringValue = "line_1\\d\\b"
        panel.replaceField.stringValue = "row"
        panel.filesField.stringValue = "a.*"
        panel.regexButton.isOn = true
        panel.caseButton.isOn = true
        let saved = try #require(window.sessionWindow())
        #expect(saved.search == Session.Search(
            pattern: "line_1\\d\\b", regex: true, caseSensitive: true, replacement: "row", files: "a.*"
        ))

        let again = try EngineSession()
        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: again))
        let workspace = try Workspace.open(path: files.root.path, in: again)
        try workspace.finishIndexing()
        back.openFolder(workspace)
        back.restore(saved)
        let restored = back.searchPanel
        #expect(restored.field.stringValue == "line_1\\d\\b")
        #expect(restored.replaceField.stringValue == "row")
        #expect(restored.filesField.stringValue == "a.*")
        #expect(restored.regexButton.isOn && restored.caseButton.isOn && !restored.wordButton.isOn)
        back.search.finish()
        #expect(restored.summaryLabel.stringValue == "10 results in 1 file")
        #expect(back.search.results.rows.count == 11)
    }

    @Test("A search panel that was not showing comes back with what it asked, and looks for it when it is shown")
    func searchQueryAway() throws {
        let files = try Files(["a.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        window.openFolder(try Workspace.open(path: files.root.path, in: session))
        window.searchPanel.field.stringValue = "return"
        let saved = try #require(window.sessionWindow())
        #expect(saved.side == nil)

        let again = try EngineSession()
        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: again))
        let workspace = try Workspace.open(path: files.root.path, in: again)
        try workspace.finishIndexing()
        back.openFolder(workspace)
        back.restore(saved)
        #expect(back.searchPanel.field.stringValue == "return")
        #expect(back.search.results.rows.isEmpty)
        back.showFindInFiles(nil)
        back.search.finish()
        #expect(back.searchPanel.summaryLabel.stringValue == "1 result in 1 file")
    }

    @Test("A search that comes back while the folder's files are still being gathered is looked for again when they are")
    func searchQueryWhileGathering() throws {
        let files = try Files((0..<300).map { "f\($0).py" })
        var saved = Session.Window(folder: files.root.path, frame: Session.Frame(x: 0, y: 0, width: 900, height: 600))
        saved.side = .search
        saved.search = Session.Search(pattern: "return x")
        let session = try EngineSession()
        let back = controller(on: try EditorDocument.untitled(in: session))
        // Not waited for: it may or may not be done by now.
        back.openFolder(try Workspace.open(path: files.root.path, in: session))
        back.restore(saved)
        // Up to 30 s, and no longer than it takes.
        let deadline = Date().addingTimeInterval(30)
        while back.searchPanel.summaryLabel.stringValue != "300 results in 300 files", Date() < deadline {
            RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
        }
        #expect(back.searchPanel.summaryLabel.stringValue == "300 results in 300 files")
    }

    @Test("A side that was put away stays away, whichever panel it had")
    func sideAway() throws {
        let files = try Files(["a.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        window.openFolder(try Workspace.open(path: files.root.path, in: session))
        var saved = try #require(window.sessionWindow())
        saved.side = .search
        window.toggleSidebar(nil)
        try #require(window.searchPanel.isHidden && window.sidebar.isHidden)
        window.restore(saved)
        #expect(window.sideMode == .search)
        #expect(window.searchPanel.isHidden)
    }

    // MARK: The jump list

    @Test("Back and Forward go where they went before the window was saved")
    func jumps() throws {
        let files = try Files(["a.py", "b.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        try place(window.editor, caret: TextPosition(line: 30, column: 0), scroll: 0)
        window.recordJump()
        window.open(try EditorDocument.open(path: files.path("b.py"), in: session))
        try place(window.editor, caret: TextPosition(line: 60, column: 0), scroll: 0)
        let saved = try #require(window.sessionWindow())
        #expect(saved.jumps?.places == [Session.Jumps.Place(path: files.path("a.py"), caret: TextPosition(line: 30, column: 0))])

        let again = try EngineSession()
        let back = controller(on: try EditorDocument.open(path: files.path("b.py"), in: again))
        back.restore(saved, opening: opener(in: again))
        #expect(back.jumps.canGoBack)
        back.goBack(nil)
        #expect(back.currentTab.path == files.path("a.py"))
        #expect(back.editor.caret.line == 30)
        #expect(back.jumps.canGoForward)
    }

    // MARK: Pins

    @Test("Pins are saved with the session and come back in every window")
    func pins() throws {
        let files = try Files(["a.py"])
        let session = try EngineSession()
        let window = controller(on: try EditorDocument.open(path: files.path("a.py"), in: session))
        try session.pin(SearchQuery(pattern: "line_1", caseSensitive: true))
        try session.pin(SearchQuery(pattern: "x+", regex: true))
        let store = SessionStore(file: FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-state-\(UUID().uuidString)")
            .appendingPathComponent("session.json"))
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try SessionKeeper(store: store).save([window])
        let loaded = try #require(store.load())

        let again = try EngineSession()
        loaded.restorePins(in: again)
        let back = controller(on: try EditorDocument.open(path: files.path("a.py"), in: again))
        #expect(back.pinBar.pins == (try session.pins()))
    }
}
