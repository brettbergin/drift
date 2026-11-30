import Foundation
import Testing
@testable import DriftCore

/// The folders and files opened lately: the list Open Recent offers.
@Suite("RecentItems")
struct RecentItemsTests {
    @Test("What is opened goes to the front of its list, once")
    func noting() {
        var recents = RecentItems()
        recents.note(file: "/work/a.txt")
        recents.note(file: "/work/b.txt")
        recents.note(folder: "/work/app")
        recents.note(file: "/work/a.txt")
        #expect(recents.files == ["/work/a.txt", "/work/b.txt"])
        #expect(recents.folders == ["/work/app"])
    }

    @Test("Each list keeps the most recent and lets the oldest go")
    func capped() {
        var recents = RecentItems()
        for number in 0..<(RecentItems.limit + 5) {
            recents.note(file: "/work/\(number).txt")
        }
        #expect(recents.files.count == RecentItems.limit)
        #expect(recents.files.first == "/work/\(RecentItems.limit + 4).txt")
        #expect(recents.files.last == "/work/5.txt")
    }

    @Test("What is gone from the disk is left out of what is offered")
    func existing() throws {
        let folder = try ScratchFolder(["a.txt": "", "sub/b.txt": ""])
        var recents = RecentItems()
        recents.note(file: folder.path + "/gone.txt")
        recents.note(file: folder.path + "/a.txt")
        recents.note(folder: folder.path + "/gone")
        recents.note(folder: folder.path + "/sub")
        // A folder is not a file, and a file is not a folder.
        recents.note(file: folder.path + "/sub")
        recents.note(folder: folder.path + "/a.txt")
        let offered = recents.existing()
        #expect(offered.files == [folder.path + "/a.txt"])
        #expect(offered.folders == [folder.path + "/sub"])
    }

    @Test("A row is a name and where it is, with the home folder written short")
    func rows() {
        var recents = RecentItems()
        recents.note(file: "/Users/me/notes/todo.md")
        recents.note(file: "/etc/hosts")
        recents.note(folder: "/Users/me/code/drift")
        let rows = recents.rows(home: "/Users/me")
        // Folders first, then files; each list most recent first.
        #expect(rows.map(\.title) == ["drift", "hosts", "todo.md"])
        #expect(rows.map(\.detail) == ["folder in ~/code", "/etc", "~/notes"])
        #expect(rows.map(\.path) == ["/Users/me/code/drift", "/etc/hosts", "/Users/me/notes/todo.md"])
    }

    @Test("The lists are kept in a file and come back from it")
    func stored() throws {
        let folder = try ScratchFolder([:])
        let store = RecentStore(file: folder.url.appendingPathComponent("state/recents.json"))
        #expect(store.load() == RecentItems(), "nothing kept yet")
        var recents = RecentItems()
        recents.note(file: "/work/a.txt")
        recents.note(folder: "/work/app")
        try store.save(recents)
        #expect(store.load() == recents)
    }

    @Test("A file that is not a list of recents is no recents, not a crash", arguments: ["", "{", "[1, 2]", "{\"files\": 7}"])
    func nonsense(text: String) throws {
        let folder = try ScratchFolder(["recents.json": text])
        #expect(RecentStore(file: folder.url.appendingPathComponent("recents.json")).load() == RecentItems())
    }

    @Test("The file is kept beside the session")
    func place() {
        let store = RecentStore.standard(environment: ["DRIFT_SESSION_FILE": "/tmp/drift-test/session.json"])
        #expect(store.file.path == "/tmp/drift-test/recents.json")
    }
}
