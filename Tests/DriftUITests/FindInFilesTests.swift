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
            case let .folder(_, name, count):
                "\(name) (\(count))"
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

    // MARK: Left out of a replace

    /// Presses a key in the list that has no selector of its own.
    private func press(key code: UInt16, in controller: EditorWindowController) throws {
        let event = try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: "\u{7f}", charactersIgnoringModifiers: "\u{7f}", isARepeat: false, keyCode: code
        ))
        controller.searchPanel.list.keyDown(with: event)
    }

    private func isStruckOut(_ row: Int, in controller: EditorWindowController) -> Bool {
        guard let title = controller.searchPanel.list.title(of: row), title.length > 0 else { return false }
        return title.attribute(.strikethroughStyle, at: 0, effectiveRange: nil) != nil
            && title.attribute(.strikethroughStyle, at: title.length - 1, effectiveRange: nil) != nil
    }

    @Test("Delete on a match leaves it out of Replace All: struck out, counted out, and not replaced; again takes it back in")
    func leavingOutAMatch() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.finish()
        // The first match on the third line of a.txt: "Needle".
        panel.list.results.select(2)
        #expect(!isStruckOut(2, in: controller))
        try press(key: 51, in: controller)
        #expect(isStruckOut(2, in: controller))
        #expect(!isStruckOut(1, in: controller) && !isStruckOut(0, in: controller))
        #expect(panel.summaryLabel.stringValue == "4 results in 2 files, 1 left out")
        #expect(panel.list.countText(of: "a.txt", count: 3) == "2 of 3")
        try press(key: 51, in: controller)
        #expect(!isStruckOut(2, in: controller))
        #expect(panel.summaryLabel.stringValue == "4 results in 2 files")
        try press(key: 117, in: controller)
        var asked: [SearchResults.Question] = []
        controller.search.confirm = { question in
            asked.append(question)
            return true
        }
        panel.replaceAllButton.performClick(nil)
        #expect(asked.map(\.message) == ["Replace 3 results in 2 files?"])
        #expect(asked.first?.detail.hasPrefix("Every \"needle\" becomes \"pin\", but for the 1 left out.") == true)
        #expect(try read("a.txt", in: folder) == "first pin\nnothing\nNeedle and pin\n")
        #expect(try read("src/b.rs", in: folder) == "fn pin() {}\n")
        #expect(panel.summaryLabel.stringValue == "Replaced 3 in 2 files")
    }

    @Test("A click with Option on a file's row leaves the whole file out, and does not put its matches away")
    func leavingOutAFile() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        panel.list.click(at: middle(panel.list.rowFrame(0)), leavingOut: true)
        #expect(rows(controller).count == 6, "its matches are still listed")
        #expect((0...3).allSatisfy { isStruckOut($0, in: controller) })
        #expect(!isStruckOut(4, in: controller) && !isStruckOut(5, in: controller))
        #expect(panel.summaryLabel.stringValue == "4 results in 2 files, 3 left out")
        #expect(panel.list.countText(of: "a.txt", count: 3) == "0 of 3")
        // What it would become is typed afterwards: what was left out
        // still is.
        type("pin", into: panel.replaceField, of: controller)
        controller.search.finish()
        #expect(isStruckOut(0, in: controller))
        #expect(panel.summaryLabel.stringValue == "4 results in 2 files, 3 left out")
        var asked: [String] = []
        controller.search.confirm = { question in
            asked.append(question.message)
            return true
        }
        panel.replaceAllButton.performClick(nil)
        #expect(asked == ["Replace 1 result in 1 file?"])
        #expect(try read("a.txt", in: folder) == "first needle\nnothing\nNeedle and needle\n")
        #expect(try read("src/b.rs", in: folder) == "fn pin() {}\n")
    }

    @Test("Looking for something else starts with nothing left out, and with everything left out Replace All asks nothing")
    func leftOutEnds() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.finish()
        panel.list.click(at: middle(panel.list.rowFrame(0)), leavingOut: true)
        panel.list.click(at: middle(panel.list.rowFrame(4)), leavingOut: true)
        #expect(controller.search.results.replaceCount == 0)
        panel.replaceAllButton.performClick(nil)
        #expect(try read("a.txt", in: folder) == "first needle\nnothing\nNeedle and needle\n")
        type("first", into: panel.field, of: controller)
        controller.search.finish()
        #expect(panel.summaryLabel.stringValue == "1 result in 1 file")
        #expect(!isStruckOut(0, in: controller))
    }

    // MARK: What was looked for before

    @Test("Up in the search field steps back through what was looked for; down comes forward, and then goes into the list")
    func history() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        let (up, down) = (#selector(NSResponder.moveUp(_:)), #selector(NSResponder.moveDown(_:)))
        look(for: "needle", in: controller)
        #expect(controller.histories.search.entries.isEmpty, "only typed, so far")
        #expect(panel.control(panel.field, textView: NSTextView(), doCommandBy: #selector(NSResponder.insertNewline(_:))))
        #expect(controller.histories.search.entries == ["needle"])
        controller.window?.makeFirstResponder(panel.field)
        type("none", into: panel.field, of: controller)
        controller.search.finish()
        #expect(panel.control(panel.field, textView: NSTextView(), doCommandBy: up))
        #expect(panel.field.stringValue == "needle")
        controller.search.finish()
        #expect(rows(controller).count == 6, "and it is looked for again")
        #expect(panel.control(panel.field, textView: NSTextView(), doCommandBy: down))
        #expect(panel.field.stringValue == "none")
        controller.search.finish()
        #expect(rows(controller).count == 2)
        // Nobody is stepping now: down goes into the list, as it did.
        #expect(panel.control(panel.field, textView: NSTextView(), doCommandBy: down))
        #expect(panel.field.stringValue == "none")
        #expect(controller.window?.firstResponder === panel.list)
        #expect(controller.histories.search.entries == ["needle", "none"])
        // The other fields have no history.
        #expect(!panel.control(panel.replaceField, textView: NSTextView(), doCommandBy: up))
    }

    // MARK: Undo

    @Test("After Replace All, Undo Replace puts the files back, from its button or the menu, once")
    func undo() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        controller.openFile("src/b.rs")
        let panel = controller.searchPanel
        let undo = item(#selector(EditorWindowController.undoReplaceInFiles(_:)))
        #expect(!controller.validateMenuItem(undo))
        #expect(panel.notice == .none)
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.confirm = { _ in true }
        panel.replaceAllButton.performClick(nil)
        #expect(try read("src/b.rs", in: folder) == "fn pin() {}\n")
        #expect(panel.notice == .undo)
        #expect(!panel.undoButton.isHidden)
        #expect(controller.validateMenuItem(undo))
        panel.undoButton.performClick(nil)
        #expect(try read("a.txt", in: folder) == "first needle\nnothing\nNeedle and needle\n")
        #expect(try read("src/b.rs", in: folder) == "fn needle() {}\n")
        #expect(panel.summaryLabel.stringValue == "Put back 2 files")
        #expect(panel.notice == .none)
        #expect(panel.undoButton.isHidden)
        #expect(!controller.validateMenuItem(undo))
        // The open file shows what is on disk again.
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 100)) == "fn needle() {}\n")
        // And from the menu.
        panel.replaceAllButton.performClick(nil)
        #expect(try read("src/b.rs", in: folder) == "fn pin() {}\n")
        controller.undoReplaceInFiles(nil)
        #expect(try read("src/b.rs", in: folder) == "fn needle() {}\n")
        controller.undoReplaceInFiles(nil)
        #expect(panel.summaryLabel.stringValue == "Put back 2 files", "there was nothing more to undo")
    }

    @Test("An undo leaves alone a file that has changed since the replace, and names it")
    func undoAndChangedFiles() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.confirm = { _ in true }
        panel.replaceAllButton.performClick(nil)
        try "mine now\n".write(toFile: folder.path + "/src/b.rs", atomically: true, encoding: .utf8)
        var told: [(String, String)] = []
        controller.search.report = { message, detail in told.append((message, detail)) }
        panel.undoButton.performClick(nil)
        #expect(try read("a.txt", in: folder) == "first needle\nnothing\nNeedle and needle\n")
        #expect(try read("src/b.rs", in: folder) == "mine now\n")
        #expect(told.count == 1)
        #expect(told.first?.0 == "Put back 1 file; 1 file was left")
        #expect(told.first?.1 == "Changed since the replace, or gone, and left alone:\nsrc/b.rs")
        #expect(panel.summaryLabel.stringValue == "Put back 1 file; 1 file was left")
    }

    // MARK: Out of date

    @Test("When the window comes to the front, results in files that have changed are said to be out of date, and Search Again looks again")
    func stale() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        controller.windowDidBecomeKey(Notification(name: NSWindow.didBecomeKeyNotification))
        #expect(panel.notice == .none)
        #expect(panel.searchAgainButton.isHidden)
        try "no more\n".write(toFile: folder.path + "/src/b.rs", atomically: true, encoding: .utf8)
        controller.windowDidBecomeKey(Notification(name: NSWindow.didBecomeKeyNotification))
        #expect(panel.notice == .stale)
        #expect(panel.noticeLabel.stringValue == "Results may be out of date")
        #expect(!panel.noticeLabel.isHidden && !panel.searchAgainButton.isHidden)
        #expect(controller.search.results.stale == ["src/b.rs"])
        #expect(rows(controller).count == 6, "the list is as it was")
        panel.searchAgainButton.performClick(nil)
        controller.search.finish()
        #expect(panel.notice == .none)
        #expect(!controller.search.results.isStale)
        #expect(rows(controller).count == 4)
        #expect(panel.summaryLabel.stringValue == "3 results in 1 file")
    }

    @Test("A file the search found nothing in that has changed since says so too, with no row to dim")
    func staleElsewhere() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        try "a needle now\n".write(toFile: folder.path + "/c.txt", atomically: true, encoding: .utf8)
        controller.windowDidBecomeKey(Notification(name: NSWindow.didBecomeKeyNotification))
        #expect(panel.notice == .stale)
        #expect(panel.noticeLabel.stringValue == "Results may be out of date")
        #expect(controller.search.results.stale.isEmpty, "none of the files listed has changed")
        #expect(controller.search.results.isStale)
        panel.searchAgainButton.performClick(nil)
        controller.search.finish()
        #expect(panel.notice == .none)
        #expect(panel.summaryLabel.stringValue == "5 results in 3 files")
    }

    @Test("Saving a file the results are in says they may be out of date")
    func staleAfterSave() throws {
        let folder = try sample()
        let controller = try window(on: folder)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        controller.openFile("src/b.rs")
        controller.editor.insertText("// ", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(panel.notice == .none, "not asked on every key")
        #expect(controller.save())
        #expect(panel.notice == .stale)
        #expect(controller.search.results.stale == ["src/b.rs"])
    }
}
