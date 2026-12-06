import AppKit
import CDrift
import DriftCore
import Testing
@testable import DriftUI

/// The editor view, driven the way AppKit drives it: text arrives through
/// NSTextInputClient, keys arrive as standard command selectors, and the
/// mouse arrives as events. The text is read back from the engine.
@MainActor
@Suite("EditorView")
struct EditorViewTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    /// A view on a new document holding `text`, with the caret at the
    /// start, in a window that is never shown.
    private func editor(_ text: String = "", size: NSSize = NSSize(width: 800, height: 400)) throws -> EditorView {
        let document = try EditorDocument.untitled(in: EngineSession())
        if !text.isEmpty {
            try document.insert(text)
            try document.move(.documentStart)
        }
        let view = EditorView(document: document, pasteboard: NSPasteboard(name: .init("drift-test-\(UUID().uuidString)")))
        view.frame = NSRect(origin: .zero, size: size)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        window.makeFirstResponder(view)
        return view
    }

    private func lines(_ view: EditorView) -> [String] {
        view.document.session.withViewport(document: view.document.id, firstLine: 0, count: 10000) { viewport in
            (0..<Int(viewport.line_count)).map { index in
                let line = viewport.lines[index]
                return String(decoding: UnsafeBufferPointer(start: line.text, count: Int(line.text_len)), as: UTF8.self)
            }
        } ?? []
    }

    private func text(_ view: EditorView) -> String {
        lines(view).joined(separator: "\n")
    }

    private func command(_ view: EditorView, _ names: String...) {
        for name in names {
            view.doCommand(by: Selector(name))
        }
    }

    private func place(_ view: EditorView, line: UInt64, column: UInt64) throws {
        try view.document.setCursor(TextPosition(line: line, column: column))
        view.documentDidChangeElsewhere()
    }

    // MARK: Typing and key commands

    @Test("Typed text goes in at the caret")
    func typing() throws {
        let view = try editor()
        view.insertText("hi", replacementRange: noRange)
        view.insertText(NSAttributedString(string: " there"), replacementRange: noRange)
        #expect(text(view) == "hi there")
        #expect(view.selectedRange() == NSRange(location: 8, length: 0))
    }

    @Test("Typed text can replace a given range")
    func typingOverARange() throws {
        let view = try editor("hello world")
        view.insertText("goodbye", replacementRange: NSRange(location: 0, length: 5))
        #expect(text(view) == "goodbye world")
        #expect(view.selectedRange() == NSRange(location: 7, length: 0))
    }

    @Test("Movement commands move the caret", arguments: [
        ("moveLeft:", 0, 1), ("moveRight:", 0, 3), ("moveBackward:", 0, 1), ("moveForward:", 0, 3),
        ("moveWordLeft:", 0, 0), ("moveWordRight:", 0, 3),
        ("moveToBeginningOfLine:", 0, 0), ("moveToEndOfLine:", 0, 7),
        ("moveToLeftEndOfLine:", 0, 0), ("moveToRightEndOfLine:", 0, 7),
        ("moveToBeginningOfParagraph:", 0, 0), ("moveToEndOfParagraph:", 0, 7),
        ("moveDown:", 1, 2), ("moveToEndOfDocument:", 1, 5), ("moveToBeginningOfDocument:", 0, 0),
    ])
    func movement(selector: String, line: UInt64, column: UInt64) throws {
        let view = try editor("one two\nthree")
        try place(view, line: 0, column: 2)
        command(view, selector)
        #expect(view.caret == TextPosition(line: line, column: column))
        #expect(view.selectedRange().length == 0)
    }

    @Test("The AndModifySelection commands extend the selection", arguments: [
        ("moveLeftAndModifySelection:", 1, 1), ("moveRightAndModifySelection:", 2, 1),
        ("moveWordRightAndModifySelection:", 2, 1), ("moveWordLeftAndModifySelection:", 0, 2),
        ("moveToEndOfLineAndModifySelection:", 2, 5), ("moveToBeginningOfLineAndModifySelection:", 0, 2),
        ("moveDownAndModifySelection:", 2, 8), ("moveToEndOfDocumentAndModifySelection:", 2, 11),
        ("moveToBeginningOfDocumentAndModifySelection:", 0, 2),
    ])
    func extending(selector: String, location: Int, length: Int) throws {
        let view = try editor("one two\nthree")
        try place(view, line: 0, column: 2)
        command(view, selector)
        #expect(view.selectedRange() == NSRange(location: location, length: length))
    }

    @Test("Editing commands edit", arguments: [
        ("deleteBackward:", "one wo\nthree"), ("deleteForward:", "one to\nthree"),
        ("deleteWordBackward:", "one wo\nthree"), ("deleteWordForward:", "one t\nthree"),
        ("deleteToBeginningOfLine:", "wo\nthree"), ("deleteToEndOfLine:", "one t\nthree"),
        ("deleteToEndOfParagraph:", "one t\nthree"), ("deleteToBeginningOfParagraph:", "wo\nthree"),
        ("insertNewline:", "one t\nwo\nthree"), ("insertLineBreak:", "one t\nwo\nthree"),
        ("insertTab:", "one t   wo\nthree"),
    ])
    func editing(selector: String, expected: String) throws {
        let view = try editor("one two\nthree")
        try place(view, line: 0, column: 5)
        command(view, selector)
        #expect(text(view) == expected)
    }

    @Test("Shift+Tab outdents, Escape drops extra cursors, and unknown commands do nothing")
    func otherCommands() throws {
        let view = try editor("    indented\nsecond")
        command(view, "insertBacktab:")
        #expect(text(view) == "indented\nsecond")

        try view.document.addCursor(TextPosition(line: 1, column: 0))
        view.documentDidChangeElsewhere()
        #expect(view.document.state?.cursors == 2)
        command(view, "cancelOperation:")
        #expect(view.document.state?.cursors == 1)

        let before = text(view)
        command(view, "noSuchCommand:", "complete:", "centerSelectionInVisibleArea:")
        #expect(text(view) == before)
    }

    @Test("Undo, redo, and select all arrive as menu actions")
    func menuActions() throws {
        let view = try editor()
        view.insertText("first", replacementRange: noRange)
        command(view, "insertNewline:")
        view.insertText("second", replacementRange: noRange)
        view.undo(nil)
        #expect(text(view) == "first\n")
        view.undo(nil)
        view.redo(nil)
        view.redo(nil)
        #expect(text(view) == "first\nsecond")
        view.selectAll(nil)
        #expect(view.selectedRange() == NSRange(location: 0, length: 12))
    }

    // MARK: Input methods

    @Test("Composed text is marked until it is committed, and undoes as one step")
    func composing() throws {
        let view = try editor("ab")
        try place(view, line: 0, column: 1)
        #expect(!view.hasMarkedText())
        #expect(view.markedRange().location == NSNotFound)

        view.setMarkedText("k", selectedRange: NSRange(location: 1, length: 0), replacementRange: noRange)
        #expect(text(view) == "akb")
        #expect(view.hasMarkedText())
        #expect(view.markedRange() == NSRange(location: 1, length: 1))
        #expect(view.selectedRange() == NSRange(location: 2, length: 0))

        view.setMarkedText("\u{304B}\u{3093}", selectedRange: NSRange(location: 2, length: 0), replacementRange: noRange)
        #expect(text(view) == "a\u{304B}\u{3093}b")
        #expect(view.markedRange() == NSRange(location: 1, length: 2))

        view.insertText("\u{6F22}", replacementRange: noRange)
        #expect(text(view) == "a\u{6F22}b")
        #expect(!view.hasMarkedText())
        #expect(view.selectedRange() == NSRange(location: 2, length: 0))

        view.undo(nil)
        #expect(text(view) == "ab", "the whole composition is one undo step")
    }

    @Test("Composing replaces the selection")
    func composingOverASelection() throws {
        let view = try editor("abcd")
        try view.document.setSelection(TextRange(start: 1, end: 3))
        view.documentDidChangeElsewhere()
        view.setMarkedText("x", selectedRange: NSRange(location: 1, length: 0), replacementRange: noRange)
        #expect(text(view) == "axd")
        #expect(view.markedRange() == NSRange(location: 1, length: 1))
    }

    @Test("The selection inside marked text is where the input method puts it")
    func selectionInsideMarkedText() throws {
        let view = try editor()
        view.setMarkedText("abc", selectedRange: NSRange(location: 1, length: 1), replacementRange: noRange)
        #expect(view.selectedRange() == NSRange(location: 1, length: 1))
    }

    @Test("Marked text can be accepted as it is, or cancelled")
    func endingAComposition() throws {
        let view = try editor()
        view.setMarkedText("abc", selectedRange: NSRange(location: 3, length: 0), replacementRange: noRange)
        view.unmarkText()
        #expect(text(view) == "abc")
        #expect(!view.hasMarkedText())

        view.setMarkedText("xyz", selectedRange: NSRange(location: 3, length: 0), replacementRange: noRange)
        view.setMarkedText("", selectedRange: NSRange(location: 0, length: 0), replacementRange: noRange)
        #expect(text(view) == "abc")
        #expect(!view.hasMarkedText())
    }

    @Test("An input method can read the text around the caret")
    func readingText() throws {
        let view = try editor("a\u{1F600}b")
        var actual = NSRange()
        let found = view.attributedSubstring(forProposedRange: NSRange(location: 1, length: 2), actualRange: &actual)
        #expect(found?.string == "\u{1F600}")
        #expect(actual == NSRange(location: 1, length: 2))
        #expect(view.attributedSubstring(forProposedRange: NSRange(location: 50, length: 2), actualRange: nil)?.string == "")
        #expect(view.validAttributesForMarkedText().isEmpty)
    }

    @Test("An input method is told where the text it asks about is drawn")
    func whereComposedTextIs() throws {
        // An input method puts its candidates under the text it is
        // working on, which starts where the caret was and not where the
        // caret has got to.
        let view = try editor("xx")
        try place(view, line: 0, column: 2)
        let before = view.caretRect()
        view.setMarkedText("abcd", selectedRange: NSRange(location: 4, length: 0), replacementRange: noRange)
        let after = view.caretRect()
        try #require(after.minX > before.minX)

        var actual = NSRange()
        let whole = view.firstRect(forCharacterRange: NSRange(location: 2, length: 4), actualRange: &actual)
        let end = view.firstRect(forCharacterRange: NSRange(location: 6, length: 0), actualRange: nil)
        #expect(actual == NSRange(location: 2, length: 4))
        #expect(abs((end.minX - whole.minX) - (after.minX - before.minX)) < 0.01, "it starts where the composed text starts")
        #expect(abs(whole.width - (after.minX - before.minX)) < 0.01, "and is as wide as the text asked about")
        #expect(whole.height == end.height)
        #expect(whole.minY == end.minY)

        let second = view.firstRect(forCharacterRange: NSRange(location: 3, length: 1), actualRange: nil)
        #expect(second.minX > whole.minX)
        #expect(second.maxX < end.minX)

        // With nothing being composed, the answer is the caret.
        view.insertText("abcd", replacementRange: noRange)
        let caret = view.firstRect(forCharacterRange: NSRange(location: 0, length: 1), actualRange: nil)
        #expect(abs(caret.minX - end.minX) < 0.01)
    }

    // MARK: Clipboard

    @Test("Copy, cut, and paste")
    func clipboard() throws {
        let view = try editor("one two")
        try view.document.setSelection(TextRange(start: 0, end: 3))
        view.documentDidChangeElsewhere()
        view.copy(nil)
        #expect(view.pasteboard.string(forType: .string) == "one")
        #expect(text(view) == "one two")

        view.cut(nil)
        #expect(text(view) == " two")
        command(view, "moveToEndOfDocument:")
        view.paste(nil)
        #expect(text(view) == " twoone")
    }

    @Test("Copy with several cursors puts each selection on its own line")
    func clipboardWithManyCursors() throws {
        let view = try editor("ab cd ab")
        try view.document.setSelection(TextRange(start: 0, end: 2))
        try view.document.selectNextOccurrence()
        view.documentDidChangeElsewhere()
        view.copy(nil)
        #expect(view.pasteboard.string(forType: .string) == "ab\nab")
        view.cut(nil)
        #expect(text(view) == " cd ")
    }

    @Test("Copy with nothing selected leaves the clipboard alone")
    func copyingNothing() throws {
        let view = try editor("text")
        view.pasteboard.clearContents()
        view.pasteboard.setString("kept", forType: .string)
        view.copy(nil)
        view.cut(nil)
        #expect(view.pasteboard.string(forType: .string) == "kept")
        #expect(text(view) == "text")
    }

    // MARK: The mouse

    /// The middle of the character cell at `line`, `column`.
    private func point(_ view: EditorView, line: Int, column: Double) -> NSPoint {
        NSPoint(
            x: view.textOrigin.x + CGFloat(column) * view.characterWidth,
            y: view.textOrigin.y + (CGFloat(line) + 0.5) * view.lineHeight
        )
    }

    private func mouse(_ view: EditorView, _ type: NSEvent.EventType, at point: NSPoint, clicks: Int = 1, flags: NSEvent.ModifierFlags = []) throws {
        let window = try #require(view.window)
        let event = try #require(NSEvent.mouseEvent(
            with: type, location: view.convert(point, to: nil), modifierFlags: flags, timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1
        ))
        switch type {
        case .leftMouseDown: view.mouseDown(with: event)
        case .leftMouseDragged: view.mouseDragged(with: event)
        default: view.mouseUp(with: event)
        }
    }

    /// The pointer moved to `point`, with `flags` held.
    private func move(_ view: EditorView, to point: NSPoint, flags: NSEvent.ModifierFlags = []) throws {
        let window = try #require(view.window)
        let event = try #require(NSEvent.mouseEvent(
            with: .mouseMoved, location: view.convert(point, to: nil), modifierFlags: flags, timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0
        ))
        view.mouseMoved(with: event)
    }

    /// The keys held changed to `flags`.
    private func hold(_ view: EditorView, _ flags: NSEvent.ModifierFlags) throws {
        let window = try #require(view.window)
        let event = try #require(NSEvent.keyEvent(
            with: .flagsChanged, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber,
            context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 55
        ))
        view.flagsChanged(with: event)
    }

    @Test("Cmd held over a name underlines it for Go to Definition, and letting go, leaving, scrolling, or typing takes that away")
    func commandHover() throws {
        let view = try editor("let total = count + 1\nnext\n" + String(repeating: "line\n", count: 80))
        view.onCommandClick = { _ in }
        let total = WordAt(word: "total", start: TextPosition(line: 0, column: 4), end: TextPosition(line: 0, column: 9))
        // Over the name, with Cmd.
        try move(view, to: point(view, line: 0, column: 5.5), flags: .command)
        #expect(view.commandHover == total)
        // Over its last character, and just past it.
        try move(view, to: point(view, line: 0, column: 8.9), flags: .command)
        #expect(view.commandHover == total)
        try move(view, to: point(view, line: 0, column: 9.2), flags: .command)
        #expect(view.commandHover == nil, "the space after it")
        // Without Cmd, nothing; Cmd pressed where the pointer rests, the name.
        try move(view, to: point(view, line: 0, column: 5.5))
        #expect(view.commandHover == nil)
        try hold(view, .command)
        #expect(view.commandHover == total)
        try hold(view, [])
        #expect(view.commandHover == nil, "Cmd let go")
        // Leaving the view.
        try hold(view, .command)
        let window = try #require(view.window)
        let left = try #require(NSEvent.mouseEvent(
            with: .mouseMoved, location: .zero, modifierFlags: .command, timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0
        ))
        view.mouseExited(with: left)
        #expect(view.commandHover == nil, "the pointer left")
        // Scrolling, and typing.
        try move(view, to: point(view, line: 0, column: 5.5), flags: .command)
        #expect(view.commandHover == total)
        view.scroll(by: CGPoint(x: 0, y: 3 * view.lineHeight))
        #expect(view.commandHover == nil, "scrolled")
        view.scroll(by: CGPoint(x: 0, y: -3 * view.lineHeight))
        try move(view, to: point(view, line: 0, column: 5.5), flags: .command)
        #expect(view.commandHover == total)
        view.insertText("x", replacementRange: noRange)
        #expect(view.commandHover == nil, "typed")
        // Where Cmd+click goes nowhere, nothing is offered.
        view.onCommandClick = nil
        try move(view, to: point(view, line: 1, column: 1.5), flags: .command)
        #expect(view.commandHover == nil)
    }

    @Test("A point maps to the nearest character boundary")
    func hitTesting() throws {
        let view = try editor("one two\nthree\n\nlast")
        #expect(view.position(at: point(view, line: 0, column: 2.2)) == TextPosition(line: 0, column: 2))
        #expect(view.position(at: point(view, line: 0, column: 2.8)) == TextPosition(line: 0, column: 3))
        #expect(view.position(at: point(view, line: 1, column: 40)) == TextPosition(line: 1, column: 5), "past the end of a line")
        #expect(view.position(at: point(view, line: 2, column: 3)) == TextPosition(line: 2, column: 0), "an empty line")
        #expect(view.position(at: point(view, line: 30, column: 1)) == TextPosition(line: 3, column: 1), "below the text")
        #expect(view.position(at: NSPoint(x: 1, y: view.textOrigin.y + 2)) == TextPosition(line: 0, column: 0), "in the gutter")
        #expect(view.position(at: NSPoint(x: view.textOrigin.x + 4, y: -50)) == TextPosition(line: 0, column: 0), "above the text")
    }

    @Test("Clicking, shift-clicking, and dragging")
    func clicking() throws {
        let view = try editor("one two\nthree")
        try mouse(view, .leftMouseDown, at: point(view, line: 0, column: 4.1))
        try mouse(view, .leftMouseUp, at: point(view, line: 0, column: 4.1))
        #expect(view.caret == TextPosition(line: 0, column: 4))
        #expect(view.selectedRange() == NSRange(location: 4, length: 0))

        try mouse(view, .leftMouseDown, at: point(view, line: 1, column: 2.1), flags: .shift)
        #expect(view.selectedRange() == NSRange(location: 4, length: 6))

        try mouse(view, .leftMouseDown, at: point(view, line: 0, column: 1.1))
        try mouse(view, .leftMouseDragged, at: point(view, line: 0, column: 6.1))
        try mouse(view, .leftMouseUp, at: point(view, line: 0, column: 6.1))
        #expect(view.selectedRange() == NSRange(location: 1, length: 5))
    }

    @Test("A mouse-down outside the view does not move the caret")
    func strayMouseDown() throws {
        // UI automation parks its synthetic pointer outside the window
        // with a mouse-down; seen live moving the caret to the top.
        let view = try editor("one two\nthree")
        try mouse(view, .leftMouseDown, at: point(view, line: 1, column: 2.1))
        #expect(view.caret == TextPosition(line: 1, column: 2))
        try mouse(view, .leftMouseDown, at: NSPoint(x: -1, y: -29))
        try mouse(view, .leftMouseDown, at: NSPoint(x: view.bounds.maxX + 5, y: 20))
        #expect(view.caret == TextPosition(line: 1, column: 2))
    }

    @Test("Double click selects a word, triple click a line, Option+click adds a cursor")
    func clickCounts() throws {
        let view = try editor("one two\nthree")
        try mouse(view, .leftMouseDown, at: point(view, line: 0, column: 5.1), clicks: 2)
        #expect(view.selectedRange() == NSRange(location: 4, length: 3))
        try mouse(view, .leftMouseDown, at: point(view, line: 0, column: 5.1), clicks: 3)
        #expect(view.selectedRange() == NSRange(location: 0, length: 8))

        try mouse(view, .leftMouseDown, at: point(view, line: 0, column: 1.1))
        try mouse(view, .leftMouseDown, at: point(view, line: 1, column: 1.1), flags: .option)
        #expect(view.document.state?.cursors == 2)
    }

    // MARK: Scrolling

    @Test("The scroll position stays inside the text")
    func scrollLimits() throws {
        let view = try editor((0..<200).map { "line \($0)" }.joined(separator: "\n"))
        view.scrollOffset = CGPoint(x: -50, y: -50)
        #expect(view.scrollOffset == .zero)
        view.scrollOffset = CGPoint(x: 0, y: 1_000_000)
        let lastLineBottom = view.textOrigin.y + 200 * view.lineHeight
        #expect(view.scrollOffset.y > 0)
        #expect(view.scrollOffset.y <= lastLineBottom)
        // The last line can be brought into view.
        #expect(view.scrollOffset.y + view.bounds.height >= lastLineBottom)

        let short = try editor("one line")
        short.scrollOffset = CGPoint(x: 0, y: 500)
        #expect(short.scrollOffset.y == 0, "nothing to scroll")
    }

    @Test("The view follows the caret")
    func followingTheCaret() throws {
        let view = try editor((0..<200).map { "line \($0)" }.joined(separator: "\n"))
        command(view, "moveToEndOfDocument:")
        let caret = view.caretRect()
        #expect(view.bounds.contains(caret), "the caret is on screen after jumping to the end")
        #expect(view.scrollOffset.y > 0)
        command(view, "moveToBeginningOfDocument:")
        #expect(view.scrollOffset.y == 0)
        #expect(view.bounds.contains(view.caretRect()))
    }

    @Test("The view follows the caret sideways on a long line")
    func followingTheCaretSideways() throws {
        let view = try editor(String(repeating: "x", count: 600))
        command(view, "moveToEndOfLine:")
        #expect(view.scrollOffset.x > 0)
        #expect(view.bounds.contains(view.caretRect()))
        command(view, "moveToBeginningOfLine:")
        #expect(view.scrollOffset.x == 0)
    }

    // MARK: Drawing

    private func rendered(_ view: EditorView) throws -> NSBitmapImageRep {
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        return bitmap
    }

    private func differingPixels(_ a: NSBitmapImageRep, _ b: NSBitmapImageRep, in area: NSRect) -> Int {
        var count = 0
        let scale = CGFloat(a.pixelsWide) / a.size.width
        for y in stride(from: Int(area.minY * scale), to: Int(area.maxY * scale), by: 2) {
            for x in stride(from: Int(area.minX * scale), to: Int(area.maxX * scale), by: 2) where a.colorAt(x: x, y: y) != b.colorAt(x: x, y: y) {
                count += 1
            }
        }
        return count
    }

    @Test("Text, line numbers, and selections are drawn")
    func drawing() throws {
        let empty = try rendered(editor())
        let view = try editor("hello world\nsecond line")
        let withText = try rendered(view)
        let firstLine = NSRect(x: view.textOrigin.x, y: view.textOrigin.y, width: 200, height: view.lineHeight)
        #expect(differingPixels(empty, withText, in: firstLine) > 20, "the first line's text is drawn")
        let secondNumber = NSRect(x: 0, y: view.textOrigin.y + view.lineHeight, width: view.textOrigin.x, height: view.lineHeight)
        #expect(differingPixels(empty, withText, in: secondNumber) > 2, "the second line has a number")

        view.selectAll(nil)
        let selected = try rendered(view)
        let between = NSRect(x: view.textOrigin.x + view.characterWidth * 5, y: view.textOrigin.y + 2, width: view.characterWidth, height: 4)
        #expect(differingPixels(withText, selected, in: between) > 2, "the selection is drawn behind the text")
    }
}
