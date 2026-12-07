import AppKit
import CDrift
import DriftCore
import Testing
@testable import DriftUI

/// Soft wrap: a line too long for its pane goes on over more rows instead
/// of running off the side. Nothing in the file changes; the rows are
/// only how it is shown, and the caret moves by them.
@MainActor
@Suite("Soft wrap")
struct SoftWrapTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    /// Forty-five characters with nowhere to break: at twenty to a row,
    /// rows of 20, 20, and 5.
    private let long = String(repeating: "x", count: 45)

    private func editor(_ text: String, size: NSSize) throws -> EditorView {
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
        view.documentDidChangeElsewhere()
        return view
    }

    /// The width of a view whose rows hold `columns` characters and half
    /// of one more, so that no rounding decides where a row ends.
    private func width(for columns: Int, of view: EditorView) -> CGFloat {
        // Everything beside the text: the line numbers, the padding, and
        // the scroll bar's strip.
        let beside = view.bounds.width - view.wrapWidth
        return beside + (CGFloat(columns) + 0.5) * view.characterWidth
    }

    /// A wrapping view on `text` with rows of `columns` characters.
    private func wrapped(_ text: String, columns: Int = 20, height: CGFloat = 400) throws -> EditorView {
        let probe = try editor(text, size: NSSize(width: 800, height: height))
        probe.wrapsLines = true
        let view = try editor(text, size: NSSize(width: width(for: columns, of: probe), height: height))
        view.wrapsLines = true
        return view
    }

    private func place(_ view: EditorView, _ line: UInt64, _ column: UInt64) throws {
        try view.document.setCursor(TextPosition(line: line, column: column))
        view.documentDidChangeElsewhere()
    }

    private func command(_ view: EditorView, _ names: String...) {
        for name in names {
            view.doCommand(by: Selector(name))
        }
    }

    private func at(_ line: UInt64, _ column: UInt64) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    /// Where the caret is drawn, as a row below the first and a number of
    /// characters from the left edge of the text.
    private func drawn(_ view: EditorView) -> (row: Double, column: Double) {
        let rect = view.caretRect()
        return (
            Double((rect.minY - view.textOrigin.y) / view.lineHeight),
            Double((rect.minX - view.textOrigin.x) / view.characterWidth)
        )
    }

    private func expectDrawn(
        _ view: EditorView, row: Double, column: Double, _ comment: Comment? = nil,
        sourceLocation: SourceLocation = #_sourceLocation
    ) {
        let found = drawn(view)
        #expect(abs(found.row - row) < 0.01, comment, sourceLocation: sourceLocation)
        #expect(abs(found.column - column) < 0.01, comment, sourceLocation: sourceLocation)
    }

    /// The middle of the character cell `column` characters along the
    /// row `row` rows below the first.
    private func point(_ view: EditorView, row: Double, column: Double) -> NSPoint {
        NSPoint(
            x: view.textOrigin.x + CGFloat(column) * view.characterWidth,
            y: view.textOrigin.y + CGFloat(row + 0.5) * view.lineHeight
        )
    }

    private func paragraphs(_ count: Int) -> String {
        Array(repeating: long, count: count).joined(separator: "\n")
    }

    // MARK: Rows

    @Test("Lines are not wrapped until asked")
    func offByDefault() throws {
        let view = try editor(long + "\nsecond", size: NSSize(width: 800, height: 400))
        #expect(!view.wrapsLines)
        try place(view, 1, 0)
        expectDrawn(view, row: 1, column: 0)
    }

    @Test("A line too long for the view goes on over as many rows as it needs")
    func rows() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 0, 0)
        expectDrawn(view, row: 0, column: 0)
        try place(view, 0, 19)
        expectDrawn(view, row: 0, column: 19)
        try place(view, 0, 20)
        expectDrawn(view, row: 1, column: 0, "a caret where a row starts is drawn there")
        try place(view, 0, 39)
        expectDrawn(view, row: 1, column: 19)
        try place(view, 0, 44)
        expectDrawn(view, row: 2, column: 4)
        try place(view, 0, 45)
        expectDrawn(view, row: 2, column: 5, "the end of the line")
        try place(view, 1, 0)
        expectDrawn(view, row: 3, column: 0, "the next line is below all three rows")
        try place(view, 1, 6)
        expectDrawn(view, row: 3, column: 6)
    }

    @Test("Rows break between words")
    func words() throws {
        // "alpha beta gamma " is 17 characters; "delta" would make 22.
        let view = try wrapped("alpha beta gamma delta epsilon")
        try place(view, 0, 16)
        expectDrawn(view, row: 0, column: 16)
        try place(view, 0, 17)
        expectDrawn(view, row: 1, column: 0, "delta starts the second row")
        try place(view, 0, 30)
        expectDrawn(view, row: 1, column: 13)
    }

    @Test("Rows after the first start under the line's own indentation")
    func indentation() throws {
        // Four blanks and forty characters: 4 + 16 on the first row, then
        // sixteen to a row in what is left beside the indentation.
        let view = try wrapped("    " + String(repeating: "x", count: 40) + "\nnext")
        try place(view, 0, 19)
        expectDrawn(view, row: 0, column: 19)
        try place(view, 0, 20)
        expectDrawn(view, row: 1, column: 4)
        try place(view, 0, 35)
        expectDrawn(view, row: 1, column: 19)
        try place(view, 0, 36)
        expectDrawn(view, row: 2, column: 4)
        try place(view, 0, 44)
        expectDrawn(view, row: 2, column: 12)
        try place(view, 1, 0)
        expectDrawn(view, row: 3, column: 0)
    }

    @Test("Indentation deeper than half the view is not repeated on the rows after")
    func deepIndentation() throws {
        let view = try wrapped(String(repeating: " ", count: 14) + String(repeating: "x", count: 30))
        try place(view, 0, 19)
        expectDrawn(view, row: 0, column: 19)
        try place(view, 0, 20)
        expectDrawn(view, row: 1, column: 0)
        try place(view, 0, 40)
        expectDrawn(view, row: 2, column: 0)
    }

    @Test("A wider view needs fewer rows, a narrower one more")
    func resizing() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 1, 0)
        expectDrawn(view, row: 3, column: 0)
        view.setFrameSize(NSSize(width: width(for: 50, of: view), height: 400))
        expectDrawn(view, row: 1, column: 0, "the long line fits on one row")
        view.setFrameSize(NSSize(width: width(for: 10, of: view), height: 400))
        expectDrawn(view, row: 5, column: 0, "rows of 10, 10, 10, 10, and 5")
    }

    @Test("Typing wraps as it goes, and never scrolls sideways")
    func typing() throws {
        let view = try wrapped("")
        view.insertText(String(repeating: "word ", count: 9), replacementRange: noRange)
        #expect(view.caret == at(0, 45))
        // Four words to a row: "word word word word " is twenty.
        expectDrawn(view, row: 2, column: 5)
        #expect(view.scrollOffset.x == 0)
        view.scrollOffset = CGPoint(x: 50, y: 0)
        #expect(view.scrollOffset.x == 0, "there is nothing to the side")
        #expect(view.caretRect().maxX <= view.bounds.width)
    }

    // MARK: The mouse

    @Test("A point maps to the row it is on")
    func hitTesting() throws {
        let view = try wrapped(long + "\nsecond")
        #expect(view.position(at: point(view, row: 0, column: 2.2)) == at(0, 2))
        #expect(view.position(at: point(view, row: 1, column: 2.2)) == at(0, 22))
        #expect(view.position(at: point(view, row: 1, column: 2.8)) == at(0, 23))
        #expect(view.position(at: point(view, row: 2, column: 2.2)) == at(0, 42))
        #expect(view.position(at: point(view, row: 2, column: 15)) == at(0, 45), "past the end of the line")
        #expect(view.position(at: point(view, row: 3, column: 1.2)) == at(1, 1), "the line after")
        #expect(view.position(at: point(view, row: 30, column: 1.2)) == at(1, 1), "below the text")
        #expect(view.position(at: NSPoint(x: 1, y: view.textOrigin.y + 1.5 * view.lineHeight)) == at(0, 20), "in the gutter beside the second row")
        #expect(view.position(at: NSPoint(x: view.textOrigin.x + 4, y: -50)) == at(0, 0), "above the text")
    }

    @Test("Past the end of a row that goes on, a point is the row's last place, not the next row's first")
    func hitTestingPastARow() throws {
        let view = try wrapped(long + "\nsecond")
        #expect(view.position(at: point(view, row: 0, column: 20.3)) == at(0, 19))
        #expect(view.position(at: point(view, row: 1, column: 20.3)) == at(0, 39))
    }

    // MARK: Moving by rows

    @Test("Down and Up move by rows")
    func arrows() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 0, 3)
        var seen: [TextPosition] = []
        for name in ["moveDown:", "moveDown:", "moveDown:", "moveDown:", "moveUp:", "moveUp:", "moveUp:", "moveUp:"] {
            command(view, name)
            seen.append(view.caret)
        }
        #expect(seen == [
            at(0, 23), at(0, 43), at(1, 3), at(1, 6), // down, and down from the last row is the end
            at(0, 43), at(0, 23), at(0, 3), at(0, 0), // up, and up from the first row is the start
        ])
        #expect(view.selectedRange().length == 0)
    }

    @Test("The caret keeps its place sideways through a row too short for it")
    func goal() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 0, 12)
        command(view, "moveDown:")
        #expect(view.caret == at(0, 32))
        command(view, "moveDown:")
        #expect(view.caret == at(0, 45), "the last row has five characters")
        command(view, "moveDown:")
        #expect(view.caret == at(1, 6))
        command(view, "moveUp:", "moveUp:")
        #expect(view.caret == at(0, 32), "back where it was aiming")
    }

    @Test("Moving any other way forgets the place it was aiming for")
    func goalIsForgotten() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 0, 12)
        command(view, "moveDown:", "moveDown:")
        #expect(view.caret == at(0, 45))
        command(view, "moveLeft:")
        #expect(view.caret == at(0, 44))
        command(view, "moveUp:")
        #expect(view.caret == at(0, 24), "straight up from where it is drawn")
    }

    @Test("Shift with Down and Up selects by rows")
    func selecting() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 0, 3)
        command(view, "moveDownAndModifySelection:")
        #expect(view.selectedRange() == NSRange(location: 3, length: 20))
        command(view, "moveDownAndModifySelection:")
        #expect(view.selectedRange() == NSRange(location: 3, length: 40))
        command(view, "moveUpAndModifySelection:")
        #expect(view.selectedRange() == NSRange(location: 3, length: 20))
        command(view, "moveUp:")
        #expect(view.caret == at(0, 3), "an unshifted move drops the selection and moves from its caret")
        #expect(view.selectedRange().length == 0)
    }

    @Test("The start and end of a line are the row's; of a paragraph, the whole line's")
    func rowEnds() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 0, 23)
        command(view, "moveToBeginningOfLine:")
        #expect(view.caret == at(0, 20))
        command(view, "moveToEndOfLine:")
        #expect(view.caret == at(0, 39), "the row's last place: one more is the next row's first")
        command(view, "moveToEndOfLine:")
        #expect(view.caret == at(0, 39), "pressing it again stays")
        command(view, "moveToLeftEndOfLine:")
        #expect(view.caret == at(0, 20))
        command(view, "moveToRightEndOfLine:")
        #expect(view.caret == at(0, 39))
        command(view, "moveToEndOfParagraph:")
        #expect(view.caret == at(0, 45))
        command(view, "moveToBeginningOfParagraph:")
        #expect(view.caret == at(0, 0))

        try place(view, 0, 42)
        command(view, "moveToEndOfLine:")
        #expect(view.caret == at(0, 45), "on the last row the end is the line's")
    }

    @Test("Shift with the start or end of a line selects to the row's")
    func selectingToRowEnds() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 0, 23)
        command(view, "moveToEndOfLineAndModifySelection:")
        #expect(view.selectedRange() == NSRange(location: 23, length: 16))
        try place(view, 0, 23)
        command(view, "moveToBeginningOfLineAndModifySelection:")
        #expect(view.selectedRange() == NSRange(location: 20, length: 3))
    }

    @Test("On a line's first row, the start is where its text starts, then its very start")
    func startOfTheFirstRow() throws {
        let view = try wrapped("    " + String(repeating: "x", count: 40))
        try place(view, 0, 9)
        command(view, "moveToBeginningOfLine:")
        #expect(view.caret == at(0, 4))
        command(view, "moveToBeginningOfLine:")
        #expect(view.caret == at(0, 0))
        try place(view, 0, 25)
        command(view, "moveToBeginningOfLine:")
        #expect(view.caret == at(0, 20), "a later row has only its own start")
    }

    @Test("Page Down and Page Up move by a view of rows")
    func paging() throws {
        // One line of a hundred rows.
        let view = try wrapped(String(repeating: "x", count: 2000))
        let page = UInt64(max(1, Int((view.bounds.height / view.lineHeight).rounded(.down)) - 1))
        try #require(page > 3 && page < 40)
        try place(view, 0, 3)
        command(view, "pageDown:")
        #expect(view.caret == at(0, 3 + 20 * page))
        command(view, "pageDown:")
        #expect(view.caret == at(0, 3 + 40 * page))
        command(view, "pageUp:", "pageUp:")
        #expect(view.caret == at(0, 3))
    }

    @Test("Every cursor moves by its own row")
    func manyCursors() throws {
        let view = try wrapped(long + "\nsecond")
        try view.document.setCursors([TextCursor(at: at(0, 3)), TextCursor(at: at(0, 23))])
        view.documentDidChangeElsewhere()

        command(view, "moveDown:")
        #expect(try view.document.cursors().cursors == [TextCursor(at: at(0, 23)), TextCursor(at: at(0, 43))])
        command(view, "moveDown:")
        #expect(try view.document.cursors().cursors == [TextCursor(at: at(0, 43)), TextCursor(at: at(1, 3))])
        command(view, "moveUp:", "moveUp:")
        #expect(try view.document.cursors().cursors == [TextCursor(at: at(0, 3)), TextCursor(at: at(0, 23))])

        command(view, "moveToEndOfLine:")
        #expect(try view.document.cursors().cursors == [TextCursor(at: at(0, 19)), TextCursor(at: at(0, 39))])
        command(view, "moveToBeginningOfLineAndModifySelection:")
        #expect(try view.document.cursors().cursors == [
            TextCursor(anchor: at(0, 19), head: at(0, 0)), TextCursor(anchor: at(0, 39), head: at(0, 20)),
        ])
    }

    @Test("Cursors that arrive at the same place become one")
    func cursorsMerge() throws {
        let view = try wrapped(long + "\nsecond")
        try view.document.setCursors([TextCursor(at: at(0, 3)), TextCursor(at: at(0, 23))])
        view.documentDidChangeElsewhere()
        command(view, "moveUp:")
        #expect(try view.document.cursors().cursors == [TextCursor(at: at(0, 0)), TextCursor(at: at(0, 3))])
        command(view, "moveUp:")
        #expect(try view.document.cursors().cursors == [TextCursor(at: at(0, 0))])
    }

    // MARK: Scrolling

    @Test("The view follows the caret through wrapped lines")
    func followingTheCaret() throws {
        // Forty lines of three rows each.
        let view = try wrapped(paragraphs(40))
        #expect(view.scrollOffset == .zero)
        command(view, "moveToEndOfDocument:")
        #expect(view.caret == at(39, 45))
        #expect(view.scrollOffset.y > 0)
        #expect(view.caretRect().minY >= 0)
        #expect(view.caretRect().maxY <= view.bounds.height)

        command(view, "moveToBeginningOfDocument:")
        #expect(view.scrollOffset == .zero)
        expectDrawn(view, row: 0, column: 0)

        for _ in 0..<70 {
            command(view, "moveDown:")
            let rect = view.caretRect()
            try #require(rect.minY >= 0 && rect.maxY <= view.bounds.height, "the caret left the view at \(view.caret)")
        }
        #expect(view.caret == at(23, 20), "seventy rows down")
        #expect(view.scrollOffset.y > 0)
    }

    @Test("The scroll position stays inside the wrapped text")
    func scrollLimits() throws {
        let view = try wrapped(paragraphs(40))
        view.scrollOffset = CGPoint(x: -50, y: -50)
        #expect(view.scrollOffset == .zero)

        view.scrollOffset = CGPoint(x: 0, y: 1_000_000)
        let end = view.scrollOffset
        #expect(end.y > 0)
        // The last row is at the bottom, with the padding below it.
        let lastRow = NSPoint(x: view.textOrigin.x + 2, y: view.bounds.height - view.textOrigin.y - 2)
        #expect(view.position(at: lastRow).line == 39)
        #expect(view.position(at: lastRow).column >= 40, "the line's last row")
        // Nothing further to go, and the end of the text is in view.
        view.scrollOffset = CGPoint(x: 0, y: CGFloat.greatestFiniteMagnitude)
        #expect(view.scrollOffset == end)
        command(view, "moveToEndOfDocument:")
        #expect(abs(view.scrollOffset.y - end.y) < 0.01)
        #expect(abs(view.caretRect().maxY - (view.bounds.height - view.textOrigin.y)) < 0.01)
    }

    @Test("Wrapped text that fits in the view does not scroll")
    func nothingToScroll() throws {
        let view = try wrapped(long + "\nsecond")
        view.scrollOffset = CGPoint(x: 0, y: 500)
        #expect(view.scrollOffset == .zero)
        view.scroll(by: CGPoint(x: 0, y: 100))
        #expect(view.scrollOffset == .zero)
    }

    @Test("Scrolling by a distance moves the text that far, through rows of one line")
    func scrollingByADistance() throws {
        let view = try wrapped(paragraphs(40))
        let rows = view.lineHeight
        let top = view.caretRect().minY
        view.scroll(by: CGPoint(x: 0, y: 2 * rows))
        #expect(abs(view.caretRect().minY - (top - 2 * rows)) < 0.01, "two of the first line's three rows are above the view")
        view.scroll(by: CGPoint(x: 0, y: 2.5 * rows))
        #expect(abs(view.caretRect().minY - (top - 4.5 * rows)) < 0.01)
        #expect(view.position(at: NSPoint(x: view.textOrigin.x + 2, y: view.textOrigin.y + 0.25 * rows)) == at(1, 20))
        view.scroll(by: CGPoint(x: 30, y: -4.5 * rows))
        #expect(abs(view.caretRect().minY - top) < 0.01)
        #expect(abs(view.scrollOffset.y) < 0.01, "back at the start")
        #expect(view.scrollOffset.x == 0, "and nothing moves sideways")
    }

    @Test("The scroll position is counted in lines, so it means the same at any width")
    func scrollPositionInLines() throws {
        let view = try wrapped(paragraphs(40))
        // Ten lines down, whatever number of rows they take.
        view.scrollOffset.y = view.textOrigin.y + 10 * view.lineHeight
        let top = NSPoint(x: view.textOrigin.x + 2, y: 1)
        #expect(view.position(at: top) == at(10, 0))
        #expect(view.position(at: NSPoint(x: top.x, y: 1 + 3 * view.lineHeight)) == at(11, 0), "three rows to a line")
        #expect(abs(view.scrollOffset.y - (view.textOrigin.y + 10 * view.lineHeight)) < 0.01)

        view.setFrameSize(NSSize(width: width(for: 10, of: view), height: 400))
        #expect(view.position(at: top) == at(10, 0), "the same line is at the top after rewrapping")
        #expect(abs(view.scrollOffset.y - (view.textOrigin.y + 10 * view.lineHeight)) < 0.01)
    }

    @Test("A caret in sight stays in sight when the width changes: a split, or a file opened at a line")
    func caretStaysInSight() throws {
        let view = try wrapped(paragraphs(40))
        command(view, "moveToEndOfDocument:")
        try #require(view.caretRect().maxY <= view.bounds.height)

        // Narrower: each line takes more rows, and the caret's line would
        // go below the bottom if the top line stayed.
        view.setFrameSize(NSSize(width: width(for: 10, of: view), height: 400))
        #expect(view.caretRect().minY >= 0)
        #expect(view.caretRect().maxY <= view.bounds.height, "the caret is in sight still")

        // Wider again.
        view.setFrameSize(NSSize(width: width(for: 30, of: view), height: 400))
        #expect(view.caretRect().minY >= 0)
        #expect(view.caretRect().maxY <= view.bounds.height)
    }

    @Test("A caret put somewhere while the view has no room to wrap in is in sight once it has")
    func caretPlacedWhileTooNarrow() throws {
        let view = try wrapped(paragraphs(40))
        let size = view.frame.size
        view.setFrameSize(NSSize(width: 6, height: size.height))
        try #require(view.wrapWidth == 0)
        command(view, "moveToEndOfDocument:")
        view.setFrameSize(size)
        #expect(view.caretRect().minY >= 0)
        #expect(view.caretRect().maxY <= view.bounds.height, "the caret is in sight")
    }

    @Test("A pane keeps its place through a moment of being too narrow to wrap in")
    func tooNarrowForAMoment() throws {
        // Twelve lines of three rows: more than the view holds wrapped,
        // less than it holds unwrapped. A pane that opens by sliding out
        // from nothing passes through a width with no room for text; the
        // text must not count as fitting then, and lose its place.
        let view = try wrapped(paragraphs(12), height: 300)
        try #require(view.lineHeight * 13 + 2 * view.textOrigin.y < 300)
        try #require(view.lineHeight * 30 > 300)
        let size = view.frame.size
        view.scrollOffset.y = view.textOrigin.y + 5 * view.lineHeight
        let top = NSPoint(x: view.textOrigin.x + 2, y: 1)
        try #require(view.position(at: top) == at(5, 0))

        view.setFrameSize(NSSize(width: 6, height: 300))
        try #require(view.wrapWidth == 0)
        view.setFrameSize(size)
        #expect(view.position(at: top) == at(5, 0))
        #expect(abs(view.scrollOffset.y - (view.textOrigin.y + 5 * view.lineHeight)) < 0.01)
    }

    @Test("Turning wrapping on and off keeps the same line at the top")
    func toggling() throws {
        let probe = try wrapped(paragraphs(40))
        let view = try editor(paragraphs(40), size: probe.bounds.size)
        view.scrollOffset.y = view.textOrigin.y + 10 * view.lineHeight
        let top = NSPoint(x: view.textOrigin.x + 2, y: 1)
        #expect(view.position(at: top).line == 10)

        view.wrapsLines = true
        #expect(view.wrapsLines)
        #expect(view.position(at: top) == at(10, 0))
        #expect(view.position(at: NSPoint(x: top.x, y: 1 + view.lineHeight)) == at(10, 20), "and it is wrapped")

        view.wrapsLines = false
        #expect(view.position(at: top).line == 10)
        #expect(view.position(at: NSPoint(x: top.x, y: 1 + view.lineHeight)).line == 11)
        #expect(abs(view.scrollOffset.y - (view.textOrigin.y + 10 * view.lineHeight)) < 0.01)
    }

    @Test("Text scrolled sideways comes back when wrapping is turned on")
    func togglingResetsSidewaysScroll() throws {
        let probe = try wrapped(long)
        let view = try editor(long, size: probe.bounds.size)
        command(view, "moveToEndOfParagraph:")
        try #require(view.scrollOffset.x > 0)
        view.wrapsLines = true
        #expect(view.scrollOffset.x == 0)
        expectDrawn(view, row: 2, column: 5)
    }

    @Test("An edit above, made in another pane, leaves this pane's text where it was")
    func editsInAnotherPane() throws {
        let first = try wrapped(paragraphs(40))
        let second = EditorView(document: try first.document.openView())
        second.frame = first.frame
        second.wrapsLines = true
        // Line 20 at the top, the caret a little below it.
        try second.document.setCursor(at(22, 0))
        second.documentDidChangeElsewhere()
        second.scrollOffset.y = second.textOrigin.y + 20 * second.lineHeight
        let top = NSPoint(x: second.textOrigin.x + 2, y: 1)
        try #require(second.position(at: top) == at(20, 0))

        first.insertText("a\nb\nc\n", replacementRange: noRange)
        second.documentChangedInAnotherView()
        #expect(second.caret == at(25, 0))
        #expect(second.position(at: top) == at(23, 0), "the same text, three lines further down the file")
    }

    // MARK: The scroll bar

    @Test("Wrapped text that needs more rows than the view has gets a scroll bar")
    func scrollBar() throws {
        // Ten lines fit in the view; their thirty rows do not.
        let view = try wrapped(paragraphs(10), height: 300)
        try #require(view.lineHeight * 10 + 2 * view.textOrigin.y < 300)
        try #require(view.lineHeight * 30 > 300)
        let top = try #require(view.scrollThumbRect())
        #expect(top.minY >= 0 && top.minY < 6, "at the top")
        view.scrollOffset.y = CGFloat.greatestFiniteMagnitude
        let bottom = try #require(view.scrollThumbRect())
        #expect(bottom.maxY <= view.bounds.height && bottom.maxY > view.bounds.height - 6, "at the bottom")

        view.wrapsLines = false
        #expect(view.scrollThumbRect() == nil, "unwrapped, the ten lines fit")
    }

    @Test("Wrapped text that fits has no scroll bar")
    func noScrollBar() throws {
        #expect(try wrapped(long + "\nsecond").scrollThumbRect() == nil)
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

    /// The part of row `row` from `from` characters along to `to`.
    private func stretch(_ view: EditorView, row: CGFloat, from: CGFloat, to: CGFloat) -> NSRect {
        NSRect(
            x: view.textOrigin.x + from * view.characterWidth, y: view.textOrigin.y + row * view.lineHeight,
            width: (to - from) * view.characterWidth, height: view.lineHeight
        )
    }

    /// The line-number column beside row `row`.
    private func gutter(_ view: EditorView, row: CGFloat) -> NSRect {
        NSRect(
            x: 0, y: view.textOrigin.y + row * view.lineHeight,
            width: view.textOrigin.x - view.characterWidth / 2, height: view.lineHeight
        )
    }

    @Test("Every row's text is drawn, and a line is numbered once, beside its first row")
    func drawing() throws {
        let empty = try rendered(wrapped(""))
        let view = try wrapped(long + "\nsecond")
        // The caret on the second line, so the first is drawn plain.
        try place(view, 1, 0)
        let drawn = try rendered(view)
        #expect(differingPixels(empty, drawn, in: stretch(view, row: 1, from: 0, to: 20)) > 20, "the second row's text")
        #expect(differingPixels(empty, drawn, in: stretch(view, row: 2, from: 0, to: 5)) > 5, "the third row's text")
        #expect(differingPixels(empty, drawn, in: stretch(view, row: 2, from: 6, to: 19)) == 0, "and nothing after it")
        #expect(differingPixels(empty, drawn, in: gutter(view, row: 1)) == 0, "no number beside a row that continues a line")
        #expect(differingPixels(empty, drawn, in: gutter(view, row: 2)) == 0)

        // The caret back on the first line: the second line's number is
        // all that is in the gutter beside the fourth row.
        try place(view, 0, 0)
        let onFirst = try rendered(view)
        #expect(differingPixels(empty, onFirst, in: gutter(view, row: 3)) > 2, "the next line's number is beside its first row")
    }

    @Test("The line the caret is on is lit across all of its rows")
    func currentLine() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 1, 0)
        let elsewhere = try rendered(view)
        try place(view, 0, 0)
        let here = try rendered(view)
        // Past the end of the third row's five characters there is only
        // the line's background.
        #expect(differingPixels(elsewhere, here, in: stretch(view, row: 2, from: 8, to: 18)) > 20)
        #expect(differingPixels(elsewhere, here, in: gutter(view, row: 1)) > 20)
    }

    @Test("A selection is drawn on every row it covers")
    func selection() throws {
        let view = try wrapped(long + "\nsecond")
        try place(view, 1, 0)
        let plain = try rendered(view)
        try view.document.setCursors([TextCursor(anchor: at(0, 5), head: at(0, 42))])
        view.documentDidChangeElsewhere()
        let selected = try rendered(view)
        // Thin strips at the top of each row, above the letters.
        func strip(row: CGFloat, from: CGFloat, to: CGFloat) -> NSRect {
            var rect = stretch(view, row: row, from: from, to: to)
            rect.size.height = 3
            return rect
        }
        #expect(differingPixels(plain, selected, in: strip(row: 0, from: 6, to: 19)) > 10, "from the fifth character of the first row")
        #expect(differingPixels(plain, selected, in: strip(row: 0, from: 0.5, to: 4.5)) == 0)
        #expect(differingPixels(plain, selected, in: strip(row: 1, from: 1, to: 19)) > 10, "all of the second")
        #expect(differingPixels(plain, selected, in: strip(row: 2, from: 0.5, to: 1.5)) > 0, "and two characters of the third")
        #expect(differingPixels(plain, selected, in: strip(row: 2, from: 2.5, to: 4.5)) == 0)
    }
}

