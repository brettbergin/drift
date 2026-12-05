import AppKit
import CDrift
import DriftCore
import Testing
@testable import DriftUI

/// Find in a document: a bar under the panes with what to look for, the
/// options, and how it went; and the menu's commands that drive it.
@MainActor
@Suite("Find bar")
struct FindBarTests {
    /// A window on a new document holding `text`.
    private func window(_ text: String = "one two one two one\n") throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession(), text: text), contentSize: NSSize(width: 800, height: 400)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// Types `text` into `field` as a person would: the field holds it,
    /// and whoever listens to the field hears that it changed.
    private func type(_ text: String, into field: NSTextField, of bar: FindBarView) {
        field.stringValue = text
        bar.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: field))
    }

    /// Presses a key in `field` that the field does not type: Return,
    /// Escape.
    @discardableResult
    private func press(_ key: Selector, in field: NSTextField, of bar: FindBarView) -> Bool {
        bar.control(field, textView: NSTextView(), doCommandBy: key)
    }

    private func selection(_ controller: EditorWindowController) throws -> DriftCore.TextRange {
        try controller.editorDocument.info().selection
    }

    private func text(_ controller: EditorWindowController) throws -> String {
        try controller.editorDocument.text(in: TextRange(start: 0, end: 10000))
    }

    /// What `controller` picks out as being looked for: its own, which
    /// no other window draws.
    private func found(_ controller: EditorWindowController) throws -> SearchQuery? {
        try controller.editorDocument.session.highlights(scope: controller.highlightScope)[0]
    }

    @Test("A window starts with no find bar, and the panes reach down to the status line")
    func hidden() throws {
        let controller = try window()
        #expect(controller.findBar.isHidden)
        #expect(controller.grid.frame.minY == controller.statusFrame.maxY + 4)
    }

    @Test("Find shows the bar between the panes and the status line, with the keyboard in it")
    func showing() throws {
        let controller = try window()
        controller.showFind(nil)
        controller.window?.layoutIfNeeded()
        let bar = controller.findBar
        #expect(!bar.isHidden)
        #expect(bar.frame.height == FindBarView.height)
        #expect(controller.grid.frame.minY == bar.frame.maxY, "the panes make room")
        #expect(bar.frame.minY == controller.statusFrame.maxY + 4)
        #expect(bar.frame.width == controller.grid.frame.width)
        #expect(bar.field.currentEditor() != nil, "the keyboard is in the field")
        #expect(bar.replaceField.isHidden, "and there is no second row until it is asked for")
    }

    @Test("Typing selects the first match from the caret, says which it is, and picks them all out")
    func typing() throws {
        let controller = try window()
        controller.showFind(nil)
        type("two", into: controller.findBar.field, of: controller.findBar)
        #expect(try selection(controller) == TextRange(start: 4, end: 7))
        #expect(controller.findBar.countLabel.stringValue == "1 of 2")
        #expect(try found(controller) == SearchQuery(pattern: "two"))
        #expect(controller.editor.caret == TextPosition(line: 0, column: 7), "and the pane has followed")
    }

    @Test("Return finds the next match, and so do the menu's Find Next and Find Previous")
    func stepping() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        type("one", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 3")
        #expect(press(#selector(NSResponder.insertNewline(_:)), in: bar.field, of: bar))
        #expect(bar.countLabel.stringValue == "2 of 3")
        #expect(try selection(controller) == TextRange(start: 8, end: 11))
        controller.findNext(nil)
        #expect(bar.countLabel.stringValue == "3 of 3")
        controller.findPrevious(nil)
        controller.findPrevious(nil)
        #expect(bar.countLabel.stringValue == "1 of 3")
        #expect(try selection(controller) == TextRange(start: 0, end: 3))
        #expect(bar.field.currentEditor() != nil, "the keyboard stays in the field")
    }

    @Test("The bar's own buttons step too")
    func buttons() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        type("one", into: bar.field, of: bar)
        bar.nextButton.performClick(nil)
        #expect(bar.countLabel.stringValue == "2 of 3")
        bar.previousButton.performClick(nil)
        #expect(bar.countLabel.stringValue == "1 of 3")
    }

    @Test("Escape puts the bar away, stops picking matches out, and gives the keyboard back")
    func closing() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        type("two", into: bar.field, of: bar)
        #expect(press(#selector(NSResponder.cancelOperation(_:)), in: bar.field, of: bar))
        controller.window?.layoutIfNeeded()
        #expect(bar.isHidden)
        #expect(controller.grid.frame.minY == controller.statusFrame.maxY + 4)
        #expect(try found(controller) == nil)
        #expect(controller.window?.firstResponder === controller.editor)
        #expect(try selection(controller) == TextRange(start: 4, end: 7), "what was found stays selected")
    }

    @Test("Escape in the text puts the bar away too, once there is only one cursor")
    func escapeInText() throws {
        let controller = try window()
        controller.showFind(nil)
        type("two", into: controller.findBar.field, of: controller.findBar)
        controller.window?.makeFirstResponder(controller.editor)
        // With several cursors, Escape first goes back to one.
        controller.editor.addCursorBelow(nil)
        #expect(controller.editorDocument.state?.cursors == 2)
        controller.editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(controller.editorDocument.state?.cursors == 1)
        #expect(!controller.findBar.isHidden)
        controller.editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(controller.findBar.isHidden)
        #expect(try found(controller) == nil)
        // And with no bar, Escape is what it was.
        controller.editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        #expect(controller.window?.firstResponder === controller.editor)
    }

    @Test("With the bar away, Find Next still goes to the next of what was last looked for")
    func nextWhileHidden() throws {
        let controller = try window()
        controller.showFind(nil)
        type("two", into: controller.findBar.field, of: controller.findBar)
        controller.hideFind(nil)
        controller.findNext(nil)
        #expect(try selection(controller) == TextRange(start: 12, end: 15))
        #expect(controller.findBar.isHidden)
        #expect(try found(controller) == nil, "and nothing is picked out again")
        // Shown again, it has what was typed.
        controller.showFind(nil)
        #expect(controller.findBar.field.stringValue == "two")
        #expect(try found(controller) == SearchQuery(pattern: "two"))
    }

    @Test("Find Next with nothing to look for shows the bar")
    func nextWithNothing() throws {
        let controller = try window()
        controller.findNext(nil)
        #expect(!controller.findBar.isHidden)
        #expect(controller.findBar.field.currentEditor() != nil)
    }

    @Test("Find with something selected on one line looks for that")
    func seeded() throws {
        let controller = try window()
        try controller.editorDocument.setSelection(TextRange(start: 12, end: 15))
        controller.editor.documentDidChangeElsewhere()
        controller.showFind(nil)
        #expect(controller.findBar.field.stringValue == "two")
        #expect(controller.findBar.countLabel.stringValue == "2 of 2")
        #expect(try selection(controller) == TextRange(start: 12, end: 15), "and stays on the one it was on")
    }

    @Test("Use Selection for Find takes what is selected, without showing the bar")
    func useSelection() throws {
        let controller = try window()
        try controller.editorDocument.setSelection(TextRange(start: 4, end: 7))
        controller.editor.documentDidChangeElsewhere()
        controller.useSelectionForFind(nil)
        #expect(controller.findBar.isHidden)
        controller.findNext(nil)
        #expect(try selection(controller) == TextRange(start: 12, end: 15))
        controller.findPrevious(nil)
        #expect(try selection(controller) == TextRange(start: 4, end: 7))
    }

    @Test("The options are buttons on the bar, and change what fits")
    func options() throws {
        let controller = try window("One one stone\n")
        controller.showFind(nil)
        let bar = controller.findBar
        type("one", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 3")
        bar.caseButton.performClick(nil)
        #expect(bar.countLabel.stringValue == "1 of 2")
        bar.wordButton.performClick(nil)
        #expect(bar.countLabel.stringValue == "1 of 1")
        #expect(try found(controller) == SearchQuery(pattern: "one", caseSensitive: true, wholeWord: true))
        bar.caseButton.performClick(nil)
        bar.wordButton.performClick(nil)
        bar.regexButton.performClick(nil)
        type("^[Oo]ne", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 1")
        type("(", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "Bad pattern")
    }

    @Test("A regular expression that says where a line ends finds across lines, and so does text pasted with a line break")
    func acrossLines() throws {
        let controller = try window("x one\ntwo y\nONE\nTWO\n")
        controller.showFind(nil)
        let bar = controller.findBar
        bar.regexButton.performClick(nil)
        type(#"one\ntwo"#, into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 2")
        #expect(try selection(controller) == TextRange(start: 2, end: 9))
        bar.regexButton.performClick(nil)
        type("one\ntwo", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 2")
        controller.findNext(nil)
        #expect(try selection(controller) == TextRange(start: 12, end: 19))
    }

    @Test("A line break pasted into the field is kept and looked for, and the field stays one line tall")
    func pastedLineBreak() throws {
        let controller = try window("x one\ntwo y\n")
        controller.showFind(nil)
        let bar = controller.findBar
        let height = bar.field.intrinsicContentSize.height
        let editor = try #require(bar.field.currentEditor() as? NSTextView)
        let board = NSPasteboard(name: .init("drift-find-\(UUID().uuidString)"))
        board.clearContents()
        board.setString("one\ntwo", forType: .string)
        #expect(editor.readSelection(from: board, type: .string))
        #expect(bar.field.stringValue == "one\ntwo")
        bar.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: bar.field))
        #expect(bar.countLabel.stringValue == "1 of 1")
        #expect(try selection(controller) == TextRange(start: 2, end: 9))
        #expect(bar.field.intrinsicContentSize.height == height)
    }

    @Test("Find in Selection keeps the bar to what was selected, from its button or the menu; with nothing selected it stays off")
    func inSelection() throws {
        let controller = try window("one two\none two\none two\n")
        let bar = controller.findBar
        controller.showFind(nil)
        bar.selectionButton.performClick(nil)
        #expect(!bar.selectionButton.isOn, "nothing is selected to keep to")
        try controller.editorDocument.setSelection(TextRange(start: 8, end: 16))
        controller.editor.documentDidChangeElsewhere()
        bar.selectionButton.performClick(nil)
        #expect(bar.selectionButton.isOn)
        type("one", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 1")
        #expect(try selection(controller) == TextRange(start: 8, end: 11))
        #expect(drawn(by: controller.editor).isEmpty, "the first line is not in what is kept, and nothing on it is picked out")
        controller.findNext(nil)
        #expect(drawn(by: controller.editor).isEmpty, "nor after stepping")
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.findInSelection(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(item))
        #expect(item.state == .on)
        controller.findInSelection(nil)
        #expect(!bar.selectionButton.isOn)
        #expect(bar.countLabel.stringValue == "2 of 3", "the whole document again, from the match selected")
        // From the menu with the bar away, it shows the bar too.
        controller.hideFind(nil)
        try controller.editorDocument.setSelection(TextRange(start: 0, end: 16))
        controller.findInSelection(nil)
        #expect(!bar.isHidden)
        #expect(bar.selectionButton.isOn)
        #expect(bar.countLabel.stringValue == "1 of 2")
    }

    /// Where on its first line the pane with the keyboard shades what
    /// a find is kept to: the columns it starts and ends at.
    private func shaded(_ controller: EditorWindowController) -> [Range<UInt32>] {
        let document = controller.editorDocument
        return document.session.withViewport(view: document.view, scope: controller.highlightScope, firstLine: 0, count: 1) { viewport in
            let line = viewport.lines[0]
            return UnsafeBufferPointer(start: line.marks, count: Int(line.mark_count))
                .filter { Int32($0.kind) == DRIFT_MARK_KEPT }
                .map { $0.start..<$0.end }
        } ?? []
    }

    @Test("What Find in Selection keeps to is shaded for as long as it is kept, and moves with the edits")
    func inSelectionShaded() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        #expect(shaded(controller).isEmpty)
        try controller.editorDocument.setSelection(TextRange(start: 8, end: 16))
        bar.selectionButton.performClick(nil)
        #expect(shaded(controller) == [8..<16])
        type("one", into: bar.field, of: bar)
        #expect(shaded(controller) == [8..<16], "what is found in it does not change what is kept")
        type("x", into: bar.replaceField, of: bar)
        bar.replaceAllButton.performClick(nil)
        #expect(try text(controller) == "one two x two one\n")
        #expect(shaded(controller) == [8..<14], "two letters shorter")
        bar.selectionButton.performClick(nil)
        #expect(shaded(controller).isEmpty)
    }

    @Test("Putting the bar away lets go of Find in Selection: nothing stays shaded, and Find Next looks through it all")
    func inSelectionGoesWithTheBar() throws {
        let controller = try window()
        try controller.editorDocument.setSelection(TextRange(start: 8, end: 16))
        controller.findInSelection(nil)
        let bar = controller.findBar
        type("one", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 1")
        press(#selector(NSResponder.cancelOperation(_:)), in: bar.field, of: bar)
        #expect(!bar.selectionButton.isOn)
        #expect(shaded(controller).isEmpty)
        controller.findNext(nil)
        #expect(try selection(controller) == TextRange(start: 16, end: 19), "the next one, outside what was kept")
    }

    @Test("Find in Selection is turned off when another document is shown, and the bar finds in all of that one")
    func inSelectionAndAnotherDocument() throws {
        let controller = try window()
        let first = controller.currentTab
        try controller.editorDocument.setSelection(TextRange(start: 8, end: 16))
        controller.findInSelection(nil)
        let bar = controller.findBar
        type("one", into: bar.field, of: bar)
        #expect(bar.selectionButton.isOn)
        let other = try EditorDocument.untitled(in: controller.editorDocument.session, text: "one and one\n")
        controller.open(other)
        #expect(!bar.selectionButton.isOn, "it was about the other document")
        #expect(try found(controller) == SearchQuery(pattern: "one"))
        controller.findNext(nil)
        #expect(bar.countLabel.stringValue == "1 of 2")
        // Back in the first, nothing is kept to or shaded any more.
        controller.select(first)
        #expect(shaded(controller).isEmpty)
        controller.findNext(nil)
        #expect(bar.countLabel.stringValue.hasSuffix("of 3"))
        #expect(!bar.selectionButton.isOn)
    }

    // MARK: What was looked for before

    @Test("Up in the find field steps back through what was looked for, and down comes forward to what was typed")
    func history() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        let (up, down) = (#selector(NSResponder.moveUp(_:)), #selector(NSResponder.moveDown(_:)))
        #expect(!press(up, in: bar.field, of: bar), "nothing has been looked for yet")
        type("one", into: bar.field, of: bar)
        press(#selector(NSResponder.insertNewline(_:)), in: bar.field, of: bar)
        type("two", into: bar.field, of: bar)
        press(#selector(NSResponder.insertNewline(_:)), in: bar.field, of: bar)
        #expect(controller.histories.find.entries == ["one", "two"])
        type("tw", into: bar.field, of: bar)
        #expect(press(up, in: bar.field, of: bar))
        #expect(bar.field.stringValue == "two")
        #expect(press(up, in: bar.field, of: bar))
        #expect(bar.field.stringValue == "one")
        #expect(try found(controller) == SearchQuery(pattern: "one"), "and it is looked for")
        #expect(bar.countLabel.stringValue.hasSuffix("of 3"))
        #expect(!press(up, in: bar.field, of: bar), "that was the oldest")
        #expect(press(down, in: bar.field, of: bar))
        #expect(bar.field.stringValue == "two")
        #expect(press(down, in: bar.field, of: bar))
        #expect(bar.field.stringValue == "tw")
        #expect(!press(down, in: bar.field, of: bar))
        // The replace field has no history of its own.
        #expect(!press(up, in: bar.replaceField, of: bar))
    }

    @Test("What was typed and only put away is remembered too, and windows given the same history share it")
    func historyShared() throws {
        let one = try window()
        let two = try window()
        two.histories = one.histories
        one.showFind(nil)
        type("two", into: one.findBar.field, of: one.findBar)
        press(#selector(NSResponder.cancelOperation(_:)), in: one.findBar.field, of: one.findBar)
        #expect(one.histories.find.entries == ["two"])
        two.showFind(nil)
        #expect(press(#selector(NSResponder.moveUp(_:)), in: two.findBar.field, of: two.findBar))
        #expect(two.findBar.field.stringValue == "two")
    }

    @Test("Find and Replace shows a second row, and replaces one match or all of them")
    func replacing() throws {
        let controller = try window()
        controller.showReplace(nil)
        controller.window?.layoutIfNeeded()
        let bar = controller.findBar
        #expect(!bar.isHidden)
        #expect(!bar.replaceField.isHidden)
        #expect(bar.frame.height == FindBarView.heightWithReplace)
        #expect(controller.grid.frame.minY == bar.frame.maxY)
        type("one", into: bar.field, of: bar)
        type("1", into: bar.replaceField, of: bar)
        bar.replaceButton.performClick(nil)
        #expect(try text(controller) == "1 two one two one\n")
        #expect(bar.countLabel.stringValue == "1 of 2")
        #expect(controller.currentTab.isDirty, "the window knows the document changed")
        bar.replaceAllButton.performClick(nil)
        #expect(try text(controller) == "1 two 1 two 1\n")
        #expect(bar.countLabel.stringValue == "2 replaced")
        // One step back for all of them.
        controller.editor.undo(nil)
        #expect(try text(controller) == "1 two one two one\n")
        // Plain Find puts the second row away again.
        controller.showFind(nil)
        controller.window?.layoutIfNeeded()
        #expect(bar.replaceField.isHidden)
        #expect(bar.frame.height == FindBarView.height)
    }

    @Test("Return in the replace field replaces the match and moves on")
    func replaceWithReturn() throws {
        let controller = try window()
        controller.showReplace(nil)
        let bar = controller.findBar
        type("two", into: bar.field, of: bar)
        type("2", into: bar.replaceField, of: bar)
        #expect(press(#selector(NSResponder.insertNewline(_:)), in: bar.replaceField, of: bar))
        #expect(try text(controller) == "one 2 one two one\n")
        #expect(try selection(controller) == TextRange(start: 10, end: 13))
    }

    @Test("Another pane on the same document shows what Replace All did")
    func otherPane() throws {
        let controller = try window()
        let first = controller.editor
        let second = try #require(controller.split(toward: .right))
        controller.showReplace(nil)
        let bar = controller.findBar
        type("one", into: bar.field, of: bar)
        type("1", into: bar.replaceField, of: bar)
        bar.replaceAllButton.performClick(nil)
        #expect(first.document.state?.revision == second.document.state?.revision)
        #expect(try first.document.text(in: TextRange(start: 0, end: 100)) == "1 two 1 two 1\n")
    }

    @Test("What the bar says is about the document it asked")
    func anotherDocument() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        type("one", into: bar.field, of: bar)
        #expect(bar.countLabel.stringValue == "1 of 3")
        let other = try EditorDocument.untitled(in: controller.editorDocument.session, text: "one\n")
        controller.open(other)
        #expect(bar.countLabel.stringValue == "", "it has not looked in this one yet")
        controller.findNext(nil)
        #expect(bar.countLabel.stringValue == "1 of 1")
        #expect(try selection(controller) == TextRange(start: 0, end: 3))
    }

    // MARK: Each window its own

    /// A window on a new document holding `text`, in `session`.
    private func window(_ text: String, in session: EngineSession) throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: text), contentSize: NSSize(width: 800, height: 400)
        )
        controller.grid.animation = .off
        controller.askToSave = { _ in .discard }
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// The kinds of mark on the first line of what `pane` draws, by
    /// where each starts.
    private func drawn(by pane: EditorView) -> [UInt32: UInt8] {
        let document = pane.document
        return document.session.withViewport(view: document.view, scope: pane.highlightScope, firstLine: 0, count: 1) { viewport in
            let line = viewport.lines[0]
            let marks = UnsafeBufferPointer(start: line.marks, count: Int(line.mark_count))
            return Dictionary(marks.map { ($0.start, $0.kind) }, uniquingKeysWith: { first, _ in first })
        } ?? [:]
    }

    @Test("What one window finds does not change what another picks out, and putting one bar away leaves the other's")
    func windowsApart() throws {
        let session = try EngineSession()
        let one = try window("one two one\n", in: session)
        let two = try window("one two one\n", in: session)
        one.showFind(nil)
        type("one", into: one.findBar.field, of: one.findBar)
        two.showFind(nil)
        type("two", into: two.findBar.field, of: two.findBar)
        #expect(try found(one) == SearchQuery(pattern: "one"), "the first window keeps its own")
        #expect(try found(two) == SearchQuery(pattern: "two"))
        // What each draws is its own.
        #expect(drawn(by: one.editor) == [0: 1, 8: 1])
        #expect(drawn(by: two.editor) == [4: 1])
        two.hideFind(nil)
        #expect(try found(two) == nil)
        #expect(try found(one) == SearchQuery(pattern: "one"))
        #expect(drawn(by: one.editor) == [0: 1, 8: 1])
    }

    @Test("Every pane of a window draws what that window looks for, a pane split off later too")
    func panesOfAWindow() throws {
        let controller = try window()
        let other = try window()
        #expect(controller.highlightScope != other.highlightScope, "each window has its own")
        #expect(controller.highlightScope != 0, "and none is the one everything else draws")
        let second = try #require(controller.split(toward: .right))
        #expect(controller.editor.highlightScope == controller.highlightScope)
        #expect(second.highlightScope == controller.highlightScope)
        controller.showFind(nil)
        type("two", into: controller.findBar.field, of: controller.findBar)
        #expect(drawn(by: second) == [4: 1, 12: 1])
    }
}
