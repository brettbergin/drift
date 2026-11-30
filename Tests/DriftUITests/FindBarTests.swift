import AppKit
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

    private func found(_ controller: EditorWindowController) throws -> SearchQuery? {
        try controller.editorDocument.session.highlights()[0]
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
}
