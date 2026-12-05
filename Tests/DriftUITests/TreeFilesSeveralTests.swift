import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// More of what the tree does to files: several rows selected at once,
/// to trash or to drag together; Duplicate; and Reveal in Finder.
///
/// Every file here is in a folder made for the test, what is "moved to
/// the Trash" goes to a folder beside it, and Finder is a list the
/// test reads: nothing real is trashed, asked, or opened.
@MainActor
@Suite("Tree files: several rows, Duplicate, Reveal")
struct TreeFilesSeveralTests {
    /// A window on a folder, with somewhere of its own for the Trash
    /// and for what Finder is asked to show.
    @MainActor
    private final class Fixture {
        let folder: TestFolder
        let controller: EditorWindowController
        /// What went to the "Trash", as paths from the folder.
        var trashed: [String] = []
        var trashQuestions: [TreeFileActions.TrashQuestion] = []
        var trashAnswer = true
        /// What was asked about writing over, one at a time and
        /// several at once, and what to answer.
        var replaceQuestions: [String] = []
        var replaceAllQuestions: [[String]] = []
        var replaceAnswer = false
        /// What Finder was asked to show, each time.
        var revealed: [[String]] = []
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
            controller.treeFiles.askToReplaceAll = { [unowned self] names in
                replaceAllQuestions.append(names)
                return replaceAnswer
            }
            controller.treeFiles.reveal = { [unowned self] urls in revealed.append(urls.map(\.path)) }
            let workspace = try Workspace.open(path: folder.path, in: session)
            try workspace.finishIndexing()
            controller.openFolder(workspace)
            controller.window?.layoutIfNeeded()
        }

        deinit {
            try? FileManager.default.removeItem(at: trash)
        }

        var tree: FileTreeView { controller.fileTree }
        var paths: [String] { tree.tree.rows.map(\.entry.path) }
        /// The paths of the rows that are selected, sorted: the order
        /// of the rows is the folder's to say, and FileTree's tests
        /// have it.
        var selected: [String] { tree.tree.selectedEntries.map(\.path).sorted() }

        func exists(_ name: String) -> Bool {
            FileManager.default.fileExists(atPath: folder.path + "/" + name)
        }

        func read(_ name: String) -> String? {
            try? String(contentsOfFile: folder.path + "/" + name, encoding: .utf8)
        }

        func row(of path: String) throws -> Int {
            if !paths.contains(path) { tree.tree.reveal(path) }
            return try #require(paths.firstIndex(of: path), "\(path) is not in the tree")
        }

        func point(of path: String) throws -> CGPoint {
            let frame = tree.rowFrame(try row(of: path))
            return CGPoint(x: frame.midX, y: frame.midY)
        }

        /// Selects the rows of `paths`, as Cmd-clicks would.
        func select(_ paths: [String]) throws {
            for path in paths where !self.paths.contains(path) { tree.tree.reveal(path) }
            tree.tree.select(try row(of: paths[0]))
            for path in paths.dropFirst() { tree.tree.toggleSelected(try row(of: path)) }
        }

