import Foundation
import Testing
@testable import DriftCore

/// A split window in a saved session: how it was divided, and where each
/// pane was.
@Suite("Session splits")
struct SessionSplitTests {
    private func scratchFile() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-split-\(UUID().uuidString)")
            .appendingPathComponent("session.json")
    }

    private func pane(_ line: UInt64, scroll: Double = 0) -> Session.Pane {
        Session.Pane(caret: TextPosition(line: line, column: 0), scroll: Session.Point(x: 0, y: scroll))
    }

    private func window(split: Session.Split?) -> Session.Window {
        Session.Window(
            path: "/Users/me/code/app.py", frame: Session.Frame(x: 100, y: 200, width: 1100, height: 720),
            caret: TextPosition(line: 41, column: 8), scroll: Session.Point(x: 0, y: 512.5), split: split
        )
    }

    /// `[0 | (1 / 2)]`
    private var threePanes: PaneLayout {
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        layout.split(1, toward: .down)
        return layout
    }

    /// Loads a session file holding one window with `split` as its split.
    private func load(windowWith split: String) throws -> Session? {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let json = """
        {"version": 1, "windows": [{
            "path": "/Users/me/code/app.py",
            "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
            "caret": {"line": 41, "column": 8},
            "scroll": {"x": 0, "y": 512.5}\(split.isEmpty ? "" : ", \"split\": \(split)")
        }]}
        """
        try Data(json.utf8).write(to: store.file)
        return store.load()
    }

    @Test("A window is one pane unless it says otherwise")
    func onePane() throws {
        #expect(window(split: nil).split == nil)
        #expect(try load(windowWith: "") == Session(windows: [window(split: nil)]))
    }

    @Test("A split window is saved with its layout and every pane's place")
    func roundTrip() throws {
        let split = Session.Split(layout: threePanes, panes: [pane(3), pane(90, scroll: 1200), pane(7)], focus: 1)
        #expect(split.isUsable)
        let session = Session(windows: [window(split: split), window(split: nil)])
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try store.save(session)
        let loaded = try #require(store.load())
        #expect(loaded == session)
        #expect(loaded.windows[0].split?.layout.panes == [0, 1, 2])
        #expect(loaded.windows[0].split?.panes[1].scroll == Session.Point(x: 0, y: 1200))
    }

    @Test("A split is read from the shape it is saved in")
    func shape() throws {
        let loaded = try load(windowWith: """
        {"layout": {"axis": "vertical", "ratio": 0.25, "first": {"pane": 0}, "second": {"pane": 1}},
         "panes": [{"caret": {"line": 1, "column": 2}, "scroll": {"x": 0, "y": 0}},
                   {"caret": {"line": 3, "column": 4}, "scroll": {"x": 5, "y": 6}}],
         "focus": 1}
        """)
        let split = try #require(loaded?.windows.first?.split)
        #expect(split.layout.panes == [0, 1])
        #expect(split.layout.frames(in: CGRect(x: 0, y: 0, width: 100, height: 401))[0] == CGRect(x: 0, y: 0, width: 100, height: 100))
        #expect(split.panes.map(\.caret) == [TextPosition(line: 1, column: 2), TextPosition(line: 3, column: 4)])
        #expect(split.focus == 1)
    }

    // A session file is outside input. A split that could not be put back
    // costs the split, not the window and not the session.
    @Test("A split that makes no sense is dropped and the window is kept", arguments: [
        // A pane twice.
        #"{"layout": {"axis": "vertical", "ratio": 0.5, "first": {"pane": 0}, "second": {"pane": 0}}, "panes": [], "focus": 0}"#,
        // Fewer places than panes.
        #"{"layout": {"axis": "vertical", "ratio": 0.5, "first": {"pane": 0}, "second": {"pane": 1}}, "panes": [{"caret": {"line": 1, "column": 2}, "scroll": {"x": 0, "y": 0}}], "focus": 0}"#,
        // The keyboard on a pane that is not there.
        #"{"layout": {"axis": "vertical", "ratio": 0.5, "first": {"pane": 0}, "second": {"pane": 1}}, "panes": [{"caret": {"line": 1, "column": 2}, "scroll": {"x": 0, "y": 0}}, {"caret": {"line": 1, "column": 2}, "scroll": {"x": 0, "y": 0}}], "focus": 2}"#,
        // One pane is not a split.
        #"{"layout": {"pane": 0}, "panes": [{"caret": {"line": 1, "column": 2}, "scroll": {"x": 0, "y": 0}}], "focus": 0}"#,
        // Not a split at all.
        #""sideways""#,
        #"{"layout": 7}"#,
    ])
    func nonsense(split: String) throws {
        #expect(try load(windowWith: split) == Session(windows: [window(split: nil)]))
    }

    @Test("Whether a split can be put back")
    func usable() {
        #expect(Session.Split(layout: threePanes, panes: [pane(0), pane(0), pane(0)], focus: 2).isUsable)
        #expect(!Session.Split(layout: threePanes, panes: [pane(0), pane(0)], focus: 0).isUsable)
        #expect(!Session.Split(layout: threePanes, panes: [pane(0), pane(0), pane(0)], focus: 3).isUsable)
        #expect(!Session.Split(layout: threePanes, panes: [pane(0), pane(0), pane(0)], focus: -1).isUsable)
        #expect(!Session.Split(layout: PaneLayout(), panes: [pane(0)], focus: 0).isUsable)
    }
}
