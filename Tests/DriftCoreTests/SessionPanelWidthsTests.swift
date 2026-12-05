import Foundation
import Testing
@testable import DriftCore

/// How wide each panel that takes the tree's place was dragged to, in a
/// saved session.
@Suite("Session panel widths")
struct SessionPanelWidthsTests {
    private let frame = Session.Frame(x: 100, y: 200, width: 1100, height: 720)

    private func scratchFile() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-panels-\(UUID().uuidString)")
            .appendingPathComponent("session.json")
    }

    private func window(folder: String = "/Users/me/code", panelWidths: Session.PanelWidths? = nil) -> Session.Window {
        var window = Session.Window(folder: folder, frame: frame)
        window.panelWidths = panelWidths
        return window
    }

    /// Loads a session file holding one window on a folder, with `extra`
    /// among its members.
    private func load(windowWith extra: String) throws -> Session? {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let json = """
        {"version": 1, "windows": [{
            "folder": "/Users/me/code",
            "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
            "caret": {"line": 0, "column": 0},
            "scroll": {"x": 0, "y": 0}\(extra)
        }]}
        """
        try Data(json.utf8).write(to: store.file)
        return store.load()
    }

    @Test("A window says nothing of its panels' widths unless it is told")
    func byDefault() {
        #expect(Session.Window(folder: "/Users/me/code", frame: frame).panelWidths == nil)
        #expect(Session.PanelWidths().isEmpty)
        #expect(!Session.PanelWidths(changes: 280).isEmpty)
    }

    @Test("Each panel's width comes back from the session file")
    func roundTrip() throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        let session = Session(windows: [
            window(panelWidths: Session.PanelWidths(search: 420, changes: 260, flows: 500, feature: 350)),
            window(folder: "/Users/me/other"),
        ])
        try store.save(session)
        #expect(store.load() == session)
    }

    @Test("A session saved before panels could be dragged opens with nothing said of them")
    func olderFile() throws {
        #expect(try load(windowWith: "")?.windows == [window()])
    }

    @Test("Nonsense for one panel costs that panel, and nonsense for all costs only them")
    func nonsense() throws {
        #expect(
            try load(windowWith: #", "panelWidths": {"search": "wide", "changes": 280}"#)?.windows
                == [window(panelWidths: Session.PanelWidths(changes: 280))]
        )
        #expect(try load(windowWith: #", "panelWidths": 12"#)?.windows == [window()])
        #expect(try load(windowWith: #", "panelWidths": {"tree": 300}"#)?.windows.first?.panelWidths?.isEmpty != false)
    }

    @Test("A width too narrow or too wide to use is brought within bounds, and one that is no number is dropped")
    func clamped() throws {
        let widths = Session.Window.sidebarWidths
        // A folder that is there, so that the windows are kept.
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-panels-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let restored = Session(windows: [
            window(folder: folder.path, panelWidths: Session.PanelWidths(search: 1, changes: 1_000_000, flows: 300, feature: .nan)),
            window(folder: folder.path, panelWidths: Session.PanelWidths(feature: .infinity)),
        ]).restorable().windows.map(\.panelWidths)
        #expect(restored == [
            Session.PanelWidths(search: widths.lowerBound, changes: widths.upperBound, flows: 300),
            nil,
        ])
    }
}
