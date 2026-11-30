import Testing
@testable import DriftCore

/// A folder's tree as a sidebar shows it: the rows that are in view,
/// which folders are open, and which row is selected. Folders are read
/// only when they are opened.
@Suite("FileTree")
struct FileTreeTests {
    /// A made-up folder: for each folder's path, what is in it.
    private final class Disk {
        var folders: [String: [Workspace.Entry]]
        /// Every folder that was read, in order.
        var read: [String] = []

        init(_ folders: [String: [Workspace.Entry]]) {
            self.folders = folders
        }

        func tree() -> FileTree {
            FileTree { [self] folder in
                read.append(folder)
                return folders[folder] ?? []
            }
        }
    }

    private static func folder(_ path: String, ignored: Bool = false) -> Workspace.Entry {
        Workspace.Entry(name: String(path.split(separator: "/").last ?? ""), path: path, kind: .folder, ignored: ignored)
    }

    private static func file(_ path: String, ignored: Bool = false) -> Workspace.Entry {
        Workspace.Entry(name: String(path.split(separator: "/").last ?? ""), path: path, kind: .file, ignored: ignored)
    }

    private func sample() -> Disk {
        Disk([
            "": [Self.folder("docs"), Self.folder("src"), Self.file("Makefile"), Self.file("README.md")],
            "docs": [Self.file("docs/plan.md")],
            "src": [Self.folder("src/core"), Self.file("src/main.rs")],
            "src/core": [Self.file("src/core/lib.rs"), Self.file("src/core/rope.rs")],
        ])
    }

    /// Rows as text: two spaces a level, `v` or `>` before a folder.
    private func shown(_ tree: FileTree) -> [String] {
        tree.rows.map { row in
            let mark = row.entry.kind == .folder ? (row.isExpanded ? "v " : "> ") : "  "
            return String(repeating: "  ", count: row.depth) + mark + row.entry.name
        }
    }

    @Test("A tree starts with the root's entries, folders closed, and has read only the root")
    func start() {
        let disk = sample()
        let tree = disk.tree()
        #expect(shown(tree) == ["> docs", "> src", "  Makefile", "  README.md"])
        #expect(disk.read == [""])
        #expect(tree.selection == nil)
    }

    @Test("Opening a folder shows what is in it, under it, one level in")
    func opening() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(1)
        #expect(shown(tree) == ["> docs", "v src", "  > core", "    main.rs", "  Makefile", "  README.md"])
        #expect(disk.read == ["", "src"])
        tree.toggle(2)
        #expect(shown(tree) == [
            "> docs", "v src", "  v core", "      lib.rs", "      rope.rs", "    main.rs", "  Makefile", "  README.md",
        ])
    }

    @Test("Closing a folder hides everything under it, and opening it again shows it as it was")
    func closing() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(1)
        tree.toggle(2)
        tree.toggle(1)
        #expect(shown(tree) == ["> docs", "> src", "  Makefile", "  README.md"])
        tree.toggle(1)
        #expect(shown(tree).contains("      rope.rs"), "the folder inside is still open")
        #expect(disk.read == ["", "src", "src/core"], "nothing was read twice")
    }

    @Test("Toggling a file does nothing")
    func togglingAFile() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(2)
        tree.toggle(99)
        #expect(shown(tree) == ["> docs", "> src", "  Makefile", "  README.md"])
    }

    @Test("Revealing a file opens the folders it is in and selects it")
    func revealing() {
        let disk = sample()
        var tree = disk.tree()
        let row = tree.reveal("src/core/rope.rs")
        #expect(row == 4)
        #expect(tree.selection == 4)
        #expect(shown(tree) == [
            "> docs", "v src", "  v core", "      lib.rs", "      rope.rs", "    main.rs", "  Makefile", "  README.md",
        ])
        // What is not there is not revealed, and nothing changes.
        #expect(tree.reveal("src/gone.rs") == nil)
        #expect(tree.selection == 4)
        #expect(tree.reveal("nowhere/at/all.rs") == nil)
    }

    @Test("The selection moves over the rows in view and stops at the ends")
    func moving() {
        let disk = sample()
        var tree = disk.tree()
        tree.moveSelection(by: 1)
        #expect(tree.selection == 0, "from nothing, the first row")
        tree.moveSelection(by: 1)
        tree.moveSelection(by: 1)
        #expect(tree.selected?.path == "Makefile")
        tree.moveSelection(by: 10)
        #expect(tree.selected?.path == "README.md")
        tree.moveSelection(by: -10)
        #expect(tree.selected?.path == "docs")
    }

    @Test("The selection stays on its entry when rows above it come and go")
    func selectionFollows() {
        let disk = sample()
        var tree = disk.tree()
        tree.select(3)
        #expect(tree.selected?.path == "README.md")
        tree.toggle(1)
        #expect(tree.selected?.path == "README.md")
        #expect(tree.selection == 5)
        // An entry that goes out of view takes the selection to the
        // folder that was closed over it.
        tree.select(3)
        #expect(tree.selected?.path == "src/main.rs")
        tree.toggle(1)
        #expect(tree.selected?.path == "src")
    }

    @Test("Reading again shows what changed and keeps what was open")
    func reloading() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(1)
        tree.select(3)
        disk.folders["src"] = [Self.folder("src/core"), Self.file("src/added.rs"), Self.file("src/main.rs")]
        disk.folders[""] = [Self.folder("src"), Self.file("Makefile")]
        tree.reload()
        #expect(shown(tree) == ["v src", "  > core", "    added.rs", "    main.rs", "  Makefile"])
        #expect(tree.selected?.path == "src/main.rs")
        // A folder that is gone is no longer open if it comes back.
        disk.folders[""] = [Self.file("Makefile")]
        tree.reload()
        #expect(shown(tree) == ["  Makefile"])
        #expect(tree.selection == nil)
    }

    @Test("The folders that are open can be put back, for a saved session")
    func expanded() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(1)
        tree.toggle(2)
        #expect(tree.expandedPaths == ["src", "src/core"])
        var again = disk.tree()
        again.expand(["src/core", "src", "gone"])
        #expect(shown(again) == shown(tree))
        #expect(again.expandedPaths == ["src", "src/core"])
    }

    @Test("What git ignores is in the tree, and says so")
    func ignored() {
        let disk = Disk(["": [Self.folder("build", ignored: true), Self.file("a.rs")]])
        let tree = disk.tree()
        #expect(tree.rows.map(\.entry.ignored) == [true, false])
    }
}
