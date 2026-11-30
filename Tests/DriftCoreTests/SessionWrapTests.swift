import Foundation
import Testing
@testable import DriftCore

/// Whether a window wrapped its lines, in a saved session.
@Suite("Session soft wrap")
struct SessionWrapTests {
    private func scratchFile() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-wrap-\(UUID().uuidString)")
            .appendingPathComponent("session.json")
    }

    private func window(wrap: Bool? = nil) -> Session.Window {
        let frame = Session.Frame(x: 100, y: 200, width: 1100, height: 720)
        let caret = TextPosition(line: 41, column: 8)
        let scroll = Session.Point(x: 0, y: 512.5)
        guard let wrap else {
            return Session.Window(path: "/Users/me/code/app.py", frame: frame, caret: caret, scroll: scroll)
        }
        return Session.Window(path: "/Users/me/code/app.py", frame: frame, caret: caret, scroll: scroll, wrap: wrap)
    }

    /// Loads a session file holding one window, with `extra` among its
    /// members.
    private func load(windowWith extra: String) throws -> Session? {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let json = """
        {"version": 1, "windows": [{
            "path": "/Users/me/code/app.py",
            "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
            "caret": {"line": 41, "column": 8},
            "scroll": {"x": 0, "y": 512.5}\(extra)
        }]}
        """
        try Data(json.utf8).write(to: store.file)
        return store.load()
    }

    @Test("A window does not wrap unless it is said to")
    func byDefault() {
        #expect(!window().wrap)
        #expect(window(wrap: true).wrap)
    }

    @Test("Whether a window wrapped comes back from the session file")
    func roundTrip() throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        let session = Session(windows: [window(wrap: true), window(wrap: false)])
        try store.save(session)
        #expect(store.load() == session)
        #expect(store.load()?.windows.map(\.wrap) == [true, false])
    }

    @Test("A session saved before windows could wrap opens unwrapped")
    func olderFile() throws {
        let session = try #require(try load(windowWith: ""))
        #expect(session.windows == [window(wrap: false)])
    }

    @Test("The file says whether a window wrapped")
    func fromTheFile() throws {
        #expect(try load(windowWith: #", "wrap": true"#)?.windows == [window(wrap: true)])
        #expect(try load(windowWith: #", "wrap": false"#)?.windows == [window(wrap: false)])
    }

    @Test("Nonsense where the answer should be costs the answer, not the window")
    func nonsense() throws {
        #expect(try load(windowWith: #", "wrap": "yes""#)?.windows == [window(wrap: false)])
        #expect(try load(windowWith: #", "wrap": null"#)?.windows == [window(wrap: false)])
    }
}
