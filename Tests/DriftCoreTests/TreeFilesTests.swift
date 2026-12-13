import Foundation
import Testing
@testable import DriftCore

/// What the tree does to a folder's files: a new file, a new folder, a
/// new name, a move, and the Trash. Names are checked before anything
/// is touched, nothing that is there is written over without being
/// asked about, and nothing leaves the folder.
///
/// Everything here is in a folder made for one test, and what is
/// "moved to the Trash" goes to a folder beside it: no test touches
/// the real one.
@Suite("TreeFiles")
struct TreeFilesTests {
    @Test("Rename does not report moving an open file over its other hard link")
    func linkedRename() throws {
        let scratch = try Scratch(["first": "source"])
        let path = scratch.root + "/first"
        try FileManager.default.linkItem(atPath: path, toPath: scratch.root + "/second")
        let doc = try EditorDocument.open(path: path, in: EngineSession())
        for replace in [false, true] {
            #expect(problem { _ = try scratch.files.rename("first", to: "second", replacing: replace) } == .exists("second"))
            #expect(scratch.read("first") == "source" && scratch.read("second") == "source")
            #expect(scratch.trashed.isEmpty)
            #expect(try doc.info().path == path)
        }
    }

    /// A folder to work in, a folder outside it, and somewhere for
    /// what is trashed to go.
    private final class Scratch {
        let base: URL
        let root: String
        /// What was moved to the Trash, by its path from the root.
        private(set) var trashed: [String] = []

        init(_ files: [String: String] = [:]) throws {
            let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-tree-files-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
            guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
            defer { free(real) }
            base = URL(fileURLWithPath: String(cString: real))
            root = base.appendingPathComponent("root").path
            for folder in ["root", "outside", "trash"] {
                try FileManager.default.createDirectory(at: base.appendingPathComponent(folder), withIntermediateDirectories: true)
            }
            for (name, text) in files {
                try write(text, to: name)
            }
        }

        deinit {
            try? FileManager.default.removeItem(at: base)
        }

        func write(_ text: String, to name: String) throws {
            let file = URL(fileURLWithPath: root).appendingPathComponent(name)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: file)
        }

        func read(_ name: String) -> String? {
            try? String(contentsOfFile: root + "/" + name, encoding: .utf8)
        }

        func exists(_ name: String) -> Bool {
            FileManager.default.fileExists(atPath: root + "/" + name)
        }

        func isFolder(_ name: String) -> Bool {
            var folder: ObjCBool = false
            return FileManager.default.fileExists(atPath: root + "/" + name, isDirectory: &folder) && folder.boolValue
        }

        /// Every file under the "Trash", as text by name.
        func inTrash() -> [String: String] {
            let trash = base.appendingPathComponent("trash")
            var found: [String: String] = [:]
            for name in (try? FileManager.default.subpathsOfDirectory(atPath: trash.path)) ?? [] {
                if let text = try? String(contentsOf: trash.appendingPathComponent(name), encoding: .utf8) {
                    found[name] = text
                }
            }
            return found
        }

