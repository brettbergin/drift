import Foundation
import Testing
@testable import DriftCore

/// Which folders were open in a window's tree, and how wide its
/// sidebar was, in a saved session.
@Suite("Session tree and sidebar")
struct SessionTreeTests {
    /// A folder made for one test and removed after it, holding the
    /// folders `folders`, each a path under it.
    private final class Folder {
        let path: String

        init(_ folders: [String]) throws {
            let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-tree-\(UUID().uuidString)")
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

    private func scratchFile() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-tree-\(UUID().uuidString)")
            .appendingPathComponent("session.json")
    }

    private let frame = Session.Frame(x: 100, y: 200, width: 1100, height: 720)

    private func window(folder: String = "/Users/me/code", treeOpen: [String]? = nil, sidebarWidth: Double? = nil)
        -> Session.Window
    {
        var window = Session.Window(folder: folder, frame: frame)
        window.treeOpen = treeOpen
        window.sidebarWidth = sidebarWidth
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

    @Test("A window says nothing of its tree or its sidebar unless it is told")
    func byDefault() {
        let window = Session.Window(folder: "/Users/me/code", frame: frame)
        #expect(window.treeOpen == nil)
        #expect(window.sidebarWidth == nil)
    }

    @Test("The open folders and the sidebar's width come back from the session file")
    func roundTrip() throws {
        let store = SessionStore(file: scratchFile())
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        let session = Session(windows: [
            window(treeOpen: ["src", "src/ui", "docs"], sidebarWidth: 310),
            window(folder: "/Users/me/other"),
        ])
        try store.save(session)
        #expect(store.load() == session)
        #expect(store.load()?.windows.first?.treeOpen == ["src", "src/ui", "docs"], "in the order of the rows")
    }

    @Test("A session saved before the tree was kept opens with nothing said of it")
    func olderFile() throws {
        let session = try #require(try load(windowWith: ""))
        #expect(session.windows == [window()])
    }

    @Test("The file says which folders were open and how wide the sidebar was")
    func fromTheFile() throws {
        let session = try load(windowWith: #", "treeOpen": ["src", "src/ui"], "sidebarWidth": 300.5"#)
        #expect(session?.windows == [window(treeOpen: ["src", "src/ui"], sidebarWidth: 300.5)])
    }

    @Test("Nonsense for either costs that one, not the window")
    func nonsense() throws {
        #expect(try load(windowWith: #", "treeOpen": "src""#)?.windows == [window()])
        #expect(try load(windowWith: #", "treeOpen": [1, 2]"#)?.windows == [window()])
        #expect(try load(windowWith: #", "sidebarWidth": "wide""#)?.windows == [window()])
        #expect(
            try load(windowWith: #", "treeOpen": ["src"], "sidebarWidth": null"#)?.windows
                == [window(treeOpen: ["src"])]
        )
    }

    @Test("Only paths inside the folder are taken: nothing absolute, empty, or climbing out")
    func onlyInside() throws {
        let session = try load(
            windowWith: #", "treeOpen": ["src", "/etc", "", ".", "..", "../up", "src/../..", "a//b", "docs/"]"#
        )
        #expect(session?.windows.first?.treeOpen == ["src"])
    }

    @Test("Bringing a session back keeps the folders that are still there, in order")
    func keepsWhatIsThere() throws {
        let folder = try Folder(["src/ui", "docs"])
        let saved = Session(windows: [window(folder: folder.path, treeOpen: ["src", "gone", "src/ui", "docs/old", "docs"])])
        #expect(saved.restorable().windows.first?.treeOpen == ["src", "src/ui", "docs"])
    }

    @Test("A path that is a file, not a folder, is not kept as an open folder")
    func notAFile() throws {
        let folder = try Folder(["src"])
        try Data().write(to: URL(fileURLWithPath: folder.path).appendingPathComponent("README.md"))
        let saved = Session(windows: [window(folder: folder.path, treeOpen: ["README.md", "src"])])
        #expect(saved.restorable().windows.first?.treeOpen == ["src"])
    }

    @Test("A window whose folder is gone forgets its tree and its sidebar")
    func folderGone() throws {
        let folder = try Folder(["src"])
        let file = URL(fileURLWithPath: folder.path).appendingPathComponent("a.txt")
        try Data("a".utf8).write(to: file)
        var saved = Session.Window(
            path: file.path, frame: frame, caret: TextPosition(line: 0, column: 0), scroll: Session.Point(x: 0, y: 0)
        )
        saved.folder = folder.path + "/no-such-folder"
        saved.treeOpen = ["src"]
        saved.sidebarWidth = 300
        let restored = try #require(Session(windows: [saved]).restorable().windows.first)
        #expect(restored.folder == nil)
        #expect(restored.treeOpen == nil)
        #expect(restored.sidebarWidth == nil)
    }

    @Test("A width too narrow or too wide to use is brought within bounds")
    func clamped() throws {
        let folder = try Folder([])
        let widths = Session.Window.sidebarWidths
        #expect(widths.contains(Double(240)), "the usual width is one")
        let restored = Session(windows: [
            window(folder: folder.path, sidebarWidth: 1),
            window(folder: folder.path, sidebarWidth: 1_000_000),
            window(folder: folder.path, sidebarWidth: 300),
            window(folder: folder.path, sidebarWidth: -.infinity),
        ]).restorable().windows.map(\.sidebarWidth)
        #expect(restored == [widths.lowerBound, widths.upperBound, 300, nil])
    }
}
