import Foundation
import Testing
@testable import DriftCore

/// What Quick Look and Quick Edit need that is not a window: the text
/// of a file as a preview shows it, a document that is like a file
/// without being one, and the project a file belongs to.
@Suite("Quick Edit")
struct QuickEditTests {
    // MARK: A document that is like a file

    @Test("A document with no file can be in the language a file of some name would be")
    func like() throws {
        let session = try Packs.session()
        let document = try EditorDocument.untitled(in: session, text: "fn main() {}\n", like: "/tmp/main.rs")
        let info = try document.info()
        #expect(info.language == "rust")
        #expect(info.path == nil, "it is still no file")
        // With no name to go by, it is in none.
        let plain = try EditorDocument.untitled(in: session, text: "fn main() {}\n")
        #expect(try plain.info().language == nil)
        // And an empty one can be like a file too.
        let empty = try EditorDocument.untitled(in: session, like: "notes.md")
        #expect(try empty.info().language == "markdown")
    }

    // MARK: A file's text, for a preview

    private func preview(_ bytes: Data, limit: Int = 1000) throws -> FilePreview {
        let folder = try ScratchFolder([:])
        let file = folder.url.appendingPathComponent("file.txt")
        try bytes.write(to: file)
        return try FilePreview(contentsOf: file, limit: limit)
    }

    @Test("A small file is previewed whole")
    func whole() throws {
        let shown = try preview(Data("one\ntwo\n".utf8))
        #expect(shown.text == "one\ntwo\n")
        #expect(!shown.isTruncated)
        #expect(!shown.isBinary)
        #expect(shown.note == nil)
    }

    @Test("A file past the limit is previewed up to the last whole line inside it, and says so")
    func truncated() throws {
        // Lines of ten bytes: with a limit of 35, three whole lines.
        let text = (0..<100).map { String(format: "line %04d\n", $0) }.joined()
        let shown = try preview(Data(text.utf8), limit: 35)
        #expect(shown.text == "line 0000\nline 0001\nline 0002\n")
        #expect(shown.isTruncated)
        #expect(shown.note == "The first 30 bytes of 1,000")
    }

    @Test("A cut never lands inside a character")
    func truncatedInsideACharacter() throws {
        // One long line of two-byte letters: nowhere to cut at a line,
        // and a limit that falls inside a letter.
        let shown = try preview(Data(String(repeating: "\u{e9}", count: 40).utf8), limit: 7)
        #expect(shown.text == "\u{e9}\u{e9}\u{e9}")
        #expect(shown.isTruncated)
    }

    @Test("A file that is not text says so and shows nothing of it")
    func binary() throws {
        var bytes = Data("PK".utf8)
        bytes.append(contentsOf: [0, 0, 3, 4, 0xFF, 0xFE, 0])
        let shown = try preview(bytes)
        #expect(shown.isBinary)
        #expect(shown.text.isEmpty)
        #expect(shown.note == "Not text: 9 bytes")
    }

    @Test("Bytes that are not UTF-8 are shown as best they can be")
    func notUTF8() throws {
        // Latin-1's e with an accent, alone, is not UTF-8.
        let shown = try preview(Data([0x63, 0x61, 0x66, 0xE9, 0x0A]))
        #expect(!shown.isBinary)
        #expect(shown.text == "caf\u{FFFD}\n")
    }

    @Test("An empty file is an empty preview")
    func empty() throws {
        let shown = try preview(Data())
        #expect(shown.text.isEmpty)
        #expect(!shown.isBinary && !shown.isTruncated)
    }

    @Test("A file that is not there is an error, not an empty preview")
    func missing() throws {
        let folder = try ScratchFolder([:])
        #expect(throws: (any Error).self) {
            try FilePreview(contentsOf: folder.url.appendingPathComponent("gone.txt"), limit: 100)
        }
    }

    // MARK: The project a file belongs to

    @Test("A file's project is the nearest folder above it that is one")
    func projectRoot() throws {
        let folder = try ScratchFolder([
            "repo/.git/HEAD": "ref: refs/heads/main\n",
            "repo/src/deep/main.rs": "fn main() {}\n",
            "repo/README.md": "# repo\n",
        ])
        let repo = folder.path + "/repo"
        #expect(ProjectRoot.find(for: repo + "/src/deep/main.rs") == repo)
        #expect(ProjectRoot.find(for: repo + "/README.md") == repo)
    }

    @Test("A folder is a project by what is in it: a repository, or what a build tool reads")
    func projectMarkers() throws {
        for marker in ["Cargo.toml", "package.json", "pyproject.toml", "go.mod", "Package.swift", "Makefile"] {
            let folder = try ScratchFolder(["proj/\(marker)": "", "proj/src/a.txt": "a\n"])
            #expect(ProjectRoot.find(for: folder.path + "/proj/src/a.txt") == folder.path + "/proj", "\(marker)")
        }
    }

    @Test("The nearest project wins, and a repository inside another is its own")
    func nearestProject() throws {
        let folder = try ScratchFolder([
            "outer/.git/HEAD": "",
            "outer/inner/Cargo.toml": "",
            "outer/inner/src/lib.rs": "",
            "outer/notes.txt": "",
        ])
        #expect(ProjectRoot.find(for: folder.path + "/outer/inner/src/lib.rs") == folder.path + "/outer/inner")
        #expect(ProjectRoot.find(for: folder.path + "/outer/notes.txt") == folder.path + "/outer")
    }

    @Test("A file in no project has none, and the search stops at the folder it is told to")
    func noProject() throws {
        let folder = try ScratchFolder(["loose/notes.txt": "", "Makefile": ""])
        // The scratch folder itself has a Makefile, and is where the
        // search is told to stop: it is not looked in.
        #expect(ProjectRoot.find(for: folder.path + "/loose/notes.txt", stoppingAt: folder.path) == nil)
        // Without that, the folder above is the project.
        #expect(ProjectRoot.find(for: folder.path + "/loose/notes.txt") == folder.path)
    }
}
