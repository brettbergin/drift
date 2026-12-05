import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The tree does things to files: a new file, a new folder, a new
/// name, a move by dragging, and the Trash, from its menu and its
/// keys. A document whose file is renamed or moved keeps its tab and
/// what was typed in it.
///
/// Every file here is in a folder made for the test, and what is
/// "moved to the Trash" goes to a folder beside it: the real Trash is
/// never touched, and nothing is asked that a test did not answer.
@MainActor
@Suite("Tree files")
struct TreeFilesWindowTests {
    /// A window on a folder, with somewhere of its own for the Trash.
    @MainActor
    private final class Fixture {
        let folder: TestFolder
        let controller: EditorWindowController
        /// What went to the "Trash", as paths from the folder.
        var trashed: [String] = []
        /// What was asked before trashing, and what to answer.
        var trashQuestions: [TreeFileActions.TrashQuestion] = []
        var trashAnswer = true
        /// What was asked about writing over, and what to answer.
        var replaceQuestions: [String] = []
        var replaceAnswer = false
        /// What the window said it could not do.
        var told: [(message: String, detail: String)] = []
        private let trash: URL

        init(_ files: [String: String]) throws {
            _ = NSApplication.shared
            folder = try TestFolder(files)
            trash = FileManager.default.temporaryDirectory.appendingPathComponent("drift-ui-trash-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: trash, withIntermediateDirectories: true)
            let session = try EngineSession()
            controller = EditorWindowController(
                document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 900, height: 500)
            )
            controller.grid.animation = .off
            controller.askToSave = { info in
                Issue.record("asked about \(info.name), which no test said to expect")
                return .cancel
            }
            controller.tell = { [unowned self] message, detail in told.append((message, detail)) }
            controller.treeFiles.trash = { [unowned self] url in
                trashed.append(String(url.path.dropFirst(folder.path.count + 1)))
                try FileManager.default.moveItem(at: url, to: trash.appendingPathComponent("\(trashed.count)-" + url.lastPathComponent))
            }
            controller.treeFiles.askToTrash = { [unowned self] question in
                trashQuestions.append(question)
                return trashAnswer
            }
            controller.treeFiles.askToReplace = { [unowned self] name in
                replaceQuestions.append(name)
                return replaceAnswer
            }
            let workspace = try Workspace.open(path: folder.path, in: session)
            try workspace.finishIndexing()
            controller.openFolder(workspace)
            controller.window?.layoutIfNeeded()
        }

        deinit {
            try? FileManager.default.removeItem(at: trash)
        }

        var tree: FileTreeView { controller.fileTree }
        var names: [String] { tree.tree.rows.map(\.entry.name) }
        var paths: [String] { tree.tree.rows.map(\.entry.path) }

        func exists(_ name: String) -> Bool {
            FileManager.default.fileExists(atPath: folder.path + "/" + name)
        }

        func read(_ name: String) -> String? {
            try? String(contentsOfFile: folder.path + "/" + name, encoding: .utf8)
        }

        /// The middle of the row of the entry at `path`, opening the
        /// folders it is in if need be.
        func point(of path: String) throws -> CGPoint {
            if !paths.contains(path) { tree.tree.reveal(path) }
            let row = try #require(paths.firstIndex(of: path), "\(path) is not in the tree")
            let frame = tree.rowFrame(row)
            return CGPoint(x: frame.midX, y: frame.midY)
        }

        /// A point below every row.
        var emptySpace: CGPoint {
            let last = tree.rowFrame(max(0, tree.tree.rows.count - 1))
            return CGPoint(x: last.midX, y: last.maxY + 40)
        }

        /// Chooses `title` from the menu a right click at `point` brings up.
        func choose(_ title: String, at point: CGPoint) throws {
            let menu = tree.contextMenu(at: point)
            let item = try #require(menu.items.first { $0.title == title }, "the menu has no \(title)")
            #expect(item.isEnabled)
            let target = try #require(item.target as? NSObject)
            _ = target.perform(item.action, with: item)
        }

        /// Types `name` into the field a rename puts up, and presses
        /// Return.
        func name(_ name: String) throws {
            let field = try #require(tree.nameField, "nothing is being named")
            field.stringValue = name
            tree.commitRename()
        }

        func type(_ text: String) {
            controller.editor.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        }

