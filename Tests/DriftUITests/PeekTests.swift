import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Peek Definition: the definition of the name at the caret, shown
/// under the caret's line without leaving the file. Escape puts it
/// away, and Return goes there.
///
/// These need the packs' grammars built (`make grammars`), and the
/// last of them the scripted server (`make engine`).
@MainActor
@Suite("Peek Definition")
struct PeekDefinitionTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// Lines: 0 `class App:`, 1 `def run`, 2 `helper()`, 3 `Widget()`,
    /// 4 and 5 empty, 6 `def helper():`, 7 `pass`.
    private let app = "class App:\n    def run(self):\n        helper()\n        Widget()\n\n\ndef helper():\n    pass\n"

    /// Forty lines of comment, then `class Widget {}` on line 40.
    private var long: String {
        (0..<40).map { "// line \($0)\n" }.joined() + "class Tall {}\n"
    }

    private var files: [String: String] {
        [
            "src/app.py": app,
            "src/util.rs": "pub fn helper() {}\n\npub struct Config;\n",
            "web/main.ts": "function helper(): void {}\n\nclass Widget {}\n",
            "web/tall.ts": long,
            "notes.txt": "helper is mentioned here\n\nWidget too\n\nTall\n",
        ]
    }

    private final class Kept {
        var folders: [Any] = []
    }

    private let kept = Kept()

    /// A window on a folder holding `files`, with what they define
    /// gathered. Nothing in it may put up a real alert.
    private func window(namesGathered: Bool = true) throws -> EditorWindowController {
        _ = NSApplication.shared
        let folder = try TestFolder(files)
        kept.folders.append(folder)
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1000, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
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

    /// Lets timers run until `done`, or half a minute has gone.
    private func wait(until done: () -> Bool) {
        let deadline = Date().addingTimeInterval(30)
        while !done(), Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
        }
    }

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

    private func text(_ document: EditorDocument) throws -> String {
        try document.text(in: TextRange(start: 0, end: 1_000_000))
    }

    private func press(_ selector: Selector, in controller: EditorWindowController) {
        controller.editor.doCommand(by: selector)
    }

    // MARK: What is shown, and where

    @Test("Peek Definition shows where the name at the caret is defined, under its line, and goes nowhere")
    func peek() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        #expect(!controller.isShowingPeek)
        controller.peekDefinition(nil)
        let peek = try #require(controller.peek)
        #expect(try place(controller) == "src/app.py 3:10", "the file in front, and the caret, are as they were")
        #expect(controller.tabs.count == 1, "no tab is opened for what is shown")
        #expect(peek.title.stringValue == "Widget   web/main.ts:3")
        #expect(try text(peek.editor.document) == "function helper(): void {}\n\nclass Widget {}\n")
        // The name is picked out in what is shown.
        #expect(try peek.editor.document.selectedText() == ["Widget"])
        #expect(try peek.editor.document.info().caret.line == 2)
        #expect(peek.editor.isReadOnly)
        // In the pane, right under the caret's line, as wide as the
        // text is.
        let editor = controller.editor
        #expect(peek.superview === editor)
        #expect(peek.frame.minY == editor.caretRect().maxY)
        #expect(peek.frame.minX == 0)
        #expect(peek.frame.width == editor.bounds.width - EditorView.scrollBarWidth)
        #expect(peek.frame.maxY <= editor.bounds.height)
        // And the keyboard is still in the file.
        #expect(controller.window?.firstResponder === editor)
    }

    @Test("The bar's words have the room they need, and what was said before is taken back")
    func theBar() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        controller.say("No definition of Widget")
        controller.peekDefinition(nil)
        let peek = try #require(controller.peek)
        peek.layoutSubtreeIfNeeded()
        for label in [peek.title, peek.hint] {
            let needed = try #require(label.cell).cellSize.width
            #expect(label.frame.width >= needed, "\(label.stringValue) is cut short: \(label.frame.width) of \(needed)")
            #expect(!label.isHidden)
        }
        #expect(peek.title.frame.maxX <= peek.hint.frame.minX)
        #expect(!controller.statusText.hasPrefix("No definition"), "\(controller.statusText)")
    }

    @Test("What is shown starts at the top of a line and ends at the bottom of one")
    func wholeLines() throws {
        let controller = try window()
        open("notes.txt", at: 4, 2, in: controller)
        controller.peekDefinition(nil)
        let peek = try #require(controller.peek)
        peek.layoutSubtreeIfNeeded()
        let inner = peek.editor
        // The file ends two lines under the definition, so what is
        // shown is its last twelve lines: 30 to 41.
        #expect(inner.rect(of: TextPosition(line: 30, column: 0)).minY == 0, "a whole line at the top, with none of the line before it")
        #expect(inner.rect(of: TextPosition(line: 41, column: 0)).maxY == inner.bounds.height, "and a whole line at the bottom")
        #expect(inner.bounds.height == 12 * inner.lineHeight)
    }

    @Test("A short file is shown whole, and a long one twelve lines from the definition")
    func howMuch() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        var peek = try #require(controller.peek)
        #expect(peek.lines == 4, "main.ts has three lines and the empty one after them")
        open("notes.txt", at: 4, 2, in: controller)
        controller.peekDefinition(nil)
        peek = try #require(controller.peek)
        #expect(peek.title.stringValue == "Tall   web/tall.ts:41")
        #expect(peek.lines == 12)
        peek.layoutSubtreeIfNeeded()
        #expect(peek.editor.frame.height == peek.frame.height - peek.barHeight)
        // The definition's line is in view, though it is forty lines down.
        let name = peek.editor.rect(of: TextPosition(line: 40, column: 0))
        #expect(name.minY >= 0 && name.maxY <= peek.editor.bounds.height, "\(name) in \(peek.editor.bounds)")
    }

    @Test("A definition in the file being read is shown from the file itself, as it is now")
    func inTheSameFile() throws {
        let controller = try window()
        open("src/app.py", at: 2, 10, in: controller)
        controller.peekDefinition(nil)
        let peek = try #require(controller.peek)
        #expect(peek.title.stringValue == "helper   src/app.py:7")
        #expect(peek.editor.document.id == controller.editorDocument.id, "the same document")
        #expect(peek.editor.document.view != controller.editorDocument.view, "through a view of its own")
        #expect(try place(controller) == "src/app.py 2:10", "whose cursors are not the pane's")
        // What is typed on the line shows in both, and leaves it up.
        controller.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(controller.isShowingPeek)
        #expect(try text(peek.editor.document).contains("hexlper()"), "typed at column 10, inside the name")
        #expect(try peek.editor.document.selectedText() == ["helper"])
    }

    @Test("A file open in another tab is shown as it is there, saved or not")
    func fromAnotherTab() throws {
        let controller = try window()
        open("web/main.ts", at: 0, 0, in: controller)
        controller.editor.insertText("// unsaved\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        let peek = try #require(controller.peek)
        #expect(peek.title.stringValue == "Widget   web/main.ts:4")
        #expect(try text(peek.editor.document).hasPrefix("// unsaved\n"))
        #expect(controller.tabs.count == 2)
        // Putting it away leaves the tab's document open.
        controller.closePeek()
        controller.select(try #require(controller.tabs.first { $0.title == "main.ts" }))
        #expect(try text(controller.editorDocument).hasPrefix("// unsaved\n"))
    }

    @Test("Of several definitions the first is shown, and the title says how many there are")
    func several() throws {
        let controller = try window()
        open("notes.txt", at: 0, 3, in: controller)
        controller.peekDefinition(nil)
        #expect(controller.peek?.title.stringValue == "helper   src/app.py:7   1 of 3")
        #expect(!controller.isShowingPalette, "no list is put up")
    }

    @Test("Near the bottom of the pane, the text moves up to make room")
    func makesRoom() throws {
        let controller = try window()
        open("web/tall.ts", at: 0, 0, in: controller)
        controller.editor.insertText("Tall\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        // The last line that is in view, with nothing under it.
        let editor = controller.editor
        let last = UInt64((editor.bounds.height / editor.lineHeight).rounded(.down)) - 2
        controller.goTo(TextPosition(line: last, column: 0))
        controller.editor.insertText("Tall", replacementRange: NSRange(location: NSNotFound, length: 0))
        try controller.workspace?.finishIndexingSymbols()
        let before = editor.scrollOffset.y
        controller.peekDefinition(nil)
        let peek = try #require(controller.peek)
        #expect(editor.scrollOffset.y > before, "the text moved up")
        #expect(peek.frame.minY == editor.caretRect().maxY)
        #expect(peek.frame.maxY <= editor.bounds.height)
        #expect(peek.lines == 12)
    }

    @Test("It stays under its line as the text is scrolled")
    func followsScrolling() throws {
        let controller = try window()
        open("web/tall.ts", at: 0, 0, in: controller)
        controller.editor.insertText("Tall\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.goTo(TextPosition(line: 0, column: 2))
        controller.peekDefinition(nil)
        let peek = try #require(controller.peek)
        let editor = controller.editor
        editor.scroll(by: CGPoint(x: 0, y: 3 * editor.lineHeight))
        #expect(editor.scrollOffset.y == 3 * editor.lineHeight)
        #expect(peek.frame.minY == editor.caretRect().maxY, "still under the line, which is now out of sight")
    }

    // MARK: Keys

    @Test("Escape puts it away, and the caret is where it was")
    func escape() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        try #require(controller.isShowingPeek)
        press(#selector(NSResponder.cancelOperation(_:)), in: controller)
        #expect(!controller.isShowingPeek)
        #expect(controller.editor.subviews.allSatisfy { !($0 is PeekView) })
        #expect(try place(controller) == "src/app.py 3:10")
        #expect(try text(controller.editorDocument) == app)
    }

    @Test("Return goes to what is shown, as a jump Back returns from, and breaks no line")
    func returnGoesThere() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        try #require(controller.isShowingPeek)
        press(#selector(NSResponder.insertNewline(_:)), in: controller)
        #expect(!controller.isShowingPeek)
        #expect(try place(controller) == "web/main.ts 2:6")
        #expect(controller.window?.firstResponder === controller.editor)
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 3:10")
        #expect(try text(controller.editorDocument) == app, "Return was not typed")
    }

    @Test("Return on a definition in the same file goes to it")
    func returnInTheSameFile() throws {
        let controller = try window()
        open("src/app.py", at: 2, 10, in: controller)
        controller.peekDefinition(nil)
        press(#selector(NSResponder.insertNewline(_:)), in: controller)
        #expect(!controller.isShowingPeek)
        #expect(try place(controller) == "src/app.py 6:4")
        controller.goBack(nil)
        #expect(try place(controller) == "src/app.py 2:10")
    }

    @Test("The keys are the peek's whether the keyboard is in the file or in the peek")
    func keysInThePeek() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        var peek = try #require(controller.peek)
        peek.editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(!controller.isShowingPeek)
        controller.peekDefinition(nil)
        peek = try #require(controller.peek)
        peek.editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        #expect(try place(controller) == "web/main.ts 2:6")
    }

    @Test("Without a peek, Return and Escape are the editor's own")
    func keysWithoutAPeek() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        press(#selector(NSResponder.insertNewline(_:)), in: controller)
        #expect(try text(controller.editorDocument) != app, "a line was broken")
    }

    // MARK: When it goes away

    @Test("Moving to another line puts it away; moving along its line does not")
    func leavingTheLine() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        press(#selector(NSResponder.moveRight(_:)), in: controller)
        #expect(controller.isShowingPeek)
        press(#selector(NSResponder.moveUp(_:)), in: controller)
        #expect(!controller.isShowingPeek)
    }

    @Test("Showing another tab, or closing the tab it shows, puts it away")
    func anotherTab() throws {
        let controller = try window()
        open("web/main.ts", at: 0, 0, in: controller)
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        try #require(controller.isShowingPeek)
        controller.select(try #require(controller.tabs.first { $0.title == "main.ts" }))
        #expect(!controller.isShowingPeek)
        // And the tab whose document a peek shows, closed from the bar.
        controller.select(try #require(controller.tabs.first { $0.title == "app.py" }))
        controller.peekDefinition(nil)
        try #require(controller.isShowingPeek)
        #expect(controller.close(try #require(controller.tabs.first { $0.title == "main.ts" })))
        #expect(!controller.isShowingPeek)
    }

    @Test("Peeking again shows the new place in place of the old")
    func again() throws {
        let controller = try window()
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        controller.goTo(TextPosition(line: 2, column: 10))
        controller.peekDefinition(nil)
        #expect(controller.peek?.title.stringValue == "helper   src/app.py:7")
        #expect(controller.editor.subviews.filter { $0 is PeekView }.count == 1)
    }

    // MARK: Nothing to show

    @Test("With no name, no definition, or the definition under the caret, it says so and shows nothing")
    func nothingToShow() throws {
        let controller = try window()
        open("src/app.py", at: 4, 0, in: controller)
        controller.peekDefinition(nil)
        #expect(!controller.isShowingPeek)
        #expect(controller.statusText.hasPrefix("No name at the caret   "), "\(controller.statusText)")
        open("notes.txt", at: 0, 12, in: controller)
        controller.peekDefinition(nil)
        #expect(!controller.isShowingPeek)
        #expect(controller.statusText.hasPrefix("No definition of mentioned   "), "\(controller.statusText)")
        open("web/main.ts", at: 2, 8, in: controller)
        controller.peekDefinition(nil)
        #expect(!controller.isShowingPeek)
        #expect(controller.statusText.hasPrefix("Widget is defined here   "), "\(controller.statusText)")
    }

    // MARK: A folder still being read

    @Test("Asked before the folder's names have been gathered, it shows the definition once they have")
    func beforeTheFolderIsRead() throws {
        let controller = try window(namesGathered: false)
        open("src/app.py", at: 3, 10, in: controller)
        controller.peekDefinition(nil)
        wait { controller.isShowingPeek }
        #expect(controller.peek?.title.stringValue == "Widget   web/main.ts:3")
        #expect(try place(controller) == "src/app.py 3:10")
    }

    // MARK: The command

    @Test("Peek Definition is a command in the Go menu")
    func command() throws {
        let command = try #require(MainMenu.commands.first { $0.id == "go.peek_definition" })
        #expect(command.title == "Peek Definition")
        #expect(command.action == #selector(EditorWindowController.peekDefinition(_:)))
    }

    // MARK: By language server

    private func range(_ line: Int, _ column: Int, _ endLine: Int, _ endColumn: Int) -> String {
        "{\"start\": {\"line\": \(line), \"character\": \(column)}, \"end\": {\"line\": \(endLine), \"character\": \(endColumn)}}"
    }

    @Test("Where a language server says the name is defined is what is shown, once it has answered")
    func byServer() throws {
        let folder = try ServedFolder(
            script: """
            {"capabilities": {"definitionProvider": true}, "replies": {"textDocument/definition":
                {"result": [{"uri": "$root/src/b.demo", "range": \(range(1, 4, 1, 9))}]}}}
            """,
            files: ["a.demo": "let total = 1\nprint(total)\n", "src/b.demo": "first\n    total here\n"]
        )
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(try controller.servers.waitForEvents(timeout: 30) { events in
            events.contains { if case .server(_, _, .running, _) = $0 { true } else { false } }
        })
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.peekDefinition(nil)
        #expect(!controller.isShowingPeek, "nothing, until the server has answered")
        try controller.servers.wait(for: try #require(controller.pendingNavigation, "nothing was asked"), timeout: 30)
        let peek = try #require(controller.peek)
        #expect(peek.title.stringValue == "total   src/b.demo:2")
        #expect(try text(peek.editor.document) == "first\n    total here\n")
        #expect(try place(controller) == "a.demo 1:8")
        press(#selector(NSResponder.insertNewline(_:)), in: controller)
        #expect(try place(controller) == "src/b.demo 1:4")
    }
}
