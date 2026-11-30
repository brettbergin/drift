import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Go to File: a list of the folder's files that narrows as you type
/// some of a path, best match first, and opens the one chosen.
@MainActor
@Suite("Go to File")
struct GoToFileTests {
    private func window(_ files: [String: String]) throws -> (EditorWindowController, TestFolder) {
        _ = NSApplication.shared
        let folder = try TestFolder(files)
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 900, height: 500)
        )
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        return (controller, folder)
    }

    private let files = [
        ".gitignore": "build/\n",
        "build/main.o": "",
        "src/main.rs": "fn main() {}\n",
        "src/domain.rs": "",
        "docs/main/notes.md": "",
        "README.md": "",
    ]

    @Test("What is typed finds files by their path, the likeliest first, each row a name and where it is")
    func finding() throws {
        let (controller, folder) = try window(files)
        _ = folder
        let found = controller.fileResults("main")
        try #require(found.count == 3)
        #expect(found.map(\.item.title) == ["main.rs", "domain.rs", "notes.md"])
        #expect(found.map(\.item.detail) == ["src", "src", "docs/main"])
        #expect(found[0].positions == [0, 1, 2, 3], "the letters that matched, in the name")
        // For the file in the folder called main, the n is best placed
        // at the start of its name, notes.md; the rest is in the folder.
        #expect(found[2].positions == [0])
        // A match that is all in the folders marks nothing in the name.
        let inFolders = controller.fileResults("docs")
        #expect(inFolders.map(\.item.title) == ["notes.md"])
        #expect(inFolders.first?.positions == [])
    }

    @Test("Nothing typed lists the folder's files, without what git ignores")
    func everything() throws {
        let (controller, folder) = try window(files)
        _ = folder
        let all = controller.fileResults("")
        #expect(all.map(\.item.title) == [".gitignore", "notes.md", "README.md", "domain.rs", "main.rs"])
        #expect(all.map(\.item.detail) == ["", "docs/main", "", "src", "src"])
    }

    @Test("Choosing a file opens it in a tab")
    func choosing() throws {
        let (controller, folder) = try window(files)
        let found = controller.fileResults("readme")
        try #require(found.count == 1)
        found[0].item.run()
        #expect(controller.currentTab.path == folder.path + "/README.md")
        #expect(controller.tabs.count == 1, "in place of the empty document")
    }

    @Test("The list offered is a list that asks the folder as you type")
    func model() throws {
        let (controller, folder) = try window(files)
        _ = folder
        let model = controller.fileFinder()
        #expect(model.results.count == 5)
        // (The r and the s keep docs/main/notes.md out: d, o, m, a, i
        // and n are all in its path, in that order.)
        model.query = "domrs"
        #expect(model.results.map(\.item.title) == ["domain.rs"])
        model.query = "zzz"
        #expect(model.results.isEmpty)
        // A colon still goes to a line of the document that is showing.
        model.query = ":3"
        #expect(model.results.map(\.item.title) == ["Go to line 3"])
    }

    @Test("A window with no folder has no files to go to, and says so")
    func noFolder() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession()), contentSize: NSSize(width: 900, height: 500)
        )
        let model = controller.fileFinder()
        #expect(model.results.map(\.item.title) == ["Open a folder to find files in it"])
        #expect(!model.activate())
    }

    @Test("Letters that are not ASCII in a path are marked where they are")
    func marks() throws {
        let (controller, folder) = try window(["notes/caf\u{e9} \u{1d11e} menu.md": ""])
        _ = folder
        let found = controller.fileResults("menu")
        try #require(found.count == 1)
        #expect(found[0].item.title == "caf\u{e9} \u{1d11e} menu.md")
        // The clef is two UTF-16 units and one character.
        #expect(found[0].positions == [7, 8, 9, 10])
    }
}