        func text() throws -> String {
            try controller.editorDocument.text(in: TextRange(start: 0, end: 10000))
        }
    }

    private func sample() throws -> Fixture {
        try Fixture([
            "src/main.rs": "fn main() {}\n",
            "src/lib.rs": "pub fn lib() {}\n",
            "docs/plan.md": "# plan\n",
            "README.md": "# sample\n",
            "notes.txt": "notes\n",
        ])
    }

    private func key(_ characters: String, code: UInt16, modifiers: NSEvent.ModifierFlags = [], in window: NSWindow) throws -> NSEvent {
        try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: window.windowNumber,
            context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
    }

    // MARK: The menu

    @Test("A right click on a row selects it and offers what can be done to it")
    func menuOnARow() throws {
        let fixture = try sample()
        let menu = fixture.tree.contextMenu(at: try fixture.point(of: "README.md"))
        #expect(menu.items.map { $0.isSeparatorItem ? "-" : $0.title } == [
            "New File", "New Folder", "-", "Rename...", "Duplicate", "Move to Trash", "-", "Reveal in Finder",
        ])
        #expect(menu.items.filter { !$0.isSeparatorItem }.allSatisfy { $0.isEnabled })
        #expect(fixture.tree.tree.selected?.path == "README.md")
        #expect(fixture.controller.tabs.count == 1 && fixture.controller.currentTab.path == nil, "and opens nothing")
    }

    @Test("A right click below the rows offers only what is new, in the folder itself")
    func menuOnNothing() throws {
        let fixture = try sample()
        let menu = fixture.tree.contextMenu(at: fixture.emptySpace)
        #expect(menu.items.map(\.title) == ["New File", "New Folder"])
        try fixture.choose("New File", at: fixture.emptySpace)
        #expect(fixture.exists("untitled"))
    }

    // MARK: New

    @Test("New File on a folder makes a file in it and asks its name there in the tree; named, it opens")
    func newFile() throws {
        let fixture = try sample()
        try fixture.choose("New File", at: try fixture.point(of: "src"))
        #expect(fixture.read("src/untitled") == "", "it is on disk at once, empty")
        #expect(fixture.tree.tree.selected?.path == "src/untitled", "the folder is open and the file selected")
        let field = try #require(fixture.tree.nameField)
        #expect(field.stringValue == "untitled")
        #expect(field.superview === fixture.tree)
        #expect(fixture.controller.currentTab.path == nil, "nothing opens until it has its name")

        try fixture.name("util.rs")
        #expect(fixture.tree.nameField == nil)
        #expect(fixture.read("src/util.rs") == "")
        #expect(!fixture.exists("src/untitled"))
        #expect(fixture.controller.currentTab.path == fixture.folder.path + "/src/util.rs")
        #expect(fixture.controller.tabs.map(\.title) == ["util.rs"])
        #expect(fixture.tree.tree.selected?.path == "src/util.rs")
        #expect(fixture.controller.window?.firstResponder === fixture.controller.editor, "ready to type in")
        #expect(fixture.told.isEmpty && fixture.trashed.isEmpty)
    }

    @Test("New File on a file makes one beside it, and Escape leaves it as untitled")
    func newFileBesideAFile() throws {
        let fixture = try sample()
        try fixture.choose("New File", at: try fixture.point(of: "docs/plan.md"))
        #expect(fixture.tree.tree.selected?.path == "docs/untitled")
        fixture.tree.cancelRename()
        #expect(fixture.tree.nameField == nil)
        #expect(fixture.read("docs/untitled") == "")
        #expect(fixture.controller.currentTab.path == nil, "and it is not opened")
        // Another is another.
        try fixture.choose("New File", at: try fixture.point(of: "docs/plan.md"))
        #expect(fixture.tree.tree.selected?.path == "docs/untitled 2")
    }

    @Test("A new file given a name that is taken keeps its own, and says why")
    func newFileNameTaken() throws {
        let fixture = try sample()
        try fixture.choose("New File", at: try fixture.point(of: "src"))
        try fixture.name("main.rs")
        #expect(fixture.replaceQuestions == ["main.rs"], "it asks before anything is written over")
        #expect(fixture.read("src/main.rs") == "fn main() {}\n")
        #expect(fixture.read("src/untitled") == "")
        #expect(fixture.trashed.isEmpty)
    }

    @Test("New Folder makes a folder and asks its name; no tab comes of it")
    func newFolder() throws {
        let fixture = try sample()
        try fixture.choose("New Folder", at: try fixture.point(of: "src"))
        #expect(fixture.tree.tree.selected?.path == "src/untitled folder")
        try fixture.name("core")
        var isFolder: ObjCBool = false
        #expect(FileManager.default.fileExists(atPath: fixture.folder.path + "/src/core", isDirectory: &isFolder) && isFolder.boolValue)
        #expect(!fixture.exists("src/untitled folder"))
        #expect(fixture.tree.tree.selected?.path == "src/core")
        #expect(fixture.controller.tabs.count == 1 && fixture.controller.currentTab.path == nil)
    }

    // MARK: Rename

    @Test("Renaming an open file keeps its tab and what was typed, and the document follows the file")
    func renameOpenFile() throws {
        let fixture = try sample()
        fixture.controller.openFile("src/main.rs")
        fixture.type("// typed\n")
        let tab = fixture.controller.currentTab
        let document = tab.id
        var moved: [[DocumentID]] = []
        fixture.controller.treeFiles.onMoved = { moved.append($0) }

        try fixture.choose("Rename...", at: try fixture.point(of: "src/main.rs"))
        let field = try #require(fixture.tree.nameField)
        #expect(field.stringValue == "main.rs")
        try fixture.name("app.rs")

        #expect(fixture.read("src/app.rs") == "fn main() {}\n", "the file moved as it was on disk")
        #expect(!fixture.exists("src/main.rs"))
        #expect(fixture.controller.tabs.count == 1)
        #expect(fixture.controller.currentTab === tab, "the same tab")
        #expect(tab.id == document, "on the same document")
        #expect(tab.title == "app.rs")
        #expect(tab.path == fixture.folder.path + "/src/app.rs")
        #expect(tab.isDirty)
        #expect(try fixture.text() == "// typed\nfn main() {}\n")
        #expect(fixture.controller.window?.title == "app.rs")
        #expect(fixture.tree.tree.selected?.path == "src/app.rs")
        #expect(moved == [[document]], "and the other windows are told")
        // Saving writes where the file is now.
        fixture.controller.saveDocument(nil)
        #expect(fixture.read("src/app.rs") == "// typed\nfn main() {}\n")
        #expect(!fixture.exists("src/main.rs"))
        #expect(fixture.told.isEmpty && fixture.trashed.isEmpty && fixture.replaceQuestions.isEmpty)
        // And the session records the new path.
        #expect(fixture.controller.sessionWindow()?.path == fixture.folder.path + "/src/app.rs")
    }

    @Test("Renaming a folder takes the documents open in it along, and leaves it open in the tree")
    func renameFolder() throws {
        let fixture = try sample()
        fixture.controller.openFile("src/main.rs")
        fixture.type("x")
        fixture.controller.openFile("README.md")
        try fixture.choose("Rename...", at: try fixture.point(of: "src"))
        try fixture.name("source")
        #expect(fixture.read("source/main.rs") == "fn main() {}\n")
        #expect(!fixture.exists("src"))
        #expect(fixture.controller.tabs.map(\.path) == [fixture.folder.path + "/source/main.rs", fixture.folder.path + "/README.md"])
        #expect(fixture.controller.tabs[0].isDirty)
        #expect(fixture.paths.contains("source/main.rs"), "still open, under its new name")
        #expect(fixture.tree.tree.selected?.path == "source")
        #expect(fixture.controller.currentTab.title == "README.md", "the tab being looked at is still the one")
    }

    @Test("A name that is taken is asked about; no leaves everything, yes sends what was there to the Trash")
    func renameOntoAnother() throws {
        let fixture = try sample()
        try fixture.choose("Rename...", at: try fixture.point(of: "notes.txt"))
        try fixture.name("README.md")
        #expect(fixture.replaceQuestions == ["README.md"])
        #expect(fixture.read("notes.txt") == "notes\n" && fixture.read("README.md") == "# sample\n")
        #expect(fixture.trashed.isEmpty)

        fixture.replaceAnswer = true
        try fixture.choose("Rename...", at: try fixture.point(of: "notes.txt"))
        try fixture.name("README.md")
        #expect(fixture.read("README.md") == "notes\n")
        #expect(!fixture.exists("notes.txt"))
        #expect(fixture.trashed == ["README.md"], "to the Trash, not gone")
        #expect(fixture.told.isEmpty)
    }

    @Test("Nothing takes the place of a file that is open with changes not saved")
    func renameOntoUnsaved() throws {
        let fixture = try sample()
        fixture.controller.openFile("README.md")
        fixture.type("unsaved ")
        fixture.replaceAnswer = true
        try fixture.choose("Rename...", at: try fixture.point(of: "notes.txt"))
        try fixture.name("README.md")
        #expect(fixture.told.count == 1)
        #expect(fixture.told.first?.detail.contains("unsaved changes") == true)
        #expect(fixture.read("notes.txt") == "notes\n" && fixture.read("README.md") == "# sample\n")
        #expect(fixture.trashed.isEmpty)
        #expect(try fixture.text() == "unsaved # sample\n")
    }

    @Test("A file that replaces an open one that has no changes takes over; the replaced one's tab closes")
    func renameOntoOpenClean() throws {
        let fixture = try sample()
        fixture.controller.openFile("README.md")
        fixture.controller.openFile("notes.txt")
        fixture.replaceAnswer = true
        try fixture.choose("Rename...", at: try fixture.point(of: "notes.txt"))
        try fixture.name("README.md")
        #expect(fixture.controller.tabs.map(\.path) == [fixture.folder.path + "/README.md"])
        #expect(try fixture.text() == "notes\n")
        #expect(fixture.trashed == ["README.md"])
    }

    @Test("A name that cannot be one changes nothing, and says why")
    func renameBadly() throws {
        let fixture = try sample()
        for (bad, why) in [("", "A name cannot be empty."), ("a/b", "\"a/b\" cannot be a name: a name has no slash in it, and is not \".\" or \"..\".")] {
            try fixture.choose("Rename...", at: try fixture.point(of: "notes.txt"))
            try fixture.name(bad)
            #expect(fixture.told.last?.detail == why)
        }
        #expect(fixture.told.count == 2)
        #expect(fixture.read("notes.txt") == "notes\n")
        #expect(fixture.names.contains("notes.txt"))
    }

    @Test("Giving back the name it had is nothing at all")
    func renameToTheSame() throws {
        let fixture = try sample()
        try fixture.choose("Rename...", at: try fixture.point(of: "notes.txt"))
        try fixture.name("notes.txt")
        #expect(fixture.told.isEmpty && fixture.replaceQuestions.isEmpty)
        #expect(fixture.read("notes.txt") == "notes\n")
        #expect(fixture.tree.nameField == nil)
    }

    @Test("Naming selects the name without its extension, as Finder does, and Escape puts the field away")
    func renameField() throws {
        let fixture = try sample()
        let window = try #require(fixture.controller.window)
        try fixture.choose("Rename...", at: try fixture.point(of: "src/main.rs"))
        let field = try #require(fixture.tree.nameField)
        #expect(fixture.tree.selectedNameRange(of: "main.rs") == NSRange(location: 0, length: 4))
        #expect(fixture.tree.selectedNameRange(of: ".gitignore") == NSRange(location: 0, length: 10))
        #expect(fixture.tree.selectedNameRange(of: "Makefile") == NSRange(location: 0, length: 8))
        let row = try #require(fixture.paths.firstIndex(of: "src/main.rs"))
        #expect(fixture.tree.rowFrame(row).contains(CGPoint(x: field.frame.midX, y: field.frame.midY)), "over its row")
        #expect(field.window === window)
        fixture.tree.cancelRename()
        #expect(fixture.tree.nameField == nil)
        #expect(field.superview == nil)
        #expect(fixture.read("src/main.rs") == "fn main() {}\n")
    }

    // MARK: The Trash

    @Test("Move to Trash asks first, and no leaves the file where it is")
    func trashAsks() throws {
        let fixture = try sample()
        fixture.trashAnswer = false
        try fixture.choose("Move to Trash", at: try fixture.point(of: "notes.txt"))
        #expect(fixture.trashQuestions == [TreeFileActions.TrashQuestion(name: "notes.txt", isFolder: false, unsaved: 0)])
        #expect(fixture.trashed.isEmpty)
        #expect(fixture.read("notes.txt") == "notes\n")
        #expect(fixture.names.contains("notes.txt"))
    }

    @Test("Said yes, the file goes to the Trash and out of the tree, and its tab closes")
    func trash() throws {
        let fixture = try sample()
        fixture.controller.openFile("README.md")
        fixture.controller.openFile("notes.txt")
        try fixture.choose("Move to Trash", at: try fixture.point(of: "notes.txt"))
        #expect(fixture.trashQuestions.count == 1)
        #expect(fixture.trashed == ["notes.txt"], "through the Trash, which the test stands in for")
        #expect(!fixture.exists("notes.txt"))
        #expect(!fixture.names.contains("notes.txt"))
        #expect(fixture.controller.tabs.map(\.title) == ["README.md"])
        #expect(fixture.told.isEmpty)
    }

    @Test("The only file open has a tab with a close mark, and closing it leaves the window on the folder")
    func closeTheOnlyFile() throws {
        let fixture = try sample()
        let bar = fixture.controller.tabBar
        #expect(bar.isHidden, "an empty window has nothing to close")
        fixture.controller.openFile("notes.txt")
        fixture.controller.window?.layoutIfNeeded()
        #expect(fixture.controller.tabs.count == 1)
        #expect(!bar.isHidden)
        #expect(bar.items.map(\.title) == ["notes.txt"])
        let mark = bar.closeFrame(0)
        #expect(mark != .zero)
        var closed = false
        fixture.controller.onClose = { _ in closed = true }
        bar.click(at: CGPoint(x: mark.midX, y: mark.midY))
        #expect(!closed, "the window is on the folder, not on the file")
        #expect(fixture.controller.tabs.count == 1)
        #expect(fixture.controller.currentTab.path == nil)
        #expect(bar.isHidden)
    }

    @Test("Closing the only file open with changes not saved asks once, and a cancel keeps it")
    func closeTheOnlyFileUnsaved() throws {
        let fixture = try sample()
        fixture.controller.openFile("notes.txt")
        fixture.type("more ")
        var asked = 0
        fixture.controller.askToSave = { _ in
            asked += 1
            return .cancel
        }
        #expect(!fixture.controller.close(fixture.controller.currentTab))
        #expect(asked == 1)
        #expect(fixture.controller.tabs.map(\.title) == ["notes.txt"])
        fixture.controller.askToSave = { _ in
            asked += 1
            return .discard
        }
        #expect(fixture.controller.close(fixture.controller.currentTab))
        #expect(asked == 2, "asked once more, not twice")
        #expect(fixture.controller.tabs.count == 1)
        #expect(fixture.controller.currentTab.path == nil)
    }

    @Test("Trashing the only file open leaves the window, on an empty document")
    func trashTheOnlyTab() throws {
        let fixture = try sample()
        fixture.controller.openFile("notes.txt")
        var closed = false
        fixture.controller.onClose = { _ in closed = true }
        try fixture.choose("Move to Trash", at: try fixture.point(of: "notes.txt"))
        #expect(!closed, "the window is on the folder, not on the file")
        #expect(fixture.controller.tabs.count == 1)
        #expect(fixture.controller.currentTab.path == nil)
        #expect(fixture.trashed == ["notes.txt"])
    }

    @Test("A trashed file with changes not saved keeps its tab and its text, and the question says so")
    func trashUnsaved() throws {
        let fixture = try sample()
        fixture.controller.openFile("src/main.rs")
        fixture.type("// keep\n")
        fixture.controller.openFile("src/lib.rs")
        try fixture.choose("Move to Trash", at: try fixture.point(of: "src"))
        #expect(fixture.trashQuestions == [TreeFileActions.TrashQuestion(name: "src", isFolder: true, unsaved: 1)])
        #expect(fixture.trashed == ["src"])
        #expect(fixture.controller.tabs.map(\.title) == ["main.rs"], "the one with nothing to lose has closed")
        #expect(fixture.controller.currentTab.isDirty)
        #expect(try fixture.text() == "// keep\nfn main() {}\n")
    }

    @Test("If the Trash will not take it, it stays, and the window says why")
    func trashFails() throws {
        let fixture = try sample()
        fixture.controller.openFile("notes.txt")
        fixture.controller.treeFiles.trash = { _ in throw CocoaError(.fileWriteNoPermission) }
        try fixture.choose("Move to Trash", at: try fixture.point(of: "notes.txt"))
        #expect(fixture.told.count == 1)
        #expect(fixture.read("notes.txt") == "notes\n")
        #expect(fixture.controller.tabs.map(\.title) == ["notes.txt"])
    }

    // MARK: Dragging

    @Test("A row dropped on a folder moves into it, and an open document follows")
    func dropOnAFolder() throws {
        let fixture = try sample()
        fixture.controller.openFile("notes.txt")
        fixture.type("more ")
        let tab = fixture.controller.currentTab
        let over = try fixture.point(of: "docs")
        #expect(fixture.tree.dropFolder(at: over) == "docs")
        #expect(fixture.tree.drop([fixture.folder.path + "/notes.txt"], at: over))
        #expect(fixture.read("docs/notes.txt") == "notes\n")
        #expect(!fixture.exists("notes.txt"))
        #expect(fixture.controller.currentTab === tab)
        #expect(tab.path == fixture.folder.path + "/docs/notes.txt")
        #expect(try fixture.text() == "more notes\n")
        #expect(fixture.tree.tree.selected?.path == "docs/notes.txt", "and the tree shows where it went")
    }

    @Test("Dropped on a file it goes into that file's folder, and below the rows into the folder itself")
    func dropBesideAFile() throws {
        let fixture = try sample()
        let over = try fixture.point(of: "src/lib.rs")
        #expect(fixture.tree.dropFolder(at: over) == "src")
        #expect(fixture.tree.drop([fixture.folder.path + "/notes.txt"], at: over))
        #expect(fixture.read("src/notes.txt") == "notes\n")
        #expect(fixture.tree.dropFolder(at: fixture.emptySpace) == "")
        #expect(fixture.tree.drop([fixture.folder.path + "/src/notes.txt"], at: fixture.emptySpace))
        #expect(fixture.read("notes.txt") == "notes\n")
        #expect(!fixture.exists("src/notes.txt"))
    }

    @Test("A folder is not dropped into itself, and a drop where a thing already is does nothing")
    func dropNowhere() throws {
        let fixture = try sample()
        _ = fixture.tree.drop([fixture.folder.path + "/src"], at: try fixture.point(of: "src/lib.rs"))
        #expect(fixture.told.count == 1)
        #expect(fixture.told.first?.detail == "\"src\" cannot be moved into itself.")
        #expect(fixture.read("src/lib.rs") == "pub fn lib() {}\n")
        _ = fixture.tree.drop([fixture.folder.path + "/notes.txt"], at: fixture.emptySpace)
        #expect(fixture.told.count == 1, "already there: nothing to say")
        #expect(fixture.read("notes.txt") == "notes\n")
    }

    @Test("A drop onto a file of the same name asks before it is written over")
    func dropOntoAnother() throws {
        let fixture = try sample()
        try fixture.folder.write("other\n", to: "docs/notes.txt")
        fixture.controller.reloadFolder()
        _ = fixture.tree.drop([fixture.folder.path + "/notes.txt"], at: try fixture.point(of: "docs"))
        #expect(fixture.replaceQuestions == ["notes.txt"])
        #expect(fixture.read("docs/notes.txt") == "other\n" && fixture.read("notes.txt") == "notes\n")
        fixture.replaceAnswer = true
        _ = fixture.tree.drop([fixture.folder.path + "/notes.txt"], at: try fixture.point(of: "docs"))
        #expect(fixture.read("docs/notes.txt") == "notes\n")
        #expect(fixture.trashed == ["docs/notes.txt"])
    }

    @Test("A file dragged in from outside the folder is copied in, and stays where it came from")
    func dropFromOutside() throws {
        let fixture = try sample()
        let outside = try TestFolder(["from-finder.txt": "outside\n"])
        #expect(fixture.tree.drop([outside.path + "/from-finder.txt"], at: try fixture.point(of: "docs")))
        #expect(fixture.read("docs/from-finder.txt") == "outside\n")
        #expect(FileManager.default.fileExists(atPath: outside.path + "/from-finder.txt"))
        #expect(fixture.tree.tree.selected?.path == "docs/from-finder.txt")
    }

    @Test("A press and a let go on a file opens it; a press and a drag carries its file instead")
    func pressAndDrag() throws {
        let fixture = try sample()
        let window = try #require(fixture.controller.window)
        var carried: [Int] = []
        fixture.tree.beginDrag = { row, _ in carried.append(row) }
        func mouse(_ type: NSEvent.EventType, _ point: CGPoint) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(
                with: type, location: fixture.tree.convert(point, to: nil), modifierFlags: [], timestamp: 0,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
            ))
        }
        let readme = try fixture.point(of: "README.md")
        let row = try #require(fixture.paths.firstIndex(of: "README.md"))
        // Dragged: no tab, and the row is what is carried.
        fixture.tree.mouseDown(with: try mouse(.leftMouseDown, readme))
        #expect(fixture.tree.tree.selected?.path == "README.md")
        fixture.tree.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: readme.x + 1, y: readme.y + 1)))
        #expect(carried.isEmpty, "a tremble is not a drag")
        fixture.tree.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: readme.x + 30, y: readme.y - 40)))
        fixture.tree.mouseUp(with: try mouse(.leftMouseUp, CGPoint(x: readme.x + 30, y: readme.y - 40)))
        #expect(carried == [row])
        #expect(fixture.controller.currentTab.path == nil, "dragging a file does not open it")
        // Pressed and let go: opened.
        fixture.tree.mouseDown(with: try mouse(.leftMouseDown, readme))
        fixture.tree.mouseUp(with: try mouse(.leftMouseUp, readme))
        #expect(fixture.controller.currentTab.path == fixture.folder.path + "/README.md")
        #expect(carried == [row])
    }

    @Test("What is carried is the file itself: moved inside drift, only ever copied outside it")
    func whatIsCarried() throws {
        let fixture = try sample()
        let row = try #require(fixture.paths.firstIndex(of: "README.md"))
        let item = try #require(fixture.tree.pasteboardItem(forRow: row))
        let carried = try #require(item.string(forType: .fileURL))
        #expect(URL(string: carried)?.path == fixture.folder.path + "/README.md")
        #expect(fixture.tree.dragOperations(for: .outsideApplication) == .copy)
        #expect(fixture.tree.dragOperations(for: .withinApplication).contains(.move))
        #expect(fixture.tree.pasteboardItem(forRow: 99) == nil)
    }

    // MARK: Keys and commands

    @Test("With the keyboard in the tree, F2 renames and Cmd+Delete moves to the Trash; elsewhere they are not the tree's")
    func keys() throws {
        let fixture = try sample()
        let window = try #require(fixture.controller.window)
        _ = try fixture.point(of: "notes.txt")
        fixture.tree.tree.reveal("notes.txt")
        let f2 = try key(String(UnicodeScalar(NSF2FunctionKey)!), code: 120, modifiers: [.function], in: window)
        let cmdDelete = try key("\u{7F}", code: 51, modifiers: [.command], in: window)

        window.makeFirstResponder(fixture.controller.editor)
        #expect(!fixture.tree.performKeyEquivalent(with: f2), "in the text, F2 is Rename Symbol's")
        #expect(!fixture.tree.performKeyEquivalent(with: cmdDelete))
        #expect(fixture.tree.nameField == nil && fixture.trashQuestions.isEmpty)

        window.makeFirstResponder(fixture.tree)
        #expect(fixture.tree.performKeyEquivalent(with: f2))
        #expect(fixture.tree.nameField?.stringValue == "notes.txt")
        fixture.tree.cancelRename()
        #expect(window.firstResponder === fixture.tree, "the keyboard is back in the tree")

        #expect(fixture.tree.performKeyEquivalent(with: cmdDelete))
        #expect(fixture.trashQuestions.map(\.name) == ["notes.txt"])
        #expect(fixture.trashed == ["notes.txt"])
    }

    @Test("Return still opens a file, and does not rename it")
    func returnOpens() throws {
        let fixture = try sample()
        let window = try #require(fixture.controller.window)
        fixture.tree.tree.reveal("notes.txt")
        window.makeFirstResponder(fixture.tree)
        fixture.tree.keyDown(with: try key("\r", code: 36, in: window))
        #expect(fixture.controller.currentTab.path == fixture.folder.path + "/notes.txt")
        #expect(fixture.tree.nameField == nil)
    }

    @Test("The commands act on the tree's selection, which is the file being looked at")
    func commands() throws {
        let fixture = try sample()
        func item(_ action: Selector) -> NSMenuItem { NSMenuItem(title: "", action: action, keyEquivalent: "") }
        let all = [
            #selector(EditorWindowController.newFileInTree(_:)), #selector(EditorWindowController.newFolderInTree(_:)),
            #selector(EditorWindowController.renameInTree(_:)), #selector(EditorWindowController.moveToTrashInTree(_:)),
        ]
        #expect(fixture.controller.validateMenuItem(item(all[0])) && fixture.controller.validateMenuItem(item(all[1])))
        #expect(!fixture.controller.validateMenuItem(item(all[2])), "nothing is selected to rename")
        #expect(!fixture.controller.validateMenuItem(item(all[3])))

        fixture.controller.openFile("src/main.rs")
        let valid = all.map { fixture.controller.validateMenuItem(item($0)) }
        #expect(valid == [true, true, true, true])
        // With the sidebar put away, renaming brings it back to ask in.
        fixture.controller.toggleSidebar(nil)
        fixture.controller.renameInTree(nil)
        #expect(!fixture.controller.sidebar.isHidden)
        try fixture.name("app.rs")
        #expect(fixture.controller.currentTab.title == "app.rs")

        fixture.controller.newFileInTree(nil)
        #expect(fixture.tree.tree.selected?.path == "src/untitled", "beside the file that was selected")
        fixture.tree.cancelRename()
        fixture.controller.newFolderInTree(nil)
        #expect(fixture.tree.tree.selected?.path == "src/untitled folder")
        fixture.tree.cancelRename()

        fixture.tree.tree.reveal("notes.txt")
        fixture.controller.moveToTrashInTree(nil)
        #expect(fixture.trashed == ["notes.txt"])
    }

    @Test("A window with no folder has none of this")
    func noFolder() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession()), contentSize: NSSize(width: 900, height: 500)
        )
        for action in [
            #selector(EditorWindowController.newFileInTree(_:)), #selector(EditorWindowController.newFolderInTree(_:)),
            #selector(EditorWindowController.renameInTree(_:)), #selector(EditorWindowController.moveToTrashInTree(_:)),
        ] {
            #expect(!controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")))
        }
        controller.newFileInTree(nil)
        controller.moveToTrashInTree(nil)
    }

    // MARK: Other windows

    @Test("A window that has the document as a tab, and was not the one that moved the file, shows its new name")
    func anotherWindow() throws {
        let fixture = try sample()
        let session = fixture.controller.editorDocument.session
        // A second window, on no folder, with a file of the first's.
        let other = EditorWindowController(
            document: try EditorDocument.open(path: fixture.folder.path + "/notes.txt", in: session),
            contentSize: NSSize(width: 600, height: 400)
        )
        other.grid.animation = .off
        other.editor.insertText("mine ", replacementRange: NSRange(location: NSNotFound, length: 0))
        fixture.controller.treeFiles.onMoved = { other.documentsWereMoved($0) }
        try fixture.choose("Rename...", at: try fixture.point(of: "notes.txt"))
        try fixture.name("renamed.txt")
        #expect(other.currentTab.title == "renamed.txt")
        #expect(other.currentTab.path == fixture.folder.path + "/renamed.txt")
        #expect(other.window?.title == "renamed.txt")
        #expect(other.currentTab.isDirty)
        #expect(try other.editorDocument.text(in: TextRange(start: 0, end: 100)) == "mine notes\n")
    }

    // MARK: What was there before still works

    @Test("The tree still says when a folder is opened or closed, and still marks what git says changed")
    func theRestOfTheTree() throws {
        let fixture = try sample()
        var changes = 0
        fixture.tree.onExpandedChange = { changes += 1 }
        fixture.tree.click(at: try fixture.point(of: "src"))
        #expect(changes == 1)
        try fixture.choose("New File", at: try fixture.point(of: "docs"))
        #expect(changes == 2, "docs was opened to show the new file")
        fixture.tree.cancelRename()
        fixture.tree.marks = TreeMarks()
        #expect(fixture.tree.mark(ofRow: 0) == nil)
    }
}
