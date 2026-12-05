import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Getting around a folder by name: Go to Definition, Find References,
/// Go to Symbol in Folder, and Back and Forward through the places
/// jumps were made from. All of it from the symbol index, with no
/// language server.
///
/// These need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Navigation")
struct NavigationTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// Lines: 0 `class App:`, 1 `def run`, 2 `helper()`, 3 `Widget()`,
    /// 4 and 5 empty, 6 `def helper():`, 7 `pass`.
    private let app = "class App:\n    def run(self):\n        helper()\n        Widget()\n\n\ndef helper():\n    pass\n"

    private var files: [String: String] {
        [
            "src/app.py": app,
            "src/util.rs": "pub fn helper() {}\n\npub struct Config;\n",
            "web/main.ts": "function helper(): void {}\n\nclass Widget {}\n",
            "notes.txt": "helper is mentioned here\n\nWidget too\n",
        ]
    }

    /// The folders the test's windows are on, kept until it is over: a
    /// folder is removed from the disk when the last of it is let go.
    private final class Kept {
        var folders: [TestFolder] = []
    }

    private let kept = Kept()

    private func session() throws -> EngineSession {
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        return session
    }

    /// A window on a folder holding `files`, with what they define
    /// gathered. Nothing in it may put up a real alert.
    private func window(_ files: [String: String], namesGathered: Bool = true) throws -> EditorWindowController {
        _ = NSApplication.shared
        let folder = try TestFolder(files)
        kept.folders.append(folder)
        let session = try session()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1000, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.search.confirm = { question in
            Issue.record("asked \"\(question.message)\", which no test said to expect")
            return false
        }
        controller.search.report = { message, _ in
            Issue.record("was told \"\(message)\", which no test said to expect")
        }
        controller.tell = { message, detail in
            Issue.record("was told \"\(message)\" (\(detail)), which no test said to expect")
        }
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        if namesGathered { try workspace.finishIndexingSymbols() }
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// Opens `path` in the window and puts the caret at `line`, `column`.
    private func open(_ path: String, at line: UInt64, _ column: UInt64, in controller: EditorWindowController) {
        controller.openFile(path)
        controller.goTo(TextPosition(line: line, column: column))
    }

    /// Where the window is: the file in front, from the folder's root,
    /// and its caret.
    private func place(_ controller: EditorWindowController) throws -> String {
        let info = try controller.editorDocument.info()
        let file = info.path.flatMap { controller.workspace?.relativePath(of: $0) } ?? info.name
        return "\(file) \(info.caret.line):\(info.caret.column)"
    }

    // MARK: Go to Definition

    @Test("Go to Definition goes to the one place a name is defined, in whatever file")
    func theOnlyDefinition() throws {
        let controller = try window(files)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        #expect(try place(controller) == "web/main.ts 2:6")
        #expect(controller.tabs.count == 2, "the file it was in is still open")
    }

    @Test("Of several definitions, the one in the file being read is gone to")
    func theLocalDefinition() throws {
        let controller = try window(files)
        open("src/app.py", at: 2, 10, in: controller)
        controller.goToDefinition(nil)
        #expect(try place(controller) == "src/app.py 6:4")
    }

    @Test("Several definitions, none of them in the file being read, are a list to choose from")
    func aChoice() throws {
        let controller = try window(files)
        open("notes.txt", at: 0, 3, in: controller)
        let asked = try #require(controller.definitionChoice())
        #expect(asked.name == "helper")
        guard case let .choose(symbols) = asked.choice else {
            Issue.record("not a choice: \(asked.choice)")
            return
        }
        let items = controller.definitionItems(symbols)
        #expect(items.map(\.title) == ["helper", "helper", "helper"])
        #expect(items.map(\.detail) == ["function   src/app.py:7", "function   src/util.rs:1", "function   web/main.ts:1"])
        try #require(items.count == 3)
        items[2].run()
        #expect(try place(controller) == "web/main.ts 0:9")
        // And Go to Definition itself puts the list up, going nowhere.
        open("notes.txt", at: 0, 3, in: controller)
        controller.goToDefinition(nil)
        #expect(try place(controller) == "notes.txt 0:3")
        #expect(controller.isShowingPalette)
        controller.dismissPalette()
    }

    @Test("A name nothing defines goes nowhere, and the status line says so until the caret moves")
    func noDefinition() throws {
        let controller = try window(files)
        open("notes.txt", at: 0, 12, in: controller)
        controller.goToDefinition(nil)
        #expect(try place(controller) == "notes.txt 0:12")
        #expect(controller.statusText.hasPrefix("No definition of mentioned   Ln 1, Col 13"), "\(controller.statusText)")
        controller.editor.doCommand(by: #selector(NSResponder.moveRight(_:)))
        #expect(controller.statusText.hasPrefix("Ln 1, Col 14"), "\(controller.statusText)")
    }

    @Test("On a name's only definition, the status line says this is it")
    func alreadyThere() throws {
        let controller = try window(files)
        open("web/main.ts", at: 2, 8, in: controller)
        controller.goToDefinition(nil)
        #expect(try place(controller) == "web/main.ts 2:8")
        #expect(controller.statusText.hasPrefix("Widget is defined here   "), "\(controller.statusText)")
    }

    @Test("Where there is no name there is nothing to go to")
    func noName() throws {
        let controller = try window(files)
        open("src/app.py", at: 4, 0, in: controller)
        #expect(controller.definitionChoice() == nil)
        controller.goToDefinition(nil)
        #expect(try place(controller) == "src/app.py 4:0")
        #expect(controller.statusText.hasPrefix("No name at the caret   "), "\(controller.statusText)")
    }

    @Test("A window on no folder goes by what its own document defines")
    func withNoFolder() throws {
        _ = NSApplication.shared
        let document = try EditorDocument.untitled(in: session(), text: app)
        try document.setLanguage("python")
        let controller = EditorWindowController(document: document, contentSize: NSSize(width: 800, height: 400))
        controller.goTo(TextPosition(line: 2, column: 9))
        controller.goToDefinition(nil)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 6, column: 4))
        // And a name it does not define is not defined, as far as this
        // window knows.
        controller.goTo(TextPosition(line: 3, column: 9))
        controller.goToDefinition(nil)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 3, column: 9))
        #expect(controller.statusText.hasPrefix("No definition of Widget   "), "\(controller.statusText)")
    }

    @Test("A file not yet saved answers for what it defines now")
    func unsaved() throws {
        let controller = try window(files)
        open("src/app.py", at: 0, 0, in: controller)
        controller.editor.insertText("def fresh():\n    pass\n\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        open("notes.txt", at: 0, 0, in: controller)
        controller.editor.insertText("fresh ", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.goTo(TextPosition(line: 0, column: 2))
        controller.goToDefinition(nil)
        #expect(try place(controller) == "src/app.py 0:4")
    }

    @Test("A click with Command held goes to the definition of the name clicked")
    func commandClick() throws {
        let controller = try window(files)
        open("src/app.py", at: 0, 0, in: controller)
        let view = controller.editor
        let point = NSPoint(
            x: view.textOrigin.x + 10.3 * view.characterWidth, y: view.textOrigin.y + 3.5 * view.lineHeight
        )
        let window = try #require(view.window)
        let event = try #require(NSEvent.mouseEvent(
            with: .leftMouseDown, location: view.convert(point, to: nil), modifierFlags: .command, timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        view.mouseDown(with: event)
        #expect(try place(controller) == "web/main.ts 2:6")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 3:10", "back to where the click put the caret")
    }

    // MARK: A folder still being read

    /// Lets timers run until `done`, or half a minute has gone.
    private func wait(until done: () -> Bool) {
        let deadline = Date().addingTimeInterval(30)
        while !done(), Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
        }
    }

    @Test("Asked before the folder's names have been gathered, Go to Definition goes once they have")
    func beforeTheFolderIsRead() throws {
        let controller = try window(files, namesGathered: false)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        wait { (try? place(controller)) == "web/main.ts 2:6" }
        #expect(try place(controller) == "web/main.ts 2:6")
        #expect(!controller.statusText.hasPrefix("No definition"), "\(controller.statusText)")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 3:10")
    }

    @Test("A name the folder turns out not to define is said to have no definition, once the folder has been read")
    func noDefinitionOnceRead() throws {
        let controller = try window(files, namesGathered: false)
        open("notes.txt", at: 0, 12, in: controller)
        controller.goToDefinition(nil)
        #expect(!controller.statusText.hasPrefix("No definition"), "not said while it cannot be known: \(controller.statusText)")
        wait { controller.statusText.hasPrefix("No definition of mentioned   ") }
        #expect(controller.statusText.hasPrefix("No definition of mentioned   "), "\(controller.statusText)")
        #expect(try place(controller) == "notes.txt 0:12")
    }

    @Test("Moving on while the folder is read calls the going off")
    func movedOnWhileReading() throws {
        let controller = try window(files, namesGathered: false)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        controller.goTo(TextPosition(line: 0, column: 0))
        try controller.workspace?.finishIndexingSymbols()
        RunLoop.current.run(until: Date().addingTimeInterval(0.5))
        #expect(try place(controller) == "src/app.py 0:0")
    }

    // MARK: Back and Forward

    @Test("Back returns to where a jump was made from, and Forward to where it went")
    func backAndForward() throws {
        let controller = try window(files)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        try #require(try place(controller) == "web/main.ts 2:6")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 3:10")
        controller.goForward(nil)
        #expect(try place(controller) == "web/main.ts 2:6")
        controller.goForward(nil)
        #expect(try place(controller) == "web/main.ts 2:6", "nothing is ahead")
    }

    @Test("Back opens a file again if its tab was closed")
    func backToAClosedFile() throws {
        let controller = try window(files)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        try #require(controller.tabs.count == 2)
        let left = try #require(controller.tabs.first { $0.title == "app.py" })
        #expect(controller.close(left))
        try #require(controller.tabs.count == 1)
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 3:10")
    }

    @Test("Back passes over a place in a document that is gone for good")
    func backPastWhatIsGone() throws {
        let controller = try window(files)
        open("src/app.py", at: 2, 10, in: controller)
        controller.goToDefinition(nil)
        try #require(try place(controller) == "src/app.py 6:4")
        // From there, a new document with no file, and a jump out of it.
        controller.newTab(nil)
        controller.editor.insertText("Widget", replacementRange: NSRange(location: NSNotFound, length: 0))
        let scratch = controller.currentTab
        controller.goToDefinition(nil)
        try #require(try place(controller) == "web/main.ts 2:6")
        controller.askToSave = { _ in .discard }
        #expect(controller.close(scratch))
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 2:10", "not the document that was thrown away")
    }

    @Test("Back is not offered once the only place to go back to is gone for good")
    func backWithNowhereLeft() throws {
        let controller = try window(files)
        open("src/app.py", at: 0, 0, in: controller)
        controller.newTab(nil)
        controller.editor.insertText("Widget", replacementRange: NSRange(location: NSNotFound, length: 0))
        let scratch = controller.currentTab
        controller.goToDefinition(nil)
        try #require(try place(controller) == "web/main.ts 2:6")
        let back = NSMenuItem(title: "Back", action: #selector(EditorWindowController.goBack(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(back))
        controller.askToSave = { _ in .discard }
        #expect(controller.close(scratch))
        #expect(!controller.validateMenuItem(back))
    }

    @Test("Going to a line, a symbol, or a file is a jump too")
    func otherJumps() throws {
        let controller = try window(files)
        open("src/app.py", at: 1, 2, in: controller)
        try #require(controller.symbolItems().count == 3)
        controller.symbolItems()[2].run()
        try #require(try place(controller) == "src/app.py 6:4")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 1:2")
        // A file chosen from Go to File.
        let found = controller.fileResults("main.ts")
        try #require(found.count == 1)
        found[0].item.run()
        try #require(try place(controller) == "web/main.ts 0:0")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 1:2")
    }

    @Test("A search result opened to stay is a jump; one only looked at is not")
    func searchResults() throws {
        let controller = try window(files)
        open("src/app.py", at: 1, 2, in: controller)
        let hit = SearchHit(line: 2, column: 6, length: 6, text: "class Widget {}", textColumn: 6, replaced: nil)
        controller.showHit("web/main.ts", hit, takeKeyboard: false)
        try #require(try place(controller) == "web/main.ts 2:12")
        #expect(!controller.jumps.canGoBack, "looking is not going")
        controller.select(try #require(controller.tabs.first { $0.title == "app.py" }))
        controller.showHit("web/main.ts", hit, takeKeyboard: true)
        try #require(try place(controller) == "web/main.ts 2:12")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 1:2")
    }

    @Test("Back and Forward are off while there is nowhere to go")
    func menuItems() throws {
        let controller = try window(files)
        let back = NSMenuItem(title: "Back", action: #selector(EditorWindowController.goBack(_:)), keyEquivalent: "")
        let forward = NSMenuItem(title: "Forward", action: #selector(EditorWindowController.goForward(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(back) && !controller.validateMenuItem(forward))
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        #expect(controller.validateMenuItem(back) && !controller.validateMenuItem(forward))
        controller.goBack(nil)
        #expect(!controller.validateMenuItem(back) && controller.validateMenuItem(forward))
    }

    // MARK: Places follow edits

    /// Types `text` at `line`, `column` of the document in front.
    private func type(_ text: String, at line: UInt64, _ column: UInt64, in controller: EditorWindowController) {
        controller.goTo(TextPosition(line: line, column: column))
        controller.editor.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    @Test("Back lands on the text a jump was made from, though lines were added above it since")
    func backFollowsLinesAdded() throws {
        let controller = try window(files)
        open("src/app.py", at: 2, 10, in: controller)
        controller.goToDefinition(nil)
        try #require(try place(controller) == "src/app.py 6:4")
        type("import os\n\n", at: 0, 0, in: controller)
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 4:10", "on `helper()`, which is two lines lower now")
        #expect(try controller.editorDocument.wordAtCaret() == "helper")
    }

    @Test("And on it though lines above it were taken out")
    func backFollowsLinesRemoved() throws {
        let controller = try window(files)
        open("src/app.py", at: 6, 6, in: controller)
        controller.jump(toLine: 3)
        // The first two lines go.
        try controller.editorDocument.setSelection(TextRange(start: 0, end: 30))
        controller.editor.insertText("", replacementRange: NSRange(location: NSNotFound, length: 0))
        try #require(try controller.editorDocument.info().lines == 7)
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 4:6")
        #expect(try controller.editorDocument.wordAtCaret() == "helper")
    }

    @Test("Forward follows edits as Back does, and so does a place gone back to before")
    func forwardFollows() throws {
        let controller = try window(files)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        try #require(try place(controller) == "web/main.ts 2:6")
        controller.goBack(nil)
        try #require(try place(controller) == "src/app.py 3:10")
        // In the file gone back to, a line goes in at the top.
        type("# first\n", at: 0, 0, in: controller)
        controller.goForward(nil)
        try #require(try place(controller) == "web/main.ts 2:6")
        // And here, where Forward came, three lines do.
        type("// one\n// two\n// three\n", at: 0, 0, in: controller)
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 4:10")
        controller.goForward(nil)
        #expect(try place(controller) == "web/main.ts 5:6")
    }

    @Test("A place in a file whose tab was closed is where its text was when it closed")
    func closedFileKeepsWhereItsTextWas() throws {
        let controller = try window(files)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        try #require(try place(controller) == "web/main.ts 2:6")
        let left = try #require(controller.tabs.first { $0.title == "app.py" })
        controller.select(left)
        type("# first\n# second\n", at: 0, 0, in: controller)
        #expect(controller.save())
        #expect(controller.close(left))
        try #require(controller.tabs.count == 1)
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 5:10")
    }

    @Test("A file opened again follows edits again")
    func reopenedFileFollowsAgain() throws {
        let controller = try window(files)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        let left = try #require(controller.tabs.first { $0.title == "app.py" })
        #expect(controller.close(left))
        // Opened again, and not by Back: a line goes in at its top.
        controller.openFile("src/app.py")
        type("# first\n", at: 0, 0, in: controller)
        controller.select(try #require(controller.tabs.first { $0.title == "main.ts" }))
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 4:10")
    }

    @Test("The jump list a session keeps says where each place's text is now")
    func sessionKeepsWhereTextIs() throws {
        let controller = try window(files)
        open("src/app.py", at: 3, 10, in: controller)
        controller.goToDefinition(nil)
        controller.select(try #require(controller.tabs.first { $0.title == "app.py" }))
        type("# first\n# second\n# third\n", at: 0, 0, in: controller)
        let kept = try #require(controller.sessionWindow()?.jumps)
        #expect(kept.places.map(\.caret) == [TextPosition(line: 6, column: 10)])
    }

    @Test("A jump list kept from another run follows edits once its files are open")
    func restoredPlacesFollow() throws {
        let controller = try window(files)
        let path = try #require(controller.workspace?.path(of: "src/app.py"))
        controller.jumps = JumpList(
            places: [JumpPlace(path: path, document: 0, position: TextPosition(line: 3, column: 10))], at: 1
        )
        open("src/app.py", at: 0, 0, in: controller)
        type("# first\n", at: 0, 0, in: controller)
        controller.openFile("web/main.ts")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 4:10")
    }

    @Test("Places that are gone from the list leave no marks behind in their documents")
    func noMarksLeftBehind() throws {
        let controller = try window(files)
        open("src/app.py", at: 0, 0, in: controller)
        // More jumps than the list keeps, each from another line.
        controller.jumps = JumpList(limit: 3)
        for line in [1, 2, 3, 6, 7, 1, 2, 3] as [UInt64] {
            controller.jump(toLine: line)
        }
        let marks = controller.jumps.places.compactMap(\.mark)
        #expect(marks.count == 3, "each place kept is marked")
        // Every mark this window ever set in the document, but those.
        let ever = Array(1...max(1, marks.max() ?? 0))
        let alive = try controller.editorDocument.places(of: ever)
        #expect(Set(alive.keys) == Set(marks))
    }

    // MARK: Go to Symbol in Folder

    @Test("Go to Symbol in Folder finds what the folder defines by some of a name's letters")
    func symbolsInFolder() throws {
        let controller = try window(files)
        let found = controller.folderSymbolResults("wid")
        try #require(found.count == 1)
        #expect(found[0].item.title == "Widget")
        #expect(found[0].item.detail == "class   web/main.ts:3")
        #expect(found[0].positions == [0, 1, 2])
        open("src/app.py", at: 1, 2, in: controller)
        found[0].item.run()
        #expect(try place(controller) == "web/main.ts 2:6")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 1:2")
    }

    @Test("The list of symbols fills as the folder is read, with nothing typed again")
    func symbolsFillAsTheFolderIsRead() throws {
        let controller = try window(files)
        let model = controller.symbolFinder()
        #expect(model.stillFilling?() == false, "a folder that has been read has no more to say")
        model.query = "latecomer"
        #expect(model.results.isEmpty)
        // A file arrives, and the folder is read again.
        try #require(kept.folders.last).write("def latecomer():\n    pass\n", to: "src/late.py")
        controller.reloadFolder()
        #expect(model.stillFilling?() == true, "the folder is being read")
        // What a list on screen does, a fifth of a second apart.
        let deadline = Date().addingTimeInterval(30)
        while model.refill(), Date() < deadline {
            usleep(10000)
        }
        #expect(model.results.map(\.item.title) == ["latecomer"])
        #expect(model.results.first?.item.detail == "function   src/late.py:1")
        #expect(model.query == "latecomer")
    }

    @Test("Go to File's list fills as the folder is read, too")
    func filesFillAsTheFolderIsRead() throws {
        let controller = try window(files)
        let model = controller.fileFinder()
        #expect(model.stillFilling?() == false)
        model.query = "late"
        #expect(model.results.isEmpty)
        try #require(kept.folders.last).write("x = 1\n", to: "src/late.py")
        controller.reloadFolder()
        let deadline = Date().addingTimeInterval(30)
        while model.refill(), Date() < deadline {
            usleep(10000)
        }
        #expect(model.results.map(\.item.title) == ["late.py"])
    }

    @Test("With nothing typed it lists every name in order")
    func everySymbol() throws {
        let controller = try window(files)
        #expect(controller.folderSymbolResults("").map(\.item.title) == ["App", "Config", "helper", "helper", "helper", "run", "Widget"])
    }

    @Test("The letters that matched are marked by character, whatever the name is written in")
    func marksInAWideName() throws {
        // Two letters outside the basic plane, then `ab`: the engine
        // counts the b as the sixth unit, the row as the fourth letter.
        let controller = try window(["a.py": "def \u{1d4d0}\u{1d4d1}ab():\n    pass\n"])
        let found = controller.folderSymbolResults("b")
        try #require(found.count == 1)
        #expect(found[0].positions == [3])
    }

    @Test("A window on no folder has no symbols to find, and says why")
    func symbolsWithNoFolder() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session()), contentSize: NSSize(width: 800, height: 400)
        )
        let model = controller.symbolFinder()
        #expect(model.results.map(\.item.title) == ["Open a folder to find what it defines"])
        #expect(!model.activate())
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.showGoToSymbolInFolder(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(item))
    }

    // MARK: Find References

    @Test("Find References looks through the folder for the name, whole and as it is written")
    func references() throws {
        let controller = try window(files)
        open("src/app.py", at: 2, 10, in: controller)
        controller.findReferences(nil)
        controller.search.finish()
        #expect(controller.sideMode == .search)
        let panel = controller.searchPanel
        #expect(!panel.isHidden)
        #expect(panel.field.stringValue == "helper")
        #expect(panel.wordButton.isOn && panel.caseButton.isOn && !panel.regexButton.isOn)
        #expect(controller.search.results.matchCount == 5, "two in app.py and one in each other file")
        #expect(controller.search.results.matchedFileCount == 4)
    }

    @Test("Find References takes the name as it is, not as a pattern")
    func referencesAreLiteral() throws {
        let controller = try window(["a.txt": "a.b and axb\n"])
        open("a.txt", at: 0, 0, in: controller)
        controller.searchPanel.regexButton.isOn = true
        // What is selected is the name.
        _ = try controller.editorDocument.setCursor(TextPosition(line: 0, column: 3), extend: true)
        controller.findReferences(nil)
        controller.search.finish()
        #expect(controller.searchPanel.field.stringValue == "a.b")
        #expect(!controller.searchPanel.regexButton.isOn)
        #expect(controller.search.results.matchCount == 1)
    }

    @Test("With no folder, or no name, there is nothing to look for")
    func referencesNeedAFolderAndAName() throws {
        let controller = try window(files)
        open("src/app.py", at: 4, 0, in: controller)
        controller.findReferences(nil)
        #expect(controller.sideMode == .files)
        #expect(controller.statusText.hasPrefix("No name at the caret   "), "\(controller.statusText)")
        _ = NSApplication.shared
        let lone = EditorWindowController(
            document: try EditorDocument.untitled(in: session(), text: "helper"), contentSize: NSSize(width: 800, height: 400)
        )
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.findReferences(_:)), keyEquivalent: "")
        #expect(!lone.validateMenuItem(item))
    }
}
