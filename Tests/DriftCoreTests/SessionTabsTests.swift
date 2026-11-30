import Foundation
import Testing
@testable import DriftCore

/// A window's tabs and its folder in a saved session: which documents
/// were open in it, which of them each pane showed, and the folder it
/// was opened on.
@Suite("Session tabs")
struct SessionTabsTests {
    private let frame = Session.Frame(x: 100, y: 200, width: 1100, height: 720)
    private let top = TextPosition(line: 0, column: 0)
    private let origin = Session.Point(x: 0, y: 0)

    private func pane(_ tab: Int?, line: UInt64 = 0) -> Session.Pane {
        Session.Pane(caret: TextPosition(line: line, column: 0), scroll: origin, tab: tab)
    }

    private var twoPanes: PaneLayout {
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        return layout
    }

    /// A folder with these files in it, removed when `body` is done.
    private func withFiles<Result>(_ names: [String], _ body: (String) throws -> Result) throws -> Result {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-tabs-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: made) }
        for name in names {
            let file = made.appendingPathComponent(name)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data().write(to: file)
        }
        return try body(made.path)
    }

    private func roundTrip(_ session: Session) throws -> Session? {
        let store = SessionStore(
            file: FileManager.default.temporaryDirectory
                .appendingPathComponent("drift-session-tabs-\(UUID().uuidString)").appendingPathComponent("session.json")
        )
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try store.save(session)
        return store.load()
    }

    /// Loads a session file whose one window is `window`, as JSON.
    private func load(window: String) throws -> Session? {
        let store = SessionStore(
            file: FileManager.default.temporaryDirectory
                .appendingPathComponent("drift-session-tabs-\(UUID().uuidString)").appendingPathComponent("session.json")
        )
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{\"version\": 1, \"windows\": [\(window)]}".utf8).write(to: store.file)
        return store.load()
    }

    @Test("A window is saved with its tabs, the tab each pane showed, and its folder")
    func savedAndLoaded() throws {
        var window = Session.Window(
            path: "/work/app/b.py", frame: frame, caret: top, scroll: origin,
            split: Session.Split(layout: twoPanes, panes: [pane(0, line: 4), pane(1, line: 9)], focus: 1)
        )
        window.tabs = [Session.Tab(path: "/work/app/a.py"), Session.Tab(path: "/work/app/b.py"), Session.Tab(draft: "abc.txt")]
        window.folder = "/work/app"
        let session = Session(windows: [window])
        #expect(try roundTrip(session) == session)
    }

    @Test("A session from before tabs loads as windows of one document")
    func before() throws {
        let loaded = try load(window: """
        {"path": "/work/app/a.py", "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
         "caret": {"line": 0, "column": 0}, "scroll": {"x": 0, "y": 0}}
        """)
        let window = try #require(loaded?.windows.first)
        #expect(window.tabs.isEmpty)
        #expect(window.folder == nil)
        #expect(window.path == "/work/app/a.py")
    }

    @Test("A window on a folder may have no document; any other window must")
    func folderAlone() throws {
        let folder = try load(window: """
        {"folder": "/work/app", "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
         "caret": {"line": 0, "column": 0}, "scroll": {"x": 0, "y": 0}}
        """)
        let window = try #require(folder?.windows.first)
        #expect(window.folder == "/work/app")
        #expect(window.path == nil && window.draft == nil)
        // A window on nothing is not a window: the file is not a session.
        #expect(try load(window: """
        {"frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
         "caret": {"line": 0, "column": 0}, "scroll": {"x": 0, "y": 0}}
        """) == nil)
    }

    @Test("Tabs that cannot be read cost the tabs, not the window", arguments: [
        "\"tabs\": 7", "\"tabs\": [{\"draft\": \"../../etc/passwd\"}, {\"path\": \"/work/app/a.py\"}]",
        "\"tabs\": [{}, {\"path\": \"/work/app/a.py\"}]",
    ])
    func nonsense(tabs: String) throws {
        let loaded = try load(window: """
        {"path": "/work/app/a.py", \(tabs), "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
         "caret": {"line": 0, "column": 0}, "scroll": {"x": 0, "y": 0}}
        """)
        let window = try #require(loaded?.windows.first)
        #expect(window.path == "/work/app/a.py")
        #expect(window.tabs.isEmpty)
    }

    // MARK: What can be brought back

    @Test("A tab whose file is gone is dropped, and the panes that showed it show the window's own document")
    func missingTab() throws {
        try withFiles(["a.py", "c.py"]) { root in
            var window = Session.Window(
                path: root + "/c.py", frame: frame, caret: top, scroll: origin,
                split: Session.Split(layout: twoPanes, panes: [pane(1), pane(2)], focus: 1)
            )
            window.tabs = [Session.Tab(path: root + "/a.py"), Session.Tab(path: root + "/gone.py"), Session.Tab(path: root + "/c.py")]
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.tabs == [Session.Tab(path: root + "/a.py"), Session.Tab(path: root + "/c.py")])
            #expect(back.path == root + "/c.py")
            // The pane on the tab that is gone shows the window's own
            // document; the other's tab has moved up one.
            #expect(back.split?.panes.map(\.tab) == [nil, 1])
        }
    }

    @Test("When the document that was showing is gone, the first tab left takes its place")
    func missingMain() throws {
        try withFiles(["a.py", "b.py"]) { root in
            var window = Session.Window(path: root + "/gone.py", frame: frame, caret: TextPosition(line: 30, column: 2), scroll: origin)
            window.tabs = [Session.Tab(path: root + "/gone.py"), Session.Tab(path: root + "/a.py"), Session.Tab(path: root + "/b.py")]
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.path == root + "/a.py")
            #expect(back.tabs == [Session.Tab(path: root + "/a.py"), Session.Tab(path: root + "/b.py")])
            #expect(back.caret == top, "a caret that was in another document means nothing in this one")
        }
    }

    @Test("One tab left is a window of one document")
    func oneLeft() throws {
        try withFiles(["a.py"]) { root in
            var window = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            window.tabs = [Session.Tab(path: root + "/a.py"), Session.Tab(path: root + "/gone.py")]
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.path == root + "/a.py")
            #expect(back.tabs.isEmpty)
        }
    }

    @Test("A window with nothing left to show comes back only if it is on a folder that is still there")
    func nothingLeft() throws {
        try withFiles(["keep/x.py"]) { root in
            var plain = Session.Window(path: root + "/gone.py", frame: frame, caret: top, scroll: origin)
            plain.tabs = [Session.Tab(path: root + "/gone.py"), Session.Tab(path: root + "/also-gone.py")]
            var onFolder = plain
            onFolder.folder = root + "/keep"
            var onMissingFolder = plain
            onMissingFolder.folder = root + "/gone"
            let back = Session(windows: [plain, onFolder, onMissingFolder]).restorable().windows
            #expect(back.count == 1)
            #expect(back.first?.folder == root + "/keep")
            #expect(back.first?.path == nil)
            #expect(back.first?.tabs.isEmpty == true)
        }
    }

    @Test("A folder that is gone is forgotten, and the window keeps its documents")
    func missingFolder() throws {
        try withFiles(["a.py"]) { root in
            var window = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            window.folder = root + "/gone"
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.folder == nil)
            #expect(back.path == root + "/a.py")
            // A file is not a folder.
            window.folder = root + "/a.py"
            #expect(Session(windows: [window]).restorable().windows.first?.folder == nil)
        }
    }

    @Test("A file comes back once, in the first window that has it, as a tab or not")
    func once() throws {
        try withFiles(["a.py", "b.py"]) { root in
            var first = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            first.tabs = [Session.Tab(path: root + "/a.py"), Session.Tab(path: root + "/b.py")]
            let second = Session.Window(path: root + "/b.py", frame: frame, caret: top, scroll: origin)
            let back = Session(windows: [first, second]).restorable().windows
            #expect(back.count == 1)
            #expect(back.first?.tabs.count == 2)
        }
    }

    @Test("A draft among the tabs comes back while its text is still kept")
    func drafts() throws {
        try withFiles(["a.py"]) { root in
            var window = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            window.tabs = [Session.Tab(path: root + "/a.py"), Session.Tab(draft: "kept.txt"), Session.Tab(draft: "lost.txt")]
            let back = try #require(Session(windows: [window]).restorable { $0 == "kept.txt" }.windows.first)
            #expect(back.tabs == [Session.Tab(path: root + "/a.py"), Session.Tab(draft: "kept.txt")])
        }
    }
}
