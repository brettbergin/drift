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

    @Test("Where something new goes: into a folder's row, beside a file's, and in the root with no row")
    func folderForARow() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(1)
        // > docs, v src, > core, main.rs, Makefile, README.md
        #expect(tree.folder(forRow: 0) == "docs")
        #expect(tree.folder(forRow: 1) == "src")
        #expect(tree.folder(forRow: 2) == "src/core")
        #expect(tree.folder(forRow: 3) == "src", "beside the file")
        #expect(tree.folder(forRow: 4) == "", "a file of the root")
        #expect(tree.folder(forRow: nil) == "")
        #expect(tree.folder(forRow: 99) == "")
    }

    @Test("A folder that was renamed or moved stays open, and the selection goes with what moved")
    func moved() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(1)
        tree.toggle(2)
        tree.reveal("src/core/rope.rs")
        // On disk, src becomes source.
        disk.folders = [
            "": [Self.folder("docs"), Self.folder("source"), Self.file("Makefile"), Self.file("README.md")],
            "docs": [Self.file("docs/plan.md")],
            "source": [Self.folder("source/core"), Self.file("source/main.rs")],
            "source/core": [Self.file("source/core/lib.rs"), Self.file("source/core/rope.rs")],
        ]
        tree.moved(from: "src", to: "source")
        #expect(shown(tree) == [
            "> docs", "v source", "  v core", "      lib.rs", "      rope.rs", "    main.rs", "  Makefile", "  README.md",
        ])
        #expect(tree.selected?.path == "source/core/rope.rs")
        #expect(tree.expandedPaths == ["source", "source/core"])
    }

    @Test("A file that moved is still the one selected, where it went")
    func movedFile() {
        let disk = sample()
        var tree = disk.tree()
        tree.reveal("README.md")
        disk.folders[""] = [Self.folder("docs"), Self.folder("src"), Self.file("Makefile")]
        disk.folders["docs"] = [Self.file("docs/README.md"), Self.file("docs/plan.md")]
        tree.moved(from: "README.md", to: "docs/README.md")
        #expect(tree.selected?.path == "docs/README.md", "and its new folder is opened to show it")
        #expect(shown(tree) == ["v docs", "    README.md", "    plan.md", "> src", "  Makefile"])
    }

    // MARK: Several rows

    @Test("Selecting a row selects it alone; adding another keeps both, in the order of the rows")
    func severalRows() {
        var tree = sample().tree()
        // > docs, > src, Makefile, README.md
        tree.select(3)
        #expect(tree.selectedRows == [3])
        tree.toggleSelected(0)
        #expect(tree.selectedRows == [0, 3])
        #expect(tree.selectedEntries.map(\.path) == ["docs", "README.md"])
        #expect(tree.selection == 0, "the row added last is the one the keys go from")
        tree.toggleSelected(3)
        #expect(tree.selectedRows == [0], "taken out again")
        #expect(tree.selection == 0)
        tree.toggleSelected(0)
        #expect(tree.selectedRows.isEmpty && tree.selection == nil, "and the last one taken out leaves nothing")
        tree.toggleSelected(99)
        #expect(tree.selectedRows.isEmpty)
    }

    @Test("Taking out the row the keys go from leaves them on the nearest row still selected")
    func takingOutTheLead() {
        var tree = sample().tree()
        tree.select(0)
        tree.toggleSelected(1)
        tree.toggleSelected(3)
        tree.toggleSelected(3)
        #expect(tree.selectedRows == [0, 1])
        #expect(tree.selection == 1)
    }

    @Test("Extending to a row selects every row from where the selection started to there")
    func extendingTo() {
        var tree = sample().tree()
        tree.select(1)
        tree.extendSelection(to: 3)
        #expect(tree.selectedRows == [1, 2, 3])
        #expect(tree.selection == 3)
        tree.extendSelection(to: 0)
        #expect(tree.selectedRows == [0, 1], "from the same start, the other way")
        #expect(tree.selection == 0)
        tree.extendSelection(to: 99)
        #expect(tree.selectedRows == [0, 1], "no such row")
        // With nothing selected it is the row alone.
        var fresh = sample().tree()
        fresh.extendSelection(to: 2)
        #expect(fresh.selectedRows == [2])
    }

    @Test("Extending by a row at a time grows the selection, shrinks it back, and stops at the ends")
    func extendingBy() {
        var tree = sample().tree()
        tree.select(1)
        tree.extendSelection(by: 1)
        tree.extendSelection(by: 1)
        #expect(tree.selectedRows == [1, 2, 3])
        tree.extendSelection(by: 1)
        #expect(tree.selectedRows == [1, 2, 3], "the last row is the end")
        tree.extendSelection(by: -1)
        #expect(tree.selectedRows == [1, 2])
        tree.extendSelection(by: -2)
        #expect(tree.selectedRows == [0, 1])
        #expect(tree.selection == 0)
        // A row added on its own is where extending then starts.
        tree.select(0)
        tree.toggleSelected(2)
        tree.extendSelection(by: 1)
        #expect(tree.selectedRows == [2, 3])
    }

    @Test("Moving the selection, selecting, and revealing each leave one row selected")
    func backToOne() {
        var tree = sample().tree()
        tree.select(0)
        tree.extendSelection(to: 2)
        tree.moveSelection(by: 1)
        #expect(tree.selectedRows == [3])
        tree.extendSelection(to: 1)
        tree.select(2)
        #expect(tree.selectedRows == [2])
        tree.extendSelection(to: 0)
        tree.reveal("src/main.rs")
        #expect(tree.selectedEntries.map(\.path) == ["src/main.rs"])
    }

    @Test("Several rows stay selected when a folder is opened or the tree is read again, as far as they are still in view")
    func severalKept() {
        let disk = sample()
        var tree = disk.tree()
        tree.toggle(1)
        // > docs, v src, > core, main.rs, Makefile, README.md
        tree.select(3)
        tree.toggleSelected(5)
        tree.toggle(0)
        #expect(tree.selectedEntries.map(\.path) == ["src/main.rs", "README.md"])
        disk.folders[""] = disk.folders[""]?.filter { $0.path != "README.md" }
        tree.reload()
        #expect(tree.selectedEntries.map(\.path) == ["src/main.rs"])
        // v docs, plan.md, v src, > core, main.rs, Makefile
        tree.toggleSelected(5)
        tree.toggle(2)
        #expect(tree.selectedEntries.map(\.path) == ["Makefile"], "what a closed folder hides is no longer selected")
    }
}
