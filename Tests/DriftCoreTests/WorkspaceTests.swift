import Foundation
import Testing
@testable import DriftCore

/// A folder of files made for one test and removed after it.
final class ScratchFolder {
    let url: URL

    /// A folder holding `files`: each a path under it and its text.
    init(_ files: [String: String]) throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-folder-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        // As the system names it, with no links on the way (which is
        // not what `resolvingSymlinksInPath` gives: it takes /private
        // off the front).
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        url = URL(fileURLWithPath: String(cString: real))
        for (path, text) in files {
            try write(text, to: path)
        }
    }

    func write(_ text: String, to path: String) throws {
        let file = url.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: file)
    }

    var path: String { url.path }

    deinit {
        try? FileManager.default.removeItem(at: url)
    }
}

/// An open folder, as the shell sees it.
@Suite("Workspace")
struct WorkspaceTests {
    private func sample() throws -> ScratchFolder {
        try ScratchFolder([
            ".gitignore": "build/\n",
            "build/main.o": "",
            "src/main.rs": "fn main() {}\n",
            "src/lib.rs": "",
            "README.md": "# sample\n",
        ])
    }

    /// The folder, open, with its files gathered.
    private func open(_ folder: ScratchFolder, in session: EngineSession? = nil) throws -> Workspace {
        let workspace = try Workspace.open(path: folder.path, in: session ?? EngineSession())
        try workspace.finishIndexing()
        return workspace
    }

    @Test("An open folder knows its root and its name")
    func opening() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(workspace.root == folder.path)
        #expect(workspace.name == folder.url.lastPathComponent)
    }

    @Test("The same folder opened twice is one workspace")
    func openedTwice() throws {
        let folder = try sample()
        let session = try EngineSession()
        let first = try Workspace.open(path: folder.path, in: session)
        let again = try Workspace.open(path: folder.path + "/src/..", in: session)
        #expect(first.id == again.id)
    }

    @Test("A folder's entries come a folder at a time: folders first, the ignored marked")
    func children() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(try workspace.children() == [
            Workspace.Entry(name: "build", path: "build", kind: .folder, ignored: true),
            Workspace.Entry(name: "src", path: "src", kind: .folder, ignored: false),
            Workspace.Entry(name: ".gitignore", path: ".gitignore", kind: .file, ignored: false),
            Workspace.Entry(name: "README.md", path: "README.md", kind: .file, ignored: false),
        ])
        #expect(try workspace.children(of: "src").map(\.path) == ["src/lib.rs", "src/main.rs"])
    }

    @Test("Files are found by typing some of their path")
    func find() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let found = try workspace.find("mr")
        #expect(found.matches == [Workspace.Match(path: "src/main.rs", positions: [4, 9])])
        #expect(found.total == 1)
        #expect(!found.indexing)
        let all = try workspace.find("", limit: 2)
        #expect(all.matches.map(\.path) == [".gitignore", "README.md"])
        #expect(all.total == 4)
    }

    @Test("Looking again finds what is new")
    func refresh() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(try workspace.status().files == 4)
        try folder.write("", to: "src/new_file.rs")
        try workspace.refresh()
        #expect(try workspace.finishIndexing().files == 5)
        #expect(try workspace.find("newfile").matches.first?.path == "src/new_file.rs")
    }

    @Test("A path is told from the root and back")
    func paths() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(workspace.path(of: "src/main.rs") == folder.path + "/src/main.rs")
        #expect(workspace.path(of: "") == folder.path)
        #expect(workspace.relativePath(of: folder.path + "/src/main.rs") == "src/main.rs")
        #expect(workspace.relativePath(of: folder.path) == "")
        #expect(workspace.relativePath(of: folder.path + "-other/x") == nil, "a folder whose name only begins the same")
        #expect(workspace.relativePath(of: "/etc/hosts") == nil)
    }

    @Test("A closed workspace answers nothing more")
    func closing() throws {
        let folder = try sample()
        let workspace = try open(folder)
        try workspace.close()
        #expect(throws: EngineError.self) { try workspace.children() }
    }

    @Test("What is not a folder does not open")
    func notAFolder() throws {
        let folder = try sample()
        #expect(throws: EngineError.self) {
            try Workspace.open(path: folder.path + "/README.md", in: EngineSession())
        }
        #expect(throws: EngineError.self) {
            try Workspace.open(path: folder.path + "/missing", in: EngineSession())
        }
    }
}
