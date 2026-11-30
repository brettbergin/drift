import Foundation
import Testing
@testable import DriftCore

/// Documents that were never saved, in a saved session. Their text is
/// kept in files beside the session file, and a window's record names
/// its file. The names come from a file on disk, so they are checked
/// before they are used as one.
@Suite("Session drafts")
struct SessionDraftTests {
    private func scratchStore() -> SessionStore {
        SessionStore(file: FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-session-drafts-\(UUID().uuidString)")
            .appendingPathComponent("session.json"))
    }

    private func cleanUp(_ store: SessionStore) {
        try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent())
    }

    private let frame = Session.Frame(x: 100, y: 200, width: 1100, height: 720)
    private let caret = TextPosition(line: 3, column: 2)
    private let scroll = Session.Point(x: 0, y: 40)

    private func fileWindow(_ path: String) -> Session.Window {
        Session.Window(path: path, frame: frame, caret: caret, scroll: scroll)
    }

    private func draftWindow(_ name: String) -> Session.Window {
        Session.Window(draft: name, frame: frame, caret: caret, scroll: scroll)
    }

    /// Loads a session file holding one window made of `members`.
    private func load(windowWith members: String) throws -> Session? {
        let store = scratchStore()
        defer { cleanUp(store) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let json = """
        {"version": 1, "windows": [{
            "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
            "caret": {"line": 3, "column": 2},
            "scroll": {"x": 0, "y": 40}\(members)
        }]}
        """
        try Data(json.utf8).write(to: store.file)
        return store.load()
    }

    // MARK: A document that starts with text

    @Test("A document can start with text that was never saved")
    func startsWithText() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: "one\ntwo")
        let info = try document.info()
        #expect(info.path == nil)
        #expect(info.dirty, "its text is not on disk anywhere")
        #expect(info.length == 7)
        #expect(info.caret == TextPosition(line: 0, column: 0))
        #expect(try document.text(in: TextRange(start: 0, end: 100)) == "one\ntwo")

        // The text it started with is not a change to take back.
        try document.undo()
        #expect(try document.text(in: TextRange(start: 0, end: 100)) == "one\ntwo")
    }

    @Test("Without text a new document is empty, with nothing unsaved")
    func startsEmpty() throws {
        for document in [try EditorDocument.untitled(in: EngineSession()), try EditorDocument.untitled(in: EngineSession(), text: "")] {
            let info = try document.info()
            #expect(info.length == 0)
            #expect(!info.dirty)
        }
    }

    // MARK: A window's record

    @Test("A window shows a file, or a document that was never saved")
    func twoKinds() {
        let file = fileWindow("/Users/me/code/app.py")
        #expect(file.path == "/Users/me/code/app.py")
        #expect(file.draft == nil)
        let draft = draftWindow("0a1b2c3d.txt")
        #expect(draft.path == nil)
        #expect(draft.draft == "0a1b2c3d.txt")
        #expect(draft.caret == caret)
        #expect(!draft.wrap)
    }

    @Test("Both kinds come back from the session file")
    func roundTrip() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        var wrapped = draftWindow("0a1b2c3d.txt")
        wrapped.wrap = true
        let session = Session(windows: [fileWindow("/Users/me/code/app.py"), wrapped, draftWindow("second-draft.txt")])
        try store.save(session)
        #expect(store.load() == session)
    }

    @Test("The file says which kind a window is")
    func fromTheFile() throws {
        #expect(try load(windowWith: #", "draft": "0a1b2c3d.txt""#)?.windows == [draftWindow("0a1b2c3d.txt")])
        #expect(try load(windowWith: #", "path": "/Users/me/code/app.py""#)?.windows == [fileWindow("/Users/me/code/app.py")])
    }

    @Test("A window that names a file is that file's, whatever else it says")
    func fileWins() throws {
        let loaded = try load(windowWith: #", "path": "/Users/me/code/app.py", "draft": "0a1b2c3d.txt""#)
        #expect(loaded?.windows == [fileWindow("/Users/me/code/app.py")])
        let odd = try load(windowWith: #", "path": "/Users/me/code/app.py", "draft": "../../elsewhere""#)
        #expect(odd?.windows == [fileWindow("/Users/me/code/app.py")])
    }

    @Test("A window with neither a file nor a draft is not a session")
    func neither() throws {
        #expect(try load(windowWith: "") == nil)
        #expect(try load(windowWith: #", "draft": 5"#) == nil)
    }

    @Test("A draft's name is a plain file name: one that could reach outside the drafts folder is not a session", arguments: [
        "../secrets.txt", "/etc/passwd", "sub/0a1b2c3d.txt", "", ".txt", "notes.md", "two words.txt", "UPPER.txt",
        "0a1b2c3d.txt/..", "..",
    ])
    func hostileName(name: String) throws {
        #expect(!SessionStore.isDraftName(name))
        let json = String(decoding: try JSONEncoder().encode(name), as: UTF8.self)
        #expect(try load(windowWith: ", \"draft\": \(json)") == nil)
    }

    // MARK: What can be brought back

    @Test("A draft window is brought back only while its text is still there, and once")
    func restorable() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-restorable-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let here = directory.appendingPathComponent("here.txt").path
        try Data("x".utf8).write(to: URL(fileURLWithPath: here))

        let session = Session(windows: [
            draftWindow("kept.txt"), fileWindow(here), draftWindow("gone.txt"), draftWindow("kept.txt"),
            fileWindow(directory.appendingPathComponent("missing.txt").path),
        ])
        let kept = session.restorable { $0 == "kept.txt" }
        #expect(kept.windows == [draftWindow("kept.txt"), fileWindow(here)], "in the order they were")
        #expect(session.restorable().windows == [fileWindow(here)], "nobody vouches for the drafts")
    }

    // MARK: Where the text is kept

    @Test("Drafts are kept in a folder beside the session file")
    func place() {
        let store = SessionStore(file: URL(fileURLWithPath: "/Users/me/Library/Application Support/drift/session.json"))
        #expect(store.draftsDirectory.path == "/Users/me/Library/Application Support/drift/drafts")
    }

    @Test("A draft's text comes back as it was written")
    func writeAndRead() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        let text = "first thoughts\n\tna\u{EF}ve caf\u{E9} \u{1F600}\nno newline at the end"
        #expect(!store.hasDraft(named: "0a1b2c3d.txt"))
        #expect(store.readDraft(named: "0a1b2c3d.txt") == nil)
        try store.writeDraft(text, named: "0a1b2c3d.txt")
        #expect(store.hasDraft(named: "0a1b2c3d.txt"))
        #expect(store.readDraft(named: "0a1b2c3d.txt") == text)
        let files = try FileManager.default.contentsOfDirectory(atPath: store.draftsDirectory.path)
        #expect(files == ["0a1b2c3d.txt"], "one file, and no temporary ones left behind")
    }

    @Test("Writing a draft again replaces it")
    func rewrite() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        try store.writeDraft("before", named: "0a1b2c3d.txt")
        try store.writeDraft("after", named: "0a1b2c3d.txt")
        #expect(store.readDraft(named: "0a1b2c3d.txt") == "after")
    }

    @Test("A name that is not a draft's is refused, for reading and for writing", arguments: [
        "../outside.txt", "/tmp/outside.txt", "sub/inside.txt", "", "notes.md",
    ])
    func refusedNames(name: String) throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        // Something a bad name might reach: beside the session file.
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let outside = store.file.deletingLastPathComponent().appendingPathComponent("outside.txt")
        try Data("mine".utf8).write(to: outside)

        #expect(throws: (any Error).self) { try store.writeDraft("text", named: name) }
        #expect(store.readDraft(named: name) == nil)
        #expect(!store.hasDraft(named: name))
        #expect(try String(contentsOf: outside, encoding: .utf8) == "mine")
    }

    @Test("New draft names are draft names, and no two are the same")
    func newNames() {
        let names = (0..<50).map { _ in SessionStore.newDraftName() }
        #expect(Set(names).count == names.count)
        #expect(names.allSatisfy(SessionStore.isDraftName))
    }

    @Test("Drafts that no window names any more are removed, and nothing else is")
    func pruning() throws {
        let store = scratchStore()
        defer { cleanUp(store) }
        for name in ["a.txt", "b.txt", "c.txt"] {
            try store.writeDraft(name, named: name)
        }
        // Not drift's: left alone.
        try Data("mine".utf8).write(to: store.draftsDirectory.appendingPathComponent("notes.md"))
        try FileManager.default.createDirectory(at: store.draftsDirectory.appendingPathComponent("folder.txt"), withIntermediateDirectories: true)
        try store.save(Session(windows: []))

        store.removeDrafts(except: ["b.txt", "never-written.txt"])
        let left = try FileManager.default.contentsOfDirectory(atPath: store.draftsDirectory.path).sorted()
        #expect(left == ["b.txt", "folder.txt", "notes.md"])
        #expect(store.readDraft(named: "b.txt") == "b.txt")
        #expect(FileManager.default.fileExists(atPath: store.file.path), "the session file is not a draft")
    }

    @Test("Removing drafts when there is no drafts folder does nothing")
    func pruningNothing() {
        let store = scratchStore()
        defer { cleanUp(store) }
        store.removeDrafts(except: [])
        #expect(!FileManager.default.fileExists(atPath: store.draftsDirectory.path))
    }
}