        var files: TreeFiles {
            TreeFiles(root: root) { [self] url in
                trashed.append(String(url.path.dropFirst(root.count + 1)))
                let trash = base.appendingPathComponent("trash")
                try FileManager.default.moveItem(at: url, to: trash.appendingPathComponent("\(trashed.count)-" + url.lastPathComponent))
            }
        }
    }

    private func problem(_ body: () throws -> Void) -> TreeFiles.Problem? {
        do {
            try body()
            return nil
        } catch let problem as TreeFiles.Problem {
            return problem
        } catch {
            Issue.record("threw \(error), which is no Problem")
            return nil
        }
    }

    // MARK: Names and paths, which touch nothing

    @Test("A name is something, with no slash in it, and not the folder itself or the one above")
    func names() {
        #expect(TreeFiles.problem(withName: "main.rs") == nil)
        #expect(TreeFiles.problem(withName: ".gitignore") == nil)
        #expect(TreeFiles.problem(withName: "two words.txt") == nil)
        #expect(TreeFiles.problem(withName: "a..b") == nil)
        #expect(TreeFiles.problem(withName: "") == .emptyName)
        #expect(TreeFiles.problem(withName: "   ") == .emptyName)
        #expect(TreeFiles.problem(withName: "a/b") == .badName("a/b"))
        #expect(TreeFiles.problem(withName: "/etc") == .badName("/etc"))
        #expect(TreeFiles.problem(withName: ".") == .badName("."))
        #expect(TreeFiles.problem(withName: "..") == .badName(".."))
        #expect(TreeFiles.problem(withName: "a\u{0}b") == .badName("a\u{0}b"))
        #expect(TreeFiles.problem(withName: "line\nbreak") == .badName("line\nbreak"))
    }

    @Test("Paths from the root are taken apart and put together")
    func paths() {
        #expect(TreeFiles.folder(of: "src/core/lib.rs") == "src/core")
        #expect(TreeFiles.folder(of: "README.md") == "")
        #expect(TreeFiles.name(of: "src/core/lib.rs") == "lib.rs")
        #expect(TreeFiles.name(of: "README.md") == "README.md")
        #expect(TreeFiles.path(in: "", named: "a") == "a")
        #expect(TreeFiles.path(in: "src/core", named: "a") == "src/core/a")
        #expect(TreeFiles.isInside("src/core/lib.rs", "src"))
        #expect(TreeFiles.isInside("src", "src"))
        #expect(TreeFiles.isInside("anything", ""))
        #expect(!TreeFiles.isInside("srcs/a", "src"), "a name that only starts the same is another folder")
        #expect(!TreeFiles.isInside("src", "src/core"))
    }

    @Test("Where a path is after what it was in moved")
    func following() {
        #expect(TreeFiles.path("/p/src/a.rs", afterMoving: "/p/src/a.rs", to: "/p/src/b.rs") == "/p/src/b.rs")
        #expect(TreeFiles.path("/p/src/core/a.rs", afterMoving: "/p/src", to: "/p/lib/source") == "/p/lib/source/core/a.rs")
        #expect(TreeFiles.path("/p/srcs/a.rs", afterMoving: "/p/src", to: "/p/lib") == nil)
        #expect(TreeFiles.path("/p/README.md", afterMoving: "/p/src", to: "/p/lib") == nil)
    }

    @Test("A name that is taken gets a number, before its extension")
    func freeNames() {
        let taken: Set<String> = ["untitled", "untitled 2", "notes.txt", "archive.tar.gz", ".env"]
        #expect(TreeFiles.freeName(like: "untitled") { taken.contains($0) } == "untitled 3")
        #expect(TreeFiles.freeName(like: "fresh") { taken.contains($0) } == "fresh")
        #expect(TreeFiles.freeName(like: "notes.txt") { taken.contains($0) } == "notes 2.txt")
        #expect(TreeFiles.freeName(like: "archive.tar.gz") { taken.contains($0) } == "archive.tar 2.gz")
        #expect(TreeFiles.freeName(like: ".env") { taken.contains($0) } == ".env 2", "a name that is all extension has none")
    }

    // MARK: New files and folders

    @Test("A new file is empty, named untitled unless that is taken, and where it was asked for")
    func newFile() throws {
        let scratch = try Scratch(["src/main.rs": "fn main() {}\n"])
        let files = scratch.files
        #expect(try files.newFile(in: "") == "untitled")
        #expect(scratch.read("untitled") == "")
        #expect(try files.newFile(in: "") == "untitled 2")
        #expect(try files.newFile(in: "src") == "src/untitled")
        #expect(scratch.read("src/untitled") == "")
        #expect(scratch.read("src/main.rs") == "fn main() {}\n")
    }

    @Test("A new file with a name is that file, and never one that is there")
    func newFileNamed() throws {
        let scratch = try Scratch(["src/main.rs": "fn main() {}\n"])
        let files = scratch.files
        #expect(try files.newFile(in: "src", named: "lib.rs") == "src/lib.rs")
        #expect(scratch.read("src/lib.rs") == "")
        #expect(problem { _ = try files.newFile(in: "src", named: "main.rs") } == .exists("src/main.rs"))
        #expect(scratch.read("src/main.rs") == "fn main() {}\n", "what was there is as it was")
        #expect(problem { _ = try files.newFile(in: "src", named: "") } == .emptyName)
        #expect(problem { _ = try files.newFile(in: "src", named: "a/b") } == .badName("a/b"))
        #expect(problem { _ = try files.newFile(in: "nowhere", named: "a") } == .missing("nowhere"))
        #expect(problem { _ = try files.newFile(in: "src/main.rs", named: "a") } == .missing("src/main.rs"), "a file holds nothing")
    }

    @Test("A new folder is made the same way")
    func newFolder() throws {
        let scratch = try Scratch(["src/main.rs": ""])
        let files = scratch.files
        #expect(try files.newFolder(in: "") == "untitled folder")
        #expect(scratch.isFolder("untitled folder"))
        #expect(try files.newFolder(in: "") == "untitled folder 2")
        #expect(try files.newFolder(in: "src", named: "core") == "src/core")
        #expect(scratch.isFolder("src/core"))
        #expect(problem { _ = try files.newFolder(in: "", named: "src") } == .exists("src"))
        #expect(problem { _ = try files.newFolder(in: "", named: "..") } == .badName(".."))
    }

    // MARK: Renaming

    @Test("A file is given another name where it is")
    func rename() throws {
        let scratch = try Scratch(["src/main.rs": "fn main() {}\n", "src/lib.rs": "pub fn lib() {}\n"])
        let files = scratch.files
        let change = try files.rename("src/main.rs", to: "app.rs")
        #expect(change == TreeFiles.Change(from: "src/main.rs", to: "src/app.rs"))
        #expect(scratch.read("src/app.rs") == "fn main() {}\n")
        #expect(!scratch.exists("src/main.rs"))
        #expect(scratch.trashed.isEmpty)
    }

    @Test("A folder is renamed with everything in it")
    func renameFolder() throws {
        let scratch = try Scratch(["src/core/lib.rs": "lib\n", "src/main.rs": "main\n"])
        let change = try scratch.files.rename("src", to: "source")
        #expect(change == TreeFiles.Change(from: "src", to: "source"))
        #expect(scratch.read("source/core/lib.rs") == "lib\n")
        #expect(scratch.read("source/main.rs") == "main\n")
        #expect(!scratch.exists("src"))
    }

    @Test("The name it has already is no change, and a bad name changes nothing")
    func renameToNothing() throws {
        let scratch = try Scratch(["a.txt": "a\n"])
        let files = scratch.files
        #expect(try files.rename("a.txt", to: "a.txt") == nil)
        #expect(problem { _ = try files.rename("a.txt", to: "") } == .emptyName)
        #expect(problem { _ = try files.rename("a.txt", to: "x/y") } == .badName("x/y"))
        #expect(problem { _ = try files.rename("a.txt", to: "..") } == .badName(".."))
        #expect(problem { _ = try files.rename("gone.txt", to: "b.txt") } == .missing("gone.txt"))
        #expect(scratch.read("a.txt") == "a\n")
    }

    @Test("A name that is taken is not written over: it is asked about, and what was there goes to the Trash")
    func renameOntoAnother() throws {
        let scratch = try Scratch(["a.txt": "a\n", "b.txt": "b\n"])
        let files = scratch.files
        #expect(problem { _ = try files.rename("a.txt", to: "b.txt") } == .exists("b.txt"))
        #expect(scratch.read("a.txt") == "a\n" && scratch.read("b.txt") == "b\n", "asking changed nothing")
        #expect(scratch.trashed.isEmpty)
        // Told to go ahead.
        #expect(try files.rename("a.txt", to: "b.txt", replacing: true) == TreeFiles.Change(from: "a.txt", to: "b.txt"))
        #expect(scratch.read("b.txt") == "a\n")
        #expect(!scratch.exists("a.txt"))
        #expect(scratch.trashed == ["b.txt"])
        #expect(scratch.inTrash() == ["1-b.txt": "b\n"], "what was there can be had back")
    }

    @Test("Changing only the capitals of a name is a rename, not a file in the way")
    func renameCase() throws {
        let scratch = try Scratch(["readme.md": "r\n"])
        let change = try scratch.files.rename("readme.md", to: "README.md")
        #expect(change == TreeFiles.Change(from: "readme.md", to: "README.md"))
        #expect(try FileManager.default.contentsOfDirectory(atPath: scratch.root) == ["README.md"])
        #expect(scratch.read("README.md") == "r\n")
        #expect(scratch.trashed.isEmpty)
    }

    // MARK: Moving

    @Test("A file is moved into a folder, keeping its name")
    func move() throws {
        let scratch = try Scratch(["a.txt": "a\n", "docs/plan.md": "plan\n"])
        let files = scratch.files
        #expect(try files.move("a.txt", into: "docs") == TreeFiles.Change(from: "a.txt", to: "docs/a.txt"))
        #expect(scratch.read("docs/a.txt") == "a\n")
        #expect(!scratch.exists("a.txt"))
        // And out again, to the root.
        #expect(try files.move("docs/a.txt", into: "") == TreeFiles.Change(from: "docs/a.txt", to: "a.txt"))
        #expect(scratch.read("a.txt") == "a\n")
    }

    @Test("Into the folder it is in already is no move")
    func moveToWhereItIs() throws {
        let scratch = try Scratch(["docs/plan.md": "plan\n"])
        #expect(try scratch.files.move("docs/plan.md", into: "docs") == nil)
        #expect(try scratch.files.move("docs", into: "") == nil)
        #expect(scratch.read("docs/plan.md") == "plan\n")
    }

    @Test("A folder does not go into itself, or into anything in it")
    func moveIntoItself() throws {
        let scratch = try Scratch(["src/core/lib.rs": "lib\n"])
        let files = scratch.files
        #expect(problem { _ = try files.move("src", into: "src") } == .intoItself("src"))
        #expect(problem { _ = try files.move("src", into: "src/core") } == .intoItself("src"))
        #expect(scratch.read("src/core/lib.rs") == "lib\n")
    }

    @Test("A move cannot replace an ancestor of the source, even through a link")
    func moveOverAncestor() throws {
        let scratch = try Scratch(["A/A": "keep", "A/sibling": "also"])
        try FileManager.default.createSymbolicLink(atPath: scratch.root + "/alias", withDestinationPath: "A")
        let files = scratch.files
        for path in ["A/A", "alias/A"] {
            for replace in [false, true] {
                #expect(problem { _ = try files.move(path, into: "", replacing: replace) } == .intoItself(path))
                #expect(scratch.trashed.isEmpty)
                #expect(scratch.read("A/A") == "keep")
                #expect(scratch.read("A/sibling") == "also")
            }
        }
    }

    @Test("A move onto a file of the same name is asked about, and what was there goes to the Trash")
    func moveOntoAnother() throws {
        let scratch = try Scratch(["a.txt": "new\n", "docs/a.txt": "old\n"])
        let files = scratch.files
        #expect(problem { _ = try files.move("a.txt", into: "docs") } == .exists("docs/a.txt"))
        #expect(scratch.read("a.txt") == "new\n" && scratch.read("docs/a.txt") == "old\n")
        #expect(try files.move("a.txt", into: "docs", replacing: true) == TreeFiles.Change(from: "a.txt", to: "docs/a.txt"))
        #expect(scratch.read("docs/a.txt") == "new\n")
        #expect(scratch.inTrash() == ["1-a.txt": "old\n"])
    }

    @Test("Nothing is moved to where there is no folder, or to a file")
    func moveToNowhere() throws {
        let scratch = try Scratch(["a.txt": "a\n", "b.txt": "b\n"])
        let files = scratch.files
        #expect(problem { _ = try files.move("a.txt", into: "nowhere") } == .missing("nowhere"))
        #expect(problem { _ = try files.move("a.txt", into: "b.txt") } == .missing("b.txt"))
        #expect(problem { _ = try files.move("gone.txt", into: "") } == .missing("gone.txt"))
        #expect(scratch.read("a.txt") == "a\n")
    }

    // MARK: Staying inside

    @Test("Nothing is made, moved, or renamed outside the folder")
    func outside() throws {
        let scratch = try Scratch(["a.txt": "a\n", "docs/plan.md": "plan\n"])
        let files = scratch.files
        #expect(problem { _ = try files.newFile(in: "..", named: "x") } == .outside)
        #expect(problem { _ = try files.newFile(in: "docs/../..", named: "x") } == .outside)
        #expect(problem { _ = try files.newFolder(in: "../outside", named: "x") } == .outside)
        #expect(problem { _ = try files.move("a.txt", into: "..") } == .outside)
        #expect(problem { _ = try files.move("a.txt", into: "../outside") } == .outside)
        #expect(problem { _ = try files.move("../outside", into: "docs") } == .outside)
        #expect(problem { _ = try files.rename("../outside", to: "inside") } == .outside)
        #expect(problem { try files.moveToTrash("../outside") } == .outside)
        #expect(problem { try files.moveToTrash("") } == .outside, "the folder itself is not in its tree")
        #expect(problem { _ = try files.rename("", to: "other") } == .outside)
        #expect(problem { _ = try files.move("/etc/hosts", into: "docs") } == .outside)
        #expect(scratch.read("a.txt") == "a\n")
        #expect(try FileManager.default.contentsOfDirectory(atPath: scratch.base.appendingPathComponent("outside").path).isEmpty)
        #expect(scratch.trashed.isEmpty)
    }

    @Test("A link that leads out of the folder is not a way out of it")
    func throughALink() throws {
        let scratch = try Scratch(["a.txt": "a\n"])
        let outside = scratch.base.appendingPathComponent("outside").path
        try FileManager.default.createSymbolicLink(atPath: scratch.root + "/away", withDestinationPath: outside)
        let files = scratch.files
        #expect(problem { _ = try files.move("a.txt", into: "away") } == .outside)
        #expect(problem { _ = try files.newFile(in: "away", named: "x") } == .outside)
        #expect(scratch.read("a.txt") == "a\n")
        #expect(try FileManager.default.contentsOfDirectory(atPath: outside).isEmpty)
        // The link itself is the folder's, to rename or to trash.
        #expect(try files.rename("away", to: "elsewhere") == TreeFiles.Change(from: "away", to: "elsewhere"))
        try files.moveToTrash("elsewhere")
        #expect(FileManager.default.fileExists(atPath: outside), "what it led to is still there")
    }

    // MARK: The Trash

    @Test("What is moved to the Trash goes through the Trash, whole, and is never just removed")
    func trash() throws {
        let scratch = try Scratch(["a.txt": "a\n", "src/core/lib.rs": "lib\n", "keep.txt": "keep\n"])
        let files = scratch.files
        try files.moveToTrash("a.txt")
        try files.moveToTrash("src")
        #expect(!scratch.exists("a.txt") && !scratch.exists("src"))
        #expect(scratch.trashed == ["a.txt", "src"])
        #expect(scratch.inTrash() == ["1-a.txt": "a\n", "2-src/core/lib.rs": "lib\n"])
        #expect(scratch.read("keep.txt") == "keep\n")
        #expect(problem { try files.moveToTrash("gone.txt") } == .missing("gone.txt"))
    }

    @Test("If the Trash will not take it, it stays where it is")
    func trashFails() throws {
        let scratch = try Scratch(["a.txt": "a\n", "b.txt": "b\n"])
        let files = TreeFiles(root: scratch.root) { _ in throw CocoaError(.fileWriteNoPermission) }
        let said = problem { try files.moveToTrash("a.txt") }
        guard case .failed = said else {
            Issue.record("\(String(describing: said)) is not a failure to trash")
            return
        }
        #expect(scratch.read("a.txt") == "a\n")
        // Nor is a file in the way of a rename removed any other way.
        guard case .failed = problem({ _ = try files.rename("a.txt", to: "b.txt", replacing: true) }) else {
            Issue.record("the rename went ahead")
            return
        }
        #expect(scratch.read("a.txt") == "a\n" && scratch.read("b.txt") == "b\n")
    }

    // MARK: Several at once

    @Test("Of several paths, the ones that are in none of the others")
    func outermost() {
        #expect(TreeFiles.outermost(["src/core/a.rs", "src", "docs/plan.md", "srcs/b.rs", "src/main.rs"]) == ["src", "docs/plan.md", "srcs/b.rs"])
        #expect(TreeFiles.outermost(["a", "a"]) == ["a"], "and each once")
        #expect(TreeFiles.outermost([]) == [])
    }

    // MARK: Duplicating

    @Test("A copy is named for what it is a copy of, before the extension, and numbered from the second")
    func copyNames() {
        var taken: Set<String> = []
        func name(_ name: String, folder: Bool = false) -> String {
            TreeFiles.copyName(of: name, isFolder: folder) { taken.contains($0) }
        }
        #expect(name("notes.txt") == "notes copy.txt")
        taken = ["notes copy.txt"]
        #expect(name("notes.txt") == "notes copy 2.txt")
        taken = ["notes copy.txt", "notes copy 2.txt"]
        #expect(name("notes.txt") == "notes copy 3.txt")
        #expect(name("Makefile") == "Makefile copy")
        #expect(name("archive.tar.gz") == "archive.tar copy.gz")
        #expect(name(".env") == ".env copy", "a name that is all extension has none")
        #expect(name("v1.2", folder: true) == "v1.2 copy", "a folder has no extension")
        taken = ["v1.2 copy"]
        #expect(name("v1.2", folder: true) == "v1.2 copy 2")
    }

    @Test("Duplicate copies a file beside itself, and the next copy has a number")
    func duplicate() throws {
        let scratch = try Scratch(["docs/plan.md": "plan\n", "notes.txt": "notes\n"])
        let files = scratch.files
        #expect(try files.duplicate("docs/plan.md") == "docs/plan copy.md")
        #expect(scratch.read("docs/plan copy.md") == "plan\n")
        #expect(scratch.read("docs/plan.md") == "plan\n", "what was copied stays")
        try scratch.write("changed\n", to: "docs/plan.md")
        #expect(try files.duplicate("docs/plan.md") == "docs/plan copy 2.md")
        #expect(scratch.read("docs/plan copy 2.md") == "changed\n")
        #expect(scratch.read("docs/plan copy.md") == "plan\n", "the first copy is not written over")
        #expect(try files.duplicate("notes.txt") == "notes copy.txt")
        #expect(scratch.trashed.isEmpty)
    }

    @Test("Duplicate copies a folder with everything in it")
    func duplicateFolder() throws {
        let scratch = try Scratch(["src/core/a.rs": "a\n", "src/main.rs": "main\n"])
        let files = scratch.files
        #expect(try files.duplicate("src") == "src copy")
        #expect(scratch.isFolder("src copy"))
        #expect(scratch.read("src copy/core/a.rs") == "a\n")
        #expect(scratch.read("src copy/main.rs") == "main\n")
        #expect(scratch.read("src/core/a.rs") == "a\n")
        #expect(try files.duplicate("src") == "src copy 2")
        #expect(try files.duplicate("src/core") == "src/core copy")
        #expect(scratch.read("src/core copy/a.rs") == "a\n")
    }

    @Test("Nothing is duplicated that is not there, or is not in the folder")
    func duplicateNothing() throws {
        let scratch = try Scratch(["notes.txt": "notes\n"])
        let files = scratch.files
        #expect(problem { _ = try files.duplicate("gone.txt") } == .missing("gone.txt"))
        #expect(problem { _ = try files.duplicate("") } == .outside)
        #expect(problem { _ = try files.duplicate("../outside") } == .outside)
        #expect(problem { _ = try files.duplicate(scratch.root + "/notes.txt") } == .outside)
        #expect(!scratch.exists("notes copy.txt"))
    }

    // MARK: Files from somewhere else

    @Test("A file from outside is copied in, and what it was copied from stays")
    func copyIn() throws {
        let scratch = try Scratch(["docs/plan.md": "plan\n"])
        let outside = scratch.base.appendingPathComponent("outside")
        try Data("notes\n".utf8).write(to: outside.appendingPathComponent("notes.txt"))
        try FileManager.default.createDirectory(at: outside.appendingPathComponent("pack/inner"), withIntermediateDirectories: true)
        try Data("deep\n".utf8).write(to: outside.appendingPathComponent("pack/inner/deep.txt"))
        let files = scratch.files
        #expect(try files.copyIn(outside.appendingPathComponent("notes.txt").path, into: "docs") == "docs/notes.txt")
        #expect(scratch.read("docs/notes.txt") == "notes\n")
        #expect(FileManager.default.fileExists(atPath: outside.appendingPathComponent("notes.txt").path))
        #expect(try files.copyIn(outside.appendingPathComponent("pack").path, into: "") == "pack")
        #expect(scratch.read("pack/inner/deep.txt") == "deep\n")
        // One of that name is there: asked about, like any other.
        #expect(problem { _ = try files.copyIn(outside.appendingPathComponent("notes.txt").path, into: "docs") } == .exists("docs/notes.txt"))
        try Data("newer\n".utf8).write(to: outside.appendingPathComponent("notes.txt"))
        #expect(try files.copyIn(outside.appendingPathComponent("notes.txt").path, into: "docs", replacing: true) == "docs/notes.txt")
        #expect(scratch.read("docs/notes.txt") == "newer\n")
        #expect(scratch.inTrash() == ["1-notes.txt": "notes\n"])
        #expect(problem { _ = try files.copyIn(outside.appendingPathComponent("gone").path, into: "docs") } == .missing(outside.appendingPathComponent("gone").path))
    }

    @Test("Each problem says what is wrong in words a person can act on")
    func messages() {
        #expect(TreeFiles.Problem.emptyName.message == "A name cannot be empty.")
        #expect(TreeFiles.Problem.badName("a/b").message == "\"a/b\" cannot be a name: a name has no slash in it, and is not \".\" or \"..\".")
        #expect(TreeFiles.Problem.exists("docs/a.txt").message == "There is already something named \"a.txt\" there.")
        #expect(TreeFiles.Problem.outside.message == "That is outside the folder this window is on.")
        #expect(TreeFiles.Problem.intoItself("src").message == "\"src\" cannot be moved into itself.")
        #expect(TreeFiles.Problem.missing("gone.txt").message == "\"gone.txt\" is not there any more.")
        #expect(TreeFiles.Problem.failed("no room").message == "no room")
    }
}

