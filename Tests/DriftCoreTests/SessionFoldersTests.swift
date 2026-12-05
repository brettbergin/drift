import Foundation
import Testing
@testable import DriftCore

/// A window with several folders in a saved session: each folder and
/// what was open in its tree, kept beside the first folder written as
/// one window's always was, so that an older drift still reads it.
@Suite("Session folders of a window")
struct SessionFoldersTests {
    /// A folder made for one test and removed after it, holding the
    /// folders `folders`, each a path under it.
    private final class Folder {
        let path: String

        init(_ folders: [String] = []) throws {
            let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-folders-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
            path = made.path
            for folder in folders {
                try FileManager.default.createDirectory(
                    at: made.appendingPathComponent(folder), withIntermediateDirectories: true
                )
            }
        }

        deinit {
            try? FileManager.default.removeItem(atPath: path)
        }
    }

    private let frame = Session.Frame(x: 100, y: 200, width: 1100, height: 720)

    private func scratchFile() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-folders-\(UUID().uuidString)")
            .appendingPathComponent("session.json")
    }

    /// A window on `folders`, the first written as `folder` too.
    private func window(_ folders: [Session.Folder]) -> Session.Window {
        var window = Session.Window(folder: folders[0].path, frame: frame)
        window.treeOpen = folders[0].treeOpen.isEmpty ? nil : folders[0].treeOpen
        window.folders = folders.count > 1 ? folders : nil
        return window
    }

    /// Loads a session file holding one window, whose members after
    /// its frame, caret, and scroll are `members`.
    private func load(windowWith members: String) throws -> Session? {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let json = """
        {"version": 1, "windows": [{
            "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
            "caret": {"line": 0, "column": 0},
            "scroll": {"x": 0, "y": 0}, \(members)
        }]}
        """
        try Data(json.utf8).write(to: store.file)
        return store.load()
    }

    @Test("A window says nothing of several folders unless it is told")
    func byDefault() {
        #expect(Session.Window(folder: "/Users/me/api", frame: frame).folders == nil)
    }

    @Test("Several folders come back from the file, each with its open folders, and the first is the window's folder")
    func roundTrip() throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        let session = Session(windows: [window([
            Session.Folder(path: "/Users/me/api", treeOpen: ["src"]),
            Session.Folder(path: "/Users/me/lib", treeOpen: []),
        ])])
        try store.save(session)
        let read = try #require(store.load())
        #expect(read == session)
        let json = try String(contentsOf: store.file, encoding: .utf8)
        #expect(json.contains("\"folders\""))
        #expect(read.windows[0].folder == "/Users/me/api", "an older drift opens on the first")
        #expect(read.windows[0].treeOpen == ["src"])
    }

    @Test("A session written for one folder is the same as before: no folders member")
    func oneFolderUnchanged() throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try store.save(Session(windows: [Session.Window(folder: "/Users/me/api", frame: frame)]))
        let json = try String(contentsOf: store.file, encoding: .utf8)
        #expect(!json.contains("folders"))
    }

    @Test("An older file, with one folder, reads as it always did")
    func olderFile() throws {
        let session = try #require(try load(windowWith: #""folder": "/Users/me/api", "treeOpen": ["src"]"#))
        #expect(session.windows[0].folder == "/Users/me/api")
        #expect(session.windows[0].treeOpen == ["src"])
        #expect(session.windows[0].folders == nil)
    }

    @Test("A folder that is not a path from the root, and a tree path that climbs out, are not taken")
    func onlySensible() throws {
        let session = try load(windowWith: """
        "folder": "/Users/me/api", "folders": [
            {"path": "/Users/me/api", "treeOpen": ["src", "..", "/etc"]},
            {"path": "lib", "treeOpen": []},
            {"path": "/Users/me/web", "treeOpen": ["a/../.."]},
            {"path": "/Users/me/docs"}
        ]
        """)
        let folders = try #require(session?.windows.first?.folders)
        #expect(folders.map(\.path) == ["/Users/me/api", "/Users/me/web", "/Users/me/docs"])
        #expect(folders.map(\.treeOpen) == [["src"], [], []])
    }

    @Test("Nonsense for the folders costs the folders, not the window")
    func nonsense() throws {
        let session = try load(windowWith: #""folder": "/Users/me/api", "folders": "many""#)
        #expect(session?.windows.first?.folder == "/Users/me/api")
        #expect(session?.windows.first?.folders == nil)
    }

    @Test("Folders whose first is not the window's folder were rewritten by something else, and are not taken")
    func firstMustMatch() throws {
        let session = try load(windowWith: """
        "folder": "/Users/me/other", "folders": [
            {"path": "/Users/me/api", "treeOpen": []}, {"path": "/Users/me/lib", "treeOpen": []}
        ]
        """)
        #expect(session?.windows.first?.folder == "/Users/me/other")
        #expect(session?.windows.first?.folders == nil)
    }

    @Test("Bringing a session back drops a folder that is gone and keeps the rest, and their open folders")
    func dropsGone() throws {
        let api = try Folder(["src"])
        let lib = try Folder(["inc", "old"])
        let web = try Folder()
        let saved = window([
            Session.Folder(path: api.path, treeOpen: ["src"]),
            Session.Folder(path: api.path + "-gone", treeOpen: []),
            Session.Folder(path: lib.path, treeOpen: ["inc", "gone"]),
            Session.Folder(path: web.path, treeOpen: []),
        ])
        let restored = try #require(Session(windows: [saved]).restorable().windows.first)
        #expect(restored.folders?.map(\.path) == [api.path, lib.path, web.path])
        #expect(restored.folders?.map(\.treeOpen) == [["src"], ["inc"], []])
        #expect(restored.folder == api.path)
    }

    @Test("When the first folder is gone, the next one still there is the window's folder")
    func firstGone() throws {
        let lib = try Folder(["inc"])
        let web = try Folder()
        let saved = window([
            Session.Folder(path: "/no/such/folder/\(UUID().uuidString)", treeOpen: ["src"]),
            Session.Folder(path: lib.path, treeOpen: ["inc"]),
            Session.Folder(path: web.path, treeOpen: []),
        ])
        let restored = try #require(Session(windows: [saved]).restorable().windows.first)
        #expect(restored.folder == lib.path)
        #expect(restored.treeOpen == ["inc"])
        #expect(restored.folders?.map(\.path) == [lib.path, web.path])
    }

    @Test("When one folder is left, the window is on that one alone, as a window on one folder is written")
    func oneLeft() throws {
        let lib = try Folder(["inc"])
        let saved = window([
            Session.Folder(path: "/no/such/folder/\(UUID().uuidString)", treeOpen: []),
            Session.Folder(path: lib.path, treeOpen: ["inc"]),
        ])
        let restored = try #require(Session(windows: [saved]).restorable().windows.first)
        #expect(restored.folder == lib.path)
        #expect(restored.treeOpen == ["inc"])
        #expect(restored.folders == nil)
    }
}