        func mouse(_ type: NSEvent.EventType, _ point: CGPoint, _ modifiers: NSEvent.ModifierFlags = []) throws -> NSEvent {
            let window = try #require(controller.window)
            return try #require(NSEvent.mouseEvent(
                with: type, location: tree.convert(point, to: nil), modifierFlags: modifiers, timestamp: 0,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
            ))
        }

        /// A press and a let go on the row of `path`.
        func click(_ path: String, _ modifiers: NSEvent.ModifierFlags = []) throws {
            let point = try point(of: path)
            tree.mouseDown(with: try mouse(.leftMouseDown, point, modifiers))
            tree.mouseUp(with: try mouse(.leftMouseUp, point, modifiers))
        }

        func key(_ characters: String, code: UInt16, _ modifiers: NSEvent.ModifierFlags = []) throws -> NSEvent {
            let window = try #require(controller.window)
            return try #require(NSEvent.keyEvent(
                with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: window.windowNumber,
                context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
            ))
        }

        func titles(at point: CGPoint) -> [String] {
            tree.contextMenu(at: point).items.map { $0.isSeparatorItem ? "-" : $0.title }
        }

        func choose(_ title: String, at point: CGPoint) throws {
            let menu = tree.contextMenu(at: point)
            let item = try #require(menu.items.first { $0.title == title }, "the menu has no \(title)")
            #expect(item.isEnabled)
            let target = try #require(item.target as? NSObject)
            _ = target.perform(item.action, with: item)
        }

        func type(_ text: String) {
            controller.editor.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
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

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    // MARK: Selecting several rows

    @Test("A Cmd-click adds a row to what is selected, or takes it out, and opens nothing")
    func cmdClick() throws {
        let fixture = try sample()
        try fixture.click("README.md")
        #expect(fixture.selected == ["README.md"])
        let opened = fixture.controller.tabs.map(\.title)
        try fixture.click("notes.txt", [.command])
        #expect(fixture.selected == ["README.md", "notes.txt"])
        try fixture.click("docs", [.command])
        #expect(fixture.selected == ["README.md", "docs", "notes.txt"])
        #expect(fixture.tree.tree.expandedPaths.isEmpty, "a folder added to the selection is not opened")
        #expect(fixture.controller.tabs.map(\.title) == opened, "and a file added to it is not either")
        try fixture.click("README.md", [.command])
        #expect(fixture.selected == ["docs", "notes.txt"])
    }

    @Test("A Shift-click selects every row from the selected one to the clicked one, and opens nothing")
    func shiftClick() throws {
        let fixture = try sample()
        let all = fixture.paths
        try #require(all.count == 4)
        fixture.tree.tree.select(1)
        try fixture.click(all[3], [.shift])
        #expect(fixture.selected == all[1...3].sorted())
        try fixture.click(all[0], [.shift])
        #expect(fixture.selected == all[0...1].sorted(), "the other way from the same start")
        #expect(fixture.controller.tabs.count == 1 && fixture.controller.currentTab.path == nil)
        #expect(fixture.tree.tree.expandedPaths.isEmpty)
    }

    @Test("A plain click on one row of several selects that row alone")
    func plainClick() throws {
        let fixture = try sample()
        try fixture.select(["README.md", "notes.txt"])
        try fixture.click("notes.txt")
        #expect(fixture.selected == ["notes.txt"])
        #expect(fixture.controller.currentTab.path == fixture.folder.path + "/notes.txt", "and opens it, as a click does")
    }

    @Test("Shift and an arrow extend the selection a row at a time; an arrow alone goes back to one row")
    func shiftArrows() throws {
        let fixture = try sample()
        let all = fixture.paths
        let window = try #require(fixture.controller.window)
        window.makeFirstResponder(fixture.tree)
        fixture.tree.tree.select(1)
        let down = String(UnicodeScalar(NSDownArrowFunctionKey)!)
        let up = String(UnicodeScalar(NSUpArrowFunctionKey)!)
        fixture.tree.keyDown(with: try fixture.key(down, code: 125, [.shift, .function, .numericPad]))
        fixture.tree.keyDown(with: try fixture.key(down, code: 125, [.shift, .function, .numericPad]))
        #expect(fixture.selected == all[1...3].sorted())
        fixture.tree.keyDown(with: try fixture.key(up, code: 126, [.shift, .function, .numericPad]))
        #expect(fixture.selected == all[1...2].sorted())
        fixture.tree.keyDown(with: try fixture.key(up, code: 126, [.function, .numericPad]))
        #expect(fixture.selected == [all[1]])
        #expect(fixture.tree.tree.expandedPaths.isEmpty && fixture.controller.currentTab.path == nil, "nothing was opened")
    }

    // MARK: The menu, with several

    @Test("A right click on one of several selected rows keeps them, and offers no Rename; on another row it selects that one")
    func menuOnSeveral() throws {
        let fixture = try sample()
        try fixture.select(["README.md", "notes.txt"])
        let titles = fixture.titles(at: try fixture.point(of: "notes.txt"))
        #expect(fixture.selected == ["README.md", "notes.txt"])
        #expect(titles == ["New File", "New Folder", "-", "Duplicate", "Move to Trash", "-", "Reveal in Finder"])
        let alone = fixture.titles(at: try fixture.point(of: "docs"))
        #expect(fixture.selected == ["docs"])
        #expect(alone == ["New File", "New Folder", "-", "Rename...", "Duplicate", "Move to Trash", "-", "Reveal in Finder"])
    }

    // MARK: The Trash, with several

    @Test("Move to Trash on several rows asks once, for all of them, and no leaves them all")
    func trashSeveralAsks() throws {
        let fixture = try sample()
        fixture.trashAnswer = false
        try fixture.select(["README.md", "notes.txt", "docs"])
        try fixture.choose("Move to Trash", at: try fixture.point(of: "notes.txt"))
        #expect(fixture.trashQuestions == [TreeFileActions.TrashQuestion(name: "docs", isFolder: true, unsaved: 0, count: 3)])
        #expect(fixture.trashed.isEmpty)
        #expect(fixture.exists("README.md") && fixture.exists("notes.txt") && fixture.exists("docs/plan.md"))
    }

    @Test("Said yes, every selected row goes to the Trash, and their tabs close")
    func trashSeveral() throws {
        let fixture = try sample()
        fixture.controller.openFile("src/main.rs")
        fixture.controller.openFile("README.md")
        fixture.controller.openFile("notes.txt")
        try fixture.select(["README.md", "notes.txt"])
        try fixture.choose("Move to Trash", at: try fixture.point(of: "README.md"))
        #expect(fixture.trashQuestions.count == 1)
        #expect(fixture.trashQuestions.first?.count == 2)
        #expect(fixture.trashed.sorted() == ["README.md", "notes.txt"], "through the Trash the test stands in for")
        #expect(!fixture.exists("README.md") && !fixture.exists("notes.txt"))
        #expect(!fixture.paths.contains("README.md") && !fixture.paths.contains("notes.txt"))
        #expect(fixture.controller.tabs.map(\.title) == ["main.rs"])
        #expect(fixture.told.isEmpty)
    }

    @Test("A document with unsaved changes on one of several trashed files is counted in the question, and stays open")
    func trashSeveralUnsaved() throws {
        let fixture = try sample()
        fixture.controller.openFile("README.md")
        fixture.controller.openFile("notes.txt")
        fixture.type("more ")
        try fixture.select(["README.md", "notes.txt"])
        fixture.controller.moveToTrashInTree(nil)
        #expect(fixture.trashQuestions.map(\.unsaved) == [1])
        #expect(fixture.trashed.sorted() == ["README.md", "notes.txt"])
        #expect(fixture.controller.tabs.map(\.title) == ["notes.txt"])
        #expect(fixture.controller.currentTab.isDirty)
    }

    @Test("A folder selected with something in it goes to the Trash once, as the folder")
    func trashFolderAndWhatIsInIt() throws {
        let fixture = try sample()
        try fixture.select(["src/main.rs", "src", "notes.txt"])
        fixture.controller.moveToTrashInTree(nil)
        #expect(fixture.trashQuestions.map(\.count) == [2])
        #expect(fixture.trashed.sorted() == ["notes.txt", "src"])
        #expect(fixture.told.isEmpty)
    }

    @Test("Cmd+Delete in the tree moves every selected row to the Trash, asking once")
    func cmdDeleteSeveral() throws {
        let fixture = try sample()
        let window = try #require(fixture.controller.window)
        try fixture.select(["README.md", "notes.txt"])
        window.makeFirstResponder(fixture.tree)
        #expect(fixture.tree.performKeyEquivalent(with: try fixture.key("\u{7F}", code: 51, [.command])))
        #expect(fixture.trashQuestions.map(\.count) == [2])
        #expect(fixture.trashed.sorted() == ["README.md", "notes.txt"])
    }

    @Test("Rename and New File stay with one row: the one the keys go from")
    func oneRowStill() throws {
        let fixture = try sample()
        try fixture.select(["README.md", "notes.txt"])
        fixture.controller.renameInTree(nil)
        #expect(fixture.tree.nameField?.stringValue == "notes.txt")
        #expect(fixture.selected == ["notes.txt"])
        fixture.tree.cancelRename()
    }

    // MARK: Dragging several

    @Test("A drag that starts on one of several selected rows carries them all; one that starts elsewhere carries its own row")
    func dragSeveral() throws {
        let fixture = try sample()
        var carried: [Int] = []
        fixture.tree.beginDrag = { row, _ in carried.append(row) }
        try fixture.select(["README.md", "notes.txt"])
        let notes = try fixture.point(of: "notes.txt")
        fixture.tree.mouseDown(with: try fixture.mouse(.leftMouseDown, notes))
        #expect(fixture.selected == ["README.md", "notes.txt"], "a press on one of them keeps them")
        fixture.tree.mouseDragged(with: try fixture.mouse(.leftMouseDragged, CGPoint(x: notes.x + 30, y: notes.y - 40)))
        #expect(carried == [try fixture.row(of: "notes.txt")])
        let items = fixture.tree.pasteboardItems(forDragOf: try fixture.row(of: "notes.txt"))
        let urls = items.compactMap { $0.string(forType: .fileURL) }.compactMap { URL(string: $0)?.path }.sorted()
        #expect(urls == [fixture.folder.path + "/README.md", fixture.folder.path + "/notes.txt"])
        // A row that is not one of them is carried alone.
        let other = fixture.tree.pasteboardItems(forDragOf: try fixture.row(of: "docs"))
        #expect(other.compactMap { $0.string(forType: .fileURL) }.compactMap { URL(string: $0)?.path } == [fixture.folder.path + "/docs"])
        #expect(fixture.tree.pasteboardItems(forDragOf: 99).isEmpty)
    }

    @Test("A folder dragged with something in it carries the folder, not what is in it as well")
    func dragFolderAndWhatIsInIt() throws {
        let fixture = try sample()
        try fixture.select(["src/main.rs", "src"])
        let items = fixture.tree.pasteboardItems(forDragOf: try fixture.row(of: "src"))
        #expect(items.compactMap { $0.string(forType: .fileURL) }.compactMap { URL(string: $0)?.path } == [fixture.folder.path + "/src"])
    }

    @Test("Several rows dropped on a folder all move into it, and open documents follow")
    func dropSeveral() throws {
        let fixture = try sample()
        fixture.controller.openFile("notes.txt")
        fixture.type("more ")
        let tab = fixture.controller.currentTab
        try fixture.select(["README.md", "notes.txt"])
        let carried = fixture.tree.pasteboardItems(forDragOf: try fixture.row(of: "README.md"))
            .compactMap { $0.string(forType: .fileURL) }.compactMap { URL(string: $0)?.path }
        #expect(fixture.tree.drop(carried, at: try fixture.point(of: "docs")))
        #expect(fixture.read("docs/README.md") == "# sample\n" && fixture.read("docs/notes.txt") == "notes\n")
        #expect(!fixture.exists("README.md") && !fixture.exists("notes.txt"))
        #expect(tab.path == fixture.folder.path + "/docs/notes.txt")
        #expect(tab.isDirty, "with what was typed")
        #expect(fixture.replaceQuestions.isEmpty && fixture.replaceAllQuestions.isEmpty && fixture.trashed.isEmpty)
        #expect(fixture.told.isEmpty)
    }

    @Test("Several dropped where files of their names are is one question for the lot, and no moves none of those")
    func dropSeveralOntoOthers() throws {
        let fixture = try Fixture([
            "README.md": "new\n", "notes.txt": "new notes\n", "free.txt": "free\n",
            "docs/README.md": "old\n", "docs/notes.txt": "old notes\n",
        ])
        let whole = ["README.md", "free.txt", "notes.txt"].map { fixture.folder.path + "/" + $0 }
        #expect(fixture.tree.drop(whole, at: try fixture.point(of: "docs")))
        #expect(fixture.replaceAllQuestions == [["README.md", "notes.txt"]])
        #expect(fixture.replaceQuestions.isEmpty, "not one question each")
        #expect(fixture.read("docs/README.md") == "old\n" && fixture.read("docs/notes.txt") == "old notes\n")
        #expect(fixture.read("README.md") == "new\n" && fixture.read("notes.txt") == "new notes\n")
        #expect(fixture.read("docs/free.txt") == "free\n", "what nothing was in the way of moved")
        #expect(fixture.trashed.isEmpty)

        fixture.replaceAnswer = true
        let again = ["README.md", "notes.txt"].map { fixture.folder.path + "/" + $0 }
        #expect(fixture.tree.drop(again, at: try fixture.point(of: "docs")))
        #expect(fixture.replaceAllQuestions.count == 2)
        #expect(fixture.read("docs/README.md") == "new\n" && fixture.read("docs/notes.txt") == "new notes\n")
        #expect(fixture.trashed.sorted() == ["docs/README.md", "docs/notes.txt"], "what was replaced went to the Trash")
        #expect(!fixture.exists("README.md") && !fixture.exists("notes.txt"))
    }

    // MARK: Duplicate

    @Test("Duplicate copies a file beside itself as a copy, then a numbered one, and selects the copy")
    func duplicate() throws {
        let fixture = try sample()
        try fixture.choose("Duplicate", at: try fixture.point(of: "notes.txt"))
        #expect(fixture.read("notes copy.txt") == "notes\n")
        #expect(fixture.read("notes.txt") == "notes\n")
        #expect(fixture.selected == ["notes copy.txt"])
        try fixture.choose("Duplicate", at: try fixture.point(of: "notes.txt"))
        #expect(fixture.read("notes copy 2.txt") == "notes\n")
        #expect(fixture.read("notes copy.txt") == "notes\n")
        #expect(fixture.controller.tabs.count == 1 && fixture.controller.currentTab.path == nil, "a copy is not opened")
        #expect(fixture.trashed.isEmpty && fixture.replaceQuestions.isEmpty && fixture.told.isEmpty)
    }

    @Test("Duplicate copies a folder with what is in it, and a file in a folder stays in that folder")
    func duplicateFolder() throws {
        let fixture = try sample()
        try fixture.choose("Duplicate", at: try fixture.point(of: "src"))
        #expect(fixture.read("src copy/main.rs") == "fn main() {}\n" && fixture.read("src copy/lib.rs") == "pub fn lib() {}\n")
        #expect(fixture.selected == ["src copy"])
        try fixture.choose("Duplicate", at: try fixture.point(of: "docs/plan.md"))
        #expect(fixture.read("docs/plan copy.md") == "# plan\n")
        #expect(fixture.selected == ["docs/plan copy.md"])
    }

    @Test("The Duplicate command copies what is selected: every row of several, and nothing with none")
    func duplicateCommand() throws {
        let fixture = try sample()
        let action = #selector(EditorWindowController.duplicateInTree(_:))
        #expect(!fixture.controller.validateMenuItem(item(action)), "nothing is selected")
        fixture.controller.duplicateInTree(nil)
        #expect(!fixture.exists("notes copy.txt"))
        try fixture.select(["README.md", "notes.txt"])
        #expect(fixture.controller.validateMenuItem(item(action)))
        fixture.controller.duplicateInTree(nil)
        #expect(fixture.read("README copy.md") == "# sample\n" && fixture.read("notes copy.txt") == "notes\n")
        #expect(fixture.selected == ["README copy.md", "notes copy.txt"])
    }

    @Test("A document's unsaved text is not what Duplicate copies: the copy is the file as it is on disk")
    func duplicateUnsaved() throws {
        let fixture = try sample()
        fixture.controller.openFile("notes.txt")
        fixture.type("more ")
        let tab = fixture.controller.currentTab
        try fixture.choose("Duplicate", at: try fixture.point(of: "notes.txt"))
        #expect(fixture.read("notes copy.txt") == "notes\n")
        #expect(fixture.controller.currentTab === tab && tab.isDirty && tab.path == fixture.folder.path + "/notes.txt")
    }

    // MARK: Reveal in Finder

    @Test("Reveal in Finder shows the row's file, through what the window was given to show it with")
    func reveal() throws {
        let fixture = try sample()
        try fixture.choose("Reveal in Finder", at: try fixture.point(of: "src/main.rs"))
        #expect(fixture.revealed == [[fixture.folder.path + "/src/main.rs"]])
        try fixture.select(["README.md", "notes.txt"])
        fixture.controller.revealInFinderFromTree(nil)
        #expect(fixture.revealed.last?.sorted() == [fixture.folder.path + "/README.md", fixture.folder.path + "/notes.txt"])
    }

    @Test("With nothing selected the Reveal in Finder command shows the folder itself")
    func revealTheFolder() throws {
        let fixture = try sample()
        let action = #selector(EditorWindowController.revealInFinderFromTree(_:))
        #expect(fixture.controller.validateMenuItem(item(action)))
        fixture.controller.revealInFinderFromTree(nil)
        #expect(fixture.revealed == [[fixture.folder.path]])
    }

    // MARK: Commands

    @Test("Duplicate and Reveal in Finder are commands, in the File menu")
    func commands() throws {
        #expect(MainMenu.command("tree.duplicate")?.action == #selector(EditorWindowController.duplicateInTree(_:)))
        #expect(MainMenu.command("tree.reveal")?.action == #selector(EditorWindowController.revealInFinderFromTree(_:)))
    }

    @Test("A window with no folder has neither")
    func noFolder() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession()), contentSize: NSSize(width: 900, height: 500)
        )
        var revealed = 0
        controller.treeFiles.reveal = { _ in revealed += 1 }
        for action in [
            #selector(EditorWindowController.duplicateInTree(_:)), #selector(EditorWindowController.revealInFinderFromTree(_:)),
        ] {
            #expect(!controller.validateMenuItem(item(action)))
        }
        controller.duplicateInTree(nil)
        controller.revealInFinderFromTree(nil)
        #expect(revealed == 0)
    }

    // MARK: What was there before still works

    @Test("Several rows selected, the tree still says when a folder opens and still marks what git says changed")
    func theRestOfTheTree() throws {
        let fixture = try sample()
        var changes = 0
        fixture.tree.onExpandedChange = { changes += 1 }
        try fixture.click("README.md")
        try fixture.click("notes.txt", [.command])
        #expect(changes == 0, "selecting opens and closes nothing")
        try fixture.click("src")
        #expect(changes == 1)
        fixture.tree.marks = TreeMarks()
        #expect(fixture.tree.mark(ofRow: 0) == nil)
    }
}
