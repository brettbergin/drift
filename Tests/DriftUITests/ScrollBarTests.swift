import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The editor's scroll bar: a thin thumb at the right edge that shows
/// where you are in the file and can be dragged.
@MainActor
@Suite("Scroll bar")
struct ScrollBarTests {
    private func editor(lines: Int, size: NSSize = NSSize(width: 800, height: 400)) throws -> EditorView {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert((1...lines).map { "line \($0)" }.joined(separator: "\n"))
        try document.move(.documentStart)
        let view = EditorView(document: document)
        view.frame = NSRect(origin: .zero, size: size)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        window.makeFirstResponder(view)
        view.documentDidChangeElsewhere()
        return view
    }

    private func mouse(_ view: EditorView, _ type: NSEvent.EventType, at point: NSPoint) throws {
        let window = try #require(view.window)
        let event = try #require(NSEvent.mouseEvent(
            with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        switch type {
        case .leftMouseDown: view.mouseDown(with: event)
        case .leftMouseDragged: view.mouseDragged(with: event)
        default: view.mouseUp(with: event)
        }
    }

    private var farDown: CGFloat { .greatestFiniteMagnitude }

    @Test("A file that fits in the view has no scroll bar")
    func shortFile() throws {
        #expect(try editor(lines: 3).scrollThumbRect() == nil)
    }

    @Test("A long file has a thumb at the right edge that follows the scroll position")
    func thumbFollowsScrolling() throws {
        let view = try editor(lines: 300)
        let top = try #require(view.scrollThumbRect())
        #expect(top.maxX <= view.bounds.maxX)
        #expect(top.minX >= view.bounds.maxX - EditorView.scrollBarWidth)
        #expect(top.minY >= 0 && top.minY < 6, "at the top of the view")
        #expect(top.height >= 20 && top.height < view.bounds.height / 2)

        view.scrollOffset.y = farDown
        let bottom = try #require(view.scrollThumbRect())
        #expect(bottom.maxY <= view.bounds.height && bottom.maxY > view.bounds.height - 6, "at the bottom")
        #expect(bottom.height == top.height)

        view.scrollOffset.y /= 2
        let middle = try #require(view.scrollThumbRect())
        #expect(abs(middle.midY - view.bounds.midY) < 2)
    }

    @Test("Dragging the thumb scrolls the text and leaves the caret alone")
    func dragging() throws {
        let view = try editor(lines: 300)
        let thumb = try #require(view.scrollThumbRect())
        let grab = NSPoint(x: thumb.midX, y: thumb.midY)
        try mouse(view, .leftMouseDown, at: grab)
        #expect(view.scrollOffset.y == 0, "taking hold of the thumb moves nothing")
        try mouse(view, .leftMouseDragged, at: NSPoint(x: grab.x, y: grab.y + 100))
        let moved = try #require(view.scrollThumbRect())
        #expect(abs(moved.midY - (thumb.midY + 100)) < 1.5, "the thumb stays under the pointer")
        #expect(view.scrollOffset.y > 1000)
        // Sideways wander does not matter; back up scrolls back.
        try mouse(view, .leftMouseDragged, at: NSPoint(x: 100, y: grab.y))
        #expect(view.scrollOffset.y == 0)
        try mouse(view, .leftMouseUp, at: NSPoint(x: 100, y: grab.y))
        #expect(view.caret == TextPosition(line: 0, column: 0))
        #expect(view.selectedRange() == NSRange(location: 0, length: 0))
    }

    @Test("After the thumb is let go, a drag in the text selects again")
    func dragEnds() throws {
        let view = try editor(lines: 300)
        let thumb = try #require(view.scrollThumbRect())
        try mouse(view, .leftMouseDown, at: NSPoint(x: thumb.midX, y: thumb.midY))
        try mouse(view, .leftMouseUp, at: NSPoint(x: thumb.midX, y: thumb.midY))

        let start = NSPoint(x: view.textOrigin.x + view.characterWidth * 1.1, y: view.textOrigin.y + view.lineHeight * 0.5)
        try mouse(view, .leftMouseDown, at: start)
        try mouse(view, .leftMouseDragged, at: NSPoint(x: start.x + view.characterWidth * 3, y: start.y))
        try mouse(view, .leftMouseUp, at: NSPoint(x: start.x + view.characterWidth * 3, y: start.y))
        #expect(view.selectedRange() == NSRange(location: 1, length: 3))
        #expect(view.scrollOffset.y == 0)
    }

    @Test("A click in the track brings the thumb to the pointer")
    func clickInTheTrack() throws {
        let view = try editor(lines: 300)
        let thumb = try #require(view.scrollThumbRect())
        try mouse(view, .leftMouseDown, at: NSPoint(x: thumb.midX, y: 300))
        let moved = try #require(view.scrollThumbRect())
        #expect(abs(moved.midY - 300) < 1.5)
        #expect(view.scrollOffset.y > 0)
        // And it can be dragged on from there without letting go.
        try mouse(view, .leftMouseDragged, at: NSPoint(x: thumb.midX, y: 200))
        #expect(abs(try #require(view.scrollThumbRect()).midY - 200) < 1.5)
        try mouse(view, .leftMouseUp, at: NSPoint(x: thumb.midX, y: 200))
        #expect(view.caret == TextPosition(line: 0, column: 0))
    }

    @Test("A drag that starts in the text selects, even when it reaches the scroll bar")
    func selectingIntoTheBar() throws {
        let view = try editor(lines: 300)
        let start = NSPoint(x: view.textOrigin.x + view.characterWidth * 1.1, y: view.textOrigin.y + view.lineHeight * 0.5)
        try mouse(view, .leftMouseDown, at: start)
        try mouse(view, .leftMouseDragged, at: NSPoint(x: view.bounds.maxX - 3, y: start.y + view.lineHeight * 2))
        #expect(view.selectedRange().length > 0)
        #expect(view.scrollOffset.y == 0)
    }

    @Test("The thumb is drawn")
    func drawn() throws {
        let view = try editor(lines: 300)
        let thumb = try #require(view.scrollThumbRect())
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
        func brightness(_ point: NSPoint) throws -> CGFloat {
            let color = try #require(bitmap.colorAt(x: Int(point.x * scale), y: Int(point.y * scale))?.usingColorSpace(.sRGB))
            return (color.redComponent + color.greenComponent + color.blueComponent) / 3
        }
        let onThumb = try brightness(NSPoint(x: thumb.midX, y: thumb.midY))
        let belowIt = try brightness(NSPoint(x: thumb.midX, y: view.bounds.height - 20))
        #expect(onThumb > belowIt + 0.05)
    }
}
