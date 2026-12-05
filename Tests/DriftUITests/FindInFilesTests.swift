import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Find in Files: a panel where the folder's tree was, with what to
/// look for, the options, and the results; moving through the results
/// shows each match in the editor; and a replace across the folder that
/// shows what it would do, asks, and then writes.
@MainActor
@Suite("Find in Files")
struct FindInFilesTests {
    private func sample() throws -> TestFolder {
        try TestFolder([
            "a.txt": "first needle\nnothing\nNeedle and needle\n",
            "src/b.rs": "fn needle() {}\n",
            "c.txt": "none\n",
        ])
    }

    /// A window on a new empty document, with `folder` opened in it.
    /// Nothing in it may put up a real alert.
    private func window(on folder: TestFolder?) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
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
        if let folder {
            let workspace = try Workspace.open(path: folder.path, in: session)
            try workspace.finishIndexing()
            controller.openFolder(workspace)
        }
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// What `controller` picks out as being looked for: its own, which
    /// no other window draws.
    private func lookedFor(_ controller: EditorWindowController) throws -> SearchQuery? {
        try controller.editorDocument.session.highlights(scope: controller.highlightScope)[0]
    }

    private func type(_ text: String, into field: NSTextField, of controller: EditorWindowController) {
        field.stringValue = text
        controller.searchPanel.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: field))
    }

    /// Looks for `text` and waits for all of what is found.
    private func look(for text: String, in controller: EditorWindowController) {
        controller.showFindInFiles(nil)
        type(text, into: controller.searchPanel.field, of: controller)
        controller.search.finish()
    }

    /// The rows of the list as text: a file with how many matches it
    /// has, or a match's line number and its line, and after "->" what
    /// the match would become.
    private func rows(_ controller: EditorWindowController) -> [String] {
        controller.search.results.rows.map { row in
            switch row {
            case let .file(path, count, collapsed):
                "\(collapsed ? ">" : "v") \(path) (\(count))"
            case let .hit(_, hit):
                "  \(hit.line + 1): \(hit.text)" + (hit.replaced.map { " -> \($0)" } ?? "")
            }
        }
    }

    private func titles(_ controller: EditorWindowController) -> [String] {
        controller.tabs.map(\.title)
    }

    private func selection(_ controller: EditorWindowController) throws -> DriftCore.TextRange {
        try controller.editorDocument.info().selection
    }

    private func read(_ name: String, in folder: TestFolder) throws -> String {
        try String(contentsOfFile: folder.path + "/" + name, encoding: .utf8)
    }

    private func middle(_ rect: CGRect) -> CGPoint {
        CGPoint(x: rect.midX, y: rect.midY)
    }

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    // MARK: The panel

    @Test("Without a folder there is nothing to search")
    func noFolder() throws {
        let controller = try window(on: nil)
        #expect(!controller.validateMenuItem(item(#selector(EditorWindowController.showFindInFiles(_:)))))
        controller.showFindInFiles(nil)
        #expect(controller.searchPanel.isHidden)
    }

    @Test("Find in Files puts the search panel where the tree was, wider, with the keyboard in it")
    func showing() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        #expect(controller.searchPanel.isHidden)
        #expect(controller.validateMenuItem(item(#selector(EditorWindowController.showFindInFiles(_:)))))
        controller.showFindInFiles(nil)
        controller.window?.layoutIfNeeded()
        let panel = controller.searchPanel
        #expect(!panel.isHidden)
        #expect(controller.sidebar.isHidden, "the tree gives way")
        #expect(panel.frame.minX == 0)
        #expect(panel.frame.width == EditorWindowController.searchWidth)
        #expect(controller.grid.frame.minX == EditorWindowController.searchWidth)
        #expect(panel.field.currentEditor() != nil, "the keyboard is in the field")
    }

    @Test("Show Files brings the tree back, and the sidebar's switch hides whichever is showing")
    func backToFiles() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.showFindInFiles(nil)
        controller.showFiles(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.searchPanel.isHidden)
        #expect(!controller.sidebar.isHidden)
        #expect(controller.grid.frame.minX == EditorWindowController.sidebarWidth)
        #expect(controller.window?.firstResponder === controller.fileTree, "with the keyboard in it")
        controller.showFindInFiles(nil)
        controller.toggleSidebar(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.searchPanel.isHidden && controller.sidebar.isHidden)
        #expect(controller.grid.frame.minX == 0)
        #expect(controller.window?.firstResponder === controller.editor)
        controller.toggleSidebar(nil)
        #expect(!controller.searchPanel.isHidden, "and brings the same one back")
        #expect(controller.sidebar.isHidden)
    }

    // MARK: Searching

    @Test("Typing lists what is found: each file with its matches under it, and one line on how it went")
    func searching() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        look(for: "needle", in: controller)
        #expect(rows(controller) == [
            "v a.txt (3)",
            "  1: first needle",
            "  3: Needle and needle",
            "  3: Needle and needle",
            "v src/b.rs (1)",
            "  1: fn needle() {}",
        ])
        #expect(controller.searchPanel.summaryLabel.stringValue == "4 results in 2 files")
        #expect(try lookedFor(controller) == SearchQuery(pattern: "needle"),
                "and it is picked out in whatever is open")
    }

    @Test("Results arrive by themselves, with nobody waiting for them")
    func streamed() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.showFindInFiles(nil)
        type("needle", into: controller.searchPanel.field, of: controller)
        let deadline = Date().addingTimeInterval(5)
        while !controller.search.results.isDone, Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.01))
        }
        #expect(controller.search.results.isDone)
        #expect(rows(controller).count == 6)
        #expect(controller.searchPanel.summaryLabel.stringValue == "4 results in 2 files")
    }

    @Test("The options and the files field narrow what is found")
    func options() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        panel.caseButton.performClick(nil)
        controller.search.finish()
        #expect(panel.summaryLabel.stringValue == "3 results in 2 files")
        panel.caseButton.performClick(nil)
        type("*.rs", into: panel.filesField, of: controller)
        controller.search.finish()
        #expect(rows(controller) == ["v src/b.rs (1)", "  1: fn needle() {}"])
        type("!src/**", into: panel.filesField, of: controller)
        controller.search.finish()
        #expect(panel.summaryLabel.stringValue == "3 results in 1 file")
        type("", into: panel.filesField, of: controller)
        panel.regexButton.performClick(nil)
        type("^fn \\w+", into: panel.field, of: controller)
        controller.search.finish()
        #expect(rows(controller) == ["v src/b.rs (1)", "  1: fn needle() {}"])
        panel.regexButton.performClick(nil)
        panel.wordButton.performClick(nil)
        type("need", into: panel.field, of: controller)
        controller.search.finish()
        #expect(panel.summaryLabel.stringValue == "No results")
    }

    @Test("A regular expression that is not one says so")
    func badPattern() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.showFindInFiles(nil)
        controller.searchPanel.regexButton.performClick(nil)
        type("(needle", into: controller.searchPanel.field, of: controller)
        controller.search.finish()
        #expect(controller.searchPanel.summaryLabel.stringValue == "Bad pattern")
        #expect(rows(controller).isEmpty)
    }

    @Test("Emptying the field empties the list and stops picking anything out")
    func emptied() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        look(for: "needle", in: controller)
        type("", into: controller.searchPanel.field, of: controller)
        #expect(rows(controller).isEmpty)
        #expect(controller.searchPanel.summaryLabel.stringValue == "")
        #expect(try lookedFor(controller) == nil)
    }

    @Test("Find in Files with something selected on one line looks for that")
    func seeded() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.openFile("src/b.rs")
        try controller.editorDocument.setSelection(TextRange(start: 3, end: 9))
        controller.editor.documentDidChangeElsewhere()
        controller.showFindInFiles(nil)
        controller.search.finish()
        #expect(controller.searchPanel.field.stringValue == "needle")
        #expect(controller.searchPanel.summaryLabel.stringValue == "4 results in 2 files")
    }

    @Test("Putting the panel away stops picking its matches out")
    func leaving() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        look(for: "needle", in: controller)
        controller.showFiles(nil)
        #expect(try lookedFor(controller) == nil)
        // Back, it has what it had.
        controller.showFindInFiles(nil)
        #expect(controller.searchPanel.field.stringValue == "needle")
        #expect(rows(controller).count == 6)
        #expect(try lookedFor(controller) == SearchQuery(pattern: "needle"))
    }

    @Test("The find bar and the search panel each keep their own: the one used last is picked out, and putting it away brings back the other's")
    func findBarAndPanel() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.openFile("a.txt")
        controller.showFind(nil)
        controller.findBar.field.stringValue = "first"
        controller.findBar.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: controller.findBar.field))
        look(for: "needle", in: controller)
        #expect(try lookedFor(controller) == SearchQuery(pattern: "needle"), "the panel was typed in last")
        controller.findNext(nil)
        #expect(try lookedFor(controller) == SearchQuery(pattern: "first"), "stepping through the bar's matches is using the bar")
        controller.hideFind(nil)
        #expect(try lookedFor(controller) == SearchQuery(pattern: "needle"), "the panel's comes back")
    }

    // MARK: Going through the results

    @Test("Return in the field goes into the list, and moving through it shows each match with the keyboard staying put")
    func preview() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        #expect(panel.control(panel.field, textView: NSTextView(), doCommandBy: #selector(NSResponder.insertNewline(_:))))
        #expect(controller.window?.firstResponder === panel.list)
        #expect(controller.search.results.selection == 1, "on the first match")
        #expect(titles(controller) == ["a.txt"])
        #expect(try selection(controller) == TextRange(start: 6, end: 12))
        panel.list.move(by: 1)
        #expect(try selection(controller) == TextRange(start: 21, end: 27))
        #expect(controller.window?.firstResponder === panel.list)
        // Past the next match and the next file's row, to its match.
        panel.list.move(by: 1)
        panel.list.move(by: 1)
        #expect(titles(controller) == ["a.txt"], "a file's own row shows nothing new")
        panel.list.move(by: 1)
        #expect(titles(controller) == ["b.rs"], "a file that was only being looked at gives way to the next")
        #expect(try selection(controller) == TextRange(start: 3, end: 9))
        #expect(controller.window?.firstResponder === panel.list)
    }

    @Test("A match across lines is shown selected whole")
    func acrossLines() throws {
        let folder = try TestFolder(["m.txt": "start one\ntwo end\n"])
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        controller.showFindInFiles(nil)
        panel.regexButton.performClick(nil)
        type(#"one\ntwo"#, into: panel.field, of: controller)
        controller.search.finish()
        #expect(panel.summaryLabel.stringValue == "1 result in 1 file")
        panel.list.move(by: 1)
        #expect(titles(controller) == ["m.txt"])
        #expect(try selection(controller) == TextRange(start: 6, end: 13))
    }

    @Test("Return on a match opens its file to stay, with the keyboard in it")
    func opening() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        panel.list.move(by: 1)
        panel.list.activateSelection()
        #expect(controller.window?.firstResponder === controller.editor)
        #expect(try selection(controller) == TextRange(start: 6, end: 12))
        // Looking at another file now leaves this one open.
        controller.window?.makeFirstResponder(panel.list)
        panel.list.move(by: 4)
        #expect(titles(controller) == ["a.txt", "b.rs"])
    }

    @Test("A file that is looked at and then typed in stays open")
    func keptWhenEdited() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        panel.list.move(by: 1)
        controller.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        panel.list.move(by: 4)
        #expect(titles(controller) == ["a.txt", "b.rs"])
        // Nothing was asked: the file with changes was not closed.
        #expect(controller.tabs[0].isDirty)
    }

    @Test("A file that is already open is shown where it is, and stays when what was only looked at goes")
    func alreadyOpen() throws {
        let folder = try sample()
        try folder.write("needle too\n", to: "d.txt")
        let controller = try window(on: folder)
        controller.openFile("src/b.rs")
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        // a.txt (3), its three, d.txt (1), its one, src/b.rs (1), its one.
        try #require(rows(controller).count == 8)
        panel.list.move(by: 1)
        #expect(titles(controller) == ["b.rs", "a.txt"])
        panel.list.move(by: 6)
        #expect(titles(controller) == ["b.rs", "a.txt"], "nothing is opened twice")
        #expect(controller.currentTab.title == "b.rs")
        #expect(try selection(controller) == TextRange(start: 3, end: 9))
        panel.list.move(by: -2)
        #expect(titles(controller) == ["b.rs", "d.txt"], "the one only looked at goes; the one opened stays")
    }

    @Test("Clicking a file's row puts its matches away; clicking a match shows it; twice opens it")
    func clicking() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let list = controller.searchPanel.list
        look(for: "needle", in: controller)
        controller.window?.layoutIfNeeded()
        list.click(at: middle(list.rowFrame(0)))
        #expect(rows(controller) == ["> a.txt (3)", "v src/b.rs (1)", "  1: fn needle() {}"])
        list.click(at: middle(list.rowFrame(0)))
        #expect(rows(controller).count == 6)
        controller.window?.makeFirstResponder(list)
        list.click(at: middle(list.rowFrame(5)))
        #expect(titles(controller) == ["b.rs"])
        #expect(controller.window?.firstResponder === list)
        list.click(at: middle(list.rowFrame(5)), count: 2)
        #expect(controller.window?.firstResponder === controller.editor)
    }

    @Test("Left and right put a file's matches away and bring them back")
    func arrows() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let list = controller.searchPanel.list
        look(for: "needle", in: controller)
        list.move(by: 1)
        list.collapse()
        #expect(controller.search.results.selection == 0, "from a match, out to its file")
        list.collapse()
        #expect(rows(controller).first == "> a.txt (3)")
        list.expand()
        #expect(rows(controller).first == "v a.txt (3)")
    }

    @Test("Escape in the panel gives the editor the keyboard and leaves the panel up")
    func escape() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        #expect(panel.control(panel.field, textView: NSTextView(), doCommandBy: #selector(NSResponder.cancelOperation(_:))))
        #expect(controller.window?.firstResponder === controller.editor)
        #expect(!panel.isHidden)
    }

    // MARK: Replacing

    @Test("Typing a replacement shows what every match would become, and writes nothing")
    func replacePreview() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        look(for: "needle", in: controller)
        type("pin", into: controller.searchPanel.replaceField, of: controller)
        controller.search.finish()
        #expect(rows(controller) == [
            "v a.txt (3)",
            "  1: first needle -> pin",
            "  3: Needle and needle -> pin",
            "  3: Needle and needle -> pin",
            "v src/b.rs (1)",
            "  1: fn needle() {} -> pin",
        ])
        #expect(try read("a.txt", in: folder) == "first needle\nnothing\nNeedle and needle\n")
    }

    @Test("Replace All says what it would do and asks; a yes writes the files and says what happened")
    func replaceAll() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        var asked: [SearchResults.Question] = []
        controller.search.confirm = { question in
            asked.append(question)
            return true
        }
        panel.replaceAllButton.performClick(nil)
        #expect(asked.map(\.message) == ["Replace 4 results in 2 files?"])
        #expect(asked.first?.detail.hasPrefix("Every \"needle\" becomes \"pin\".") == true)
        #expect(try read("a.txt", in: folder) == "first pin\nnothing\npin and pin\n")
        #expect(try read("src/b.rs", in: folder) == "fn pin() {}\n")
        #expect(try read("c.txt", in: folder) == "none\n")
        #expect(panel.summaryLabel.stringValue == "Replaced 4 in 2 files")
        #expect(rows(controller).isEmpty, "what was listed is no longer there to find")
    }

    @Test("A no to Replace All leaves every file and the list as they were")
    func replaceDeclined() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.finish()
        var asked = 0
        controller.search.confirm = { _ in
            asked += 1
            return false
        }
        panel.replaceAllButton.performClick(nil)
        #expect(asked == 1)
        #expect(try read("a.txt", in: folder) == "first needle\nnothing\nNeedle and needle\n")
        #expect(rows(controller).count == 6)
    }

    @Test("Replace All with nothing found asks nothing")
    func replaceNothing() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        look(for: "zebra", in: controller)
        type("pin", into: controller.searchPanel.replaceField, of: controller)
        controller.searchPanel.replaceAllButton.performClick(nil)
        #expect(controller.searchPanel.summaryLabel.stringValue == "No results")
    }

    @Test("An open file is shown as it now is; one with unsaved changes is left alone and named")
    func replaceAndOpenFiles() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.openFile("a.txt")
        controller.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.openFile("src/b.rs")
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.confirm = { _ in true }
        var told: [(String, String)] = []
        controller.search.report = { message, detail in told.append((message, detail)) }
        panel.replaceAllButton.performClick(nil)
        #expect(try read("src/b.rs", in: folder) == "fn pin() {}\n")
        #expect(try read("a.txt", in: folder) == "first needle\nnothing\nNeedle and needle\n")
        #expect(told.count == 1)
        #expect(told.first?.0 == "Replaced 1 in 1 file; 1 file was left")
        #expect(told.first?.1 == "Open with unsaved changes, and left alone:\na.txt")
        #expect(panel.summaryLabel.stringValue == "Replaced 1 in 1 file; 1 file was left")
        // The file that changed is the one showing, and shows its new
        // text.
        #expect(controller.currentTab.title == "b.rs")
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 100)) == "fn pin() {}\n")
        #expect(controller.editor.document.state?.revision == (try controller.editorDocument.info().revision))
        #expect(!controller.currentTab.isDirty)
    }
}