/// An open document whose file was renamed or moved is the same
/// document at the new path, with what was typed and not saved.
@Suite("Documents follow their files")
struct DocumentsFollowTests {
    @Test("The engine is told of a move, and says which documents followed")
    func follow() throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-follow-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made.appendingPathComponent("src"), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: made) }
        let real = try #require(realpath(made.path, nil))
        defer { free(real) }
        let root = String(cString: real)
        try Data("one\n".utf8).write(to: URL(fileURLWithPath: root + "/src/a.txt"))
        try Data("other\n".utf8).write(to: URL(fileURLWithPath: root + "/b.txt"))

        let session = try EngineSession()
        let document = try EditorDocument.open(path: root + "/src/a.txt", in: session)
        let other = try EditorDocument.open(path: root + "/b.txt", in: session)
        try document.insert("zero\n")

        let files = TreeFiles(root: root) { _ in Issue.record("nothing here goes to the Trash") }
        let change = try #require(try files.rename("src", to: "lib"))
        let followed = try session.filesMoved(from: root + "/" + change.from, to: root + "/" + change.to)
        #expect(followed == [document.id])

        let info = try document.info()
        #expect(info.path == root + "/lib/a.txt")
        #expect(info.dirty)
        #expect(try document.text(in: TextRange(start: 0, end: 100)) == "zero\none\n")
        #expect(try other.info().path == root + "/b.txt")
        // And a save goes to where the file is now.
        try document.save()
        #expect(try String(contentsOfFile: root + "/lib/a.txt", encoding: .utf8) == "zero\none\n")
        #expect(!FileManager.default.fileExists(atPath: root + "/src"))
    }
}
