import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Pins: text that stays picked out everywhere, each pin in a color of
/// its own, with a chip in the status line that names it and lets go of
/// it.
@MainActor
@Suite("Pins")
struct PinsTests {
    private func window(
        _ text: String = "alpha beta alpha gamma\n", in session: EngineSession? = nil
    ) throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session ?? EngineSession(), text: text),
            contentSize: NSSize(width: 900, height: 400)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func select(_ range: Range<UInt64>, in controller: EditorWindowController) throws {
        try controller.editorDocument.setSelection(TextRange(start: range.lowerBound, end: range.upperBound))
        controller.editor.documentDidChangeElsewhere()
    }

    private func pins(_ controller: EditorWindowController) throws -> [Pin] {
        try controller.editorDocument.session.pins()
    }

    private func chips(_ controller: EditorWindowController) -> [String] {
        controller.pinBar.chips.map(\.title)
    }

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    @Test("Pin Selection pins what is selected as it is written, and a chip in the status line names it")
    func pinning() throws {
        let controller = try window()
        #expect(chips(controller).isEmpty)
        try select(0..<5, in: controller)
        controller.pinSelection(nil)
        #expect(try pins(controller) == [Pin(slot: 1, query: SearchQuery(pattern: "alpha", caseSensitive: true))])
        #expect(chips(controller) == ["alpha"])
        try select(6..<10, in: controller)
        controller.pinSelection(nil)
        #expect(chips(controller) == ["alpha", "beta"])
        // What is pinned already is not pinned twice.
        try select(11..<16, in: controller)
        controller.pinSelection(nil)
        #expect(chips(controller) == ["alpha", "beta"])
    }

    @Test("The chips sit in the status line, left of what it says, each in its pin's color")
    func chipsInStatusLine() throws {
        let controller = try window()
        try select(0..<5, in: controller)
        controller.pinSelection(nil)
        try select(6..<10, in: controller)
        controller.pinSelection(nil)
        controller.window?.layoutIfNeeded()
        let bar = controller.pinBar
        try #require(bar.chips.count == 2)
        #expect(bar.frame.width > 40)
        #expect(bar.frame.maxX <= controller.statusFrame.minX)
        #expect(abs(bar.frame.midY - controller.statusFrame.midY) < 2)
        #expect(bar.chips[0].frame.maxX <= bar.chips[1].frame.minX)
        #expect(bar.chips[0].color == controller.theme.pinMarks[0])
        #expect(bar.chips[1].color == controller.theme.pinMarks[1])
        // With none, the bar takes no room.
        controller.clearPins(nil)
        controller.window?.layoutIfNeeded()
        #expect(bar.frame.width == 0)
    }

    @Test("Clicking a chip lets go of its pin, and the others keep their colors")
    func unpinning() throws {
        let controller = try window()
        try select(0..<5, in: controller)
        controller.pinSelection(nil)
        try select(6..<10, in: controller)
        controller.pinSelection(nil)
        try #require(controller.pinBar.chips.count == 2)
        controller.pinBar.chips[0].performClick(nil)
        #expect(try pins(controller) == [Pin(slot: 2, query: SearchQuery(pattern: "beta", caseSensitive: true))])
        #expect(chips(controller) == ["beta"])
        try #require(controller.pinBar.chips.count == 1)
        #expect(controller.pinBar.chips[0].color == controller.theme.pinMarks[1])
    }

    @Test("Clear Pins lets go of all of them, and is off while there are none")
    func clearing() throws {
        let controller = try window()
        #expect(!controller.validateMenuItem(item(#selector(EditorWindowController.clearPins(_:)))))
        try select(0..<5, in: controller)
        controller.pinSelection(nil)
        #expect(controller.validateMenuItem(item(#selector(EditorWindowController.clearPins(_:)))))
        controller.clearPins(nil)
        #expect(try pins(controller).isEmpty)
        #expect(chips(controller).isEmpty)
    }

    @Test("Nothing selected, or several lines, is not something to pin")
    func nothingToPin() throws {
        let controller = try window("alpha\nbeta\n")
        controller.pinSelection(nil)
        try select(0..<10, in: controller)
        controller.pinSelection(nil)
        #expect(try pins(controller).isEmpty)
    }

    @Test("From the find bar, what it is looking for is pinned, with its options")
    func fromFindBar() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        bar.wordButton.performClick(nil)
        bar.field.stringValue = "ALPHA"
        bar.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: bar.field))
        controller.pinSelection(nil)
        #expect(try pins(controller) == [Pin(slot: 1, query: SearchQuery(pattern: "ALPHA", wholeWord: true))])
        // Putting the bar away leaves the pin.
        controller.hideFind(nil)
        #expect(chips(controller) == ["ALPHA"])
        #expect(try controller.editorDocument.session.highlights(scope: controller.highlightScope)[0] == nil)
    }

    @Test("With the keyboard in the text, the selection is pinned even while the find bar is up")
    func selectionOverFindBar() throws {
        let controller = try window()
        controller.showFind(nil)
        let bar = controller.findBar
        bar.field.stringValue = "alpha"
        bar.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: bar.field))
        controller.window?.makeFirstResponder(controller.editor)
        try select(17..<22, in: controller)
        controller.pinSelection(nil)
        #expect(chips(controller) == ["gamma"])
    }

    @Test("From the search panel, what it is looking for is pinned")
    func fromSearchPanel() throws {
        let folder = try TestFolder(["a.txt": "first needle\n"])
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = try window("", in: session)
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.showFindInFiles(nil)
        let panel = controller.searchPanel
        panel.regexButton.performClick(nil)
        panel.field.stringValue = "ne+dle"
        panel.filesField.stringValue = "*.txt"
        panel.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: panel.field))
        controller.search.finish()
        controller.pinSelection(nil)
        #expect(try pins(controller) == [Pin(slot: 1, query: SearchQuery(pattern: "ne+dle", regex: true))])
    }

    @Test("There are eight pins; a ninth is not taken, and nothing breaks")
    func full() throws {
        let controller = try window("a1 a2 a3 a4 a5 a6 a7 a8 a9\n")
        for number in 0..<9 {
            try select(UInt64(number * 3)..<UInt64(number * 3 + 2), in: controller)
            controller.pinSelection(nil)
        }
        #expect(chips(controller) == ["a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8"])
    }

    @Test("A long pin's chip is cut short, and says all of it when asked")
    func longPin() throws {
        let long = "a_very_long_identifier_that_goes_on_and_on"
        let controller = try window(long + "\n")
        try select(0..<UInt64(long.count), in: controller)
        controller.pinSelection(nil)
        let chip = try #require(controller.pinBar.chips.first)
        #expect(chip.title == "a_very_long_identifi...")
        #expect(chip.toolTip?.contains(long) == true)
    }

    @Test("Pins stay as other files are opened, and other windows on the same engine show them")
    func everywhere() throws {
        let session = try EngineSession()
        let one = try window(in: session)
        let two = try window("alpha\n", in: session)
        var told = 0
        one.onHighlightChange = { told += 1 }
        try select(0..<5, in: one)
        one.pinSelection(nil)
        #expect(told == 1, "the window says that what is picked out changed")
        two.highlightsChangedElsewhere()
        #expect(chips(two) == ["alpha"])
        one.open(try EditorDocument.untitled(in: session, text: "another alpha\n"))
        #expect(chips(one) == ["alpha"])
        #expect(try pins(one).count == 1)
        // Let go of in one window, gone in the other once it hears.
        try #require(two.pinBar.chips.count == 1)
        two.pinBar.chips[0].performClick(nil)
        one.highlightsChangedElsewhere()
        #expect(chips(one).isEmpty)
    }
}
