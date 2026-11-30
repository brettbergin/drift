import Foundation
import Testing
@testable import DriftCore

@Suite("Session")
struct SessionTests {
    private func scratchFile() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-test-\(UUID().uuidString)")
            .appendingPathComponent("session.json")
    }

    private let sample = Session(windows: [
        Session.Window(
            path: "/Users/me/code/app.py", frame: Session.Frame(x: 100, y: 200, width: 1100, height: 720),
            caret: TextPosition(line: 41, column: 8), scroll: Session.Point(x: 0, y: 512.5)
        ),
        Session.Window(
            path: "/Users/me/notes \u{1F600}.md", frame: Session.Frame(x: -1400, y: 30, width: 600, height: 400),
            caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 12, y: 0)
        ),
    ])

    @Test("A saved session loads back the same")
    func roundTrip() throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try store.save(sample)
        #expect(store.load() == sample)
    }

    @Test("Saving creates the folder and replaces the old session")
    func overwrite() throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try store.save(sample)
        try store.save(Session(windows: []))
        #expect(store.load() == Session(windows: []))
        let folder = try FileManager.default.contentsOfDirectory(atPath: store.file.deletingLastPathComponent().path)
        #expect(folder == ["session.json"], "no temporary files left behind")
    }

    @Test("No session file means no session")
    func missing() {
        #expect(SessionStore(file: scratchFile()).load() == nil)
    }

    @Test("A file that is not a session is ignored, not trusted", arguments: [
        "", "not json", "[]", "{}", #"{"version": 1}"#, #"{"version": 1, "windows": "none"}"#,
        #"{"version": 999, "windows": []}"#,
        #"{"version": 1, "windows": [{"path": 5}]}"#,
    ])
    func corrupt(contents: String) throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(contents.utf8).write(to: store.file)
        #expect(store.load() == nil)
    }

    @Test("Windows on files that are gone, relative paths, and duplicates are dropped on restore")
    func restorable() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-files-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let here = folder.appendingPathComponent("here.txt").path
        try Data("x".utf8).write(to: URL(fileURLWithPath: here))
        let window = { (path: String) in
            Session.Window(path: path, frame: Session.Frame(x: 0, y: 0, width: 800, height: 600), caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0))
        }
        let session = Session(windows: [
            window(here), window(folder.appendingPathComponent("gone.txt").path), window("relative.txt"),
            window(folder.path), window(here),
        ])
        #expect(session.restorable().windows.map(\.path) == [here])
    }

    @Test("A frame that would be unusable is replaced by none")
    func frames() {
        #expect(Session.Frame(x: 0, y: 0, width: 800, height: 600).isUsable)
        #expect(!Session.Frame(x: 0, y: 0, width: 10, height: 600).isUsable)
        #expect(!Session.Frame(x: 0, y: 0, width: 800, height: 0).isUsable)
        #expect(!Session.Frame(x: .nan, y: 0, width: 800, height: 600).isUsable)
        #expect(!Session.Frame(x: 0, y: .infinity, width: 800, height: 600).isUsable)
        #expect(!Session.Frame(x: 0, y: 0, width: 800_000, height: 600).isUsable)
    }
}