/// Soft wrap as a window has it: one switch for all of its panes.
@MainActor
@Suite("Soft wrap in a window")
struct SoftWrapWindowTests {
    private func controller(on document: EditorDocument) -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(document: document, contentSize: NSSize(width: 801, height: 600))
        controller.grid.animation = .off
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func controller(_ text: String) throws -> EditorWindowController {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert(text)
        try document.move(.documentStart)
        return controller(on: document)
    }

    private var item: NSMenuItem {
        NSMenuItem(title: "Soft Wrap", action: #selector(EditorWindowController.toggleSoftWrap(_:)), keyEquivalent: "")
    }

    @Test("Soft Wrap wraps every pane of the window, and the panes split from them")
    func everyPane() throws {
        let controller = try controller("one\ntwo")
        controller.splitRight(nil)
        #expect(!controller.wrapsLines)
        do {
            let noneWrap = controller.editors.allSatisfy { !$0.wrapsLines }
            #expect(noneWrap)
        }

        controller.toggleSoftWrap(nil)
        #expect(controller.wrapsLines)
        #expect(controller.editors.count == 2)
        do {
            let allWrap = controller.editors.allSatisfy { $0.wrapsLines }
            #expect(allWrap)
        }

        controller.splitDown(nil)
        #expect(controller.editors.count == 3)
        do {
            let allWrap = controller.editors.allSatisfy { $0.wrapsLines }
            #expect(allWrap, "a new pane wraps as its window does")
        }

        controller.toggleSoftWrap(nil)
        #expect(!controller.wrapsLines)
        do {
            let noneWrap = controller.editors.allSatisfy { !$0.wrapsLines }
            #expect(noneWrap)
        }
    }

    @Test("The menu item is checked while the window wraps")
    func menuItem() throws {
        let controller = try controller("one")
        let item = item
        #expect(controller.validateMenuItem(item))
        #expect(item.state == .off)
        controller.toggleSoftWrap(nil)
        #expect(controller.validateMenuItem(item))
        #expect(item.state == .on)
        controller.wrapsLines = false
        #expect(controller.validateMenuItem(item))
        #expect(item.state == .off)
    }

    @Test("Soft Wrap is a command in the View menu, on Xcode's key for it")
    func command() throws {
        let command = try #require(MainMenu.command("view.soft_wrap"))
        #expect(command.title == "Soft Wrap")
        #expect(command.action == #selector(EditorWindowController.toggleSoftWrap(_:)))
        #expect(command.key.flatMap(KeyChord.init) == KeyChord("ctrl+shift+cmd+l"))
        let menu = MainMenu.build(keymap: Keymap(defaults: MainMenu.keymapDefaults, file: nil))
        let view = try #require(menu.items.first { $0.submenu?.title == "View" }?.submenu)
        let found = try #require(view.items.first { $0.title == "Soft Wrap" })
        #expect(found.keyEquivalent == "l")
        #expect(found.keyEquivalentModifierMask == [.control, .shift, .command])
    }

    @Test("A window's wrapping, and where each wrapped pane was, come back from a session")
    func session() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-wrap-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("long.txt")
        let line = String(repeating: "word ", count: 60)
        try Array(repeating: line, count: 200).joined(separator: "\n").write(to: file, atomically: true, encoding: .utf8)

        let original = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        #expect(original.sessionWindow()?.wrap == false)
        original.toggleSoftWrap(nil)
        original.splitRight(nil)
        original.window?.layoutIfNeeded()
        try #require(original.editors.count == 2)
        for (editor, line) in zip(original.editors, [30, 150] as [UInt64]) {
            try editor.document.setCursor(TextPosition(line: line, column: 0))
            editor.documentDidChangeElsewhere()
        }
        try #require(original.editors.allSatisfy { $0.scrollOffset.y > 0 })

        let saved = try #require(original.sessionWindow())
        #expect(saved.wrap)

        let restored = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        restored.restore(saved)
        restored.window?.layoutIfNeeded()
        #expect(restored.wrapsLines)
        try #require(restored.editors.count == 2)
        do {
            let allWrap = restored.editors.allSatisfy { $0.wrapsLines }
            #expect(allWrap)
        }
        #expect(restored.editors.map(\.caret.line) == [30, 150])
        for (now, then) in zip(restored.editors, original.editors) {
            #expect(abs(now.scrollOffset.y - then.scrollOffset.y) < 0.01)
            #expect(abs(now.caretRect().minY - then.caretRect().minY) < 0.01, "the caret is where it was in the pane")
        }
    }

    @Test("A window saved unwrapped comes back unwrapped")
    func sessionUnwrapped() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-wrap-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("short.txt")
        try "one\ntwo".write(to: file, atomically: true, encoding: .utf8)

        let original = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        let saved = try #require(original.sessionWindow())
        #expect(!saved.wrap)
        let restored = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        restored.wrapsLines = true
        restored.restore(saved)
        #expect(!restored.wrapsLines)
    }
}
